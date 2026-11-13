use std::path::{Path, PathBuf};

// Read-only commands resolve only from OS system directories, never from PATH or the cwd.
pub(crate) fn system(program: &str) -> Option<PathBuf> {
    system_dirs()
        .into_iter()
        .map(|dir| dir.join(file_name(program)))
        .find(|path| path.is_file())
}

pub(crate) fn any(program: &str) -> Option<PathBuf> {
    let has_dir = Path::new(program)
        .parent()
        .is_some_and(|parent| !parent.as_os_str().is_empty());
    if has_dir {
        let path = file_name(program);
        return path.is_file().then_some(path);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(file_name(program)))
        .find(|path| path.is_file())
}

fn file_name(program: &str) -> PathBuf {
    let mut path = PathBuf::from(program);
    if cfg!(windows) && path.extension().is_none() {
        path.set_extension("exe");
    }
    path
}

#[cfg(unix)]
fn system_dirs() -> Vec<PathBuf> {
    ["/usr/bin", "/bin", "/usr/sbin", "/sbin", "/system/bin"]
        .iter()
        .map(PathBuf::from)
        .collect()
}

#[cfg(windows)]
fn system_dirs() -> Vec<PathBuf> {
    crate::windows::system_directory().into_iter().collect()
}

#[cfg(not(any(unix, windows)))]
fn system_dirs() -> Vec<PathBuf> {
    Vec::new()
}
