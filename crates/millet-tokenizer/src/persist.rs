use crate::bpe::{BpeModel, Tokenizer};
use crate::vocab::{Vocab, VocabError, MAX_VOCAB, MIN_VOCAB};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

pub const MAGIC: &[u8; 4] = b"MLTK";
pub const VERSION: u32 = 1;

#[derive(Debug)]
pub enum PersistError {
    Io(io::Error),
    Vocab(VocabError),
    BadMagic,
    BadVersion,
    Corrupt,
}

impl From<io::Error> for PersistError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<VocabError> for PersistError {
    fn from(value: VocabError) -> Self {
        Self::Vocab(value)
    }
}

impl Tokenizer {
    pub fn save(&self, path: &Path) -> Result<(), PersistError> {
        self.model().save(path)
    }

    pub fn load(path: &Path) -> Result<Self, PersistError> {
        Ok(Self::new(BpeModel::load(path)?))
    }
}

impl BpeModel {
    pub fn save(&self, path: &Path) -> Result<(), PersistError> {
        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(self.vocab.capacity() as u32).to_le_bytes());
        out.extend_from_slice(&(self.vocab.len() as u32).to_le_bytes());
        for id in 0..self.vocab.len() {
            let token = self.vocab.token(id as u16).map_err(PersistError::from)?;
            write_str(&mut out, token)?;
        }
        out.extend_from_slice(&(self.merges().len() as u32).to_le_bytes());
        for (a, b) in self.merges() {
            write_str(&mut out, a)?;
            write_str(&mut out, b)?;
        }
        let mut file = fs::File::create(path)?;
        file.write_all(&out)?;
        file.sync_all()?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, PersistError> {
        let bytes = fs::read(path)?;
        if bytes.len() < 16 || &bytes[0..4] != MAGIC {
            return Err(PersistError::BadMagic);
        }
        let version = u32::from_le_bytes(bytes[4..8].try_into().map_err(|_| PersistError::Corrupt)?);
        if version != VERSION {
            return Err(PersistError::BadVersion);
        }
        let capacity = u32::from_le_bytes(bytes[8..12].try_into().map_err(|_| PersistError::Corrupt)?) as usize;
        let vocab_len = u32::from_le_bytes(bytes[12..16].try_into().map_err(|_| PersistError::Corrupt)?) as usize;
        if !(MIN_VOCAB..=MAX_VOCAB).contains(&capacity) || vocab_len > capacity {
            return Err(PersistError::Corrupt);
        }
        let mut ofs = 16usize;
        let mut vocab = Vocab::with_capacity(capacity)?;
        for _ in 0..vocab_len {
            let token = read_str(&bytes, &mut ofs)?;
            // Specials already inserted; subsequent inserts fill the rest.
            let _ = vocab.insert(token)?;
        }
        if vocab.len() != vocab_len {
            return Err(PersistError::Corrupt);
        }
        let merge_count = read_u32(&bytes, &mut ofs)? as usize;
        let mut merges = Vec::with_capacity(merge_count);
        for _ in 0..merge_count {
            let a = read_str(&bytes, &mut ofs)?;
            let b = read_str(&bytes, &mut ofs)?;
            merges.push((a, b));
        }
        if ofs != bytes.len() {
            return Err(PersistError::Corrupt);
        }
        Ok(Self::from_parts(vocab, merges))
    }
}

fn write_str(out: &mut Vec<u8>, s: &str) -> Result<(), PersistError> {
    let bytes = s.as_bytes();
    if bytes.len() > u16::MAX as usize {
        return Err(PersistError::Corrupt);
    }
    out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_u32(bytes: &[u8], ofs: &mut usize) -> Result<u32, PersistError> {
    let chunk = bytes
        .get(*ofs..*ofs + 4)
        .ok_or(PersistError::Corrupt)?;
    *ofs += 4;
    Ok(u32::from_le_bytes(
        chunk.try_into().map_err(|_| PersistError::Corrupt)?,
    ))
}

fn read_str(bytes: &[u8], ofs: &mut usize) -> Result<String, PersistError> {
    let chunk = bytes
        .get(*ofs..*ofs + 2)
        .ok_or(PersistError::Corrupt)?;
    let len = u16::from_le_bytes(chunk.try_into().map_err(|_| PersistError::Corrupt)?) as usize;
    *ofs += 2;
    let data = bytes.get(*ofs..*ofs + len).ok_or(PersistError::Corrupt)?;
    *ofs += len;
    String::from_utf8(data.to_vec()).map_err(|_| PersistError::Corrupt)
}
