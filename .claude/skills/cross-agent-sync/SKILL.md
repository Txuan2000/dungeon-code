---
name: cross-agent-sync
description: Maintain a single source of truth in .ai/ and synchronize skills, instructions, and MCP configs for Antigravity, Claude Code, Codex, and GitHub Copilot.
---

# Cross-Agent Skill & Config Synchronization

Never manually edit generated copies separately. Always edit canonical sources:
- Shared instructions: `.ai/AGENTS.base.md`
- Canonical skills: `.ai/skills/<skill-name>/SKILL.md`

Then run:
```powershell
dng-ai-hub sync-skills
```

This generates and updates:
- **Antigravity**: `AGENTS.md`, `.agents/skills/<skill-name>/SKILL.md`
- **Claude Code**: `CLAUDE.md`, `.claude/skills/<skill-name>/SKILL.md`, `.mcp.json`
- **Codex**: `AGENTS.md`, `.agents/skills/<skill-name>/SKILL.md`, `.codex/config.toml`
- **GitHub Copilot**: `.github/copilot-instructions.md`, `.github/skills/<skill-name>/SKILL.md`, `.vscode/mcp.json`
