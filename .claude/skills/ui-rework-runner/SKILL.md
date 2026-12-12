---
name: ui-rework-runner
description: Execute PLAN_UI_REWORK.md steps one by one using deterministic dng-ai-hub plan tools (dng_plan_status, dng_plan_next, dng_plan_verify, dng_plan_complete) with Liquid Glass design compliance and strict build/test verification.
---

# UI Rework Step Runner (`PLAN_UI_REWORK.md`)

Use this skill whenever asked to work on `dng-code` UI rework tasks (`T01`–`T36`) or "làm bước tiếp theo / làm lần lượt các bước".

## Mandatory Single-Step Loop

1. **Fetch ONLY the next step** (do not dump the entire `PLAN_UI_REWORK.md` into context):
   - Call MCP tool `dng_plan_next` (or run `dng-ai-hub plan next`).
   - If you only want to inspect without claiming the task, pass `peek: true`.
   - Read `recent_sessions` returned in the payload so you inherit context from the previous short session.
2. **Inspect only target files**:
   - Use `dng_symbols` and `dng_read_slice` on the files listed in `task.scope`.
   - Follow the **Liquid Glass** design specification (`docs/ui_liquid_glass.md` and Part 2 of `PLAN_UI_REWORK.md`):
     - Use centralized tokens in `crates/app/src/theme.rs` once available; never hardcode stray UI colors.
     - Preserve `#![forbid(unsafe_code)]` in `crates/app/src/lib.rs`.
     - Zero new compiler warnings (`#![warn(missing_docs)]`, `clippy::all`, `clippy::pedantic`).
3. **Implement strictly this task's scope**:
   - Satisfy every checkbox item in `task.requirements`.
   - Do not jump ahead to unrelated future tasks.
4. **Verify & Complete**:
   - Call `dng_plan_complete` with `id`, `summary`, `files`, and `agent: "copilot"` (or run `dng-ai-hub plan complete <ID> --agent copilot --summary "..." --file ...`).
   - `dng_plan_complete` runs `cargo check -p dng-app` and `cargo test -p dng-app` automatically and **refuses to mark the task done** if any error or warning exists.
   - If verification fails, fix all reported errors/warnings and call `dng_plan_complete` again. If genuinely blocked, call `dng_plan_fail`.
5. **Sequential vs Single-Session Rule**:
   - If the user asks for **1 step** (or `/run-next-ui-step`), stop cleanly after `dng_plan_complete` succeeds and report the completed task ID, changed files, and next task ID.
   - If the user explicitly asks to **continue multiple steps in sequence** (`lần lượt`), repeat Steps 1–4 one task at a time until finished or blocked.
