# `dng-ai-hub` — Multi-Agent Shared Toolkit (`dng-code`)

Integrated local Rust toolkit enabling **Antigravity, Claude Code, Codex, GitHub Copilot, and Gemini AI** to share deterministic tools, SQLite prompt/response cache, local ONNX embeddings, cross-agent skills, and an HTTP/OpenAPI + MCP backend.

## Architecture Ranked by Effectiveness (High -> Low)

1. **Deterministic Code Tools (`dng-ai-hub tool ...` / MCP `dng_*`)** — Highest ROI: executes tree, ripgrep-style search, structural symbol extraction, bounded line-slice reads, exact patching, git summaries, and compact build/test summaries locally in Rust with minimal token/context overhead.
2. **Local SQLite Prompt & Tool Cache (`.dng/ai_hub.db`)** — BLAKE3-keyed prompt/response cache with TTL and `watch_paths` file-mtime/size auto-invalidation.
3. **Local ONNX Embedding + SQLite FTS5 Hybrid Knowledge Base** — Uses `fastembed` (`multilingual-e5-small` by default, supporting Vietnamese + English without Ollama) fused with SQLite FTS5 BM25 via Reciprocal Rank Fusion (RRF), plus cross-agent session handoffs.
4. **Canonical Cross-Agent Skills & Config Sync (`dng-ai-hub sync-skills`)** — Single source of truth in `.ai/` synced to Antigravity (`.agents/skills/`), Claude Code (`CLAUDE.md`, `.claude/skills/`, `.mcp.json`), Codex (`AGENTS.md`, `.codex/config.toml`), and GitHub Copilot (`.github/copilot-instructions.md`, `.github/skills/`, `.vscode/mcp.json`).
5. **Local HTTP REST + OpenAPI 3.1 + MCP Streamable HTTP Backend (`dng-ai-hub serve`)** — Bearer-protected `127.0.0.1:48721` server allowing web chatbots (such as Gemini AI via OpenAPI/tunnel or local clients) to read, search, edit, and verify code directly on the user's machine.

## Quick Commands

```powershell
# Build release binary
cargo build --manifest-path tools/ai_hub/Cargo.toml --release

# Initialize .dng/ store & generate bearer token
.\tools\ai_hub\target\release\dng-ai-hub.exe init

# Sync skills & MCP configs across Antigravity, Claude, Codex, Copilot
.\tools\ai_hub\target\release\dng-ai-hub.exe sync-skills

# Index workspace code & docs into SQLite FTS5 + local ONNX embeddings
.\tools\ai_hub\target\release\dng-ai-hub.exe knowledge index

# Query shared knowledge (hybrid Vietnamese/English semantic + keyword)
.\tools\ai_hub\target\release\dng-ai-hub.exe knowledge query "prompt cache sqlite"

# Start local HTTP + OpenAPI 3.1 + MCP Streamable HTTP server for Gemini AI
.\tools\ai_hub\target\release\dng-ai-hub.exe serve
```
