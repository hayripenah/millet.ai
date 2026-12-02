use millet_core::{Agent, ReadOnlyCommand, SkillRegistry};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BUDGET: Duration = Duration::from_millis(50);

fn registry() -> SkillRegistry {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/skills");
    SkillRegistry::load(root)
}

fn median_ms(samples: &[Duration]) -> u128 {
    let mut v: Vec<u128> = samples.iter().map(Duration::as_millis).collect();
    v.sort_unstable();
    v[v.len() / 2]
}

fn percentile_ms(samples: &[Duration], pct: usize) -> u128 {
    let mut v: Vec<u128> = samples.iter().map(Duration::as_millis).collect();
    v.sort_unstable();
    let idx = ((v.len().saturating_sub(1)) * pct) / 100;
    v[idx]
}

#[test]
fn skill_select_load_plan_stays_under_50ms() {
    let registry = registry();
    for _ in 0..5 {
        let skill = registry.load_one("cargo-check").unwrap();
        let _ = skill.plan();
    }

    let mut samples = Vec::with_capacity(9);
    for _ in 0..9 {
        let start = Instant::now();
        let matches = registry.match_query("cargo build compile");
        let skill = registry.load_one("cargo-check").unwrap();
        let plan = skill.plan();
        samples.push(start.elapsed());
        assert_eq!(matches[0].name, "cargo-check");
        assert_eq!(plan.steps().len(), 1);
    }

    let med = median_ms(&samples);
    assert!(
        Duration::from_millis(med as u64) <= BUDGET,
        "skill match+load+plan median {med}ms > 50ms ({samples:?})"
    );
}

#[test]
fn observe_p25_stays_under_50ms_after_warmup() {
    let agent = Agent::new();
    let cmd = ReadOnlyCommand::parse("whoami").unwrap();
    for _ in 0..5 {
        let _ = agent.observe(&cmd).unwrap();
    }
    let mut samples = Vec::with_capacity(200);
    for _ in 0..200 {
        let start = Instant::now();
        let out = agent.observe(&cmd).unwrap();
        samples.push(start.elapsed());
        assert_eq!(out.exit_code, Some(0));
    }
    let p25 = percentile_ms(&samples, 25);
    assert!(
        Duration::from_millis(p25 as u64) <= BUDGET,
        "observe p25 {p25}ms > 50ms ({samples:?})"
    );
}
