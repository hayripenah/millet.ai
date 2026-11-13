use millet_core::{Agent, Feedback, MemoryDb, NetworkPolicy, ReadOnlyCommand, Step};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const BUDGET: Duration = Duration::from_millis(50);

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "millet-lat-{}-{}-{name}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ))
}

fn median_ms(samples: &[Duration]) -> u128 {
    let mut v: Vec<u128> = samples.iter().map(Duration::as_millis).collect();
    v.sort_unstable();
    v[v.len() / 2]
}

#[test]
fn crystal_plan_stays_under_50ms() {
    let path = temp("crystal.db");
    let _ = std::fs::remove_file(&path);
    let mut agent = Agent::new(NetworkPolicy::Disabled).with_memory(MemoryDb::create(&path).unwrap());

    let steps = vec![
        Step::new("whoami"),
        Step::new("whoami"),
    ];
    let plan = agent.propose_for("identity check", &[], steps);
    let mut exec = agent.into_execution(plan.approve());
    assert!(exec.run());
    let done = exec.conclude(Feedback::Positive);
    agent = done.agent;

    let mut samples = Vec::with_capacity(7);
    for _ in 0..7 {
        let start = Instant::now();
        let plan = agent.plan("identity check", &[]).unwrap();
        samples.push(start.elapsed());
        assert!(plan.is_some());
        assert_eq!(plan.unwrap().tokens(), 0);
    }

    let med = median_ms(&samples);
    assert!(
        Duration::from_millis(med as u64) <= BUDGET,
        "crystal plan median {med}ms > 50ms ({samples:?})"
    );
    drop(agent);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn propose_stays_under_50ms() {
    let agent = Agent::new(NetworkPolicy::Disabled);
    let mut samples = Vec::with_capacity(9);
    for _ in 0..9 {
        let start = Instant::now();
        let plan = agent.propose(vec![Step::new("whoami"), Step::new("whoami")]);
        samples.push(start.elapsed());
        assert_eq!(plan.steps().len(), 2);
        drop(plan);
    }
    let med = median_ms(&samples);
    assert!(
        Duration::from_millis(med as u64) <= BUDGET,
        "propose median {med}ms > 50ms"
    );
}

#[test]
fn observe_median_stays_under_50ms_after_warmup() {
    let agent = Agent::new(NetworkPolicy::Disabled);
    let cmd = ReadOnlyCommand::parse("whoami").unwrap();
    for _ in 0..2 {
        let _ = agent.observe(&cmd).unwrap();
    }
    let mut samples = Vec::with_capacity(5);
    for _ in 0..5 {
        let start = Instant::now();
        let out = agent.observe(&cmd).unwrap();
        samples.push(start.elapsed());
        assert_eq!(out.exit_code, Some(0));
    }
    let med = median_ms(&samples);
    assert!(
        Duration::from_millis(med as u64) <= BUDGET,
        "observe median {med}ms > 50ms ({samples:?})"
    );
}
