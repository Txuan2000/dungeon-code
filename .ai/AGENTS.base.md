# Shared Multi-Agent Engineering Protocol (`dng-code`)

This repository uses a unified local AI toolkit (`tools/ai_hub`, binary `dng-ai-hub`) so **Antigravity, Claude Code, Codex, GitHub Copilot, and Gemini AI** share tools, skills, prompt cache, and project knowledge.

## Effectiveness-Ranked Workflow (Follow in Order)

1. **Deterministic Code Tools First (Zero Token Waste)**:
   - Prefer `dng_tree`, `dng_symbols`, `dng_search`, `dng_read_slice`, `dng_edit_exact`, `dng_git_summary`, and `dng_run_check` (via MCP or `dng-ai-hub tool ...`) instead of dumping full files or raw verbose terminal logs into context.
   - Small/medium models (16K context): batch reads and edits in ONE call with code mode (`dng_code_mode` or `dng-ai-hub codemode`, skill `code-mode`).
   - To verify UI changes, run the app with `dng_gui_start` / `dng_gui_input` / `dng_gui_shot` / `dng_gui_assert` / `dng_gui_dialogs` / `dng_gui_stop` (skill `gui-testing`): it runs off-screen and never touches the user's mouse, keyboard or focus; prefer `dng_gui_assert` (text pass/fail) over reading screenshots.
2. **Local SQLite Prompt & Tool Cache (`.dng/ai_hub.db`)**:
   - Check `dng_cache_get` / store expensive summaries via `dng_cache_put` with `watch_paths` so entries auto-invalidate whenever watched source files change.
3. **Hybrid Local Knowledge Retrieval (SQLite FTS5 + Local ONNX Embeddings)**:
   - Before exploring blindly, query shared memory with `dng_knowledge_query`.
   - Record durable architectural decisions, conventions, and bug fixes via `dng_knowledge_add`.
   - Check recent cross-agent handoffs with `dng_session_recent`, and log your summary when finishing via `dng_session_log`.
4. **Roadmap Autopilot (`ROADMAP.md`)**:
   - To finish the project unattended, start `dng-ai-hub autopilot start` (skill `dng-autopilot`): it loops plan -> review -> code -> test -> review -> fix -> commit+push per task on branch `autopilot/roadmap` in a separate worktree, then opens one PR. Never commit roadmap work to the main branch.
   - Legacy egui plan (`PLAN_UI_REWORK.md`, obsolete since the GPUI port): use `dng_plan_status`, `dng_plan_next`, `dng_plan_verify`, and `dng_plan_complete` (or `dng-ai-hub plan ...`) to fetch one task at a time, enforce `cargo check`/`test` gates, and auto-tick `[x]` progress.
5. **Canonical Skills (`.ai/skills/`)**:
   - Edit skills and base instructions ONLY in `.ai/skills/` and `.ai/AGENTS.base.md`, then run `dng-ai-hub sync-skills` to propagate to Antigravity, Claude Code, Codex, and GitHub Copilot.
6. **Local HTTP/OpenAPI Backend (`dng-ai-hub serve`)**:
   - Exposes `127.0.0.1:48721` REST + OpenAPI 3.1 (`/openapi.json`) + Streamable HTTP MCP (`/mcp`) with Bearer token auth (`.dng/server_token`) for web chatbots like Gemini AI.

## Safety & Workspace Rules

- Never commit `.dng/` (contains `ai_hub.db`, downloaded ONNX weights, and `server_token`).
- Never bypass workspace confinement or expose `.dng/server_token` in generated files.
