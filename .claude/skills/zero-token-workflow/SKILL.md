---
name: zero-token-workflow
description: Use deterministic local Rust tools (dng_tree, dng_symbols, dng_search, dng_read_slice, dng_edit_exact, dng_run_check) to inspect, edit, and verify code with minimal tokens and context.
---

# Zero-Token Deterministic Code Workflow

Use compiled tools in `dng-ai-hub` before loading large files into your context window:

1. **Map structure**: Call `dng_tree` (`max_depth: 3`) or `dng-ai-hub tool tree` to see only relevant paths.
2. **Inspect symbols first**: Call `dng_symbols` on a file to get exact line numbers of functions, structs, classes, and headings before reading code.
3. **Read bounded slices**: Call `dng_read_slice` with exact `start_line` and `end_line` around the target symbol.
4. **Search cleanly**: Call `dng_search` (literal or regex) instead of scanning whole directories.
5. **Apply surgical edits**: Use `dng_edit_exact` with a unique target snippet rather than rewriting entire files.
6. **Compact build/test output**: Use `dng_run_check` (`program: "cargo"`, `args: ["check"]`) to get compact error/warning lines instead of thousands of lines of build noise.
