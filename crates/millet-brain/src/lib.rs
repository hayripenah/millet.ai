#![forbid(unsafe_code)]

use millet_chat::Lang;
use millet_core::{embed_text, Access, Step};
use millet_memory::MemoryDb;

pub const MODULE_ID: &str = "brain";
pub const MODULE_FLAG: &str = "--brain";
pub const BADGE_TR: &str = "[Beyin]";
pub const BADGE_EN: &str = "[Brain]";

pub const EMBED_DIM: usize = 64;
pub const SOFT_THRESHOLD: f32 = 0.55;
pub const CANDIDATES: usize = 6;
pub const DEFAULT_HINT_LIMIT: usize = 3;
pub const TEACH_WINDOW: usize = 3;
pub const SUCCESS_BOOST: f32 = 0.08;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Brain {
    enabled: bool,
}

impl Brain {
    pub const fn new() -> Self {
        Self { enabled: false }
    }

    pub const fn enabled() -> Self {
        Self { enabled: true }
    }

    pub fn enable(&mut self) {
        self.enabled = true;
    }

    pub fn disable(&mut self) {
        self.enabled = false;
    }

    pub const fn is_enabled(self) -> bool {
        self.enabled
    }

    pub fn rank_near(&self, db: &MemoryDb, intent: &str, limit: usize) -> Vec<CrystalHint> {
        if !self.enabled {
            return Vec::new();
        }
        rank_near(db, intent, limit)
    }

    pub fn miss_hint(&self, lang: Lang, task: &str, near: &[CrystalHint]) -> Option<String> {
        if !self.enabled {
            return None;
        }
        Some(format_miss_hint(lang, task, near))
    }

    pub fn teach_prompt(&self, lang: Lang, offer: &TeachOffer) -> Option<String> {
        if !self.enabled {
            return None;
        }
        Some(format_teach_prompt(lang, offer))
    }

    pub fn candidate_from_episodes(&self, db: &MemoryDb) -> Option<TeachOffer> {
        if !self.enabled {
            return None;
        }
        candidate_from_episodes(db)
    }

    /// Propose read-only (and privilege-marked) ops steps — Thinking only; host executes.
    pub fn draft_ops(&self, prompt: &str) -> Vec<Step> {
        if !self.enabled {
            return Vec::new();
        }
        draft_ops_steps(prompt)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CrystalHint {
    pub id: u64,
    pub name: String,
    pub score: f32,
    pub success_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeachOffer {
    pub name: String,
    pub commands: Vec<String>,
}

pub fn badge(lang: Lang) -> &'static str {
    match lang {
        Lang::Tr => BADGE_TR,
        Lang::En => BADGE_EN,
    }
}

pub fn rank_near(db: &MemoryDb, intent: &str, limit: usize) -> Vec<CrystalHint> {
    let query = embed_text(intent);
    let Ok(hits) = db.search_crystals(&query, CANDIDATES) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for hit in hits {
        let Some(crystal) = db.crystals().iter().find(|c| c.id == hit.id) else {
            continue;
        };
        if crystal.success_count == 0 {
            continue;
        }
        let boosted = hit.score * (1.0 + (crystal.success_count as f32).ln_1p() * SUCCESS_BOOST);
        if boosted < SOFT_THRESHOLD {
            continue;
        }
        out.push(CrystalHint {
            id: crystal.id,
            name: crystal.name.clone(),
            score: boosted,
            success_count: crystal.success_count,
        });
    }
    out.sort_by(|a, b| b.score.total_cmp(&a.score));
    let cap = if limit == 0 { 1 } else { limit };
    out.truncate(cap);
    out
}

pub fn format_miss_hint(lang: Lang, task: &str, near: &[CrystalHint]) -> String {
    match lang {
        Lang::Tr => {
            let mut s = format!(
                "beyin: «{task}» için hazır plan yok. Öğret: add <cmd> → propose <isim> → y"
            );
            if !near.is_empty() {
                let names: Vec<_> = near
                    .iter()
                    .map(|h| format!("{} ({:.2})", h.name, h.score))
                    .collect();
                s.push_str(&format!(" · yakın kristaller: {}", names.join(", ")));
            }
            s
        }
        Lang::En => {
            let mut s = format!(
                "brain: no plan for «{task}». Teach: add <cmd> → propose <name> → y"
            );
            if !near.is_empty() {
                let names: Vec<_> = near
                    .iter()
                    .map(|h| format!("{} ({:.2})", h.name, h.score))
                    .collect();
                s.push_str(&format!(" · near crystals: {}", names.join(", ")));
            }
            s
        }
    }
}

pub fn format_teach_prompt(lang: Lang, offer: &TeachOffer) -> String {
    match lang {
        Lang::Tr => format!(
            "beyin önerisi: son başarılı epizotları «{}» kristali yap ({}) — y kabul · n geç",
            offer.name,
            offer.commands.join(" | ")
        ),
        Lang::En => format!(
            "brain offer: crystallize recent wins as «{}» ({}) — y accept · n skip",
            offer.name,
            offer.commands.join(" | ")
        ),
    }
}

pub fn candidate_from_episodes(db: &MemoryDb) -> Option<TeachOffer> {
    let mut cmds: Vec<String> = Vec::new();
    for ep in db.episodes().iter().rev() {
        if ep.exit_code != 0 {
            continue;
        }
        let cmd = ep.command.trim();
        if cmd.is_empty() {
            continue;
        }
        if cmds.last().map(|c| c.as_str()) == Some(cmd) {
            continue;
        }
        cmds.push(cmd.to_owned());
        if cmds.len() >= TEACH_WINDOW {
            break;
        }
    }
    cmds.reverse();
    if cmds.len() < 2 {
        return None;
    }
    let name = cmds.first()?.clone();
    let already = db.crystals().iter().any(|c| {
        c.name == name || c.steps.iter().any(|t| t.command.ends_with(name.as_str()))
    });
    if already {
        return None;
    }
    Some(TeachOffer {
        name,
        commands: cmds,
    })
}

/// Deterministic ops plan templates from prompt (RO first). Never opens sockets.
pub fn draft_ops_steps(prompt: &str) -> Vec<Step> {
    let lower: String = prompt.chars().flat_map(char::to_lowercase).collect();
    let folded = lower
        .chars()
        .map(|c| match c {
            'ı' | 'İ' => 'i',
            'ş' | 'Ş' => 's',
            'ğ' | 'Ğ' => 'g',
            'ü' | 'Ü' => 'u',
            'ö' | 'Ö' => 'o',
            'ç' | 'Ç' => 'c',
            other => other,
        })
        .collect::<String>();

    let mut cmds: Vec<String> = Vec::new();

    if folded.contains("whoami") || folded.contains("kullanici") || folded.contains("identity") {
        push_cmd(&mut cmds, "whoami");
    }
    if folded.contains("hostname") || folded.contains("makine") || folded.contains("host name") {
        push_cmd(&mut cmds, "hostname");
    }
    if folded.contains("uname") || folded.contains("kernel") || folded.contains("os ") {
        push_cmd(&mut cmds, "uname");
    }
    if folded.contains(" process")
        || folded.contains("process ")
        || folded.contains("islem")
        || folded.split_whitespace().any(|w| w == "ps")
    {
        push_cmd(&mut cmds, "ps");
    }
    if folded.contains("disk")
        || folded.contains("storage")
        || folded.split_whitespace().any(|w| w == "df")
    {
        push_cmd(&mut cmds, "df");
    }
    if folded.contains("ipconfig")
        || folded.contains("ifconfig")
        || folded.contains("network")
        || folded.contains("ag ")
        || folded.contains(" ag")
    {
        #[cfg(windows)]
        push_cmd(&mut cmds, "ipconfig");
        #[cfg(not(windows))]
        push_cmd(&mut cmds, "uname");
    }
    if folded.contains("systeminfo") || folded.contains("sistem") || folded.contains("system") {
        #[cfg(windows)]
        push_cmd(&mut cmds, "systeminfo");
        #[cfg(not(windows))]
        {
            push_cmd(&mut cmds, "uname");
            push_cmd(&mut cmds, "whoami");
        }
    }
    if folded.contains("terminal") || folded.contains("shell") || folded.contains("kontrol") {
        push_cmd(&mut cmds, "whoami");
        push_cmd(&mut cmds, "uname");
    }

    for token in prompt.split_whitespace() {
        let t = token.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_');
        let tl = t.to_ascii_lowercase();
        if matches!(
            tl.as_str(),
            "whoami" | "hostname" | "uname" | "ps" | "df" | "ipconfig" | "systeminfo" | "ls"
        ) {
            push_cmd(&mut cmds, &tl);
        }
    }

    if cmds.is_empty()
        && (folded.contains("sistem")
            || folded.contains("system")
            || folded.contains("terminal")
            || folded.contains("ayar")
            || folded.contains("network")
            || folded.contains("ag "))
    {
        push_cmd(&mut cmds, "whoami");
        push_cmd(&mut cmds, "uname");
    }

    if (folded.contains("sudo")
        || folded.contains("pkexec")
        || folded.contains("runas")
        || folded.contains("admin")
        || folded.contains("root"))
        && cmds.is_empty()
    {
        push_cmd(&mut cmds, "whoami");
    }

    let mut steps: Vec<Step> = cmds.into_iter().map(Step::new).collect();
    if folded.contains("sudo ") || folded.starts_with("sudo") {
        if let Some(base) = steps.first().map(|s| s.command().to_owned()) {
            steps = vec![Step::new(format!("sudo {base}")).unconfined()];
        }
    }

    steps
}

fn push_cmd(cmds: &mut Vec<String>, cmd: &str) {
    if !cmds.iter().any(|c| c == cmd) {
        cmds.push(cmd.to_owned());
    }
}

/// Host privilege gate: true means user `--y`/`--n` consent is required before Execution.
pub fn access_needs_privilege(access: &Access) -> bool {
    matches!(access, Access::Unconfined)
}

pub fn command_needs_privilege(command: &str) -> bool {
    let lower = command.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    let head = lower.split_whitespace().next().unwrap_or("");
    matches!(
        head,
        "sudo"
            | "doas"
            | "pkexec"
            | "runas"
            | "su"
            | "sudoedit"
            | "machinectl"
            | "nsenter"
    ) || lower.starts_with("sudo ")
        || lower.starts_with("doas ")
        || lower.starts_with("pkexec ")
        || lower.starts_with("runas ")
        || lower.contains(" elevat")
        || lower.contains("--elevat")
}

pub fn step_needs_privilege(step: &Step) -> bool {
    access_needs_privilege(step.access()) || command_needs_privilege(step.command())
}

pub fn plan_needs_privilege(steps: &[Step]) -> bool {
    steps.iter().any(step_needs_privilege)
}

pub fn format_privilege_consent(lang: Lang, command: &str) -> String {
    match lang {
        Lang::Tr => format!(
            "beyin: «{command}» yükseltilmiş / Unconfined yetki ister — onay: --y · red: --n"
        ),
        Lang::En => format!(
            "brain: «{command}» needs elevated / Unconfined privilege — approve: --y · deny: --n"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use millet_memory::{quantize_f32, Episode, Feedback, SkillCrystal, StepTemplate};
    use std::path::PathBuf;

    fn tmp_db() -> (MemoryDb, PathBuf) {
        let path = std::env::temp_dir().join(format!(
            "millet-brain-test-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_file(&path);
        (MemoryDb::create(&path).unwrap(), path)
    }

    #[test]
    fn default_disabled_is_noop() {
        let (mut db, path) = tmp_db();
        let emb = embed_text("whoami identity");
        db.put_crystal(SkillCrystal {
            id: 1,
            name: "whoami identity".into(),
            steps: vec![
                StepTemplate {
                    command: "P".into(),
                },
                StepTemplate {
                    command: "R\twhoami".into(),
                },
            ],
            success_count: 5,
            embedding: emb,
        })
        .unwrap();
        let brain = Brain::new();
        assert!(!brain.is_enabled());
        assert!(brain.rank_near(&db, "whoami identity check", 3).is_empty());
        assert!(brain.candidate_from_episodes(&db).is_none());
        assert!(brain.miss_hint(Lang::En, "x", &[]).is_none());
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn enable_allows_recall() {
        let (mut db, path) = tmp_db();
        let emb = embed_text("whoami identity");
        db.put_crystal(SkillCrystal {
            id: 1,
            name: "whoami identity".into(),
            steps: vec![
                StepTemplate {
                    command: "P".into(),
                },
                StepTemplate {
                    command: "R\twhoami".into(),
                },
            ],
            success_count: 5,
            embedding: emb,
        })
        .unwrap();
        let mut brain = Brain::new();
        brain.enable();
        let near = brain.rank_near(&db, "whoami identity check", 3);
        assert!(!near.is_empty());
        assert!(near[0].score >= SOFT_THRESHOLD);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn ranks_boosted_crystal() {
        let (mut db, path) = tmp_db();
        let emb = embed_text("whoami identity");
        db.put_crystal(SkillCrystal {
            id: 1,
            name: "whoami identity".into(),
            steps: vec![
                StepTemplate {
                    command: "P".into(),
                },
                StepTemplate {
                    command: "R\twhoami".into(),
                },
            ],
            success_count: 5,
            embedding: emb,
        })
        .unwrap();
        let near = rank_near(&db, "whoami identity check", 3);
        assert!(!near.is_empty());
        assert!(near[0].score >= SOFT_THRESHOLD);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn episode_candidate_needs_two_wins() {
        let (mut db, path) = tmp_db();
        let emb = quantize_f32(&[0.1; 64], 64).unwrap();
        db.put_episode(Episode {
            id: 1,
            command: "whoami".into(),
            exit_code: 0,
            feedback: Feedback::Positive,
            embedding: emb.clone(),
        })
        .unwrap();
        db.put_episode(Episode {
            id: 2,
            command: "hostname".into(),
            exit_code: 0,
            feedback: Feedback::Positive,
            embedding: emb,
        })
        .unwrap();
        let offer = candidate_from_episodes(&db).unwrap();
        assert_eq!(offer.commands.len(), 2);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn privilege_marks_unconfined_and_sudo() {
        assert!(access_needs_privilege(&Access::Unconfined));
        assert!(!access_needs_privilege(&Access::ReadOnly));
        assert!(command_needs_privilege("sudo apt update"));
        assert!(command_needs_privilege("pkexec bash"));
        assert!(!command_needs_privilege("whoami"));
        let elev = Step::new("id").unconfined();
        assert!(step_needs_privilege(&elev));
        assert!(plan_needs_privilege(&[Step::new("ls"), elev]));
        assert!(!plan_needs_privilege(&[Step::new("ls")]));
    }

    #[test]
    fn badges_bilingual() {
        assert_eq!(badge(Lang::Tr), "[Beyin]");
        assert_eq!(badge(Lang::En), "[Brain]");
    }

    #[test]
    fn empty_recall_ok() {
        let (db, path) = tmp_db();
        assert!(rank_near(&db, "nothing matches", 3).is_empty());
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn draft_ops_whoami_and_disabled_noop() {
        assert!(Brain::new().draft_ops("whoami çalıştır").is_empty());
        let steps = Brain::enabled().draft_ops("whoami ve hostname kontrol");
        assert!(steps.iter().any(|s| s.command() == "whoami"));
        assert!(steps.iter().any(|s| s.command() == "hostname"));
    }
}
