dng-code: desktop code editor, Rust 2024, UI = GPUI via the `gpui-kit` crate (re-exports gpui and gpui-component as `gpui_kit::component`).
- crates/app = package `dng-app`: lib (`src/lib.rs`, testable modules: files, goto, log, quick_open, settings, terminal, exthost, vscode_ext...) + bin `dng-code` (`src/main.rs`; UI modules declared there: workspace, panels, palette, glass, prompt, terminal_view, extensions_view, ext_runtime).
- Bin modules use lib items as `dng_app::module::item`. Lib modules must not use gpui.
- `workspace.rs` (big) holds `Workspace` (root, groups of tabs, settings, output, problems, git_status, ext_rt). Each tab: `tab.editor: Entity<EditorState>`; read text with `editor.read(cx).value()`, change with `editor.update(cx, |e, cx| e.set_value(text, window, cx))`, move caret with `e.set_cursor_position(Position::new(line0, col0), window, cx)`.
- UI elements: `h_flex()/v_flex()/div()`, `Button::new(id).label(..).on_click(cx.listener(|this, _, window, cx| ...))`, `Switch`, `Notification`. Colors come from `Glass` (glass.rs), never hard-coded.
- Actions: `actions!(dng, [...])` + `KeyBinding::new("ctrl-x", Action, None)` + `.on_action(cx.listener(Self::handler))` in render.
- Settings: `AppSettings` (settings.rs) flat JSON keys like `editor.wordWrap`; getters/setters follow `word_wrap`/`set_word_wrap`; `save()` writes the file.
- Errors: no unwrap/expect on IO or user input; return Result or show a Notification / write Output.
- Tests live in `#[cfg(test)] mod tests` at the end of the same file; run with `cargo test -p dng-app --lib <name>`.
