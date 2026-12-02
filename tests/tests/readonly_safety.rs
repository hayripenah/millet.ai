use millet_core::{Access, Agent, Origin, SkillRegistry, Step};
use std::path::PathBuf;

fn registry() -> SkillRegistry {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/skills");
    SkillRegistry::load(root)
}

#[test]
fn fixture_skill_plan_is_read_only() {
    let registry = registry();
    let skill = registry.load_one("cargo-check").unwrap();
    let plan = skill.plan();

    assert_eq!(plan.origin(), &Origin::Skill("cargo-check".into()));
    assert_eq!(plan.intent(), Some("cargo-check"));
    assert_eq!(plan.tokens(), 0);
    assert_eq!(plan.steps().len(), 1);
    assert!(matches!(plan.steps()[0].access(), Access::ReadOnly));

    let exec = Agent::new().into_execution(plan.approve());
    assert!(exec.audit().entries().is_empty());
}

#[test]
fn fixture_write_skill_declares_write_root() {
    let registry = registry();
    let skill = registry.load_one("note-write").unwrap();
    let plan = skill.plan();

    match plan.steps()[0].access() {
        Access::Writes(paths) => assert_eq!(paths, &[PathBuf::from("note.txt")]),
        other => panic!("expected writes, got {other:?}"),
    }
}

#[test]
fn execution_requires_an_approved_plan() {
    let agent = Agent::new();
    let plan = agent.propose(vec![Step::new("uname -a")]);
    let exec = agent.into_execution(plan.approve());
    assert_eq!(exec.plan().steps()[0].command(), "uname -a");
    assert!(exec.audit().entries().is_empty());

    let (thinking, audit) = exec.into_thinking();
    assert!(audit.entries().is_empty());
    drop(thinking);
}
