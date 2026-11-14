use millet_core::{Agent, Domain, NetworkPolicy, Step};

#[test]
fn network_is_disabled_by_default() {
    let policy = NetworkPolicy::default();
    assert_eq!(policy, NetworkPolicy::Disabled);
    assert!(!policy.allows(&Domain::new("example.com").unwrap()));
}

#[test]
fn explicit_allow_is_limited_to_listed_domains() {
    let allowed = Domain::new("Docs.RS").unwrap();
    let policy = NetworkPolicy::ExplicitAllow(vec![allowed.clone()]);
    assert!(policy.allows(&allowed));
    assert!(policy.allows(&Domain::new("static.docs.rs").unwrap()));
    assert!(!policy.allows(&Domain::new("notdocs.rs").unwrap()));
    assert!(!policy.allows(&Domain::new("example.com").unwrap()));
    assert!(Domain::new("bad host/").is_none());
}

#[test]
fn execution_requires_an_approved_plan() {
    let agent = Agent::new(NetworkPolicy::default());
    let plan = agent.propose(vec![Step::new("uname -a")]);
    let exec = agent.into_execution(plan.approve());
    assert_eq!(exec.plan().steps()[0].command(), "uname -a");
    assert!(exec.audit().entries().is_empty());

    let (thinking, audit) = exec.into_thinking();
    assert_eq!(thinking.policy(), &NetworkPolicy::Disabled);
    assert!(audit.entries().is_empty());
}
