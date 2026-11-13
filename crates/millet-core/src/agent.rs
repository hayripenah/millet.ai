use crate::policy::NetworkPolicy;

mod sealed {
    pub trait Sealed {}
}

pub trait Mode: sealed::Sealed {}

pub struct Thinking(());

pub struct Execution {
    plan: Plan,
    audit: AuditLog,
}

impl sealed::Sealed for Thinking {}
impl sealed::Sealed for Execution {}
impl Mode for Thinking {}
impl Mode for Execution {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    command: String,
}

impl Step {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
        }
    }

    pub fn command(&self) -> &str {
        &self.command
    }
}

// Invariant: only Agent<Thinking>::propose builds a Plan; not Clone, so one approval per plan.
#[derive(Debug)]
pub struct Plan {
    steps: Vec<Step>,
}

impl Plan {
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn approve(self) -> ApprovalToken {
        ApprovalToken(self)
    }
}

// Invariant: only constructible through Plan::approve.
#[derive(Debug)]
pub struct ApprovalToken(Plan);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub command: String,
    pub exit_code: i32,
}

#[derive(Debug, Default)]
pub struct AuditLog {
    entries: Vec<AuditEntry>,
}

impl AuditLog {
    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }
}

pub struct Agent<M: Mode> {
    policy: NetworkPolicy,
    mode: M,
}

impl<M: Mode> Agent<M> {
    pub fn policy(&self) -> &NetworkPolicy {
        &self.policy
    }
}

impl Agent<Thinking> {
    pub fn new(policy: NetworkPolicy) -> Self {
        Self {
            policy,
            mode: Thinking(()),
        }
    }

    pub fn propose(&self, steps: Vec<Step>) -> Plan {
        Plan { steps }
    }

    pub fn into_execution(self, approval_token: ApprovalToken) -> Agent<Execution> {
        Agent {
            policy: self.policy,
            mode: Execution {
                plan: approval_token.0,
                audit: AuditLog::default(),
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

    pub fn into_thinking(self) -> (Agent<Thinking>, AuditLog) {
        (Agent::new(self.policy), self.mode.audit)
    }
}
