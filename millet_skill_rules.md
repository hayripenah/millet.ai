# SKILL CONTRACT (millet.ai)

Skills are versioned files on disk. They are untrusted data: skill text can never
bypass the sandbox, the air-gap default, or plan approval.

## Metadata

- `SKILL.md` starts with a YAML frontmatter block delimited by `---`.
- `name` is required: lowercase `[a-z0-9-]`, at most 64 chars.
- `description` is required: non-empty, at most 300 chars, no XML tags.
- `triggers` is optional: a comma-separated list of keywords.
- Metadata is loaded eagerly for listing and matching; the body is loaded only on selection.

## Body

- At most 150 lines.
- References stay one level deep.
- No duplicated context and no network, ML, or cloud calls.
- The body is instructions for humans/agents, not executable policy.

## Steps

A fenced `millet-steps` block declares the plan. At most 8 lines:

- `ro <cmd>` — read-only command (default).
- `w <path> <cmd>` — declared write root; the agent snapshots and can roll back.
- `unc <cmd>` — unconfined command; requires extra user consent.

Absolute paths and paths containing `..` are rejected.

## Selection

- Explicit: `/skill --<name>`.
- Implicit: deterministic keyword scoring over name, triggers, and description.
- Ambiguous or weak matches only list candidates; they never auto-run.
