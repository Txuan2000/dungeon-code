//! Extension host processes (UI-free).
//!
//! One protocol for every extension kind: JSON-RPC 2.0, one message per line over stdio.
//! - Dungeon extensions (dng-code's official language) are built once with `dg build` (cached by
//!   source hash) and each runs as its own small native process.
//! - VS Code JavaScript extensions share ONE Node.js process (the machine's `node`) running
//!   `exthost_node.js`, which provides a `vscode` API shim; its messages carry an `ext` field.
//! Hosts start lazily, when an extension's `activationEvents` match.

use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// Something that can activate an extension.
#[derive(Debug, Clone, PartialEq)]
pub enum Trigger<'a> {
    Startup,
    Command(&'a str),
    Language(&'a str),
}

/// VS Code `activationEvents` semantics for the triggers dng-code produces.
/// Contributed commands also activate their extension (VS Code does this implicitly).
pub fn activation_matches(events: &[String], contributed: &[(String, String)], trigger: &Trigger) -> bool {
    events.iter().any(|e| match (e.as_str(), trigger) {
        ("*", _) | ("onStartupFinished", Trigger::Startup) => true,
        (e, Trigger::Command(c)) => e.strip_prefix("onCommand:") == Some(*c),
        (e, Trigger::Language(l)) => e.strip_prefix("onLanguage:") == Some(*l),
        _ => false,
    }) || matches!(trigger, Trigger::Command(c) if contributed.iter().any(|(id, _)| id == c))
}

/// Message from an extension process.
#[derive(Debug)]
pub enum Incoming {
    /// A JSON-RPC message; `ext` is the sender (from the message for the shared Node host).
    Message { ext: String, value: Value },
    /// A non-empty stderr line (logs, panics).
    Log { ext: String, line: String },
    /// The process ended.
    Exited { host: String },
}

/// A running extension host process.
pub struct Process {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    next_id: u64,
}

impl Process {
    /// Spawn `cmd`; stdout lines become `Incoming::Message` (sender = `ext` field, else `host`).
    pub fn spawn(mut cmd: Command, host: &str, tx: Sender<Incoming>) -> std::io::Result<Self> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashes
        }
        let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let stdin = Arc::new(Mutex::new(child.stdin.take().expect("piped stdin")));
        let (out_tx, out_host) = (tx.clone(), host.to_string());
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let Ok(value) = serde_json::from_str::<Value>(&line) else { continue };
                let ext = value.get("ext").and_then(Value::as_str).unwrap_or(&out_host).to_string();
                if out_tx.send(Incoming::Message { ext, value }).is_err() {
                    break;
                }
            }
            let _ = out_tx.send(Incoming::Exited { host: out_host });
        });
        let err_host = host.to_string();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() && tx.send(Incoming::Log { ext: err_host.clone(), line }).is_err() {
                    break;
                }
            }
        });
        Ok(Self { child, stdin, next_id: 1 })
    }

    /// Send a request (gets a fresh id) or, with `id: None`, a notification.
    pub fn send(&mut self, method: &str, params: Value, request: bool) -> std::io::Result<()> {
        let mut msg = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        if request {
            msg["id"] = json!(self.next_id);
            self.next_id += 1;
        }
        let mut line = serde_json::to_string(&msg).unwrap_or_default();
        line.push('\n');
        let mut stdin = self.stdin.lock().map_err(|_| std::io::Error::other("stdin poisoned"))?;
        stdin.write_all(line.as_bytes())?;
        stdin.flush()
    }

    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill();
    }
}

/// First match of `program` on PATH (plus well-known install spots), e.g. `node`, `dg`.
pub fn find_program(program: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) { format!("{program}.exe") } else { program.to_string() };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        dirs.push(PathBuf::from(&home).join(".cargo").join("bin"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join("dg").join("bin"));
    }
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.is_file())
}

/// This machine's `dg` target name (`dg targets`), e.g. "windows-x64", "linux-arm64".
pub fn host_target() -> Option<&'static str> {
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "linux" => "linux",
        "macos" => "macos",
        _ => return None,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return None,
    };
    Some(match (os, arch) {
        ("windows", "x64") => "windows-x64",
        ("windows", _) => "windows-arm64",
        ("linux", "x64") => "linux-x64",
        ("linux", _) => "linux-arm64",
        ("macos", "x64") => "macos-x64",
        _ => "macos-arm64",
    })
}

fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "dg" || e == "dng")
}

fn newest_source(dir: &Path) -> Option<std::time::SystemTime> {
    let mut newest = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let p = entry.path();
        let t = if p.is_dir() { newest_source(&p) } else if is_source(&p) { p.metadata().and_then(|m| m.modified()).ok() } else { None };
        newest = newest.max(t);
    }
    newest
}

/// The prebuilt binary for `target`, unless it is missing — or older than the sources while a
/// compiler is available (an extension being developed is rebuilt from source instead).
pub fn prebuilt_binary(binaries: &[(String, PathBuf)], target: &str, entry: &Path, can_build: bool) -> Option<PathBuf> {
    let bin = binaries.iter().find(|(t, _)| t == target).map(|(_, p)| p.clone()).filter(|p| p.is_file())?;
    if can_build {
        let built = bin.metadata().and_then(|m| m.modified()).ok()?;
        if entry.parent().and_then(newest_source).is_some_and(|t| t > built) {
            return None;
        }
    }
    Some(bin)
}

/// The Dungeon extension SDK, embedded so extensions build from anywhere.
pub const SDK_SOURCE: &str = include_str!("../../../extension-sdk/dngcode.dg");

/// Hash of every Dungeon file under `dir` (and the SDK), to key the build cache.
fn source_hash(dir: &Path, sdk: &str) -> u64 {
    fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, files);
            } else if is_source(&p) {
                files.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, &mut files);
    files.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    sdk.hash(&mut h);
    for f in files {
        f.file_name().hash(&mut h);
        std::fs::read(&f).unwrap_or_default().hash(&mut h);
    }
    h.finish()
}

/// Build a Dungeon extension (entry `entry`, e.g. `<ext>/src/main.dg`) into `cache_dir`, reusing
/// a cached build when sources are unchanged. The SDK (`dngcode.dg`) is written beside the entry
/// in a staging copy, so extensions just `import dngcode`.
pub fn build_dungeon(dg: &Path, ext_id: &str, entry: &Path, sdk: &str, cache_dir: &Path) -> Result<PathBuf, String> {
    let src_dir = entry.parent().ok_or("bad entry path")?;
    let hash = source_hash(src_dir, sdk);
    let safe_id: String = ext_id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    let exe = cache_dir.join(format!("{safe_id}-{hash:016x}{}", std::env::consts::EXE_SUFFIX));
    if exe.is_file() {
        return Ok(exe);
    }
    let staging = cache_dir.join(format!("{safe_id}-src"));
    let _ = std::fs::remove_dir_all(&staging);
    copy_dir(src_dir, &staging).map_err(|e| format!("copy sources: {e}"))?;
    std::fs::write(staging.join("dngcode.dg"), sdk).map_err(|e| format!("write SDK: {e}"))?;
    let entry_name = entry.file_name().ok_or("bad entry path")?;
    let mut cmd = Command::new(dg);
    cmd.arg("build").arg(entry_name).arg("-o").arg(&exe).current_dir(&staging);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().map_err(|e| format!("cannot run {}: {e}", dg.display()))?;
    if !out.status.success() || !exe.is_file() {
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        return Err(text.lines().take(20).collect::<Vec<_>>().join("\n"));
    }
    Ok(exe)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            if entry.file_name() != "build" {
                copy_dir(&entry.path(), &target)?;
            }
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Editor snapshot sent with events and commands.
pub fn editor_json(path: Option<&Path>, language_id: &str, text: &str) -> Value {
    match path {
        Some(p) => json!({ "path": p.to_string_lossy(), "languageId": language_id, "text": text }),
        None => json!({ "path": "", "languageId": "", "text": "" }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_events() {
        let ev = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let cmds = vec![("todo.scan".to_string(), "Scan".to_string())];
        assert!(activation_matches(&ev(&["onStartupFinished"]), &[], &Trigger::Startup));
        assert!(activation_matches(&ev(&["*"]), &[], &Trigger::Language("rust")));
        assert!(activation_matches(&ev(&["onLanguage:rust"]), &[], &Trigger::Language("rust")));
        assert!(!activation_matches(&ev(&["onLanguage:rust"]), &[], &Trigger::Language("python")));
        assert!(activation_matches(&ev(&["onCommand:a.b"]), &[], &Trigger::Command("a.b")));
        assert!(activation_matches(&[], &cmds, &Trigger::Command("todo.scan")));
        assert!(!activation_matches(&[], &cmds, &Trigger::Startup));
    }

    #[test]
    fn prebuilt_binary_selection() {
        let dir = std::env::temp_dir().join(format!("dng-prebuilt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let (entry, bin) = (dir.join("src/main.dg"), dir.join("bin/main.exe"));
        std::fs::write(&entry, "fn main():\n    print(1)\n").unwrap();
        let bins = vec![("windows-x64".to_string(), bin.clone())];
        // Missing binary -> None; wrong target -> None.
        assert!(prebuilt_binary(&bins, "windows-x64", &entry, false).is_none());
        std::fs::write(&bin, "x").unwrap();
        assert!(prebuilt_binary(&bins, "linux-x64", &entry, false).is_none());
        // Binary newer than sources -> used.
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options().write(true).open(&entry).unwrap().set_modified(old).unwrap();
        assert_eq!(prebuilt_binary(&bins, "windows-x64", &entry, true), Some(bin.clone()));
        // Source edited after the build: rebuild when a compiler exists, else still use the binary.
        std::fs::File::options().write(true).open(&bin).unwrap().set_modified(old - std::time::Duration::from_secs(60)).unwrap();
        assert!(prebuilt_binary(&bins, "windows-x64", &entry, true).is_none());
        assert_eq!(prebuilt_binary(&bins, "windows-x64", &entry, false), Some(bin));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn host_target_is_known_on_desktop() {
        if cfg!(any(windows, target_os = "linux", target_os = "macos")) {
            assert!(host_target().is_some());
        }
    }

    #[test]
    fn build_cache_key_changes_with_sources() {
        let dir = std::env::temp_dir().join(format!("dng-exthash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.dg"), "fn main():\n    print(1)\n").unwrap();
        let a = source_hash(&dir.join("src"), "sdk v1");
        assert_eq!(a, source_hash(&dir.join("src"), "sdk v1"));
        assert_ne!(a, source_hash(&dir.join("src"), "sdk v2"));
        std::fs::write(dir.join("src/main.dg"), "fn main():\n    print(3)\n").unwrap();
        assert_ne!(a, source_hash(&dir.join("src"), "sdk v1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn dg_and_dng_sources_both_count() {
        let dir = std::env::temp_dir().join(format!("dng-extkinds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let empty = source_hash(&dir, "sdk");
        for name in ["main.dg", "main.dng"] {
            std::fs::write(dir.join(name), "fn main():\n    print(1)\n").unwrap();
            assert_ne!(empty, source_hash(&dir, "sdk"));
            assert!(newest_source(&dir).is_some());
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sample_extension_builds_with_the_embedded_sdk() {
        let Some(dg) = find_program("dg") else { return };
        let cache = std::env::temp_dir().join(format!("dng-extbuild-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&cache);
        let entry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extension-sdk/sample/src/main.dg");
        let exe = build_dungeon(&dg, "sample", &entry, SDK_SOURCE, &cache).unwrap();
        assert!(exe.is_file());
        std::fs::remove_dir_all(&cache).unwrap();
    }

    #[test]
    fn process_roundtrip_routes_by_ext_field() {
        // A tiny "extension": Node prints one message tagged with its ext id.
        let Some(node) = find_program("node") else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let mut cmd = Command::new(node);
        cmd.args(["-e", "console.log(JSON.stringify({ext:'a.b',method:'output',params:{}}))"]);
        let _p = Process::spawn(cmd, "host", tx).unwrap();
        match rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap() {
            Incoming::Message { ext, value } => {
                assert_eq!(ext, "a.b");
                assert_eq!(value["method"], "output");
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
