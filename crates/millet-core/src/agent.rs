use crate::audit::{AuditEntry, AuditLog, RollbackReport, Snapshot};
use crate::plan::{Access, ApprovalToken, Plan, Step};
use millet_sandbox::{
    CommandSpec, FsAccess, Isolation, Limits, Output, Policy, ReadOnlyCommand, SandboxError,
};
use std::path::{Path, PathBuf};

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
    limits: Limits,
}

// Invariant: side-effecting methods exist only on Agent<Execution>, reachable solely via an ApprovalToken.
pub struct Agent<M: Mode> {
    shared: Shared,
    mode: M,
}

impl<M: Mode> Agent<M> {
    pub fn limits(&self) -> Limits {
        self.shared.limits
    }
}

impl Agent<Thinking> {
    pub fn new() -> Self {
        Self {
            shared: Shared {
                limits: Limits::default(),
            },
            mode: Thinking(()),
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.shared.limits = limits;
        self
    }

    pub fn observe(&self, command: &ReadOnlyCommand) -> Result<Output, SandboxError> {
        millet_sandbox::run_read_only(command, self.shared.limits)
    }

    pub fn propose(&self, steps: Vec<Step>) -> Plan {
        Plan {
            intent: None,
            steps,
            origin: crate::plan::Origin::Manual,
            tokens: 0,
        }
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

impl Default for Agent<Thinking> {
    fn default() -> Self {
        Self::new()
    }
}

impl Agent<Execution> {
    pub fn plan(&self) -> &Plan {
        &self.mode.plan
    }

    pub fn audit(&self) -> &AuditLog {
        &self.mode.audit
    }

    pub fn remaining(&self) -> usize {
        self.mode.plan.steps.len().saturating_sub(self.mode.next)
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
        // Commands never get network access. Fail closed when WriteWithin cannot be OS-enforced.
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
        let entry = match result {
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

    pub fn conclude(self) -> (Agent<Thinking>, AuditLog) {
        let Agent { shared, mode } = self;
        (
            Agent {
                shared,
                mode: Thinking(()),
            },
            mode.audit,
        )
    }

    pub fn into_thinking(self) -> (Agent<Thinking>, AuditLog) {
        self.conclude()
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
