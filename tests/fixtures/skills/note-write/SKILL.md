---
name: note-write
description: Writes a note file through a declared write root. Use when asked to save a note.
triggers: note, write, save
---

# Note write
Writes stay inside the declared path and are snapshotted for rollback.

```millet-steps
w note.txt cargo --version
```
