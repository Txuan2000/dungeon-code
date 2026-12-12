//! Integrated terminal: the machine's own shell (pwsh / PowerShell / $SHELL) running persistently in
//! a ConPTY/PTY, emulated by `alacritty_terminal` (the engine Zed uses), drawn with GPUI.
//! Supports colors, cursor, interactive programs, `cd`, scrollback, paste and resize.

use std::borrow::Cow;
use std::cell::Cell as StdCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use alacritty_terminal::event::{Event as TermEvent, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::test::TermSize;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{Color, NamedColor, Rgb};
use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};

use dng_app::terminal::{ansi_rgb, key_bytes};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::*;

#[derive(Clone)]
struct Proxy(UnboundedSender<TermEvent>);

impl EventListener for Proxy {
    fn send_event(&self, event: TermEvent) {
        let _ = self.0.unbounded_send(event);
    }
}

pub struct TerminalView {
    term: Arc<FairMutex<Term<Proxy>>>,
    sender: EventLoopSender,
    focus: FocusHandle,
    size: (usize, usize),
    bounds: Rc<StdCell<Bounds<Pixels>>>,
    /// Measured advance of one monospace cell.
    cell_w: f32,
    exited: bool,
    pub title: SharedString,
}

/// The user's shell: pwsh if installed, else Windows PowerShell; $SHELL on Unix.
fn default_shell() -> tty::Shell {
    if cfg!(windows) {
        let pwsh = std::process::Command::new("where").arg("pwsh.exe").output().map(|o| o.status.success()).unwrap_or(false);
        let program = if pwsh { "pwsh.exe" } else { "powershell.exe" };
        tty::Shell::new(program.into(), vec!["-NoLogo".into()])
    } else {
        tty::Shell::new(std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()), Vec::new())
    }
}

/// Fallback cell width until the font is measured.
const CELL_W: f32 = 8.0;
const CELL_H: f32 = 18.0;

impl TerminalView {
    /// Start the shell in `cwd` and return the view, or why the shell could not start.
    pub fn spawn(cwd: &Path, cx: &mut App) -> Result<Entity<Self>, String> {
        let (cols, rows) = (100, 12);
        let (tx, mut rx) = unbounded();
        let proxy = Proxy(tx);
        let term = Arc::new(FairMutex::new(Term::new(Config::default(), &TermSize::new(cols, rows), proxy.clone())));
        let options = tty::Options {
            shell: Some(default_shell()),
            working_directory: Some(cwd.to_path_buf()),
            drain_on_exit: true,
            env: Default::default(),
            #[cfg(windows)]
            escape_args: false,
        };
        tty::setup_env();
        let window = WindowSize { num_lines: rows as u16, num_cols: cols as u16, cell_width: CELL_W as u16, cell_height: CELL_H as u16 };
        let pty = tty::new(&options, window, 0).map_err(|e| format!("Không mở được shell: {e}"))?;
        let event_loop = EventLoop::new(term.clone(), proxy, pty, true, false).map_err(|e| e.to_string())?;
        let sender = event_loop.channel();
        event_loop.spawn();

        Ok(cx.new(move |cx| {
        // Terminal events arrive on the PTY thread; handle them on the UI thread.
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while let Some(event) = rx.next().await {
                let alive = this.update(cx, |this, cx| match event {
                    TermEvent::Wakeup | TermEvent::MouseCursorDirty | TermEvent::CursorBlinkingChange => cx.notify(),
                    // Replies the shell expects (cursor position reports and the like).
                    TermEvent::PtyWrite(text) => this.write(text.into_bytes()),
                    TermEvent::Title(t) => this.title = t.into(),
                    TermEvent::ClipboardStore(_, text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
                    TermEvent::Exit | TermEvent::ChildExit(_) => {
                        this.exited = true;
                        cx.notify();
                    }
                    _ => {}
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            term,
            sender,
            focus: cx.focus_handle(),
            size: (cols, rows),
            bounds: Rc::new(StdCell::new(Bounds::default())),
            cell_w: CELL_W,
            exited: false,
            title: "".into(),
        }
        }))
    }

    pub fn exited(&self) -> bool {
        self.exited
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let _ = self.sender.send(Msg::Input(bytes.into()));
    }

    /// Type a command as if entered by the user (used by scripts/tests).
    pub fn run(&self, command: &str) {
        self.write(format!("{command}\r").into_bytes());
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// Fit the grid to the element's last laid-out size.
    fn sync_size(&mut self) {
        let b = self.bounds.get();
        let cols = ((f32::from(b.size.width) - 8.0) / self.cell_w).floor().max(10.0) as usize;
        let rows = (f32::from(b.size.height) / CELL_H).floor().max(3.0) as usize;
        if (cols, rows) != self.size && f32::from(b.size.width) > 0.0 {
            self.size = (cols, rows);
            self.term.lock().resize(TermSize::new(cols, rows));
            let _ = self.sender.send(Msg::Resize(WindowSize {
                num_lines: rows as u16,
                num_cols: cols as u16,
                cell_width: self.cell_w as u16,
                cell_height: CELL_H as u16,
            }));
        }
    }

    fn key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        let app_cursor = self.term.lock().mode().contains(TermMode::APP_CURSOR);
        if m.control && m.shift && ks.key == "v" || (m.control && ks.key == "v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                self.write(text.replace("\r\n", "\r").replace('\n', "\r").into_bytes());
            }
            cx.stop_propagation();
            return;
        }
        // Plain text (including IME / Telex input) arrives through the input handler below.
        let special = matches!(ks.key.as_str(), "enter" | "tab" | "backspace" | "escape");
        if ks.key_char.is_some() && !m.control && !m.alt && !special {
            return;
        }
        if let Some(bytes) = key_bytes(&ks.key, ks.key_char.as_deref(), m.control, m.alt, m.shift, app_cursor) {
            self.term.lock().scroll_display(Scroll::Bottom);
            self.write(bytes);
            cx.stop_propagation();
        }
    }
}

fn ansi(index: usize, dark: bool) -> Hsla {
    rgb(ansi_rgb(index, dark)).into()
}

fn to_hsla(rgb_: Rgb) -> Hsla {
    rgb(((rgb_.r as u32) << 16) | ((rgb_.g as u32) << 8) | rgb_.b as u32).into()
}

/// Resolve a cell color; `None` means "default" (let the glass show through for backgrounds).
fn resolve(color: Color, colors: &alacritty_terminal::term::color::Colors, dark: bool) -> Option<Hsla> {
    match color {
        Color::Spec(c) => Some(to_hsla(c)),
        Color::Indexed(i) => Some(colors[i as usize].map(to_hsla).unwrap_or_else(|| ansi(i as usize, dark))),
        Color::Named(n) => match n {
            NamedColor::Foreground | NamedColor::Background | NamedColor::Cursor => None,
            NamedColor::BrightForeground => None,
            NamedColor::DimForeground => None,
            n => {
                let i = n as usize;
                if i < 16 { Some(colors[i].map(to_hsla).unwrap_or_else(|| ansi(i, dark))) } else { None }
            }
        },
    }
}

struct Run {
    text: String,
    fg: Option<Hsla>,
    bg: Option<Hsla>,
    bold: bool,
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mono = cx.theme().mono_font_family.clone();
        let font_id = window.text_system().resolve_font(&font(mono.clone()));
        if let Ok(adv) = window.text_system().advance(font_id, px(13.), 'm') {
            self.cell_w = f32::from(adv.width);
        }
        self.sync_size();
        let cell_w = self.cell_w;
        let dark = cx.theme().mode.is_dark();
        let default_fg: Hsla = if dark { hsla(0., 0., 0.88, 1.) } else { hsla(220. / 360., 0.2, 0.15, 1.) };
        let focused = self.focus.is_focused(window);

        // Snapshot the visible grid into styled runs per row.
        let (rows, cursor) = {
            let term = self.term.lock();
            let content = term.renderable_content();
            let screen = term.screen_lines();
            let offset = content.display_offset as i32;
            let mut rows: Vec<Vec<Run>> = (0..screen).map(|_| Vec::new()).collect();
            for item in content.display_iter {
                let line = item.point.line.0 + offset;
                if line < 0 || line as usize >= screen || item.cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                    continue;
                }
                let cell = &item.cell;
                let (mut fg, mut bg) = (resolve(cell.fg, content.colors, dark), resolve(cell.bg, content.colors, dark));
                if cell.flags.contains(Flags::INVERSE) {
                    std::mem::swap(&mut fg, &mut bg);
                    fg = fg.or(Some(hsla(0., 0., 0.1, 1.)));
                    bg = bg.or(Some(default_fg));
                }
                let bold = cell.flags.contains(Flags::BOLD);
                let row = &mut rows[line as usize];
                match row.last_mut() {
                    Some(r) if r.fg == fg && r.bg == bg && r.bold == bold => r.text.push(cell.c),
                    _ => row.push(Run { text: cell.c.to_string(), fg, bg, bold }),
                }
            }
            let c = content.cursor.point;
            (rows, (c.line.0 + offset, c.column.0))
        };

        let bounds = self.bounds.clone();
        let (focus, view) = (self.focus.clone(), cx.entity());
        div()
            .id("terminal")
            .key_context("Terminal")
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .px_1()
            .overflow_hidden()
            .font_family(mono)
            .text_size(px(13.))
            .line_height(px(CELL_H))
            .text_color(default_fg)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.focus(window, cx)))
            .on_scroll(cx.listener(|this, ev: &ScrollEvent, _, cx| {
                let dy = f32::from(ev.delta.pixel_delta(px(CELL_H)).y);
                let lines = (dy / CELL_H).round() as i32;
                if lines != 0 {
                    this.term.lock().scroll_display(Scroll::Delta(lines));
                    cx.notify();
                }
            }))
            .child(
                canvas(move |b, _, _| bounds.set(b), move |b, _, window, cx| {
                    window.handle_input(&focus, ElementInputHandler::new(b, view.clone()), cx);
                })
                .absolute()
                .size_full(),
            )
            .children(rows.into_iter().enumerate().map(move |(i, runs)| {
                let line = div().h(px(CELL_H)).flex().whitespace_nowrap().children(runs.into_iter().map(|r| {
                    let mut span = div().child(r.text);
                    if let Some(c) = r.fg {
                        span = span.text_color(c);
                    }
                    if let Some(c) = r.bg {
                        span = span.bg(c);
                    }
                    if r.bold {
                        span = span.font_weight(FontWeight::BOLD);
                    }
                    span
                }));
                // Cursor: a block over its cell (hollow when unfocused).
                if i as i32 == cursor.0 {
                    let x = px(cursor.1 as f32 * cell_w);
                    let block = div().absolute().top_0().left(x).w(px(cell_w)).h(px(CELL_H));
                    let block = if focused { block.bg(hsla(211. / 360., 1., 0.55, 0.65)) } else { block.border_1().border_color(hsla(211. / 360., 1., 0.55, 0.8)) };
                    div().relative().child(line).child(block).into_any_element()
                } else {
                    line.into_any_element()
                }
            }))
    }
}

/// Text input from the keyboard / IME goes straight to the shell; composition (preedit) text
/// is held back until committed.
impl EntityInputHandler for TerminalView {
    fn text_for_range(&mut self, _: std::ops::Range<usize>, _: &mut Option<std::ops::Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    fn replace_text_in_range(&mut self, _: Option<std::ops::Range<usize>>, text: &str, _: &mut Window, _: &mut Context<Self>) {
        self.term.lock().scroll_display(Scroll::Bottom);
        self.write(text.to_string().into_bytes());
    }

    fn replace_and_mark_text_in_range(&mut self, _: Option<std::ops::Range<usize>>, _: &str, _: Option<std::ops::Range<usize>>, _: &mut Window, _: &mut Context<Self>) {}

    fn bounds_for_range(&mut self, _: std::ops::Range<usize>, bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        // Place the IME candidate window at the cursor cell.
        let c = self.term.lock().grid().cursor.point;
        let origin = bounds.origin + point(px(4. + c.column.0 as f32 * self.cell_w), px(c.line.0.max(0) as f32 * CELL_H));
        Some(Bounds::new(origin, size(px(self.cell_w), px(CELL_H))))
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Drop for TerminalView {
    fn drop(&mut self) {
        let _ = self.sender.send(Msg::Shutdown);
    }
}

/// Open the OS terminal app at `dir` (Windows Terminal, else PowerShell; Terminal.app; x-terminal-emulator).
pub fn open_external(dir: &Path) -> std::io::Result<()> {
    use std::process::Command;
    if cfg!(windows) {
        if Command::new("wt.exe").arg("-d").arg(dir).spawn().is_ok() {
            return Ok(());
        }
        Command::new("cmd").args(["/C", "start", "", "powershell", "-NoExit"]).current_dir(dir).spawn().map(|_| ())
    } else if cfg!(target_os = "macos") {
        Command::new("open").args(["-a", "Terminal"]).arg(dir).spawn().map(|_| ())
    } else {
        Command::new("x-terminal-emulator").current_dir(dir).spawn().map(|_| ())
    }
}
