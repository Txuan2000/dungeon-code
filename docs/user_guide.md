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
- Extensions are loaded from the `extensions/` directory
- Each extension can provide commands, views, and keybindings
- See the Extension Authoring Guide for details

## Troubleshooting
- Check the log file at `~/.dng/logs/app.log` for errors
- Use `dng-app --version` to verify the installed version