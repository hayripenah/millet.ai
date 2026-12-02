use millet_core::{Agent, Origin, SkillError, SkillRegistry, Step};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "millet-skill-{}-{}-{tag}",
        std::process::id(),
        nanos
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn write_skill(root: &Path, dir: &str, content: &str) {
    let path = root.join(dir);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("SKILL.md"), content).unwrap();
}

fn meta(name: &str, description: &str, triggers: &str, steps: &str) -> String {
    format!(
        "---\nname: {name}\ndescription: {description}\ntriggers: {triggers}\n---\n\n# Skill\n\n```millet-steps\n{steps}\n```\n"
    )
}

fn load(tag: &str, dir: &str, content: &str) -> (PathBuf, SkillRegistry) {
    let root = temp_root(tag);
    write_skill(&root, dir, content);
    let registry = SkillRegistry::load(&root);
    (root, registry)
}

#[test]
fn invalid_frontmatter_is_reported_as_an_issue() {
    let (root, registry) = load("front", "broken", "no frontmatter\n");
    assert!(registry.skills().is_empty());
    assert_eq!(registry.issues().len(), 1);
    assert!(matches!(
        registry.load_one("broken"),
        Err(SkillError::NotFound(_))
    ));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn bad_name_is_rejected() {
    let (root, registry) = load(
        "name",
        "bad_name",
        &meta("bad_name", "valid description", "x", "ro echo ok"),
    );
    assert!(registry.skills().is_empty());
    assert_eq!(registry.issues().len(), 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn empty_description_is_rejected() {
    let (root, registry) = load(
        "empty",
        "empty-desc",
        "---\nname: empty-desc\ndescription:\n---\n\n```millet-steps\nro echo ok\n```\n",
    );
    assert!(registry.skills().is_empty());
    assert_eq!(registry.issues().len(), 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn markup_in_description_is_rejected() {
    let (root, registry) = load(
        "markup",
        "markup",
        &meta("markup", "contains <b>markup</b>", "x", "ro echo ok"),
    );
    assert!(registry.skills().is_empty());
    assert_eq!(registry.issues().len(), 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn parent_directory_write_is_rejected() {
    let (root, registry) = load(
        "parent",
        "bad-write",
        &meta("bad-write", "bad write path", "x", "w ../x echo bad"),
    );
    assert_eq!(registry.skills().len(), 1);
    assert!(matches!(
        registry.load_one("bad-write"),
        Err(SkillError::BadStep(_))
    ));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn more_than_eight_steps_is_rejected() {
    let steps: Vec<String> = (0..9).map(|i| format!("ro echo {i}")).collect();
    let (root, registry) = load(
        "many",
        "too-many",
        &meta("too-many", "too many steps", "x", &steps.join("\n")),
    );
    assert!(matches!(
        registry.load_one("too-many"),
        Err(SkillError::TooManySteps)
    ));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn ranking_is_bounded_and_sorted_by_name() {
    let root = temp_root("rank");
    for index in 0..6 {
        let name = format!("deploy-{index}");
        write_skill(
            &root,
            &name,
            &meta(&name, "deploys the application", "deploy", "ro echo ok"),
        );
    }
    let registry = SkillRegistry::load(&root);
    let matches = registry.match_query("deploy");
    assert_eq!(matches.len(), 5);
    let names: Vec<&str> = matches.iter().map(|meta| meta.name.as_str()).collect();
    assert_eq!(
        names,
        ["deploy-0", "deploy-1", "deploy-2", "deploy-3", "deploy-4"]
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn explicit_selection_and_skill_origin() {
    let root = temp_root("select");
    write_skill(
        &root,
        "cargo-check",
        &meta(
            "cargo-check",
            "runs cargo check",
            "cargo check, build",
            "ro cargo check --workspace --message-format=short --quiet",
        ),
    );
    let registry = SkillRegistry::load(&root);
    let selected = registry.find("cargo-check").unwrap().name.clone();
    let plan = registry.load_one(&selected).unwrap().plan();
    assert_eq!(plan.origin(), &Origin::Skill("cargo-check".into()));
    assert_eq!(plan.steps()[0].command(), "cargo check --workspace --message-format=short --quiet");
    let _ = fs::remove_dir_all(root);
}

#[cfg(windows)]
fn copy_command(src: &Path, dst: &Path) -> String {
    format!("cmd /C copy /y {} {}", src.display(), dst.display())
}

#[cfg(not(windows))]
fn copy_command(src: &Path, dst: &Path) -> String {
    format!("cp {} {}", src.display(), dst.display())
}

#[test]
fn failed_write_rolls_back_the_declared_path() {
    let root = temp_root("rollback");
    let src = root.join("src.txt");
    let missing = root.join("missing.txt");
    let dst = root.join("note.txt");
    fs::write(&src, b"new").unwrap();
    fs::write(&dst, b"old").unwrap();

    let agent = Agent::new();
    let plan = agent.propose(vec![
        Step::new(copy_command(&src, &dst)).writes(dst.clone()),
        Step::new(copy_command(&missing, &dst)).writes(dst.clone()),
    ]);
    let mut exec = agent.into_execution(plan.approve());

    assert!(exec.step().unwrap().success());
    assert!(!exec.step().unwrap().success());
    let report = exec.rollback();
    assert!(report.restored >= 2);
    assert_eq!(fs::read(&dst).unwrap(), b"old");

    let _ = fs::remove_dir_all(root);
}
