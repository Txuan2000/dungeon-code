//! dng-code on GPUI (Zed's UI framework) via gpui-kit: VS Code layout, macOS Liquid Glass look.
//!
//! Test hooks (never touch the user's mouse/keyboard):
//! - `DNG_OFFSCREEN=1` opens the window without taking focus, for PrintWindow screenshots.
//! - `DNG_OPEN=<file>` opens a file at startup.
//! - `DNG_SCRIPT=step;step` drives the UI at startup (see `Workspace::run_script_step`).

#![recursion_limit = "512"]

mod ext_runtime;
mod extensions_view;
mod glass;
mod palette;
mod panels;
mod prompt;
mod save_hooks;
mod terminal_view;
mod workspace;

use gpui_kit::*;

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(|cx| {
            gpui_kit::init(cx);
            workspace::init(cx);
            prompt::init(cx);

            // GPUI clamps off-display bounds back onto a display, so the screenshot script moves the
            // window away itself; here we only avoid taking focus.
            let offscreen = std::env::var_os("DNG_OFFSCREEN").is_some();
            let bounds = Bounds::centered(None, size(px(1360.), px(860.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(component::TitleBar::title_bar_options()),
                // Acrylic: real blur of whatever is behind the window (Liquid Glass); Mica only tints.
                window_background: WindowBackgroundAppearance::Blurred,
                window_min_size: Some(gpui_kit::size(px(800.), px(500.))),
                focus: !offscreen,
                ..Default::default()
            };
            // open_window wraps the view in gpui-kit's Root itself.
            gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| workspace::Workspace::new(window, cx)))
            .detach();
        });
}
