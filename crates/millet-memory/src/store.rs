use crate::crystal::{SkillCrystal, StepTemplate};
use crate::episode::{Episode, Feedback};
use crate::quant::{QuantError, QuantVec};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::slice;

pub const MAGIC: &[u8; 4] = b"MLDB";
pub const VERSION: u32 = 1;

#[derive(Debug)]
pub enum MemoryError {
    Io(std::io::Error),
    BadMagic,
    BadVersion,
    Corrupt,
    Quant(QuantError),
    MapFailed,
}

impl From<std::io::Error> for MemoryError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<QuantError> for MemoryError {
    fn from(value: QuantError) -> Self {
        Self::Quant(value)
    }
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub id: u64,
    pub name: String,
    pub score: f32,
}

pub struct MemoryDb {
    path: PathBuf,
    episodes: Vec<Episode>,
    crystals: Vec<SkillCrystal>,
    dirty: bool,
    map: Option<MappedFile>,
}

impl MemoryDb {
    pub fn create(path: &Path) -> Result<Self, MemoryError> {
        let mut db = Self {
            path: path.to_path_buf(),
            episodes: Vec::new(),
            crystals: Vec::new(),
            dirty: true,
            map: None,
        };
        db.flush()?;
        Ok(db)
    }

    pub fn open(path: &Path) -> Result<Self, MemoryError> {
        let map = MappedFile::open(path)?;
        let (episodes, crystals) = parse_bytes(map.as_bytes())?;
        Ok(Self {
            path: path.to_path_buf(),
            episodes,
            crystals,
            dirty: false,
            map: Some(map),
        })
    }

    pub fn episodes(&self) -> &[Episode] {
        &self.episodes
    }

    pub fn crystals(&self) -> &[SkillCrystal] {
        &self.crystals
    }

    pub fn put_episode(&mut self, episode: Episode) -> Result<(), MemoryError> {
        self.ensure_writable()?;
        self.episodes.push(episode);
        self.dirty = true;
        Ok(())
    }

    pub fn evict_episodes(&mut self, keep: usize) -> Result<(), MemoryError> {
        self.ensure_writable()?;
        if self.episodes.len() > keep {
            let drop_n = self.episodes.len() - keep;
            self.episodes.drain(0..drop_n);
            self.dirty = true;
        }
        Ok(())
    }

    pub fn put_crystal(&mut self, crystal: SkillCrystal) -> Result<(), MemoryError> {
        self.ensure_writable()?;
        if let Some(existing) = self.crystals.iter_mut().find(|c| c.id == crystal.id) {
            *existing = crystal;
        } else {
            self.crystals.push(crystal);
        }
        self.dirty = true;
        Ok(())
    }

    pub fn search_crystals(&self, query: &QuantVec, top_k: usize) -> Result<Vec<SearchHit>, MemoryError> {
        let mut hits = Vec::new();
        for crystal in &self.crystals {
            let score = crystal.embedding.dot(query)?;
            hits.push(SearchHit {
                id: crystal.id,
                name: crystal.name.clone(),
                score,
            });
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
        if top_k == 0 {
            hits.clear();
        } else {
            hits.truncate(top_k);
        }
        Ok(hits)
    }

    pub fn flush(&mut self) -> Result<(), MemoryError> {
        if !self.dirty && self.path.exists() {
            return Ok(());
        }
        self.map = None;
        let bytes = serialize(&self.episodes, &self.crystals);
        let mut file = File::create(&self.path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        self.dirty = false;
        Ok(())
    }

    fn ensure_writable(&mut self) -> Result<(), MemoryError> {
        if self.map.is_some() {
            self.map = None;
        }
        Ok(())
    }
}

impl Drop for MemoryDb {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

fn serialize(episodes: &[Episode], crystals: &[SkillCrystal]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&VERSION.to_le_bytes());
    out.extend_from_slice(&(episodes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(crystals.len() as u32).to_le_bytes());
    for ep in episodes {
        write_episode(&mut out, ep);
    }
    for crystal in crystals {
        write_crystal(&mut out, crystal);
    }
    out
}

fn parse_bytes(bytes: &[u8]) -> Result<(Vec<Episode>, Vec<SkillCrystal>), MemoryError> {
    if bytes.len() < 16 || &bytes[0..4] != MAGIC {
        return Err(MemoryError::BadMagic);
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().map_err(|_| MemoryError::Corrupt)?);
    if version != VERSION {
        return Err(MemoryError::BadVersion);
    }
    let ep_n = u32::from_le_bytes(bytes[8..12].try_into().map_err(|_| MemoryError::Corrupt)?) as usize;
    let cr_n = u32::from_le_bytes(bytes[12..16].try_into().map_err(|_| MemoryError::Corrupt)?) as usize;
    let mut ofs = 16;
    let mut episodes = Vec::with_capacity(ep_n);
    for _ in 0..ep_n {
        episodes.push(read_episode(bytes, &mut ofs)?);
    }
    let mut crystals = Vec::with_capacity(cr_n);
    for _ in 0..cr_n {
        crystals.push(read_crystal(bytes, &mut ofs)?);
    }
    Ok((episodes, crystals))
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

fn read_str(bytes: &[u8], ofs: &mut usize) -> Result<String, MemoryError> {
    let len = u32::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 4)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    ) as usize;
    *ofs += 4;
    let slice = bytes.get(*ofs..*ofs + len).ok_or(MemoryError::Corrupt)?;
    *ofs += len;
    String::from_utf8(slice.to_vec()).map_err(|_| MemoryError::Corrupt)
}

fn write_quant(out: &mut Vec<u8>, q: &QuantVec) {
    out.extend_from_slice(&q.scale.to_le_bytes());
    out.extend_from_slice(&(q.data.len() as u32).to_le_bytes());
    for &v in &q.data {
        out.push(v as u8);
    }
}

fn read_quant(bytes: &[u8], ofs: &mut usize) -> Result<QuantVec, MemoryError> {
    let scale = f32::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 4)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    );
    *ofs += 4;
    let dim = u32::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 4)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    ) as usize;
    *ofs += 4;
    let slice = bytes.get(*ofs..*ofs + dim).ok_or(MemoryError::Corrupt)?;
    *ofs += dim;
    Ok(QuantVec {
        scale,
        data: slice.iter().map(|&b| b as i8).collect(),
    })
}

fn write_episode(out: &mut Vec<u8>, ep: &Episode) {
    out.extend_from_slice(&ep.id.to_le_bytes());
    write_str(out, &ep.command);
    out.extend_from_slice(&ep.exit_code.to_le_bytes());
    out.push(ep.feedback as u8);
    write_quant(out, &ep.embedding);
}

fn read_episode(bytes: &[u8], ofs: &mut usize) -> Result<Episode, MemoryError> {
    let id = u64::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 8)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    );
    *ofs += 8;
    let command = read_str(bytes, ofs)?;
    let exit_code = i32::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 4)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    );
    *ofs += 4;
    let feedback = Feedback::from_u8(*bytes.get(*ofs).ok_or(MemoryError::Corrupt)?);
    *ofs += 1;
    let embedding = read_quant(bytes, ofs)?;
    Ok(Episode {
        id,
        command,
        exit_code,
        feedback,
        embedding,
    })
}

fn write_crystal(out: &mut Vec<u8>, crystal: &SkillCrystal) {
    out.extend_from_slice(&crystal.id.to_le_bytes());
    write_str(out, &crystal.name);
    out.extend_from_slice(&(crystal.steps.len() as u32).to_le_bytes());
    for step in &crystal.steps {
        write_str(out, &step.command);
    }
    out.extend_from_slice(&crystal.success_count.to_le_bytes());
    write_quant(out, &crystal.embedding);
}

fn read_crystal(bytes: &[u8], ofs: &mut usize) -> Result<SkillCrystal, MemoryError> {
    let id = u64::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 8)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    );
    *ofs += 8;
    let name = read_str(bytes, ofs)?;
    let n_steps = u32::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 4)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    ) as usize;
    *ofs += 4;
    let mut steps = Vec::with_capacity(n_steps);
    for _ in 0..n_steps {
        steps.push(StepTemplate {
            command: read_str(bytes, ofs)?,
        });
    }
    let success_count = u32::from_le_bytes(
        bytes
            .get(*ofs..*ofs + 4)
            .ok_or(MemoryError::Corrupt)?
            .try_into()
            .map_err(|_| MemoryError::Corrupt)?,
    );
    *ofs += 4;
    let embedding = read_quant(bytes, ofs)?;
    Ok(SkillCrystal {
        id,
        name,
        steps,
        success_count,
        embedding,
    })
}

struct MappedFile {
    ptr: NonNull<u8>,
    len: usize,
    #[cfg(windows)]
    mapping: *mut core::ffi::c_void,
    #[cfg(windows)]
    file: *mut core::ffi::c_void,
    #[cfg(unix)]
    _file: File,
}

unsafe impl Send for MappedFile {}
unsafe impl Sync for MappedFile {}

impl MappedFile {
    fn open(path: &Path) -> Result<Self, MemoryError> {
        let file = File::open(path)?;
        let len = file.metadata()?.len() as usize;
        if len == 0 {
            return Err(MemoryError::Corrupt);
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
            Err(MemoryError::MapFailed)
        }
    }

    fn as_bytes(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.ptr.as_ptr(), self.len) }
    }

    #[cfg(windows)]
    fn open_windows(file: File, len: usize) -> Result<Self, MemoryError> {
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
            CreateFileMappingW(
                handle,
                core::ptr::null_mut(),
                PAGE_READONLY,
                0,
                0,
                core::ptr::null(),
            )
        };
        if mapping.is_null() {
            unsafe {
                CloseHandle(handle);
            }
            return Err(MemoryError::MapFailed);
        }
        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, len) };
        if view.is_null() {
            unsafe {
                CloseHandle(mapping);
                CloseHandle(handle);
            }
            return Err(MemoryError::MapFailed);
        }
        Ok(Self {
            ptr: NonNull::new(view as *mut u8).ok_or(MemoryError::MapFailed)?,
            len,
            mapping,
            file: handle,
        })
    }

    #[cfg(unix)]
    fn open_unix(file: File, len: usize) -> Result<Self, MemoryError> {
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
        if ptr as usize == usize::MAX {
            return Err(MemoryError::MapFailed);
        }
        Ok(Self {
            ptr: NonNull::new(ptr as *mut u8).ok_or(MemoryError::MapFailed)?,
            len,
            _file: file,
        })
    }
}

impl Drop for MappedFile {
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
