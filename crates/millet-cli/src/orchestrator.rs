//! Sync/async module orchestrator — Thinking-only; never executes.

use millet_brain::{draft_ops_steps, rank_near, Brain, CrystalHint, TeachOffer};
use millet_chat::{answer_outline, classify, interpret, ChatGate, ChatTurn, Intent, Lang};
use millet_core::{MemoryDb, Step};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrchMode {
    Sync,
    Async,
}

#[derive(Debug, Clone)]
pub struct ChatJobResult {
    pub turn: ChatTurn,
    pub outline: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BrainJobResult {
    pub steps: Vec<Step>,
    pub near: Vec<CrystalHint>,
    pub teach: Option<TeachOffer>,
}

#[derive(Debug, Clone)]
pub struct OrchResult {
    pub mode: OrchMode,
    pub chat: Option<ChatJobResult>,
    pub brain: Option<BrainJobResult>,
}

/// Run enabled muscles. Async when both Chat and Brain work are requested.
pub fn run(
    prompt: &str,
    lang: Lang,
    chat_on: bool,
    brain_on: bool,
    memory: Option<&MemoryDb>,
) -> OrchResult {
    let want_chat = chat_on;
    let want_brain = brain_on;
    if want_chat && want_brain {
        run_async(prompt, lang, memory)
    } else {
        run_sync(prompt, lang, want_chat, want_brain, memory)
    }
}

fn run_sync(
    prompt: &str,
    lang: Lang,
    want_chat: bool,
    want_brain: bool,
    memory: Option<&MemoryDb>,
) -> OrchResult {
    let chat = want_chat.then(|| chat_job(prompt, lang));
    let brain = want_brain.then(|| brain_job(prompt, memory));
    OrchResult {
        mode: OrchMode::Sync,
        chat,
        brain,
    }
}

fn run_async(prompt: &str, lang: Lang, memory: Option<&MemoryDb>) -> OrchResult {
    let prompt_chat = prompt.to_owned();
    let prompt_brain = prompt.to_owned();
    let (chat, brain) = thread::scope(|s| {
        let chat_h = s.spawn(|| chat_job(&prompt_chat, lang));
        // MemoryDb is not shared across threads — ops draft is pure; recall on main after.
        let brain_h = s.spawn(|| {
            BrainJobResult {
                steps: draft_ops_steps(&prompt_brain),
                near: Vec::new(),
                teach: None,
            }
        });
        (chat_h.join().unwrap(), brain_h.join().unwrap())
    });
    let mut brain = brain;
    if let Some(mem) = memory {
        let gate = Brain::enabled();
        brain.near = gate.rank_near(mem, prompt, 3);
        brain.teach = gate.candidate_from_episodes(mem);
        if brain.steps.is_empty() {
            // free fn already used; keep crystal-only path empty steps
            let _ = rank_near(mem, prompt, 3);
        }
    }
    OrchResult {
        mode: OrchMode::Async,
        chat: Some(chat),
        brain: Some(brain),
    }
}

fn chat_job(prompt: &str, lang: Lang) -> ChatJobResult {
    let intent = classify(prompt, lang);
    let turn = interpret(prompt, lang);
    let outline = matches!(intent, Intent::Explain | Intent::Answer)
        .then(|| answer_outline(lang, prompt));
    let _ = ChatGate::enabled();
    ChatJobResult { turn, outline }
}

fn brain_job(prompt: &str, memory: Option<&MemoryDb>) -> BrainJobResult {
    let gate = Brain::enabled();
    let steps = gate.draft_ops(prompt);
    let (near, teach) = if let Some(mem) = memory {
        (gate.rank_near(mem, prompt, 3), gate.candidate_from_episodes(mem))
    } else {
        (Vec::new(), None)
    };
    BrainJobResult {
        steps,
        near,
        teach,
    }
}

/// Template + optional SLM fill + evidence (host supplies SLM text).
pub fn compose_rich_answer(
    lang: Lang,
    prompt: &str,
    outline: &str,
    evidence: &str,
    slm_fill: Option<&str>,
) -> String {
    let mut out = String::new();
    out.push_str(outline);
    if let Some(fill) = slm_fill.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str("\n\n");
        out.push_str(match lang {
            Lang::Tr => "— yerel model —",
            Lang::En => "— local model —",
        });
        out.push('\n');
        out.push_str(fill);
    }
    let ev = evidence.trim();
    if !ev.is_empty() {
        out.push_str("\n\n");
        out.push_str(match lang {
            Lang::Tr => "— kanıt (fetch) —",
            Lang::En => "— evidence (fetch) —",
        });
        out.push('\n');
        out.push_str(ev);
    }
    if out.trim().is_empty() {
        return millet_chat::compose_template_answer(lang, prompt, evidence);
    }
    let _ = prompt;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_chat_only() {
        let r = run("merhaba", Lang::Tr, true, false, None);
        assert_eq!(r.mode, OrchMode::Sync);
        assert!(r.chat.is_some());
        assert!(r.brain.is_none());
    }

    #[test]
    fn async_both() {
        let r = run("sistem durumunu kontrol et ve açıkla", Lang::Tr, true, true, None);
        assert_eq!(r.mode, OrchMode::Async);
        assert!(r.chat.is_some());
        assert!(r.brain.is_some());
    }
}
