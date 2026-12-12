use std::io::{self, BufRead, Write};
use std::sync::Arc;

use anyhow::Result;
use serde_json::{Value, json};

use crate::config::WorkspacePaths;
use crate::db::{HubDb, KnowledgeInput};
use crate::embedder::LocalEmbedder;
use crate::gui;
use crate::plan;
use crate::tools;

#[derive(Clone)]
pub struct HubState {
    pub paths: WorkspacePaths,
    pub db: Arc<HubDb>,
    pub embedder: Arc<LocalEmbedder>,
}

pub fn run_stdio_mcp(state: Arc<HubState>) -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                });
                writeln!(out, "{}", serde_json::to_string(&err_resp)?)?;
                out.flush()?;
                continue;
            }
        };

        if let Some(resp) = handle_jsonrpc(&state, req) {
            writeln!(out, "{}", serde_json::to_string(&resp)?)?;
            out.flush()?;
        }
    }
    Ok(())
}

pub fn handle_jsonrpc(state: &HubState, req: Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    if method == "notifications/initialized" || id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let result: Result<Value> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": { "listChanged": false }
            },
            "serverInfo": {
                "name": "dng-ai-hub",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": mcp_tool_definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match execute_tool(state, name, args) {
                Ok(val) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": serde_json::to_string(&val).unwrap_or_default()
                    }],
                    "isError": false
                })),
                Err(err) => Ok(json!({
                    "content": [{
                        "type": "text",
                        "text": format!("ERROR: {err:#}")
                    }],
                    "isError": true
                })),
            }
        }
        _ => {
            return id.map(|req_id| {
                json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "error": { "code": -32601, "message": format!("Method not found: {method}") }
                })
            });
        }
    };

    let req_id = id?;
    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": req_id, "result": res }),
        Err(err) => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": { "code": -32603, "message": format!("{err:#}") }
        }),
    })
}

pub fn execute_tool(state: &HubState, name: &str, args: Value) -> Result<Value> {
    match name {
        "dng_tree" => {
            let prefix = args.get("prefix").and_then(|v| v.as_str());
            let max_depth = args.get("max_depth").and_then(|v| v.as_u64()).unwrap_or(4) as usize;
            let max_entries = args.get("max_entries").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
            Ok(serde_json::to_value(tools::workspace_tree(
                &state.paths,
                prefix,
                max_depth,
                max_entries,
            )?)?)
        }
        "dng_search" => {
            let query = str_arg(&args, "query")?;
            let regex = args.get("regex").and_then(|v| v.as_bool()).unwrap_or(false);
            let path_prefix = args.get("path_prefix").and_then(|v| v.as_str());
            let max_results = args.get("max_results").and_then(|v| v.as_u64()).unwrap_or(40) as usize;
            Ok(serde_json::to_value(tools::code_search(
                &state.paths,
                query,
                regex,
                path_prefix,
                max_results,
            )?)?)
        }
        "dng_symbols" => {
            let path = str_arg(&args, "path")?;
            Ok(serde_json::to_value(tools::file_symbols(&state.paths, path)?)?)
        }
        "dng_read_slice" => {
            let path = str_arg(&args, "path")?;
            let start = args.get("start_line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let end = args.get("end_line").and_then(|v| v.as_u64()).unwrap_or(120) as usize;
            Ok(serde_json::to_value(tools::read_slice(&state.paths, path, start, end)?)?)
        }
        "dng_edit_exact" => {
            let path = str_arg(&args, "path")?;
            let target = str_arg(&args, "target")?;
            let replacement = str_arg(&args, "replacement")?;
            Ok(serde_json::to_value(tools::edit_file_exact(
                &state.paths,
                path,
                target,
                replacement,
            )?)?)
        }
        "dng_write_file" => {
            let path = str_arg(&args, "path")?;
            let content = str_arg(&args, "content")?;
            let overwrite = args.get("overwrite").and_then(|v| v.as_bool()).unwrap_or(false);
            let written = tools::write_file_safe(&state.paths, path, content, overwrite)?;
            Ok(json!({ "written": written }))
        }
        "dng_git_summary" => tools::git_summary(&state.paths),
        "dng_run_check" => {
            let program = str_arg(&args, "program")?;
            let cmd_args: Vec<String> = args
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Ok(serde_json::to_value(tools::run_command_compact(
                &state.paths,
                program,
                &cmd_args,
                60,
            )?)?)
        }
        "dng_cache_get" => {
            let namespace = args.get("namespace").and_then(|v| v.as_str()).unwrap_or("prompt");
            let model = args.get("model").and_then(|v| v.as_str()).unwrap_or("default");
            let system_prompt = args.get("system_prompt").and_then(|v| v.as_str()).unwrap_or("");
            let prompt = str_arg(&args, "prompt")?;
            let hit = state.db.cache_get(
                &state.paths.root,
                namespace,
                model,
                system_prompt,
                prompt,
            )?;
            Ok(json!({ "hit": hit.is_some(), "entry": hit }))
        }
        "dng_cache_put" => {
            let namespace = args.get("namespace").and_then(|v| v.as_str()).unwrap_or("prompt");
            let model = args.get("model").and_then(|v| v.as_str()).unwrap_or("default");
            let system_prompt = args.get("system_prompt").and_then(|v| v.as_str()).unwrap_or("");
            let prompt = str_arg(&args, "prompt")?;
            let response_json = str_arg(&args, "response_json")?;
            let tokens_saved = args.get("tokens_saved").and_then(|v| v.as_i64()).unwrap_or(0);
            let ttl_secs = args.get("ttl_secs").and_then(|v| v.as_i64());
            let watch_paths: Vec<String> = args
                .get("watch_paths")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let key = state.db.cache_put(
                &state.paths.root,
                namespace,
                model,
                system_prompt,
                prompt,
                response_json,
                tokens_saved,
                ttl_secs,
                &watch_paths,
            )?;
            Ok(json!({ "cache_key": key }))
        }
        "dng_knowledge_add" => {
            let kind = args.get("kind").and_then(|v| v.as_str()).unwrap_or("decision");
            let title = str_arg(&args, "title")?;
            let content = str_arg(&args, "content")?;
            let source_agent = args.get("source_agent").and_then(|v| v.as_str()).unwrap_or("agent");
            let file_path = args.get("file_path").and_then(|v| v.as_str()).map(str::to_string);
            let tags: Vec<String> = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let use_embed = args.get("embed").and_then(|v| v.as_bool()).unwrap_or(true);
            let mut embedding = None;
            let mut embed_model = None;
            if use_embed
                && let Ok(mut vecs) = state
                    .embedder
                    .embed_passages(&[format!("{title}\n{content}")])
            {
                embedding = vecs.pop();
                embed_model = Some(state.embedder.model_name().to_string());
            }
            let (id, changed) = state.db.knowledge_upsert(
                None,
                KnowledgeInput {
                    kind: kind.to_string(),
                    title: title.to_string(),
                    content: content.to_string(),
                    tags,
                    source_agent: source_agent.to_string(),
                    file_path,
                    line_start: None,
                    line_end: None,
                    embedding_model: embed_model,
                    embedding,
                },
            )?;
            Ok(json!({ "id": id, "changed": changed }))
        }
        "dng_knowledge_query" => {
            let query = str_arg(&args, "query")?;
            let kind = args.get("kind").and_then(|v| v.as_str());
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
            let use_embed = args.get("embed").and_then(|v| v.as_bool()).unwrap_or(true);
            let qvec = if use_embed {
                state.embedder.embed_query(query).ok()
            } else {
                None
            };
            let hits = state.db.knowledge_query_hybrid(
                query,
                qvec.as_deref(),
                kind,
                limit,
            )?;
            Ok(serde_json::to_value(hits)?)
        }
        "dng_knowledge_index" => {
            let use_embed = args.get("embed").and_then(|v| v.as_bool()).unwrap_or(true);
            let stats = tools::index_workspace(&state.paths, &state.db, &state.embedder, use_embed)?;
            Ok(serde_json::to_value(stats)?)
        }
        "dng_session_log" => {
            let agent = str_arg(&args, "agent")?;
            let summary = str_arg(&args, "summary")?;
            let files: Vec<String> = args
                .get("files")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let ev = state.db.session_log(agent, summary, &files)?;
            Ok(serde_json::to_value(ev)?)
        }
        "dng_session_recent" => {
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
            Ok(serde_json::to_value(state.db.session_recent(limit)?)?)
        }
        "dng_plan_status" => {
            let plan_rel = args
                .get("plan")
                .and_then(|v| v.as_str())
                .unwrap_or(plan::DEFAULT_PLAN_PATH);
            Ok(serde_json::to_value(plan::plan_status(&state.paths, plan_rel)?)?)
        }
        "dng_plan_next" => {
            let plan_rel = args
                .get("plan")
                .and_then(|v| v.as_str())
                .unwrap_or(plan::DEFAULT_PLAN_PATH);
            let task_id = args.get("id").and_then(|v| v.as_str());
            let peek = args.get("peek").and_then(|v| v.as_bool()).unwrap_or(false);
            let task = plan::get_next_or_specific_task(&state.paths, plan_rel, task_id, !peek)?;
            let recent_sessions = state.db.session_recent(3).unwrap_or_default();
            Ok(json!({
                "plan": plan_rel,
                "task": task,
                "recent_sessions": recent_sessions,
            }))
        }
        "dng_plan_verify" => {
            let task_id = args.get("id").and_then(|v| v.as_str());
            let allow_warnings = args
                .get("allow_warnings")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            Ok(serde_json::to_value(plan::verify_task_checks(
                &state.paths,
                task_id,
                allow_warnings,
            )?)?)
        }
        "dng_plan_complete" => {
            let task_id = str_arg(&args, "id")?;
            let plan_rel = args
                .get("plan")
                .and_then(|v| v.as_str())
                .unwrap_or(plan::DEFAULT_PLAN_PATH);
            let skip_verify = args
                .get("skip_verify")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let allow_warnings = args
                .get("allow_warnings")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let agent = args
                .get("agent")
                .and_then(|v| v.as_str())
                .unwrap_or("copilot");
            let summary = args.get("summary").and_then(|v| v.as_str());
            let files: Vec<String> = args
                .get("files")
                .and_then(|v| v.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let report =
                plan::complete_task(&state.paths, plan_rel, task_id, skip_verify, allow_warnings)?;
            if report.marked_done {
                let msg = summary
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Completed UI task {}", report.id));
                let _ = state.db.session_log(agent, &msg, &files);
            }
            Ok(serde_json::to_value(report)?)
        }
        "dng_plan_fail" => {
            let task_id = str_arg(&args, "id")?;
            let reason = str_arg(&args, "reason")?;
            let plan_rel = args
                .get("plan")
                .and_then(|v| v.as_str())
                .unwrap_or(plan::DEFAULT_PLAN_PATH);
            plan::fail_task(&state.paths, plan_rel, task_id, reason)?;
            let _ = state
                .db
                .session_log("copilot", &format!("Failed {task_id}: {reason}"), &[]);
            Ok(json!({ "id": task_id, "status": "failed" }))
        }
        "dng_gui_start" => gui::start(
            &state.paths,
            gui::StartArgs {
                build: args.get("build").and_then(|v| v.as_bool()).unwrap_or(true),
                workspace: args.get("workspace").and_then(|v| v.as_str()),
                open: args.get("open").and_then(|v| v.as_str()),
                script: args.get("script").and_then(|v| v.as_str()),
                wait_ms: args.get("wait_ms").and_then(|v| v.as_u64()).unwrap_or(2500),
            },
        ),
        "dng_gui_input" => {
            let actions: Vec<gui::Action> = serde_json::from_value(args.get("actions").cloned().unwrap_or_else(|| json!([])))?;
            gui::input(&state.paths, actions)
        }
        "dng_gui_shot" => gui::shot(
            &state.paths,
            args.get("name").and_then(|v| v.as_str()),
            args.get("scale").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
            gui_region(&args),
        ),
        "dng_gui_assert" => gui::assert_baseline(
            &state.paths,
            str_arg(&args, "name")?,
            args.get("update").and_then(|v| v.as_bool()).unwrap_or(false),
            args.get("threshold_percent").and_then(|v| v.as_f64()).unwrap_or(0.5),
            args.get("scale").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32,
            gui_region(&args),
        ),
        "dng_gui_dialogs" => gui::dialogs(&state.paths, args.get("close").and_then(|v| v.as_bool()).unwrap_or(false)),
        "dng_gui_stop" => gui::stop(&state.paths),
        "dng_code_mode" => {
            let o = crate::codemode::run(
                &state.paths,
                str_arg(&args, "script")?,
                !args.get("read_only").and_then(|v| v.as_bool()).unwrap_or(false),
                args.get("read_budget").and_then(|v| v.as_u64()).unwrap_or(20000) as usize,
            );
            Ok(json!({ "ok": o.ok, "report": crate::codemode::report(&o), "reads": o.reads, "files": o.files }))
        }
        "dng_autopilot_status" => Ok(json!({ "status": crate::autopilot::status(&state.paths)? })),
        _ => anyhow::bail!("unknown tool '{name}'"),
    }
}

fn gui_region(args: &Value) -> Option<[u32; 4]> {
    let r = args.get("region")?.as_array()?;
    let v: Vec<u32> = r.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect();
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

fn str_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    args.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("missing required string argument '{key}'"))
}

pub fn mcp_tool_definitions() -> Value {
    json!([
        {
            "name": "dng_gui_start",
            "description": "Build (cargo build -p dng-app) and launch the dng-code app OFF-SCREEN and unfocused: never touches the user's mouse/keyboard. Optional scratch `workspace` folder (relative, created), `open` file, and DNG_SCRIPT `script` (e.g. \"terminal;term:ls;settings;files;commands;extensions;split;light;search:foo\").",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "build": { "type": "boolean", "default": true },
                    "workspace": { "type": "string" },
                    "open": { "type": "string" },
                    "script": { "type": "string" },
                    "wait_ms": { "type": "integer", "default": 2500 }
                }
            }
        },
        {
            "name": "dng_gui_input",
            "description": "Post input to the off-screen app window (no real cursor/keyboard use). Coordinates are in the pixel space of the last dng_gui_shot. Actions: {click:[x,y]}, {double_click:[x,y]}, {rclick:[x,y]}, {move:[x,y]}, {drag:[x1,y1,x2,y2]}, {scroll:[x,y,lines]}, {type:\"text (Unicode ok)\"}, {key:\"enter|escape|tab|backspace|delete|up|down|left|right|home|end|pageup|pagedown|space|f1..f9\"}, {wait:ms}. Ctrl/Alt shortcuts cannot be posted: use menus or the command palette.",
            "inputSchema": {
                "type": "object",
                "required": ["actions"],
                "properties": { "actions": { "type": "array", "items": { "type": "object" } } }
            }
        },
        {
            "name": "dng_gui_shot",
            "description": "Screenshot the app window to .dng/gui/shots/<name>.png (default scale 0.5 to save tokens; region [x,y,w,h] in full-size pixels crops). Returns the path to view.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "scale": { "type": "number", "default": 0.5 },
                    "region": { "type": "array", "items": { "type": "integer" } }
                }
            }
        },
        {
            "name": "dng_gui_assert",
            "description": "Token-free visual check: compare a screenshot with baseline .dng/gui/baselines/<name>.png and return pass/fail + diff_percent (writes the baseline on first run or with update=true; on failure writes .diff.png/.actual.png to inspect).",
            "inputSchema": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string" },
                    "update": { "type": "boolean", "default": false },
                    "threshold_percent": { "type": "number", "default": 0.5 },
                    "scale": { "type": "number", "default": 0.5 },
                    "region": { "type": "array", "items": { "type": "integer" } }
                }
            }
        },
        {
            "name": "dng_gui_dialogs",
            "description": "List native OS dialogs opened by the app (file pickers, message boxes); with close=true move them off-screen and cancel them so they don't disturb the user.",
            "inputSchema": { "type": "object", "properties": { "close": { "type": "boolean", "default": false } } }
        },
        {
            "name": "dng_code_mode",
            "description": "Code mode: run ONE block of calls in a single round trip. Reads: repo.read(path, start, end), repo.symbols(path), repo.search(text[, dir]), repo.tree(dir). Edits: edit.replace(path, old, new), edit.insert_after(path, anchor, text), edit.insert_before(path, anchor, text), edit.create(path, text), edit.append(path, text), edit.delete(path, old). Use raw strings r\"\"\"...\"\"\" for code. Edits are validated in memory (old/anchor must match exactly once) and written only if all succeed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "script": { "type": "string", "description": "The calls, one per line (a ```dng fenced block is fine)" },
                    "read_only": { "type": "boolean", "default": false },
                    "read_budget": { "type": "integer", "default": 20000 }
                },
                "required": ["script"]
            }
        },
        {
            "name": "dng_autopilot_status",
            "description": "Progress of the roadmap autopilot (dng-ai-hub autopilot): running or not, tasks done/blocked, current task, last log lines.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dng_gui_stop",
            "description": "Stop the app instance started by dng_gui_start (only that process).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dng_tree",
            "description": "Compact workspace directory tree respecting .gitignore (low token usage).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prefix": { "type": "string" },
                    "max_depth": { "type": "integer", "default": 4 },
                    "max_entries": { "type": "integer", "default": 200 }
                }
            }
        },
        {
            "name": "dng_search",
            "description": "Fast workspace text/regex search returning compact file:line snippets.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "regex": { "type": "boolean", "default": false },
                    "path_prefix": { "type": "string" },
                    "max_results": { "type": "integer", "default": 40 }
                }
            }
        },
        {
            "name": "dng_symbols",
            "description": "Extract structural symbols (fn, struct, enum, class, headings) with line numbers before reading whole files.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": { "path": { "type": "string" } }
            }
        },
        {
            "name": "dng_read_slice",
            "description": "Read a bounded line range [start_line..end_line] from a workspace file.",
            "inputSchema": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string" },
                    "start_line": { "type": "integer", "default": 1 },
                    "end_line": { "type": "integer", "default": 120 }
                }
            }
        },
        {
            "name": "dng_edit_exact",
            "description": "Replace an exact unique snippet in a workspace file without rewriting the whole file.",
            "inputSchema": {
                "type": "object",
                "required": ["path", "target", "replacement"],
                "properties": {
                    "path": { "type": "string" },
                    "target": { "type": "string" },
                    "replacement": { "type": "string" }
                }
            }
        },
        {
            "name": "dng_write_file",
            "description": "Create or overwrite a workspace file safely inside the project root.",
            "inputSchema": {
                "type": "object",
                "required": ["path", "content"],
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "overwrite": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "dng_git_summary",
            "description": "Compact git branch, short status, and last 5 commits.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "dng_run_check",
            "description": "Run allowlisted dev commands (cargo, rustc, git, rg, python, node, pnpm) with compact error/summary output.",
            "inputSchema": {
                "type": "object",
                "required": ["program"],
                "properties": {
                    "program": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } }
                }
            }
        },
        {
            "name": "dng_cache_get",
            "description": "Look up local SQLite prompt/tool cache entry (auto-invalidates if watched files changed).",
            "inputSchema": {
                "type": "object",
                "required": ["prompt"],
                "properties": {
                    "namespace": { "type": "string", "default": "prompt" },
                    "model": { "type": "string", "default": "default" },
                    "system_prompt": { "type": "string", "default": "" },
                    "prompt": { "type": "string" }
                }
            }
        },
        {
            "name": "dng_cache_put",
            "description": "Store prompt/tool response in local SQLite cache with optional TTL and watched files.",
            "inputSchema": {
                "type": "object",
                "required": ["prompt", "response_json"],
                "properties": {
                    "namespace": { "type": "string", "default": "prompt" },
                    "model": { "type": "string", "default": "default" },
                    "system_prompt": { "type": "string", "default": "" },
                    "prompt": { "type": "string" },
                    "response_json": { "type": "string" },
                    "tokens_saved": { "type": "integer", "default": 0 },
                    "ttl_secs": { "type": "integer" },
                    "watch_paths": { "type": "array", "items": { "type": "string" } }
                }
            }
        },
        {
            "name": "dng_knowledge_add",
            "description": "Save shared decision, convention, pattern, bugfix, or handoff into SQLite + local ONNX embedding index.",
            "inputSchema": {
                "type": "object",
                "required": ["title", "content"],
                "properties": {
                    "kind": { "type": "string", "default": "decision" },
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "source_agent": { "type": "string", "default": "agent" },
                    "file_path": { "type": "string" },
                    "embed": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "dng_knowledge_query",
            "description": "Hybrid FTS5 + local ONNX semantic search across shared agent memory and indexed project files.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "kind": { "type": "string" },
                    "limit": { "type": "integer", "default": 8 },
                    "embed": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "dng_knowledge_index",
            "description": "Incrementally index workspace code and docs into SQLite FTS5 + local ONNX vector store.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "embed": { "type": "boolean", "default": true }
                }
            }
        },
        {
            "name": "dng_session_log",
            "description": "Log a brief cross-agent session handoff summary so Antigravity/Claude/Codex/Copilot/Gemini stay aligned.",
            "inputSchema": {
                "type": "object",
                "required": ["agent", "summary"],
                "properties": {
                    "agent": { "type": "string" },
                    "summary": { "type": "string" },
                    "files": { "type": "array", "items": { "type": "string" } }
                }
            }
        },
        {
            "name": "dng_session_recent",
            "description": "Fetch recent cross-agent session handoff notes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "default": 10 }
                }
            }
        },
        {
            "name": "dng_plan_status",
            "description": "Inspect progress and task statuses of PLAN_UI_REWORK.md (or another step plan).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plan": { "type": "string", "default": "PLAN_UI_REWORK.md" }
                }
            }
        },
        {
            "name": "dng_plan_next",
            "description": "Fetch ONLY the next unfinished step (or a specific task ID) with scope, requirements, and recent session handoffs. Automatically marks it in_progress unless peek=true.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "plan": { "type": "string", "default": "PLAN_UI_REWORK.md" },
                    "id": { "type": "string" },
                    "peek": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "dng_plan_verify",
            "description": "Run cargo check and cargo test verification gate for a plan task and report compact errors/warnings.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "allow_warnings": { "type": "boolean", "default": false }
                }
            }
        },
        {
            "name": "dng_plan_complete",
            "description": "Run build/test verification gate, tick all [x] checkboxes in PLAN_UI_REWORK.md, mark task done, and record session handoff log.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "string" },
                    "plan": { "type": "string", "default": "PLAN_UI_REWORK.md" },
                    "summary": { "type": "string" },
                    "files": { "type": "array", "items": { "type": "string" } },
                    "skip_verify": { "type": "boolean", "default": false },
                    "allow_warnings": { "type": "boolean", "default": false },
                    "agent": { "type": "string", "default": "copilot" }
                }
            }
        },
        {
            "name": "dng_plan_fail",
            "description": "Mark a plan task as failed with a blocker reason and log it to session history.",
            "inputSchema": {
                "type": "object",
                "required": ["id", "reason"],
                "properties": {
                    "id": { "type": "string" },
                    "reason": { "type": "string" },
                    "plan": { "type": "string", "default": "PLAN_UI_REWORK.md" }
                }
            }
        }
    ])
}
