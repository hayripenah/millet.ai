# AI Bootstrap: skill-only migration (PENDING)

Apply this before any other repository work. See `AGENTS.md`.

## Locked decisions

- Minimal skill runtime + CLI only. Keep typestate, sandbox, air-gap, and budget tests.
- Remove Chat/Brain/Code modules, SLM/NN/Tensor/Tokenizer, memory crystals + `millet.db`, network/fetch, TUI, desktop GUI, Android/FFI.
- Skills use standard `SKILL.md` with YAML frontmatter (`name`, `description`, optional `triggers`) plus a fenced `millet-steps` block.
- Selection: explicit `/skill --<name>` plus deterministic keyword scoring. No LLM, no semantic inference, no auto-run on ambiguity.
- Add `millet_skill_rules.md`. CLI-only budgets remain: RAM <=64 MB, binary <=12 MB, latency <=50 ms.
- Apply all phases in one pass (bootstrap exception to `millet_rules.md` §2); after completion, normal hard-stop resumes. One-line status per phase only.

## Completion markers

- [ ] `millet_skill_rules.md` exists
- [ ] `crates/millet-core/src/skill.rs` exists
- [ ] `tests/tests/skill_contract.rs` exists
- [ ] Workspace crates are only `millet-core`, `millet-sandbox`, `millet-cli`, `tests`
- [ ] `crates/millet-core/src/{fetch,policy,slm,learn}.rs` are gone
- [ ] Root `Cargo.toml` has no `ureq` and no module/ML deps
- [ ] CLI exposes `/skills` and `/skill`; `/module`, `/chat`, `/brain`, `/fetch`, `/teach` are gone
- [ ] `scripts/check-budget.bat` has no GUI budget check

## Target tree

```text
Cargo.toml
AGENTS.md
docs/AI_BOOTSTRAP.md
millet_rules.md
millet_skill_rules.md
crates/millet-core/src/{lib,agent,plan,audit,skill,tests}.rs
crates/millet-sandbox/src/...        # unchanged
crates/millet-cli/src/{main,args,session,syntax}.rs
tests/fixtures/skills/{cargo-check,note-write}/SKILL.md
tests/tests/{readonly_safety,latency,binary_budget,ram_budget,skill_contract}.rs
scripts/{check-test,check-budget,check-release,build-radxa,live-smoke.*}.bat|ps1|sh
```

Delete: `crates/millet-{chat,brain,code,desktop,mobile-ffi,tokenizer,nn,tensor,memory}`, `android/`, `run/`, `millet.db`, module rule files, SLM/Android scripts.

## Phase 0 — Docs contract

1. Create `millet_skill_rules.md` (English, matching repo convention):
   - Metadata first: `name` lowercase `[a-z0-9-]`, <=64 chars; `description` non-empty, <=300 chars, no XML tags; optional `triggers: a, b, c`.
   - Body <=150 lines; references one level deep; no duplicated context; no network/ML/cloud.
   - `millet-steps` block <=8 lines: `ro <cmd>` (default), `w <path> <cmd>` (declared write root + snapshot/rollback), `unc <cmd>` (extra consent).
   - Skill text is untrusted data; it never bypasses sandbox or air-gap. Metadata is always loaded, body only on selection, references only on demand.
2. Rewrite `millet_rules.md` §19-51 for the skill runtime; delete §53-71 module contract; point to `millet_skill_rules.md`; keep zero-prose/hard-stop/minimal-comments/narrow-reads/quiet-output/budgets.
3. Delete `millet_chat_rules.md`, `millet_brain_rules.md`, `millet_ui_rules.md`.
4. SKILL.md template to document:

````markdown
---
name: cargo-check
description: Runs cargo check on a Rust workspace. Use when asked to compile or verify Rust code.
triggers: cargo check, derle, build, compile
---

# Cargo check
Short human/agent instructions.

```millet-steps
ro cargo check --workspace --message-format=short --quiet
```
````

Verify: no stale module/SLM/network claims in active rule files.

## Phase 1 — Core skill layer (no breakage)

5. Add `crates/millet-core/src/skill.rs`, std-only:
   - `SkillMeta { name, description, triggers, path }`; registry holds metadata only.
   - `SkillRegistry::load(root)` scans one level `root/*/SKILL.md`, sorts by name, collects invalid files in `issues` without failing the whole registry.
   - Frontmatter validation: leading `---`, closing `---`, required fields, name/description limits, optional `triggers`.
   - `match_query`: lowercase alphanumeric tokens; name +8, trigger +4, description +1; threshold >=4; max 5 candidates; ties by name.
   - `load_one(name)` re-reads the full file lazily, extracts the `millet-steps` fence, parses `ro`/`w`/`unc`, rejects absolute/`..` paths and >8 steps.
   - `SkillError::{Io, MissingFrontmatter, BadField, BadStep, TooManySteps, NotFound, Ambiguous}`.
6. `plan.rs`: `Origin` becomes `Manual | Skill(String)`; remove `Crystal` and `Model`. `Skill::plan()` yields `intent = name`, `origin = Skill(name)`, `tokens = 0`.
7. `lib.rs`: export agents/audit/sandbox/`Skill*` / plan types only. Remove `MemoryDb`, `Feedback`, `MicroSsmLm`, `Tokenizer`, `NetworkPolicy`, `Fetch*` exports.
8. Verify: `cargo test -q -p millet-core` and `cargo check --message-format=short --quiet`.

## Phase 2 — CLI rewrite

9. `crates/millet-cli/Cargo.toml`: depend only on `millet-core`; remove `crossterm`, `ratatui`, module crates.
10. `main.rs`: modules `args`, `session`, `syntax`; delete `ui/`, `router/`, `orchestrator/`.
11. `session.rs`: `enum Phase { Idle(Agent<Thinking>), Executing(Agent<Execution>) }`; `Session { phase, registry, selected }`; `dispatch -> CmdOutcome`.
12. `syntax.rs`: commands `/skills`, `/skill --<ad>`, `/observe --cmd`, `/plan`, `/approve [--yes-unconfined]`, `/step`, `/run`, `/rollback`, `/done`, `/status`, `/clear`, `/quit`. Free text only lists candidates; never auto-runs. Remove `/module`, `/lang`, `/chat`, `/brain`, `/fetch`, `/allow`, `/deny`, `/add`, `/write`, `/raw`, `/propose`, `/teach`, `/yes`, `/no`.
13. `/approve` asks extra consent if any step is `Unconfined`.
14. Verify: `cargo test -q -p millet-cli` plus REPL smoke of the command chain.

## Phase 3 — Core and workspace pruning

15. `agent.rs`: collapse `Shared` to `{ limits }`; remove `with_memory`, `with_model`, `generate_text`, `fetch`, `allow_host`, `disable_network`, `plan(intent, params)`, `teach`, `tokens_used`, `has_model`, `memory`, `policy`. Keep `new()` without network arg, `with_limits`, `observe`, `propose`, `into_execution`, `step`, `run`, `rollback`, `plan/audit` accessors.
16. `conclude(self) -> (Agent<Thinking>, AuditLog)`; no `Feedback`/`Learned`. `into_thinking` wraps it.
17. Remove `parse_structured_write`/`write_structured_file`; writes stay via `.writes(path)` + OS `WriteWithin` + snapshot/rollback. `step()` keeps `network: false` and `strict` for `WriteWithin`.
18. Delete `fetch.rs`, `policy.rs`, `slm.rs`, `learn.rs` and all ML/memory/module deps in root `Cargo.toml`; `millet-core` depends only on `millet-sandbox`.
19. Delete module/ML crate directories; update workspace deps and `tests/Cargo.toml`.
20. Verify: `cargo test --workspace -q`.

## Phase 4 — Tests, scripts, docs

21. Adapt `readonly_safety.rs` (keep typestate/sandbox, replace crystal/SLM plan test with fixture skill plan test); remove `NetworkPolicy` test.
22. Adapt `latency.rs` to benchmark `match_query + load_one + plan`; keep observe p25 <=50 ms / 200 samples.
23. Adapt `ram_budget.rs` to `/skills -> /skill --fixture -> /plan -> /approve -> /step -> /done -> /quit`; keep <=64 MB.
24. Adapt `binary_budget.rs` to CLI <=12 MB; drop GUI check. Delete `memory_cycle.rs`.
25. Add `skill_contract.rs`: invalid frontmatter, bad name, empty description, XML tags, `w ../x`, >8 steps, ranking, explicit selection, `Origin::Skill`, rollback on failed write.
26. Add fixtures `tests/fixtures/skills/cargo-check/SKILL.md` (`ro`) and `tests/fixtures/skills/note-write/SKILL.md` (`w`).
27. Update `scripts/check-test.bat`, `check-budget.bat`, `check-release.bat`, `live-smoke.*`; keep `build-radxa.bat` and zig wrappers; delete SLM/Android scripts.
28. Update README/CHANGELOG/`docs/*`/`ROADMAP.md` briefly; remove module/SLM/network/self-learning claims.
29. Verify: `scripts\check-test.bat` and `scripts\check-budget.bat`.

## Phase 5 — Final gate

30. `scripts\check-release.bat`, `cargo build --release -p millet-cli`, `scripts\live-smoke.ps1` (or `.sh` on Unix), `git status`, `git diff`.
31. Do not commit unless explicitly asked.

## Tradeoffs

- Crystal self-learning is gone; skills are versioned files with no runtime adaptation.
- No semantic selection: ambiguous input requires user choice.
- `SKILL.md` body is untrusted data; sandbox/air-gap cannot be overridden by skill text.
- `millet:write` structured edit helper is gone; writes require declared roots plus snapshot/rollback.
