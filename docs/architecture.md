# dng-code Architecture

## Overview

dng-code is a lightweight code editor written in Rust, built on a multi-crate workspace architecture. Each crate handles a specific concern, promoting separation of concerns and maintainability.

## Workspace Structure

```
crates/
├── dng-config/          # Configuration management (settings, schema)
├── dng-files/           # File system operations
├── dng-search/          # Text search and ripgrep integration
├── dng-storage/         # Key-value storage and profiles
├── dng-textmate/        # TextMate grammar support
├── dng-diff/            # Line and character diff algorithms
├── dng-terminal/        # Terminal emulation (PTY, screen)
├── dng-lsp/             # Language Server Protocol client
├── dng-prompt-cache/    # AI prompt caching (M5 feature)
├── dng-code-mode/       # AI code completion/execution (M5 feature)
├── dng-extension-api/   # Extension system API surface
├── dng-syntax/          # Syntax highlighting (highlighter, buffer)
└── dng-app/             # Main application (GUI, workbench, update)
```

## Core Modules

### dng-app

The main application crate containing:
- **Workbench**: Window layout, panels, editor grid
- **Editor**: Text editing core
- **Commands**: Command palette and command registry
- **Keybindings**: Keyboard shortcut handling
- **Settings**: User settings and preferences
- **Update**: Auto-update checking and application

### dng-config

Handles application configuration:
- Settings schema validation
- JSON-based settings storage
- Default configuration values

### dng-extension-api

Extension system interface:
- Command registration and execution
- Keybinding management
- View panel registration
- Settings access for extensions

### dng-prompt-cache (M5)

AI prompt caching system:
- CacheEntry with TTL-based expiration
- Size-limited cache with LRU eviction
- Provider-specific cache namespacing

### dng-code-mode (M5)

AI-powered code completion:
- LLM provider integration
- Inline completion suggestions
- Code generation and editing

## Data Flow

```
User Input → Keybindings → Commands → Editor/Views → Render
                                    ↓
                              Extension Host (Wasm)
                                    ↓
                              Extension API
```

## Build System

- Rust Edition 2024
- Cargo workspace
- CI via GitHub Actions
- Packaging: Inno Setup/NSIS (Windows), AppImage (Linux)

## Auto-Update Flow

1. `check_for_update()` queries GitHub API for latest release
2. Version comparison using semver logic
3. `download_update()` downloads release asset to temp directory
4. `apply_update()` replaces current executable with downloaded version
5. Application restarts to use new version