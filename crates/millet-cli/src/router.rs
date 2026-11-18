//! Capability router — pure, edge-cheap heuristics for module/net/privilege needs.

use millet_core::{Domain, NetworkPolicy};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModuleFlags {
    pub chat: bool,
    pub brain: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModuleNeed {
    pub chat: bool,
    pub brain: bool,
    pub net_hosts: Vec<String>,
    pub privilege_hint: bool,
}

impl ModuleNeed {
    /// What still requires user consent given current session flags / policy.
    pub fn pending_consent(&self, modules: &ModuleFlags, policy: &NetworkPolicy) -> ModuleNeed {
        let mut out = ModuleNeed::default();
        if self.chat && !modules.chat {
            out.chat = true;
        }
        if self.brain && !modules.brain {
            out.brain = true;
        }
        for host in &self.net_hosts {
            let Some(domain) = Domain::new(host) else {
                continue;
            };
            if !policy.allows(&domain) {
                out.net_hosts.push(host.clone());
            }
        }
        // privilege is asked later at plan gate; hint alone does not block routing
        out.privilege_hint = self.privilege_hint;
        out
    }

    pub fn requires_enable_or_net(&self, modules: &ModuleFlags, policy: &NetworkPolicy) -> bool {
        let p = self.pending_consent(modules, policy);
        p.chat || p.brain || !p.net_hosts.is_empty()
    }
}

/// Evaluate prompt → module / network / privilege hints.
pub fn route(prompt: &str, _modules: &ModuleFlags, _policy: &NetworkPolicy) -> ModuleNeed {
    let norm = normalize(prompt);
    let folded = fold_tr(&norm);
    let mut need = ModuleNeed::default();

    need.net_hosts = extract_hosts(prompt);
    need.privilege_hint = privilege_markers(&folded);

    let qa = is_qa(&folded, prompt);
    let ops = is_ops(&folded);
    let social = is_social_only(&folded);

    if qa || social {
        need.chat = true;
    }
    if ops {
        need.brain = true;
    }
    // Hybrid / unknown free-form: ask both so orchestrator can compose reply + plan
    if !social && !need.chat && !need.brain {
        need.chat = true;
        need.brain = true;
    }
    if !need.net_hosts.is_empty() {
        need.chat = true; // evidence-backed answers
    }
    if need.privilege_hint && !need.brain {
        need.brain = true;
    }

    need
}

fn normalize(text: &str) -> String {
    let lower: String = text.chars().flat_map(char::to_lowercase).collect();
    lower
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() || c == '.' || c == '/' || c == ':' || c == '-'
            {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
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

fn is_qa(folded: &str, raw: &str) -> bool {
    const MARKERS: &[&str] = &[
        "nedir",
        "nedır",
        "ne demek",
        "nasil",
        "nasıl",
        "neden",
        "nicin",
        "niçin",
        "acikla",
        "açıkla",
        "anlat",
        "what is",
        "what are",
        "how to",
        "how do",
        "why ",
        "explain",
        "describe",
        "guncel",
        "güncel",
        "docs",
        "documentation",
        "haber",
    ];
    if raw.contains('?') {
        return true;
    }
    MARKERS.iter().any(|m| folded.contains(m))
}

fn is_ops(folded: &str) -> bool {
    const MARKERS: &[&str] = &[
        "terminal",
        "komut",
        "command",
        "shell",
        "sistem",
        "system",
        "ayar",
        "settings",
        "config",
        "ag ",
        " ağ",
        "network",
        "firewall",
        "servis",
        "service",
        "process",
        "islem",
        "işlem",
        "whoami",
        "hostname",
        "uname",
        "ps ",
        "df ",
        "ipconfig",
        "ifconfig",
        "netstat",
        "ping ",
        "calistir",
        "çalıştır",
        "run ",
        "execute",
        "install",
        "kur ",
        "kontrol",
        "check",
        "observe",
        "gozlem",
        "gözlem",
    ];
    MARKERS.iter().any(|m| folded.contains(m.trim()))
        || folded.split_whitespace().any(|w| {
            matches!(
                w,
                "whoami"
                    | "hostname"
                    | "uname"
                    | "ps"
                    | "df"
                    | "free"
                    | "ipconfig"
                    | "ifconfig"
                    | "netstat"
                    | "ping"
                    | "ls"
                    | "cat"
                    | "systeminfo"
            )
        })
}

fn is_social_only(folded: &str) -> bool {
    const SOCIAL: &[&str] = &[
        "merhaba",
        "selam",
        "hello",
        "hi",
        "hey",
        "thanks",
        "tesekkur",
        "teşekkür",
        "sagol",
        "yardim",
        "help",
        "nasilsin",
        "nasılsın",
    ];
    let words: Vec<_> = folded.split_whitespace().collect();
    if words.is_empty() || words.len() > 4 {
        return false;
    }
    words.iter().all(|w| SOCIAL.iter().any(|s| w.starts_with(s) || s.starts_with(w)))
}

fn privilege_markers(folded: &str) -> bool {
    const M: &[&str] = &[
        "sudo",
        "admin",
        "root",
        "yetki",
        "elevat",
        "pkexec",
        "runas",
        "firewall",
        "unconfined",
    ];
    M.iter().any(|m| folded.contains(m))
}

/// Extract hosts from URLs and bare domains in the prompt.
pub fn extract_hosts(prompt: &str) -> Vec<String> {
    let mut hosts = Vec::new();
    for token in prompt.split_whitespace() {
        let t = token.trim_matches(|c: char| {
            matches!(c, ',' | ';' | ')' | '(' | '"' | '\'' | '»' | '«' | ']')
        });
        if let Some(host) = host_from_url(t).or_else(|| bare_host(t)) {
            if !hosts.iter().any(|h| h == &host) {
                hosts.push(host);
            }
        }
    }
    // Language cues for docs without explicit host → no silent default host
    hosts
}

fn host_from_url(token: &str) -> Option<String> {
    let lower = token.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return None;
    };
    let host = rest.split('/').next()?.split(':').next()?.trim();
    Domain::new(host).map(|d| d.as_str().to_owned())
}

fn bare_host(token: &str) -> Option<String> {
    let t = token.trim_end_matches('/');
    if !t.contains('.') || t.contains(' ') || t.contains('/') {
        return None;
    }
    if t.starts_with('.') || t.ends_with('.') {
        return None;
    }
    // skip versions like 1.2.3
    if t.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    Domain::new(t).map(|d| d.as_str().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qa_wants_chat() {
        let need = route("Rust nedir?", &ModuleFlags::default(), &NetworkPolicy::Disabled);
        assert!(need.chat);
    }

    #[test]
    fn ops_wants_brain() {
        let need = route(
            "sistem whoami kontrol et",
            &ModuleFlags::default(),
            &NetworkPolicy::Disabled,
        );
        assert!(need.brain);
    }

    #[test]
    fn url_extracts_host() {
        let need = route(
            "https://docs.rs/serde özetle",
            &ModuleFlags::default(),
            &NetworkPolicy::Disabled,
        );
        assert!(need.net_hosts.iter().any(|h| h == "docs.rs"));
        assert!(need.chat);
    }

    #[test]
    fn consent_only_missing() {
        let need = ModuleNeed {
            chat: true,
            brain: true,
            net_hosts: vec!["example.com".into()],
            privilege_hint: false,
        };
        let mut flags = ModuleFlags {
            chat: true,
            brain: false,
        };
        let policy = NetworkPolicy::Disabled;
        let pending = need.pending_consent(&flags, &policy);
        assert!(!pending.chat);
        assert!(pending.brain);
        assert_eq!(pending.net_hosts, vec!["example.com"]);
        flags.brain = true;
        let mut allowed = NetworkPolicy::Disabled;
        allowed.allow(Domain::new("example.com").unwrap());
        let pending2 = need.pending_consent(&flags, &allowed);
        assert!(!pending2.requires_enable_or_net(&flags, &allowed));
    }

    #[test]
    fn privilege_hint_on_sudo() {
        let need = route("sudo apt update", &ModuleFlags::default(), &NetworkPolicy::Disabled);
        assert!(need.privilege_hint);
        assert!(need.brain);
    }
}
