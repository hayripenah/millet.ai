use crate::learn::Intent;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    ReadOnly,
    Writes(Vec<PathBuf>),
    Unconfined,
}

// Invariant: a step has no write access unless it declares paths or is explicitly unconfined.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    command: String,
    access: Access,
}

impl Step {
    pub fn new(command: impl Into<String>) -> Self {
        Self {
            command: command.into(),
            access: Access::ReadOnly,
        }
    }

    pub fn writes(mut self, path: impl Into<PathBuf>) -> Self {
        match &mut self.access {
            Access::Writes(paths) => paths.push(path.into()),
            _ => self.access = Access::Writes(vec![path.into()]),
        }
        self
    }

    pub fn unconfined(mut self) -> Self {
        self.access = Access::Unconfined;
        self
    }

    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn access(&self) -> &Access {
        &self.access
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Manual,
    Crystal(u64),
    Model,
}

// Invariant: only Agent<Thinking> builds a Plan; not Clone, so one approval per plan.
#[derive(Debug)]
pub struct Plan {
    pub(crate) intent: Option<Intent>,
    pub(crate) steps: Vec<Step>,
    pub(crate) origin: Origin,
    pub(crate) tokens: u32,
}

impl Plan {
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn intent(&self) -> Option<&str> {
        self.intent.as_ref().map(Intent::text)
    }

    pub fn origin(&self) -> Origin {
        self.origin
    }

    pub fn tokens(&self) -> u32 {
        self.tokens
    }

    pub fn approve(self) -> ApprovalToken {
        ApprovalToken(self)
    }
}

// Invariant: only constructible through Plan::approve.
#[derive(Debug)]
pub struct ApprovalToken(pub(crate) Plan);
