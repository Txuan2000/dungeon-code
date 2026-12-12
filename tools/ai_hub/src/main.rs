mod autopilot;
mod codemode;
mod llm;
mod config;
mod db;
mod embedder;
mod gui;
mod mcp;
mod plan;
mod server;
mod skills;
mod tools;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::{Parser, Subcommand};
use serde_json::json;

use crate::config::WorkspacePaths;
use crate::db::{HubDb, KnowledgeInput};
use crate::embedder::LocalEmbedder;
use crate::mcp::HubState;

#[derive(Parser)]
#[command(
    name = "dng-ai-hub",
    version,
    about = "Shared AI agent toolkit: zero-token deterministic tools, SQLite prompt cache, local ONNX embeddings, cross-agent skills, MCP & HTTP/OpenAPI backend"
)]
struct Cli {
    /// Explicit project workspace root (auto-detected via .git/.dng if omitted)
    #[arg(long, global = true)]
    root: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize .dng/ SQLite store, config.json, bearer token, and .gitignore
    Init,
    /// Deterministic zero-token-waste code & workspace tools
    Tool {
        #[command(subcommand)]
        action: ToolCmd,
    },
    /// Local SQLite prompt & tool response cache
    Cache {
        #[command(subcommand)]
        action: CacheCmd,
    },
    /// Shared cross-agent knowledge store with FTS5 + local ONNX embeddings
    Knowledge {
        #[command(subcommand)]
        action: KnowledgeCmd,
    },
    /// Sync canonical .ai/skills and instructions to Antigravity, Claude, Codex, and GitHub Copilot
    SyncSkills,
    /// Complete ROADMAP.md unattended with small local models (plan -> review -> code -> test -> fix -> commit+push, then a PR)
    Autopilot {
        #[command(subcommand)]
        action: AutopilotCmd,
    },
    /// Code mode: apply one ```dng block of repo.*/edit.* calls (file path, or - for stdin)
    Codemode {
        file: PathBuf,
        /// Only run repo.* reads; ignore edit.* calls
        #[arg(long)]
        read_only: bool,
        #[arg(long, default_value_t = 20000)]
        read_budget: usize,
    },
    /// Log or inspect cross-agent session handoffs
    Session {
        #[command(subcommand)]
        action: SessionCmd,
    },
    /// Read, verify, and advance step-by-step plans (e.g. PLAN_UI_REWORK.md)
    Plan {
        #[command(subcommand)]
        action: PlanCmd,
    },
    /// Run MCP JSON-RPC 2.0 server over stdio
    Mcp,
    /// Run local HTTP REST + OpenAPI 3.1 + MCP Streamable HTTP server for chatbots (e.g. Gemini AI)
    Serve {
        #[arg(long)]
        host: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        /// Disable authentication checks (for local tunnels with Cloudflare Access or when Gemini uses "None" Auth)
        #[arg(long)]
        no_auth: bool,
    },
}

#[derive(Subcommand)]
enum ToolCmd {
    Tree {
        #[arg(long)]
        prefix: Option<String>,
        #[arg(long, default_value_t = 4)]
        max_depth: usize,
        #[arg(long, default_value_t = 200)]
        max_entries: usize,
    },
    Search {
        query: String,
        #[arg(long)]
        regex: bool,
        #[arg(long)]
        path_prefix: Option<String>,
        #[arg(long, default_value_t = 40)]
        max_results: usize,
    },
    Symbols {
        path: String,
    },
    ReadSlice {
        path: String,
        #[arg(long, default_value_t = 1)]
        start: usize,
        #[arg(long, default_value_t = 120)]
        end: usize,
    },
    EditExact {
        path: String,
        #[arg(long)]
        target: String,
        #[arg(long)]
        replacement: String,
    },
    GitSummary,
    Run {
        program: String,
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
}

#[derive(Subcommand)]
enum CacheCmd {
    Put {
        #[arg(long, default_value = "prompt")]
        namespace: String,
        #[arg(long, default_value = "default")]
        model: String,
        #[arg(long, default_value = "")]
        system: String,
        #[arg(long)]
        prompt: String,
        #[arg(long)]
        response: String,
        #[arg(long, default_value_t = 0)]
        tokens_saved: i64,
        #[arg(long)]
        ttl_secs: Option<i64>,
        #[arg(long = "watch")]
        watch_paths: Vec<String>,
    },
    Get {
        #[arg(long, default_value = "prompt")]
        namespace: String,
        #[arg(long, default_value = "default")]
        model: String,
        #[arg(long, default_value = "")]
        system: String,
        #[arg(long)]
        prompt: String,
    },
    Stats,
    Prune,
    Clear {
        #[arg(long)]
        namespace: Option<String>,
    },
}

#[derive(Subcommand)]
enum KnowledgeCmd {
    Add {
        #[arg(long, default_value = "decision")]
        kind: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        content: String,
        #[arg(long = "tag")]
        tags: Vec<String>,
        #[arg(long, default_value = "human")]
        agent: String,
        #[arg(long)]
        file_path: Option<String>,
        #[arg(long)]
        no_embed: bool,
    },
    Index {
        #[arg(long)]
        no_embed: bool,
    },
    Query {
        query: String,
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, default_value_t = 8)]
        limit: usize,
        #[arg(long)]
        no_embed: bool,
    },
    List {
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    Delete {
        id: String,
    },
}

#[derive(Subcommand)]
enum SessionCmd {
    Log {
        #[arg(long)]
        agent: String,
        #[arg(long)]
        summary: String,
        #[arg(long = "file")]
        files: Vec<String>,
    },
    Recent {
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
}

#[derive(clap::Args, Clone)]
struct AutopilotArgs {
    /// Only this task id (e.g. T03)
    #[arg(long)]
    task: Option<String>,
    /// Stop after this many tasks
    #[arg(long)]
    max_tasks: Option<usize>,
    /// Try blocked tasks again
    #[arg(long)]
    retry_blocked: bool,
    #[arg(long)]
    no_push: bool,
    #[arg(long)]
    no_pr: bool,
}

impl AutopilotArgs {
    fn options(&self) -> autopilot::RunOptions {
        autopilot::RunOptions { only: self.task.clone(), max_tasks: self.max_tasks, retry_blocked: self.retry_blocked, no_push: self.no_push, no_pr: self.no_pr }
    }
    fn passthrough(&self) -> Vec<String> {
        let mut v = Vec::new();
        if let Some(t) = &self.task {
            v.extend(["--task".to_string(), t.clone()]);
        }
        if let Some(m) = self.max_tasks {
            v.extend(["--max-tasks".to_string(), m.to_string()]);
        }
        for (on, flag) in [(self.retry_blocked, "--retry-blocked"), (self.no_push, "--no-push"), (self.no_pr, "--no-pr")] {
            if on {
                v.push(flag.to_string());
            }
        }
        v
    }
}

#[derive(Subcommand)]
enum AutopilotCmd {
    /// Run in the foreground until every task is done or blocked
    Run(AutopilotArgs),
    /// Run in the background (log: .dng/autopilot/run.log) and return at once
    Start(AutopilotArgs),
    /// Progress, current task, last log lines
    Status,
    /// Stop a background run (the current task is retried next time)
    Stop,
}

#[derive(Subcommand)]
enum PlanCmd {
    /// Show plan progress and list tasks
    Status {
        #[arg(long, default_value = plan::DEFAULT_PLAN_PATH)]
        plan: String,
    },
    /// Get the next pending task (or a specific task ID) and mark it in_progress
    Next {
        #[arg(long, default_value = plan::DEFAULT_PLAN_PATH)]
        plan: String,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        peek: bool,
    },
    /// Run cargo check/test verification gate
    Verify {
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        allow_warnings: bool,
    },
    /// Verify build/tests and mark a task done in the plan markdown + state file
    Complete {
        id: String,
        #[arg(long, default_value = plan::DEFAULT_PLAN_PATH)]
        plan: String,
        #[arg(long)]
        summary: Option<String>,
        #[arg(long = "file")]
        files: Vec<String>,
        #[arg(long)]
        skip_verify: bool,
        #[arg(long)]
        allow_warnings: bool,
        #[arg(long, default_value = "copilot")]
        agent: String,
    },
    /// Record a task failure/blocker reason
    Fail {
        id: String,
        #[arg(long, default_value = plan::DEFAULT_PLAN_PATH)]
        plan: String,
        #[arg(long)]
        reason: String,
    },
    /// Reset a specific task or all tasks back to pending
    Reset {
        #[arg(long, default_value = plan::DEFAULT_PLAN_PATH)]
        plan: String,
        #[arg(long)]
        id: Option<String>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = WorkspacePaths::discover(cli.root.as_deref())?;
    let token = paths.ensure_initialized()?;
    let cfg = paths.load_config()?;
    let db = Arc::new(HubDb::open(&paths.db_path)?);
    let embed_model = std::env::var("DNG_EMBED_MODEL").unwrap_or(cfg.embed_model.clone());
    let embedder = Arc::new(LocalEmbedder::new(
        &embed_model,
        paths.fastembed_cache_dir.clone(),
    ));
    let state = Arc::new(HubState {
        paths: paths.clone(),
        db: db.clone(),
        embedder: embedder.clone(),
    });

    match cli.command {
        Commands::Init => {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "workspace": paths.root,
                    "db_path": paths.db_path,
                    "config_path": paths.config_path,
                    "token_path": paths.token_path,
                    "embed_model": embed_model,
                }))?
            );
        }
        Commands::Tool { action } => match action {
            ToolCmd::Tree {
                prefix,
                max_depth,
                max_entries,
            } => {
                let res =
                    tools::workspace_tree(&paths, prefix.as_deref(), max_depth, max_entries)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            ToolCmd::Search {
                query,
                regex,
                path_prefix,
                max_results,
            } => {
                let res = tools::code_search(
                    &paths,
                    &query,
                    regex,
                    path_prefix.as_deref(),
                    max_results,
                )?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            ToolCmd::Symbols { path } => {
                let res = tools::file_symbols(&paths, &path)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            ToolCmd::ReadSlice { path, start, end } => {
                let res = tools::read_slice(&paths, &path, start, end)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            ToolCmd::EditExact {
                path,
                target,
                replacement,
            } => {
                let res = tools::edit_file_exact(&paths, &path, &target, &replacement)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            ToolCmd::GitSummary => {
                let res = tools::git_summary(&paths)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
            ToolCmd::Run { program, args } => {
                let res = tools::run_command_compact(&paths, &program, &args, 60)?;
                println!("{}", serde_json::to_string_pretty(&res)?);
            }
        },
        Commands::Cache { action } => match action {
            CacheCmd::Put {
                namespace,
                model,
                system,
                prompt,
                response,
                tokens_saved,
                ttl_secs,
                watch_paths,
            } => {
                let key = db.cache_put(
                    &paths.root,
                    &namespace,
                    &model,
                    &system,
                    &prompt,
                    &response,
                    tokens_saved,
                    ttl_secs.or(Some(cfg.default_cache_ttl_secs)),
                    &watch_paths,
                )?;
                println!("{}", serde_json::to_string_pretty(&json!({ "cache_key": key }))?);
            }
            CacheCmd::Get {
                namespace,
                model,
                system,
                prompt,
            } => {
                let entry = db.cache_get(&paths.root, &namespace, &model, &system, &prompt)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "hit": entry.is_some(),
                        "entry": entry
                    }))?
                );
            }
            CacheCmd::Stats => {
                println!("{}", serde_json::to_string_pretty(&db.stats()?)?);
            }
            CacheCmd::Prune => {
                let deleted = db.cache_prune()?;
                println!("{}", serde_json::to_string_pretty(&json!({ "pruned": deleted }))?);
            }
            CacheCmd::Clear { namespace } => {
                let deleted = db.cache_clear(namespace.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&json!({ "cleared": deleted }))?);
            }
        },
        Commands::Knowledge { action } => match action {
            KnowledgeCmd::Add {
                kind,
                title,
                content,
                tags,
                agent,
                file_path,
                no_embed,
            } => {
                let mut embedding = None;
                let mut used_model = None;
                let mut embed_warning = None;
                if !no_embed {
                    match embedder.embed_passages(&[format!("{title}\n{content}")]) {
                        Ok(mut vecs) => {
                            embedding = vecs.pop();
                            used_model = Some(embedder.model_name().to_string());
                        }
                        Err(err) => {
                            embed_warning = Some(format!("{err:#}"));
                        }
                    }
                }
                let (id, changed) = db.knowledge_upsert(
                    None,
                    KnowledgeInput {
                        kind,
                        title,
                        content,
                        tags,
                        source_agent: agent,
                        file_path,
                        line_start: None,
                        line_end: None,
                        embedding_model: used_model,
                        embedding,
                    },
                )?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "id": id,
                        "changed": changed,
                        "embed_warning": embed_warning
                    }))?
                );
            }
            KnowledgeCmd::Index { no_embed } => {
                let stats = tools::index_workspace(&paths, &db, &embedder, !no_embed)?;
                println!("{}", serde_json::to_string_pretty(&stats)?);
            }
            KnowledgeCmd::Query {
                query,
                kind,
                limit,
                no_embed,
            } => {
                let qvec = if no_embed {
                    None
                } else {
                    embedder.embed_query(&query).ok()
                };
                let hits = db.knowledge_query_hybrid(
                    &query,
                    qvec.as_deref(),
                    kind.as_deref(),
                    limit,
                )?;
                println!("{}", serde_json::to_string_pretty(&hits)?);
            }
            KnowledgeCmd::List { kind, limit } => {
                let rows = db.knowledge_list(kind.as_deref(), limit)?;
                println!("{}", serde_json::to_string_pretty(&rows)?);
            }
            KnowledgeCmd::Delete { id } => {
                let ok = db.knowledge_delete(&id)?;
                println!("{}", serde_json::to_string_pretty(&json!({ "deleted": ok }))?);
            }
        },
        Commands::SyncSkills => {
            let report = skills::sync_all_agents(&paths)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::Session { action } => match action {
            SessionCmd::Log {
                agent,
                summary,
                files,
            } => {
                let ev = db.session_log(&agent, &summary, &files)?;
                println!("{}", serde_json::to_string_pretty(&ev)?);
            }
            SessionCmd::Recent { limit } => {
                let rows = db.session_recent(limit)?;
                println!("{}", serde_json::to_string_pretty(&rows)?);
            }
        },
        Commands::Plan { action } => match action {
            PlanCmd::Status { plan } => {
                let summary = plan::plan_status(&paths, &plan)?;
                println!("{}", serde_json::to_string_pretty(&summary)?);
            }
            PlanCmd::Next { plan, id, peek } => {
                let task = plan::get_next_or_specific_task(
                    &paths,
                    &plan,
                    id.as_deref(),
                    !peek,
                )?;
                let recent_sessions = db.session_recent(3).unwrap_or_default();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "plan": plan,
                        "task": task,
                        "recent_sessions": recent_sessions,
                    }))?
                );
            }
            PlanCmd::Verify { id, allow_warnings } => {
                let report = plan::verify_task_checks(&paths, id.as_deref(), allow_warnings)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
                if !report.passed {
                    std::process::exit(1);
                }
            }
            PlanCmd::Complete {
                id,
                plan,
                summary,
                files,
                skip_verify,
                allow_warnings,
                agent,
            } => {
                let report =
                    plan::complete_task(&paths, &plan, &id, skip_verify, allow_warnings)?;
                if report.marked_done {
                    let msg = summary.unwrap_or_else(|| format!("Completed UI task {}", report.id));
                    let _ = db.session_log(&agent, &msg, &files);
                }
                println!("{}", serde_json::to_string_pretty(&report)?);
                if !report.marked_done {
                    std::process::exit(1);
                }
            }
            PlanCmd::Fail { id, plan, reason } => {
                plan::fail_task(&paths, &plan, &id, &reason)?;
                let _ = db.session_log("copilot", &format!("Failed {id}: {reason}"), &[]);
                println!("{}", serde_json::to_string_pretty(&json!({ "id": id, "status": "failed" }))?);
            }
            PlanCmd::Reset { plan, id } => {
                let count = plan::reset_tasks(&paths, &plan, id.as_deref())?;
                println!("{}", serde_json::to_string_pretty(&json!({ "reset_tasks": count }))?);
            }
        },
        Commands::Autopilot { action } => match action {
            AutopilotCmd::Run(a) => autopilot::run(&paths, &a.options())?,
            AutopilotCmd::Start(a) => {
                let pid = autopilot::start(&paths, &a.passthrough())?;
                println!("autopilot started (pid {pid}); progress: dng-ai-hub autopilot status");
            }
            AutopilotCmd::Status => print!("{}", autopilot::status(&paths)?),
            AutopilotCmd::Stop => println!("{}", if autopilot::stop(&paths)? { "stopped" } else { "not running" }),
        },
        Commands::Codemode { file, read_only, read_budget } => {
            let text = if file.as_os_str() == "-" {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)?;
                s
            } else {
                std::fs::read_to_string(&file)?
            };
            let o = codemode::run(&paths, &text, !read_only, read_budget);
            print!("{}{}", o.reads, codemode::report(&o));
            if !o.ok {
                std::process::exit(1);
            }
        }
        Commands::Mcp => {
            mcp::run_stdio_mcp(state)?;
        }
        Commands::Serve { host, port, no_auth } => {
            let h = host.unwrap_or(cfg.server_host);
            let p = port.unwrap_or(cfg.server_port);
            server::run_http_server(state, &h, p, token, no_auth).await?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embedder::{cosine_similarity, l2_normalize};
    use tempfile::TempDir;

    fn setup_workspace() -> (TempDir, WorkspacePaths, Arc<HubDb>) {
        let dir = TempDir::new().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(
            dir.path().join("sample.rs"),
            "pub struct DemoCache {\n    pub hits: usize,\n}\n\npub fn compute_score(x: i32) -> i32 {\n    x + 1\n}\n",
        )
        .unwrap();
        let paths = WorkspacePaths::discover(Some(dir.path())).unwrap();
        paths.ensure_initialized().unwrap();
        let db = Arc::new(HubDb::open(&paths.db_path).unwrap());
        (dir, paths, db)
    }

    #[test]
    fn test_prompt_cache_hit_and_file_invalidation() {
        let (_dir, paths, db) = setup_workspace();
        let key = db
            .cache_put(
                &paths.root,
                "prompt",
                "gemini-pro",
                "sys",
                "Explain   DemoCache\n",
                r#"{"answer":"cached"}"#,
                150,
                Some(3600),
                &["sample.rs".to_string()],
            )
            .unwrap();
        assert!(!key.is_empty());

        let hit = db
            .cache_get(&paths.root, "prompt", "gemini-pro", "sys", "Explain DemoCache")
            .unwrap()
            .expect("normalized prompt should hit");
        assert_eq!(hit.hit_count, 1);
        assert_eq!(hit.response_json, r#"{"answer":"cached"}"#);

        // Modify watched file -> cache should auto-invalidate.
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(paths.root.join("sample.rs"), "// modified\n").unwrap();
        let miss = db
            .cache_get(&paths.root, "prompt", "gemini-pro", "sys", "Explain DemoCache")
            .unwrap();
        assert!(miss.is_none(), "cache must invalidate when watched file changes");
    }

    #[test]
    fn test_hybrid_knowledge_fts_and_vector_rrf() {
        let (_dir, _paths, db) = setup_workspace();
        let v1 = l2_normalize(vec![1.0, 0.0, 0.0]);
        let v2 = l2_normalize(vec![0.0, 1.0, 0.0]);

        db.knowledge_upsert(
            None,
            KnowledgeInput {
                kind: "decision".into(),
                title: "SQLite Cache Architecture".into(),
                content: "Use WAL mode and blake3 normalized keys for prompt caching.".into(),
                tags: vec!["sqlite".into(), "cache".into()],
                source_agent: "claude".into(),
                file_path: None,
                line_start: None,
                line_end: None,
                embedding_model: Some("test-vec".into()),
                embedding: Some(v1.clone()),
            },
        )
        .unwrap();

        db.knowledge_upsert(
            None,
            KnowledgeInput {
                kind: "decision".into(),
                title: "UI Theme Notes".into(),
                content: "Dark palette colors for terminal tabs.".into(),
                tags: vec!["ui".into()],
                source_agent: "copilot".into(),
                file_path: None,
                line_start: None,
                line_end: None,
                embedding_model: Some("test-vec".into()),
                embedding: Some(v2),
            },
        )
        .unwrap();

        let qv = l2_normalize(vec![0.99, 0.01, 0.0]);
        let hits = db
            .knowledge_query_hybrid("sqlite prompt cache", Some(&qv), None, 5)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "SQLite Cache Architecture");
        assert_eq!(hits[0].match_mode, "hybrid");
        assert!(cosine_similarity(&v1, &qv) > 0.9);
    }

    #[test]
    fn test_deterministic_tools_and_path_safety() {
        let (_dir, paths, _db) = setup_workspace();
        assert!(paths.resolve_safe_path("../secret.txt", false).is_err());
        assert!(paths.resolve_safe_path(".dng/server_token", false).is_err());

        let syms = tools::file_symbols(&paths, "sample.rs").unwrap();
        assert_eq!(syms.len(), 2);
        assert_eq!(syms[0].name, "DemoCache");
        assert_eq!(syms[1].name, "compute_score");

        let edit = tools::edit_file_exact(&paths, "sample.rs", "x + 1", "x + 2").unwrap();
        assert_eq!(edit.replacements, 1);

        let search = tools::code_search(&paths, "x + 2", false, None, 10).unwrap();
        assert_eq!(search.matches.len(), 1);
        assert_eq!(search.matches[0].line, 6);
    }

    #[test]
    fn test_mcp_jsonrpc_and_openapi() {
        let (_dir, paths, db) = setup_workspace();
        let embedder = Arc::new(LocalEmbedder::new(
            "multilingual-e5-small",
            paths.fastembed_cache_dir.clone(),
        ));
        let state = HubState {
            paths,
            db,
            embedder,
        };
        let list_resp = mcp::handle_jsonrpc(
            &state,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
        )
        .unwrap();
        let tools = list_resp["result"]["tools"].as_array().unwrap();
        assert!(tools.len() >= 14);

        let call_resp = mcp::handle_jsonrpc(
            &state,
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "dng_symbols",
                    "arguments": { "path": "sample.rs" }
                }
            }),
        )
        .unwrap();
        assert_eq!(call_resp["result"]["isError"], false);

        let spec = server::build_openapi_spec("http://127.0.0.1:48721");
        assert_eq!(spec["openapi"], "3.1.0");
        assert!(spec["paths"]["/api/v1/tools/search"].is_object());
    }
}
