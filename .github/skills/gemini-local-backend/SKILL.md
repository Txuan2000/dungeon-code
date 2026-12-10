---
name: gemini-local-backend
description: Start and connect the local HTTP REST + OpenAPI 3.1 + MCP Streamable HTTP backend so Gemini AI and external chatbots can safely inspect and edit local code.
---

# Local Backend for Gemini AI & External Chatbots

Start the local server (bound to `127.0.0.1:48721` by default):
```powershell
dng-ai-hub serve
```

## Endpoints
- `GET /health` — Server and SQLite index/cache stats
- `GET /openapi.json` — OpenAPI 3.1 schema for custom chatbot Actions / Gems / local bridges
- `POST /mcp` — MCP Streamable HTTP JSON-RPC 2.0 endpoint
- `POST /api/v1/tools/{tree,search,symbols,read,edit,write,git,run}` — Workspace-confined code tools
- `POST /api/v1/knowledge/{query,add,index}` — Hybrid FTS5 + ONNX knowledge operations
- `POST /api/v1/cache/{get,put}`, `GET /api/v1/cache/stats` — SQLite cache operations

## Security
- Every `/api/v1/*` and `/mcp` call requires header `Authorization: Bearer <token>` from `.dng/server_token`.
- All file paths are strictly confined inside the workspace root; `.git` and `.dng/server_token` are blocked.
- Command execution (`/api/v1/tools/run`) only allows `cargo`, `rustc`, `git`, `rg`, `python`, `node`, `pnpm`.
- If connecting from a cloud web chatbot (e.g., Gemini web / Custom Actions), expose `http://127.0.0.1:48721` through a private authenticated tunnel (such as Cloudflare Tunnel or ngrok) and keep `.dng/server_token` secret.
