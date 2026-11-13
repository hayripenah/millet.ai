use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

const RAM_MAX: u64 = 64 * 1024 * 1024;

fn millet_bin() -> PathBuf {
    let root = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            path.pop();
            path.push("target");
            path
        });
    let mut path = root.join("release").join("millet");
    if cfg!(windows) {
        path.set_extension("exe");
    }
    path
}

fn ensure_release_cli() {
    if millet_bin().exists() {
        return;
    }
    let status = Command::new(env!("CARGO"))
        .args([
            "build",
            "-q",
            "--release",
            "-p",
            "millet-cli",
            "--message-format=short",
        ])
        .status()
        .expect("cargo");
    assert!(status.success());
}

#[cfg(windows)]
fn peak_rss_bytes(pid: u32) -> Option<u64> {
    use std::mem::MaybeUninit;
    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
    }
    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            size: u32,
        ) -> i32;
    }
    const QUERY_LIMITED: u32 = 0x1000;
    // SAFETY: OpenProcess returns an owned handle or null.
    let handle = unsafe { OpenProcess(QUERY_LIMITED, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let mut counters = MaybeUninit::<ProcessMemoryCounters>::zeroed();
    // SAFETY: handle is valid; counters is a writable ProcessMemoryCounters.
    let ok = unsafe {
        let ptr = counters.as_mut_ptr();
        (*ptr).cb = size_of::<ProcessMemoryCounters>() as u32;
        GetProcessMemoryInfo(handle, ptr, size_of::<ProcessMemoryCounters>() as u32)
    };
    // SAFETY: handle was opened by us.
    unsafe {
        CloseHandle(handle);
    }
    if ok == 0 {
        return None;
    }
    // SAFETY: GetProcessMemoryInfo initialized the struct.
    let counters = unsafe { counters.assume_init() };
    Some(counters.peak_working_set_size as u64)
}

#[cfg(unix)]
fn peak_rss_bytes(pid: u32) -> Option<u64> {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb * 1024);
        }
    }
    None
}

#[cfg(not(any(windows, unix)))]
fn peak_rss_bytes(_: u32) -> Option<u64> {
    None
}

#[test]
fn release_cli_repl_stays_under_64mb() {
    if std::env::var_os("MILLET_RELEASE_BUDGET").is_none() {
        eprintln!("skip ram budget: set MILLET_RELEASE_BUDGET=1 after release build");
        return;
    }
    ensure_release_cli();
    let bin = millet_bin();
    assert!(bin.exists(), "missing {}", bin.display());

    let db = std::env::temp_dir().join(format!(
        "millet-ram-{}-{}.db",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
    ));
    let _ = std::fs::remove_file(&db);

    let mut child = Command::new(&bin)
        .args(["--repl", "--db"])
        .arg(&db)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn millet");
    let pid = child.id();
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().expect("stdin");
        writeln!(stdin, "observe whoami").unwrap();
        writeln!(stdin, "status").unwrap();
        writeln!(stdin, "add whoami").unwrap();
        writeln!(stdin, "add whoami").unwrap();
        writeln!(stdin, "propose identity").unwrap();
        writeln!(stdin, "quit").unwrap();
    }

    let mut peak = 0u64;
    for _ in 0..200 {
        if let Some(rss) = peak_rss_bytes(pid) {
            peak = peak.max(rss);
        }
        match child.try_wait().expect("wait") {
            Some(_) => break,
            None => thread::sleep(Duration::from_millis(25)),
        }
    }
    let _ = child.wait();
    if let Some(rss) = peak_rss_bytes(pid) {
        peak = peak.max(rss);
    }
    let _ = std::fs::remove_file(&db);

    assert!(peak > 0, "could not sample process RSS");
    assert!(
        peak <= RAM_MAX,
        "millet CLI peak RSS {peak} bytes > 64 MiB"
    );
    eprintln!("millet CLI peak RSS: {peak} bytes OK");
}
