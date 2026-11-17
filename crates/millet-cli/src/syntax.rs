use millet_chat::Lang;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Command,
    Flag,
    Value,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCmd {
    pub name: String,
    pub flags: HashMap<String, String>,
}

#[derive(Debug, Clone, Copy)]
pub struct MenuEntry {
    pub cmd: &'static str,
    pub desc_en: &'static str,
    pub desc_tr: &'static str,
    pub flags: &'static str,
}

impl MenuEntry {
    pub fn desc(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Tr => self.desc_tr,
            Lang::En => self.desc_en,
        }
    }
}

pub const MENU: &[MenuEntry] = &[
    MenuEntry {
        cmd: "/help",
        desc_en: "show commands",
        desc_tr: "komutları göster",
        flags: "",
    },
    MenuEntry {
        cmd: "/status",
        desc_en: "show agent status",
        desc_tr: "ajan durumunu göster",
        flags: "",
    },
    MenuEntry {
        cmd: "/lang",
        desc_en: "set UI language",
        desc_tr: "arayüz dilini ayarla",
        flags: "--tr|--en",
    },
    MenuEntry {
        cmd: "/module",
        desc_en: "toggle optional modules",
        desc_tr: "isteğe bağlı modülleri aç/kapa",
        flags: "--chat|--brain|--list",
    },
    MenuEntry {
        cmd: "/observe",
        desc_en: "run read-only command",
        desc_tr: "salt-okunur komut çalıştır",
        flags: "--cmd",
    },
    MenuEntry {
        cmd: "/fetch",
        desc_en: "HTTP GET allowed host",
        desc_tr: "izinli hosta HTTP GET",
        flags: "--url",
    },
    MenuEntry {
        cmd: "/allow",
        desc_en: "allow network host",
        desc_tr: "ağ hostuna izin ver",
        flags: "--host",
    },
    MenuEntry {
        cmd: "/deny",
        desc_en: "disable network",
        desc_tr: "ağı kapat",
        flags: "",
    },
    MenuEntry {
        cmd: "/add",
        desc_en: "append draft step",
        desc_tr: "taslağa adım ekle",
        flags: "--cmd",
    },
    MenuEntry {
        cmd: "/write",
        desc_en: "append write step",
        desc_tr: "yazma adımı ekle",
        flags: "--path --cmd",
    },
    MenuEntry {
        cmd: "/raw",
        desc_en: "append unconfined step",
        desc_tr: "sınırsız adım ekle",
        flags: "--cmd",
    },
    MenuEntry {
        cmd: "/clear",
        desc_en: "clear draft / pending",
        desc_tr: "taslak / bekleyeni temizle",
        flags: "",
    },
    MenuEntry {
        cmd: "/show",
        desc_en: "show draft or plan",
        desc_tr: "taslak veya planı göster",
        flags: "",
    },
    MenuEntry {
        cmd: "/propose",
        desc_en: "propose draft as plan",
        desc_tr: "taslağı plan olarak öner",
        flags: "--intent",
    },
    MenuEntry {
        cmd: "/plan",
        desc_en: "plan from crystal or SLM",
        desc_tr: "kristal veya SLM ile planla",
        flags: "--intent",
    },
    MenuEntry {
        cmd: "/approve",
        desc_en: "enter step execution",
        desc_tr: "adım adım çalıştırmaya geç",
        flags: "",
    },
    MenuEntry {
        cmd: "/run",
        desc_en: "run remaining steps",
        desc_tr: "kalan adımları çalıştır",
        flags: "",
    },
    MenuEntry {
        cmd: "/step",
        desc_en: "run one step",
        desc_tr: "bir adım çalıştır",
        flags: "",
    },
    MenuEntry {
        cmd: "/rollback",
        desc_en: "rollback writes",
        desc_tr: "yazmaları geri al",
        flags: "",
    },
    MenuEntry {
        cmd: "/done",
        desc_en: "finish execution",
        desc_tr: "çalıştırmayı bitir",
        flags: "--feedback",
    },
    MenuEntry {
        cmd: "/quit",
        desc_en: "exit millet.ai",
        desc_tr: "millet.ai uygulamasından çık",
        flags: "",
    },
];

pub fn command_menu() -> &'static [MenuEntry] {
    MENU
}

pub fn filter_commands(prefix: &str) -> Vec<&'static MenuEntry> {
    let p = prefix.to_ascii_lowercase();
    if !p.starts_with('/') || p.chars().any(|c| c.is_whitespace()) {
        return Vec::new();
    }
    MENU.iter()
        .filter(|e| e.cmd.starts_with(p.as_str()))
        .collect()
}

pub fn tokenize_input(s: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        if rest.starts_with('/') {
            let (tok, next) = take_word(rest);
            out.push(Token {
                kind: TokenKind::Command,
                text: tok.to_owned(),
            });
            rest = next;
            continue;
        }
        if rest.starts_with("--") {
            let (tok, next) = take_flag(rest);
            out.push(Token {
                kind: TokenKind::Flag,
                text: tok.to_owned(),
            });
            rest = next;
            continue;
        }
        if rest.chars().next().map(char::is_whitespace).unwrap_or(false) {
            let end = rest
                .char_indices()
                .find(|(_, c)| !c.is_whitespace())
                .map(|(i, _)| i)
                .unwrap_or(rest.len());
            out.push(Token {
                kind: TokenKind::Text,
                text: rest[..end].to_owned(),
            });
            rest = &rest[end..];
            continue;
        }
        let (tok, next) = take_word(rest);
        let kind = if out
            .iter()
            .rev()
            .find(|t| t.kind != TokenKind::Text)
            .map(|t| t.kind == TokenKind::Flag)
            .unwrap_or(false)
        {
            TokenKind::Value
        } else {
            TokenKind::Text
        };
        out.push(Token {
            kind,
            text: tok.to_owned(),
        });
        rest = next;
    }
    out
}

pub fn parse_slash(line: &str) -> Result<SlashCmd, String> {
    let line = line.trim();
    if !line.starts_with('/') {
        return Err("commands must start with / (example: /help)".into());
    }
    let parts = split_args(line)?;
    let mut iter = parts.into_iter().peekable();
    let raw = iter.next().ok_or_else(|| "empty command".to_string())?;
    let name = raw
        .strip_prefix('/')
        .unwrap_or(&raw)
        .to_ascii_lowercase();
    if name.is_empty() {
        return Err("empty command".into());
    }
    let mut flags = HashMap::new();
    while let Some(part) = iter.next() {
        if let Some(rest) = part.strip_prefix("--") {
            if rest.is_empty() {
                return Err("empty flag name".into());
            }
            if let Some((k, v)) = rest.split_once('=') {
                flags.insert(k.to_ascii_lowercase(), v.to_owned());
            } else {
                let key = rest.to_ascii_lowercase();
                match iter.peek() {
                    Some(next) if next.starts_with('-') => {
                        flags.insert(key, String::new());
                    }
                    Some(_) => {
                        let val = iter.next().unwrap();
                        flags.insert(key, val);
                    }
                    None => {
                        flags.insert(key, String::new());
                    }
                }
            }
        } else if part.starts_with('-') {
            return Err(format!(
                "flags must use -- (got {part}); example: /observe --cmd whoami"
            ));
        } else {
            return Err(format!(
                "unexpected argument {part:?}; use --flags (example: /plan --intent \"…\")"
            ));
        }
    }
    Ok(SlashCmd { name, flags })
}

impl SlashCmd {
    pub fn flag(&self, name: &str) -> Option<&str> {
        self.flags.get(name).map(String::as_str)
    }

    pub fn has_flag(&self, name: &str) -> bool {
        self.flags.contains_key(name)
    }

    pub fn require(&self, name: &str) -> Result<&str, String> {
        match self.flag(name) {
            Some(v) if !v.is_empty() => Ok(v),
            Some(_) => Err(format!("missing value for --{name}")),
            None => Err(format!("missing --{name}")),
        }
    }
}

/// Keep leading whitespace on the remainder so `tokenize_input` can emit space tokens.
fn take_word(s: &str) -> (&str, &str) {
    if s.starts_with('"') || s.starts_with('\'') {
        let q = s.chars().next().unwrap();
        let mut end = 1;
        let mut chars = s.chars().skip(1);
        while let Some(c) = chars.next() {
            end += c.len_utf8();
            if c == q {
                break;
            }
        }
        return (&s[..end], &s[end..]);
    }
    let end = s
        .char_indices()
        .find(|(_, c)| c.is_whitespace())
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    (&s[..end], &s[end..])
}

fn take_flag(s: &str) -> (&str, &str) {
    let end = s
        .char_indices()
        .skip(2)
        .find(|(_, c)| c.is_whitespace())
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    (&s[..end], &s[end..])
}

fn split_args(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut rest = line.trim();
    while !rest.is_empty() {
        if rest.starts_with('"') || rest.starts_with('\'') {
            let q = rest.chars().next().unwrap();
            let mut end = 1usize;
            let mut found = false;
            for (i, c) in rest.char_indices().skip(1) {
                if c == q {
                    end = i;
                    found = true;
                    break;
                }
            }
            if !found {
                return Err("unclosed quote".into());
            }
            out.push(rest[1..end].to_owned());
            rest = rest[end + q.len_utf8()..].trim_start();
        } else {
            let (tok, next) = take_word(rest);
            out.push(tok.to_owned());
            rest = next.trim_start();
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_observe() {
        let cmd = parse_slash("/observe --cmd whoami").unwrap();
        assert_eq!(cmd.name, "observe");
        assert_eq!(cmd.flag("cmd"), Some("whoami"));
    }

    #[test]
    fn parse_lang_bool() {
        let cmd = parse_slash("/lang --tr").unwrap();
        assert!(cmd.has_flag("tr"));
        let cmd = parse_slash("/lang --en").unwrap();
        assert!(cmd.has_flag("en"));
    }

    #[test]
    fn parse_module_flags() {
        let cmd = parse_slash("/module --chat --brain").unwrap();
        assert_eq!(cmd.name, "module");
        assert!(cmd.has_flag("chat"));
        assert!(cmd.has_flag("brain"));
        let list = parse_slash("/module --list").unwrap();
        assert!(list.has_flag("list"));
        assert!(MENU.iter().any(|e| e.cmd == "/module"));
    }

    #[test]
    fn reject_bare_command() {
        assert!(parse_slash("observe whoami").is_err());
    }

    #[test]
    fn reject_single_dash_flag() {
        assert!(parse_slash("/observe -cmd whoami").is_err());
    }

    #[test]
    fn filter_prefix() {
        let hits = filter_commands("/ob");
        assert!(hits.iter().any(|e| e.cmd == "/observe"));
        assert!(!hits.iter().any(|e| e.cmd == "/help"));
    }

    #[test]
    fn no_yes_in_menu() {
        assert!(!MENU.iter().any(|e| e.cmd == "/yes" || e.cmd == "/no"));
    }

    #[test]
    fn tokenize_preserves_spaces() {
        let toks = tokenize_input("/plan hello");
        let joined: String = toks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(joined, "/plan hello");
        assert!(toks.iter().any(|t| t.text == " "));
    }

    #[test]
    fn tokenize_preserves_trailing_space() {
        let toks = tokenize_input("hello ");
        let joined: String = toks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(joined, "hello ");
    }
}
