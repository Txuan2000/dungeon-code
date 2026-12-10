# Keybinding Reference

## Default Keybindings

### File Operations

| Keybinding | Command | Description |
|------------|---------|-------------|
| `Ctrl+N` | `file.newFile` | New file |
| `Ctrl+O` | `file.openFile` | Open file |
| `Ctrl+S` | `file.save` | Save file |
| `Ctrl+Shift+S` | `file.saveAs` | Save file as |
| `Ctrl+W` | `file.close` | Close editor |
| `Ctrl+Shift+T` | `file.reopenClosed` | Reopen closed file |

### Edit Operations

| Keybinding | Command | Description |
|------------|---------|-------------|
| `Ctrl+Z` | `edit.undo` | Undo |
| `Ctrl+Y` / `Ctrl+Shift+Z` | `edit.redo` | Redo |
| `Ctrl+X` | `edit.cut` | Cut |
| `Ctrl+C` | `edit.copy` | Copy |
| `Ctrl+V` | `edit.paste` | Paste |
| `Ctrl+A` | `edit.selectAll` | Select all |
| `Ctrl+D` | `edit.addCursorBelow` | Add cursor below |
| `Ctrl+Shift+L` | `edit.selectAllOccurrences` | Select all occurrences |

### Navigation

| Keybinding | Command | Description |
|------------|---------|-------------|
| `Ctrl+P` | `workbench.action.quickOpen` | Quick open file |
| `Ctrl+Shift+P` | `workbench.action.showCommands` | Command palette |
| `Ctrl+G` | `workbench.action.gotoLine` | Go to line |
| `Ctrl+F` | `edit.find` | Find |
| `Ctrl+H` | `edit.replace` | Replace |
| `F3` | `edit.findNext` | Find next |
| `Shift+F3` | `edit.findPrevious` | Find previous |

### Editor

| Keybinding | Command | Description |
|------------|---------|-------------|
| `Ctrl+/` | `editor.action.commentLine` | Toggle line comment |
| `Shift+Alt+F` | `editor.action.formatDocument` | Format document |
| `Tab` | `editor.action.indent` | Indent |
| `Shift+Tab` | `editor.action.outdent` | Outdent |
| `Ctrl+]` | `editor.action.outdentLines` | Outdent lines |
| `Ctrl+[` | `editor.action.indentLines` | Indent lines |

### Workbench

| Keybinding | Command | Description |
|------------|---------|-------------|
| `Ctrl+B` | `workbench.action.toggleSidebar` | Toggle sidebar |
| `Ctrl+J` | `workbench.action.togglePanel` | Toggle panel |
| `Ctrl+`` | `workbench.action.terminal.toggle` | Toggle terminal |
| `Ctrl+Shift+E` | `workbench.view.explorer` | Explorer view |
| `Ctrl+Shift+F` | `workbench.view.search` | Search view |
| `Ctrl+Shift+D` | `workbench.view.debug` | Debug view |
| `Ctrl+Shift+X` | `workbench.view.extensions` | Extensions view |

### Extensions (M5)

| Keybinding | Command | Description |
|------------|---------|-------------|
| `Ctrl+Shift+X` | `extensions.install` | Install extension |
| `Ctrl+Shift+X` | `extensions.uninstall` | Uninstall extension |
| `Ctrl+Shift+X` | `extensions.enable` | Enable extension |
| `Ctrl+Shift+X` | `extensions.disable` | Disable extension |

## Custom Keybindings

Users can customize keybindings in `settings.json`:

```json
{
  "keybindings": {
    "ctrl+k ctrl+c": "editor.action.commentLine",
    "ctrl+k ctrl+u": "editor.action.uncommentLine"
  }
}
```

## Extension Keybindings

Extensions can register their own keybindings via the extension API:

```rust
keybindings::register("ctrl+alt+h", "my-extension.hello");
```

Keybindings are context-aware - the `when` clause determines when a keybinding is active.