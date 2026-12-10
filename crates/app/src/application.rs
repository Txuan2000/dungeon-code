//! Application - main egui application entry point.
//! Initializes the egui framework and runs the main event loop.

use eframe::egui;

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
}

impl Default for MainWindow {
    fn default() -> Self {
        Self {
            workbench: crate::workbench::Workbench::new(),
            title: "dng-code".to_string(),
            should_close: false,
        }
    }
}

impl MainWindow {
    /// Create a new main window.
    fn new() -> Self {
        Self::default()
    }

    /// Render the UI for one frame.
    fn ui(&mut self, ctx: &egui::Context) {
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

        egui::SidePanel::left("sidebar").show(ctx, |ui| {
            ui.heading("Explorer");
            ui.separator();
            ui.label("No folder opened");
            ui.add_space(10.0);
            if ui.button("Open Folder").clicked() {
                // TODO: Open folder dialog
            }
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Editor");
            ui.separator();
            ui.label("No file open");
            ui.add_space(10.0);
            ui.label(format!("Workbench splits: {}", self.workbench.splits()));
        });

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.label("dng-code 0.1.0-beta");
            ui.separator();
            ui.label("UTF-8");
            ui.separator();
            ui.label("Line 1, Col 1");
        });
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
        let options = eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1024.0, 768.0])
                .with_title("dng-code"),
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
        // Just verify it can be constructed without panicking
        let _ = app;
    }

    #[test]
    fn test_main_window_default() {
        let window = MainWindow::default();
        assert_eq!(window.title, "dng-code");
        assert!(!window.should_close);
    }
}
