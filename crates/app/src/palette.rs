//! Quick Open (Ctrl+P) and Command Palette (Ctrl+Shift+P): a floating glass card with fuzzy search.

use std::path::PathBuf;

use gpui_kit::base::{h_flex, v_flex};
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::*;

use dng_app::quick_open::{COMMANDS, list_files, rank};

use crate::glass::Glass;
use crate::workspace::*;

const LIMIT: usize = 60;

enum PalIcon {
    File(String),
    Command,
}

enum Entry {
    File(PathBuf),
    /// (command id, label, shortcut hint)
    Command(String, String, String),
}

use crate::workspace::{Workspace, PaletteMode, NewFile, OpenFile, OpenFolder, Save, SaveAs, SaveAll, CloseTab, CloseAll, ToggleSidebar, TogglePanel, ToggleTerminal, FindInFiles, RunCheck, ShowOutput, OpenSettings, SwitchTheme, SplitRight, SplitDown, GotoLine, CloseSplit, CheckUpdates, About, ShowExtensions, Quit};

impl Workspace {
    pub fn open_palette(&mut self, mode: PaletteMode, window: &mut Window, cx: &mut Context<Self>) {
        if mode == PaletteMode::Files && self.palette_files.is_empty() {
            self.palette_files = list_files(&self.root);
        }
        self.palette = Some(mode);
        self.palette_selected = 0;
        let placeholder = match mode {
            PaletteMode::Files => "Tìm file theo tên...",
            PaletteMode::Commands => "Gõ tên lệnh...",
        };
        self.palette_input.update(cx, |i, cx| {
            i.set_value("", window, cx);
            i.set_placeholder(placeholder, window, cx);
            i.focus(window, cx);
        });
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        match self.active_tab().map(|t| t.editor.clone()) {
            Some(editor) => editor.update(cx, |e, cx| e.focus(window, cx)),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    fn palette_entries(&self, cx: &App) -> Vec<Entry> {
        let query = self.palette_input.read(cx).value().to_string();
        match self.palette {
            Some(PaletteMode::Files) => rank(&query, &self.palette_files, |p| p.to_string_lossy().to_string(), LIMIT)
                .into_iter()
                .map(|p| Entry::File(p.clone()))
                .collect(),
            Some(PaletteMode::Commands) => {
                // Built-in commands plus commands of enabled extensions (Dungeon / VS Code).
                let mut all: Vec<(String, String, String)> = COMMANDS.iter().map(|&(id, label, keys)| (id.to_string(), label.to_string(), keys.to_string())).collect();
                for (id, title, ext) in &self.ext_rt.commands {
                    let name = self.extensions.iter().find(|e| &e.id == ext).map(|e| e.display_name.clone()).unwrap_or_default();
                    all.push((id.clone(), title.clone(), name));
                }
                for path in self.settings.string_list("workbench.recentFolders") {
                    if let Some(name) = std::path::Path::new(&path).file_name().and_then(|n| n.to_str()) {
                        all.push((format!("open_recent:{}", path), format!("Open Recent: {}", name), "".to_string()));
                    }
                }
                rank(&query, &all, |c| c.1.clone(), LIMIT).into_iter().map(|(id, label, keys)| Entry::Command(id.clone(), label.clone(), keys.clone())).collect()
            }
            None => Vec::new(),
        }
    }

    pub fn palette_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entries = self.palette_entries(cx);
        let Some(entry) = entries.into_iter().nth(self.palette_selected) else { return };
        self.close_palette(window, cx);
        match entry {
            Entry::File(rel) => {
                let path = self.root.join(rel);
                self.open_path(path, window, cx);
            }
            Entry::Command(id, ..) => self.run_command(&id, window, cx),
        }
    }

    /// Dispatch a palette command by id (ids come from `quick_open::COMMANDS`).
    pub fn run_command(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let action: Box<dyn Action> = match id {
            "new_file" => Box::new(NewFile),
            "open_file" => Box::new(OpenFile),
            "open_folder" => Box::new(OpenFolder),
            "save" => Box::new(Save),
            "save_as" => Box::new(SaveAs),
            "save_all" => Box::new(SaveAll),
            "close_tab" => Box::new(CloseTab),
            "close_all" => Box::new(CloseAll),
            "toggle_sidebar" => Box::new(ToggleSidebar),
            "toggle_panel" => Box::new(TogglePanel),
            "toggle_terminal" => Box::new(ToggleTerminal),
            "search" => Box::new(FindInFiles),
            "problems" => Box::new(RunCheck),
            "output" => Box::new(ShowOutput),
            "settings" => Box::new(OpenSettings),
            "switch_theme" => Box::new(SwitchTheme),
            "split_right" => Box::new(SplitRight),
            "split_down" => Box::new(SplitDown),
            "goto_line" => Box::new(GotoLine),
            "close_split" => Box::new(CloseSplit),
            id if id.starts_with("open_recent:") => {
                let path = PathBuf::from(id.trim_start_matches("open_recent:"));
                if path.exists() {
                    self.set_root(path, window, cx);
                }
                return;
            }
            "check_updates" => Box::new(CheckUpdates),
            "about" => Box::new(About),
            "extensions" => Box::new(ShowExtensions),
            "quit" => Box::new(Quit),
            // Not built in: an extension command.
            other => {
                if !self.run_ext_command(other, cx) {
                    self.output.warn(format!("Không có lệnh {other}"));
                }
                return;
            }
        };
        // Dispatch from the workspace so its on_action handlers receive it.
        window.focus(&self.focus, cx);
        window.dispatch_action(action, cx);
    }

    pub fn render_palette(&self, glass: Glass, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = self.palette_entries(cx);
        let selected = self.palette_selected.min(entries.len().saturating_sub(1));
        let count = entries.len();
        let rows = entries.into_iter().enumerate().map(|(i, e)| {
            let (icon, label, hint) = match e {
                Entry::File(p) => {
                    let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let dir = p.parent().map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
                    (PalIcon::File(name.clone()), name, dir)
                }
                Entry::Command(_, label, keys) => (PalIcon::Command, label, keys),
            };
            let icon_el = match icon {
                PalIcon::File(ref name) => file_icon(self.icon_theme.as_deref(), &self.langs, name, false, false, glass, !glass_is_dark(glass)),
                PalIcon::Command => Icon::new(IconName::ChevronRight).xsmall().text_color(glass.muted).into_any_element(),
            };
            h_flex()
                .id(("pal", i))
                .px_3()
                .py_1()
                .gap_2()
                .rounded_md()
                .text_sm()
                .when(i == selected, |d| d.bg(glass.accent_tint).border_1().border_color(glass.rim_strong))
                .hover(|s| s.bg(glass.hover))
                .child(icon_el)
                .child(label)
                .child(div().flex_1())
                .child(div().text_xs().text_color(glass.muted).child(hint))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.palette_selected = i;
                    this.palette_confirm(window, cx);
                }))
        });
        // Scrim + floating card near the top, like VS Code's quick input.
        div()
            .id("palette-scrim")
            .absolute()
            .inset_0()
            .bg(hsla(0., 0., 0., 0.25))
            .flex()
            .justify_center()
            .on_click(cx.listener(|this, _, window, cx| this.close_palette(window, cx)))
            .child(
                v_flex()
                    .id("palette")
                    .mt(px(52.))
                    .w(px(620.))
                    .max_h(px(440.))
                    .p_2()
                    .gap_1()
                    .rounded_xl()
                    .bg(glass.overlay)
                    .border_1()
                    .border_color(glass.rim_strong)
                    .shadow_xl()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .capture_key_down(cx.listener(move |this, ev: &KeyDownEvent, window, cx| {
                        match ev.keystroke.key.as_str() {
                            "up" => this.palette_selected = this.palette_selected.saturating_sub(1),
                            "down" => this.palette_selected = (this.palette_selected + 1).min(count.saturating_sub(1)),
                            "escape" => this.close_palette(window, cx),
                            _ => return,
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(crate::glass::field(&self.palette_input, glass, window, cx))
                    .child(div().id("palette-list").flex_1().min_h_0().overflow_y_scroll().children(rows))
                    .when(count == 0, |d| d.child(div().px_3().py_1().text_sm().text_color(glass.muted).child("Không có kết quả"))),
            )
    }
}
