use crate::*;

#[test]
fn thinking_observes_read_only() {
    let agent = Agent::new();
    let out = agent
        .observe(&ReadOnlyCommand::parse("whoami").unwrap())
        .unwrap();
    assert_eq!(out.exit_code, Some(0));
    assert!(!out.stdout.is_empty());
}

#[test]
fn plan_starts_with_zero_model_tokens() {
    let plan = Agent::new().propose(vec![Step::new("whoami")]);
    assert_eq!(plan.tokens(), 0);
    assert_eq!(plan.origin(), &Origin::Manual);
}

#[test]
fn shell_metacharacters_are_rejected() {
    for command in ["ls | wc", "echo x>file", "echo $HOME", "a && b"] {
        assert!(
            CommandSpec::parse(command).is_err(),
            "accepted unsafe command: {command}"
        );
    }
}

#[test]
fn failed_launch_is_audited() {
    let agent = Agent::new();
    let plan = agent.propose(vec![Step::new("millet-no-such-program")]);
    let mut exec = agent.into_execution(plan.approve());
    let entry = exec.step().unwrap();
    assert!(!entry.success());
    assert!(exec.step().is_none());
    assert_eq!(exec.audit().entries().len(), 1);
}
