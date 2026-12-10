use std::collections::BTreeSet;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use ignore::WalkBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::config::WorkspacePaths;
use crate::db::{HubDb, KnowledgeInput};
use crate::embedder::LocalEmbedder;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeOutput {
    pub root: String,
    pub entries: Vec<String>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchMatch {
    pub path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchOutput {
    pub query: String,
    pub matches: Vec<SearchMatch>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolEntry {
    pub kind: String,
    pub name: String,
    pub line: usize,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadSliceOutput {
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub total_lines: usize,
    pub content: String,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditOutput {
    pub path: String,
    pub replacements: usize,
    pub line_delta: isize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandOutput {
    pub program: String,
    pub args: Vec<String>,
    pub exit_code: i32,
    pub summary_lines: Vec<String>,
    pub total_lines: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexStats {
    pub files_scanned: usize,
    pub chunks_indexed: usize,
    pub chunks_skipped_unchanged: usize,
    pub embedded_with_model: Option<String>,
    pub embed_warning: Option<String>,
}

pub fn workspace_tree(
    paths: &WorkspacePaths,
    prefix: Option<&str>,
    max_depth: usize,
    max_entries: usize,
) -> Result<TreeOutput> {
    let base = match prefix {
        Some(p) if !p.trim().is_empty() => paths.resolve_safe_path(p, false)?,
        _ => paths.root.clone(),
    };

    let mut builder = WalkBuilder::new(&base);
    builder
        .hidden(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .max_depth(Some(max_depth))
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git"
                && name != "target"
                && name != ".dng"
                && name != ".fastembed_cache"
                && name != "node_modules"
        });

    let mut entries = Vec::new();
    let mut truncated = false;
    for result in builder.build() {
        let Ok(entry) = result else { continue };
        if entry.path() == base {
            continue;
        }
        let rel = paths.relative_display(entry.path());
        let suffix = if entry.file_type().is_some_and(|ft| ft.is_dir()) {
            "/"
        } else {
            ""
        };
        entries.push(format!("{rel}{suffix}"));
        if entries.len() >= max_entries {
            truncated = true;
            break;
        }
    }
    entries.sort();
    Ok(TreeOutput {
        root: paths.relative_display(&base),
        entries,
        truncated,
    })
}

pub fn code_search(
    paths: &WorkspacePaths,
    query: &str,
    use_regex: bool,
    path_prefix: Option<&str>,
    max_results: usize,
) -> Result<SearchOutput> {
    if query.trim().is_empty() {
        bail!("search query cannot be empty");
    }
    let compiled = if use_regex {
        Some(Regex::new(query).with_context(|| format!("invalid regex '{query}'"))?)
    } else {
        None
    };

    let base = match path_prefix {
        Some(p) if !p.trim().is_empty() => paths.resolve_safe_path(p, false)?,
        _ => paths.root.clone(),
    };

    let mut builder = WalkBuilder::new(&base);
    builder
        .hidden(true)
        .git_ignore(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git"
                && name != "target"
                && name != ".dng"
                && name != ".fastembed_cache"
                && name != "node_modules"
        });

    let mut matches = Vec::new();
    let mut truncated = false;

    'walk: for result in builder.build() {
        let Ok(entry) = result else { continue };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() > 1_048_576 {
            continue;
        }
        let Ok(file) = fs::File::open(entry.path()) else {
            continue;
        };
        let reader = BufReader::new(file);
        let rel = paths.relative_display(entry.path());

        for (idx, line_res) in reader.lines().enumerate() {
            let Ok(line) = line_res else { break };
            let hit = match &compiled {
                Some(re) => re.is_match(&line),
                None => line.contains(query),
            };
            if hit {
                let trimmed = line.trim();
                let snippet = if trimmed.chars().count() > 180 {
                    let s: String = trimmed.chars().take(177).collect();
                    format!("{s}...")
                } else {
                    trimmed.to_string()
                };
                matches.push(SearchMatch {
                    path: rel.clone(),
                    line: idx + 1,
                    text: snippet,
                });
                if matches.len() >= max_results {
                    truncated = true;
                    break 'walk;
                }
            }
        }
    }

    Ok(SearchOutput {
        query: query.to_string(),
        matches,
        truncated,
    })
}

pub fn file_symbols(paths: &WorkspacePaths, rel_path: &str) -> Result<Vec<SymbolEntry>> {
    let full = paths.resolve_safe_path(rel_path, false)?;
    let content = fs::read_to_string(&full)
        .with_context(|| format!("read {}", full.display()))?;
    let ext = full
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let rust_re = Regex::new(
        r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(fn|struct|enum|trait|impl|mod|type|const)\s+([A-Za-z0-9_<>:]+)",
    )?;
    let ts_re = Regex::new(
        r"^\s*(?:export\s+(?:default\s+)?)?(?:async\s+)?(function|class|interface|type|enum|const)\s+([A-Za-z0-9_]+)",
    )?;
    let py_re = Regex::new(r"^\s*(?:async\s+)?(def|class)\s+([A-Za-z0-9_]+)")?;
    let md_re = Regex::new(r"^(#{1,4})\s+(.+)$")?;
    let toml_re = Regex::new(r"^\[([^\]]+)\]\s*$")?;

    let mut symbols = Vec::new();
    for (idx, line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim();
        match ext.as_str() {
            "rs" => {
                if let Some(cap) = rust_re.captures(line) {
                    symbols.push(SymbolEntry {
                        kind: cap[1].to_string(),
                        name: cap[2].to_string(),
                        line: line_no,
                        signature: truncate_str(trimmed, 120),
                    });
                }
            }
            "ts" | "tsx" | "js" | "jsx" => {
                if let Some(cap) = ts_re.captures(line) {
                    symbols.push(SymbolEntry {
                        kind: cap[1].to_string(),
                        name: cap[2].to_string(),
                        line: line_no,
                        signature: truncate_str(trimmed, 120),
                    });
                }
            }
            "py" => {
                if let Some(cap) = py_re.captures(line) {
                    symbols.push(SymbolEntry {
                        kind: cap[1].to_string(),
                        name: cap[2].to_string(),
                        line: line_no,
                        signature: truncate_str(trimmed, 120),
                    });
                }
            }
            "md" => {
                if let Some(cap) = md_re.captures(trimmed) {
                    symbols.push(SymbolEntry {
                        kind: format!("h{}", cap[1].len()),
                        name: cap[2].trim().to_string(),
                        line: line_no,
                        signature: truncate_str(trimmed, 120),
                    });
                }
            }
            "toml" => {
                if let Some(cap) = toml_re.captures(trimmed) {
                    symbols.push(SymbolEntry {
                        kind: "section".to_string(),
                        name: cap[1].trim().to_string(),
                        line: line_no,
                        signature: truncate_str(trimmed, 120),
                    });
                }
            }
            _ => {}
        }
    }
    Ok(symbols)
}

pub fn read_slice(
    paths: &WorkspacePaths,
    rel_path: &str,
    start_line: usize,
    end_line: usize,
) -> Result<ReadSliceOutput> {
    let full = paths.resolve_safe_path(rel_path, false)?;
    let raw = fs::read_to_string(&full)
        .with_context(|| format!("read {}", full.display()))?;
    let lines: Vec<&str> = raw.lines().collect();
    let total_lines = lines.len();
    let start = start_line.max(1);
    let capped_end = end_line.max(start).min(start + 400).min(total_lines.max(1));

    let mut out = String::new();
    if total_lines > 0 && start <= total_lines {
        for i in start..=capped_end {
            out.push_str(&format!("{i}: {}\n", lines[i - 1]));
        }
    }
    Ok(ReadSliceOutput {
        path: paths.relative_display(&full),
        start_line: start,
        end_line: capped_end.min(total_lines),
        total_lines,
        content: out,
        truncated: capped_end < total_lines,
    })
}

pub fn write_file_safe(
    paths: &WorkspacePaths,
    rel_path: &str,
    content: &str,
    overwrite: bool,
) -> Result<String> {
    let full = paths.resolve_safe_path(rel_path, true)?;
    if full.exists() && !overwrite {
        bail!("file already exists and overwrite=false: {rel_path}");
    }
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&full, content).with_context(|| format!("write {}", full.display()))?;
    Ok(paths.relative_display(&full))
}

pub fn edit_file_exact(
    paths: &WorkspacePaths,
    rel_path: &str,
    target: &str,
    replacement: &str,
) -> Result<EditOutput> {
    if target.is_empty() {
        bail!("target cannot be empty");
    }
    let full = paths.resolve_safe_path(rel_path, true)?;
    let content = fs::read_to_string(&full)
        .with_context(|| format!("read {}", full.display()))?;
    let count = content.matches(target).count();
    if count == 0 {
        bail!("target snippet not found in {rel_path}");
    }
    if count > 1 {
        bail!("target snippet matched {count} times in {rel_path}; provide more surrounding context");
    }
    let updated = content.replacen(target, replacement, 1);
    let old_lines = content.lines().count() as isize;
    let new_lines = updated.lines().count() as isize;
    fs::write(&full, updated)?;
    Ok(EditOutput {
        path: paths.relative_display(&full),
        replacements: 1,
        line_delta: new_lines - old_lines,
    })
}

pub fn git_summary(paths: &WorkspacePaths) -> Result<serde_json::Value> {
    let branch = run_raw(&paths.root, "git", &["branch", "--show-current"])?;
    let status = run_raw(&paths.root, "git", &["status", "--short"])?;
    let log = run_raw(&paths.root, "git", &["log", "-n", "5", "--oneline"])?;
    Ok(serde_json::json!({
        "branch": branch.trim(),
        "status": status.lines().take(50).collect::<Vec<_>>(),
        "recent_commits": log.lines().collect::<Vec<_>>(),
    }))
}

pub fn run_command_compact(
    paths: &WorkspacePaths,
    program: &str,
    args: &[String],
    _timeout_secs: u64,
) -> Result<CommandOutput> {
    let allowed = ["cargo", "rustc", "git", "rg", "python", "node", "pnpm"];
    if !allowed.contains(&program) {
        bail!(
            "program '{program}' is not in allowlist ({})",
            allowed.join(", ")
        );
    }

    let output = Command::new(program)
        .args(args)
        .current_dir(&paths.root)
        .output()
        .with_context(|| format!("execute {program}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let mut combined = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }

    let all_lines: Vec<&str> = combined.lines().collect();
    let total_lines = all_lines.len();
    let summary_lines = compact_output_lines(&all_lines, 60);

    Ok(CommandOutput {
        program: program.to_string(),
        args: args.to_vec(),
        exit_code,
        summary_lines,
        total_lines,
    })
}

pub fn index_workspace(
    paths: &WorkspacePaths,
    db: &HubDb,
    embedder: &LocalEmbedder,
    use_embed: bool,
) -> Result<IndexStats> {
    let mut builder = WalkBuilder::new(&paths.root);
    builder
        .hidden(true)
        .git_ignore(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git"
                && name != "target"
                && name != ".dng"
                && name != ".fastembed_cache"
                && name != "node_modules"
        });

    let exts: BTreeSet<&str> = ["rs", "md", "toml", "ts", "tsx", "js", "py", "json"]
        .into_iter()
        .collect();

    struct PendingChunk {
        kind: String,
        title: String,
        content: String,
        file_path: String,
        line_start: i64,
        line_end: i64,
        tags: Vec<String>,
    }

    let mut files_scanned = 0usize;
    let mut pending: Vec<PendingChunk> = Vec::new();

    for result in builder.build() {
        let Ok(entry) = result else { continue };
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        let rel = paths.relative_display(entry.path());
        // Skip generated agent mirror directories so canonical `.ai/skills/` is indexed once.
        if rel.starts_with(".claude/skills/")
            || rel.starts_with(".github/skills/")
            || rel.starts_with(".agents/skills/")
        {
            continue;
        }
        let ext = entry
            .path()
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !exts.contains(ext.as_str()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.len() > 512_000 {
            continue;
        }
        let Ok(raw) = fs::read_to_string(entry.path()) else {
            continue;
        };
        files_scanned += 1;

        let kind = if ext == "md" {
            "doc_chunk"
        } else {
            "code_chunk"
        };
        let _ = db.knowledge_delete_for_file(kind, &rel);

        let lines: Vec<&str> = raw.lines().collect();
        if lines.is_empty() {
            continue;
        }
        let chunk_size = 60usize;
        let step = 48usize;
        let mut start = 0usize;
        while start < lines.len() {
            let end = (start + chunk_size).min(lines.len());
            let body = lines[start..end].join("\n");
            if !body.trim().is_empty() {
                pending.push(PendingChunk {
                    kind: kind.to_string(),
                    title: format!("{rel}:{}-{}", start + 1, end),
                    content: body,
                    file_path: rel.clone(),
                    line_start: (start + 1) as i64,
                    line_end: end as i64,
                    tags: vec![ext.clone(), "indexed".to_string()],
                });
            }
            if end == lines.len() {
                break;
            }
            start += step;
        }
    }

    let mut embed_warning = None;
    let mut embedded_model = None;
    let mut embeddings: Vec<Option<Vec<f32>>> = vec![None; pending.len()];

    if use_embed && !pending.is_empty() {
        let texts: Vec<String> = pending
            .iter()
            .map(|c| format!("{}\n{}", c.title, c.content))
            .collect();
        match embedder.embed_passages(&texts) {
            Ok(vecs) => {
                embedded_model = Some(embedder.model_name().to_string());
                for (i, v) in vecs.into_iter().enumerate() {
                    if i < embeddings.len() {
                        embeddings[i] = Some(v);
                    }
                }
            }
            Err(err) => {
                embed_warning = Some(format!(
                    "embedding skipped (FTS5 still active): {err:#}"
                ));
            }
        }
    }

    let mut chunks_indexed = 0usize;
    let mut chunks_skipped_unchanged = 0usize;
    for (chunk, emb) in pending.into_iter().zip(embeddings.into_iter()) {
        let (_id, changed) = db.knowledge_upsert(
            None,
            KnowledgeInput {
                kind: chunk.kind,
                title: chunk.title,
                content: chunk.content,
                tags: chunk.tags,
                source_agent: "indexer".to_string(),
                file_path: Some(chunk.file_path),
                line_start: Some(chunk.line_start),
                line_end: Some(chunk.line_end),
                embedding_model: embedded_model.clone(),
                embedding: emb,
            },
        )?;
        if changed {
            chunks_indexed += 1;
        } else {
            chunks_skipped_unchanged += 1;
        }
    }

    Ok(IndexStats {
        files_scanned,
        chunks_indexed,
        chunks_skipped_unchanged,
        embedded_with_model: embedded_model,
        embed_warning,
    })
}

fn run_raw(cwd: &Path, program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .output()
        .with_context(|| format!("run {program}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn compact_output_lines(lines: &[&str], limit: usize) -> Vec<String> {
    if lines.len() <= limit {
        return lines.iter().map(|s| s.to_string()).collect();
    }
    let mut selected = Vec::new();
    for &line in lines {
        let lower = line.to_lowercase();
        if lower.contains("error")
            || lower.contains("warning:")
            || lower.contains("failed")
            || lower.contains("test result:")
            || lower.starts_with("-->")
        {
            selected.push(line.to_string());
            if selected.len() >= limit - 10 {
                break;
            }
        }
    }
    if selected.is_empty() {
        let head = limit / 2;
        let tail = limit - head - 1;
        for &l in &lines[..head] {
            selected.push(l.to_string());
        }
        selected.push(format!("... ({} lines omitted) ...", lines.len() - head - tail));
        for &l in &lines[lines.len() - tail..] {
            selected.push(l.to_string());
        }
    } else {
        for &l in &lines[lines.len().saturating_sub(10)..] {
            let s = l.to_string();
            if !selected.contains(&s) {
                selected.push(s);
            }
        }
    }
    selected
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let prefix: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{prefix}...")
    }
}

#[allow(dead_code)]
fn _keep_duration_used(_: Duration) {}
