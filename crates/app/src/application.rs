//! Application - main egui application entry point.
//! Initializes the egui framework and runs the main event loop.

use eframe::egui;
use std::path::PathBuf;

/// Main application state for dng-code.
pub struct Application {
    /// Main window state.
    main_window: MainWindow,
}

/// Main window containing the workbench and egui state.
struct MainWindow {
    /// Workbench UI container.
    workbench: crate::workbench::Workbench,
    /// Window title.
    title: String,
    /// Whether the window should close.
    should_close: bool,
    /// Sidebar state.
    sidebar: crate::explorer::Explorer,
    /// Status bar state.
    status_bar: crate::status_bar::StatusBar,
    /// Active editor instance.
    editor: crate::editor::Editor,
    /// Current file path (None if unsaved).
    current_file: Option<PathBuf>,
    /// Extension runtime (Wasm host + registry).
    extensions: dng_extension_api::ExtensionApi,
    /// Extension loading path input buffer.
    ext_load_path: String,
    /// Last extension load result message.
    ext_load_msg: Option<String>,
    /// User settings (key/value store).
    settings: dng_config::Settings,
    /// Whether the settings panel is open.
    settings_open: bool,
    /// Settings editor: key being edited.
    settings_edit_key: Option<String>,
    /// Settings editor: value buffer.
    settings_edit_value: String,
    /// Last settings save message.
    settings_save_msg: Option<String>,
    /// Terminal PTY session.
    terminal: dng_terminal::pty::Pty,
    /// Terminal output buffer.
    terminal_output: String,
    /// Terminal input buffer.
    terminal_input: String,
    /// Whether the terminal panel is open.
    terminal_open: bool,
    /// Last terminal action message.
    terminal_msg: Option<String>,
}

impl Default for MainWindow {
    fn default() -> Self {
        Self {
            workbench: crate::workbench::Workbench::new(),
            title: "dng-code".to_string(),
            should_close: false,
            sidebar: crate::explorer::Explorer::new(std::env::current_dir().unwrap_or_default()),
            status_bar: crate::status_bar::StatusBar::new(),
            editor: crate::editor::Editor::new(),
            current_file: None,
            extensions: dng_extension_api::ExtensionApi::new().unwrap_or_default(),
            ext_load_path: String::new(),
            ext_load_msg: None,
            settings: default_settings(),
            settings_open: false,
            settings_edit_key: None,
            settings_edit_value: String::new(),
            settings_save_msg: None,
            terminal: dng_terminal::pty::Pty::new(),
            terminal_output: String::new(),
            terminal_input: String::new(),
            terminal_open: false,
            terminal_msg: None,
        }
    }
}

/// Default user settings (mirrors dng-config defaults layer).
fn default_settings() -> dng_config::Settings {
    let mut s = dng_config::Settings::new();
    let _ = s.set_typed("editor.fontSize".to_string(), 14i64);
    let _ = s.set_typed("editor.insertSpaces".to_string(), true);
    let _ = s.set_typed("editor.tabSize".to_string(), 4i64);
    let _ = s.set_typed("editor.wordWrap".to_string(), "on".to_string());
    let _ = s.set_typed("workbench.colorTheme".to_string(), "Default Dark+".to_string());
    let _ = s.set_typed("files.autoSave".to_string(), "off".to_string());
    s
}

impl MainWindow {
    /// Create a new main window.
    fn new() -> Self {
        Self::default()
    }

    /// Render the UI for one frame.
    fn ui(&mut self, ctx: &egui::Context) {
        // Handle keyboard shortcuts
        self.handle_keyboard(ctx);

        // Top panel - menu bar
        egui::TopBottomPanel::top("top_panel").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                if ui.button("File").clicked() {
                    // TODO: Open file menu
                }
                if ui.button("Edit").clicked() {
                    // TODO: Open edit menu
                }
                if ui.button("View").clicked() {
                    // TODO: Open view menu
                }
                if ui.button("Help").clicked() {
                    // TODO: Open help menu
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("✕").clicked() {
                        self.should_close = true;
                    }
                });
            });
        });

        // Left sidebar - file explorer
        if self.workbench.sidebar_visible() {
            egui::SidePanel::left("sidebar").show(ctx, |ui| {
                ui.heading("Explorer");
                ui.separator();

                if self.sidebar.is_loading() {
                    ui.label("Loading...");
                } else if let Some(err) = self.sidebar.error() {
                    ui.colored_label(egui::Color32::RED, err);
                } else {
                    let root = self.sidebar.root().to_string_lossy().to_string();
                    ui.label(root);
                    ui.add_space(6.0);
                    if ui.button("Refresh").clicked() {
                        self.sidebar.load();
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    let mut open_path: Option<std::path::PathBuf> = None;
                    let mut toggle_paths: Vec<std::path::PathBuf> = Vec::new();
                    Self::render_explorer_nodes(
                        ui,
                        &self.sidebar.nodes(),
                        &mut open_path,
                        &mut toggle_paths,
                    );
                    for path in toggle_paths {
                        self.sidebar.toggle_expand(&path);
                    }
                    if let Some(path) = open_path {
                        self.open_file(path);
                    }

                    ui.separator();
                    ui.add_space(4.0);
                    ui.heading("Extensions");
                    ui.label("Wasm extension runtime");
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut self.ext_load_path);
                        if ui.button("Load").clicked() {
                            let path = std::path::PathBuf::from(&self.ext_load_path);
                            match std::fs::read(&path) {
                                Ok(wasm_bytes) => {
                                    match self.extensions.register_extension("ext", &wasm_bytes) {
                                        Ok(_) => {
                                            self.ext_load_msg = Some(format!("Loaded {}", path.display()));
                                            self.ext_load_path.clear();
                                        }
                                        Err(e) => {
                                            self.ext_load_msg = Some(format!("Load failed: {}", e));
                                        }
                                    }
                                }
                                Err(e) => {
                                    self.ext_load_msg = Some(format!("Read failed: {}", e));
                                }
                            }
                        }
                    });
                    if let Some(msg) = &self.ext_load_msg {
                        ui.colored_label(egui::Color32::YELLOW, msg);
                    }
                    ui.add_space(4.0);
                    let ext_names = self.extensions.list_extensions();
                    if ext_names.is_empty() {
                        ui.label("No extensions loaded");
                    } else {
                        for name in &ext_names {
                            ui.label(format!("• {}", name));
                        }
                    }
                }
            });
        }

        // Central panel - editor area
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Editor");
            ui.separator();

            // Collect tab info before rendering to avoid borrow conflicts
            let tabs: Vec<(usize, String, bool)> = self
                .workbench
                .tabs()
                .iter()
                .enumerate()
                .map(|(i, tab)| {
                    let is_active = self.workbench.active_tab() == Some(tab);
                    let title = if tab.modified {
                        format!("● {}", tab.title)
                    } else {
                        tab.title.clone()
                    };
                    (i, title, is_active)
                })
                .collect();

            let mut tab_to_close: Option<usize> = None;

            if !tabs.is_empty() {
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    for (i, title, is_active) in &tabs {
                        if ui.selectable_label(*is_active, title).clicked() {
                            // Tab clicked - activate it (handled by workbench state)
                        }
                        if ui.button("✕").on_hover_text("Close tab").clicked() {
                            tab_to_close = Some(*i);
                        }
                    }
                });
                ui.separator();
            }

            // Handle tab close after egui context is released
            if let Some(close_idx) = tab_to_close {
                self.workbench.close_tab(close_idx);
            }

            // Editor content
            if let Some(active_tab) = self.workbench.active_tab() {
                if let Some(path_str) = active_tab.path.to_str() {
                    ui.label(format!("Editing: {}", path_str));
                }
                ui.add_space(10.0);

                // Render the editor widget
                self.editor.has_focus = true;
                let _response = ui.add(&mut self.editor);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label("No file open");
                    ui.add_space(10.0);
                    ui.label("Open a file from the sidebar or use File > Open");
                });
            }
        });

        // Bottom panel - search, terminal, etc.
        if self.workbench.panel_visible() {
            egui::TopBottomPanel::bottom("bottom_panel").show(ctx, |ui| {
                ui.heading("Search");
                ui.separator();
                let mut query = String::new();
                ui.text_edit_singleline(&mut query);
                ui.add_space(6.0);
                if ui.button("Search").clicked() && !query.trim().is_empty() {
                    // Search execution wired in G11; query captured above.
                    let _ = query;
                }
                ui.add_space(6.0);
                ui.separator();
                ui.label("Search results (G11)");
                ui.add_space(6.0);
                ui.separator();
                ui.heading("Extensions (commands / views / keybindings)");
                ui.label(format!("commands: {}", self.extensions.list_commands().len()));
                ui.label(format!("views: {}", self.extensions.list_views().len()));
                ui.label(format!("keybindings: {}", self.extensions.list_keybindings().len()));
                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    let search_sel = !self.settings_open && !self.terminal_open;
                    if ui.selectable_label(search_sel, "Search").clicked() {
                        self.settings_open = false;
                        self.terminal_open = false;
                    }
                    if ui.selectable_label(self.settings_open, "Settings").clicked() {
                        self.settings_open = true;
                        self.terminal_open = false;
                    }
                    if ui.selectable_label(self.terminal_open, "Terminal").clicked() {
                        self.terminal_open = true;
                        self.settings_open = false;
                    }
                    if ui.button("Close Panel").clicked() {
                        self.workbench.toggle_panel();
                    }
                });
                if self.settings_open {
                    Self::settings_panel_ui(self, ui);
                } else if self.terminal_open {
                    Self::terminal_panel_ui(self, ui);
                } else {
                    ui.label("Search results (G11)");
                }
            });
        }

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            let (line, col) = {
                let pos = self.editor.cursor();
                (pos.line + 1, pos.column + 1)
            };
            self.status_bar.line = line;
            self.status_bar.column = col;
            self.status_bar.ui(ui);
        });
    }

    /// Open a file: add a tab and load its content into the editor.
    fn open_file(&mut self, path: std::path::PathBuf) {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        self.editor.set_content(&content);
        self.current_file = Some(path.clone());
        self.workbench.open_tab(path.clone());
        self.sidebar.select(path);
    }

    /// Recursively render explorer tree nodes, collecting files to open and folders to toggle.
    fn render_explorer_nodes(
        ui: &mut egui::Ui,
        nodes: &[crate::explorer::ExplorerNode],
        open_path: &mut Option<std::path::PathBuf>,
        toggle_paths: &mut Vec<std::path::PathBuf>,
    ) {
        for node in nodes {
            if node.is_dir {
                let label = node.path.file_name().unwrap_or_default().to_string_lossy();
                let header = if node.expanded { "▼" } else { "▶" };
                if ui.button(format!("{} {}", header, label)).clicked() {
                    toggle_paths.push(node.path.clone());
                }
                if node.expanded && !node.children.is_empty() {
                    ui.indent(node.path.to_string_lossy().as_ref(), |ui| {
                        Self::render_explorer_nodes(ui, &node.children, open_path, toggle_paths);
                    });
                }
            } else {
                let label = node.path.file_name().unwrap_or_default().to_string_lossy();
                if ui.selectable_label(false, format!("📄 {}", label)).clicked() {
                    *open_path = Some(node.path.clone());
                }
            }
        }
    }

    /// Render the settings panel (key/value editor + save).
    fn settings_panel_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Settings");
        ui.separator();
        if ui.button("← Back to Search").clicked() {
            self.settings_open = false;
        }
        ui.add_space(6.0);

        // Collect settings keys to avoid borrow conflicts while editing
        let keys: Vec<String> = self.settings.data().keys().cloned().collect();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for key in keys {
                let value = self.settings.get(&key).cloned().unwrap_or_default();
                let value_str = match &value {
                    dng_config::SettingsValue::String(s) => s.clone(),
                    dng_config::SettingsValue::Bool(b) => b.to_string(),
                    dng_config::SettingsValue::Integer(i) => i.to_string(),
                    dng_config::SettingsValue::Float(f) => f.to_string(),
                    dng_config::SettingsValue::Null => String::new(),
                    dng_config::SettingsValue::Array(_) => "[array]".to_string(),
                    dng_config::SettingsValue::Object(_) => "{object}".to_string(),
                };

                ui.horizontal(|ui| {
                    ui.label(&key);
                    let value_str_clone = value_str.clone();
                    if self.settings_edit_key.as_deref() == Some(&key) {
                        ui.text_edit_singleline(&mut self.settings_edit_value);
                        if ui.button("✓").clicked() {
                            let new_val = dng_config::SettingsValue::String(
                                std::mem::take(&mut self.settings_edit_value),
                            );
                            self.settings.set(key.clone(), new_val);
                            self.settings_edit_key = None;
                        }
                        if ui.button("✕").clicked() {
                            self.settings_edit_key = None;
                        }
                    } else {
                        ui.label(&value_str);
                        if ui.button("✎").clicked() {
                            self.settings_edit_key = Some(key.clone());
                            self.settings_edit_value = value_str_clone;
                        }
                    }
                });
            }
        });

        ui.add_space(6.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Save settings.jsonc").clicked() {
                self.save_settings();
            }
            if let Some(msg) = &self.settings_save_msg {
                ui.colored_label(egui::Color32::YELLOW, msg);
            }
        });
    }

    /// Render the terminal panel (PTY output + input).
    fn terminal_panel_ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Terminal");
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Spawn shell").clicked() {
                match self.terminal.spawn("sh -i", None) {
                    Ok(()) => self.terminal_msg = Some("Shell spawned (PTY read stubbed)".to_string()),
                    Err(e) => self.terminal_msg = Some(format!("Spawn failed: {}", e)),
                }
            }
            if ui.button("Clear").clicked() {
                self.terminal_output.clear();
            }
        });
        if let Some(msg) = &self.terminal_msg {
            ui.colored_label(egui::Color32::YELLOW, msg);
        }
        ui.add_space(4.0);
        ui.label("PTY output (read stubbed in dng-terminal):");
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(&self.terminal_output);
        });
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.terminal_input);
            if ui.button("Send").clicked() || (ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                let line = std::mem::take(&mut self.terminal_input);
                if !line.trim().is_empty() {
                    self.terminal_output.push_str(&format!("> {}\n", line));
                    // PTY write is stubbed in dng-terminal; echo input as placeholder output.
                    self.terminal_output.push_str("    (PTY write stubbed)\n");
                }
            }
        });
    }

    /// Persist settings to settings.jsonc in the config directory.
    fn save_settings(&mut self) {
        let config_dir = if let Ok(dir) = std::env::var("APPDATA") {
            std::path::PathBuf::from(dir).join("dng-code")
        } else if let Ok(dir) = std::env::var("HOME") {
            std::path::PathBuf::from(dir).join(".config").join("dng-code")
        } else {
            std::path::PathBuf::from(".").join("dng-code")
        };
        let _ = std::fs::create_dir_all(&config_dir);
        let path = config_dir.join("settings.jsonc");
        let json = serde_json::to_string_pretty(&self.settings.to_json()).unwrap_or_default();
        match std::fs::write(&path, json) {
            Ok(()) => self.settings_save_msg = Some(format!("Saved to {}", path.display())),
            Err(e) => self.settings_save_msg = Some(format!("Save failed: {}", e)),
        }
    }

    /// Handle keyboard shortcuts.
    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        if !self.editor.has_focus {
            return;
        }

        let input = ctx.input(|i| i.clone());

        // Ctrl+S: Save
        if input.modifiers.command && input.key_pressed(egui::Key::S) {
            // TODO: Save file
        }

        // Ctrl+O: Open file
        if input.modifiers.command && input.key_pressed(egui::Key::O) {
            // TODO: Open file dialog
        }

        // Ctrl+N: New file
        if input.modifiers.command && input.key_pressed(egui::Key::N) {
            self.editor.set_content("");
            self.current_file = None;
            self.workbench.open_tab(PathBuf::from("Untitled"));
        }

        // Ctrl+Z: Undo
        if input.modifiers.command && input.key_pressed(egui::Key::Z) {
            self.editor.buffer.undo();
        }

        // Ctrl+Y or Ctrl+Shift+Z: Redo
        if input.modifiers.command && input.key_pressed(egui::Key::Y) {
            self.editor.buffer.redo();
        }

        // Ctrl+C: Copy
        if input.modifiers.command && input.key_pressed(egui::Key::C) {
            if let Some(text) = self.editor.selected_text() {
                // TODO: Set clipboard
                let _ = text;
            }
        }

        // Ctrl+V: Paste
        if input.modifiers.command && input.key_pressed(egui::Key::V) {
            // TODO: Get from clipboard
        }

        // Ctrl+X: Cut
        if input.modifiers.command && input.key_pressed(egui::Key::X) {
            if let Some(text) = self.editor.selected_text() {
                // TODO: Set clipboard and delete
                let _ = text;
            }
        }

        // Ctrl+F: Find
        if input.modifiers.command && input.key_pressed(egui::Key::F) {
            // TODO: Open find dialog
        }

        // Ctrl+A: Select all
        if input.modifiers.command && input.key_pressed(egui::Key::A) {
            self.editor.begin_selection();
            self.editor.move_cursor_buffer_end();
            self.editor.extend_selection_to_cursor();
        }
    }
}

impl eframe::App for MainWindow {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.ui(ctx);
        if self.should_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl Application {
    /// Create a new application instance.
    pub fn new() -> Self {
        Self {
            main_window: MainWindow::new(),
        }
    }

    /// Run the application event loop.
    /// This blocks until the window is closed.
    pub fn run() -> anyhow::Result<()> {
        // Load embedded app icon.
        let icon_bytes = include_bytes!("../resources/icon.png");
        let icon = image::load_from_memory(icon_bytes)
            .ok()
            .and_then(|img| {
                let rgba = img.to_rgba8();
                let (width, height) = rgba.dimensions();
                Some(egui::IconData {
                    width,
                    height,
                    rgba: rgba.into_raw(),
                })
            });

        let mut viewport = egui::ViewportBuilder::default()
            .with_inner_size([1024.0, 768.0])
            .with_title("dng-code");
        if let Some(icon) = icon {
            viewport = viewport.with_icon(std::sync::Arc::new(icon));
        }
        let options = eframe::NativeOptions {
            viewport,
            ..Default::default()
        };

        eframe::run_native(
            "dng-code",
            options,
            Box::new(|_cc| Ok(Box::new(MainWindow::new()))),
        )
        .map_err(|e| anyhow::anyhow!("Failed to run egui application: {}", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_application_new() {
        let app = Application::new();
        let _ = app;
    }

    #[test]
    fn test_main_window_default() {
        let window = MainWindow::default();
        assert_eq!(window.title, "dng-code");
        assert!(!window.should_close);
    }

    #[test]
    fn test_workbench_tab_operations() {
        let mut wb = crate::workbench::Workbench::new();
        assert_eq!(wb.tabs().len(), 0);

        wb.open_tab(std::path::PathBuf::from("/test/file.rs"));
        assert_eq!(wb.tabs().len(), 1);
        assert_eq!(wb.active_tab().unwrap().title, "file.rs");

        wb.open_tab(std::path::PathBuf::from("/test/main.rs"));
        assert_eq!(wb.tabs().len(), 2);

        wb.close_tab(0);
        assert_eq!(wb.tabs().len(), 1);
    }

    #[test]
    fn test_workbench_sidebar_panel_toggle() {
        let mut wb = crate::workbench::Workbench::new();
        assert!(wb.sidebar_visible());
        assert!(!wb.panel_visible());

        wb.toggle_sidebar();
        assert!(!wb.sidebar_visible());

        wb.toggle_panel();
        assert!(wb.panel_visible());
    }
}
