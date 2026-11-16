#![forbid(unsafe_code)]

mod write_op;

use millet_core::Step;
use std::path::{Path, PathBuf};

pub use write_op::{decode_write, encode_write, is_write_op};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeKind {
    CargoCheck { package: Option<String> },
    CargoTest { package: Option<String> },
    RustHello { path: PathBuf },
}

/// Named template ids available without LLM codegen.
pub const CRYSTAL_NAMES: &[&str] = &["cargo-check", "cargo-test", "rust-hello"];

/// Parse a free-form task into a coding plan (templates only — no LLM).
pub fn parse_task(text: &str) -> Option<CodeKind> {
    let norm = normalize(text);
    if norm.is_empty() {
        return None;
    }
    if looks_like_cargo_test(&norm) {
        return Some(CodeKind::CargoTest {
            package: extract_package(&norm),
        });
    }
    if looks_like_cargo_check(&norm) {
        return Some(CodeKind::CargoCheck {
            package: extract_package(&norm),
        });
    }
    if looks_like_rust_hello(&norm) {
        let path = extract_path(&norm).unwrap_or_else(|| PathBuf::from("scratch/hello_main.rs"));
        return Some(CodeKind::RustHello { path });
    }
    None
}

pub fn to_steps(kind: &CodeKind) -> Vec<Step> {
    match kind {
        CodeKind::CargoCheck { package } => {
            vec![Step::new(cargo_line("check", package.as_deref()))]
        }
        CodeKind::CargoTest { package } => {
            vec![Step::new(cargo_line("test", package.as_deref()))]
        }
        CodeKind::RustHello { path } => {
            let body = "fn main() {\n    println!(\"hello from millet\");\n}\n";
            let cmd = encode_write(path, body);
            vec![Step::new(cmd).writes(path.clone())]
        }
    }
}

pub fn crystal_name(kind: &CodeKind) -> &'static str {
    match kind {
        CodeKind::CargoCheck { .. } => "cargo-check",
        CodeKind::CargoTest { .. } => "cargo-test",
        CodeKind::RustHello { .. } => "rust-hello",
    }
}

pub fn describe(kind: &CodeKind) -> String {
    match kind {
        CodeKind::CargoCheck { package: Some(p) } => format!("code crystal cargo-check -p {p}"),
        CodeKind::CargoCheck { package: None } => "code crystal cargo-check".into(),
        CodeKind::CargoTest { package: Some(p) } => format!("code crystal cargo-test -p {p}"),
        CodeKind::CargoTest { package: None } => "code crystal cargo-test".into(),
        CodeKind::RustHello { path } => {
            format!("code crystal rust-hello → {}", path.display())
        }
    }
}

fn cargo_line(sub: &str, package: Option<&str>) -> String {
    match package {
        Some(p) if !p.is_empty() => format!("cargo {sub} -q -p {p}"),
        _ => format!("cargo {sub} -q"),
    }
}

fn normalize(text: &str) -> String {
    let lower: String = text.chars().flat_map(char::to_lowercase).collect();
    fold_tr(
        &lower
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c.is_whitespace() || c == '/' || c == '.' || c == '_' || c == '-'
                {
                    c
                } else {
                    ' '
                }
            })
            .collect::<String>(),
    )
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

fn fold_tr(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ı' | 'İ' => 'i',
            'ş' | 'Ş' => 's',
            'ğ' | 'Ğ' => 'g',
            'ü' | 'Ü' => 'u',
            'ö' | 'Ö' => 'o',
            'ç' | 'Ç' => 'c',
            other => other,
        })
        .collect()
}

fn looks_like_cargo_check(norm: &str) -> bool {
    contains_all(norm, &["cargo", "check"])
        || contains_any(
            norm,
            &[
                "derlemeyi kontrol",
                "derleme kontrol",
                "kodu kontrol et",
                "check the build",
                "run cargo check",
            ],
        )
}

fn looks_like_cargo_test(norm: &str) -> bool {
    contains_all(norm, &["cargo", "test"])
        || contains_any(
            norm,
            &[
                "testleri calistir",
                "testleri çalıştır",
                "run tests",
                "run cargo test",
                "unit test",
            ],
        )
}

fn looks_like_rust_hello(norm: &str) -> bool {
    contains_any(
        norm,
        &[
            "rust hello",
            "hello rust",
            "scaffold main",
            "yeni main.rs",
            "create main.rs",
            "olustur main.rs",
            "oluştur main.rs",
            "rust stub",
            "hello_main",
        ],
    )
}

fn contains_all(hay: &str, needles: &[&str]) -> bool {
    needles.iter().all(|n| hay.contains(n))
}

fn contains_any(hay: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| hay.contains(n))
}

fn extract_package(norm: &str) -> Option<String> {
    let mut words = norm.split_whitespace();
    while let Some(w) = words.next() {
        if w == "-p" || w == "--package" {
            return words.next().map(str::to_owned);
        }
        if let Some(rest) = w.strip_prefix("-p") {
            if !rest.is_empty() {
                return Some(rest.to_owned());
            }
        }
    }
    // "millet-cli paketinde cargo check"
    if let Some(idx) = norm.find(" paket") {
        let before = &norm[..idx];
        before
            .split_whitespace()
            .last()
            .filter(|w| w.contains("millet") || w.contains('-'))
            .map(str::to_owned)
    } else {
        None
    }
}

fn extract_path(norm: &str) -> Option<PathBuf> {
    norm.split_whitespace()
        .find(|w| w.ends_with(".rs") || w.ends_with(".toml"))
        .map(PathBuf::from)
}

pub fn write_file(path: &Path, contents: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_cargo_check() {
        assert!(matches!(
            parse_task("cargo check çalıştır"),
            Some(CodeKind::CargoCheck { .. })
        ));
    }

    #[test]
    fn detects_rust_hello() {
        let kind = parse_task("rust hello oluştur").unwrap();
        assert!(matches!(kind, CodeKind::RustHello { .. }));
        let steps = to_steps(&kind);
        assert_eq!(steps.len(), 1);
        assert!(is_write_op(steps[0].command()));
    }

    #[test]
    fn write_roundtrip() {
        let cmd = encode_write(Path::new("scratch/a.rs"), "fn main() {}\n");
        let (p, body) = decode_write(&cmd).unwrap();
        assert_eq!(p, PathBuf::from("scratch/a.rs"));
        assert!(body.contains("fn main"));
    }
}
