# millet.ai Chat / Sohbet Rules (Mandatory)

These rules govern the optional **Chat** muscle (`millet-chat`). Violations are bugs. This module is **OFF by default** and MUST NOT run on the free-form hot path until the host enables it.

English is the rule-file language. UI strings remain bilingual (`/lang --tr` | `/lang --en`).

---

## 1. Module identity

1. **Ids:** crate `millet-chat`; module id `chat`; activation flag `--chat`.
2. **Display names (UI badges):** Turkish UI **`[Sohbet]`**; English UI **`[Chat]`**. Badges are gray/secondary chrome per [`millet_ui_rules.md`](millet_ui_rules.md) — never accent-colored.
3. **Role:** conversational assist only — intent classify, response packs, and lightweight dialogue helpers. Chat is **not** planning authority, **not** execution authority, and **not** a sandbox or privilege broker.
4. **Default:** disabled on a fresh session. Core agent paths (`/plan`, draft/approve, observe) continue without Chat.

---

## 2. Activation contract (host-owned)

1. The host enables Chat only via:
   ```
   /module --chat
   ```
   Combined forms (`/module --chat --brain`, `/module --list`) are host syntax; Chat MUST treat enablement as a boolean the host sets.
2. **This crate does not parse `/module`.** CLI/session owns flags, persistence, and badges. Chat exposes opt-in helpers (`is_enabled` / gated interpret) for the host to call.
3. When **disabled:** zero classify, zero pack load/parse on the free-form dispatch path. The host MUST NOT call muscle entry points until enabled.
4. When **enabled:** host MAY call classify → pack reply or `ForwardTask`. Slash commands (`/…`) remain outside Chat and are handled by the host syntax layer.

---

## 3. Responsibilities (allowed)

1. **Classify** free-form user text into a **closed** intent set (greet, help, status, thanks, reject, understand, clarify, task/raw).
2. **Respond** from compact language packs (`Reply`) or **forward** task text (`ForwardTask`) for the core agent / Brain to plan.
3. **Language:** read host language (`Lang` / `MILLET_LANG` / `/lang`); never invent a parallel locale policy.
4. **Hints / clarify** strings for the host prompt chrome when Chat is enabled and the host requests them.
5. **Learning (optional, local only):** pack/rule refinements from misclassifications. No cloud fine-tune. Pack growth MUST stay within the size cap in §6.

---

## 4. Hard limits (edge)

1. **Pure Rust.** No external LLM APIs, no ONNX/PyTorch/llama.cpp, no unbounded generative loops.
2. **No network** from this crate. Any network remains host/`NetworkPolicy` only; Chat never opens sockets.
3. **Weight:** O(text) classify; no heap thrash; cached packs preferred. Active Chat MUST NOT break the global **50 ms** basic-path budget on target SBCs.
4. **RAM / binary:** stay inside global budgets (≤64 MB runtime; CLI ≤12 MB). Prefer static/`include_str!` packs over runtime downloads.
5. **Disabled hot path:** when the host gate is off, Chat entry points that do work MUST NOT be invoked; gated APIs return immediately without classify/pack work.
6. **Failure modes:** missing/corrupt pack fields degrade to empty or clarify strings — **never panic the host**. Prefer silent degrade over crash.

---

## 5. Integration & typestate

1. Chat **reads** host language and enable flags; it **never elevates** privilege and never requests `Access::Unconfined`, root, or admin on its own.
2. **Privilege consent belongs to core agent rules** ([`millet_rules.md`](millet_rules.md)): elevated/root steps require explicit user `--y` / `--n` before Execution. Chat alone MUST NOT solicit or grant Unconfined/root.
3. Chat MUST **never bypass** agent typestate `Agent<Thinking>` → `Agent<Execution>`. `ForwardTask` is input to Thinking/planning only; it is not an execution token.
4. Prompt injection via chat text MUST NOT become an Execution side effect. Raw text is never a shell plan by itself.
5. Chat does not write the filesystem, mutate sandbox policy, or approve plans.

---

## 6. Dialogue & packs

1. **API surface:** turns are `Reply(String)` | `Answer(String)` | `ForwardTask(String)` (or gated `Option` wrappers). Keep the public API minimal.
2. Template dialogue from packs is **mandatory** for social intents.
3. **Explain / Answer:** host MAY compose rich local answers via `answer_outline` / `compose_template_answer` plus optional **host-gated** micro-SLM fill (`Agent::generate_text`) with a **hard token cap**, plus consented fetch evidence. Cloud LLM APIs remain **forbidden**. When SLM weights are missing, use structured multi-section templates — never empty silence.
4. Intent set is closed; extend only with pack keys + classify rules + tests (`Explain` / `Answer` included).
5. Pack size: keep each language pack tiny (table of short strings). Do not embed large corpora in the crate.
6. Chat stays network-free; the host owns `fetch` / `allow_host` and may pass evidence strings into compose.

---

## 7. Security & consent

1. No path from Chat classify/reply to `into_execution` without host plan approve.
2. `/` commands are **not** Chat intents; the host syntax layer owns them.
3. Chat MUST NOT weaken air-gap defaults or sandbox isolation.
4. Consent for Unconfined/root is **out of scope** for this module — document and defer to core; never implement a Chat-only privilege prompt that skips the agent gate.

---

## 8. Tests (required)

1. Greet (and peer social intents) → `Reply` with non-empty pack text when enabled.
2. Concrete task line → `ForwardTask`.
3. Disabled gate → no classify/pack side effects from gated entry points (`None` / no-op).
4. Empty / unparseable input → clarify-style degrade, no panic.

---

## 9. Forbidden

1. External LLM / cloud chat APIs.
2. Unbounded generation or streaming model loops inside this crate.
3. Writes, deletes, or side-effecting commands from Chat in Thinking.
4. Always-on classify when `/module --chat` has not enabled the muscle.
5. Accent-colored `[Sohbet]` / `[Chat]` badges (gray/secondary only).
6. Crashing the host on missing packs or bad input.

---

## 10. Enforcement

1. New Chat code and host wiring MUST follow this file and [`millet_ui_rules.md`](millet_ui_rules.md).
2. PR review checks: opt-in default, badge copy, no privilege elevation from Chat, no hot-path work when disabled.
3. When in doubt: **stay off**, stay gray, forward tasks — do not execute.
