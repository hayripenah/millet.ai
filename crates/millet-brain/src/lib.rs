#![forbid(unsafe_code)]

use millet_chat::Lang;
use millet_core::embed_text;
use millet_memory::MemoryDb;

const SOFT_THRESHOLD: f32 = 0.55;
const CANDIDATES: usize = 6;
const SUCCESS_BOOST: f32 = 0.08;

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
    out.truncate(limit.max(1));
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

/// Build a teach offer from the latest successful episodes that are not already crystals.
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
        if cmds.len() >= 3 {
            break;
        }
    }
    cmds.reverse();
    if cmds.len() < 2 {
        return None;
    }
    let name = cmds.first()?.clone();
    let already = db.crystals().iter().any(|c| {
        c.name == name
            || c.steps.iter().any(|t| t.command.ends_with(name.as_str()))
    });
    if already {
        return None;
    }
    Some(TeachOffer {
        name,
        commands: cmds,
    })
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
}
