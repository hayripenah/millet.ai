//! Rule-table intent classifier. Pure CPU, O(text); no I/O / network.
//! Host MUST gate calls behind Chat enable (`/module --chat`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
}

impl Lang {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" | "eng" | "english" => Self::En,
            _ => Self::Tr,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Greet,
    Help,
    Status,
    Thanks,
    Reject,
    Understand,
    Clarify,
    /// Q&A / explain — host may enrich with local SLM + fetch evidence.
    Explain,
    /// Alias path for answer-style prompts (same compose path as Explain).
    Answer,
    Task(String),
    Raw,
}

pub fn classify(text: &str, _lang: Lang) -> Intent {
    let norm = normalize(text);
    if norm.is_empty() {
        return Intent::Clarify;
    }

    if is_understand(&norm) {
        return Intent::Understand;
    }
    if matches_any(&norm, GREET) {
        return Intent::Greet;
    }
    if matches_any(&norm, HELP) {
        return Intent::Help;
    }
    if matches_any(&norm, STATUS) {
        return Intent::Status;
    }
    if matches_any(&norm, THANKS) {
        return Intent::Thanks;
    }
    if matches_any(&norm, REJECT) {
        return Intent::Reject;
    }
    if is_explain(&norm, text) {
        return Intent::Explain;
    }

    Intent::Task(text.trim().to_owned())
}

fn is_explain(norm: &str, raw: &str) -> bool {
    const MARKERS: &[&str] = &[
        "nedir",
        "ne demek",
        "acikla",
        "açıkla",
        "anlat",
        "neden",
        "nicin",
        "niçin",
        "what is",
        "what are",
        "how to",
        "how do",
        "why ",
        "explain",
        "describe",
        "tell me about",
    ];
    if raw.contains('?') && !matches_any(norm, GREET) && !matches_any(norm, HELP) {
        return true;
    }
    let folded = fold_tr(norm);
    MARKERS
        .iter()
        .any(|m| folded.contains(m) || norm.contains(m))
}

fn normalize(text: &str) -> String {
    let lower: String = text.chars().flat_map(char::to_lowercase).collect();
    lower
        .chars()
        .map(|c| if c.is_alphanumeric() || c.is_whitespace() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn matches_any(norm: &str, phrases: &[&str]) -> bool {
    let folded = fold_tr(norm);
    phrases.iter().any(|p| {
        let p = fold_tr(p);
        if folded == p || norm == p {
            return true;
        }
        // short social lines: phrase is the whole message or dominates it
        if (folded.starts_with(&p) || norm.starts_with(&p)) && folded.len() <= p.len() + 12 {
            return true;
        }
        false
    })
}

fn is_understand(norm: &str) -> bool {
    const MARKERS: &[&str] = &[
        "anliyorsun",
        "anlayabiliyor",
        "anlar misin",
        "beni anla",
        "do you understand",
        "can you understand",
        "understand me",
        "are you there",
        "ordu musun",
        "orada misin",
    ];
    // normalize strips Turkish ı→i via to_lowercase? In Rust, 'ı'.to_lowercase() is 'i'... actually
    // Turkish İ/I are special. We already lowercased; also check ascii-folded variants.
    let folded = fold_tr(norm);
    MARKERS.iter().any(|m| folded.contains(m) || norm.contains(m))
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

const GREET: &[&str] = &[
    "merhaba",
    "selam",
    "selamlar",
    "gunaydin",
    "günaydın",
    "iyi gunler",
    "iyi günler",
    "hey",
    "hi",
    "hello",
    "yo",
    "sa",
    "slm",
];

const HELP: &[&str] = &[
    "help",
    "yardim",
    "yardım",
    "nasil",
    "nasıl",
    "ne yapabilirsin",
    "komutlar",
    "commands",
    "what can you do",
];

const STATUS: &[&str] = &["status", "durum", "nasilsin", "nasılsın", "how are you"];

const THANKS: &[&str] = &[
    "tesekkur",
    "teşekkür",
    "tesekkurler",
    "teşekkürler",
    "sagol",
    "sağol",
    "thanks",
    "thank you",
    "ty",
];

const REJECT: &[&str] = &[
    "vazgec",
    "vazgeç",
    "iptal",
    "gerek yok",
    "nevermind",
    "never mind",
    "cancel that",
    "forget it",
];
