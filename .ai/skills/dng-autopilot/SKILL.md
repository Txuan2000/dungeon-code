---
name: dng-autopilot
description: Complete the whole dng-code ROADMAP.md unattended with small local models (plan -> review plan -> code -> test -> review code -> fix -> commit+push per task, then one PR). Use for "hoàn thiện dự án", "chạy autopilot", "làm hết roadmap", or to check/stop its progress.
---

# Autopilot: finish ROADMAP.md

You do NOT write code for the roadmap yourself. One program does every phase and task in a loop, with
a fresh small prompt per step, so a 16K-context model is enough. Your job: start it, check it, report.

Program (run from the repo root, Git Bash):
`tools/ai_hub/target/release/dng-ai-hub.exe autopilot <command>`

1. Start it in the background (returns at once): `tools/ai_hub/target/release/dng-ai-hub.exe autopilot start $ARGUMENTS`
   - Options: `--task T05` (one task), `--max-tasks 3`, `--retry-blocked`, `--no-push`, `--no-pr`.
   - "already running" is fine: just show the status.
2. Show progress: `tools/ai_hub/target/release/dng-ai-hub.exe autopilot status`
3. Stop: `tools/ai_hub/target/release/dng-ai-hub.exe autopilot stop` (the current task is redone next time).

Report to the user in Vietnamese: running or not, tasks done/total, blocked tasks, current task, and the
pull request URL when there is one. Then stop; do not poll in a loop.

What the program guarantees (tell the user if asked):
- Works only in the git worktree `.dng/autopilot/worktree` on branch `autopilot/roadmap`, created from the
  remote's default branch. The main branch and the user's own checkout are never touched.
- Each task: plan, plan review, code (code mode edits), `cargo check` + tests, code review, fix rounds
  (max 6). Passing tasks are committed and pushed; failing ones are marked blocked and reverted.
- When no task is left it opens ONE pull request into the main branch for the user to review.
- Logs per task: `.dng/autopilot/logs/<task>/`; run log: `.dng/autopilot/run.log`.
- Speed and memory: every prompt starts with the same system prefix (rules, project notes, lessons) and the
  task text, so llama.cpp reuses its KV cache; model replies are cached in `.dng/ai_hub.db`, so a rerun after
  a crash replays finished steps instead of asking again.
- Learning: build errors fixed during a task are stored as knowledge and shown to later tasks that touch the
  same files; a mistake seen in 2 tasks adds a line marked `(auto)` to `.ai/autopilot/lessons.md`.
- Escalation: set `"escalate"` in `.ai/autopilot.json` to a stronger model (medium local or cloud, with
  `api_key_env`); a task the small coder cannot finish is retried once with it before being marked blocked.
- Metrics per task (rounds, model calls, cached calls, tokens, minutes, model) appear in `status` and in the PR.
- Settings: `.ai/autopilot.json` (models, checks, branch). Hints for the models: `.ai/autopilot/notes.md`,
  `.ai/autopilot/lessons.md` (add a lesson when the same mistake repeats).
- Secrets: `.ai/.env` (gitignored, `NAME=value` lines) is loaded into the run's environment at start, so
  `api_key_env` keys and the checks see it; variables already set in the shell win.

If the build tool is missing (no such file), build it once:
`cargo build --release --manifest-path tools/ai_hub/Cargo.toml`
