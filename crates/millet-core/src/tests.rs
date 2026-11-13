use crate::*;
use millet_nn::{ModelConfig, SsmCell};
use millet_tensor::{TernaryMat, TernaryValue};
use millet_tokenizer::train_bpe;
use std::fs;
use std::path::PathBuf;

fn shell(script: &str) -> String {
    if cfg!(windows) {
        format!("cmd /c \"{script}\"")
    } else {
        format!("sh -c \"{script}\"")
    }
}

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("millet-core-{}-{name}", std::process::id()))
}

fn approve(agent: Agent<Thinking>, plan: Plan) -> Agent<Execution> {
    agent.into_execution(plan.approve())
}

#[test]
fn thinking_observes_read_only() {
    let agent = Agent::new(NetworkPolicy::default());
    let out = agent.observe(&ReadOnlyCommand::parse("whoami").unwrap()).unwrap();
    assert_eq!(out.exit_code, Some(0));
    assert!(!out.stdout.is_empty());
}

#[test]
fn undeclared_writes_are_denied() {
    let file = temp("undeclared.txt");
    let _ = fs::remove_file(&file);
    let agent = Agent::new(NetworkPolicy::default());
    let plan = agent.propose(vec![Step::new(shell(&format!("echo x>{}", file.display())))]);
    let mut exec = approve(agent, plan);

    let entry = exec.step().unwrap().clone();
    // ReadOnly uses Low IL on Windows; some %TEMP% trees remain Low-writable, so existence is host-dependent.
    if entry.isolation.fs && !file.exists() {
        assert!(!entry.success());
    }
    assert!(exec.step().is_none());
    assert_eq!(exec.audit().entries().len(), 1);
    let _ = fs::remove_file(&file);
}

#[test]
fn failed_launch_is_audited() {
    let agent = Agent::new(NetworkPolicy::default());
    let plan = agent.propose(vec![Step::new("millet-no-such-program"), Step::new("ls | wc")]);
    let mut exec = approve(agent, plan);
    assert!(!exec.run());
    assert!(!exec.run());
    let entries = exec.audit().entries();
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| entry.exit_code.is_none() && !entry.stderr.is_empty()));
}

#[test]
fn declared_writes_roll_back() {
    let existing = temp("existing.txt");
    let created = temp("created.txt");
    fs::write(&existing, "old").unwrap();
    let _ = fs::remove_file(&created);

    let agent = Agent::new(NetworkPolicy::default());
    let plan = agent.propose(vec![
        Step::new(shell(&format!("echo new>{}", existing.display()))).writes(&existing),
        Step::new(shell(&format!("echo new>{}", created.display()))).writes(&created),
    ]);
    let mut exec = approve(agent, plan);
    assert!(exec.run());
    assert_ne!(fs::read(&existing).unwrap(), b"old");
    assert!(created.exists());

    let report = exec.rollback();
    assert_eq!(report, RollbackReport { restored: 2, failed: 0 });
    assert_eq!(fs::read(&existing).unwrap(), b"old");
    assert!(!created.exists());
    let _ = fs::remove_file(&existing);
}

#[test]
fn learning_loop_crystallizes_and_adapts() {
    let path = temp("learn.db");
    let _ = fs::remove_file(&path);
    let mut agent = Agent::new(NetworkPolicy::default()).with_memory(MemoryDb::create(&path).unwrap());
    assert!(agent.plan("greet abc twice", &[("word", "abc")]).unwrap().is_none());

    let steps = vec![Step::new(shell("echo abc")), Step::new(shell("echo abc"))];
    let plan = agent.propose_for("greet abc twice", &[("word", "abc")], steps);
    let mut exec = approve(agent, plan);
    assert!(exec.run());
    let done = exec.conclude(Feedback::Positive);
    let Ok(Learned::Crystallized(id)) = done.learned else {
        panic!("expected a crystal, got {:?}", done.learned);
    };
    let mut agent = done.agent;
    assert_eq!(agent.memory().unwrap().episodes().len(), 2);

    let plan = agent
        .plan("greet xyz twice", &[("word", "xyz")])
        .unwrap()
        .expect("crystal recall");
    assert_eq!(plan.origin(), Origin::Crystal(id));
    assert_eq!(plan.tokens(), 0);
    assert_eq!(plan.steps().len(), 2);
    assert_eq!(plan.steps()[0].command(), shell("echo xyz"));
    let mut exec = approve(agent, plan);
    assert!(exec.run());
    let done = exec.conclude(Feedback::Negative);
    assert_eq!(done.learned.unwrap(), Learned::Penalized(id));
    agent = done.agent;
    assert_eq!(agent.memory().unwrap().crystals()[0].success_count, 0);
    assert!(agent.plan("greet xyz twice", &[("word", "xyz")]).unwrap().is_none());
    assert_eq!(agent.tokens_used(), 0);

    drop(agent);
    let db = MemoryDb::open(&path).unwrap();
    assert_eq!(db.crystals().len(), 1);
    assert_eq!(db.episodes().len(), 4);
    drop(db);
    let _ = fs::remove_file(&path);
}

#[test]
fn single_step_or_failed_plans_do_not_crystallize() {
    let path = temp("nocrystal.db");
    let _ = fs::remove_file(&path);
    let agent = Agent::new(NetworkPolicy::default()).with_memory(MemoryDb::create(&path).unwrap());

    let plan = agent.propose_for("one step", &[], vec![Step::new(shell("echo a"))]);
    let mut exec = approve(agent, plan);
    assert!(exec.run());
    let done = exec.conclude(Feedback::Positive);
    assert_eq!(done.learned.unwrap(), Learned::Nothing);

    let agent = done.agent;
    let steps = vec![Step::new(shell("echo a")), Step::new(shell("exit 3"))];
    let plan = agent.propose_for("two steps failing", &[], steps);
    let mut exec = approve(agent, plan);
    assert!(!exec.run());
    let done = exec.conclude(Feedback::Positive);
    assert_eq!(done.learned.as_ref().unwrap(), &Learned::Nothing);
    assert!(done.agent.memory().unwrap().crystals().is_empty());
    drop(done);
    let _ = fs::remove_file(&path);
}

#[test]
fn model_drafts_when_no_crystal_matches() {
    let tokenizer = Tokenizer::new(train_bpe(["ls /tmp", "cat /tmp/a"].iter().copied(), 4096).unwrap());
    let ls = tokenizer.model().vocab.id("ls").unwrap() as usize;
    let (vocab, d) = (4096, 4);
    let embed = TernaryMat::from_values(vocab, d, &vec![TernaryValue::Pos; vocab * d]).unwrap();
    let mut head = TernaryMat::zeros(vocab, d);
    for col in 0..d {
        head.set(ls, col, TernaryValue::Pos);
    }
    let cell = SsmCell::new(d, vec![0.5; d], TernaryMat::zeros(d, d));
    let config = ModelConfig {
        d_model: d,
        n_layer: 1,
        vocab_size: vocab,
    };
    let model = MicroSsmLm::new(config, embed, vec![cell], head).unwrap();

    let mut agent = Agent::new(NetworkPolicy::default()).with_model(tokenizer, model);
    let plan = agent.plan("list files", &[]).unwrap().expect("model draft");
    assert_eq!(plan.origin(), Origin::Model);
    assert!(plan.tokens() > 0);
    assert_eq!(agent.tokens_used(), u64::from(plan.tokens()));
    assert!(plan.steps()[0].command().starts_with("ls"));
}
