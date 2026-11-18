use std::sync::OnceLock;

/// Compact dialogue strings. Missing keys stay empty (silent degrade; never panic).
#[derive(Debug, Clone)]
pub struct LanguagePack {
    pub greet: String,
    pub help: String,
    pub status_hint: String,
    pub thanks: String,
    pub reject: String,
    pub clarify: String,
    pub understand: String,
    pub hint: String,
    /// Lead line for Explain/Answer outlines.
    pub answer_lead: String,
}

/// Cached pack reference — parse once per language (edge: avoid hot-path realloc).
pub fn language_pack(lang: crate::Lang) -> &'static LanguagePack {
    match lang {
        crate::Lang::Tr => TR.get_or_init(|| parse_pack(include_str!("../packs/tr.toml"))),
        crate::Lang::En => EN.get_or_init(|| parse_pack(include_str!("../packs/en.toml"))),
    }
}

static TR: OnceLock<LanguagePack> = OnceLock::new();
static EN: OnceLock<LanguagePack> = OnceLock::new();

pub fn hint_line(lang: crate::Lang) -> String {
    language_pack(lang).hint.clone()
}

fn parse_pack(src: &str) -> LanguagePack {
    let mut greet = String::new();
    let mut help = String::new();
    let mut status_hint = String::new();
    let mut thanks = String::new();
    let mut reject = String::new();
    let mut clarify = String::new();
    let mut understand = String::new();
    let mut hint = String::new();
    let mut answer_lead = String::new();

    for line in src.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, rest)) = line.split_once('=') else {
            continue;
        };
        let val = strip_quotes(rest.trim());
        match key.trim() {
            "greet" => greet = val,
            "help" => help = val,
            "status_hint" => status_hint = val,
            "thanks" => thanks = val,
            "reject" => reject = val,
            "clarify" => clarify = val,
            "understand" => understand = val,
            "hint" => hint = val,
            "answer_lead" => answer_lead = val,
            _ => {}
        }
    }

    LanguagePack {
        greet,
        help,
        status_hint,
        thanks,
        reject,
        clarify,
        understand,
        hint,
        answer_lead,
    }
}

fn strip_quotes(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        s[1..s.len() - 1].to_owned()
    } else {
        s.to_owned()
    }
}
