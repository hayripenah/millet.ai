use crate::audit::{AuditEntry, AuditLog};
use crate::plan::{Access, Origin, Plan, Step};
use millet_memory::{
    quantize_f32, Episode, Feedback, MemoryDb, MemoryError, QuantVec, SkillCrystal, StepTemplate,
};

const DIM: usize = 64;
const RECALL_THRESHOLD: f32 = 0.85;
const ADAPT_RATE: f32 = 0.1;
const EPISODE_CAP: usize = 4096;
const RECALL_CANDIDATES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Learned {
    Nothing,
    Crystallized(u64),
    Reinforced(u64),
    Penalized(u64),
}

// Invariant: `masked` has every param value replaced by `{key}`, so one crystal serves all values.
#[derive(Debug)]
pub(crate) struct Intent {
    masked: String,
    params: Vec<(String, String)>,
}

impl Intent {
    pub(crate) fn new(text: &str, params: &[(&str, &str)]) -> Self {
        let mut params: Vec<(String, String)> = params
            .iter()
            .filter(|(key, value)| {
                !key.is_empty() && !value.is_empty() && !key.contains(['\t', '{', '}'])
            })
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        params.sort_by(|a, b| b.1.len().cmp(&a.1.len()));
        let mut intent = Self {
            masked: String::new(),
            params,
        };
        intent.masked = intent.mask(text);
        intent
    }

    pub(crate) fn text(&self) -> &str {
        &self.masked
    }

    fn mask(&self, text: &str) -> String {
        self.params.iter().fold(text.to_owned(), |text, (key, value)| {
            text.replace(value.as_str(), &format!("{{{key}}}"))
        })
    }

    fn embedding(&self) -> QuantVec {
        embed(&self.masked)
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

// Hashed bag-of-words; FNV keeps persisted embeddings stable across runs and platforms.
fn embed(text: &str) -> QuantVec {
    let mut v = [0f32; DIM];
    let lower = text.to_lowercase();
    for word in lower.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()) {
        let hash = fnv1a(word.as_bytes());
        v[(hash % DIM as u64) as usize] += if hash >> 63 == 0 { 1.0 } else { -1.0 };
    }
    quantize(v, true)
}

fn quantize(mut v: [f32; DIM], unit: bool) -> QuantVec {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1.0 || (unit && norm > 0.0) {
        v.iter_mut().for_each(|x| *x /= norm);
    }
    quantize_f32(&v, DIM).unwrap_or_else(|_| QuantVec {
        scale: 1.0,
        data: vec![0; DIM],
    })
}

fn dot(a: &[f32; DIM], b: &[f32; DIM]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

// Rank-1 / contextual bandit: e ← Π_{||e||≤1}(e + η (y − e·c) c).
fn rank1_adapt(current: &QuantVec, context: &QuantVec, success: bool) -> Option<QuantVec> {
    if current.dim() != DIM || context.dim() != DIM {
        return None;
    }
    let e = current.dequantize();
    let c = context.dequantize();
    let mut e_arr = [0f32; DIM];
    let mut c_arr = [0f32; DIM];
    e_arr.copy_from_slice(&e[..DIM]);
    c_arr.copy_from_slice(&c[..DIM]);
    let y = if success { 1.0 } else { -1.0 };
    let err = y - dot(&e_arr, &c_arr);
    let mut v = [0f32; DIM];
    for i in 0..DIM {
        v[i] = e_arr[i] + ADAPT_RATE * err * c_arr[i];
    }
    Some(quantize(v, false))
}

fn fields(step: &Step) -> Option<Vec<String>> {
    let mut fields = match step.access() {
        Access::ReadOnly => vec!["R".to_owned()],
        Access::Unconfined => vec!["U".to_owned()],
        Access::Writes(paths) => {
            let mut fields = vec!["W".to_owned()];
            for path in paths {
                fields.push(path.to_str()?.to_owned());
            }
            fields
        }
    };
    fields.push(step.command().to_owned());
    Some(fields)
}

// Crystal layout: a "P\t<keys>" header, then one "<R|U|W>\t[paths\t]<command>" template per step.
fn templates(intent: &Intent, steps: &[Step]) -> Option<Vec<StepTemplate>> {
    let mut header = vec!["P"];
    header.extend(intent.params.iter().map(|(key, _)| key.as_str()));
    let mut out = vec![StepTemplate {
        command: header.join("\t"),
    }];
    for step in steps {
        let mut fields = fields(step)?;
        for field in &mut fields[1..] {
            if field.contains('\t') {
                return None;
            }
            *field = intent.mask(field);
        }
        out.push(StepTemplate {
            command: fields.join("\t"),
        });
    }
    Some(out)
}

fn decode(template: &str) -> Option<Step> {
    let mut fields: Vec<&str> = template.split('\t').collect();
    let step = Step::new(fields.pop()?);
    let (tag, paths) = fields.split_first()?;
    match (*tag, paths) {
        ("R", []) => Some(step),
        ("U", []) => Some(step.unconfined()),
        ("W", [_, ..]) => Some(paths.iter().fold(step, |step, path| step.writes(*path))),
        _ => None,
    }
}

fn instantiate(crystal: &SkillCrystal, intent: &Intent) -> Option<Vec<Step>> {
    let (header, steps) = crystal.steps.split_first()?;
    let mut keys = header.command.split('\t');
    if keys.next()? != "P" {
        return None;
    }
    let mut bound = Vec::new();
    for key in keys {
        let (_, value) = intent.params.iter().find(|(name, _)| name == key)?;
        bound.push((format!("{{{key}}}"), value));
    }
    steps
        .iter()
        .map(|template| {
            let text = bound
                .iter()
                .fold(template.command.clone(), |text, (slot, value)| text.replace(slot, value));
            decode(&text)
        })
        .collect()
}

pub(crate) fn recall(db: &MemoryDb, intent: &Intent) -> Option<(u64, Vec<Step>)> {
    let hits = db
        .search_crystals(&intent.embedding(), RECALL_CANDIDATES)
        .ok()?;
    let mut ranked: Vec<(f32, u64)> = Vec::new();
    for hit in hits {
        let Some(crystal) = db.crystals().iter().find(|crystal| crystal.id == hit.id) else {
            continue;
        };
        // Retired crystals (success_count==0 after penalties) stay stored but are not recalled.
        if crystal.success_count == 0 {
            continue;
        }
        let boosted = hit.score * (1.0 + (crystal.success_count as f32).ln_1p() * 0.08);
        if boosted < RECALL_THRESHOLD {
            continue;
        }
        ranked.push((boosted, hit.id));
    }
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, id) in ranked {
        let Some(crystal) = db.crystals().iter().find(|crystal| crystal.id == id) else {
            continue;
        };
        if let Some(steps) = instantiate(crystal, intent) {
            return Some((id, steps));
        }
    }
    None
}

/// Stable FNV bag-of-words embedding used by crystals/episodes (dim=64).
pub fn embed_text(text: &str) -> QuantVec {
    embed(text)
}

pub(crate) fn teach_crystal(
    db: &mut MemoryDb,
    intent: &Intent,
    steps: &[Step],
) -> Result<Learned, MemoryError> {
    if steps.is_empty() {
        return Ok(Learned::Nothing);
    }
    crystallize(db, intent, steps)
}

fn adapt(db: &mut MemoryDb, id: u64, intent: &Intent, success: bool) -> Result<Learned, MemoryError> {
    let Some(mut crystal) = db.crystals().iter().find(|crystal| crystal.id == id).cloned() else {
        return Ok(Learned::Nothing);
    };
    let Some(embedding) = rank1_adapt(&crystal.embedding, &intent.embedding(), success) else {
        return Ok(Learned::Nothing);
    };
    crystal.embedding = embedding;
    if success {
        crystal.success_count = crystal.success_count.saturating_add(1);
    } else {
        crystal.success_count = crystal.success_count.saturating_sub(1);
    }
    db.put_crystal(crystal)?;
    Ok(if success {
        Learned::Reinforced(id)
    } else {
        Learned::Penalized(id)
    })
}

fn crystallize(db: &mut MemoryDb, intent: &Intent, steps: &[Step]) -> Result<Learned, MemoryError> {
    let Some(templates) = templates(intent, steps) else {
        return Ok(Learned::Nothing);
    };
    let existing = db.crystals().iter().find(|crystal| crystal.name == intent.masked);
    let id = match existing {
        Some(crystal) => crystal.id,
        None => db.crystals().iter().map(|crystal| crystal.id).max().map_or(1, |id| id + 1),
    };
    db.put_crystal(SkillCrystal {
        id,
        name: intent.masked.clone(),
        steps: templates,
        success_count: 1,
        embedding: intent.embedding(),
    })?;
    Ok(Learned::Crystallized(id))
}

pub(crate) fn record(
    db: &mut MemoryDb,
    plan: &Plan,
    audit: &AuditLog,
    feedback: Feedback,
    rolled_back: bool,
) -> Result<Learned, MemoryError> {
    let mut next_id = db.episodes().iter().map(|episode| episode.id).max().map_or(1, |id| id + 1);
    for entry in audit.entries() {
        if db.episodes().len() >= EPISODE_CAP {
            db.evict_episodes(EPISODE_CAP.saturating_sub(1))?;
        }
        db.put_episode(Episode {
            id: next_id,
            command: entry.command.clone(),
            exit_code: entry.exit_code.unwrap_or(-1),
            feedback,
            embedding: embed(&entry.command),
        })?;
        next_id += 1;
    }

    let complete = audit.entries().len() == plan.steps.len()
        && audit.entries().iter().all(AuditEntry::success);
    let success = complete && !rolled_back && feedback != Feedback::Negative;
    let learned = match (&plan.intent, plan.origin) {
        (Some(intent), Origin::Crystal(id)) => adapt(db, id, intent, success)?,
        (Some(intent), _) if success && plan.steps.len() >= 2 => {
            crystallize(db, intent, &plan.steps)?
        }
        _ => Learned::Nothing,
    };
    db.flush()?;
    Ok(learned)
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn rank1_moves_toward_context_on_success() {
        let ctx = embed("hello world task");
        let base = embed("other topic");
        let adapted = rank1_adapt(&base, &ctx, true).unwrap();
        let before = base.dot(&ctx).unwrap();
        let after = adapted.dot(&ctx).unwrap();
        assert!(after >= before - 1e-3);
    }

    #[test]
    fn rank1_moves_away_on_failure() {
        let ctx = embed("hello world task");
        let base = embed("hello world task");
        let adapted = rank1_adapt(&base, &ctx, false).unwrap();
        let before = base.dot(&ctx).unwrap();
        let after = adapted.dot(&ctx).unwrap();
        assert!(after <= before + 1e-3);
    }
}
