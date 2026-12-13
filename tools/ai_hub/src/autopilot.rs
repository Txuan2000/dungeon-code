//! Autopilot: completes ROADMAP.md task by task with small/medium local models, unattended.
//!
//! Every task goes through: plan -> review plan -> code (code mode) -> checks (build/test) ->
//! review code -> fix, looping until approved or out of rounds; then commit + push. Each stage
//! is a FRESH model call built from files on disk (task text, outlines, excerpts, diff, errors),
//! so nothing accumulates and a 16K context is enough. All work happens in a git worktree on its
//! own branch (`.dng/autopilot/worktree`), never on the main branch or the user's checkout; when
//! no task is left a pull request is opened for the user to review.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::codemode;
use crate::config::WorkspacePaths;
use crate::llm::{self, ModelConfig};
use crate::plan;

/// `.ai/autopilot.json` (committed, no secrets). Every field is optional.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub roadmap: String,
    /// Branch the work starts from and the PR targets; empty = the remote's default branch.
    pub base: String,
    /// Work branch (never the base).
    pub branch: String,
    pub remote: String,
    pub worktree: String,
    /// CARGO_TARGET_DIR for the worktree (relative to the repo root).
    pub target_dir: String,
    pub coder: ModelConfig,
    /// Reviews (plan and code); point it at a bigger model if you have one.
    pub reviewer: ModelConfig,
    /// A stronger coder tried once on a task the coder could not finish (e.g. a medium model,
    /// local or cloud); null = mark the task blocked right away.
    pub escalate: Option<ModelConfig>,
    /// A CLI coding agent (Copilot CLI) that codes and reviews a task the API coders could not
    /// finish, or every task with `always`; null = never.
    pub agent: Option<AgentConfig>,
    /// Add a known lesson to lessons.md after its mistake shows up in this many tasks.
    pub lesson_threshold: u32,
    /// Run after every task besides the task's own `Kiểm tra` commands.
    pub checks: Vec<String>,
    pub max_plan_rounds: u32,
    pub max_fix_rounds: u32,
    pub check_timeout_secs: u64,
    pub push: bool,
    pub pull_request: bool,
    /// Started when the model server is down (stopped at the end); empty = never.
    pub start_server: String,
    /// Extra environment for checks. A value naming an existing path under the repo root is made
    /// absolute (tools kept in the main checkout, e.g. `.dng/tools/fxc/fxc.exe`).
    pub env: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            roadmap: "ROADMAP.md".into(),
            base: String::new(),
            branch: "autopilot/roadmap".into(),
            remote: "origin".into(),
            worktree: ".dng/autopilot/worktree".into(),
            target_dir: "target/autopilot".into(),
            coder: ModelConfig::default(),
            reviewer: ModelConfig::default(),
            escalate: None,
            agent: None,
            lesson_threshold: 2,
            checks: vec!["cargo check --workspace --all-targets".into()],
            max_plan_rounds: 2,
            max_fix_rounds: 6,
            check_timeout_secs: 3600,
            push: true,
            pull_request: true,
            start_server: "agent serve".into(),
            env: BTreeMap::new(),
        }
    }
}

/// A non-interactive CLI agent that reads the prompt on stdin (Copilot CLI: `copilot -s --model ..`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentConfig {
    pub command: String,
    /// e.g. `dng-ai-gateway/coding` (a provider model from ~/.copilot/providers.json).
    pub model: String,
    /// Code -> checks -> review rounds before the task is marked blocked.
    pub rounds: u32,
    pub timeout_secs: u64,
    /// Give every task to the agent, skipping the API coder.
    pub always: bool,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self { command: "copilot".into(), model: "dng-ai-gateway/coding".into(), rounds: 3, timeout_secs: 1800, always: false }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    pub only: Option<String>,
    pub max_tasks: Option<usize>,
    pub retry_blocked: bool,
    pub no_push: bool,
    pub no_pr: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TaskRecord {
    /// "done" | "blocked"
    pub status: String,
    pub commit: Option<String>,
    pub reason: String,
    pub rounds: u32,
    pub finished_at: String,
    #[serde(default)]
    pub metrics: Metrics,
    /// Model that finished (or last tried) the task.
    #[serde(default)]
    pub model: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    pub branch: String,
    pub base: String,
    pub current: Option<String>,
    pub tasks: BTreeMap<String, TaskRecord>,
    /// Distinct warnings of the branch before the first task (`message @ file`).
    #[serde(default)]
    pub baseline_warning_keys: Option<std::collections::BTreeSet<String>>,
    pub pr_url: Option<String>,
    /// Failure signature -> number of tasks it appeared in (auto-lessons).
    #[serde(default)]
    pub signature_counts: BTreeMap<String, u32>,
}

fn dir(paths: &WorkspacePaths) -> PathBuf {
    paths.dng_dir.join("autopilot")
}

pub fn load_config(paths: &WorkspacePaths) -> Result<Config> {
    let p = paths.root.join(".ai").join("autopilot.json");
    if !p.exists() {
        return Ok(Config::default());
    }
    serde_json::from_str(&fs::read_to_string(&p)?).with_context(|| format!("parse {}", p.display()))
}

fn load_state(paths: &WorkspacePaths) -> State {
    fs::read_to_string(dir(paths).join("state.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_state(paths: &WorkspacePaths, st: &State) -> Result<()> {
    fs::create_dir_all(dir(paths))?;
    fs::write(dir(paths).join("state.json"), serde_json::to_string_pretty(st)?)?;
    Ok(())
}

fn log(msg: impl AsRef<str>) {
    println!("[{}] {}", chrono::Local::now().format("%m-%d %H:%M:%S"), msg.as_ref());
}

// ---------------------------------------------------------------------------------------------
// git / processes

fn git(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").args(args).current_dir(cwd).stdin(Stdio::null()).output().context("run git")?;
    if !out.status.success() {
        bail!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Runs a check command (split on spaces; through the shell if it has shell syntax) with a
/// timeout. Returns (success, combined output).
fn run_check(cwd: &Path, cmd: &str, target_dir: &Path, env: &[(String, String)], timeout: Duration) -> (bool, String) {
    let shell = cmd.contains("&&") || cmd.contains('|') || cmd.contains('>');
    let mut c = if shell {
        let mut c = if cfg!(windows) { Command::new("cmd") } else { Command::new("sh") };
        c.args(if cfg!(windows) { ["/C", cmd] } else { ["-c", cmd] });
        c
    } else {
        let mut parts = cmd.split_whitespace();
        let mut c = Command::new(parts.next().unwrap_or("true"));
        c.args(parts);
        c
    };
    c.current_dir(plain(cwd)).env("CARGO_TARGET_DIR", plain(target_dir)).env("CARGO_TERM_COLOR", "never").stdin(Stdio::null());
    c.envs(env.iter().map(|(k, v)| (k, v)));
    let path = std::env::temp_dir().join(format!("autopilot-{}-{}.log", std::process::id(), uuid::Uuid::new_v4().simple()));
    let Ok(file) = fs::File::create(&path) else { return (false, "cannot create log file".into()) };
    let Ok(err) = file.try_clone() else { return (false, "cannot create log file".into()) };
    let mut child = match c.stdout(file).stderr(err).spawn() {
        Ok(ch) => ch,
        Err(e) => return (false, format!("cannot run `{cmd}`: {e}")),
    };
    let started = Instant::now();
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if started.elapsed() > timeout => {
                kill_tree(child.id());
                let _ = child.wait();
                break false;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(300)),
            Err(_) => break false,
        }
    };
    let mut out = String::new();
    if let Ok(mut f) = fs::File::open(&path) {
        let mut buf = Vec::new();
        let _ = f.read_to_end(&mut buf);
        out = String::from_utf8_lossy(&buf).into_owned();
    }
    let _ = fs::remove_file(&path);
    if started.elapsed() > timeout {
        out.push_str(&format!("\n(timed out after {}s)", timeout.as_secs()));
    }
    (ok, out)
}

/// `\\?\D:\x` -> `D:\x`: MinGW's linker and many tools reject Windows verbatim paths.
fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

fn kill_tree(pid: u32) {
    if cfg!(windows) {
        let _ = Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).output();
    } else {
        let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).output();
    }
}

fn pid_alive(pid: u32) -> bool {
    if cfg!(windows) {
        Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string()))
            .unwrap_or(false)
    } else {
        Path::new(&format!("/proc/{pid}")).exists()
    }
}

// ---------------------------------------------------------------------------------------------
// output digests

/// The useful part of build/test output for a model: error and warning blocks, panics, test
/// failures; capped at `cap` characters.
pub fn failure_digest(output: &str, cap: usize) -> String {
    let lines: Vec<&str> = output.lines().collect();
    // (is_warning, block)
    let mut blocks: Vec<(bool, String)> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim_start();
        let is_error = (t.starts_with("error") && !t.starts_with("error: could not compile") && !t.starts_with("error: test failed"))
            || t.starts_with("---- ")
            || t.contains("panicked at");
        let is_warning = t.starts_with("warning:") && !t.contains(" generated ") && !t.starts_with("warning: build failed") && !is_manifest_warning(t);
        if is_error || is_warning {
            let mut block = String::new();
            let mut n = 0;
            while i < lines.len() && n < 25 {
                if n > 0 && (lines[i].trim().is_empty() || lines[i].starts_with("error") || lines[i].starts_with("warning:")) {
                    break;
                }
                // rustc's long "other types implement" lists and std-library notes only distract.
                let tl = lines[i].trim_start();
                if n > 0 && (tl.starts_with("= help: the following other types") || tl.starts_with("note: required by a bound")) {
                    while i < lines.len() && !lines[i].trim().is_empty() && !lines[i].starts_with("error") {
                        i += 1;
                    }
                    break;
                }
                block.push_str(lines[i]);
                block.push('\n');
                i += 1;
                n += 1;
            }
            if !blocks.iter().any(|(_, b)| *b == block) {
                blocks.push((is_warning && !is_error, block));
            }
            continue;
        }
        i += 1;
    }
    // Errors first and alone: warnings next to a failing build only distract a small model.
    let has_errors = blocks.iter().any(|(w, _)| !w);
    let mut out = String::new();
    for (_, block) in blocks.iter().filter(|(w, _)| !has_errors || !w) {
        if out.len() + block.len() > cap {
            out.push_str("(more errors omitted)\n");
            return out;
        }
        out.push_str(block);
        out.push('\n');
    }
    if out.is_empty() {
        let tail: Vec<&str> = lines.iter().rev().take(40).rev().copied().collect();
        out = tail.join("\n");
        if out.len() > cap {
            let mut start = out.len() - cap;
            while !out.is_char_boundary(start) {
                start += 1;
            }
            out = out[start..].to_string();
        }
    }
    out
}

/// Manifest-level warnings (Cargo.toml housekeeping) are never the task's business.
fn is_manifest_warning(line: &str) -> bool {
    line.contains("unused workspace dependency") || line.contains("unused dependency") || line.contains("unused manifest key")
}

/// Distinct code warnings as `message @ file` (line numbers dropped: edits shift them). Every
/// check command re-prints the same warnings, so a set, not a count, is compared to the baseline.
pub fn warning_keys(output: &str) -> std::collections::BTreeSet<String> {
    let lines: Vec<&str> = output.lines().collect();
    let mut keys = std::collections::BTreeSet::new();
    for (i, l) in lines.iter().enumerate() {
        if !l.starts_with("warning:") || l.contains(" generated ") || l.starts_with("warning: build failed") || is_manifest_warning(l) {
            continue;
        }
        let file = lines[i + 1..]
            .iter()
            .take(3)
            .find_map(|n| n.trim_start().strip_prefix("--> "))
            .map(|loc| loc.split(':').next().unwrap_or(loc).replace('\\', "/"))
            .unwrap_or_default();
        keys.insert(format!("{} @ {file}", l.trim()));
    }
    keys
}

/// The output blocks of the given warnings, for the coder.
fn warning_blocks(output: &str, keys: &std::collections::BTreeSet<String>, cap: usize) -> String {
    let mut out = String::new();
    let lines: Vec<&str> = output.lines().collect();
    let mut shown = std::collections::BTreeSet::new();
    for (i, l) in lines.iter().enumerate() {
        let Some(key) = keys.iter().find(|k| k.starts_with(l.trim()) && l.starts_with("warning:")) else { continue };
        if !shown.insert(key.clone()) {
            continue;
        }
        let block: Vec<&str> = lines[i..].iter().take(12).take_while(|x| !x.trim().is_empty()).copied().collect();
        if out.len() > cap {
            break;
        }
        out.push_str(&block.join("\n"));
        out.push_str("\n\n");
    }
    out
}

/// A `cargo test` command that names a test filter but ran no test proves nothing.
pub fn ran_no_tests(cmd: &str, output: &str) -> bool {
    let toks: Vec<&str> = cmd.split_whitespace().collect();
    let Some(pos) = toks.iter().position(|t| *t == "test") else { return false };
    if toks.first() != Some(&"cargo") {
        return false;
    }
    let mut filter = false;
    let mut skip = false;
    for t in &toks[pos + 1..] {
        if skip {
            skip = false;
            continue;
        }
        if *t == "--" {
            break;
        }
        if matches!(*t, "-p" | "--package" | "--features" | "-F" | "--test" | "--bin" | "--manifest-path" | "--target-dir") {
            skip = true;
        } else if !t.starts_with('-') {
            filter = true;
        }
    }
    let total: usize = output
        .lines()
        .filter_map(|l| l.trim().strip_prefix("running ").and_then(|r| r.split_whitespace().next()).and_then(|n| n.parse::<usize>().ok()))
        .sum();
    filter && total == 0
}

/// `path:line` locations from compiler output (`--> crates/x/src/a.rs:12:5`, `at src/a.rs:3:9`).
pub fn error_locations(output: &str) -> Vec<(String, usize)> {
    let re = Regex::new(r"(?:-->|panicked at|at)\s+([\w./\\-]+\.\w+):(\d+)").expect("regex");
    let mut seen = Vec::new();
    for c in re.captures_iter(output) {
        let p = c[1].replace('\\', "/");
        let n: usize = c[2].parse().unwrap_or(1);
        if !p.starts_with('/') && !p.contains(".cargo/") && !p.contains("rustc/") && !seen.contains(&(p.clone(), n)) {
            seen.push((p, n));
        }
    }
    seen.truncate(6);
    seen
}

/// Line ranges changed in the working tree, from `git diff -U0` hunk headers (new-file side).
pub fn changed_ranges(diff_u0: &str) -> Vec<(String, usize, usize)> {
    let hunk = Regex::new(r"^@@ -\d+(?:,\d+)? \+(\d+)(?:,(\d+))? @@").expect("regex");
    let mut file = String::new();
    let mut out = Vec::new();
    for l in diff_u0.lines() {
        if let Some(p) = l.strip_prefix("+++ b/") {
            file = p.to_string();
        } else if l.starts_with("+++ /dev/null") {
            file.clear();
        } else if let Some(c) = hunk.captures(l) {
            let start: usize = c[1].parse().unwrap_or(1);
            let len: usize = c.get(2).map(|m| m.as_str().parse().unwrap_or(1)).unwrap_or(1);
            if !file.is_empty() {
                out.push((file.clone(), start, start + len.max(1) - 1));
            }
        }
    }
    out
}

/// Merges per-file ranges (with `pad` lines of context) and renders numbered excerpts.
fn excerpts(wt: &WorkspacePaths, ranges: &[(String, usize, usize)], pad: usize, budget: usize) -> String {
    let mut by_file: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
    for (f, a, b) in ranges {
        by_file.entry(f.as_str()).or_default().push((a.saturating_sub(pad).max(1), b + pad));
    }
    let mut out = String::new();
    for (f, mut rs) in by_file {
        rs.sort();
        let mut merged: Vec<(usize, usize)> = Vec::new();
        for r in rs {
            match merged.last_mut() {
                Some(last) if r.0 <= last.1 + 3 => last.1 = last.1.max(r.1),
                _ => merged.push(r),
            }
        }
        for (a, b) in merged {
            let Ok(s) = crate::tools::read_slice(wt, f, a, b.min(a + 220)) else { continue };
            let block = format!("### {f} lines {}-{} (of {})\n{}\n", s.start_line, s.end_line, s.total_lines, s.content.trim_end());
            if out.len() + block.len() > budget {
                out.push_str(&format!("### {f} lines {a}-{b}: omitted (budget); ask with repo.read if needed\n"));
                continue;
            }
            out.push_str(&block);
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// roadmap

#[derive(Debug, Clone)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub phase: String,
    /// The task's full markdown, as written in the roadmap.
    pub spec: String,
    pub scope: Vec<String>,
    pub checks: Vec<String>,
    pub done: bool,
}

pub fn load_tasks(roadmap_path: &Path) -> Result<Vec<Task>> {
    let raw = fs::read_to_string(roadmap_path).with_context(|| format!("read {}", roadmap_path.display()))?;
    let lines: Vec<&str> = raw.lines().collect();
    let parsed = plan::parse_plan_markdown(&raw, &plan::PlanStateFile::default())?;
    let tick = Regex::new(r"`([^`]+)`").expect("regex");
    Ok(parsed
        .into_iter()
        .map(|t| {
            let body = lines[t.start_line.saturating_sub(1)..t.end_line.min(lines.len())].join("\n");
            let field = |name: &str| {
                body.lines()
                    .find_map(|l| l.trim().strip_prefix(&format!("- **{name}**:")).map(str::to_string))
                    .unwrap_or_default()
            };
            let scope = tick.captures_iter(&field("Phạm vi")).map(|c| c[1].to_string()).collect();
            let checks = tick.captures_iter(&field("Kiểm tra")).map(|c| c[1].to_string()).collect();
            let done = t.status == plan::TaskStatus::Done;
            Task { id: t.id, title: t.title, phase: t.phase, spec: body.trim_end().to_string(), scope, checks, done }
        })
        .collect())
}

// ---------------------------------------------------------------------------------------------
// prompts

/// Shared system prompt: identical for every call of a task (and across tasks until notes or
/// lessons change), so llama.cpp reuses its KV cache for this prefix instead of re-reading it.
const COMMON: &str = r#"You are one step of an automated pipeline that builds dng-code, a desktop code editor in Rust (GPUI UI toolkit). Each message gives ONE small task and says which STEP you do: PLAN, PLAN REVIEW, CODE or CODE REVIEW. You cannot browse files or run commands; code you see is current. Code lines look like `120: code`; the number and ": " are NOT part of the code.

CODE MODE (how code is read and changed): ONE ```dng block of calls.
```dng
repo.read("crates/app/src/a.rs", 120, 200)
edit.replace("crates/app/src/a.rs", r"""    let x = 1;""", r"""    let x = 2;""")
edit.insert_after("crates/app/src/a.rs", r"""    fn helper(&self) -> u32 {""", r"""        // new first line of helper""")
edit.create("crates/app/src/new_mod.rs", r"""//! What this module does.
pub fn f() {}
""")
```
- repo.read(path, start, end) / repo.search(text) / repo.symbols(path): read code (at most 150 lines per read)
- edit.replace(path, old_text, new_text): old_text must occur exactly once
- edit.insert_after(path, anchor, text) / edit.insert_before(path, anchor, text): new lines after the line where anchor ends / before the line where it starts
- edit.delete(path, old_text), edit.create(path, text), edit.append(path, text) (end of file: after `mod tests` in Rust, rarely right)
Raw strings r"""...""" hold code unescaped; one newline right after the opening quotes is ignored. Copy old_text and anchors exactly from the code shown WITHOUT the "N: " prefix, same indentation, 1 to 3 whole lines. If one edit fails, nothing is written and the error comes back.
Rust: 4-space indent, no unwrap() on user input or files, `///` doc comment on new pub items, keep imports used.
"#;

const PLANNER: &str = r#"STEP: PLAN. Write a short, concrete plan, then ask for the code the coder must see. Answer in exactly this shape:
PLAN:
1. <file>: <exact change: which function/struct/test, what to add or change>
2. ...
TEST: <how the task's checks prove it; the unit test you add, if any>
```dng
repo.read("<file>", <start>, <end>)
```
Smallest change that meets EVERY requirement; stay in the task's scope; reuse existing functions; no new dependencies unless the task says so. Up to 8 read calls."#;

const PLAN_REVIEWER: &str = r#"STEP: PLAN REVIEW. Reply exactly:
VERDICT: APPROVE
or
VERDICT: REVISE
- <issue, one line>
REVISE only if the plan misses a requirement, is wrong, edits files with no reason, or is too vague to code. Never for style or wording. At most 5 issues."#;

const CODER: &str = r#"STEP: CODE. Answer with ONE ```dng block of edit calls implementing the approved plan (reads alone only if code you must change is missing: you get it next round). Add the unit tests the task asks for."#;

const CODE_REVIEWER: &str = r#"STEP: CODE REVIEW of the git diff below. Build and tests already pass. Reply exactly:
VERDICT: APPROVE
or
VERDICT: REVISE
- <file>: <what must change, one line>
REVISE only for: a requirement not met, a real bug, possible panic or data loss, changes unrelated to the task, leftover debug code. Never for style, naming or missing comments. At most 5 issues."#;

/// Known failure signatures -> the lesson the models should get once it repeats.
const KNOWN_LESSONS: &[(&str, &str)] = &[
    ("text not found", "Copy old_text/anchors character for character from the shown code (without the `N: ` prefix); prefer one or two short whole lines."),
    ("matches ", "An anchor that matches several times is rejected: include a neighbouring unique line (e.g. the fn signature)."),
    ("already exists", "edit.create only makes NEW files; change existing files with edit.replace / edit.insert_after."),
    ("E0425", "error[E0425] (cannot find value/function): add the missing `use` or define the item before using it."),
    ("E0433", "error[E0433] (failed to resolve path): lib modules are `crate::x` inside the lib and `dng_app::x` from the bin; new modules need `pub mod x;` in lib.rs."),
    ("E0308", "error[E0308] (mismatched types): check the exact types in the shown signatures; convert with `.to_string()`, `as usize`, `Some(..)` explicitly."),
    ("E0599", "error[E0599] (no method): only call methods that appear in the shown code or the project notes; do not guess APIs."),
    ("unused", "Remove unused imports/variables you added; new warnings fail the task."),
    ("ran 0 tests", "A new lib module needs `pub mod name;` in crates/app/src/lib.rs, otherwise its tests never run."),
];

fn read_optional(paths: &[&Path], rel: &str) -> String {
    paths.iter().find_map(|p| fs::read_to_string(p.join(rel)).ok()).unwrap_or_default()
}

fn cut(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n... (cut: {} more characters)\n", &s[..end], s.len() - end)
}

/// (approved, issues text). A reply without a verdict counts as approval: the checks are the
/// hard gate and a noisy small reviewer must not loop forever.
pub fn verdict(reply: &str) -> (bool, String) {
    let text = match reply.rfind("</think>") {
        Some(i) => &reply[i + 8..],
        None => reply,
    };
    let upper = text.to_uppercase();
    let revise = upper.find("VERDICT: REVISE").or_else(|| upper.find("VERDICT:REVISE"));
    let approve = upper.find("VERDICT: APPROVE").or_else(|| upper.find("VERDICT:APPROVE"));
    match (revise, approve) {
        (Some(r), a) if a.is_none_or(|a| r < a) => {
            let issues: String = text[r..].lines().skip(1).filter(|l| l.trim_start().starts_with('-')).take(5).map(|l| format!("{}\n", l.trim())).collect();
            (false, if issues.is_empty() { cut(text[r..].trim(), 1200) } else { issues })
        }
        _ => (true, String::new()),
    }
}

// ---------------------------------------------------------------------------------------------
// the run

/// Per-task metrics, kept in the state file and shown in status / the PR.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Metrics {
    pub calls: u32,
    pub cache_hits: u32,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub model_secs: f64,
    pub check_secs: f64,
}

struct Ctx<'a> {
    cfg: &'a Config,
    root: &'a WorkspacePaths,
    wt: WorkspacePaths,
    target_dir: PathBuf,
    log_dir: PathBuf,
    seq: u32,
    /// COMMON + project notes + lessons: the cached system prefix.
    system: String,
    /// The current task's text; every user message starts with it (second cached prefix).
    header: String,
    /// Related knowledge for the current task.
    knowledge: String,
    db: Option<crate::db::HubDb>,
    /// Response-cache keys already used in this run: a second identical prompt means the model is
    /// stuck, so it is asked again instead of replaying the same answer.
    used_keys: std::collections::HashSet<String>,
    use_cache: bool,
    m: Metrics,
    /// Failure signatures seen in this task (for auto-lessons).
    signatures: Vec<String>,
    /// Model server this run started (stopped at the end).
    server: Option<std::process::Child>,
}

impl Ctx<'_> {
    /// One fresh model call: system = shared prefix, user = task header + step + `body`.
    fn ask(&mut self, model: &ModelConfig, stage: &str, step: &str, body: &str) -> Result<String> {
        self.seq += 1;
        let name = format!("{:02}-{stage}", self.seq);
        let system = self.system.clone();
        let head = format!("{}\n\n{step}\n\n", self.header);
        let budget = model.prompt_chars().saturating_sub(system.len() + head.len());
        let mut user = format!("{head}{}", cut(body, budget));
        let _ = fs::write(self.log_dir.join(format!("{name}.prompt.md")), format!("{system}\n\n=====\n\n{user}"));
        let ns = format!("autopilot:{stage}");
        let model_id = format!("{}@{}", model.model, model.server);
        let (key, _, _) = crate::db::HubDb::compute_cache_key(&ns, &model_id, &system, &user);
        if self.use_cache && !self.used_keys.contains(&key) {
            if let Some(hit) = self.db.as_ref().and_then(|db| db.cache_get_by_key(&self.root.root, &key).ok().flatten()) {
                if let Some(text) = serde_json::from_str::<serde_json::Value>(&hit.response_json).ok().and_then(|v| v["text"].as_str().map(str::to_string)) {
                    self.used_keys.insert(key);
                    self.m.calls += 1;
                    self.m.cache_hits += 1;
                    let _ = fs::write(self.log_dir.join(format!("{name}.reply.md")), &text);
                    log(format!("  {stage}: cached reply"));
                    return Ok(text);
                }
            }
        }
        self.used_keys.insert(key);
        let started = Instant::now();
        let mut attempt = 0;
        let reply = loop {
            attempt += 1;
            match llm::chat(model, &system, &user) {
                Ok(r) => break r,
                Err(e) if attempt < 6 => {
                    let msg = format!("{e:#}");
                    log(format!("  {stage}: model error ({msg}); retrying"));
                    if msg.contains("context") || msg.contains("exceed") {
                        user = cut(&user, user.len() * 3 / 4);
                    }
                    // The server may have stopped (e.g. it belonged to an agent console that closed).
                    if !llm::health(model) {
                        if let Some(child) = ensure_model(self.cfg)? {
                            self.server = Some(child);
                        }
                    }
                    std::thread::sleep(Duration::from_secs((5u64 << (attempt - 1)).min(40)));
                }
                Err(e) => return Err(e),
            }
        };
        let secs = started.elapsed().as_secs_f64();
        self.m.calls += 1;
        self.m.prompt_tokens += reply.prompt_tokens;
        self.m.completion_tokens += reply.completion_tokens;
        self.m.model_secs += secs;
        if let Some(db) = &self.db {
            let _ = db.cache_put(&self.root.root, &ns, &model_id, &system, &user, &serde_json::json!({ "text": reply.text }).to_string(), reply.prompt_tokens as i64, Some(14 * 24 * 3600), &[]);
        }
        let _ = fs::write(self.log_dir.join(format!("{name}.reply.md")), &reply.text);
        log(format!("  {stage}: {} in / {} out tokens, {secs:.0}s{}", reply.prompt_tokens, reply.completion_tokens, if reply.model.is_empty() { String::new() } else { format!(" [{}]", reply.model) }));
        Ok(reply.text)
    }

    fn checks(&mut self, task: &Task) -> (bool, String, std::collections::BTreeSet<String>) {
        let started = Instant::now();
        let mut cmds: Vec<String> = task.checks.clone();
        for c in &self.cfg.checks {
            if !cmds.contains(c) {
                cmds.push(c.clone());
            }
        }
        let env = self.check_env();
        let mut all = String::new();
        let mut ok = true;
        for c in &cmds {
            let (mut pass, mut out) = run_check(&self.wt.root, c, &self.target_dir, &env, Duration::from_secs(self.cfg.check_timeout_secs));
            if pass && ran_no_tests(c, &out) {
                pass = false;
                out.push_str("\nerror: this test command ran 0 tests: the filter matched nothing. Is the module declared (`pub mod name;` in crates/app/src/lib.rs) and are the tests inside `#[cfg(test)] mod tests` with `#[test]` functions?\n");
            }
            log(format!("  check `{c}`: {}", if pass { "ok" } else { "FAILED" }));
            let _ = writeln!(all, "$ {c}\n{out}");
            if !pass {
                ok = false;
                break; // later checks would only repeat the same errors
            }
        }
        self.m.check_secs += started.elapsed().as_secs_f64();
        let warnings = warning_keys(&all);
        (ok, all, warnings)
    }

    /// `cfg.env` with values naming a path in the main checkout made absolute.
    fn check_env(&self) -> Vec<(String, String)> {
        self.cfg
            .env
            .iter()
            .map(|(k, v)| {
                let p = self.root.root.join(v);
                (k.clone(), if !v.is_empty() && p.exists() { plain(&p).to_string_lossy().into_owned() } else { v.clone() })
            })
            .collect()
    }

    /// One non-interactive agent run in the worktree, prompt on stdin; returns its output.
    /// `review` runs it read-only.
    fn agent(&mut self, a: &AgentConfig, stage: &str, prompt: &str, review: bool) -> Result<String> {
        self.seq += 1;
        let _ = fs::write(self.log_dir.join(format!("{:02}-{stage}.prompt.md", self.seq)), prompt);
        let mut c = Command::new(&a.command);
        c.args(["-s", "--no-ask-user", "--no-color", "--model", &a.model, "--allow-all-tools"]);
        // The harness owns git: it commits and pushes once the checks and the review pass.
        for d in ["shell(git commit)", "shell(git push)", "shell(git reset)", "shell(git checkout)", "shell(git restore)", "shell(git stash)", "shell(git clean)", "shell(git rebase)", "shell(git switch)"] {
            c.args(["--deny-tool", d]);
        }
        if review {
            c.args(["--deny-tool", "write"]);
        }
        c.current_dir(plain(&self.wt.root)).env("CARGO_TARGET_DIR", plain(&self.target_dir)).envs(self.check_env());
        let path = self.log_dir.join(format!("{:02}-{stage}.reply.md", self.seq));
        let file = fs::File::create(&path)?;
        let err = file.try_clone()?;
        let started = Instant::now();
        let mut child = c.stdin(Stdio::piped()).stdout(file).stderr(err).spawn().with_context(|| format!("cannot run agent `{}`", a.command))?;
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write as _;
            stdin.write_all(prompt.as_bytes())?;
        }
        let timeout = Duration::from_secs(a.timeout_secs);
        let ok = loop {
            match child.try_wait()? {
                Some(s) => break s.success(),
                None if started.elapsed() > timeout => {
                    kill_tree(child.id());
                    let _ = child.wait();
                    break false;
                }
                None => std::thread::sleep(Duration::from_millis(500)),
            }
        };
        let secs = started.elapsed().as_secs_f64();
        self.m.calls += 1;
        self.m.model_secs += secs;
        log(format!("  {stage}: agent {} {:.0}s{}", a.model, secs, if ok { "" } else { " (failed or timed out)" }));
        let out = fs::read_to_string(&path).unwrap_or_default();
        // The model server refused the run (Copilot already retried): the work was never attempted,
        // so stop the run instead of burning rounds and marking the task blocked.
        if let Some(line) = out.lines().find(|l| l.starts_with("Failed to get response from the AI model")) {
            bail!("agent model error: {}", cut(line, 300).trim());
        }
        // A timeout or crash counts as a failed round.
        Ok(if ok || !out.trim().is_empty() { out } else { "(the agent failed with no output)".into() })
    }

    fn diff(&self, budget: usize) -> String {
        let _ = git(&self.wt.root, &["add", "-A", "-N"]);
        let stat = git(&self.wt.root, &["diff", "HEAD", "--stat"]).unwrap_or_default();
        let full = git(&self.wt.root, &["diff", "HEAD", "-U3"]).unwrap_or_default();
        cut(&format!("{stat}\n\n{full}"), budget)
    }

    fn file_overview(&self, task: &Task, budget: usize) -> String {
        let mut out = String::new();
        for rel in &task.scope {
            let full = self.wt.root.join(rel);
            let block = if full.is_dir() {
                crate::tools::workspace_tree(&self.wt, Some(rel), 2, 60).map(|t| format!("## {rel}/ (folder)\n{}\n", t.entries.join("\n"))).unwrap_or_default()
            } else if let Ok(text) = fs::read_to_string(&full) {
                let n = text.lines().count();
                if n <= 120 {
                    format!("## {rel} ({n} lines, full)\n{}\n", codemode::number_lines(&text, 1))
                } else {
                    format!("## {rel} ({n} lines, outline: line: definition)\n{}\n", codemode::outline(&self.wt, rel).unwrap_or_default())
                }
            } else {
                format!("## {rel} (does not exist yet)\n")
            };
            if out.len() + block.len() > budget {
                let _ = writeln!(out, "## {rel}: omitted (budget); use repo.symbols / repo.read");
                continue;
            }
            out.push_str(&block);
        }
        out
    }

    /// Remembers a failure signature (known lesson key, or the compiler error code).
    fn note_failure(&mut self, text: &str) {
        for (sig, _) in KNOWN_LESSONS {
            if text.contains(sig) && !self.signatures.iter().any(|s| s == sig) {
                self.signatures.push(sig.to_string());
            }
        }
    }

    /// Knowledge from earlier tasks that matches this one (FTS only: no embedding model load).
    fn related_knowledge(&self, task: &Task) -> String {
        let Some(db) = &self.db else { return String::new() };
        let query = format!("{} {}", task.title, task.scope.join(" "));
        let Ok(hits) = db.knowledge_query_hybrid(&query, None, None, 6) else { return String::new() };
        let mut out = String::new();
        for k in hits.iter().filter(|k| k.kind.starts_with("autopilot") || k.kind == "decision" || k.kind == "bugfix").take(3) {
            let _ = writeln!(out, "- {}: {}", k.title, cut(&k.content, 400).replace('\n', " "));
        }
        out
    }

    fn remember(&self, kind: &str, title: String, content: String, task: &Task) {
        let Some(db) = &self.db else { return };
        let _ = db.knowledge_upsert(
            None,
            crate::db::KnowledgeInput {
                kind: kind.into(),
                title,
                content,
                tags: vec!["autopilot".into(), task.id.clone()],
                source_agent: "autopilot".into(),
                file_path: task.scope.first().cloned(),
                line_start: None,
                line_end: None,
                embedding_model: None,
                embedding: None,
            },
        );
    }
}

/// The model server this run started dies with the run, however it ends (error, panic, done).
impl Drop for Ctx<'_> {
    fn drop(&mut self) {
        if let Some(mut s) = self.server.take() {
            kill_tree(s.id());
            let _ = s.wait();
        }
    }
}

enum Outcome {
    Done { rounds: u32 },
    Blocked { reason: String, rounds: u32 },
}

fn process_task(cx: &mut Ctx, task: &Task, baseline: &std::collections::BTreeSet<String>, coder: &ModelConfig) -> Result<Outcome> {
    let reviewer = cx.cfg.reviewer.clone();
    let budget = coder.prompt_chars().saturating_sub(cx.system.len() + cx.header.len());
    let knowledge = if cx.knowledge.is_empty() { String::new() } else { format!("RELATED KNOWLEDGE (earlier fixes):\n{}\n", cx.knowledge) };

    // 1. Plan, reviewed.
    let overview = cx.file_overview(task, budget * 2 / 5);
    let mut plan = String::new();
    let mut reads = String::new();
    let mut feedback = String::new();
    for round in 1..=cx.cfg.max_plan_rounds.max(1) {
        let mut u = format!("{knowledge}FILES IN SCOPE:\n{overview}");
        if !feedback.is_empty() {
            let _ = write!(u, "\nYOUR PREVIOUS PLAN:\n{plan}\nTHE REVIEWER ASKED FOR CHANGES:\n{feedback}\nWrite the corrected plan and reads.");
        }
        let reply = cx.ask(coder, "plan", PLANNER, &u)?;
        let o = codemode::run(&cx.wt, &reply, false, budget * 2 / 5);
        reads = o.reads;
        // The last "PLAN:" up to the next fence (models that think aloud restate the format first).
        let from = reply.rfind("PLAN:").unwrap_or(0);
        plan = cut(reply[from..].split("```").next().unwrap_or(&reply).trim(), 3000);
        let r = cx.ask(&reviewer, "plan-review", PLAN_REVIEWER, &format!("FILES IN SCOPE:\n{}\nPLAN:\n{plan}", cut(&overview, budget / 4)))?;
        let (ok, issues) = verdict(&r);
        if ok {
            log(format!("  plan approved (round {round})"));
            break;
        }
        log(format!("  plan: revise (round {round})"));
        feedback = issues;
    }

    // 2. Code -> checks -> review -> fix.
    let mut feedback = String::new();
    let mut extra_reads = String::new();
    let mut last_failure = String::new();
    for round in 1..=cx.cfg.max_fix_rounds.max(1) {
        let mut u = format!("{knowledge}PLAN (approved):\n{plan}\n");
        let room = budget.saturating_sub(u.len() + feedback.len() + 1500);
        let diff_u0 = git(&cx.wt.root, &["diff", "HEAD", "-U0"]).unwrap_or_default();
        if diff_u0.trim().is_empty() {
            // Nothing written yet: full room, the code the coder asked for first (cut drops the tail),
            // else a squeezed excerpt makes it ask for the same lines again, round after round.
            let base = if reads.trim().is_empty() { &overview } else { &reads };
            let _ = write!(u, "\nCURRENT CODE:\n{}", cut(&format!("{extra_reads}{base}"), room));
        } else {
            let mut ranges = changed_ranges(&diff_u0);
            ranges.extend(error_locations(&feedback).into_iter().map(|(f, n)| (f, n, n)));
            let around = excerpts(&cx.wt, &ranges, 12, room / 2);
            let _ = write!(
                u,
                "\nYOUR CHANGES SO FAR (diff against the last commit):\n{}\nCURRENT CODE AROUND CHANGES AND ERRORS:\n{around}\n{}",
                cx.diff(room / 3),
                cut(&extra_reads, room / 6)
            );
        }
        if !feedback.is_empty() {
            let _ = write!(u, "\nPROBLEM TO FIX NOW:\n{feedback}\nAnswer with the edit calls that fix it (the earlier edits are already applied).");
        }
        let reply = cx.ask(coder, "code", CODER, &u)?;
        let o = codemode::run_scoped(&cx.wt, &reply, true, budget / 3, &task.scope);
        let report = codemode::report(&o);
        let _ = fs::write(cx.log_dir.join(format!("{:02}-code.apply.md", cx.seq)), &report);
        if o.edit_count == 0 && o.read_count > 0 {
            // Newest first, keep the earlier reads too.
            extra_reads = format!("{}{extra_reads}", o.reads);
            feedback = "You only asked to read code; it is now at the top of CURRENT CODE. Do NOT call repo.read again: answer with edit.* calls only.".into();
            continue;
        }
        if !o.ok || o.edit_count == 0 {
            cx.note_failure(&report);
            feedback = format!("Your edits were rejected and nothing was written:\n{report}");
            if !o.reads.is_empty() {
                extra_reads = o.reads;
            }
            log(format!("  round {round}: edits rejected"));
            continue;
        }
        log(format!("  round {round}: applied {} edits to {}", o.applied.len(), o.files.join(", ")));
        let (pass, output, warnings) = cx.checks(task);
        let _ = fs::write(cx.log_dir.join(format!("{:02}-checks.log", cx.seq)), &output);
        if !pass {
            let digest = failure_digest(&output, budget / 5);
            cx.note_failure(&digest);
            last_failure = digest.lines().find(|l| l.starts_with("error")).unwrap_or("").to_string();
            feedback = format!("Your edits were applied but the checks FAILED:\n{digest}");
            continue;
        }
        let new: std::collections::BTreeSet<String> = warnings.difference(baseline).cloned().collect();
        if !new.is_empty() {
            cx.note_failure("unused");
            feedback = format!(
                "Checks pass but your change added {} compiler warning(s). Fix exactly these (do not touch other files):\n{}",
                new.len(),
                warning_blocks(&output, &new, budget / 6)
            );
            continue;
        }
        if !last_failure.is_empty() {
            // A build error this task hit and then fixed: worth remembering for later tasks.
            cx.remember("autopilot-fix", format!("{}: {}", task.id, cut(&last_failure, 160).trim()), format!("Fixed in round {round} by: {}", o.applied.join("; ")), task);
            last_failure.clear();
        }
        let r = cx.ask(&reviewer, "code-review", CODE_REVIEWER, &format!("PLAN:\n{plan}\nDIFF:\n{}", cx.diff(budget * 3 / 5)))?;
        let (ok, issues) = verdict(&r);
        if ok {
            return Ok(Outcome::Done { rounds: round });
        }
        log(format!("  round {round}: reviewer asked for changes"));
        feedback = format!("Checks pass, but the reviewer asked for changes:\n{issues}");
    }
    Ok(Outcome::Blocked { reason: cut(&feedback, 600), rounds: cx.cfg.max_fix_rounds })
}

/// The task given to the CLI agent: it codes (and runs cargo itself), the harness checks, the
/// agent reviews read-only; issues and failures go back to it for up to `a.rounds` rounds.
fn agent_task(cx: &mut Ctx, task: &Task, baseline: &std::collections::BTreeSet<String>, a: &AgentConfig) -> Result<Outcome> {
    let notes = read_optional(&[&cx.root.root, &cx.wt.root], ".ai/autopilot/notes.md");
    let mut checks: Vec<String> = task.checks.clone();
    checks.extend(cx.cfg.checks.iter().filter(|c| !task.checks.contains(c)).cloned());
    let mut feedback = String::new();
    for round in 1..=a.rounds.max(1) {
        let mut p = format!(
            "You work in a git worktree of dng-code (Rust, GPUI editor). Implement ONLY this roadmap task, then stop.\n\n{}\n\nPROJECT NOTES:\n{notes}\n\nRULES:\n\
             - Change only the files in the task's scope (Phạm vi) unless the build cannot pass otherwise.\n\
             - Read the real code before editing; never guess an API: find it with grep in the repo.\n\
             - No new compiler warnings. Do not commit, push or touch git history: the harness does that.\n\
             - Before finishing, run these and fix until they pass: {}\n",
            cx.header,
            checks.join(" ; ")
        );
        if !feedback.is_empty() {
            let _ = write!(p, "\nYour previous attempt is still in the working tree. FIX THIS NOW:\n{feedback}\n");
        }
        cx.agent(a, "agent-code", &p, false)?;
        let (pass, output, warnings) = cx.checks(task);
        let _ = fs::write(cx.log_dir.join(format!("{:02}-checks.log", cx.seq)), &output);
        if !pass {
            feedback = format!("The checks FAILED:\n{}", failure_digest(&output, 8000));
            continue;
        }
        let new: std::collections::BTreeSet<String> = warnings.difference(baseline).cloned().collect();
        if !new.is_empty() {
            feedback = format!("Checks pass but the change added {} compiler warning(s); fix them:\n{}", new.len(), warning_blocks(&output, &new, 6000));
            continue;
        }
        if git(&cx.wt.root, &["status", "--porcelain"]).unwrap_or_default().trim().is_empty() {
            feedback = "Nothing was changed: implement the task.".into();
            continue;
        }
        log(format!("  agent round {round}: checks pass"));
        let review = format!("{}\n\nTASK:\n{}\n\nDIFF:\n{}\n\nYou may read files in the repo but do NOT edit anything.", CODE_REVIEWER, cx.header, cx.diff(60_000));
        let mut r = cx.agent(a, "agent-review", &review, true)?;
        if !r.to_uppercase().contains("VERDICT:") {
            r = cx.agent(a, "agent-review", &review, true)?;
            if !r.to_uppercase().contains("VERDICT:") {
                log("  agent review gave no verdict twice: the checks are the gate");
            }
        }
        let (ok, issues) = verdict(&r);
        if ok {
            return Ok(Outcome::Done { rounds: round });
        }
        log(format!("  agent round {round}: reviewer asked for changes"));
        feedback = format!("Checks pass, but the reviewer asked for changes:\n{issues}");
    }
    Ok(Outcome::Blocked { reason: cut(&feedback, 600), rounds: a.rounds })
}

/// Appends a known lesson to `.ai/autopilot/lessons.md` (main checkout) once its failure
/// signature has shown up in `threshold` different tasks.
fn learn_lessons(root: &Path, counts: &BTreeMap<String, u32>, threshold: u32) -> Vec<String> {
    let path = root.join(".ai/autopilot/lessons.md");
    let current = fs::read_to_string(&path).unwrap_or_default();
    let mut added = Vec::new();
    for (sig, lesson) in KNOWN_LESSONS {
        if counts.get(*sig).copied().unwrap_or(0) >= threshold && !current.contains(lesson) {
            added.push(format!("- {lesson} (auto)"));
        }
    }
    if !added.is_empty() {
        let mut text = current;
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&added.join("\n"));
        text.push('\n');
        if let Some(p) = path.parent() {
            let _ = fs::create_dir_all(p);
        }
        let _ = fs::write(&path, text);
    }
    added
}

/// Detects the remote's default branch (`origin/HEAD`), falling back to main/master.
fn default_branch(root: &Path, remote: &str) -> String {
    if let Ok(s) = git(root, &["symbolic-ref", "--short", &format!("refs/remotes/{remote}/HEAD")]) {
        if let Some(b) = s.strip_prefix(&format!("{remote}/")) {
            return b.to_string();
        }
    }
    for b in ["main", "master"] {
        if git(root, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{remote}/{b}")]).is_ok() {
            return b.to_string();
        }
    }
    "main".into()
}

/// Creates or reuses the worktree on the work branch; leaves it clean.
fn prepare_worktree(paths: &WorkspacePaths, cfg: &Config, base: &str) -> Result<PathBuf> {
    let root = &paths.root;
    if cfg.branch == base || ["main", "master"].contains(&cfg.branch.as_str()) {
        bail!("autopilot branch `{}` must not be the base branch", cfg.branch);
    }
    let wt = root.join(&cfg.worktree);
    // Relative to the repo root: git on Windows rejects `\\?\` verbatim paths.
    let wt_arg = cfg.worktree.as_str();
    if !wt.join(".git").exists() {
        let _ = git(root, &["worktree", "prune"]);
        if git(root, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{}", cfg.branch)]).is_ok() {
            git(root, &["worktree", "add", wt_arg, &cfg.branch])?;
        } else if git(root, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{}/{}", cfg.remote, cfg.branch)]).is_ok() {
            git(root, &["worktree", "add", "--track", "-b", &cfg.branch, wt_arg, &format!("{}/{}", cfg.remote, cfg.branch)])?;
        } else {
            let start = format!("{}/{base}", cfg.remote);
            let start = if git(root, &["rev-parse", "--verify", "--quiet", &start]).is_ok() { start } else { base.to_string() };
            git(root, &["worktree", "add", "-b", &cfg.branch, wt_arg, &start])?;
            log(format!("created branch {} from {start} in {}", cfg.branch, wt.display()));
        }
    }
    if git(&wt, &["branch", "--show-current"])? != cfg.branch {
        bail!("{} is not on branch {}", wt.display(), cfg.branch);
    }
    if !git(&wt, &["status", "--porcelain"])?.is_empty() {
        log("worktree had leftovers from an interrupted task: discarding them");
        git(&wt, &["reset", "--hard", "HEAD"])?;
        git(&wt, &["clean", "-fd"])?;
    }
    // The roadmap and harness notes travel with the branch, so the PR shows progress.
    let mut added = Vec::new();
    for rel in [cfg.roadmap.as_str(), ".ai/autopilot/notes.md", ".ai/autopilot/lessons.md"] {
        let src = root.join(rel);
        let dst = wt.join(rel);
        if src.exists() && !dst.exists() {
            if let Some(p) = dst.parent() {
                fs::create_dir_all(p)?;
            }
            fs::copy(&src, &dst)?;
            added.push(rel);
        }
    }
    if !added.is_empty() {
        let mut args = vec!["add", "--"];
        args.extend(added.iter().copied());
        git(&wt, &args)?;
        git(&wt, &["commit", "-m", "autopilot: add roadmap and notes"])?;
    }
    Ok(wt)
}

fn ensure_model(cfg: &Config) -> Result<Option<std::process::Child>> {
    if llm::health(&cfg.coder) && llm::health(&cfg.reviewer) {
        return Ok(None);
    }
    if cfg.start_server.trim().is_empty() {
        bail!("model server {} is not reachable", cfg.coder.server);
    }
    log(format!("model server down: starting `{}`", cfg.start_server));
    let mut parts = cfg.start_server.split_whitespace();
    let mut c = Command::new(parts.next().unwrap_or("agent"));
    c.args(parts).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let child = c.spawn().with_context(|| format!("start `{}`", cfg.start_server))?;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(240) {
        if llm::health(&cfg.coder) {
            return Ok(Some(child));
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    bail!("model server did not come up within 4 minutes")
}

pub fn run(paths: &WorkspacePaths, opts: &RunOptions) -> Result<()> {
    load_dotenv(&paths.root.join(".ai/.env"));
    let cfg = load_config(paths)?;
    let adir = dir(paths);
    fs::create_dir_all(&adir)?;
    let lock = adir.join("lock");
    if let Some(pid) = fs::read_to_string(&lock).ok().and_then(|s| s.trim().parse::<u32>().ok()) {
        if pid != std::process::id() && pid_alive(pid) {
            bail!("autopilot already running (pid {pid}); `autopilot stop` first");
        }
    }
    fs::write(&lock, std::process::id().to_string())?;
    let result = run_locked(paths, &cfg, opts);
    let _ = fs::remove_file(&lock);
    if let Err(e) = &result {
        log(format!("STOPPED: {e:#}"));
    }
    result
}

fn run_locked(paths: &WorkspacePaths, cfg: &Config, opts: &RunOptions) -> Result<()> {
    let _ = git(&paths.root, &["fetch", &cfg.remote]);
    let base = if cfg.base.is_empty() { default_branch(&paths.root, &cfg.remote) } else { cfg.base.clone() };
    let wt_root = prepare_worktree(paths, cfg, &base)?;
    let wt = WorkspacePaths::discover(Some(&wt_root))?;
    let mut st = load_state(paths);
    st.branch = cfg.branch.clone();
    st.base = base.clone();
    let server = ensure_model(cfg)?;
    let target_dir = paths.root.join(&cfg.target_dir);
    log(format!("autopilot on {} (base {base}), coder {} / reviewer {}", cfg.branch, cfg.coder.server, cfg.reviewer.server));

    let mut cx = Ctx {
        cfg,
        root: paths,
        wt,
        target_dir,
        log_dir: PathBuf::new(),
        seq: 0,
        system: String::new(),
        header: String::new(),
        knowledge: String::new(),
        db: crate::db::HubDb::open(&paths.db_path).ok(),
        used_keys: Default::default(),
        // A retried blocked task must not replay the answers that failed.
        use_cache: !opts.retry_blocked,
        m: Metrics::default(),
        signatures: Vec::new(),
        server,
    };
    let mut total = Metrics::default();

    // Baseline: the branch must build before any task, and its warnings are the bar.
    if st.baseline_warning_keys.is_none() {
        log("baseline checks ...");
        let none = Task { id: "baseline".into(), title: String::new(), phase: String::new(), spec: String::new(), scope: vec![], checks: vec![], done: false };
        let (ok, out, w) = cx.checks(&none);
        if !ok {
            fs::write(dir(paths).join("baseline.log"), &out)?;
            bail!("the base branch does not pass the checks; see .dng/autopilot/baseline.log:\n{}", failure_digest(&out, 3000));
        }
        st.baseline_warning_keys = Some(w);
        save_state(paths, &st)?;
    }

    let mut processed = 0;
    // Each task is tried at most once per run (--retry-blocked must not loop on the same task).
    let mut attempted: std::collections::HashSet<String> = Default::default();
    loop {
        // Re-read every task: notes/lessons can be edited while the autopilot runs. They form the
        // shared system prefix that llama.cpp keeps cached between calls.
        let notes = read_optional(&[&cx.root.root, &cx.wt.root], ".ai/autopilot/notes.md");
        let lessons = read_optional(&[&cx.root.root, &cx.wt.root], ".ai/autopilot/lessons.md");
        cx.system = format!("{COMMON}\nPROJECT NOTES:\n{}\nLESSONS (mistakes to avoid):\n{}", cut(&notes, 4000), cut(&lessons, 2500));
        let tasks = load_tasks(&cx.wt.root.join(&cfg.roadmap))?;
        let next = tasks.iter().find(|t| {
            let rec = st.tasks.get(&t.id);
            !t.done
                && !attempted.contains(&t.id)
                && opts.only.as_ref().is_none_or(|o| o.eq_ignore_ascii_case(&t.id))
                && rec.is_none_or(|r| r.status != "done" && (r.status != "blocked" || opts.retry_blocked))
        });
        let Some(task) = next.cloned() else { break };
        if opts.max_tasks.is_some_and(|m| processed >= m) {
            break;
        }
        processed += 1;
        attempted.insert(task.id.clone());
        log(format!("== {} {}", task.id, task.title));
        st.current = Some(task.id.clone());
        save_state(paths, &st)?;
        // One folder per attempt: earlier attempts stay for diagnosis.
        cx.log_dir = dir(paths).join("logs").join(&task.id).join(chrono::Local::now().format("%Y%m%d-%H%M%S").to_string());
        fs::create_dir_all(&cx.log_dir)?;
        cx.seq = 0;
        cx.m = Metrics::default();
        cx.signatures.clear();
        cx.header = format!("TASK {} — {} (phase: {})\n{}", task.id, task.title, task.phase, task.spec);
        cx.knowledge = cx.related_knowledge(&task);

        let baseline = st.baseline_warning_keys.clone().unwrap_or_default();
        let agent_always = cfg.agent.as_ref().filter(|a| a.always);
        let mut model = match agent_always {
            Some(a) => format!("agent {}", a.model),
            None => cfg.coder.model.clone(),
        };
        let mut outcome = match agent_always {
            Some(a) => agent_task(&mut cx, &task, &baseline, a),
            None => process_task(&mut cx, &task, &baseline, &cfg.coder),
        };
        if let (Ok(Outcome::Blocked { reason, .. }), Some(strong)) = (&outcome, &cfg.escalate) {
            log(format!("  escalating {} to {} ({})", task.id, strong.model, reason.lines().next().unwrap_or("")));
            git(&cx.wt.root, &["reset", "--hard", "HEAD"])?;
            git(&cx.wt.root, &["clean", "-fd"])?;
            model = strong.model.clone();
            outcome = process_task(&mut cx, &task, &baseline, strong);
        }
        if let (Ok(Outcome::Blocked { reason, .. }), Some(a)) = (&outcome, &cfg.agent)
            && !a.always
        {
            log(format!("  handing {} to the agent {} ({})", task.id, a.model, reason.lines().next().unwrap_or("")));
            git(&cx.wt.root, &["reset", "--hard", "HEAD"])?;
            git(&cx.wt.root, &["clean", "-fd"])?;
            model = format!("agent {}", a.model);
            outcome = agent_task(&mut cx, &task, &baseline, a);
        }
        // Count each failure signature once per task; repeated ones become lessons.
        for sig in &cx.signatures {
            *st.signature_counts.entry(sig.clone()).or_default() += 1;
        }
        for l in learn_lessons(&cx.root.root, &st.signature_counts, cfg.lesson_threshold.max(1)) {
            log(format!("  new lesson: {l}"));
        }
        let m = cx.m;
        total.calls += m.calls;
        total.cache_hits += m.cache_hits;
        total.prompt_tokens += m.prompt_tokens;
        total.completion_tokens += m.completion_tokens;
        total.model_secs += m.model_secs;
        total.check_secs += m.check_secs;
        let now = chrono::Local::now().to_rfc3339();
        match outcome {
            Ok(Outcome::Done { rounds }) => {
                plan::update_markdown_checkboxes(&cx.wt, &cfg.roadmap, &task.id, true)?;
                git(&cx.wt.root, &["add", "-A"])?;
                let msg = format!(
                    "{}: {}\n\nAutopilot: plan and code reviewed, checks passed ({rounds} round{}, {} model calls, {:.0} min).\nGenerated-by: dng-ai-hub autopilot ({model})",
                    task.id,
                    task.title,
                    if rounds == 1 { "" } else { "s" },
                    m.calls,
                    (m.model_secs + m.check_secs) / 60.0
                );
                git(&cx.wt.root, &["commit", "-m", &msg])?;
                let commit = git(&cx.wt.root, &["rev-parse", "--short", "HEAD"])?;
                log(format!("  DONE {} -> {commit}", task.id));
                if cfg.push && !opts.no_push {
                    match git(&cx.wt.root, &["push", "-u", &cfg.remote, &cfg.branch]) {
                        Ok(_) => log("  pushed"),
                        Err(e) => log(format!("  push failed (will retry after the next task): {e}")),
                    }
                }
                st.tasks.insert(task.id.clone(), TaskRecord { status: "done".into(), commit: Some(commit), reason: String::new(), rounds, finished_at: now, metrics: m, model });
            }
            Ok(Outcome::Blocked { reason, rounds }) => {
                log(format!("  BLOCKED {}: {}", task.id, reason.lines().next().unwrap_or("")));
                let _ = fs::write(cx.log_dir.join("blocked-diff.patch"), git(&cx.wt.root, &["diff", "HEAD"]).unwrap_or_default());
                git(&cx.wt.root, &["reset", "--hard", "HEAD"])?;
                git(&cx.wt.root, &["clean", "-fd"])?;
                cx.remember("autopilot-blocked", format!("{} blocked: {}", task.id, task.title), reason.clone(), &task);
                st.tasks.insert(task.id.clone(), TaskRecord { status: "blocked".into(), commit: None, reason, rounds, finished_at: now, metrics: m, model });
            }
            Err(e) => {
                // Infrastructure failure (model server gone, git error): stop, keep the work tree.
                st.current = None;
                save_state(paths, &st)?;
                if let Some(mut s) = cx.server.take() {
                    kill_tree(s.id());
                    let _ = s.wait();
                }
                return Err(e.context(format!("task {}", task.id)));
            }
        }
        st.current = None;
        save_state(paths, &st)?;
    }
    log(format!(
        "this run: {} model calls ({} cached), {} prompt / {} reply tokens, model {:.0} min, checks {:.0} min",
        total.calls,
        total.cache_hits,
        total.prompt_tokens,
        total.completion_tokens,
        total.model_secs / 60.0,
        total.check_secs / 60.0
    ));

    let tasks = load_tasks(&cx.wt.root.join(&cfg.roadmap))?;
    let pending = tasks.iter().filter(|t| !t.done && st.tasks.get(&t.id).is_none_or(|r| r.status != "blocked")).count();
    if pending == 0 && opts.only.is_none() && cfg.pull_request && !opts.no_pr {
        if cfg.push && !opts.no_push {
            git(&cx.wt.root, &["push", "-u", &cfg.remote, &cfg.branch])?;
        }
        match pull_request(&cx.wt.root, cfg, &base, &tasks, &st) {
            Ok(url) => {
                log(format!("pull request: {url}"));
                st.pr_url = Some(url);
            }
            Err(e) => log(format!("could not open the pull request: {e:#}")),
        }
        save_state(paths, &st)?;
    } else if pending > 0 {
        log(format!("{pending} task(s) left"));
    }
    if let Some(mut s) = cx.server.take() {
        kill_tree(s.id());
        let _ = s.wait();
    }
    Ok(())
}

fn pull_request(wt: &Path, cfg: &Config, base: &str, tasks: &[Task], st: &State) -> Result<String> {
    let mut body = String::from("Automated by `dng-ai-hub autopilot`: every task was planned, plan-reviewed, coded, built and tested, then code-reviewed by the local model before its commit.\n\n");
    let _ = writeln!(body, "| Task | Status | Commit | Rounds | Model calls (cached) | Tokens in/out | Minutes | Model |\n| --- | --- | --- | --- | --- | --- | --- | --- |");
    for t in tasks {
        let rec = st.tasks.get(&t.id);
        let row = match rec {
            Some(r) => format!(
                "{} | {} | {} | {} ({}) | {}/{} | {:.0} | {}",
                r.status,
                r.commit.clone().unwrap_or_default(),
                r.rounds,
                r.metrics.calls,
                r.metrics.cache_hits,
                r.metrics.prompt_tokens,
                r.metrics.completion_tokens,
                (r.metrics.model_secs + r.metrics.check_secs) / 60.0,
                r.model
            ),
            None if t.done => "done before | | | | | | |".into(),
            None => "pending | | | | | | |".into(),
        };
        let _ = writeln!(body, "| {} {} | {row} |", t.id, t.title.replace('|', "/"));
    }
    let blocked: Vec<_> = st.tasks.iter().filter(|(_, r)| r.status == "blocked").collect();
    if !blocked.is_empty() {
        body.push_str("\n### Blocked (need a human or a bigger model)\n");
        for (id, r) in blocked {
            let _ = writeln!(body, "- **{id}**: {}", r.reason.lines().next().unwrap_or(""));
        }
    }
    body.push_str("\nLogs per task: `.dng/autopilot/logs/<task>/` on the machine that ran it.\n");
    let file = std::env::temp_dir().join(format!("autopilot-pr-{}.md", std::process::id()));
    fs::write(&file, &body)?;
    let file_s = file.to_string_lossy().to_string();
    let existing = Command::new("gh").args(["pr", "view", &cfg.branch, "--json", "url", "-q", ".url"]).current_dir(wt).output();
    let url = match existing {
        Ok(o) if o.status.success() && !o.stdout.is_empty() => {
            let _ = Command::new("gh").args(["pr", "edit", &cfg.branch, "--body-file", &file_s]).current_dir(wt).output();
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }
        _ => {
            let o = Command::new("gh")
                .args(["pr", "create", "--base", base, "--head", &cfg.branch, "--title", &format!("Autopilot: {}", cfg.roadmap), "--body-file", &file_s])
                .current_dir(wt)
                .output()
                .context("run gh (GitHub CLI)")?;
            if !o.status.success() {
                bail!("{}", String::from_utf8_lossy(&o.stderr).trim());
            }
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }
    };
    let _ = fs::remove_file(file);
    Ok(url)
}

/// Starts `autopilot run` detached (logs to `.dng/autopilot/run.log`) and returns at once.
/// Loads the repo's `.ai/.env` (gitignored) into this process, so the model key and the checks see it.
/// Variables already set in the environment win.
fn load_dotenv(path: &Path) {
    let Ok(text) = fs::read_to_string(path) else { return };
    for (k, v) in crate::llm::dotenv_pairs(&text) {
        if std::env::var_os(&k).is_none() {
            // SAFETY: called first thing in `run`, before the autopilot starts any thread.
            unsafe { std::env::set_var(&k, &v) };
        }
    }
}

pub fn start(paths: &WorkspacePaths, passthrough: &[String]) -> Result<u32> {
    let adir = dir(paths);
    fs::create_dir_all(&adir)?;
    if let Some(pid) = fs::read_to_string(adir.join("lock")).ok().and_then(|s| s.trim().parse::<u32>().ok()) {
        if pid_alive(pid) {
            bail!("autopilot already running (pid {pid})");
        }
    }
    crate::gui::detach_std();
    let logf = fs::OpenOptions::new().create(true).append(true).open(adir.join("run.log"))?;
    let mut c = Command::new(std::env::current_exe()?);
    c.arg("--root").arg(&paths.root).args(["autopilot", "run"]).args(passthrough);
    c.current_dir(&paths.root).stdin(Stdio::null()).stdout(logf.try_clone()?).stderr(logf);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        c.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    let child = c.spawn()?;
    fs::write(adir.join("lock"), child.id().to_string())?;
    Ok(child.id())
}

pub fn stop(paths: &WorkspacePaths) -> Result<bool> {
    let lock = dir(paths).join("lock");
    let Some(pid) = fs::read_to_string(&lock).ok().and_then(|s| s.trim().parse::<u32>().ok()) else { return Ok(false) };
    let alive = pid_alive(pid);
    if alive {
        kill_tree(pid);
    }
    let _ = fs::remove_file(lock);
    Ok(alive)
}

/// Short text status: progress, running task, last log lines.
pub fn status(paths: &WorkspacePaths) -> Result<String> {
    let cfg = load_config(paths)?;
    let st = load_state(paths);
    let running = fs::read_to_string(dir(paths).join("lock")).ok().and_then(|s| s.trim().parse::<u32>().ok()).filter(|p| pid_alive(*p));
    let wt = paths.root.join(&cfg.worktree);
    let roadmap = if wt.join(&cfg.roadmap).exists() { wt.join(&cfg.roadmap) } else { paths.root.join(&cfg.roadmap) };
    let tasks = load_tasks(&roadmap).unwrap_or_default();
    let done = tasks.iter().filter(|t| t.done || st.tasks.get(&t.id).is_some_and(|r| r.status == "done")).count();
    let blocked: Vec<&String> = st.tasks.iter().filter(|(_, r)| r.status == "blocked").map(|(k, _)| k).collect();
    let mut s = format!(
        "autopilot: {}\nbranch: {} (base {})\nprogress: {done}/{} done, {} blocked{}\n",
        running.map(|p| format!("RUNNING (pid {p})")).unwrap_or_else(|| "not running".into()),
        if st.branch.is_empty() { &cfg.branch } else { &st.branch },
        if st.base.is_empty() { "auto" } else { &st.base },
        tasks.len(),
        blocked.len(),
        if blocked.is_empty() { String::new() } else { format!(" ({})", blocked.iter().map(|b| b.as_str()).collect::<Vec<_>>().join(", ")) }
    );
    if let Some(c) = &st.current {
        let _ = writeln!(s, "current task: {c}");
    } else if let Some(t) = tasks.iter().find(|t| !t.done && !st.tasks.contains_key(&t.id)) {
        let _ = writeln!(s, "next task: {} {}", t.id, t.title);
    }
    let (mut calls, mut hits, mut tin, mut tout, mut secs) = (0u32, 0u32, 0u64, 0u64, 0f64);
    for r in st.tasks.values() {
        calls += r.metrics.calls;
        hits += r.metrics.cache_hits;
        tin += r.metrics.prompt_tokens;
        tout += r.metrics.completion_tokens;
        secs += r.metrics.model_secs + r.metrics.check_secs;
    }
    if calls > 0 {
        let _ = writeln!(s, "totals: {calls} model calls ({hits} cached), {tin} prompt / {tout} reply tokens, {:.0} min", secs / 60.0);
    }
    for (id, r) in st.tasks.iter().rev().take(5) {
        let _ = writeln!(s, "  {id} {} rounds={} calls={} min={:.0} {}", r.status, r.rounds, r.metrics.calls, (r.metrics.model_secs + r.metrics.check_secs) / 60.0, r.model);
    }
    if let Some(u) = &st.pr_url {
        let _ = writeln!(s, "pull request: {u}");
    }
    if let Ok(logtext) = fs::read_to_string(dir(paths).join("run.log")) {
        let tail: Vec<&str> = logtext.lines().rev().take(12).collect();
        s.push_str("--- run.log\n");
        for l in tail.into_iter().rev() {
            let _ = writeln!(s, "{l}");
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_strips_verbatim_prefix() {
        assert_eq!(plain(Path::new(r"\\?\D:\ws\x")), PathBuf::from(r"D:\ws\x"));
        assert_eq!(plain(Path::new(r"D:\ws\x")), PathBuf::from(r"D:\ws\x"));
    }

    #[test]
    fn lessons_are_learned_once_after_threshold() {
        let root = std::env::temp_dir().join(format!("lessons-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut counts = BTreeMap::new();
        counts.insert("text not found".to_string(), 1);
        assert!(learn_lessons(&root, &counts, 2).is_empty(), "below threshold");
        counts.insert("text not found".to_string(), 2);
        counts.insert("E0425".to_string(), 3);
        assert_eq!(learn_lessons(&root, &counts, 2).len(), 2);
        assert!(learn_lessons(&root, &counts, 2).is_empty(), "no duplicates");
        let text = fs::read_to_string(root.join(".ai/autopilot/lessons.md")).unwrap();
        assert!(text.contains("E0425") && text.contains("(auto)"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn verdicts() {
        assert_eq!(verdict("VERDICT: APPROVE").0, true);
        let (ok, issues) = verdict("Looks mostly fine.\nVERDICT: REVISE\n- a.rs: handle empty input\n- b.rs: test missing\nthanks");
        assert!(!ok);
        assert_eq!(issues, "- a.rs: handle empty input\n- b.rs: test missing\n");
        assert_eq!(verdict("no verdict at all").0, true, "missing verdict approves (checks are the gate)");
        assert_eq!(verdict("<think>VERDICT: REVISE</think>VERDICT: APPROVE").0, true);
    }

    #[test]
    fn digests_and_locations() {
        let out = "   Compiling x\nwarning: unused variable: `a`\n --> crates/app/src/a.rs:3:9\n  |\n\nerror[E0425]: cannot find value `b`\n --> crates/app/src/a.rs:10:5\n   |\n10 |     b\n\nerror: could not compile `x`\nwarning: `x` (lib) generated 1 warning\n";
        let d = failure_digest(out, 4000);
        assert!(d.contains("error[E0425]") && !d.contains("unused variable") && !d.contains("could not compile"), "errors only: {d}");
        let e0277 = "error[E0277]: the trait bound `Option<usize>: FromStr` is not satisfied\n --> crates/app/src/goto.rs:38:40\n  |\n38 |     let x = s.parse()?;\n  |\n  = help: the following other types implement trait `FromStr`:\n            ByteString\n          and 102 others\nnote: required by a bound in `parse`\n";
        let d = failure_digest(e0277, 4000);
        assert!(d.contains("goto.rs:38") && !d.contains("ByteString") && !d.contains("required by a bound"), "{d}");
        let only_warn = failure_digest("warning: unused workspace dependency `x`\n\nwarning: unused variable: `a`\n --> a.rs:1:1\n", 4000);
        assert!(only_warn.contains("unused variable") && !only_warn.contains("workspace dependency"), "{only_warn}");
        assert_eq!(warning_keys(out).len(), 1);
        // The same warning printed by two commands and manifest noise are one / zero keys.
        let twice = format!("{out}{out}warning: unused workspace dependency `argon2`\n --> Cargo.toml:103:1\n");
        assert_eq!(warning_keys(&twice).len(), 1);
        assert!(warning_keys(out).iter().next().unwrap().ends_with("@ crates/app/src/a.rs"));
        assert!(ran_no_tests("cargo test -p dng-app --lib goto", "running 0 tests\ntest result: ok. 0 passed"));
        assert!(!ran_no_tests("cargo test -p dng-app --lib goto", "running 3 tests\nrunning 0 tests"));
        assert!(!ran_no_tests("cargo test -p dng-app --lib", "running 0 tests"), "no filter: nothing to prove");
        assert_eq!(error_locations(out), vec![("crates/app/src/a.rs".to_string(), 3), ("crates/app/src/a.rs".to_string(), 10)]);
        let panic = "thread 'm::t' panicked at crates/app/src/b.rs:42:5:\nassertion failed";
        assert_eq!(error_locations(panic), vec![("crates/app/src/b.rs".to_string(), 42)]);
    }

    #[test]
    fn changed_ranges_from_hunks() {
        let d = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -3,0 +4,2 @@\n+a\n+b\n@@ -10 +12 @@\n-c\n+d\n--- a/y.rs\n+++ /dev/null\n@@ -1,2 +0,0 @@\n";
        assert_eq!(changed_ranges(d), vec![("x.rs".into(), 4, 5), ("x.rs".into(), 12, 12)]);
    }

    #[test]
    fn roadmap_tasks_with_scope_and_checks() {
        let dir = std::env::temp_dir().join(format!("roadmap-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("ROADMAP.md");
        fs::write(
            &p,
            "# R\n### Giai đoạn 1 — Nền\n#### T01: Một việc\n- **Phạm vi**: `crates/app/src/a.rs`, `crates/app/src/b.rs`\n- **Việc cần làm**: làm x.\n  Chi tiết thêm.\n- **Kiểm tra**: `cargo test -p dng-app --lib a`\n- **Yêu cầu bắt buộc**:\n  - [ ] x chạy\n#### T02: Xong rồi\n- **Phạm vi**: `c.rs`\n- **Yêu cầu bắt buộc**:\n  - [x] y\n",
        )
        .unwrap();
        let t = load_tasks(&p).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].scope, vec!["crates/app/src/a.rs", "crates/app/src/b.rs"]);
        assert_eq!(t[0].checks, vec!["cargo test -p dng-app --lib a"]);
        assert!(t[0].spec.contains("Chi tiết thêm.") && !t[0].done);
        assert!(t[1].done);
        assert_eq!(t[0].phase, "Giai đoạn 1 — Nền");
        fs::remove_dir_all(dir).unwrap();
    }
}
