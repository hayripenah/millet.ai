use crate::capture::capture;
use crate::policy::{FsAccess, Isolation, Output, Policy, SandboxError};
use std::ffi::{c_void, OsStr, OsString};
use std::fs::File;
use std::io;
use std::marker::PhantomData;
use std::mem::zeroed;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

const TOKEN_ACCESS: u32 = 0x0001 | 0x0002 | 0x0008 | 0x0080;
const DISABLE_MAX_PRIVILEGE: u32 = 0x1;
const TOKEN_INTEGRITY_LEVEL: u32 = 25;
const SE_GROUP_INTEGRITY: u32 = 0x20;
const LOW_INTEGRITY_RID: u32 = 0x1000;
const HANDLE_FLAG_INHERIT: u32 = 0x1;
const STARTF_USESTDHANDLES: u32 = 0x100;
const CREATE_SUSPENDED: u32 = 0x4;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x0002_0002;
const WAIT_OBJECT_0: u32 = 0;
const WAIT_TIMEOUT: u32 = 0x102;
const JOB_EXTENDED_LIMIT_INFORMATION: u32 = 9;
const JOB_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
const LABEL_SECURITY_INFORMATION: u32 = 0x0000_0010;
const SE_FILE_OBJECT: u32 = 1;
const SDDL_REVISION_1: u32 = 1;

#[repr(C)]
struct SecurityAttributes {
    length: u32,
    descriptor: *mut c_void,
    inherit: i32,
}

#[repr(C)]
struct StartupInfo {
    cb: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    x: u32,
    y: u32,
    x_size: u32,
    y_size: u32,
    x_chars: u32,
    y_chars: u32,
    fill: u32,
    flags: u32,
    show_window: u16,
    reserved2_len: u16,
    reserved2: *mut u8,
    stdin: RawHandle,
    stdout: RawHandle,
    stderr: RawHandle,
}

#[repr(C)]
struct StartupInfoEx {
    base: StartupInfo,
    attributes: *mut c_void,
}

#[repr(C)]
struct ProcessInfo {
    process: RawHandle,
    thread: RawHandle,
    pid: u32,
    tid: u32,
}

#[repr(C)]
struct Sid {
    revision: u8,
    sub_count: u8,
    authority: [u8; 6],
    sub: [u32; 1],
}

#[repr(C)]
struct MandatoryLabel {
    sid: *const Sid,
    attributes: u32,
    storage: Sid,
}

#[repr(C)]
struct BasicLimits {
    per_process_time: i64,
    per_job_time: i64,
    flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active_processes: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}

#[repr(C)]
struct ExtendedLimits {
    basic: BasicLimits,
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> RawHandle;
    fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    fn CreatePipe(read: *mut RawHandle, write: *mut RawHandle, attrs: *const SecurityAttributes, size: u32) -> i32;
    fn SetHandleInformation(handle: RawHandle, mask: u32, flags: u32) -> i32;
    fn InitializeProcThreadAttributeList(list: *mut c_void, count: u32, flags: u32, size: *mut usize) -> i32;
    fn UpdateProcThreadAttribute(
        list: *mut c_void,
        flags: u32,
        attribute: usize,
        value: *const c_void,
        size: usize,
        previous: *mut c_void,
        return_size: *mut usize,
    ) -> i32;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn WaitForSingleObject(handle: RawHandle, millis: u32) -> u32;
    fn GetExitCodeProcess(process: RawHandle, code: *mut u32) -> i32;
    fn TerminateProcess(process: RawHandle, code: u32) -> i32;
    fn ResumeThread(thread: RawHandle) -> u32;
    fn CreateJobObjectW(attrs: *const SecurityAttributes, name: *const u16) -> RawHandle;
    fn SetInformationJobObject(job: RawHandle, class: u32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    fn TerminateJobObject(job: RawHandle, code: u32) -> i32;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: RawHandle, access: u32, token: *mut RawHandle) -> i32;
    fn CreateRestrictedToken(
        token: RawHandle,
        flags: u32,
        disable_count: u32,
        disable: *const c_void,
        delete_count: u32,
        delete: *const c_void,
        restrict_count: u32,
        restrict: *const c_void,
        new_token: *mut RawHandle,
    ) -> i32;
    fn SetTokenInformation(token: RawHandle, class: u32, info: *const c_void, len: u32) -> i32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
        sddl: *const u16,
        revision: u32,
        sd: *mut *mut c_void,
        size: *mut u32,
    ) -> i32;
    fn GetSecurityDescriptorSacl(
        sd: *mut c_void,
        present: *mut i32,
        sacl: *mut *mut c_void,
        defaulted: *mut i32,
    ) -> i32;
    fn GetNamedSecurityInfoW(
        path: *const u16,
        object_type: u32,
        info: u32,
        owner: *mut *mut c_void,
        group: *mut *mut c_void,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        sd: *mut *mut c_void,
    ) -> u32;
    fn SetNamedSecurityInfoW(
        path: *mut u16,
        object_type: u32,
        info: u32,
        owner: *mut c_void,
        group: *mut c_void,
        dacl: *mut c_void,
        sacl: *mut c_void,
    ) -> u32;
    fn LocalFree(mem: *mut c_void) -> *mut c_void;
    fn CreateProcessAsUserW(
        token: RawHandle,
        application: *const u16,
        command_line: *mut u16,
        process_attrs: *const SecurityAttributes,
        thread_attrs: *const SecurityAttributes,
        inherit: i32,
        flags: u32,
        environment: *const c_void,
        directory: *const u16,
        startup: *const StartupInfoEx,
        info: *mut ProcessInfo,
    ) -> i32;
}

fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub(crate) fn system_directory() -> Option<PathBuf> {
    let mut buf = [0u16; 260];
    // SAFETY: pointer and length describe a writable buffer.
    let len = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    (len > 0 && len < buf.len()).then(|| PathBuf::from(OsString::from_wide(&buf[..len])))
}

fn confined(fs: &FsAccess) -> bool {
    !matches!(fs, FsAccess::Unrestricted)
}

// Confined modes => low integrity + stripped privileges; WriteWithin roots are labeled Low so the child can write only there.
fn token(fs: &FsAccess) -> io::Result<OwnedHandle> {
    let mut raw = null_mut();
    // SAFETY: the out-pointer is valid and the current-process pseudo handle needs no cleanup.
    check(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_ACCESS, &mut raw) })?;
    // SAFETY: OpenProcessToken succeeded, so raw is a handle we exclusively own.
    let process_token = unsafe { OwnedHandle::from_raw_handle(raw) };

    let flags = if confined(fs) {
        DISABLE_MAX_PRIVILEGE
    } else {
        0
    };
    let mut raw = null_mut();
    // SAFETY: the source token is valid; empty SID/privilege lists are passed as null with count 0.
    check(unsafe {
        CreateRestrictedToken(process_token.as_raw_handle(), flags, 0, null(), 0, null(), 0, null(), &mut raw)
    })?;
    // SAFETY: CreateRestrictedToken succeeded, so raw is a handle we exclusively own.
    let token = unsafe { OwnedHandle::from_raw_handle(raw) };

    if confined(fs) {
        let mut label = MandatoryLabel {
            sid: null(),
            attributes: SE_GROUP_INTEGRITY,
            storage: Sid {
                revision: 1,
                sub_count: 1,
                authority: [0, 0, 0, 0, 0, 16],
                sub: [LOW_INTEGRITY_RID],
            },
        };
        label.sid = &label.storage;
        // SAFETY: label is not moved after taking the self-pointer and outlives the call.
        check(unsafe {
            SetTokenInformation(
                token.as_raw_handle(),
                TOKEN_INTEGRITY_LEVEL,
                (&label as *const MandatoryLabel).cast(),
                size_of::<MandatoryLabel>() as u32,
            )
        })?;
    }
    Ok(token)
}

struct LabeledRoot {
    path: Vec<u16>,
    previous: *mut c_void,
}

impl Drop for LabeledRoot {
    fn drop(&mut self) {
        if self.previous.is_null() {
            return;
        }
        let mut present = 0i32;
        let mut sacl = null_mut();
        let mut defaulted = 0i32;
        // SAFETY: previous is a LocalAlloc'd SD from GetNamedSecurityInfoW.
        let ok = unsafe {
            GetSecurityDescriptorSacl(self.previous, &mut present, &mut sacl, &mut defaulted) != 0
                && SetNamedSecurityInfoW(
                    self.path.as_mut_ptr(),
                    SE_FILE_OBJECT,
                    LABEL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    if present != 0 { sacl } else { null_mut() },
                ) == 0
        };
        let _ = ok;
        // SAFETY: previous was allocated by the Win32 security APIs.
        unsafe {
            LocalFree(self.previous);
        }
        self.previous = null_mut();
    }
}

// Temporarily marks WriteWithin roots as Low so a Low-IL child can write them; restores labels on drop.
fn label_write_roots(roots: &[PathBuf]) -> io::Result<Vec<LabeledRoot>> {
    let sddl: Vec<u16> = OsStr::new("S:(ML;;NW;;;LW)")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut low_sd = null_mut();
    // SAFETY: sddl is NUL-terminated; low_sd receives a LocalAlloc'd descriptor.
    check(unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut low_sd,
            null_mut(),
        )
    })?;
    let mut present = 0i32;
    let mut low_sacl = null_mut();
    let mut defaulted = 0i32;
    // SAFETY: low_sd is valid until LocalFree below; out-pointers are writable locals.
    let sacl_ok = unsafe {
        GetSecurityDescriptorSacl(low_sd, &mut present, &mut low_sacl, &mut defaulted)
    };
    if sacl_ok == 0 || present == 0 || low_sacl.is_null() {
        unsafe {
            LocalFree(low_sd);
        }
        return Err(io::Error::other("low integrity sacl missing"));
    }

    let mut labeled = Vec::with_capacity(roots.len());
    for root in roots {
        if !root.exists() {
            unsafe {
                LocalFree(low_sd);
            }
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("write root missing: {}", root.display()),
            ));
        }
        let mut path: Vec<u16> = root.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut previous = null_mut();
        // SAFETY: path is NUL-terminated; previous receives an owned security descriptor.
        let rc = unsafe {
            GetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut previous,
            )
        };
        if rc != 0 {
            unsafe {
                LocalFree(low_sd);
            }
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        // SAFETY: path is mutable NUL-terminated; low_sacl aliases low_sd for this call only.
        let rc = unsafe {
            SetNamedSecurityInfoW(
                path.as_mut_ptr(),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                null_mut(),
                low_sacl,
            )
        };
        if rc != 0 {
            unsafe {
                LocalFree(previous);
                LocalFree(low_sd);
            }
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        labeled.push(LabeledRoot { path, previous });
    }
    unsafe {
        LocalFree(low_sd);
    }
    Ok(labeled)
}

fn pipe() -> io::Result<(File, OwnedHandle)> {
    let attrs = SecurityAttributes {
        length: size_of::<SecurityAttributes>() as u32,
        descriptor: null_mut(),
        inherit: 1,
    };
    let (mut read, mut write) = (null_mut(), null_mut());
    // SAFETY: out-pointers and attributes are valid for the call.
    check(unsafe { CreatePipe(&mut read, &mut write, &attrs, 0) })?;
    // SAFETY: CreatePipe succeeded, so both handles are ours.
    let (read, write) = unsafe { (OwnedHandle::from_raw_handle(read), OwnedHandle::from_raw_handle(write)) };
    // SAFETY: read is a valid owned handle.
    check(unsafe { SetHandleInformation(read.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) })?;
    Ok((File::from(read), write))
}

// Invariant: the child inherits exactly the listed handles; the lifetime keeps that list alive.
struct AttributeList<'a> {
    buf: Vec<usize>,
    _handles: PhantomData<&'a [RawHandle]>,
}

impl<'a> AttributeList<'a> {
    fn inherit_only(handles: &'a [RawHandle]) -> io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: a null list only queries the required buffer size.
        unsafe { InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size) };
        let mut buf = vec![0usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: buf is pointer-aligned and at least `size` bytes.
        check(unsafe { InitializeProcThreadAttributeList(buf.as_mut_ptr().cast(), 1, 0, &mut size) })?;
        let mut list = Self {
            buf,
            _handles: PhantomData,
        };
        // SAFETY: the list is initialized and `handles` outlives it by the 'a bound.
        check(unsafe {
            UpdateProcThreadAttribute(
                list.ptr(),
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                handles.as_ptr().cast(),
                size_of_val(handles),
                null_mut(),
                null_mut(),
            )
        })?;
        Ok(list)
    }

    fn ptr(&mut self) -> *mut c_void {
        self.buf.as_mut_ptr().cast()
    }
}

impl Drop for AttributeList<'_> {
    fn drop(&mut self) {
        // SAFETY: Self is only built after InitializeProcThreadAttributeList succeeded on buf.
        unsafe { DeleteProcThreadAttributeList(self.ptr()) };
    }
}

fn quote(arg: &OsStr, line: &mut Vec<u16>) {
    const QUOTE: u16 = b'"' as u16;
    const SLASH: u16 = b'\\' as u16;
    let units: Vec<u16> = arg.encode_wide().collect();
    let plain = !units.is_empty()
        && !units.iter().any(|&u| u == b' ' as u16 || u == b'\t' as u16 || u == QUOTE);
    if plain {
        line.extend(units);
        return;
    }
    line.push(QUOTE);
    let mut slashes = 0;
    for unit in units {
        if unit == SLASH {
            slashes += 1;
        } else {
            if unit == QUOTE {
                line.extend(std::iter::repeat_n(SLASH, slashes + 1));
            }
            slashes = 0;
        }
        line.push(unit);
    }
    line.extend(std::iter::repeat_n(SLASH, slashes));
    line.push(QUOTE);
}

fn command_line(program: &Path, args: &[String]) -> Vec<u16> {
    let mut line = Vec::new();
    quote(program.as_os_str(), &mut line);
    for arg in args {
        line.push(b' ' as u16);
        quote(OsStr::new(arg), &mut line);
    }
    line.push(0);
    line
}

// Best effort: without a job, a timeout can only terminate the direct child.
fn job(process: &OwnedHandle) -> Option<OwnedHandle> {
    // SAFETY: null attributes and name create an anonymous job.
    let raw = unsafe { CreateJobObjectW(null(), null()) };
    if raw.is_null() {
        return None;
    }
    // SAFETY: raw is a fresh job handle we exclusively own.
    let job = unsafe { OwnedHandle::from_raw_handle(raw) };
    // SAFETY: all-zero is a valid JOBOBJECT_EXTENDED_LIMIT_INFORMATION.
    let mut limits: ExtendedLimits = unsafe { zeroed() };
    limits.basic.flags = JOB_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: limits matches the layout for this information class; both handles are valid.
    let ok = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JOB_EXTENDED_LIMIT_INFORMATION,
            (&limits as *const ExtendedLimits).cast(),
            size_of::<ExtendedLimits>() as u32,
        ) != 0
            && AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) != 0
    };
    ok.then_some(job)
}

pub(crate) fn spawn(program: &Path, args: &[String], policy: &Policy) -> Result<Output, SandboxError> {
    let write_labels = match &policy.fs {
        FsAccess::WriteWithin(roots) => Some(label_write_roots(roots)?),
        _ => None,
    };
    let isolation = policy.enforce(Isolation {
        fs: match &policy.fs {
            FsAccess::ReadOnly => true,
            FsAccess::WriteWithin(_) => write_labels.is_some(),
            FsAccess::Unrestricted => false,
        },
        network: false,
        privileges: confined(&policy.fs),
    })?;
    let token = token(&policy.fs)?;

    let stdin = File::open("NUL")?;
    // SAFETY: stdin is a valid owned handle.
    check(unsafe { SetHandleInformation(stdin.as_raw_handle(), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) })?;
    let (stdout, stdout_child) = pipe()?;
    let (stderr, stderr_child) = pipe()?;
    let inherited = [
        stdin.as_raw_handle(),
        stdout_child.as_raw_handle(),
        stderr_child.as_raw_handle(),
    ];
    let mut attributes = AttributeList::inherit_only(&inherited)?;

    let application: Vec<u16> = program.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut line = command_line(program, args);
    // SAFETY: all-zero is a valid STARTUPINFOEXW.
    let mut startup: StartupInfoEx = unsafe { zeroed() };
    startup.base.cb = size_of::<StartupInfoEx>() as u32;
    startup.base.flags = STARTF_USESTDHANDLES;
    startup.base.stdin = inherited[0];
    startup.base.stdout = inherited[1];
    startup.base.stderr = inherited[2];
    startup.attributes = attributes.ptr();
    let mut info = ProcessInfo {
        process: null_mut(),
        thread: null_mut(),
        pid: 0,
        tid: 0,
    };
    // SAFETY: every pointer refers to a live local; strings are NUL-terminated UTF-16.
    check(unsafe {
        CreateProcessAsUserW(
            token.as_raw_handle(),
            application.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_SUSPENDED | CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT,
            null(),
            null(),
            &startup,
            &mut info,
        )
    })?;
    // SAFETY: CreateProcessAsUserW succeeded, so both handles are ours.
    let (process, thread) =
        unsafe { (OwnedHandle::from_raw_handle(info.process), OwnedHandle::from_raw_handle(info.thread)) };
    drop((attributes, stdin, stdout_child, stderr_child));

    let job = job(&process);
    // SAFETY: thread is the suspended main thread of the child.
    unsafe { ResumeThread(thread.as_raw_handle()) };
    drop(thread);

    let out = capture(stdout, policy.limits.max_output);
    let err = capture(stderr, policy.limits.max_output);
    let millis = u32::try_from(policy.limits.timeout.as_millis())
        .unwrap_or(u32::MAX)
        .min(u32::MAX - 1);
    // SAFETY: process is a valid owned handle.
    let timed_out = match unsafe { WaitForSingleObject(process.as_raw_handle(), millis) } {
        WAIT_OBJECT_0 => false,
        WAIT_TIMEOUT => true,
        _ => return Err(io::Error::last_os_error().into()),
    };
    if timed_out {
        // SAFETY: both handles are valid and owned; termination is the timeout action.
        unsafe {
            match &job {
                Some(job) => TerminateJobObject(job.as_raw_handle(), 1),
                None => TerminateProcess(process.as_raw_handle(), 1),
            };
            WaitForSingleObject(process.as_raw_handle(), 5_000);
        }
    }
    let mut code = 0u32;
    // SAFETY: process is valid and code is a writable u32.
    check(unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) })?;
    drop(job);

    let (out, err) = (out.finish(), err.finish());
    drop(write_labels);
    Ok(Output {
        exit_code: if timed_out { None } else { Some(code as i32) },
        stdout: out.bytes,
        stderr: err.bytes,
        truncated: out.truncated || err.truncated,
        timed_out,
        isolation,
    })
}
