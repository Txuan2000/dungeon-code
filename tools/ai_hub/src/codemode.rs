//! Code mode for small models: the model answers with ONE code block of tool calls, e.g.
//!
//! ```dng
//! repo.read("crates/app/src/files.rs", 1, 80)
//! edit.replace("crates/app/src/files.rs", r"""old line""", r"""new line""")
//! ```
//!
//! The block is parsed, never executed: only `repo.*` (read) and `edit.*` (write) calls count;
//! anything else (`import`, `fn main():`, comments) is ignored. Every edit is checked in memory
//! (path allowed, anchor found exactly once) and files are written only if all edits are valid.
//! The syntax is the one small models already used for dungeon-lang's runner: raw strings
//! `r"""..."""` so code needs no escaping.

use std::collections::BTreeMap;
use std::fs;

use anyhow::{bail, Result};
use serde::Serialize;

use crate::config::WorkspacePaths;
use crate::tools;

/// One argument of a call.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Str(String),
    Int(i64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// "repo" or "edit".
    pub module: String,
    pub name: String,
    pub args: Vec<Arg>,
    /// 1-based line of the call in the block (for error messages).
    pub line: usize,
}

/// Paths code mode never writes: VCS data, hub state, build output, the harness's own roadmap.
const DENY_WRITE: &[&str] = &[".git/", ".dng/", "target/", "ROADMAP.md", ".ai/autopilot/"];

#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    /// Every edit applied (false if any failed: then nothing was written).
    pub ok: bool,
    pub applied: Vec<String>,
    pub errors: Vec<String>,
    /// Files written.
    pub files: Vec<String>,
    /// Results of `repo.*` calls, ready to show to the model.
    pub reads: String,
    pub edit_count: usize,
    pub read_count: usize,
}

/// The LAST fenced code block (```dng, ``` ...): models that think aloud quote the prompt's
/// example block first and give their answer last. The whole text if there is no block.
pub fn extract_block(reply: &str) -> &str {
    let reply = match reply.rfind("</think>") {
        Some(i) => &reply[i + 8..],
        None => reply,
    };
    // Fences at line starts; pair them up and take the last complete pair.
    let mut fences = Vec::new();
    let mut pos = 0;
    while let Some(rel) = reply[pos..].find("```") {
        let at = pos + rel;
        if at == 0 || reply.as_bytes()[at - 1] == b'\n' {
            fences.push(at);
        }
        pos = at + 3;
    }
    if fences.len() >= 2 {
        let (open, close) = if fences.len() % 2 == 0 { (fences[fences.len() - 2], fences[fences.len() - 1]) } else { (fences[fences.len() - 3], fences[fences.len() - 2]) };
        let body_start = reply[open..].find('\n').map(|n| open + n + 1).unwrap_or(reply.len()).min(close);
        return &reply[body_start..close];
    }
    first_block(reply)
}

/// The first fenced block (or everything after an unclosed fence).
fn first_block(reply: &str) -> &str {
    // Skip a <think> section some models emit before the answer.
    let reply = match reply.rfind("</think>") {
        Some(i) => &reply[i + 8..],
        None => reply,
    };
    if let Some(start) = reply.find("```") {
        let body_start = reply[start..].find('\n').map(|n| start + n + 1).unwrap_or(reply.len());
        // The closing fence is a line starting with ``` (code may contain ``` inside raw strings
        // only rarely; accept the risk and take the first fence at a line start).
        let mut pos = body_start;
        while let Some(rel) = reply[pos..].find("```") {
            let at = pos + rel;
            if at == 0 || reply.as_bytes()[at - 1] == b'\n' {
                return &reply[body_start..at];
            }
            pos = at + 3;
        }
        return &reply[body_start..];
    }
    reply
}

/// Parses every `repo.x(...)` / `edit.x(...)` call of a block.
pub fn parse_calls(src: &str) -> Result<Vec<Call>> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut calls = Vec::new();
    while i < b.len() {
        match b[i] {
            b'#' => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' | b'\'' => {
                let (_, next) = parse_string(src, i)?;
                i = next;
            }
            b'r' if matches!(b.get(i + 1), Some(b'"') | Some(b'#')) && !ident_before(b, i) => {
                let (_, next) = parse_string(src, i)?;
                i = next;
            }
            _ if !ident_before(b, i) && src.get(i..i + 5).map_or(false, |s| s == "repo." || s == "edit.") => {
                let module = &src[i..i + 4];
                let name_start = i + 5;
                let mut j = name_start;
                while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                    j += 1;
                }
                let name = &src[name_start..j];
                let mut k = j;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                if name.is_empty() || b.get(k) != Some(&b'(') {
                    i = j.max(i + 1);
                    continue;
                }
                let line = src[..i].matches('\n').count() + 1;
                let (args, next) = parse_args(src, k + 1).map_err(|e| anyhow::anyhow!("line {line}: {module}.{name}: {e}"))?;
                calls.push(Call { module: module.to_string(), name: name.to_string(), args, line });
                i = next;
            }
            _ => i += 1,
        }
    }
    Ok(calls)
}

fn ident_before(b: &[u8], i: usize) -> bool {
    i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.')
}

/// Arguments after `(` up to the matching `)`; returns the index after `)`.
fn parse_args(src: &str, mut i: usize) -> Result<(Vec<Arg>, usize)> {
    let b = src.as_bytes();
    let mut args = Vec::new();
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b',') {
            i += 1;
        }
        // `path='a.rs'`: keyword names are dropped and values taken in order (models write them
        // in the documented order).
        let mut j = i;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
            j += 1;
        }
        if j > i && !b[i].is_ascii_digit() {
            let mut k = j;
            while k < b.len() && b[k] == b' ' {
                k += 1;
            }
            if b.get(k) == Some(&b'=') && b.get(k + 1) != Some(&b'=') {
                i = k + 1;
                while i < b.len() && b[i] == b' ' {
                    i += 1;
                }
            }
        }
        if i >= b.len() {
            bail!("missing `)`");
        }
        match b[i] {
            b')' => return Ok((args, i + 1)),
            b'"' | b'\'' | b'r' | b'f' => {
                // Keyword argument names are not supported, but `f"..."` is read as a plain string.
                let start = if b[i] == b'f' && matches!(b.get(i + 1), Some(b'"') | Some(b'\'')) { i + 1 } else { i };
                if b[start] == b'r' && !matches!(b.get(start + 1), Some(b'"') | Some(b'#')) {
                    bail!("unexpected `{}`", &src[i..(i + 12).min(src.len())].lines().next().unwrap_or(""));
                }
                let (s, next) = parse_string(src, start)?;
                args.push(Arg::Str(s));
                i = next;
            }
            c if c == b'-' || c.is_ascii_digit() => {
                let start = i;
                i += 1;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
                args.push(Arg::Int(src[start..i].parse()?));
            }
            _ => {
                let snippet: String = src[i..].chars().take(20).collect();
                // Usually a raw string closed early by a `"#` inside the text (nested r#"..."#).
                bail!("arguments must be strings or integers, found `{snippet}`; if the text contains `\"#`, wrap it in r##\"...\"## instead");
            }
        }
    }
}

/// A string literal at `i`: `r"""..."""`, `"""..."""`, `"..."`, `'...'`, and the Rust raw forms
/// models write out of habit: `r#"..."#` and `r"..."` (code inside may contain `"`).
/// Raw/triple-quoted strings drop one newline right after the opening quotes.
fn parse_string(src: &str, i: usize) -> Result<(String, usize)> {
    let raw = src.as_bytes()[i] == b'r';
    let q = if raw { i + 1 } else { i };
    let rest = &src[q..];
    if raw && rest.starts_with('#') {
        let hashes = rest.bytes().take_while(|&b| b == b'#').count();
        let Some(body) = rest[hashes..].strip_prefix('"') else { bail!("bad raw string") };
        let close = format!("\"{}", "#".repeat(hashes));
        let Some(end) = body.find(&close) else { bail!("unterminated r#\"...\"# string") };
        let s = &body[..end];
        let s = s.strip_prefix("\r\n").or_else(|| s.strip_prefix('\n')).unwrap_or(s);
        return Ok((s.to_string(), q + hashes + 1 + end + close.len()));
    }
    if raw && rest.starts_with('"') && !rest.starts_with("\"\"\"") {
        // Rust-style r"...": the code may itself contain quotes, so the string ends at the first
        // quote followed by `,` + another argument, or by `)` + end of line.
        let body = &rest[1..];
        for (n, _) in body.match_indices('"') {
            let after = body[n + 1..].trim_start_matches([' ', '\t']);
            let next_arg = after.strip_prefix(',').map(|a| a.trim_start()).is_some_and(|a| {
                a.starts_with('"') || a.starts_with("r\"") || a.starts_with("r#") || a.starts_with('\'') || a.starts_with(|c: char| c.is_ascii_digit() || c == '-')
            });
            let end_call = after.strip_prefix(')').is_some_and(|a| {
                let a = a.trim_start_matches([' ', '\t']);
                a.is_empty() || a.starts_with('\n') || a.starts_with("\r\n") || a.starts_with('#')
            });
            if next_arg || end_call {
                let s = &body[..n];
                let s = s.strip_prefix("\r\n").or_else(|| s.strip_prefix('\n')).unwrap_or(s);
                return Ok((s.to_string(), q + 1 + n + 1));
            }
        }
        bail!("unterminated r\"...\" string (use r\"\"\"...\"\"\")");
    }
    for delim in ["\"\"\"", "'''"] {
        if let Some(body) = rest.strip_prefix(delim) {
            let Some(end) = body.find(delim) else { bail!("unterminated {delim} string") };
            let mut s = &body[..end];
            s = s.strip_prefix("\r\n").or_else(|| s.strip_prefix('\n')).unwrap_or(s);
            return Ok((s.to_string(), q + delim.len() * 2 + end));
        }
    }
    let quote = rest.chars().next().unwrap_or('"');
    let mut out = String::new();
    let mut chars = rest[1..].char_indices();
    while let Some((n, c)) = chars.next() {
        if c == quote {
            return Ok((out, q + 1 + n + 1));
        }
        if c == '\\' && !raw {
            match chars.next().map(|(_, e)| e) {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('0') => out.push('\0'),
                Some(other) => out.push(other),
                None => bail!("unterminated string"),
            }
        } else {
            out.push(c);
        }
    }
    bail!("unterminated string")
}

fn str_arg(c: &Call, n: usize, what: &str) -> Result<String> {
    match c.args.get(n) {
        Some(Arg::Str(s)) => Ok(s.clone()),
        Some(Arg::Int(v)) => Ok(v.to_string()),
        None => bail!("line {}: {}.{} needs `{what}` (argument {})", c.line, c.module, c.name, n + 1),
    }
}

fn int_arg(c: &Call, n: usize, default: i64) -> i64 {
    match c.args.get(n) {
        Some(Arg::Int(v)) => *v,
        Some(Arg::Str(s)) => s.trim().parse().unwrap_or(default),
        None => default,
    }
}

/// Runs the calls of a reply. `allow_edits` false (planning) ignores `edit.*`;
/// `read_budget` caps the characters of read results.
pub fn run(paths: &WorkspacePaths, reply: &str, allow_edits: bool, read_budget: usize) -> Outcome {
    run_scoped(paths, reply, allow_edits, read_budget, &[])
}

/// Like [`run`], but edits are only allowed to `scope` files (or files under `scope` folders);
/// an empty scope allows every writable path.
pub fn run_scoped(paths: &WorkspacePaths, reply: &str, allow_edits: bool, read_budget: usize, scope: &[String]) -> Outcome {
    let mut out = Outcome::default();
    let calls = match parse_calls(extract_block(reply)) {
        Ok(c) => c,
        Err(e) => {
            out.errors.push(format!("could not parse the code block: {e}"));
            return out;
        }
    };
    let mut reads = String::new();
    for c in calls.iter().filter(|c| c.module == "repo") {
        out.read_count += 1;
        let text = match read_call(paths, c) {
            Ok(t) => t,
            Err(e) => format!("error: {e}\n"),
        };
        let header = format!("### repo.{}({})\n", c.name, describe_args(&c.args));
        if reads.len() + header.len() + text.len() > read_budget {
            reads.push_str(&format!("{header}(skipped: read budget of {read_budget} characters used up; ask for smaller ranges)\n"));
            continue;
        }
        reads.push_str(&header);
        reads.push_str(&text);
        if !text.ends_with('\n') {
            reads.push('\n');
        }
    }
    out.reads = reads;
    let edits: Vec<&Call> = calls.iter().filter(|c| c.module == "edit").collect();
    out.edit_count = edits.len();
    if !allow_edits || edits.is_empty() {
        out.ok = out.errors.is_empty();
        return out;
    }
    // Apply in memory, file by file, in order; write only if every edit succeeded.
    let mut files: BTreeMap<String, (Option<String>, String, bool)> = BTreeMap::new(); // path -> (original, current, crlf)
    for c in edits {
        match apply_edit(paths, c, &mut files, scope) {
            Ok(msg) => out.applied.push(msg),
            Err(e) => out.errors.push(format!("line {}: edit.{}: {e}", c.line, c.name)),
        }
    }
    if !out.errors.is_empty() {
        out.errors.push("nothing was written: fix the failed calls and send the whole block again".into());
        return out;
    }
    for (rel, (orig, cur, crlf)) in &files {
        if orig.as_deref() == Some(cur.as_str()) {
            continue;
        }
        let full = paths.root.join(rel);
        if let Some(parent) = full.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let text = if *crlf { cur.replace('\n', "\r\n") } else { cur.clone() };
        if let Err(e) = fs::write(&full, text) {
            out.errors.push(format!("write {rel}: {e}"));
        } else {
            out.files.push(rel.clone());
        }
    }
    out.ok = out.errors.is_empty();
    out
}

fn describe_args(args: &[Arg]) -> String {
    args.iter()
        .map(|a| match a {
            Arg::Int(v) => v.to_string(),
            Arg::Str(s) if s.len() <= 60 && !s.contains('\n') => format!("{s:?}"),
            Arg::Str(s) => format!("<{} chars>", s.len()),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn read_call(paths: &WorkspacePaths, c: &Call) -> Result<String> {
    match c.name.as_str() {
        "read" => {
            let path = str_arg(c, 0, "path")?;
            let start = int_arg(c, 1, 1).max(1) as usize;
            let end = int_arg(c, 2, start as i64 + 119).max(start as i64) as usize;
            let end = end.min(start + 249); // at most 250 lines per call
            let s = tools::read_slice(paths, &path, start, end)?;
            Ok(format!("{}\n({} lines in file)\n", s.content.trim_end(), s.total_lines))
        }
        "symbols" | "outline" => {
            let path = str_arg(c, 0, "path")?;
            Ok(outline(paths, &path)?)
        }
        "search" | "grep" => {
            let q = str_arg(c, 0, "text")?;
            let prefix = c.args.get(1).and_then(|a| if let Arg::Str(s) = a { Some(s.clone()) } else { None });
            let r = tools::code_search(paths, &q, false, prefix.as_deref(), 30)?;
            let mut s: String = r.matches.iter().map(|m| format!("{}:{}: {}\n", m.path, m.line, m.text.trim())).collect();
            if r.matches.is_empty() {
                s.push_str("(no matches)\n");
            }
            if r.truncated {
                s.push_str("(more matches omitted)\n");
            }
            Ok(s)
        }
        "tree" | "ls" => {
            let prefix = str_arg(c, 0, "path").unwrap_or_default();
            let t = tools::workspace_tree(paths, Some(&prefix), 2, 80)?;
            Ok(t.entries.join("\n") + "\n")
        }
        other => bail!("unknown repo.{other}; use repo.read(path, start, end), repo.symbols(path), repo.search(text), repo.tree(dir)"),
    }
}

/// `start`-numbered lines (`12: code`), the same form as `repo.read` results.
pub fn number_lines(text: &str, start: usize) -> String {
    text.lines().enumerate().map(|(n, l)| format!("{}: {l}\n", start + n)).collect()
}

/// Top-level definitions of a file with line numbers.
pub fn outline(paths: &WorkspacePaths, rel: &str) -> Result<String> {
    let syms = tools::file_symbols(paths, rel)?;
    if syms.is_empty() {
        return Ok("(no symbols found)\n".into());
    }
    Ok(syms.iter().map(|s| format!("{:>5}: {}\n", s.line, s.signature.trim())).collect())
}

fn check_writable(rel: &str) -> Result<()> {
    let norm = rel.replace('\\', "/");
    let norm = norm.trim_start_matches("./");
    for d in DENY_WRITE {
        if norm == d.trim_end_matches('/') || norm.starts_with(d) || norm.contains(&format!("/{d}")) {
            bail!("{rel} is protected (no writes under {d})");
        }
    }
    Ok(())
}

fn apply_edit(paths: &WorkspacePaths, c: &Call, files: &mut BTreeMap<String, (Option<String>, String, bool)>, scope: &[String]) -> Result<String> {
    let rel = str_arg(c, 0, "path")?.replace('\\', "/");
    check_writable(&rel)?;
    if !scope.is_empty() && !in_scope(&rel, scope) {
        bail!("{rel} is outside this task's scope; only these may change: {}", scope.join(", "));
    }
    let full = paths.resolve_safe_path(&rel, true)?;
    if !files.contains_key(&rel) {
        let orig = fs::read_to_string(&full).ok();
        let crlf = orig.as_deref().is_some_and(|t| t.contains("\r\n"));
        let cur = orig.as_deref().unwrap_or("").replace("\r\n", "\n");
        files.insert(rel.clone(), (orig, cur, crlf));
    }
    let entry = files.get_mut(&rel).expect("inserted");
    let exists = entry.0.is_some() || !entry.1.is_empty();
    let text = |n: usize, what: &str| str_arg(c, n, what).map(|s| s.replace("\r\n", "\n"));
    match c.name.as_str() {
        // A second create of a file made earlier in the same block continues it (models often
        // write the code and then the tests module as two creates).
        "create" if entry.0.is_none() && !entry.1.is_empty() => {
            entry.1.push_str(&ensure_newline(&text(1, "text")?));
            Ok(format!("appended to {rel} (created earlier in this block)"))
        }
        "create" | "write" => {
            if exists && c.name == "create" {
                bail!("{rel} already exists; change it with edit.replace / edit.insert_after");
            }
            entry.1 = ensure_newline(&text(1, "text")?);
            Ok(format!("created {rel}"))
        }
        "append" => {
            if !exists {
                bail!("{rel} does not exist; use edit.create");
            }
            let t = text(1, "text")?;
            if !entry.1.ends_with('\n') && !entry.1.is_empty() {
                entry.1.push('\n');
            }
            entry.1.push_str(&ensure_newline(&t));
            Ok(format!("appended to {rel}"))
        }
        "replace" | "delete" => {
            if !exists {
                bail!("{rel} does not exist");
            }
            let old = text(1, "old_text")?;
            let new = if c.name == "delete" { String::new() } else { text(2, "new_text")? };
            if new == old {
                bail!("old_text and new_text are identical, so nothing would change; write the corrected code in new_text");
            }
            let (s, e) = find_unique(&entry.1, &old)?;
            entry.1.replace_range(s..e, &new);
            Ok(format!("{} in {rel}", if c.name == "delete" { "deleted text" } else { "replaced text" }))
        }
        "insert_after" | "insert_before" => {
            if !exists {
                bail!("{rel} does not exist");
            }
            let anchor = text(1, "anchor")?;
            let t = ensure_newline(&text(2, "text")?);
            let (s, e) = find_unique(&entry.1, &anchor)?;
            let at = if c.name == "insert_after" {
                // after the line where the anchor ends
                entry.1[e..].find('\n').map(|n| e + n + 1).unwrap_or(entry.1.len())
            } else {
                entry.1[..s].rfind('\n').map(|n| n + 1).unwrap_or(0)
            };
            if at == entry.1.len() && !entry.1.ends_with('\n') {
                entry.1.push('\n');
            }
            let at = at.min(entry.1.len());
            entry.1.insert_str(at, &t);
            Ok(format!("inserted text in {rel}"))
        }
        other => bail!("unknown edit.{other}; use create, append, replace, delete, insert_after, insert_before"),
    }
}

fn in_scope(rel: &str, scope: &[String]) -> bool {
    let rel = rel.trim_start_matches("./");
    scope.iter().any(|s| {
        let s = s.trim_start_matches("./").trim_end_matches('/');
        rel == s || rel.starts_with(&format!("{s}/"))
    })
}

fn ensure_newline(s: &str) -> String {
    if s.is_empty() || s.ends_with('\n') { s.to_string() } else { format!("{s}\n") }
}

/// The byte range of `needle` in `hay`, which must occur exactly once. Falls back to a match that
/// ignores trailing spaces on each line; errors point at the closest line to help the model.
fn find_unique(hay: &str, needle: &str) -> Result<(usize, usize)> {
    if needle.trim().is_empty() {
        bail!("the anchor/old_text is empty");
    }
    let hits: Vec<usize> = hay.match_indices(needle).map(|(i, _)| i).collect();
    match hits.len() {
        1 => return Ok((hits[0], hits[0] + needle.len())),
        n if n > 1 => {
            let lines: Vec<String> = hits.iter().take(4).map(|&i| (hay[..i].matches('\n').count() + 1).to_string()).collect();
            bail!("the text matches {n} times (lines {}); add a neighbouring line so it matches once", lines.join(", "));
        }
        _ => {}
    }
    // Tolerate trailing whitespace differences, line by line.
    let want: Vec<&str> = needle.trim_matches('\n').lines().map(str::trim_end).collect();
    let have: Vec<&str> = hay.split('\n').collect();
    let mut found = Vec::new();
    if !want.is_empty() {
        for start in 0..have.len().saturating_sub(want.len() - 1) {
            if want.iter().enumerate().all(|(k, w)| have[start + k].trim_end() == *w) {
                found.push(start);
            }
        }
    }
    if found.len() == 1 {
        let s: usize = have[..found[0]].iter().map(|l| l.len() + 1).sum();
        let e: usize = s + have[found[0]..found[0] + want.len()].iter().map(|l| l.len() + 1).sum::<usize>() - 1;
        let e = if needle.ends_with('\n') { (e + 1).min(hay.len()) } else { e };
        return Ok((s, e));
    }
    // Not found: show the closest line to the first anchor line.
    let first = want.first().map(|w| w.trim()).unwrap_or("");
    let mut best = (0usize, 0usize);
    for (n, l) in have.iter().enumerate() {
        let score = common_words(l.trim(), first);
        if score > best.1 {
            best = (n, score);
        }
    }
    if best.1 > 0 {
        bail!("text not found. Closest line {}: `{}` — copy anchors exactly from the excerpts (spaces included)", best.0 + 1, have[best.0].trim_end());
    }
    bail!("text not found; copy anchors exactly from the excerpts (spaces included)")
}

fn common_words(a: &str, b: &str) -> usize {
    let bw: Vec<&str> = b.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| w.len() > 1).collect();
    a.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| w.len() > 1 && bw.contains(w)).count()
}

/// Short report of an outcome, for the model and logs.
pub fn report(o: &Outcome) -> String {
    let mut s = String::new();
    for a in &o.applied {
        s.push_str(&format!("ok: {a}\n"));
    }
    for e in &o.errors {
        s.push_str(&format!("ERROR: {e}\n"));
    }
    if o.edit_count == 0 && o.read_count == 0 {
        s.push_str("ERROR: no repo.* or edit.* calls found; answer with one ```dng block of calls\n");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> (WorkspacePaths, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("codemode-{}-{}", std::process::id(), uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/a.rs"), "fn a() {\n    let x = 1;   \n}\n\nfn b() {}\n").unwrap();
        (WorkspacePaths::discover(Some(&dir)).unwrap(), dir)
    }

    #[test]
    fn parses_calls_strings_and_ignores_the_rest() {
        let src = "import edit\n# edit.replace(\"no\")\nfn main():\n    edit.replace(\"p\", r\"\"\"\nold \"q\"\n\"\"\", 'new\\n')\n    repo.read(\"p\", 3, -1)\n    x = \"edit.create(1)\"\n";
        let calls = parse_calls(src).unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].args, vec![Arg::Str("p".into()), Arg::Str("old \"q\"\n".into()), Arg::Str("new\n".into())]);
        assert_eq!(calls[0].line, 4);
        let kw = parse_calls("edit.replace(path='a.rs', old_text='x', new_text = \"y\")").unwrap();
        assert_eq!(kw[0].args, vec![Arg::Str("a.rs".into()), Arg::Str("x".into()), Arg::Str("y".into())]);
        assert_eq!(calls[1].args[2], Arg::Int(-1));
        assert_eq!(extract_block("<think>```x```</think>text\n```dng\nrepo.tree(\"\")\n```\nbye"), "repo.tree(\"\")\n");
        let thinking = "The answer must be:\n```dng\nrepo.read(\"<file>\")\n```\nSo here it is.\n```dng\nedit.create(\"a\", \"b\")\n```\n";
        assert_eq!(extract_block(thinking), "edit.create(\"a\", \"b\")\n");
        assert_eq!(extract_block("```dng\nrepo.tree(\"\")"), "repo.tree(\"\")", "unclosed fence");
    }

    #[test]
    fn accepts_rust_raw_strings() {
        let src = "edit.create(\"a.rs\", r\"//! Parse \"Go to Line\" input.\nfn f(x: &str) -> &str { \"12,5\" }\n\")\nedit.replace(\"b.rs\", r#\"let s = \"x\";\"#, r#\"\nlet s = \"y\";\"#)\n";
        let calls = parse_calls(src).unwrap();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert_eq!(calls[0].args[1], Arg::Str("//! Parse \"Go to Line\" input.\nfn f(x: &str) -> &str { \"12,5\" }\n".into()));
        assert_eq!(calls[1].args[1], Arg::Str("let s = \"x\";".into()));
        assert_eq!(calls[1].args[2], Arg::Str("let s = \"y\";".into()));
    }

    #[test]
    fn applies_edits_atomically() {
        let (p, dir) = ws();
        // Second call fails -> nothing written.
        let bad = "```dng\nedit.replace(\"src/a.rs\", \"let x = 1;\", \"let x = 2;\")\nedit.replace(\"src/a.rs\", \"nope\", \"x\")\n```";
        let o = run(&p, bad, true, 1000);
        assert!(!o.ok && o.files.is_empty());
        assert!(fs::read_to_string(dir.join("src/a.rs")).unwrap().contains("let x = 1;"));
        // Trailing-space tolerant match, insert_after/before, create, protected path.
        let good = "```\nedit.replace(\"src/a.rs\", r\"\"\"\n    let x = 1;\n}\"\"\", r\"\"\"\n    let x = 2;\n}\"\"\")\nedit.insert_after(\"src/a.rs\", \"fn b() {}\", \"fn c() {}\")\nedit.insert_before(\"src/a.rs\", \"fn a()\", \"// top\")\nedit.create(\"src/new.rs\", \"pub fn n() {}\")\n```";
        let o = run(&p, good, true, 1000);
        assert!(o.ok, "{:?}", o.errors);
        assert_eq!(fs::read_to_string(dir.join("src/a.rs")).unwrap(), "// top\nfn a() {\n    let x = 2;\n}\n\nfn b() {}\nfn c() {}\n");
        assert_eq!(fs::read_to_string(dir.join("src/new.rs")).unwrap(), "pub fn n() {}\n");
        let o = run_scoped(&p, "edit.create(\"Cargo.toml\", \"y\")", true, 1000, &["src/a.rs".to_string(), "src/sub".to_string()]);
        assert!(o.errors[0].contains("outside this task's scope"), "{:?}", o.errors);
        assert!(in_scope("src/sub/x.rs", &["src/sub/".to_string()]) && !in_scope("src/subway.rs", &["src/sub".to_string()]));
        let o = run(&p, "edit.create(\"src/two.rs\", \"fn a() {}\")\nedit.create(\"src/two.rs\", \"fn b() {}\")", true, 1000);
        assert!(o.ok, "{:?}", o.errors);
        assert_eq!(fs::read_to_string(dir.join("src/two.rs")).unwrap(), "fn a() {}\nfn b() {}\n");
        let o = run(&p, "edit.create(\"src/two.rs\", \"again\")", true, 1000);
        assert!(o.errors[0].contains("already exists"), "existing files still refuse create");
        let o = run(&p, "edit.create(\".dng/x\", \"y\")", true, 1000);
        assert!(o.errors[0].contains("protected"));
        // Ambiguous anchor and closest-line hint.
        let o = run(&p, "edit.replace(\"src/a.rs\", \"fn \", \"x\")", true, 1000);
        assert!(o.errors[0].contains("matches"), "{:?}", o.errors);
        let o = run(&p, "edit.replace(\"src/a.rs\", \"let y = 2;\", \"x\")", true, 1000);
        assert!(o.errors[0].contains("Closest line 3"), "{:?}", o.errors);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reads_are_numbered_and_budgeted() {
        let (p, dir) = ws();
        let o = run(&p, "repo.read(\"src/a.rs\", 2, 3)\nrepo.search(\"fn b\")\nedit.create(\"src/z.rs\", \"x\")", false, 1000);
        assert!(o.reads.contains("2:     let x = 1;"), "{}", o.reads);
        assert!(o.reads.contains("src/a.rs:5: fn b() {}"), "{}", o.reads);
        assert!(!dir.join("src/z.rs").exists(), "edits are ignored when not allowed");
        let o = run(&p, "repo.read(\"src/a.rs\")", false, 10);
        assert!(o.reads.contains("budget"));
        fs::remove_dir_all(dir).unwrap();
    }
}
