use crate::audit::{AuditEntry, AuditLog, RollbackReport, Snapshot};
use crate::fetch::{self, FetchError, FetchResponse};
use crate::learn::{self, Intent, Learned};
use crate::plan::{Access, ApprovalToken, Origin, Plan, Step};
use crate::policy::{Domain, NetworkPolicy};
use crate::slm::Slm;
use millet_memory::{Feedback, MemoryDb, MemoryError};
use millet_nn::{MicroSsmLm, ModelError};
use millet_sandbox::{
    CommandSpec, FsAccess, Isolation, Limits, Output, Policy, ReadOnlyCommand, SandboxError,
};
use millet_tokenizer::Tokenizer;
use std::path::{Path, PathBuf};

const DRAFT_TOKENS: usize = 64;

mod sealed {
    pub trait Sealed {}
}

pub trait Mode: sealed::Sealed {}

pub struct Thinking(());

pub struct Execution {
    plan: Plan,
    audit: AuditLog,
    next: usize,
    rolled_back: bool,
}

impl sealed::Sealed for Thinking {}
impl sealed::Sealed for Execution {}
impl Mode for Thinking {}
impl Mode for Execution {}

struct Shared {
    policy: NetworkPolicy,
    limits: Limits,
    memory: Option<MemoryDb>,
    slm: Option<Slm>,
    tokens: u64,
}

// Invariant: side-effecting methods exist only on Agent<Execution>, reachable solely via an ApprovalToken.
pub struct Agent<M: Mode> {
    shared: Shared,
    mode: M,
}

pub struct Conclusion {
    pub agent: Agent<Thinking>,
    pub audit: AuditLog,
    pub learned: Result<Learned, MemoryError>,
}

impl<M: Mode> Agent<M> {
    pub fn policy(&self) -> &NetworkPolicy {
        &self.shared.policy
    }

    pub fn memory(&self) -> Option<&MemoryDb> {
        self.shared.memory.as_ref()
    }

    pub fn tokens_used(&self) -> u64 {
        self.shared.tokens
    }

    pub fn has_model(&self) -> bool {
        self.shared.slm.is_some()
    }
}

impl Agent<Thinking> {
    pub fn new(policy: NetworkPolicy) -> Self {
        Self {
            shared: Shared {
                policy,
                limits: Limits::default(),
                memory: None,
                slm: None,
                tokens: 0,
            },
            mode: Thinking(()),
        }
    }

    pub fn with_memory(mut self, memory: MemoryDb) -> Self {
        self.shared.memory = Some(memory);
        self
    }

    pub fn with_model(mut self, tokenizer: Tokenizer, model: MicroSsmLm) -> Self {
        self.shared.slm = Some(Slm { tokenizer, model });
        self
    }

    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.shared.limits = limits;
        self
    }

    /// Local micro-SLM text fill for host Chat compose. `None` if no weights loaded.
    pub fn generate_text(
        &mut self,
        prompt: &str,
        max_new: usize,
    ) -> Result<Option<(String, u32)>, ModelError> {
        let Some(slm) = &self.shared.slm else {
            return Ok(None);
        };
        let (text, tokens) = slm.generate(prompt, max_new)?;
        self.shared.tokens += u64::from(tokens);
        Ok(Some((text, tokens)))
    }

    pub fn observe(&self, command: &ReadOnlyCommand) -> Result<Output, SandboxError> {
        millet_sandbox::run_read_only(command, self.shared.limits)
    }

    // Read-only GET for ExplicitAllow hosts only; sandbox commands never receive network.
    pub fn fetch(&self, url: &str) -> Result<FetchResponse, FetchError> {
        fetch::fetch(&self.shared.policy, url, self.shared.limits)
    }

    pub fn allow_host(&mut self, host: &str) -> Result<(), ()> {
        let domain = Domain::new(host).ok_or(())?;
        self.shared.policy.allow(domain);
        Ok(())
    }

    pub fn disable_network(&mut self) {
        self.shared.policy.disable();
    }

    // Layer 1 (crystal recall, 0 tokens) first; Layer 2 (micro-SLM draft) only on a miss.
    pub fn plan(&mut self, intent: &str, params: &[(&str, &str)]) -> Result<Option<Plan>, ModelError> {
        let goal = Intent::new(intent, params);
        let recalled = self
            .shared
            .memory
            .as_ref()
            .and_then(|memory| learn::recall(memory, &goal));
        if let Some((id, steps)) = recalled {
            return Ok(Some(Plan {
                intent: Some(goal),
                steps,
                origin: Origin::Crystal(id),
                tokens: 0,
            }));
        }

        let Some(slm) = &self.shared.slm else {
            return Ok(None);
        };
        let (text, tokens) = slm.generate(intent, DRAFT_TOKENS)?;
        self.shared.tokens += u64::from(tokens);
        let steps: Vec<Step> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(Step::new)
            .collect();
        Ok((!steps.is_empty()).then(|| Plan {
            intent: Some(goal),
            steps,
            origin: Origin::Model,
            tokens,
        }))
    }

    pub fn propose(&self, steps: Vec<Step>) -> Plan {
        Plan {
            intent: None,
            steps,
            origin: Origin::Manual,
            tokens: 0,
        }
    }

    pub fn propose_for(&self, intent: &str, params: &[(&str, &str)], steps: Vec<Step>) -> Plan {
        Plan {
            intent: Some(Intent::new(intent, params)),
            steps,
            origin: Origin::Manual,
            tokens: 0,
        }
    }

    /// Persist a skill crystal from prior episodes / manual teach (Thinking-only).
    pub fn teach(&mut self, intent: &str, steps: Vec<Step>) -> Result<Learned, MemoryError> {
        let Some(db) = self.shared.memory.as_mut() else {
            return Ok(Learned::Nothing);
        };
        let goal = Intent::new(intent, &[]);
        let learned = learn::teach_crystal(db, &goal, &steps)?;
        db.flush()?;
        Ok(learned)
    }

    pub fn into_execution(self, approval_token: ApprovalToken) -> Agent<Execution> {
        Agent {
            shared: self.shared,
            mode: Execution {
                plan: approval_token.0,
                audit: AuditLog::default(),
                next: 0,
                rolled_back: false,
            },
        }
    }
}

impl Agent<Execution> {
    pub fn plan(&self) -> &Plan {
        &self.mode.plan
    }

    pub fn audit(&self) -> &AuditLog {
        &self.mode.audit
    }

    // Every attempt is audited, including commands that fail to parse or launch.
    pub fn step(&mut self) -> Option<&AuditEntry> {
        let step = self.mode.plan.steps.get(self.mode.next)?;
        self.mode.next += 1;
        let (fs, rollback) = match step.access() {
            Access::ReadOnly => (FsAccess::ReadOnly, Vec::new()),
            Access::Writes(paths) => (
                FsAccess::WriteWithin(paths.iter().map(|path| write_root(path)).collect()),
                paths.iter().map(|path| Snapshot::take(path)).collect(),
            ),
            Access::Unconfined => (FsAccess::Unrestricted, Vec::new()),
        };
        let command = step.command().to_owned();
        let entry = if let Some((path, body)) = parse_structured_write(&command) {
            // Structured edit (millet-code): write under declared WriteWithin roots only.
            let allowed = match step.access() {
                Access::Writes(paths) => paths.iter().any(|p| p == &path),
                Access::Unconfined => true,
                Access::ReadOnly => false,
            };
            if !allowed {
                AuditEntry {
                    command,
                    exit_code: None,
                    stdout: Vec::new(),
                    stderr: b"structured write path not declared in step access".to_vec(),
                    timed_out: false,
                    isolation: Isolation::default(),
                    rollback,
                }
            } else {
                match write_structured_file(&path, &body) {
                    Ok(()) => AuditEntry {
                        command,
                        exit_code: Some(0),
                        stdout: format!("wrote {}", path.display()).into_bytes(),
                        stderr: Vec::new(),
                        timed_out: false,
                        isolation: Isolation::default(),
                        rollback,
                    },
                    Err(err) => AuditEntry {
                        command,
                        exit_code: None,
                        stdout: Vec::new(),
                        stderr: err.into_bytes(),
                        timed_out: false,
                        isolation: Isolation::default(),
                        rollback,
                    },
                }
            }
        } else {
            // Commands never get network access; NetworkPolicy only governs the agent's own fetches.
            // Fail closed when WriteWithin cannot be OS-enforced (Windows labels / Linux Landlock).
            let strict = matches!(fs, FsAccess::WriteWithin(_));
            let policy = Policy {
                fs,
                network: false,
                strict,
                limits: self.shared.limits,
            };
            let result = CommandSpec::parse(step.command())
                .map_err(|error| format!("{error:?}"))
                .and_then(|spec| {
                    millet_sandbox::run(&spec, &policy).map_err(|error| format!("{error:?}"))
                });
            match result {
                Ok(out) => AuditEntry {
                    command,
                    exit_code: out.exit_code,
                    stdout: out.stdout,
                    stderr: out.stderr,
                    timed_out: out.timed_out,
                    isolation: out.isolation,
                    rollback,
                },
                Err(reason) => AuditEntry {
                    command,
                    exit_code: None,
                    stdout: Vec::new(),
                    stderr: reason.into_bytes(),
                    timed_out: false,
                    isolation: Isolation::default(),
                    rollback,
                },
            }
        };
        self.mode.audit.entries.push(entry);
        self.mode.audit.entries.last()
    }

    pub fn run(&mut self) -> bool {
        while let Some(entry) = self.step() {
            if !entry.success() {
                return false;
            }
        }
        true
    }

    pub fn rollback(&mut self) -> RollbackReport {
        self.mode.rolled_back = true;
        let mut report = RollbackReport::default();
        let snapshots = self
            .mode
            .audit
            .entries
            .iter()
            .rev()
            .flat_map(|entry| entry.rollback.iter().rev());
        for snapshot in snapshots {
            if snapshot.restore() {
                report.restored += 1;
            } else {
                report.failed += 1;
            }
        }
        report
    }

    pub fn conclude(self, feedback: Feedback) -> Conclusion {
        let Agent { mut shared, mode } = self;
        let learned = match shared.memory.as_mut() {
            Some(memory) => learn::record(memory, &mode.plan, &mode.audit, feedback, mode.rolled_back),
            None => Ok(Learned::Nothing),
        };
        Conclusion {
            agent: Agent {
                shared,
                mode: Thinking(()),
            },
            audit: mode.audit,
            learned,
        }
    }

    pub fn into_thinking(self) -> (Agent<Thinking>, AuditLog) {
        let done = self.conclude(Feedback::None);
        (done.agent, done.audit)
    }
}

// Landlock rules need an existing inode, so a file that does not exist yet is granted via its parent.
fn write_root(path: &Path) -> PathBuf {
    if path.exists() {
        return path.to_owned();
    }
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_owned(),
        _ => PathBuf::from("."),
    }
}

const STRUCTURED_WRITE: &str = "millet:write ";

fn parse_structured_write(command: &str) -> Option<(PathBuf, String)> {
    let rest = command.strip_prefix(STRUCTURED_WRITE)?;
    let (path, body) = rest.split_once('\n')?;
    let path = path.trim();
    if path.is_empty() || path.contains("..") {
        return None;
    }
    Some((PathBuf::from(path), body.to_owned()))
}

fn write_structured_file(path: &Path, contents: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    std::fs::write(path, contents).map_err(|e| e.to_string())
}
