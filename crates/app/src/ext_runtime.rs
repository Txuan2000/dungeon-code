//! Runs extensions: Dungeon extensions as small native processes (built and cached on first use),
//! VS Code JavaScript extensions in one shared Node.js host. Lazy: nothing starts until an
//! extension's activation event fires. Messages drive the status bar, notifications, Output,
//! the active editor, and the command palette.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;

use futures::StreamExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{WindowExt as _};
use gpui_kit::*;
use serde_json::{Value, json};

use dng_app::exthost::{self, Incoming, Process, Trigger};
use dng_app::files::language_for;
use dng_app::vscode_ext::{Extension, Source};

use crate::workspace::Workspace;

/// Status bar item contributed by an extension.
pub struct StatusItem {
    pub ext: String,
    pub id: String,
    pub text: String,
    pub tooltip: String,
    pub command: String,
}

#[derive(Default)]
pub struct ExtRuntime {
    tx: Option<std::sync::mpsc::Sender<Incoming>>,
    dungeon: HashMap<String, Process>,
    node: Option<Process>,
    active: HashSet<String>,
    /// Extensions being built/started, with messages to deliver once they are up.
    starting: HashMap<String, Vec<(String, Value, bool)>>,
    /// (command id, title, extension id): contributed and registered commands of enabled extensions.
    pub commands: Vec<(String, String, String)>,
    pub status: Vec<StatusItem>,
}

const ENABLED_KEY: &str = "extensions.enabled";
const DISABLED_KEY: &str = "extensions.disabled";

fn cache_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("dng-code").join("ext-cache")
}

impl Workspace {
    /// Start the message pump; call once from `Workspace::new`.
    pub fn init_ext_runtime(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = std::sync::mpsc::channel::<Incoming>();
        let (fwd_tx, mut fwd_rx) = futures::channel::mpsc::unbounded::<Incoming>();
        // Bridge the process reader threads (std mpsc) to the UI task.
        std::thread::spawn(move || {
            for msg in rx {
                if fwd_tx.unbounded_send(msg).is_err() {
                    break;
                }
            }
        });
        self.ext_rt.tx = Some(tx);
        cx.spawn_in(window, async move |this, cx| {
            while let Some(msg) = fwd_rx.next().await {
                if this.update_in(cx, |this, window, cx| this.on_ext_message(msg, window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Dungeon extensions shipped with dng-code run unless disabled; others (VS Code JS) only when enabled.
    pub fn ext_enabled(&self, e: &Extension) -> bool {
        if e.dungeon.is_none() && e.main.is_none() {
            return false;
        }
        if e.source == Source::DngCode {
            !self.settings.string_list(DISABLED_KEY).contains(&e.id)
        } else {
            self.settings.string_list(ENABLED_KEY).contains(&e.id)
        }
    }

    pub fn ext_is_running(&self, id: &str) -> bool {
        self.ext_rt.active.contains(id) || self.ext_rt.starting.contains_key(id)
    }

    pub fn set_ext_enabled(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let Some(e) = self.extensions.iter().find(|e| e.id == id).cloned() else { return };
        if e.source == Source::DngCode {
            self.settings.toggle_in_list(DISABLED_KEY, id, !on);
        } else {
            self.settings.toggle_in_list(ENABLED_KEY, id, on);
        }
        if !on {
            self.deactivate_ext(id);
        }
        self.refresh_ext_commands();
        if on {
            self.fire_trigger(Trigger::Startup, cx);
        }
        cx.notify();
    }

    /// Rebuild the command list from enabled extensions' `contributes.commands`.
    pub fn refresh_ext_commands(&mut self) {
        let registered: Vec<_> = self.ext_rt.commands.iter().filter(|c| self.ext_rt.active.contains(&c.2)).cloned().collect();
        let mut cmds: Vec<(String, String, String)> = Vec::new();
        for e in self.extensions.iter().filter(|e| self.ext_enabled(e)) {
            for (id, title) in &e.contributed_commands {
                cmds.push((id.clone(), title.clone(), e.id.clone()));
            }
        }
        for c in registered {
            if !cmds.iter().any(|x| x.0 == c.0) {
                cmds.push(c);
            }
        }
        self.ext_rt.commands = cmds;
    }

    /// Activate every enabled extension whose activation events match `trigger`.
    pub fn fire_trigger(&mut self, trigger: Trigger, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .extensions
            .iter()
            .filter(|e| self.ext_enabled(e) && !self.ext_is_running(&e.id) && exthost::activation_matches(&e.activation_events, &e.contributed_commands, &trigger))
            .map(|e| e.id.clone())
            .collect();
        for id in ids {
            self.activate_ext(&id, None, cx);
        }
    }

    fn editor_snapshot(&self, cx: &App) -> Value {
        match self.active_tab() {
            Some(t) => {
                let lang = self.langs.language_of(&t.title).map(str::to_string).unwrap_or_else(|| t.path.as_deref().map(language_for).unwrap_or("plaintext").to_string());
                exthost::editor_json(t.path.as_deref(), &lang, &t.editor.read(cx).value())
            }
            None => exthost::editor_json(None, "", ""),
        }
    }

    /// Send to an extension, activating it first if needed (the message waits until it is up).
    fn send_ext(&mut self, id: &str, method: &str, params: Value, request: bool, cx: &mut Context<Self>) {
        if self.ext_rt.active.contains(id) {
            self.deliver(id, method, params, request);
        } else {
            self.activate_ext(id, Some((method.to_string(), params, request)), cx);
        }
    }

    fn deliver(&mut self, id: &str, method: &str, mut params: Value, request: bool) {
        let is_node = self.extensions.iter().any(|e| e.id == id && e.dungeon.is_none());
        let result = if is_node {
            params["ext"] = json!(id);
            self.ext_rt.node.as_mut().map(|p| p.send(method, params, request))
        } else {
            self.ext_rt.dungeon.get_mut(id).map(|p| p.send(method, params, request))
        };
        if let Some(Err(e)) = result {
            self.output.error(format!("[{id}] gửi thông điệp lỗi: {e}"));
        }
    }

    pub fn activate_ext(&mut self, id: &str, then: Option<(String, Value, bool)>, cx: &mut Context<Self>) {
        if let Some(queue) = self.ext_rt.starting.get_mut(id) {
            queue.extend(then);
            return;
        }
        let Some(ext) = self.extensions.iter().find(|e| e.id == id).cloned() else { return };
        let Some(tx) = self.ext_rt.tx.clone() else { return };
        self.ext_rt.starting.insert(id.to_string(), then.into_iter().collect());
        let workspace = self.root.to_string_lossy().to_string();
        let editor = self.editor_snapshot(cx);

        if let Some(entry) = ext.dungeon.clone() {
            let dng = exthost::find_program("dng");
            // Prebuilt binary for this platform: no compiler needed (end users).
            let prebuilt = exthost::host_target().and_then(|t| exthost::prebuilt_binary(&ext.dungeon_binaries, t, &entry, dng.is_some()));
            if let Some(exe) = prebuilt {
                let mut cmd = Command::new(&exe);
                cmd.current_dir(&self.root);
                match Process::spawn(cmd, id, tx) {
                    Ok(mut p) => {
                        let _ = p.send("initialize", json!({ "workspace": workspace, "editor": editor }), true);
                        let _ = p.send("didChangeActive", json!({ "editor": editor }), false);
                        self.ext_rt.dungeon.insert(id.to_string(), p);
                        self.output.info(format!("[{id}] dùng bản dựng sẵn ({})", exthost::host_target().unwrap_or("?")));
                        self.finish_activation(id);
                    }
                    Err(e) => {
                        self.ext_rt.starting.remove(id);
                        self.output.error(format!("[{id}] không chạy được {}: {e}", exe.display()));
                    }
                }
                cx.notify();
                return;
            }
            // No prebuilt binary (or sources changed): build (cached) off the UI thread.
            let Some(dng) = dng else {
                self.ext_rt.starting.remove(id);
                self.output.error(format!("[{id}] cần trình biên dịch Dungeon `dng` (https://github.com/Txuan2000/dungeon-lang) trong PATH"));
                cx.notify();
                return;
            };
            let id_owned = id.to_string();
            self.output.info(format!("[{id}] đang build extension Dungeon từ mã nguồn..."));
            let build = cx.background_spawn(async move { exthost::build_dungeon(&dng, &id_owned, &entry, exthost::SDK_SOURCE, &cache_dir()) });
            let id_owned = id.to_string();
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let built = build.await;
                this.update(cx, |this, cx| {
                    match built.and_then(|exe| {
                        let mut cmd = Command::new(&exe);
                        cmd.current_dir(&this.root);
                        Process::spawn(cmd, &id_owned, tx).map_err(|e| e.to_string())
                    }) {
                        Ok(mut p) => {
                            let _ = p.send("initialize", json!({ "workspace": workspace, "editor": editor }), true);
                            let _ = p.send("didChangeActive", json!({ "editor": editor }), false);
                            this.ext_rt.dungeon.insert(id_owned.clone(), p);
                            this.finish_activation(&id_owned);
                        }
                        Err(e) => {
                            this.ext_rt.starting.remove(&id_owned);
                            this.output.error(format!("[{id_owned}] không khởi động được: {e}"));
                        }
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        } else if let Some(main) = ext.main.clone() {
            // VS Code JS: one shared Node host for all of them.
            if self.ext_rt.node.as_mut().is_none_or(|p| !p.is_running()) {
                let Some(node) = exthost::find_program("node") else {
                    self.ext_rt.starting.remove(id);
                    self.output.error(format!("[{id}] cần Node.js trong PATH để chạy extension JavaScript"));
                    cx.notify();
                    return;
                };
                let host_js = cache_dir().join("exthost_node.js");
                let _ = std::fs::create_dir_all(cache_dir());
                if let Err(e) = std::fs::write(&host_js, include_str!("exthost_node.js")) {
                    self.ext_rt.starting.remove(id);
                    self.output.error(format!("Không ghi được Node host: {e}"));
                    return;
                }
                let mut cmd = Command::new(node);
                cmd.arg(&host_js).current_dir(&self.root);
                match Process::spawn(cmd, "node-host", tx) {
                    Ok(p) => {
                        self.ext_rt.node = Some(p);
                        self.output.info("Đã khởi động Node.js extension host");
                    }
                    Err(e) => {
                        self.ext_rt.starting.remove(id);
                        self.output.error(format!("Không chạy được Node.js: {e}"));
                        return;
                    }
                }
            }
            let main = if main.extension().is_none() { main.with_extension("js") } else { main };
            let params = json!({ "ext": id, "main": main, "path": ext.dir, "workspace": workspace, "editor": editor });
            if let Some(p) = self.ext_rt.node.as_mut() {
                let _ = p.send("load", params, true);
            }
            self.finish_activation(id);
        }
    }

    fn finish_activation(&mut self, id: &str) {
        self.ext_rt.active.insert(id.to_string());
        self.output.info(format!("[{id}] đã kích hoạt"));
        for (method, params, request) in self.ext_rt.starting.remove(id).unwrap_or_default() {
            self.deliver(id, &method, params, request);
        }
    }

    pub fn deactivate_ext(&mut self, id: &str) {
        if self.ext_rt.active.remove(id) {
            self.deliver(id, "deactivate", json!({}), true);
        }
        let is_js = self.extensions.iter().find(|e| e.id == id).is_some_and(|e| e.main.is_some());
        self.ext_rt.dungeon.remove(id); // dropping kills the process if it didn't exit
        self.ext_rt.status.retain(|s| s.ext != id);

        if is_js {
            let any_js_active = self.ext_rt.active.iter().any(|active_id| {
                self.extensions.iter().any(|e| e.id == *active_id && e.main.is_some())
            });
            if !any_js_active {
                if let Some(mut node) = self.ext_rt.node.take() {
                    let _ = node.kill();
                    self.output.info("đã tắt Node host");
                }
            }
        }
    }

    /// Run an extension command (activating its extension on demand).
    pub fn run_ext_command(&mut self, command: &str, cx: &mut Context<Self>) -> bool {
        let Some(ext) = self.ext_rt.commands.iter().find(|c| c.0 == command).map(|c| c.2.clone()) else { return false };
        let params = json!({ "command": command, "args": [], "editor": self.editor_snapshot(cx) });
        self.send_ext(&ext, "executeCommand", params, true, cx);
        true
    }

    /// Tell running extensions about editor events; also fires `onLanguage:` activation.
    pub fn ext_editor_event(&mut self, method: &str, cx: &mut Context<Self>) {
        if self.extensions.is_empty() {
            return;
        }
        let editor = self.editor_snapshot(cx);
        if let Some(lang) = editor["languageId"].as_str().filter(|l| !l.is_empty()).map(str::to_string) {
            self.fire_trigger(Trigger::Language(&lang), cx);
        }
        let ids: Vec<String> = self.ext_rt.active.iter().cloned().collect();
        for id in ids {
            self.deliver(&id, method, json!({ "editor": editor.clone() }), false);
        }
    }

    fn ext_name(&self, id: &str) -> String {
        self.extensions.iter().find(|e| e.id == id).map(|e| e.display_name.clone()).unwrap_or_else(|| id.to_string())
    }

    fn on_ext_message(&mut self, msg: Incoming, window: &mut Window, cx: &mut Context<Self>) {
        match msg {
            Incoming::Log { ext, line } => self.output.info(format!("[{}] {line}", self.ext_name(&ext))),
            Incoming::Exited { host } => {
                if host == "node-host" {
                    self.ext_rt.node = None;
                    let node_exts: Vec<String> = self.ext_rt.active.iter().filter(|id| self.extensions.iter().any(|e| &e.id == *id && e.dungeon.is_none())).cloned().collect();
                    for id in node_exts {
                        self.ext_rt.active.remove(&id);
                        self.ext_rt.status.retain(|s| s.ext != id);
                    }
                } else {
                    self.ext_rt.active.remove(&host);
                    self.ext_rt.dungeon.remove(&host);
                    self.ext_rt.status.retain(|s| s.ext != host);
                }
                self.output.info(format!("[{host}] tiến trình extension đã dừng"));
            }
            Incoming::Message { ext, value } => {
                if let Some(err) = value.get("error") {
                    self.output.error(format!("[{}] {}", self.ext_name(&ext), err["message"].as_str().unwrap_or("lỗi")));
                }
                let p = &value["params"];
                let s = |k: &str| p[k].as_str().unwrap_or("").to_string();
                match value["method"].as_str().unwrap_or("") {
                    "registerCommand" => {
                        let id = s("command");
                        if !self.ext_rt.commands.iter().any(|c| c.0 == id) {
                            let title = s("title");
                            self.ext_rt.commands.push((id.clone(), if title.is_empty() { id } else { title }, ext));
                        }
                    }
                    "showMessage" => {
                        let text = format!("{}: {}", self.ext_name(&ext), s("message"));
                        let note = match p["level"].as_str() {
                            Some("error") => Notification::error(text),
                            Some("warning") => Notification::warning(text),
                            _ => Notification::info(text),
                        };
                        window.push_notification(note, cx);
                    }
                    "setStatusBar" => {
                        let id = s("id");
                        self.ext_rt.status.retain(|x| !(x.ext == ext && x.id == id));
                        self.ext_rt.status.push(StatusItem { ext, id, text: s("text"), tooltip: s("tooltip"), command: s("command") });
                    }
                    "clearStatusBar" => {
                        let id = s("id");
                        self.ext_rt.status.retain(|x| !(x.ext == ext && x.id == id));
                    }
                    "output" => self.output.info(format!("[{}] {}", self.ext_name(&ext), s("text"))),
                    "applyEdit" => {
                        if let Some(tab) = self.active_tab() {
                            let editor = tab.editor.clone();
                            if let Some(text) = p["replaceDocument"].as_str() {
                                let text = text.to_string();
                                editor.update(cx, |e, cx| e.set_value(text, window, cx));
                            } else if let Some(text) = p["insert"].as_str() {
                                let text = text.to_string();
                                editor.update(cx, |e, cx| e.replace(text, window, cx));
                            }
                        }
                    }
                    "openFile" => {
                        let line = p["line"].as_u64().unwrap_or(0) as usize;
                        self.open_at(PathBuf::from(s("path")), line.max(1), 1, window, cx);
                    }
                    _ => {}
                }
            }
        }
        cx.notify();
    }
}
