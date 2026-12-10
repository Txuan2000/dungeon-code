# dng-code: GPUI-based Code Editor - Architecture Plan

## Vision
A fast, extensible code editor built on **GPUI** (Zed's UI framework), with modular crates for editor core, LSP, terminal, search, and extensions.

---

## Architecture Overview

```
┌─────────────────────────────────────────────────────────────┐
│                      dng-app (binary)                       │
│  ┌─────────────┐ ┌─────────────┐ ┌─────────────┐            │
│  │  Workbench  │ │  EditorGrid │ │  Terminal   │   ...      │
│  └──────┬──────┘ └──────┬──────┘ └──────┬──────┘            │
└─────────┼────────────────┼────────────────┼─────────────────┘
          │                │                │
    ┌─────▼─────┐    ┌─────▼─────┐    ┌─────▼─────┐
    │ dng-config│    │ dng-files │    │dng-terminal│
    └───────────┘    └───────────┘    └───────────┘
          │                │                │
    ┌─────▼─────┐    ┌─────▼─────┐    ┌─────▼─────┐
    │ dng-lsp   │    │dng-search │    │dng-syntax │
    └───────────┘    └───────────┘    └───────────┘
          │                │                │
    ┌─────▼────────────────▼────────────────▼─────┐
    │           dng-storage (SQLite/Redb)         │
    │         dng-prompt-cache (AI cache)         │
    └─────────────────────────────────────────────┘
```

---

## Crate Responsibilities

| Crate | Purpose | Key Dependencies |
|-------|---------|------------------|
| **dng-app** | Binary entry, GPUI integration, workbench, editor grid | gpui, gpui_platform, all local crates |
| **dng-config** | Settings registry, layers, JSON with comments, variables | serde, toml_edit, notify, sqlx |
| **dng-files** | File system ops, watching, ignore patterns | notify, ignore, walkdir, glob |
| **dng-search** | Ripgrep integration, search UI model | regex, ignore, walkdir |
| **dng-terminal** | PTY, libghostty, terminal emulator | libghostty, nix-pty, portable-pty |
| **dng-lsp** | LSP client, language features | lsp-types, tower-lsp, tokio |
| **dng-syntax** | Tree-sitter parsing, highlights | tree-sitter, ropey |
| **dng-textmate** | TextMate grammars, TM scopes | vscode-textmate, onig |
| **dng-diff** | Diff algorithm, inline/side-by-side | diff, similar |
| **dng-code-mode** | Language configurations, file associations | serde, toml |
| **dng-storage** | Persistent storage (SQLite, Redb, blobs) | sqlx, rusqlite, redb, blake3 |
| **dng-prompt-cache** | AI prompt/response caching, embeddings | sqlx, candle/ort (ONNX) |
| **dng-extension-api** | Extension host, WASM runtime, API surface | wasmtime, wit-component |

---

## Phase 1: Foundation (Week 1-2)

### 1.1 Workspace Setup
- [ ] Create root `Cargo.toml` with workspace config
- [ ] Define shared dependencies versions
- [ ] Configure `cargo check --workspace` CI

### 1.2 dng-config Implementation
- [ ] Settings registry with layer merging (user/workspace/default)
- [ ] JSON with comments support (jsonc-parser)
- [ ] Settings UI schema generation (schemars)
- [ ] File watching for live reload

### 1.3 dng-files Implementation
- [ ] File tree with gitignore support
- [ ] File watcher (notify) with debouncing
- [ ] Async read/write with backup/atomic saves

---

## Phase 2: Editor Core (Week 3-5)

### 2.1 Text Buffer & Rope
- [ ] `ropey`-based buffer with CRDT-ready structure
- [ ] Undo/redo with persistent history
- [ ] Line/offset/UTF-16 position conversions

### 2.2 Editor Component (dng-app::editor)
- [ ] GPUI `Editor` element with cursor/selection
- [ ] Keyboard handling (vim/emacs/default keymaps)
- [ ] Line numbers, minimap, fold markers
- [ ] Soft wrap, indent guides, whitespace rendering

### 2.3 Syntax Highlighting
- [ ] Tree-sitter integration (dng-syntax)
- [ ] TextMate fallback (dng-textmate)
- [ ] Theme system (CSS-like, VS Code compatible)
- [ ] Semantic tokens from LSP

---

## Phase 3: Language Features (Week 6-8)

### 3.1 LSP Client (dng-lsp)
- [ ] Multi-language server management
- [ ] Completion, hover, goto definition, references
- [ ] Diagnostics (errors/warnings/hints) with code actions
- [ ] Document symbols, workspace symbols
- [ ] Inlay hints, semantic highlighting

### 3.2 Code Intelligence
- [ ] Call hierarchy, type hierarchy
- [ ] Rename refactoring across files
- [ ] Code lens (references, run test, etc.)

---

## Phase 4: Workbench & UI (Week 9-11)

### 4.1 Workbench Layout
- [ ] Editor grid (split panes, tabs, groups)
- [ ] Activity bar, sidebars (explorer, search, SCM, extensions)
- [ ] Panel area (terminal, output, problems, debug)
- [ ] Status bar with mode, encoding, line ending, LSP status

### 4.2 Explorer & File Management
- [ ] File tree with drag-drop, context menus
- [ ] Quick open (fuzzy finder)
- [ ] File search with ripgrep integration

### 4.3 Terminal Integration
- [ ] PTY management (libghostty)
- [ ] Multiple terminals, split terminals
- [ ] Shell integration (prompt tracking, cwd sync)

---

## Phase 5: Extensions & AI (Week 12-14)

### 5.1 Extension System
- [ ] WASM runtime (wasmtime) with capability-based security
- [ ] Extension API: commands, views, language features, keybindings
- [ ] Extension marketplace protocol (VS Code compatible)
- [ ] Local extension development workflow

### 5.2 AI Integration
- [ ] Prompt cache with SQLite + vector embeddings (dng-prompt-cache)
- [ ] Inline completion (Copilot-style)
- [ ] Chat sidebar with context awareness
- [ ] Agent mode (multi-step coding tasks)

---

## Phase 6: Polish & Distribution (Week 15-16)

### 6.1 Performance
- [ ] Startup profiling, lazy loading
- [ ] Large file handling (virtual scrolling, streaming parse)
- [ ] Memory profiling, leak detection

### 6.2 Platform Support
- [ ] Windows (MSIX), macOS (notarized .app), Linux (AppImage/Flatpak)
- [ ] Auto-update framework
- [ ] Telemetry (opt-in, privacy-first)

### 6.3 Documentation & Onboarding
- [ ] User guide, keybinding reference
- [ ] Extension authoring guide
- [ ] Contributing guide

---

## Technical Decisions

| Decision | Choice | Rationale |
|----------|--------|-----------|
| UI Framework | GPUI | Zed-proven, GPU-accelerated, Rust-native |
| Text Buffer | ropey | CRDT-friendly, O(log n) edits, Unicode-correct |
| Syntax | Tree-sitter + TextMate | Best of both: incremental parsing + grammar breadth |
| LSP | tower-lsp | Async, typed, well-maintained |
| Terminal | libghostty | GPU-accelerated, feature-complete |
| Search | ripgrep (via CLI) | Fastest, respects .gitignore |
| Storage | SQLite (sqlx) + Redb | ACID + embedded KV for caches |
| Extensions | WASM (wasmtime) | Sandboxed, polyglot, near-native speed |
| Config | JSONC + layered merge | VS Code compatible, comments, variables |

---

## Dependencies Map

```
dng-app
├── gpui, gpui_platform
├── dng-config
├── dng-files
├── dng-search
├── dng-terminal
├── dng-lsp
├── dng-syntax
├── dng-textmate
├── dng-diff
├── dng-code-mode
├── dng-storage
├── dng-prompt-cache
└── dng-extension-api

dng-lsp → tower-lsp, lsp-types
dng-syntax → tree-sitter, ropey
dng-textmate → vscode-textmate, onig
dng-terminal → libghostty, portable-pty
dng-storage → sqlx, rusqlite, redb
dng-prompt-cache → dng-storage, candle/ort
dng-extension-api → wasmtime, wit-component
```

---

## Milestones

| Milestone | Target | Criteria |
|-----------|--------|----------|
| M1: Workspace + Config + Files | Week 2 | `cargo build --workspace` passes, config loads, file tree works |
| M2: Editor Core | Week 5 | Can open/edit/save files, syntax highlighting works |
| M3: LSP Integration | Week 8 | Completion, diagnostics, goto definition functional |
| M4: Workbench MVP | Week 11 | Full UI with explorer, terminal, search, splits |
| M5: Extensions + AI | Week 14 | WASM extensions load, inline completion works |
| M6: Beta Release | Week 16 | Packaged binaries, auto-update, docs |

---

## Risk Mitigation

| Risk | Mitigation |
|------|------------|
| GPUI maturity | Track Zed upstream, contribute fixes back |
| WASM extension perf | Profile early, use component model, limit API surface |
| Large file perf | Virtual scrolling, background parsing, rope optimization |
| LSP ecosystem | Test with rust-analyzer, typescript, pyright early |
| Cross-platform GPUI | CI on all 3 platforms from day 1 |

---

## Next Steps (Immediate)

1. **Create root `Cargo.toml`** with workspace configuration
2. **Implement `dng-config`** - settings foundation for all crates
3. **Implement `dng-files`** - file system abstraction
4. **Stub `dng-app::editor`** - GPUI element skeleton
5. **Setup CI** - GitHub Actions for build/test on 3 platforms