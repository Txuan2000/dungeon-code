---
agent: ui-rework
description: Read the next pending UI rework task from PLAN_UI_REWORK.md, implement it with Liquid Glass standards, verify with cargo check/test, and mark it done.
---

Use the `ui-rework-runner` workflow:
1. Call `dng_plan_next` (if user specified a task ID like `T05`, pass `id: "T05"`; otherwise omit `id` to take the next pending task).
2. Implement ONLY that single task cleanly and verify every mandatory requirement in `task.requirements`.
3. Run `dng_plan_complete` with `agent: "copilot"`, a concise `summary`, and the modified `files`. Fix any errors/warnings until `marked_done` is `true`.
4. Stop after finishing this task and summarize what was completed and what the next step is.
