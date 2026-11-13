use crate::capture::capture;
use crate::policy::{Output, Policy, SandboxError};
use std::io;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(any(target_os = "linux", target_os = "android"))]
use crate::linux::harden;

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn harden(_: &mut Command, policy: &Policy) -> Result<crate::policy::Isolation, SandboxError> {
    policy.enforce(crate::policy::Isolation::default())
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

const SIGKILL: i32 = 9;

pub(crate) fn spawn(program: &Path, args: &[String], policy: &Policy) -> Result<Output, SandboxError> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let isolation = harden(&mut cmd, policy)?;
    let mut child = cmd.spawn()?;
    drop(cmd);

    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(io::Error::other("child pipes missing").into());
    };
    let out = capture(stdout, policy.limits.max_output);
    let err = capture(stderr, policy.limits.max_output);

    let deadline = Instant::now() + policy.limits.timeout;
    let mut pause = Duration::from_micros(200);
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            // SAFETY: the child is unreaped, so its pid still names the process group made by process_group(0).
            unsafe { kill(-(child.id() as i32), SIGKILL) };
            break child.wait()?;
        }
        thread::sleep(pause);
        pause = (pause * 2).min(Duration::from_millis(2));
    };

    let (out, err) = (out.finish(), err.finish());
    Ok(Output {
        exit_code: if timed_out { None } else { status.code() },
        stdout: out.bytes,
        stderr: err.bytes,
        truncated: out.truncated || err.truncated,
        timed_out,
        isolation,
    })
}
