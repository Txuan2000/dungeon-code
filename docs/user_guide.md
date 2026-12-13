# dng-code User Guide

Welcome to **dng-code**, a lightweight, high-performance desktop code editor built in Rust using the GPUI UI toolkit.

---

## 1. Getting Started & Interface

- **Launching**: Start `dng-code` from your terminal or application launcher.
- **Opening Files & Folders**: Use the File menu, Command Palette, or drag and drop folders into the workspace to open projects.
- **Explorer**: The left sidebar Explorer lets you browse files, create/delete files and folders, and inspect your project tree.
- **Search**: Use global search to find and replace text across all workspace files.
- **Go to Line**: Use `Ctrl+G` (or Command Palette `Go to Line`) to jump directly to any line number.
- **Terminal**: Open the integrated terminal panel (`Ctrl+\`` or via view menus) to run commands right inside your workspace.
- **Source Control**: View git status, stage modified files, and commit changes directly from the Source Control panel.

---

## 2. Settings & Auto-Save

Application settings can be configured via the Settings view or JSON configuration. Key options include:
- **Editor Settings**: Font size, tab size, word wrap, and line numbers.
- **File Save Options**:
  - `editor.trimTrailingWhitespaceOnSave`: Automatically trims trailing whitespace when saving files.
  - `editor.insertFinalNewlineOnSave`: Automatically ensures a trailing newline at the end of files upon saving.

---

## 3. Extensions

dng-code supports robust extension capabilities:
- **Dungeon & JavaScript Extensions**: Extend the editor with custom functionality, language support, and themes.
- **SDK Reference**: To write your own extensions, refer to `extension-sdk/README.md` for the complete API, sample extensions, and build scripts.
- **VS Code Extensions**: You can also inspect and enable/disable compatible VS Code extensions via the Extensions view.

---

## 4. Keybindings & Command Palette

Press `F1` or `Ctrl+Shift+P` to open the Command Palette at any time. Below are the default keybindings (`COMMANDS`):

| Action | Shortcut / Command | Description |
| :--- | :--- | :--- |
| Command Palette | `F1` / `Ctrl+Shift+P` | Open command palette |
| Quick Open / Go to File | `Ctrl+P` | Quickly find and open files |
| Go to Line | `Ctrl+G` | Jump to a specific line number |
| Toggle Terminal | `Ctrl+\`` | Show or hide the integrated terminal |
| Find / Search | `Ctrl+F` | Search in current file or workspace |
| Save File | `Ctrl+S` | Save current file |
| Close Tab | `Ctrl+W` | Close active editor tab |
