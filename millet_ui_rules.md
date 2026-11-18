# millet.ai UI Rules (Mandatory)

These rules apply to **every** millet.ai surface: terminal TUI, REPL chrome where styled, desktop (`egui`), Android, and any future native or web shell. Violations are bugs.

---

## 1. Color system — gray/black first

1. **Base chrome is grayscale only.** Backgrounds, borders, dividers, body text, hints, footers, status metadata, and chat prose MUST use gray–black tones (near-black surfaces, slate borders, white/off-white primary text, muted gray secondary text).
2. **No decorative color washes.** No purple/indigo full-theme gradients, no colored panel fills, no rainbow status bars, no colored cards for layout.
3. **Accent color is scarce and semantic.** Color is allowed **only** for:
   - **Agent / product name** (brand title, e.g. `millet.ai` ASCII or wordmark) — **lilac**
   - **Active module badges** (e.g. `[Sohbet]` / `[Chat]`, `[Beyin]` / `[Brain]`) — **bright green**
   - **Commands** (tokens starting with `/`, e.g. `/plan`)
   - **Parameters / flags** (tokens starting with `--`, e.g. `--intent`)
   - Optional: flag **values** as a single restrained accent distinct from flags
4. **Everything else stays gray.** User/agent chat body, system tips, plan step text (except embedded `/` / `--` tokens), placeholders, and inactive chrome must not use extra accents. Header must **not** show ready/net/slm/crystal/draft clutter — badges only when modules are on.
5. **Terminal and native apps share one palette contract.** Hex/RGB values may differ by renderer, but the gray-base + scarce-accent rule is identical across platforms.

---

## 2. Chat — dynamic collapsible activity

1. Agent **thinking**, **decision**, **planning**, **tool/observe**, and **learning** actions MUST appear in the chat/transcript as **collapsible sections** (expand/collapse headers), not as an undifferentiated flat dump when detail is multi-line.
2. Each section has:
   - A one-line **header** (gray title + optional muted status: running / done / failed)
   - A **body** that opens/closes without leaving the chat surface
3. Headers are **dynamic**: they appear when the agent starts an action and update when it finishes; users can expand to inspect detail and collapse to keep the transcript scannable.
4. Default: new sections may start **expanded** while running and **collapse** when done if the body is long; product UIs must still allow manual toggle.
5. Collapsible UI chrome (chevrons, rules) stays grayscale; only `/` and `--` tokens inside the body use accent colors.

---

## 3. Input field — space, caret, focus

1. **Space must insert a space** into the prompt buffer on every platform. Treating space as a no-op, focus thief, or submit key is forbidden.
2. **Caret when the terminal/app input is focused:** may blink (or use the platform’s focused caret).
3. **Caret when input is not focused:** MUST be **visible, dim/gray, and non-blinking** (static faint block or bar). Do not hide the caret entirely on blur if a prompt field is still on screen.
4. Placeholder text MUST NOT push the caret to the end of the placeholder; caret stays at the start of the empty input (ghost placeholder after or under the caret).
5. Slash command autocomplete (`/` popup) must not swallow space once a full command token is already chosen and the user is typing arguments.

---

## 4. Layout & copy (cross-surface)

1. Product name in UI copy is **`millet.ai`**, not bare `millet`, except OS binary process names where required.
2. Commands use `/`; parameters use `--`. Approve/cancel in interactive flows use `--y` / `--yes` and `--n` / `--no` (not `/yes` / `/no`).
3. UI language follows `/lang --tr` | `/lang --en` (or the native equivalent); strings must exist for both.
4. Prefer one clear composition: brand/status → transcript (with collapsibles) → prompt. Do not recreate dashboard clutter.

---

## 5. Enforcement

1. New UI code (TUI, desktop, mobile) MUST follow this file; PR review checks color misuse and missing collapsibles for multi-step agent actions.
2. If a platform cannot blink or track focus, prefer **dim static caret** over a misleading blink.
3. When in doubt: **remove color**, keep gray, accent only `/`, `--`, **lilac millet.ai**, and **green module badges**.
4. Brand title is **centered**. Chat/input panel titles use uppercase (`SOHBET`/`GİRDİ`, `CHAT`/`PROMPT`). User prompts render in a **dim box** (no `you` prefix).
