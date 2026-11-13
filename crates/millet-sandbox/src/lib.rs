#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(any(unix, windows))]
mod capture;
mod command;
#[cfg(any(target_os = "linux", target_os = "android"))]
mod linux;
mod policy;
mod resolve;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

pub use command::{CommandError, CommandSpec, ReadOnlyCommand};
pub use policy::{FsAccess, Isolation, Limits, Output, Policy, SandboxError};

#[cfg(unix)]
use unix::spawn;
#[cfg(windows)]
use windows::spawn;

#[cfg(not(any(unix, windows)))]
fn spawn(_: &std::path::Path, _: &[String], _: &Policy) -> Result<Output, SandboxError> {
    Err(SandboxError::IsolationUnavailable)
}

pub fn run_read_only(cmd: &ReadOnlyCommand, limits: Limits) -> Result<Output, SandboxError> {
    let spec = cmd.spec();
    let program = resolve::system(spec.program())
        .ok_or_else(|| SandboxError::NotFound(spec.program().to_owned()))?;
    let policy = Policy {
        limits,
        ..Policy::read_only()
    };
    spawn(&program, spec.args(), &policy)
}

pub fn run(spec: &CommandSpec, policy: &Policy) -> Result<Output, SandboxError> {
    let program = resolve::any(spec.program())
        .ok_or_else(|| SandboxError::NotFound(spec.program().to_owned()))?;
    spawn(&program, spec.args(), policy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::{Duration, Instant};

    fn shell(script: &str) -> CommandSpec {
        if cfg!(windows) {
            CommandSpec::new("cmd", ["/c", script]).unwrap()
        } else {
            CommandSpec::new("sh", ["-c", script]).unwrap()
        }
    }

    fn policy(fs: FsAccess) -> Policy {
        Policy {
            fs,
            network: true,
            strict: false,
            limits: Limits::default(),
        }
    }

    fn write_attempt(fs: FsAccess, file: &Path) -> Output {
        run(&shell(&format!("echo x>{}", file.display())), &policy(fs)).unwrap()
    }

    #[test]
    fn allowlist_gates_read_only_commands() {
        assert!(ReadOnlyCommand::parse("uname -a").is_ok());
        assert!(ReadOnlyCommand::parse("ls -la /tmp").is_ok());
        assert!(ReadOnlyCommand::parse("date +%s").is_ok());
        let denied = [
            ("rm -rf /tmp/x", CommandError::NotReadOnly),
            ("/bin/ls", CommandError::NotReadOnly),
            ("ls; rm x", CommandError::ShellSyntax),
            ("cat a > b", CommandError::ShellSyntax),
            ("cat 'a", CommandError::ShellSyntax),
            ("hostname evil", CommandError::Argument),
            ("date -s 2020-01-01", CommandError::Argument),
            ("  ", CommandError::Empty),
        ];
        for (line, error) in denied {
            assert_eq!(ReadOnlyCommand::parse(line), Err(error), "{line}");
        }
    }

    #[test]
    fn parse_keeps_quoted_words() {
        let spec = CommandSpec::parse("cat 'my file.txt' \"\"").unwrap();
        assert_eq!(spec.program(), "cat");
        assert_eq!(spec.args(), ["my file.txt", ""]);
    }

    #[test]
    fn read_only_run_captures_output() {
        let cmd = ReadOnlyCommand::parse("whoami").unwrap();
        let out = run_read_only(&cmd, Limits::default()).unwrap();
        assert_eq!(out.exit_code, Some(0));
        assert!(!out.stdout.is_empty());
        assert!(!out.timed_out && !out.truncated);
    }

    #[test]
    fn output_is_capped() {
        let cmd = ReadOnlyCommand::parse("whoami").unwrap();
        let limits = Limits {
            max_output: 2,
            ..Limits::default()
        };
        let out = run_read_only(&cmd, limits).unwrap();
        assert_eq!(out.stdout.len(), 2);
        assert!(out.truncated);
    }

    #[test]
    fn read_only_policy_blocks_writes() {
        let file = std::env::temp_dir().join(format!("millet-sandbox-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);

        let out = write_attempt(FsAccess::ReadOnly, &file);
        if out.isolation.fs {
            assert!(!file.exists());
            assert_ne!(out.exit_code, Some(0));
        }
        let _ = std::fs::remove_file(&file);

        write_attempt(FsAccess::Unrestricted, &file);
        assert!(file.exists());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn timeout_kills_process_tree() {
        let spec = shell(if cfg!(windows) {
            "ping -n 30 127.0.0.1"
        } else {
            "sleep 30"
        });
        let mut policy = policy(FsAccess::Unrestricted);
        policy.limits.timeout = Duration::from_millis(300);
        let start = Instant::now();
        let out = run(&spec, &policy).unwrap();
        assert!(out.timed_out);
        assert_eq!(out.exit_code, None);
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn missing_program_is_reported() {
        let spec = CommandSpec::new("millet-no-such-program", [""; 0]).unwrap();
        let result = run(&spec, &policy(FsAccess::Unrestricted));
        assert!(matches!(result, Err(SandboxError::NotFound(_))));
    }

    #[cfg(windows)]
    #[test]
    fn read_only_runs_at_low_integrity() {
        let cmd = ReadOnlyCommand::parse("whoami /groups").unwrap();
        let out = run_read_only(&cmd, Limits::default()).unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("S-1-16-4096"));
        assert!(out.isolation.fs && out.isolation.privileges);
    }

    #[cfg(windows)]
    #[test]
    fn strict_rejects_unenforceable_network_block() {
        let policy = Policy {
            strict: true,
            ..Policy::read_only()
        };
        let result = run(&shell("ver"), &policy);
        assert!(matches!(result, Err(SandboxError::IsolationUnavailable)));
    }

    #[cfg(windows)]
    #[test]
    fn write_within_allows_root_and_blocks_outside() {
        let root = std::env::temp_dir().join(format!("millet-sandbox-win-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let inside = root.join("in.txt");
        let outside = std::env::temp_dir().join(format!("millet-sandbox-win-out-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&outside);

        let fs = FsAccess::WriteWithin(vec![root.clone()]);
        let allowed = write_attempt(fs.clone(), &inside);
        assert!(allowed.isolation.fs, "write-within should report OS fs isolation");
        assert!(inside.exists(), "write inside labeled root should succeed");

        let blocked = write_attempt(fs, &outside);
        assert!(
            !outside.exists() || blocked.exit_code != Some(0),
            "write outside root should fail under low integrity"
        );
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn write_within_missing_root_fails_closed() {
        let missing = std::env::temp_dir().join(format!(
            "millet-sandbox-missing-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&missing);
        let policy = Policy {
            fs: FsAccess::WriteWithin(vec![missing]),
            network: true,
            strict: false,
            limits: Limits::default(),
        };
        let result = run(&shell("ver"), &policy);
        assert!(result.is_err());
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn write_roots_confine_writes() {
        let root = std::env::temp_dir().join(format!("millet-sandbox-root-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let inside = root.join("in.txt");
        let outside = std::env::temp_dir().join(format!("millet-sandbox-out-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&outside);

        let fs = FsAccess::WriteWithin(vec![root.clone()]);
        let allowed = write_attempt(fs.clone(), &inside);
        let blocked = write_attempt(fs, &outside);
        assert!(inside.exists());
        if allowed.isolation.fs {
            assert!(!outside.exists());
            assert_ne!(blocked.exit_code, Some(0));
        }
        let _ = std::fs::remove_file(&outside);
        let _ = std::fs::remove_dir_all(&root);
    }
}
