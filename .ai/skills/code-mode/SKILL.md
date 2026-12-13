---
name: code-mode
description: Read and edit dng-code in ONE round trip with a block of repo.*/edit.* calls (dng_code_mode MCP tool or `dng-ai-hub codemode`). For small/medium models with little context, batch reads, then batch edits, validated before anything is written.
---

# Code mode

Instead of many tool calls (each one re-sending the conversation), write ONE block of calls. It is parsed,
never executed, so only these calls exist:

Reads (results come back numbered `12: code`; the prefix is not part of the code):
- `repo.tree("crates/app/src")`  `repo.symbols("crates/app/src/files.rs")`
- `repo.search("fn set_root")` or `repo.search("TODO", "crates/app")`
- `repo.read("crates/app/src/files.rs", 40, 120)` (at most 250 lines per call)

Edits (paths from the repo root, with `/`):
- `edit.replace(path, old_text, new_text)` old_text must occur exactly once
- `edit.insert_after(path, anchor, text)` / `edit.insert_before(path, anchor, text)` whole new lines
- `edit.create(path, text)` new file; `edit.append(path, text)`; `edit.delete(path, old_text)`

```dng
edit.replace("crates/app/src/goto.rs", r"""    None
}""", r"""    Some((line, col))
}""")
```

Rules:
- Use raw strings `r"""..."""` for code: nothing is escaped; one newline right after the opening quotes is dropped.
- Copy old_text/anchors exactly (indentation included) from what you read; 1-3 whole lines.
- All edits are checked first; if one fails NOTHING is written and you get the error with the closest line.
- `.git/`, `.dng/`, `target/`, `ROADMAP.md` cannot be written.

How to run it:
- MCP: tool `dng_code_mode` with `{ "script": "<the calls>" }` (`"read_only": true` to only read).
- CLI: `tools/ai_hub/target/release/dng-ai-hub.exe codemode calls.dng` (or `-` to read stdin).

Workflow: 1) one read block (symbols + the ranges you need) 2) one edit block 3) `cargo check -p <crate>`
4) on errors, read around the reported lines and send one corrective edit block.
