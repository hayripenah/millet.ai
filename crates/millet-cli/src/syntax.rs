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
    pub desc: &'static str,
    pub flags: &'static str,
}

pub const MENU: &[MenuEntry] = &[
    MenuEntry {
        cmd: "/help",
        desc: "show commands",
        flags: "",
    },
    MenuEntry {
        cmd: "/status",
        desc: "show agent status",
        flags: "",
    },
    MenuEntry {
        cmd: "/observe",
        desc: "run read-only command",
        flags: "--cmd",
    },
    MenuEntry {
        cmd: "/fetch",
        desc: "HTTP GET allowed host",
        flags: "--url",
    },
    MenuEntry {
        cmd: "/allow",
        desc: "allow network host",
        flags: "--host",
    },
    MenuEntry {
        cmd: "/deny",
        desc: "disable network",
        flags: "",
    },
    MenuEntry {
        cmd: "/add",
        desc: "append draft step",
        flags: "--cmd",
    },
    MenuEntry {
        cmd: "/write",
        desc: "append write step",
        flags: "--path --cmd",
    },
    MenuEntry {
        cmd: "/raw",
        desc: "append unconfined step",
        flags: "--cmd",
    },
    MenuEntry {
        cmd: "/clear",
        desc: "clear draft / pending",
        flags: "",
    },
    MenuEntry {
        cmd: "/show",
        desc: "show draft or plan",
        flags: "",
    },
    MenuEntry {
        cmd: "/propose",
        desc: "propose draft as plan",
        flags: "--intent",
    },
    MenuEntry {
        cmd: "/plan",
        desc: "plan from crystal or SLM",
        flags: "--intent",
    },
    MenuEntry {
        cmd: "/approve",
        desc: "enter step execution",
        flags: "",
    },
    MenuEntry {
        cmd: "/yes",
        desc: "approve and run",
        flags: "",
    },
    MenuEntry {
        cmd: "/no",
        desc: "cancel pending plan",
        flags: "",
    },
    MenuEntry {
        cmd: "/run",
        desc: "run remaining steps",
        flags: "",
    },
    MenuEntry {
        cmd: "/step",
        desc: "run one step",
        flags: "",
    },
    MenuEntry {
        cmd: "/rollback",
        desc: "rollback writes",
        flags: "",
    },
    MenuEntry {
        cmd: "/done",
        desc: "finish execution",
        flags: "--feedback",
    },
    MenuEntry {
        cmd: "/quit",
        desc: "exit millet",
        flags: "",
    },
];

pub fn command_menu() -> &'static [MenuEntry] {
    MENU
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
    let mut iter = parts.into_iter();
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
                let val = iter
                    .next()
                    .ok_or_else(|| format!("missing value for --{key}"))?;
                if val.starts_with("--") {
                    return Err(format!("missing value for --{key}"));
                }
                if val.starts_with('-') && !val.starts_with("--") {
                    return Err(format!(
                        "flags must use -- (got {val}); example: --cmd whoami"
                    ));
                }
                flags.insert(key, val);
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

    pub fn require(&self, name: &str) -> Result<&str, String> {
        self.flag(name)
            .ok_or_else(|| format!("missing --{name}"))
    }
}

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
        let tok = &s[..end];
        let rest = s[end..].trim_start();
        return (tok, rest);
    }
    let end = s
        .char_indices()
        .find(|(_, c)| c.is_whitespace())
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    (&s[..end], s[end..].trim_start())
}

fn take_flag(s: &str) -> (&str, &str) {
    let end = s
        .char_indices()
        .skip(2)
        .find(|(_, c)| c.is_whitespace())
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    let tok = &s[..end];
    (tok, s[end..].trim_start())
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
            rest = next;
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
    fn reject_bare_command() {
        assert!(parse_slash("observe whoami").is_err());
    }

    #[test]
    fn reject_single_dash_flag() {
        assert!(parse_slash("/observe -cmd whoami").is_err());
    }

    #[test]
    fn equals_flag() {
        let cmd = parse_slash("/plan --intent=hello").unwrap();
        assert_eq!(cmd.flag("intent"), Some("hello"));
    }

    #[test]
    fn tokenize_colors() {
        let toks = tokenize_input("/observe --cmd whoami");
        assert_eq!(toks[0].kind, TokenKind::Command);
        assert!(toks.iter().any(|t| t.kind == TokenKind::Flag));
        assert!(toks.iter().any(|t| t.kind == TokenKind::Value));
    }
}
