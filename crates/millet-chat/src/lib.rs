#![forbid(unsafe_code)]

mod pack;
mod classify;

pub use classify::{classify, Intent, Lang};
pub use pack::{hint_line, language_pack, LanguagePack};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatTurn {
    Reply(String),
    ForwardTask(String),
}

pub fn interpret(text: &str, lang: Lang) -> ChatTurn {
    let pack = language_pack(lang);
    respond(classify(text, lang), text, &pack)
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
        Intent::Task(s) => ChatTurn::ForwardTask(s),
        Intent::Raw => ChatTurn::ForwardTask(original.trim().to_owned()),
    }
}

pub fn clarify_message(lang: Lang) -> String {
    language_pack(lang).clarify.clone()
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
}
