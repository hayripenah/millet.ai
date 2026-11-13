use std::io;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsAccess {
    ReadOnly,
    WriteWithin(Vec<PathBuf>),
    Unrestricted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub timeout: Duration,
    pub max_output: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(5),
            max_output: 64 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub fs: FsAccess,
    pub network: bool,
    pub strict: bool,
    pub limits: Limits,
}

impl Policy {
    pub fn read_only() -> Self {
        Self {
            fs: FsAccess::ReadOnly,
            network: false,
            strict: false,
            limits: Limits::default(),
        }
    }

    #[cfg_attr(not(any(unix, windows)), allow(dead_code))]
    pub(crate) fn enforce(&self, got: Isolation) -> Result<Isolation, SandboxError> {
        // Network fail-closed applies to ReadOnly observe paths; WriteWithin fails closed on fs only.
        let missing_fs = self.fs != FsAccess::Unrestricted && !got.fs;
        let missing_net =
            !self.network && !got.network && matches!(self.fs, FsAccess::ReadOnly);
        if self.strict && (missing_fs || missing_net) {
            Err(SandboxError::IsolationUnavailable)
        } else {
            Ok(got)
        }
    }
}

// Invariant: a field is true only when the OS itself enforces that restriction on the child.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Isolation {
    pub fs: bool,
    pub network: bool,
    pub privileges: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub truncated: bool,
    pub timed_out: bool,
    pub isolation: Isolation,
}

#[derive(Debug)]
pub enum SandboxError {
    NotFound(String),
    IsolationUnavailable,
    Io(io::Error),
}

impl From<io::Error> for SandboxError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}
