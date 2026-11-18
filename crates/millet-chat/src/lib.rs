//! Optional Chat / Sohbet muscle — **OFF by default**.
//!
//! Host enables via `/module --chat` (session flag). Call [`interpret`] / [`classify`]
//! only when [`ChatGate::is_enabled`]; use [`interpret_if_enabled`] to enforce the gate
//! without touching packs when disabled. See `millet_chat_rules.md`.

#![forbid(unsafe_code)]

mod classify;
mod pack;

pub use classify::{classify, Intent, Lang};
pub use pack::{hint_line, language_pack, LanguagePack};

/// Module id for `/module` registries.
pub const MODULE_ID: &str = "chat";
/// Host flag token (CLI parses this; crate does not).
pub const MODULE_FLAG: &str = "--chat";

/// Host-owned enable latch. Default: disabled (edge-safe).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatGate {
    enabled: bool,
}

impl ChatGate {
    pub const fn disabled() -> Self {
        Self { enabled: false }
    }

    pub const fn enabled() -> Self {
        Self { enabled: true }
    }

    #[inline]
    pub const fn is_enabled(self) -> bool {
        self.enabled
    }

    pub fn enable(&mut self) {
        self.enabled = true;
    }

    pub fn disable(&mut self) {
        self.enabled = false;
    }
}

/// UI badge when Chat is active. Gray/secondary chrome only (host renders).
#[inline]
pub fn badge(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "[Sohbet]",
        Lang::En => "[Chat]",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatTurn {
    Reply(String),
    /// Host should compose a rich answer (outline + optional SLM/evidence).
    Answer(String),
    ForwardTask(String),
}

/// Classify + pack reply. **Caller must ensure Chat is enabled** (hot path).
pub fn interpret(text: &str, lang: Lang) -> ChatTurn {
    let pack = language_pack(lang);
    respond(classify(text, lang), text, pack)
}

/// Opt-in entry: no classify/pack work when `gate` is disabled.
#[inline]
pub fn interpret_if_enabled(gate: ChatGate, text: &str, lang: Lang) -> Option<ChatTurn> {
    if !gate.is_enabled() {
        return None;
    }
    Some(interpret(text, lang))
}

pub fn respond(intent: Intent, original: &str, pack: &LanguagePack) -> ChatTurn {
    match intent {
        Intent::Greet => ChatTurn::Reply(pack.greet.clone()),
        Intent::Help => ChatTurn::Reply(pack.help.clone()),
        Intent::Status => ChatTurn::Reply(pack.status_hint.clone()),
        Intent::Thanks => ChatTurn::Reply(pack.thanks.clone()),
        Intent::Reject => ChatTurn::Reply(pack.reject.clone()),
        Intent::Understand => ChatTurn::Reply(pack.understand.clone()),
        Intent::Clarify => ChatTurn::Reply(pack.clarify.clone()),
        Intent::Explain | Intent::Answer => ChatTurn::Answer(original.trim().to_owned()),
        Intent::Task(s) => ChatTurn::ForwardTask(s),
        Intent::Raw => ChatTurn::ForwardTask(original.trim().to_owned()),
    }
}

/// Multi-section outline for Explain/Answer (richer than one-line packs).
pub fn answer_outline(lang: Lang, prompt: &str) -> String {
    let pack = language_pack(lang);
    let head = if pack.answer_lead.is_empty() {
        match lang {
            Lang::Tr => "Yanıt taslağı",
            Lang::En => "Answer outline",
        }
        .to_owned()
    } else {
        pack.answer_lead.clone()
    };
    let q = prompt.trim();
    match lang {
        Lang::Tr => format!(
            "{head}\n\n1) Soru: {q}\n2) Özet: Yerel bilgi + (varsa) onaylı fetch kanıtı.\n3) Ayrıntı: Ana noktalar aşağıda genişletilir.\n4) Sonraki adım: Sistem işi ise Beyin planı önerilebilir."
        ),
        Lang::En => format!(
            "{head}\n\n1) Question: {q}\n2) Summary: Local knowledge + consented fetch evidence when available.\n3) Detail: Key points expanded below.\n4) Next: Ops tasks may get a Brain-drafted plan."
        ),
    }
}

/// Structured fallback when SLM weights are missing.
pub fn compose_template_answer(lang: Lang, prompt: &str, evidence: &str) -> String {
    let mut s = answer_outline(lang, prompt);
    let body = match lang {
        Lang::Tr => {
            "\n\nAçıklama: millet yerel pack + isteğe bağlı mikro-SLM kullanır; bulut LLM yok. Somut komut/görev için plan üretilir."
        }
        Lang::En => {
            "\n\nNote: millet uses local packs + optional micro-SLM; no cloud LLM. Concrete commands become plans."
        }
    };
    s.push_str(body);
    let ev = evidence.trim();
    if !ev.is_empty() {
        s.push_str(match lang {
            Lang::Tr => "\n\n— kanıt —\n",
            Lang::En => "\n\n— evidence —\n",
        });
        s.push_str(ev);
    }
    s
}

pub fn clarify_message(lang: Lang) -> String {
    language_pack(lang).clarify.clone()
}

/// Clarify string only if Chat is enabled; otherwise `None` (no pack touch when off).
#[inline]
pub fn clarify_if_enabled(gate: ChatGate, lang: Lang) -> Option<String> {
    if !gate.is_enabled() {
        return None;
    }
    Some(clarify_message(lang))
}

/// Hint line only if Chat is enabled.
#[inline]
pub fn hint_if_enabled(gate: ChatGate, lang: Lang) -> Option<String> {
    if !gate.is_enabled() {
        return None;
    }
    Some(hint_line(lang))
}

pub fn resolve_lang() -> Lang {
    match std::env::var("MILLET_LANG") {
        Ok(v) => Lang::parse(&v),
        Err(_) => Lang::Tr,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_defaults_off() {
        assert!(!ChatGate::default().is_enabled());
        assert!(!ChatGate::disabled().is_enabled());
        assert!(ChatGate::enabled().is_enabled());
    }

    #[test]
    fn disabled_skips_muscle() {
        assert!(interpret_if_enabled(ChatGate::disabled(), "merhaba", Lang::Tr).is_none());
        assert!(clarify_if_enabled(ChatGate::disabled(), Lang::Tr).is_none());
        assert!(hint_if_enabled(ChatGate::disabled(), Lang::En).is_none());
    }

    #[test]
    fn enabled_greets() {
        let turn = interpret_if_enabled(ChatGate::enabled(), "merhaba", Lang::Tr);
        assert!(matches!(turn, Some(ChatTurn::Reply(s)) if !s.is_empty()));
    }

    #[test]
    fn badges_bilingual() {
        assert_eq!(badge(Lang::Tr), "[Sohbet]");
        assert_eq!(badge(Lang::En), "[Chat]");
    }

    #[test]
    fn merhaba_is_greet() {
        assert_eq!(classify("merhaba", Lang::Tr), Intent::Greet);
        assert_eq!(classify("Merhaba!", Lang::Tr), Intent::Greet);
    }

    #[test]
    fn understand_question() {
        assert!(matches!(
            classify("Beni anlayabiliyor musun?", Lang::Tr),
            Intent::Understand
        ));
    }

    #[test]
    fn task_forwarded() {
        let i = classify("whoami çalıştır", Lang::Tr);
        assert!(matches!(i, Intent::Task(_)));
        let turn = interpret("whoami çalıştır", Lang::Tr);
        assert!(matches!(turn, ChatTurn::ForwardTask(_)));
    }

    #[test]
    fn greet_reply_nonempty() {
        let turn = interpret("hello", Lang::En);
        match turn {
            ChatTurn::Reply(s) => assert!(!s.is_empty()),
            other => panic!("expected reply, got {other:?}"),
        }
    }

    #[test]
    fn help_and_thanks() {
        assert_eq!(classify("help", Lang::En), Intent::Help);
        assert_eq!(classify("teşekkürler", Lang::Tr), Intent::Thanks);
    }

    #[test]
    fn empty_clarifies_without_panic() {
        let turn = interpret("   ", Lang::En);
        assert!(matches!(turn, ChatTurn::Reply(_)));
    }

    #[test]
    fn explain_becomes_answer() {
        assert_eq!(classify("Rust nedir?", Lang::Tr), Intent::Explain);
        assert!(matches!(
            interpret("What is a socket?", Lang::En),
            ChatTurn::Answer(_)
        ));
        let outline = answer_outline(Lang::En, "What is RAM?");
        assert!(outline.len() > 40);
    }
}
