use crate::policy::{FsAccess, Isolation, Policy, SandboxError};
use std::ffi::{c_int, c_long, c_ulong, c_void};
use std::fs::OpenOptions;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::Command;

unsafe extern "C" {
    fn syscall(number: c_long, ...) -> c_long;
    fn prctl(option: c_int, ...) -> c_int;
}

const LANDLOCK_SYSCALLS: bool = cfg!(any(
    target_arch = "x86_64",
    target_arch = "aarch64",
    target_arch = "arm",
    target_arch = "x86",
    target_arch = "riscv64"
));
const SYS_LANDLOCK_CREATE_RULESET: c_long = 444;
const SYS_LANDLOCK_ADD_RULE: c_long = 445;
const SYS_LANDLOCK_RESTRICT_SELF: c_long = 446;
const LANDLOCK_CREATE_RULESET_VERSION: c_ulong = 1;
const LANDLOCK_RULE_PATH_BENEATH: c_long = 1;

const FS_WRITE_FILE: u64 = 1 << 1;
const FS_REMOVE_AND_MAKE: u64 = 0x1FF0;
const FS_REFER: u64 = 1 << 13;
const FS_TRUNCATE: u64 = 1 << 14;

const O_PATH: i32 = 0o10000000;
const PR_SET_SECCOMP: c_int = 22;
const PR_SET_NO_NEW_PRIVS: c_int = 38;
const SECCOMP_MODE_FILTER: c_ulong = 2;

const BPF_LD_W_ABS: u16 = 0x20;
const BPF_JEQ_K: u16 = 0x15;
const BPF_JGE_K: u16 = 0x35;
const BPF_RET_K: u16 = 0x06;
const RET_ALLOW: u32 = 0x7FFF_0000;
const RET_EPERM: u32 = 0x0005_0001;
const RET_KILL_PROCESS: u32 = 0x8000_0000;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

#[repr(C)]
struct SockFprog {
    len: u16,
    filter: *const SockFilter,
}

#[allow(dead_code)]
struct Arch {
    audit: u32,
    x32: bool,
    socket: u32,
    privileged: &'static [u32],
}

// ptrace, pivot_root, chroot, settimeofday, mount, umount2, swapon, swapoff, reboot, sethostname,
// setdomainname, init_module, delete_module, clock_settime, kexec_load, finit_module
#[cfg(target_arch = "x86_64")]
const ARCH: Option<Arch> = Some(Arch {
    audit: 0xC000_003E,
    x32: true,
    socket: 41,
    privileged: &[101, 155, 161, 164, 165, 166, 167, 168, 169, 170, 171, 175, 176, 227, 246, 313],
});

#[cfg(target_arch = "aarch64")]
const ARCH: Option<Arch> = Some(Arch {
    audit: 0xC000_00B7,
    x32: false,
    socket: 198,
    privileged: &[117, 41, 51, 170, 40, 39, 224, 225, 142, 161, 162, 105, 106, 112, 104, 273],
});

#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const ARCH: Option<Arch> = None;

fn landlock_abi() -> Option<u32> {
    if !LANDLOCK_SYSCALLS {
        return None;
    }
    // SAFETY: a null attr with size 0 and the VERSION flag is a side-effect-free probe.
    let abi = unsafe {
        syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            std::ptr::null::<c_void>(),
            0 as c_ulong,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    (abi > 0).then_some(abi as u32)
}

fn ruleset(fs: &FsAccess, abi: u32) -> io::Result<OwnedFd> {
    let mut handled = FS_WRITE_FILE | FS_REMOVE_AND_MAKE;
    if abi >= 2 {
        handled |= FS_REFER;
    }
    if abi >= 3 {
        handled |= FS_TRUNCATE;
    }
    let attr = RulesetAttr {
        handled_access_fs: handled,
    };
    // SAFETY: attr outlives the call and the size matches its layout.
    let fd = unsafe {
        syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            &attr as *const RulesetAttr,
            size_of::<RulesetAttr>() as c_ulong,
            0 as c_ulong,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: fd is a fresh descriptor that nothing else owns.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };

    if let FsAccess::WriteWithin(roots) = fs {
        for root in roots {
            let node = OpenOptions::new().read(true).custom_flags(O_PATH).open(root)?;
            let allowed = if node.metadata()?.is_dir() {
                handled
            } else {
                handled & (FS_WRITE_FILE | FS_TRUNCATE)
            };
            let rule = PathBeneathAttr {
                allowed_access: allowed,
                parent_fd: node.as_raw_fd(),
            };
            // SAFETY: rule and both descriptors stay valid for the duration of the call.
            let rc = unsafe {
                syscall(
                    SYS_LANDLOCK_ADD_RULE,
                    fd.as_raw_fd() as c_long,
                    LANDLOCK_RULE_PATH_BENEATH,
                    &rule as *const PathBeneathAttr,
                    0 as c_ulong,
                )
            };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    Ok(fd)
}

fn stmt(code: u16, k: u32) -> SockFilter {
    SockFilter { code, jt: 0, jf: 0, k }
}

fn deny(code: u16, k: u32) -> [SockFilter; 2] {
    [SockFilter { code, jt: 0, jf: 1, k }, stmt(BPF_RET_K, RET_EPERM)]
}

fn seccomp_filter(arch: &Arch, policy: &Policy) -> Vec<SockFilter> {
    let mut denied = Vec::new();
    if policy.fs == FsAccess::ReadOnly {
        denied.extend_from_slice(arch.privileged);
    }
    if !policy.network {
        denied.push(arch.socket);
    }
    if denied.is_empty() {
        return Vec::new();
    }
    let mut prog = vec![
        stmt(BPF_LD_W_ABS, 4),
        SockFilter { code: BPF_JEQ_K, jt: 1, jf: 0, k: arch.audit },
        stmt(BPF_RET_K, RET_KILL_PROCESS),
        stmt(BPF_LD_W_ABS, 0),
    ];
    if arch.x32 {
        prog.extend(deny(BPF_JGE_K, 0x4000_0000));
    }
    for nr in denied {
        prog.extend(deny(BPF_JEQ_K, nr));
    }
    prog.push(stmt(BPF_RET_K, RET_ALLOW));
    prog
}

pub(crate) fn harden(cmd: &mut Command, policy: &Policy) -> Result<Isolation, SandboxError> {
    let ruleset = match (&policy.fs, landlock_abi()) {
        (FsAccess::Unrestricted, _) | (_, None) => None,
        (fs, Some(abi)) => Some(ruleset(fs, abi)?),
    };
    let filter = ARCH
        .as_ref()
        .map(|arch| seccomp_filter(arch, policy))
        .unwrap_or_default();
    let isolation = policy.enforce(Isolation {
        fs: ruleset.is_some(),
        network: !policy.network && !filter.is_empty(),
        privileges: ruleset.is_some() || !filter.is_empty(),
    })?;
    if !isolation.privileges {
        return Ok(isolation);
    }

    // SAFETY: the hook only issues syscalls on state built before fork; it never allocates or locks.
    unsafe {
        cmd.pre_exec(move || {
            let zero = 0 as c_ulong;
            if prctl(PR_SET_NO_NEW_PRIVS, 1 as c_ulong, zero, zero, zero) != 0 {
                return Err(io::Error::last_os_error());
            }
            if let Some(fd) = &ruleset {
                if syscall(SYS_LANDLOCK_RESTRICT_SELF, fd.as_raw_fd() as c_long, zero) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            if !filter.is_empty() {
                let prog = SockFprog {
                    len: filter.len() as u16,
                    filter: filter.as_ptr(),
                };
                if prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &prog as *const SockFprog) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    Ok(isolation)
}
