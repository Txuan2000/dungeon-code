//! GUI automation for the dng-code desktop app without touching the user's mouse, keyboard
//! or focus: the app runs off-screen, input is posted straight to its window (PostMessageW),
//! screenshots come from PrintWindow. Screenshots can be downscaled and compared against
//! baselines so agents often get a pass/fail text answer instead of reading an image.
//!
//! Coordinates given to `input` are in the pixel space of the last `shot` (its `scale` is
//! remembered in `.dng/gui/session.json`), so an agent can click what it sees.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::config::WorkspacePaths;

#[derive(Serialize, Deserialize, Default)]
struct Session {
    pid: u32,
    scale: f32,
}

fn gui_dir(paths: &WorkspacePaths) -> PathBuf {
    plain(&paths.dng_dir.join("gui"))
}

/// Drop Windows' `\\?\` verbatim prefix: shells and file viewers mis-handle it.
fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

fn load_session(paths: &WorkspacePaths) -> Result<Session> {
    let text = std::fs::read_to_string(gui_dir(paths).join("session.json"))
        .context("no GUI session: call dng_gui_start first")?;
    Ok(serde_json::from_str(&text)?)
}

fn save_session(paths: &WorkspacePaths, s: &Session) -> Result<()> {
    std::fs::create_dir_all(gui_dir(paths))?;
    std::fs::write(gui_dir(paths).join("session.json"), serde_json::to_string(s)?)?;
    Ok(())
}

/// Kill the app instance this tool started (never other processes).
pub fn stop(paths: &WorkspacePaths) -> Result<Value> {
    let Ok(s) = load_session(paths) else { return Ok(json!({ "stopped": false })) };
    let _ = std::process::Command::new("taskkill").args(["/PID", &s.pid.to_string(), "/F"]).output();
    let _ = std::fs::remove_file(gui_dir(paths).join("session.json"));
    std::thread::sleep(Duration::from_millis(400));
    Ok(json!({ "stopped": true, "pid": s.pid }))
}

/// Stops this process's std handles from leaking into children (see `platform`).
pub fn detach_std() {
    platform::stop_std_inheritance();
}

pub struct StartArgs<'a> {
    pub build: bool,
    pub workspace: Option<&'a str>,
    pub open: Option<&'a str>,
    pub script: Option<&'a str>,
    pub wait_ms: u64,
}

/// (Re)build and launch the app off-screen and unfocused; optionally open a folder/file and run
/// a `DNG_SCRIPT` (see `Workspace::run_script_step`).
pub fn start(paths: &WorkspacePaths, args: StartArgs) -> Result<Value> {
    stop(paths)?;
    if args.build {
        let out = std::process::Command::new("cargo")
            .args(["build", "-p", "dng-app"])
            .current_dir(&paths.root)
            .output()
            .context("failed to run cargo")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let errors: Vec<&str> = err.lines().filter(|l| l.starts_with("error") || l.trim_start().starts_with("-->")).take(30).collect();
            bail!("cargo build failed:\n{}", errors.join("\n"));
        }
    }
    platform::dpi_aware();
    let root = plain(&paths.root);
    let exe = root.join("target").join("debug").join(if cfg!(windows) { "dng-code.exe" } else { "dng-code" });
    let mut script = String::new();
    if let Some(ws) = args.workspace {
        let ws = root.join(ws);
        std::fs::create_dir_all(&ws)?;
        script.push_str(&format!("open:{};", ws.display()));
    }
    if let Some(s) = args.script {
        script.push_str(s);
    }
    let mut cmd = std::process::Command::new(&exe);
    cmd.current_dir(&root).env("DNG_OFFSCREEN", "1").env("DNG_SCRIPT", &script);
    match args.open {
        Some(open) => cmd.env("DNG_OPEN", root.join(open)),
        None => cmd.env_remove("DNG_OPEN"),
    };
    // Never inherit the hub's stdio: in MCP stdio mode that is the protocol channel, and the
    // caller would wait on the pipe for as long as the app lives. App output goes to a log file.
    std::fs::create_dir_all(gui_dir(paths))?;
    platform::stop_std_inheritance();
    let log = std::fs::File::create(gui_dir(paths).join("app.log"))?;
    cmd.stdin(std::process::Stdio::null()).stdout(log.try_clone()?).stderr(log);
    let child = cmd.spawn().with_context(|| format!("failed to start {}", exe.display()))?;
    let pid = child.id();
    save_session(paths, &Session { pid, scale: 1.0 })?;
    let hwnd = platform::wait_main_window(pid, Duration::from_secs(40))?;
    platform::move_offscreen(hwnd);
    std::thread::sleep(Duration::from_millis(args.wait_ms));
    let (w, h) = platform::window_size(hwnd);
    Ok(json!({ "pid": pid, "width": w, "height": h, "script": script }))
}

/// One input step. Coordinates are in the last screenshot's pixel space.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Click([f32; 2]),
    Rclick([f32; 2]),
    DoubleClick([f32; 2]),
    Move([f32; 2]),
    Drag([f32; 4]),
    Scroll([f32; 3]),
    Type(String),
    Key(String),
    Wait(u64),
}

pub fn input(paths: &WorkspacePaths, actions: Vec<Action>) -> Result<Value> {
    platform::dpi_aware();
    let s = load_session(paths)?;
    let hwnd = platform::main_window(s.pid).context("app window not found (did it exit?)")?;
    let to_client = |x: f32, y: f32| platform::shot_to_client(hwnd, x / s.scale, y / s.scale);
    let n = actions.len();
    for a in actions {
        match a {
            Action::Click([x, y]) => platform::click(hwnd, to_client(x, y), false, 1),
            Action::DoubleClick([x, y]) => platform::click(hwnd, to_client(x, y), false, 2),
            Action::Rclick([x, y]) => platform::click(hwnd, to_client(x, y), true, 1),
            Action::Move([x, y]) => platform::mouse_move(hwnd, to_client(x, y), false),
            Action::Drag([x1, y1, x2, y2]) => platform::drag(hwnd, to_client(x1, y1), to_client(x2, y2)),
            Action::Scroll([x, y, lines]) => platform::scroll(hwnd, to_client(x, y), lines),
            Action::Type(text) => platform::type_text(hwnd, &text),
            Action::Key(k) => platform::key(hwnd, &k)?,
            Action::Wait(ms) => std::thread::sleep(Duration::from_millis(ms)),
        }
    }
    Ok(json!({ "done": n, "dialogs_open": platform::dialogs(s.pid).len() }))
}

/// Screenshot, optionally cropped (`region` in full-resolution pixels) and downscaled.
fn capture(paths: &WorkspacePaths, scale: f32, region: Option<[u32; 4]>) -> Result<image::RgbaImage> {
    platform::dpi_aware();
    let s = load_session(paths)?;
    let hwnd = platform::main_window(s.pid).context("app window not found (did it exit?)")?;
    let mut img = platform::print_window(hwnd)?;
    if let Some([x, y, w, h]) = region {
        img = image::imageops::crop_imm(&img, x, y, w.min(img.width().saturating_sub(x)), h.min(img.height().saturating_sub(y))).to_image();
    }
    let scale = scale.clamp(0.1, 1.0);
    if scale < 1.0 {
        let (w, h) = ((img.width() as f32 * scale) as u32, (img.height() as f32 * scale) as u32);
        img = image::imageops::resize(&img, w.max(1), h.max(1), image::imageops::FilterType::Triangle);
    }
    // Later `input` coordinates are read in this screenshot's space (only for full-window shots).
    if region.is_none() {
        save_session(paths, &Session { pid: s.pid, scale })?;
    }
    Ok(img)
}

pub fn shot(paths: &WorkspacePaths, name: Option<&str>, scale: f32, region: Option<[u32; 4]>) -> Result<Value> {
    let img = capture(paths, scale, region)?;
    let dir = gui_dir(paths).join("shots");
    std::fs::create_dir_all(&dir)?;
    let name = name.map(str::to_string).unwrap_or_else(|| chrono::Local::now().format("%H%M%S").to_string());
    let path = dir.join(format!("{name}.png"));
    img.save(&path)?;
    Ok(json!({ "path": path, "width": img.width(), "height": img.height(), "scale": scale }))
}

/// Fraction (0..1) of pixels whose channels differ by more than `tolerance`, plus a diff image.
pub fn diff_images(a: &image::RgbaImage, b: &image::RgbaImage, tolerance: u8) -> (f64, image::RgbaImage) {
    let (w, h) = (a.width().min(b.width()), a.height().min(b.height()));
    let mut out = image::RgbaImage::new(w, h);
    let mut changed = 0u64;
    for y in 0..h {
        for x in 0..w {
            let (pa, pb) = (a.get_pixel(x, y), b.get_pixel(x, y));
            let differs = (0..3).any(|i| pa[i].abs_diff(pb[i]) > tolerance);
            if differs {
                changed += 1;
                out.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            } else {
                let g = ((pa[0] as u16 + pa[1] as u16 + pa[2] as u16) / 6) as u8;
                out.put_pixel(x, y, image::Rgba([g, g, g, 255]));
            }
        }
    }
    let size_penalty = (a.width() != b.width() || a.height() != b.height()) as u64 * (w as u64 * h as u64);
    ((changed + size_penalty) as f64 / (w as u64 * h as u64).max(1) as f64, out)
}

/// Compare a screenshot with `.dng/gui/baselines/<name>.png` (created on first run or `update`).
pub fn assert_baseline(paths: &WorkspacePaths, name: &str, update: bool, threshold_percent: f64, scale: f32, region: Option<[u32; 4]>) -> Result<Value> {
    let img = capture(paths, scale, region)?;
    let dir = gui_dir(paths).join("baselines");
    std::fs::create_dir_all(&dir)?;
    let base_path = dir.join(format!("{name}.png"));
    if update || !base_path.exists() {
        img.save(&base_path)?;
        return Ok(json!({ "pass": true, "baseline_written": base_path }));
    }
    let base = image::open(&base_path)?.to_rgba8();
    let (fraction, diff) = diff_images(&base, &img, 24);
    let percent = fraction * 100.0;
    let pass = percent <= threshold_percent;
    let mut result = json!({ "pass": pass, "diff_percent": (percent * 100.0).round() / 100.0, "threshold_percent": threshold_percent });
    if !pass {
        let diff_path = dir.join(format!("{name}.diff.png"));
        let actual_path = dir.join(format!("{name}.actual.png"));
        diff.save(&diff_path)?;
        img.save(&actual_path)?;
        result["diff_image"] = json!(diff_path);
        result["actual_image"] = json!(actual_path);
    }
    Ok(result)
}

/// Native dialogs (file pickers, message boxes) of the app: list, or move off-screen and cancel.
pub fn dialogs(paths: &WorkspacePaths, close: bool) -> Result<Value> {
    let s = load_session(paths)?;
    let found = platform::dialogs(s.pid);
    if close {
        for d in &found {
            platform::cancel_dialog(d.hwnd);
        }
    }
    Ok(json!({ "dialogs": found.iter().map(|d| json!({ "class": d.class, "title": d.title })).collect::<Vec<_>>(), "closed": close }))
}

pub struct DialogInfo {
    pub hwnd: isize,
    pub class: String,
    pub title: String,
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    const PW_RENDERFULLCONTENT: u32 = 2;

    /// Keep the hub's own stdio pipes out of the app: Windows children inherit every inheritable
    /// handle, which would hold the MCP pipe open for as long as the app runs.
    pub fn stop_std_inheritance() {
        use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
        use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
        for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            unsafe {
                let h = GetStdHandle(which);
                if !h.is_null() {
                    SetHandleInformation(h, HANDLE_FLAG_INHERIT, 0);
                }
            }
        }
    }

    /// Physical pixels everywhere (window rects, client coords, captures) on scaled displays.
    pub fn dpi_aware() {
        unsafe { SetProcessDPIAware() };
    }

    struct Win {
        hwnd: HWND,
        class: String,
        title: String,
        area: i64,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        let (pid, out) = unsafe { &mut *(lparam as *mut (u32, Vec<Win>)) };
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut owner) };
        if owner == *pid && unsafe { IsWindowVisible(hwnd) } != 0 {
            let mut buf = [0u16; 256];
            let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), 256) } as usize;
            let class = String::from_utf16_lossy(&buf[..n]);
            let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), 256) } as usize;
            let title = String::from_utf16_lossy(&buf[..n]);
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            unsafe { GetWindowRect(hwnd, &mut r) };
            out.push(Win { hwnd, class, title, area: (r.right - r.left) as i64 * (r.bottom - r.top) as i64 });
        }
        1
    }

    fn windows_of(pid: u32) -> Vec<Win> {
        let mut data: (u32, Vec<Win>) = (pid, Vec::new());
        unsafe { EnumWindows(Some(enum_cb), &mut data as *mut _ as LPARAM) };
        data.1
    }

    pub fn main_window(pid: u32) -> Option<HWND> {
        windows_of(pid).into_iter().filter(|w| w.class == "Zed::Window").max_by_key(|w| w.area).map(|w| w.hwnd)
    }

    pub fn wait_main_window(pid: u32, timeout: Duration) -> Result<HWND> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if let Some(h) = main_window(pid) {
                return Ok(h);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        bail!("app window did not appear within {timeout:?}")
    }

    pub fn move_offscreen(hwnd: HWND) {
        // SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE: the user's focus never changes.
        unsafe { SetWindowPos(hwnd, std::ptr::null_mut(), -10000, -10000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    pub fn window_size(hwnd: HWND) -> (i32, i32) {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetWindowRect(hwnd, &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    /// Screenshot pixel (window-rect space) -> client coordinates.
    pub fn shot_to_client(hwnd: HWND, x: f32, y: f32) -> (i32, i32) {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let mut origin = POINT { x: 0, y: 0 };
        unsafe {
            GetWindowRect(hwnd, &mut r);
            ClientToScreen(hwnd, &mut origin);
        }
        (x as i32 - (origin.x - r.left), y as i32 - (origin.y - r.top))
    }

    fn lparam((x, y): (i32, i32)) -> LPARAM {
        (((y as u32 & 0xFFFF) << 16) | (x as u32 & 0xFFFF)) as LPARAM
    }

    fn post(hwnd: HWND, msg: u32, w: usize, l: LPARAM) {
        unsafe { PostMessageW(hwnd, msg, w as WPARAM, l) };
    }

    const MK_LBUTTON: usize = 1;
    const MK_RBUTTON: usize = 2;

    pub fn mouse_move(hwnd: HWND, p: (i32, i32), held: bool) {
        post(hwnd, WM_MOUSEMOVE, if held { MK_LBUTTON } else { 0 }, lparam(p));
        std::thread::sleep(Duration::from_millis(60));
    }

    pub fn click(hwnd: HWND, p: (i32, i32), right: bool, count: u32) {
        mouse_move(hwnd, p, false);
        for i in 0..count {
            let (down, up, mk) = match (right, i) {
                (true, _) => (WM_RBUTTONDOWN, WM_RBUTTONUP, MK_RBUTTON),
                (false, 1) => (WM_LBUTTONDBLCLK, WM_LBUTTONUP, MK_LBUTTON),
                _ => (WM_LBUTTONDOWN, WM_LBUTTONUP, MK_LBUTTON),
            };
            post(hwnd, down, mk, lparam(p));
            std::thread::sleep(Duration::from_millis(40));
            post(hwnd, up, 0, lparam(p));
            std::thread::sleep(Duration::from_millis(60));
        }
        std::thread::sleep(Duration::from_millis(400));
    }

    pub fn drag(hwnd: HWND, a: (i32, i32), b: (i32, i32)) {
        mouse_move(hwnd, a, false);
        post(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, lparam(a));
        for i in 1..=12 {
            let p = (a.0 + (b.0 - a.0) * i / 12, a.1 + (b.1 - a.1) * i / 12);
            post(hwnd, WM_MOUSEMOVE, MK_LBUTTON, lparam(p));
            std::thread::sleep(Duration::from_millis(30));
        }
        post(hwnd, WM_LBUTTONUP, 0, lparam(b));
        std::thread::sleep(Duration::from_millis(400));
    }

    pub fn scroll(hwnd: HWND, p: (i32, i32), lines: f32) {
        // WM_MOUSEWHEEL takes screen coordinates; positive = up.
        let mut pt = POINT { x: p.0, y: p.1 };
        unsafe { ClientToScreen(hwnd, &mut pt) };
        let delta = (-lines * 120.0) as i16 as u16 as usize;
        post(hwnd, WM_MOUSEWHEEL, delta << 16, lparam((pt.x, pt.y)));
        std::thread::sleep(Duration::from_millis(300));
    }

    pub fn type_text(hwnd: HWND, text: &str) {
        for unit in text.encode_utf16() {
            post(hwnd, WM_CHAR, unit as usize, 1);
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(300));
    }

    pub fn key(hwnd: HWND, name: &str) -> Result<()> {
        let vk: usize = match name {
            "enter" => 0x0D,
            "escape" => 0x1B,
            "tab" => 0x09,
            "backspace" => 0x08,
            "delete" => 0x2E,
            "up" => 0x26,
            "down" => 0x28,
            "left" => 0x25,
            "right" => 0x27,
            "home" => 0x24,
            "end" => 0x23,
            "pageup" => 0x21,
            "pagedown" => 0x22,
            "space" => 0x20,
            k if k.len() == 2 && k.starts_with('f') => 0x70 + k[1..].parse::<usize>().unwrap_or(1) - 1,
            other => bail!("unsupported key '{other}' (modifier shortcuts can't be posted; use menus or the command palette)"),
        };
        post(hwnd, WM_KEYDOWN, vk, 1);
        std::thread::sleep(Duration::from_millis(30));
        post(hwnd, WM_KEYUP, vk, 0xC000_0001u32 as LPARAM);
        std::thread::sleep(Duration::from_millis(400));
        Ok(())
    }

    pub fn print_window(hwnd: HWND) -> Result<image::RgbaImage> {
        let (w, h) = window_size(hwnd);
        if w <= 0 || h <= 0 {
            bail!("window has no size");
        }
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp as *mut c_void);
            PrintWindow(hwnd, mem, PW_RENDERFULLCONTENT);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h; // top-down rows
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut buf = vec![0u8; (w * h * 4) as usize];
            GetDIBits(mem, bmp, 0, h as u32, buf.as_mut_ptr() as *mut c_void, &mut info, DIB_RGB_COLORS);
            SelectObject(mem, old);
            DeleteObject(bmp as *mut c_void);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            for px in buf.chunks_exact_mut(4) {
                px.swap(0, 2); // BGRA -> RGBA
                px[3] = 255;
            }
            image::RgbaImage::from_raw(w as u32, h as u32, buf).context("bad bitmap")
        }
    }

    pub fn dialogs(pid: u32) -> Vec<DialogInfo> {
        windows_of(pid)
            .into_iter()
            .filter(|w| w.class != "Zed::Window" && w.class != "PseudoConsoleWindow" && w.area > 0)
            .map(|w| DialogInfo { hwnd: w.hwnd as isize, class: w.class, title: w.title })
            .collect()
    }

    pub fn cancel_dialog(hwnd: isize) {
        let hwnd = hwnd as HWND;
        move_offscreen(hwnd);
        post(hwnd, WM_COMMAND, 2 /* IDCANCEL */, 0);
        post(hwnd, WM_CLOSE, 0, 0);
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    pub type HWND = ();
    pub fn dpi_aware() {}
    pub fn stop_std_inheritance() {}
    fn unsupported<T>() -> Result<T> {
        bail!("dng_gui_* tools currently support Windows only")
    }
    pub fn main_window(_: u32) -> Option<HWND> {
        None
    }
    pub fn wait_main_window(_: u32, _: Duration) -> Result<HWND> {
        unsupported()
    }
    pub fn move_offscreen(_: HWND) {}
    pub fn window_size(_: HWND) -> (i32, i32) {
        (0, 0)
    }
    pub fn shot_to_client(_: HWND, x: f32, y: f32) -> (i32, i32) {
        (x as i32, y as i32)
    }
    pub fn mouse_move(_: HWND, _: (i32, i32), _: bool) {}
    pub fn click(_: HWND, _: (i32, i32), _: bool, _: u32) {}
    pub fn drag(_: HWND, _: (i32, i32), _: (i32, i32)) {}
    pub fn scroll(_: HWND, _: (i32, i32), _: f32) {}
    pub fn type_text(_: HWND, _: &str) {}
    pub fn key(_: HWND, _: &str) -> Result<()> {
        unsupported()
    }
    pub fn print_window(_: HWND) -> Result<image::RgbaImage> {
        unsupported()
    }
    pub fn dialogs(_: u32) -> Vec<DialogInfo> {
        Vec::new()
    }
    pub fn cancel_dialog(_: isize) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_counts_changed_pixels() {
        let a = image::RgbaImage::from_pixel(10, 10, image::Rgba([10, 10, 10, 255]));
        let mut b = a.clone();
        assert_eq!(diff_images(&a, &b, 24).0, 0.0);
        for x in 0..10 {
            b.put_pixel(x, 0, image::Rgba([200, 10, 10, 255]));
        }
        b.put_pixel(0, 1, image::Rgba([20, 10, 10, 255])); // within tolerance
        assert!((diff_images(&a, &b, 24).0 - 0.10).abs() < 1e-9);
    }

    #[test]
    fn actions_parse_from_json() {
        let v: Vec<Action> = serde_json::from_value(json!([
            { "click": [10, 20] }, { "type": "xin chào" }, { "key": "enter" }, { "drag": [1, 2, 3, 4] }, { "wait": 100 }
        ]))
        .unwrap();
        assert_eq!(v.len(), 5);
        assert!(matches!(v[1], Action::Type(ref t) if t == "xin chào"));
    }

    #[allow(dead_code)]
    fn _paths_compile(_: &Path) {}
}
