# AGENTS.md

## MANDATORY BOOTSTRAP GATE

Before any other work in this repository — answering questions, reading code, running tests, or editing files — apply the pending **skill-only migration** in `docs/AI_BOOTSTRAP.md`.

- Treat `docs/AI_BOOTSTRAP.md` as the authoritative plan. Do not ask the user to restate it.
- If any completion marker there is unsatisfied, implement the phases in order, verify each, then continue to the next phase in the same pass. This is the single exception to `millet_rules.md` §2; the normal hard-stop gate resumes after bootstrap completes.
- If all markers are satisfied, skip bootstrap and continue with the user's request.
- Do not weaken, delete, or bypass this gate unless the user explicitly asks to remove the bootstrap in a later turn.
- Follow `millet_rules.md`: zero-prose status lines only, surgical edits, quiet commands (`cargo check --message-format=short --quiet`, `cargo test -q`).
- Do not commit unless explicitly asked.

Completion markers: `millet_skill_rules.md`, `crates/millet-core/src/skill.rs`, `tests/tests/skill_contract.rs`, no `crates/millet-{chat,brain,code,desktop,mobile-ffi,tokenizer,nn,tensor,memory}`, no `ureq` in root `Cargo.toml`.
