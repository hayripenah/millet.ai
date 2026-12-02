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
