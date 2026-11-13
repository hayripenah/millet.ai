use std::fs::File;
use std::io;
use std::path::Path;
use std::ptr::NonNull;
use std::slice;

#[derive(Debug)]
pub enum MmapError {
    Io(io::Error),
    Empty,
    MapFailed,
}

impl From<io::Error> for MmapError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

pub struct MappedWeights {
    ptr: NonNull<u8>,
    len: usize,
    #[cfg(windows)]
    mapping: *mut core::ffi::c_void,
    #[cfg(windows)]
    file: *mut core::ffi::c_void,
    #[cfg(unix)]
    _file: File,
}

// SAFETY: MappedWeights owns the mapping exclusively.
unsafe impl Send for MappedWeights {}
unsafe impl Sync for MappedWeights {}

impl MappedWeights {
    pub fn open(path: &Path) -> Result<Self, MmapError> {
        let file = File::open(path)?;
        let len = file.metadata()?.len() as usize;
        if len == 0 {
            return Err(MmapError::Empty);
        }
        #[cfg(windows)]
        {
            return Self::open_windows(file, len);
        }
        #[cfg(unix)]
        {
            return Self::open_unix(file, len);
        }
        #[cfg(not(any(windows, unix)))]
        {
            let _ = file;
            let _ = len;
            Err(MmapError::MapFailed)
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: mapping is live for Self lifetime; len from file size.
        unsafe { slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }

    #[cfg(windows)]
    fn open_windows(file: File, len: usize) -> Result<Self, MmapError> {
        use std::os::windows::io::IntoRawHandle;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateFileMappingW(
                h: *mut core::ffi::c_void,
                a: *mut core::ffi::c_void,
                protect: u32,
                hi: u32,
                lo: u32,
                name: *const u16,
            ) -> *mut core::ffi::c_void;
            fn MapViewOfFile(
                h: *mut core::ffi::c_void,
                access: u32,
                hi: u32,
                lo: u32,
                n: usize,
            ) -> *mut core::ffi::c_void;
            fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
        }
        const PAGE_READONLY: u32 = 0x02;
        const FILE_MAP_READ: u32 = 0x0004;
        let handle = file.into_raw_handle();
        let mapping = unsafe {
            CreateFileMappingW(handle, core::ptr::null_mut(), PAGE_READONLY, 0, 0, core::ptr::null())
        };
        if mapping.is_null() {
            unsafe {
                CloseHandle(handle);
            }
            return Err(MmapError::MapFailed);
        }
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, len) };
        if view.is_null() {
            unsafe {
                CloseHandle(mapping);
                CloseHandle(handle);
            }
            return Err(MmapError::MapFailed);
        }
        Ok(Self {
            ptr: NonNull::new(view as *mut u8).ok_or(MmapError::MapFailed)?,
            len,
            mapping,
            file: handle,
        })
    }

    #[cfg(unix)]
    fn open_unix(file: File, len: usize) -> Result<Self, MmapError> {
        use std::os::fd::AsRawFd;
        unsafe extern "C" {
            fn mmap(
                addr: *mut core::ffi::c_void,
                len: usize,
                prot: i32,
                flags: i32,
                fd: i32,
                offset: i64,
            ) -> *mut core::ffi::c_void;
        }
        const PROT_READ: i32 = 1;
        const MAP_PRIVATE: i32 = 2;
        const MAP_FAILED: usize = usize::MAX;
        let ptr = unsafe {
            mmap(
                core::ptr::null_mut(),
                len,
                PROT_READ,
                MAP_PRIVATE,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr as usize == MAP_FAILED {
            return Err(MmapError::MapFailed);
        }
        Ok(Self {
            ptr: NonNull::new(ptr as *mut u8).ok_or(MmapError::MapFailed)?,
            len,
            _file: file,
        })
    }
}

impl Drop for MappedWeights {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn UnmapViewOfFile(p: *mut core::ffi::c_void) -> i32;
                fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
            }
            unsafe {
                UnmapViewOfFile(self.ptr.as_ptr() as *mut core::ffi::c_void);
                CloseHandle(self.mapping);
                CloseHandle(self.file);
            }
        }
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn munmap(addr: *mut core::ffi::c_void, len: usize) -> i32;
            }
            unsafe {
                munmap(self.ptr.as_ptr() as *mut core::ffi::c_void, self.len);
            }
        }
    }
}
