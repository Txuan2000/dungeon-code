---
name: shared-memory-cache
description: Share decisions, conventions, indexed workspace chunks, session handoffs, and SQLite prompt/tool caches across Antigravity, Claude Code, Codex, GitHub Copilot, and Gemini AI.
---

# Shared Memory & SQLite Cache Protocol

All agents share `.dng/ai_hub.db` in the project root.

## 1. Before Starting Work
- Run `dng_session_recent` to see what another agent or previous session changed recently.
- Run `dng_knowledge_query` with your task topic (uses SQLite FTS5 BM25 + local `multilingual-e5-small` ONNX embeddings via Reciprocal Rank Fusion).
- Check `dng_cache_get` if repeating an expensive analysis/prompt on unchanged `watch_paths`.

## 2. Keeping Index & Knowledge Up to Date
- Run `dng_knowledge_index` (or `dng-ai-hub knowledge index`) after major refactors. Unchanged chunks are skipped via BLAKE3 hashes.
- Store durable facts/decisions (not trivial edits) with `dng_knowledge_add`:
  - `kind`: `decision` | `convention` | `pattern` | `bugfix` | `handoff`
  - `source_agent`: `antigravity` | `claude` | `codex` | `copilot` | `gemini`
- Store reusable prompt/tool results with `dng_cache_put` including `watch_paths` so edits automatically invalidate stale cache entries.

## 3. Session Handoff
- When finishing a task, call `dng_session_log` with your `agent` name, a 1-2 sentence `summary`, and touched `files`.
