use std::path::PathBuf;

const CLI_MAX: u64 = 12 * 1024 * 1024;
const GUI_MAX: u64 = 20 * 1024 * 1024;

fn target_bin(name: &str) -> PathBuf {
    let root = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            path.pop();
            path.push("target");
            path
        });
    let mut path = root.join("release").join(name);
    if cfg!(windows) {
        path.set_extension("exe");
    }
    path
}

fn require_budget(name: &str, max: u64) {
    if std::env::var_os("MILLET_RELEASE_BUDGET").is_none() {
        eprintln!("skip {name}: set MILLET_RELEASE_BUDGET=1 after release build");
        return;
    }
    let path = target_bin(name);
    let size = std::fs::metadata(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .len();
    assert!(
        size <= max,
        "{} is {size} bytes (max {max})",
        path.display()
    );
    eprintln!("{}: {size} bytes OK", path.display());
}

#[test]
fn cli_release_binary_under_12mb() {
    require_budget("millet", CLI_MAX);
}

#[test]
fn desktop_release_binary_under_20mb() {
    require_budget("millet-desktop", GUI_MAX);
}
