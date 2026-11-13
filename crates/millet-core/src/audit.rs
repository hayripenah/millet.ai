use millet_sandbox::Isolation;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const SNAPSHOT_MAX: u64 = 1 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Before {
    Missing,
    File(Vec<u8>),
    Unsaved,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    path: PathBuf,
    before: Before,
}

impl Snapshot {
    pub(crate) fn take(path: &Path) -> Self {
        let before = match fs::symlink_metadata(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Before::Missing,
            Ok(meta) if meta.is_file() && meta.len() <= SNAPSHOT_MAX => {
                fs::read(path).map(Before::File).unwrap_or(Before::Unsaved)
            }
            _ => Before::Unsaved,
        };
        Self {
            path: path.to_owned(),
            before,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn restorable(&self) -> bool {
        self.before != Before::Unsaved
    }

    pub(crate) fn restore(&self) -> bool {
        match &self.before {
            Before::Missing => match fs::remove_file(&self.path) {
                Ok(()) => true,
                Err(error) => error.kind() == ErrorKind::NotFound,
            },
            Before::File(bytes) => fs::write(&self.path, bytes).is_ok(),
            Before::Unsaved => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub command: String,
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
    pub isolation: Isolation,
    pub rollback: Vec<Snapshot>,
}

impl AuditEntry {
    pub fn success(&self) -> bool {
        self.exit_code == Some(0) && !self.timed_out
    }
}

#[derive(Debug, Default)]
pub struct AuditLog {
    pub(crate) entries: Vec<AuditEntry>,
}

impl AuditLog {
    pub fn entries(&self) -> &[AuditEntry] {
        &self.entries
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RollbackReport {
    pub restored: usize,
    pub failed: usize,
}
