# millet.ai Brain Rules (Mandatory)

These rules apply to the optional **Brain / Beyin** capability module (`millet-brain`) and every host that enables it. Violations are bugs. This file is English; UI badges are bilingual.

---

## 1. Module identity

1. **Name:** Brain (English) / Beyin (Turkish). Module id: `brain`. Flag: `--brain`.
2. **Role:** Opt-in **memory / recall muscle** — crystal near-miss ranking, teach offers, and Rank-1 learn assist after host-approved outcomes.
3. **Default:** **OFF**. Fresh sessions MUST NOT run Brain hot-path work until the host enables the module.
4. **Not authority:** Brain NEVER owns shell execution, plan approval, sandbox policy, or network policy.

---

## 2. Activation contract (host)

1. Host enables via `/module --brain` (alone or with other module flags). Listing uses `/module --list`.
2. Grammar matches product slash/`--flag` rules (`/module`, `--brain`). Brain documents the contract; CLI parsing lives in the host, not in this crate.
3. While disabled: **zero** embed/search/teach formatting on free-form dispatch; no candidate scans; no Rank-1 assist calls from Brain entry points.
4. Enable state is session-scoped unless the host persists it later; Brain MUST treat missing/false as disabled.

---

## 3. UI badge

1. Turkish UI badge: `[Beyin]`. English UI badge: `[Brain]`.
2. Badges appear only when the module is active (status / splash / collapsible headers), e.g. `ready · [Beyin] · …` or EN equivalent.
3. Badge chrome is **gray / secondary** per [`millet_ui_rules.md`](millet_ui_rules.md). No decorative color for Brain chrome.
4. Multi-step Brain actions (recall, teach offer, learn) that emit multi-line detail MUST use collapsible thinking/planning sections when shown in chat/transcript.

---

## 4. Responsibilities

1. **Recall:** Embed intent, search local crystals (mmap DB), soft-rank near hits with success boost; skip retired crystals (`success_count == 0`).
2. **Teach / crystal hints:** On miss, emit near-miss hints and optional `TeachOffer` from recent successful episodes; never force crystallize.
3. **Rank-1 learn assist:** After host `conclude` / feedback, assist reinforce/penalize/crystallize paths already owned by core learning — Brain proposes or formats; core persists.
4. **Ops plan draft (Thinking only):** `draft_ops` / `draft_ops_steps` MAY emit candidate `Step` lists for terminal / network-check / settings **inspection** (read-only first; privilege marks when elevation heuristics hit). The **host** merges into a pending plan; **core** `Agent<Execution>` runs after approve (+ privilege consent). Brain MUST NOT execute, open sockets, or change `NetworkPolicy`.
5. **Layer order (mandatory):** Crystal recall (0 token) → ops/SLM / core draft → manual / teach. Do not skip layers to “force” generation.
6. **Out of scope:** Command execution, auto-approve, sandbox escape, cloud sync, unbounded dialogue generation, silent network allow.

---

## 5. Hard limits (edge)

1. **Pure Rust only.** No PyTorch, ONNX, TensorFlow, llama.cpp, or remote LLM APIs.
2. **Local-only by default.** Memory is local `millet.db` / mmap; Brain MUST NOT open network sockets or sync crystals to the cloud.
3. **Tiny budgets:** embedding dim **64**; soft candidate pool capped (≤6 default); teach episode window tiny (≤3 distinct wins); soft score threshold enforced; no unbounded crystal growth from Brain alone.
4. **Latency:** When enabled, recall/hint path MUST stay compatible with the global **&lt;50 ms** basic-path budget on target edge hardware.
5. **Disabled cost:** When off, Brain entry points return empty / `None` immediately — no DB walk, no embed.

---

## 6. Integration & typestate

1. Brain MAY enrich **Thinking** only (hints, near crystals, teach prompts, privilege marks on proposed steps).
2. Brain MUST NOT bypass typestate: no path from Brain → `Execution` without host `into_execution(approval_token)`.
3. Brain MUST NOT auto-elevate, rewrite sandbox `Access`, or strip audit/rollback requirements.
4. Brain MUST NOT treat free-form text or teach prompts as an approved shell plan.
5. New Brain APIs MUST keep the crate edge-ready: small surface, no heavy deps, fail soft.

---

## 7. Privilege / elevated / root / Unconfined (consent gate)

1. Any step that is **elevated**, **admin/root**, or **`Access::Unconfined`** (or heuristically needs elevation) MUST be marked `needs_privilege` by Brain assist helpers when Brain participates in planning hints.
2. **Explicit user consent is mandatory** via the **core agent privilege gate** before that step may run in Execution. Consent uses the product approve grammar (`--y` / `--yes` vs `--n` / `--no`), in addition to normal plan approval.
3. Brain MUST **not** silently request root, assume elevation was granted, or coerce the host into Unconfined.
4. Refusal (`--n`) aborts or skips the privileged step; Brain MUST NOT retry elevation without a new user decision.
5. Host/CLI owns prompting and gating; Brain only **marks and documents** — never self-approves privilege.

---

## 8. Failure modes

1. **Empty recall is OK.** No hits → empty list / miss hint; never panic.
2. DB / embed / search errors → treat as miss (`Vec::new()` / `None`); **never crash the host**.
3. Malformed episodes or duplicate commands → skip; teach offer may be absent.
4. Disabled module → silent no-op (empty outputs), not an error banner storm.

---

## 9. Forbidden

1. External LLM APIs, cloud fine-tune, or remote crystal sync.
2. Self-approve Execution or privilege.
3. Writing files or mutating OS state from Brain itself.
4. Breaking air-gap defaults or global RAM/binary budgets.
5. Always-on hot path when the module is off.

---

## 10. Tests (crate)

1. Disabled Brain returns empty recall / no teach offer without touching success paths that require enablement semantics.
2. Soft-rank returns boosted crystals above threshold; retired (`success_count == 0`) excluded.
3. Teach candidate needs ≥2 distinct successful episodes and skips already-crystallized names.
4. Privilege helper marks Unconfined / elevation heuristics; ReadOnly unmarked.
5. Miss/teach formatters remain non-empty for TR and EN when called.

---

## 11. Enforcement

1. PRs that add Brain behavior MUST update this file when contracts change.
2. When in doubt: stay disabled-by-default, local-only, Thinking-only, and never escalate privilege without explicit user `--y`.
