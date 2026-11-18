use millet_chat::Lang;

pub fn brand() -> &'static str {
    "millet.ai"
}

pub fn tagline(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "Yerel Yapay Zeka Ajanı",
        Lang::En => "Local AI Agent",
    }
}

pub fn ascii_logo() -> &'static [&'static str] {
    &[
        r"███╗   ███╗██╗██╗     ██╗     ███████╗████████╗   █████╗ ██╗",
        r"████╗ ████║██║██║     ██║     ██╔════╝╚══██╔══╝  ██╔══██╗██║",
        r"██╔████╔██║██║██║     ██║     █████╗     ██║     ███████║██║",
        r"██║╚██╔╝██║██║██║     ██║     ██╔══╝     ██║     ██╔══██║██║",
        r"██║ ╚═╝ ██║██║███████╗███████╗███████╗   ██║     ██║  ██║██║",
        r"╚═╝     ╚═╝╚═╝╚══════╝╚══════╝╚══════╝   ╚═╝     ╚═╝  ╚═╝╚═╝",
    ]
}

pub fn splash_tip(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "Bir görev yazın veya / ile komut arayın. Dil: /lang --tr | /lang --en",
        Lang::En => "Describe a task, or type / to search commands. Language: /lang --tr | /lang --en",
    }
}

pub fn hint_ready(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "görev yaz · / komut · --y/--n onay · ctrl+c çık",
        Lang::En => "type a task · / commands · --y/--n approve · ctrl+c exit",
    }
}

pub fn hint_approve(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "--y onayla · --n iptal · /approve adım · /help · ctrl+c çık",
        Lang::En => "--y approve · --n cancel · /approve step-mode · /help · ctrl+c exit",
    }
}

pub fn hint_privilege(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "--y yetki onayla · --n red · /help · ctrl+c çık",
        Lang::En => "--y grant privilege · --n deny · /help · ctrl+c exit",
    }
}

pub fn privilege_consent(lang: Lang, command: &str) -> String {
    match lang {
        Lang::Tr => format!(
            "yetki: «{command}» yükseltilmiş / Unconfined ister — onay: --y · red: --n"
        ),
        Lang::En => format!(
            "privilege: «{command}» needs elevated / Unconfined — approve: --y · deny: --n"
        ),
    }
}

pub fn privilege_denied(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "yetki reddedildi — yükseltilmiş adımlar çalıştırılmadı",
        Lang::En => "privilege denied — elevated steps were not run",
    }
}

pub fn hint_consent(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "--y yetenekleri aç · --n kısıtlı devam · /help · ctrl+c çık",
        Lang::En => "--y enable capabilities · --n continue limited · /help · ctrl+c exit",
    }
}

pub fn capability_consent(
    lang: Lang,
    chat: bool,
    brain: bool,
    hosts: &[String],
) -> Vec<String> {
    let mut parts = Vec::new();
    if chat {
        parts.push(millet_chat::badge(lang).to_string());
    }
    if brain {
        parts.push(millet_brain::badge(lang).to_string());
    }
    for h in hosts {
        parts.push(h.clone());
    }
    let list = parts.join(" · ");
    vec![
        match lang {
            Lang::Tr => format!("izin: {list}"),
            Lang::En => format!("allow: {list}"),
        },
        match lang {
            Lang::Tr => "--y onay · --n geç".into(),
            Lang::En => "--y approve · --n skip".into(),
        },
    ]
}

pub fn capability_denied(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "yetenek reddedildi — kısıtlı yolda devam",
        Lang::En => "capabilities denied — continuing on the limited path",
    }
}

pub fn hint_exec(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "--y çalıştır+öğren · --n abort · /step · /done --feedback + · ctrl+c çık",
        Lang::En => "--y run+learn · --n abort · /step · /done --feedback + · ctrl+c exit",
    }
}

pub fn footer(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => {
            " enter gönder · ←/→ bölüm · tab tamamla · ctrl+c çık · ctrl+l temizle "
        }
        Lang::En => {
            " enter send · ←/→ section · tab complete · ctrl+c exit · ctrl+l clear "
        }
    }
}

pub fn prompt_title(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => " GİRDİ ",
        Lang::En => " PROMPT ",
    }
}

pub fn placeholder(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "görev veya /komut --bayrak",
        Lang::En => "task or /command --flag",
    }
}

pub fn cleared(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => "temizlendi",
        Lang::En => "cleared",
    }
}

pub fn chat_title(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => " SOHBET ",
        Lang::En => " CHAT ",
    }
}

pub fn commands_title(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => " KOMUTLAR ",
        Lang::En => " COMMANDS ",
    }
}

pub fn lang_set(lang: Lang) -> String {
    match lang {
        Lang::Tr => "arayüz dili: Türkçe (/lang --en ile İngilizce)".into(),
        Lang::En => "UI language: English (/lang --tr for Turkish)".into(),
    }
}
