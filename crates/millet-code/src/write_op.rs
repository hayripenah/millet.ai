use std::path::{Path, PathBuf};

pub const WRITE_PREFIX: &str = "millet:write ";

pub fn encode_write(path: &Path, body: &str) -> String {
    format!("{WRITE_PREFIX}{}\n{body}", path.display())
}

pub fn decode_write(command: &str) -> Option<(PathBuf, String)> {
    let rest = command.strip_prefix(WRITE_PREFIX)?;
    let (path, body) = rest.split_once('\n')?;
    let path = path.trim();
    if path.is_empty() || path.contains("..") {
        return None;
    }
    Some((PathBuf::from(path), body.to_owned()))
}

pub fn is_write_op(command: &str) -> bool {
    command.starts_with(WRITE_PREFIX)
}
