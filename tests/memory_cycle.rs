use millet_core::{Agent, Feedback, MemoryDb, NetworkPolicy, Step};
use millet_memory::{quantize_f32, QuantVec, SkillCrystal, StepTemplate};
use std::path::PathBuf;
use std::time::Instant;

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "millet-memcycle-{}-{}-{name}",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ))
}

#[test]
fn memory_db_open_close_cycles_do_not_leak_handles() {
    let path = temp("cycle.db");
    let _ = std::fs::remove_file(&path);
    {
        let mut db = MemoryDb::create(&path).unwrap();
        let emb = quantize_f32(&[0.2, 0.8, 0.1, 0.0], 4).unwrap();
        db.put_crystal(SkillCrystal {
            id: 1,
            name: "probe".into(),
            steps: vec![StepTemplate {
                command: "whoami".into(),
            }],
            success_count: 1,
            embedding: emb,
        })
        .unwrap();
        db.flush().unwrap();
    }

    for i in 0..64 {
        let db = MemoryDb::open(&path).unwrap();
        assert_eq!(db.crystals().len(), 1, "cycle {i}");
        drop(db);
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn agent_learn_cycles_keep_stable_crystal_count() {
    let path = temp("learn.db");
    let _ = std::fs::remove_file(&path);
    let mut agent = Agent::new(NetworkPolicy::Disabled).with_memory(MemoryDb::create(&path).unwrap());

    for round in 0..8 {
        let intent = format!("round-{round}");
        let plan = agent.propose_for(&intent, &[], vec![Step::new("whoami"), Step::new("whoami")]);
        let mut exec = agent.into_execution(plan.approve());
        assert!(exec.run(), "round {round}");
        let done = exec.conclude(Feedback::Positive);
        agent = done.agent;
    }

    let crystals = agent.memory().unwrap().crystals().len();
    assert!(crystals >= 1);
    assert!(
        crystals <= 16,
        "crystal count grew unboundedly: {crystals}"
    );

    for round in 0..8 {
        let intent = format!("round-{round}");
        let plan = agent.plan(&intent, &[]).unwrap();
        assert!(plan.is_some(), "missing crystal for {intent}");
        let mut exec = agent.into_execution(plan.unwrap().approve());
        assert!(exec.run());
        let done = exec.conclude(Feedback::Positive);
        agent = done.agent;
    }
    let after = agent.memory().unwrap().crystals().len();
    assert_eq!(after, crystals);
    drop(agent);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn quant_vec_roundtrip_is_bounded() {
    let mut bytes = 0usize;
    for n in 0..256 {
        let v: Vec<f32> = (0..64).map(|i| ((i + n) as f32) * 0.01).collect();
        let q: QuantVec = quantize_f32(&v, 64).unwrap();
        bytes = bytes.saturating_add(q.data.len());
        let _ = q.dequantize();
    }
    assert!(bytes <= 64 * 256);
}
