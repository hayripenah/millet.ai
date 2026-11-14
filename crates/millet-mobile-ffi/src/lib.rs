#![deny(unsafe_op_in_unsafe_fn)]

uniffi::setup_scaffolding!();

use millet_core::{
    Access, Agent, AuditEntry, Domain, Execution, Feedback, Learned, MemoryDb, MicroSsmLm,
    NetworkPolicy, Origin, Plan, ReadOnlyCommand, Step, Thinking, Tokenizer,
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone, uniffi::Record)]
pub struct StatusInfo {
    pub mode: String,
    pub tokens: u64,
    pub crystals: u32,
    pub draft: u32,
    pub pending: bool,
    pub steps: u32,
    pub audit: u32,
    pub db_path: String,
    pub network: String,
    pub slm: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CommandOutput {
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub command: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct StepInfo {
    pub index: u32,
    pub command: String,
    pub access: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct PlanInfo {
    pub origin: String,
    pub tokens: u32,
    pub intent: Option<String>,
    pub steps: Vec<StepInfo>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct RollbackInfo {
    pub restored: u32,
    pub failed: u32,
}

#[derive(Debug, Clone, uniffi::Enum)]
pub enum FfiFeedback {
    None,
    Positive,
    Negative,
}

#[derive(Debug, Clone, uniffi::Error)]
pub enum FfiError {
    Message { msg: String },
}

impl FfiError {
    fn msg(msg: impl Into<String>) -> Self {
        Self::Message { msg: msg.into() }
    }
}

impl std::fmt::Display for FfiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Message { msg } => write!(f, "{msg}"),
        }
    }
}

enum State {
    Thinking {
        agent: Agent<Thinking>,
        draft: Vec<Step>,
        pending: Option<Plan>,
    },
    Executing {
        agent: Agent<Execution>,
    },
}

#[derive(uniffi::Object)]
pub struct MilletSession {
    db: PathBuf,
    state: Mutex<Option<State>>,
}

#[uniffi::export]
impl MilletSession {
    #[uniffi::constructor]
    pub fn create(db_path: String, allow_hosts: Vec<String>) -> Result<std::sync::Arc<Self>, FfiError> {
        let db = PathBuf::from(db_path);
        let memory = open_memory(&db).map_err(|e| FfiError::msg(format!("memory: {e:?}")))?;
        let policy = policy_from_hosts(&allow_hosts)?;
        let agent = Agent::new(policy).with_memory(memory);
        Ok(std::sync::Arc::new(Self {
            db,
            state: Mutex::new(Some(State::Thinking {
                agent,
                draft: Vec::new(),
                pending: None,
            })),
        }))
    }

    pub fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    pub fn status(&self) -> Result<StatusInfo, FfiError> {
        let guard = self.lock()?;
        let state = guard.as_ref().ok_or_else(|| FfiError::msg("no session"))?;
        Ok(match state {
            State::Thinking {
                agent,
                draft,
                pending,
            } => StatusInfo {
                mode: "thinking".into(),
                tokens: agent.tokens_used(),
                crystals: agent.memory().map(|m| m.crystals().len() as u32).unwrap_or(0),
                draft: draft.len() as u32,
                pending: pending.is_some(),
                steps: 0,
                audit: 0,
                db_path: self.db.display().to_string(),
                network: net_label(agent.policy()),
                slm: if agent.has_model() { "on" } else { "off" }.into(),
            },
            State::Executing { agent } => StatusInfo {
                mode: "execution".into(),
                tokens: agent.tokens_used(),
                crystals: agent.memory().map(|m| m.crystals().len() as u32).unwrap_or(0),
                draft: 0,
                pending: false,
                steps: agent.plan().steps().len() as u32,
                audit: agent.audit().entries().len() as u32,
                db_path: self.db.display().to_string(),
                network: net_label(agent.policy()),
                slm: if agent.has_model() { "on" } else { "off" }.into(),
            },
        })
    }

    pub fn load_slm(&self, tok_path: String, weights_path: String) -> Result<(), FfiError> {
        let mut guard = self.lock()?;
        let state = guard.take().ok_or_else(|| FfiError::msg("no session"))?;
        match state {
            State::Thinking {
                agent,
                draft,
                pending,
            } => {
                let tokenizer = Tokenizer::load(Path::new(&tok_path))
                    .map_err(|e| FfiError::msg(format!("tokenizer: {e:?}")))?;
                let model = MicroSsmLm::load(Path::new(&weights_path))
                    .map_err(|e| FfiError::msg(format!("weights: {e:?}")))?;
                if model.config().vocab_size < tokenizer.model().vocab.len() {
                    *guard = Some(State::Thinking {
                        agent,
                        draft,
                        pending,
                    });
                    return Err(FfiError::msg("weights vocab_size smaller than tokenizer"));
                }
                *guard = Some(State::Thinking {
                    agent: agent.with_model(tokenizer, model),
                    draft,
                    pending,
                });
                Ok(())
            }
            other => {
                *guard = Some(other);
                Err(FfiError::msg("load_slm requires thinking mode"))
            }
        }
    }

    pub fn allow_host(&self, host: String) -> Result<String, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking { agent, .. }) => {
                agent
                    .allow_host(&host)
                    .map_err(|_| FfiError::msg(format!("invalid host: {host}")))?;
                Ok(net_label(agent.policy()))
            }
            _ => Err(FfiError::msg("allow_host requires thinking mode")),
        }
    }

    pub fn disable_network(&self) -> Result<String, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking { agent, .. }) => {
                agent.disable_network();
                Ok(net_label(agent.policy()))
            }
            _ => Err(FfiError::msg("disable_network requires thinking mode")),
        }
    }

    pub fn fetch(&self, url: String) -> Result<CommandOutput, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking { agent, .. }) => {
                let resp = agent
                    .fetch(&url)
                    .map_err(|e| FfiError::msg(format!("fetch: {e:?}")))?;
                Ok(CommandOutput {
                    exit_code: Some(i32::from(resp.status)),
                    stdout: String::from_utf8_lossy(&resp.body).into_owned(),
                    stderr: resp.content_type.unwrap_or_default(),
                    timed_out: false,
                    command: resp.url,
                })
            }
            _ => Err(FfiError::msg("fetch requires thinking mode")),
        }
    }

    pub fn observe(&self, command: String) -> Result<CommandOutput, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking { agent, .. }) => {
                let ro = ReadOnlyCommand::parse(&command)
                    .map_err(|e| FfiError::msg(format!("not read-only: {e:?}")))?;
                let out = agent
                    .observe(&ro)
                    .map_err(|e| FfiError::msg(format!("observe: {e:?}")))?;
                Ok(CommandOutput {
                    exit_code: out.exit_code,
                    stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                    stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                    timed_out: out.timed_out,
                    command,
                })
            }
            _ => Err(FfiError::msg("observe requires thinking mode")),
        }
    }

    pub fn add(&self, command: String) -> Result<u32, FfiError> {
        self.with_draft(|draft| {
            draft.push(Step::new(command));
            draft.len() as u32
        })
    }

    pub fn add_write(&self, path: String, command: String) -> Result<u32, FfiError> {
        self.with_draft(|draft| {
            draft.push(Step::new(command).writes(path));
            draft.len() as u32
        })
    }

    pub fn add_raw(&self, command: String) -> Result<u32, FfiError> {
        self.with_draft(|draft| {
            draft.push(Step::new(command).unconfined());
            draft.len() as u32
        })
    }

    pub fn clear(&self) -> Result<(), FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking {
                draft, pending, ..
            }) => {
                draft.clear();
                *pending = None;
                Ok(())
            }
            _ => Err(FfiError::msg("clear requires thinking mode")),
        }
    }

    pub fn propose(&self, intent: Option<String>) -> Result<PlanInfo, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking {
                agent,
                draft,
                pending,
            }) => {
                if draft.is_empty() {
                    return Err(FfiError::msg("draft empty"));
                }
                let steps = std::mem::take(draft);
                let plan = match intent.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    Some(text) => agent.propose_for(text, &[], steps),
                    None => agent.propose(steps),
                };
                let info = plan_info(&plan);
                *pending = Some(plan);
                Ok(info)
            }
            _ => Err(FfiError::msg("propose requires thinking mode")),
        }
    }

    pub fn plan(&self, intent: String) -> Result<PlanInfo, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking {
                agent, pending, ..
            }) => {
                let plan = agent
                    .plan(&intent, &[])
                    .map_err(|e| FfiError::msg(format!("plan: {e:?}")))?
                    .ok_or_else(|| FfiError::msg("no crystal/model match"))?;
                let info = plan_info(&plan);
                *pending = Some(plan);
                Ok(info)
            }
            _ => Err(FfiError::msg("plan requires thinking mode")),
        }
    }

    pub fn pending_plan(&self) -> Result<Option<PlanInfo>, FfiError> {
        let guard = self.lock()?;
        match guard.as_ref() {
            Some(State::Thinking { pending, .. }) => Ok(pending.as_ref().map(plan_info)),
            Some(State::Executing { agent }) => Ok(Some(plan_info(agent.plan()))),
            None => Err(FfiError::msg("no session")),
        }
    }

    pub fn draft_steps(&self) -> Result<Vec<StepInfo>, FfiError> {
        let guard = self.lock()?;
        match guard.as_ref() {
            Some(State::Thinking { draft, .. }) => Ok(draft
                .iter()
                .enumerate()
                .map(|(i, step)| step_info(i as u32, step))
                .collect()),
            _ => Err(FfiError::msg("draft requires thinking mode")),
        }
    }

    pub fn approve(&self) -> Result<(), FfiError> {
        let mut guard = self.lock()?;
        let state = guard.take().ok_or_else(|| FfiError::msg("no session"))?;
        match state {
            State::Thinking {
                agent,
                mut draft,
                pending,
            } => match pending {
                Some(plan) => {
                    draft.clear();
                    *guard = Some(State::Executing {
                        agent: agent.into_execution(plan.approve()),
                    });
                    Ok(())
                }
                None => {
                    *guard = Some(State::Thinking {
                        agent,
                        draft,
                        pending: None,
                    });
                    Err(FfiError::msg("no pending plan"))
                }
            },
            other => {
                *guard = Some(other);
                Err(FfiError::msg("approve requires thinking mode"))
            }
        }
    }

    pub fn step(&self) -> Result<Option<CommandOutput>, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Executing { agent }) => Ok(agent.step().map(entry_out)),
            _ => Err(FfiError::msg("step requires execution mode")),
        }
    }

    pub fn run(&self) -> Result<Vec<CommandOutput>, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Executing { agent }) => {
                let _ok = agent.run();
                Ok(agent.audit().entries().iter().map(entry_out).collect())
            }
            _ => Err(FfiError::msg("run requires execution mode")),
        }
    }

    pub fn rollback(&self) -> Result<RollbackInfo, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Executing { agent }) => {
                let report = agent.rollback();
                Ok(RollbackInfo {
                    restored: report.restored as u32,
                    failed: report.failed as u32,
                })
            }
            _ => Err(FfiError::msg("rollback requires execution mode")),
        }
    }

    pub fn done(&self, feedback: FfiFeedback) -> Result<String, FfiError> {
        let mut guard = self.lock()?;
        let state = guard.take().ok_or_else(|| FfiError::msg("no session"))?;
        match state {
            State::Executing { agent } => {
                let fb = match feedback {
                    FfiFeedback::None => Feedback::None,
                    FfiFeedback::Positive => Feedback::Positive,
                    FfiFeedback::Negative => Feedback::Negative,
                };
                let done = agent.conclude(fb);
                let learned = format_learned(&done.learned);
                *guard = Some(State::Thinking {
                    agent: done.agent,
                    draft: Vec::new(),
                    pending: None,
                });
                Ok(learned)
            }
            other => {
                *guard = Some(other);
                Err(FfiError::msg("done requires execution mode"))
            }
        }
    }
}

impl MilletSession {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Option<State>>, FfiError> {
        self.state
            .lock()
            .map_err(|_| FfiError::msg("session poisoned"))
    }

    fn with_draft<R>(&self, f: impl FnOnce(&mut Vec<Step>) -> R) -> Result<R, FfiError> {
        let mut guard = self.lock()?;
        match guard.as_mut() {
            Some(State::Thinking { draft, .. }) => Ok(f(draft)),
            _ => Err(FfiError::msg("draft requires thinking mode")),
        }
    }
}

fn open_memory(path: &Path) -> Result<MemoryDb, millet_core::MemoryError> {
    if path.exists() {
        MemoryDb::open(path)
    } else {
        MemoryDb::create(path)
    }
}

fn policy_from_hosts(hosts: &[String]) -> Result<NetworkPolicy, FfiError> {
    if hosts.is_empty() {
        return Ok(NetworkPolicy::Disabled);
    }
    let mut domains = Vec::with_capacity(hosts.len());
    for host in hosts {
        let domain = Domain::new(host).ok_or_else(|| FfiError::msg(format!("bad host: {host}")))?;
        domains.push(domain);
    }
    Ok(NetworkPolicy::ExplicitAllow(domains))
}

fn net_label(policy: &NetworkPolicy) -> String {
    match policy {
        NetworkPolicy::Disabled => "disabled".into(),
        NetworkPolicy::ExplicitAllow(domains) => format!(
            "allow:{}",
            domains
                .iter()
                .map(Domain::as_str)
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn plan_info(plan: &Plan) -> PlanInfo {
    PlanInfo {
        origin: match plan.origin() {
            Origin::Manual => "manual".into(),
            Origin::Crystal(id) => format!("crystal:{id}"),
            Origin::Model => "model".into(),
        },
        tokens: plan.tokens(),
        intent: plan.intent().map(str::to_owned),
        steps: plan
            .steps()
            .iter()
            .enumerate()
            .map(|(i, step)| step_info(i as u32, step))
            .collect(),
    }
}

fn step_info(index: u32, step: &Step) -> StepInfo {
    StepInfo {
        index,
        command: step.command().to_owned(),
        access: match step.access() {
            Access::ReadOnly => "ro".into(),
            Access::Writes(paths) => format!(
                "rw:{}",
                paths
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Access::Unconfined => "raw".into(),
        },
    }
}

fn entry_out(entry: &AuditEntry) -> CommandOutput {
    CommandOutput {
        exit_code: entry.exit_code,
        stdout: String::from_utf8_lossy(&entry.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&entry.stderr).into_owned(),
        timed_out: entry.timed_out,
        command: entry.command.clone(),
    }
}

fn format_learned(learned: &Result<Learned, millet_core::MemoryError>) -> String {
    match learned {
        Ok(Learned::Nothing) => "nothing".into(),
        Ok(Learned::Crystallized(id)) => format!("crystallized:{id}"),
        Ok(Learned::Reinforced(id)) => format!("reinforced:{id}"),
        Ok(Learned::Penalized(id)) => format!("penalized:{id}"),
        Err(e) => format!("error:{e:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_observe_whoami() {
        let path = std::env::temp_dir().join(format!(
            "millet-ffi-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let session = MilletSession::create(path.display().to_string(), Vec::new()).unwrap();
        let out = session.observe("whoami".into()).unwrap();
        assert_eq!(out.exit_code, Some(0));
        assert!(!out.stdout.is_empty());
        let st = session.status().unwrap();
        assert_eq!(st.mode, "thinking");
        assert_eq!(st.network, "disabled");
        assert_eq!(st.slm, "off");
        assert!(matches!(
            session.fetch("http://example.com/".into()).unwrap_err(),
            FfiError::Message { .. }
        ));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn allowlisted_session_reports_network() {
        let path = std::env::temp_dir().join(format!(
            "millet-ffi-allow-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let session =
            MilletSession::create(path.display().to_string(), vec!["docs.rs".into()]).unwrap();
        assert_eq!(session.status().unwrap().network, "allow:docs.rs");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn runtime_allow_and_deny() {
        let path = std::env::temp_dir().join(format!(
            "millet-ffi-runtime-allow-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let session = MilletSession::create(path.display().to_string(), Vec::new()).unwrap();
        assert_eq!(session.status().unwrap().network, "disabled");
        assert_eq!(
            session.allow_host("docs.rs".into()).unwrap(),
            "allow:docs.rs"
        );
        assert_eq!(session.disable_network().unwrap(), "disabled");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn load_slm_enables_model_flag() {
        let dir = std::env::temp_dir().join(format!("millet-ffi-slm-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("t.db");
        let tok = dir.join("tokenizer.mltk");
        let weights = dir.join("model.mlnn");
        let _ = std::fs::remove_file(&db);
        let model = millet_core::train_bpe(["whoami", "ls /tmp"].iter().copied(), 4096).unwrap();
        let tokenizer = Tokenizer::new(model);
        tokenizer.save(&tok).unwrap();
        MicroSsmLm::stub(millet_core::ModelConfig {
            d_model: 8,
            n_layer: 1,
            vocab_size: tokenizer.model().vocab.capacity(),
        })
        .unwrap()
        .save(&weights)
        .unwrap();

        let session = MilletSession::create(db.display().to_string(), Vec::new()).unwrap();
        assert_eq!(session.status().unwrap().slm, "off");
        session
            .load_slm(tok.display().to_string(), weights.display().to_string())
            .unwrap();
        assert_eq!(session.status().unwrap().slm, "on");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
