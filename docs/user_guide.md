# User Guide

## Getting Started

### Installation
- Download the latest release from the [GitHub Releases page](https://github.com/Txuan2000/dungeon-code/releases)
- Or build from source: `cargo build --release --all`

### Basic Usage
- Launch dng-app from the installed binary
- Use `F1` to open the command palette
- Use `Ctrl+P` to quickly open files

### Keybindings
- Default keybindings are configured in `~/.dng/keybindings.json`
- Customize by editing the file or via the Settings editor

## Settings
- Application settings are stored in `~/.dng/config.json`
- Layer-based configuration system allows per-workspace and global settings

## Extensions
- Extensions are installed in `~/.dng-code/extensions/` (enabled by default); VS Code extensions in
  `~/.vscode/extensions/` can be enabled one by one in the Extensions view (Ctrl+Shift+X)
- `DNG_EXTENSIONS_PATH` points dng-code at extensions under development
- Write your own in Dungeon: see `extension-sdk/README.md` (SDK, sample, build script)

## Troubleshooting
- Check the log file at `~/.dng/logs/app.log` for errors
- Use `dng-app --version` to verify the installed version