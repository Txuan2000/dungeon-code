use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::embedder::{cosine_similarity, decode_vec, encode_vec};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchedFileStamp {
    pub path: String,
    pub modified_nanos: u128,
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheEntry {
    pub cache_key: String,
    pub namespace: String,
    pub model: String,
    pub response_json: String,
    pub tokens_saved: i64,
    pub hit_count: i64,
    pub created_at: i64,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStats {
    pub total_entries: i64,
    pub total_hits: i64,
    pub total_tokens_saved: i64,
    pub knowledge_items: i64,
    pub embedded_items: i64,
    pub session_events: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeInput {
    pub kind: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub source_agent: String,
    pub file_path: Option<String>,
    pub line_start: Option<i64>,
    pub line_end: Option<i64>,
    pub embedding_model: Option<String>,
    pub embedding: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeRecord {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub content: String,
    pub tags: Vec<String>,
    pub source_agent: String,
    pub file_path: Option<String>,
    pub line_start: Option<i64>,
    pub line_end: Option<i64>,
    pub score: f64,
    pub match_mode: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionEvent {
    pub id: String,
    pub agent: String,
    pub summary: String,
    pub files: Vec<String>,
    pub created_at: i64,
}

pub struct HubDb {
    conn: Mutex<Connection>,
}

impl HubDb {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)
            .with_context(|| format!("open sqlite db {}", db_path.display()))?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            PRAGMA foreign_keys = ON;
            ",
        )?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        let conn = self.conn.lock().expect("db mutex");
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS prompt_cache (
                cache_key TEXT PRIMARY KEY,
                namespace TEXT NOT NULL,
                model TEXT NOT NULL,
                prompt_hash TEXT NOT NULL,
                normalized_prompt TEXT NOT NULL,
                response_json TEXT NOT NULL,
                tokens_saved INTEGER NOT NULL DEFAULT 0,
                hit_count INTEGER NOT NULL DEFAULT 0,
                watch_paths_json TEXT NOT NULL DEFAULT '[]',
                created_at INTEGER NOT NULL,
                expires_at INTEGER,
                last_hit_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_prompt_cache_exp ON prompt_cache(expires_at);

            CREATE TABLE IF NOT EXISTS knowledge_items (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                tags_json TEXT NOT NULL DEFAULT '[]',
                source_agent TEXT NOT NULL,
                file_path TEXT,
                line_start INTEGER,
                line_end INTEGER,
                content_hash TEXT NOT NULL,
                embedding_model TEXT,
                embedding BLOB,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_knowledge_kind ON knowledge_items(kind);
            CREATE INDEX IF NOT EXISTS idx_knowledge_file ON knowledge_items(file_path);
            CREATE INDEX IF NOT EXISTS idx_knowledge_hash ON knowledge_items(content_hash);

            CREATE VIRTUAL TABLE IF NOT EXISTS knowledge_fts USING fts5(
                id UNINDEXED,
                title,
                content,
                tags,
                file_path,
                tokenize = 'unicode61'
            );

            CREATE TABLE IF NOT EXISTS agent_sessions (
                id TEXT PRIMARY KEY,
                agent TEXT NOT NULL,
                summary TEXT NOT NULL,
                files_json TEXT NOT NULL DEFAULT '[]',
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_agent_sessions_created ON agent_sessions(created_at DESC);
            ",
        )?;
        Ok(())
    }

    pub fn compute_cache_key(
        namespace: &str,
        model: &str,
        system_prompt: &str,
        prompt: &str,
    ) -> (String, String, String) {
        let norm_sys = normalize_prompt(system_prompt);
        let norm_prompt = normalize_prompt(prompt);
        let sys_hash = blake3::hash(norm_sys.as_bytes()).to_hex().to_string();
        let prompt_hash = blake3::hash(norm_prompt.as_bytes()).to_hex().to_string();
        let composite = format!("{namespace}\n{model}\n{sys_hash}\n{prompt_hash}");
        let key = blake3::hash(composite.as_bytes()).to_hex().to_string();
        (key, prompt_hash, norm_prompt)
    }

    pub fn cache_put(
        &self,
        workspace_root: &Path,
        namespace: &str,
        model: &str,
        system_prompt: &str,
        prompt: &str,
        response_json: &str,
        tokens_saved: i64,
        ttl_secs: Option<i64>,
        watch_paths: &[String],
    ) -> Result<String> {
        let now = now_unix();
        let expires_at = ttl_secs.map(|t| now + t);
        let (key, prompt_hash, norm_prompt) =
            Self::compute_cache_key(namespace, model, system_prompt, prompt);

        let stamps = collect_file_stamps(workspace_root, watch_paths)?;
        let stamps_json = serde_json::to_string(&stamps)?;

        let conn = self.conn.lock().expect("db mutex");
        conn.execute(
            "
            INSERT INTO prompt_cache (
                cache_key, namespace, model, prompt_hash, normalized_prompt,
                response_json, tokens_saved, hit_count, watch_paths_json,
                created_at, expires_at, last_hit_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?9)
            ON CONFLICT(cache_key) DO UPDATE SET
                response_json = excluded.response_json,
                tokens_saved = excluded.tokens_saved,
                watch_paths_json = excluded.watch_paths_json,
                expires_at = excluded.expires_at,
                last_hit_at = excluded.last_hit_at
            ",
            params![
                key,
                namespace,
                model,
                prompt_hash,
                norm_prompt,
                response_json,
                tokens_saved,
                stamps_json,
                now,
                expires_at,
            ],
        )?;
        Ok(key)
    }

    pub fn cache_get(
        &self,
        workspace_root: &Path,
        namespace: &str,
        model: &str,
        system_prompt: &str,
        prompt: &str,
    ) -> Result<Option<CacheEntry>> {
        let (key, _, _) = Self::compute_cache_key(namespace, model, system_prompt, prompt);
        self.cache_get_by_key(workspace_root, &key)
    }

    pub fn cache_get_by_key(
        &self,
        workspace_root: &Path,
        key: &str,
    ) -> Result<Option<CacheEntry>> {
        let now = now_unix();
        let conn = self.conn.lock().expect("db mutex");
        let row: Option<(CacheEntry, String)> = conn
            .query_row(
                "
                SELECT cache_key, namespace, model, response_json, tokens_saved,
                       hit_count, created_at, expires_at, watch_paths_json
                FROM prompt_cache
                WHERE cache_key = ?1
                ",
                params![key],
                |r| {
                    Ok((
                        CacheEntry {
                            cache_key: r.get(0)?,
                            namespace: r.get(1)?,
                            model: r.get(2)?,
                            response_json: r.get(3)?,
                            tokens_saved: r.get(4)?,
                            hit_count: r.get(5)?,
                            created_at: r.get(6)?,
                            expires_at: r.get(7)?,
                        },
                        r.get(8)?,
                    ))
                },
            )
            .optional()?;

        let Some((mut entry, stamps_json)) = row else {
            return Ok(None);
        };

        if let Some(exp) = entry.expires_at
            && now > exp
        {
            conn.execute("DELETE FROM prompt_cache WHERE cache_key = ?1", params![key])?;
            return Ok(None);
        }

        let stamps: Vec<WatchedFileStamp> = serde_json::from_str(&stamps_json).unwrap_or_default();
        if !stamps_still_valid(workspace_root, &stamps) {
            conn.execute("DELETE FROM prompt_cache WHERE cache_key = ?1", params![key])?;
            return Ok(None);
        }

        conn.execute(
            "UPDATE prompt_cache SET hit_count = hit_count + 1, last_hit_at = ?2 WHERE cache_key = ?1",
            params![key, now],
        )?;
        entry.hit_count += 1;
        Ok(Some(entry))
    }

    pub fn cache_prune(&self) -> Result<usize> {
        let now = now_unix();
        let conn = self.conn.lock().expect("db mutex");
        let deleted = conn.execute(
            "DELETE FROM prompt_cache WHERE expires_at IS NOT NULL AND expires_at < ?1",
            params![now],
        )?;
        Ok(deleted)
    }

    pub fn cache_clear(&self, namespace: Option<&str>) -> Result<usize> {
        let conn = self.conn.lock().expect("db mutex");
        let deleted = match namespace {
            Some(ns) => conn.execute("DELETE FROM prompt_cache WHERE namespace = ?1", params![ns])?,
            None => conn.execute("DELETE FROM prompt_cache", [])?,
        };
        Ok(deleted)
    }

    pub fn stats(&self) -> Result<CacheStats> {
        let conn = self.conn.lock().expect("db mutex");
        let (total_entries, total_hits, total_tokens_saved): (i64, i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(hit_count), 0), COALESCE(SUM(hit_count * tokens_saved), 0) FROM prompt_cache",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let (knowledge_items, embedded_items): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN embedding IS NOT NULL THEN 1 ELSE 0 END), 0) FROM knowledge_items",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let session_events: i64 =
            conn.query_row("SELECT COUNT(*) FROM agent_sessions", [], |r| r.get(0))?;
        Ok(CacheStats {
            total_entries,
            total_hits,
            total_tokens_saved,
            knowledge_items,
            embedded_items,
            session_events,
        })
    }

    pub fn knowledge_upsert(&self, id: Option<&str>, input: KnowledgeInput) -> Result<(String, bool)> {
        let now = now_unix();
        let content_hash = blake3::hash(
            format!(
                "{}\n{}\n{}\n{}",
                input.kind,
                input.title,
                input.content,
                input.file_path.as_deref().unwrap_or("")
            )
            .as_bytes(),
        )
        .to_hex()
        .to_string();

        let tags_json = serde_json::to_string(&input.tags)?;
        let tags_joined = input.tags.join(" ");
        let emb_bytes = input.embedding.as_ref().map(|v| encode_vec(v));

        let mut conn = self.conn.lock().expect("db mutex");

        // Deduplicate by (file_path, line_start, line_end) for indexed chunks, or explicit id.
        let existing_id: Option<(String, String, bool)> = if let Some(explicit) = id {
            conn.query_row(
                "SELECT id, content_hash, embedding IS NOT NULL FROM knowledge_items WHERE id = ?1",
                params![explicit],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        } else if let (Some(fp), Some(ls), Some(le)) =
            (&input.file_path, input.line_start, input.line_end)
        {
            conn.query_row(
                "SELECT id, content_hash, embedding IS NOT NULL FROM knowledge_items WHERE kind = ?1 AND file_path = ?2 AND line_start = ?3 AND line_end = ?4",
                params![input.kind, fp, ls, le],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        } else {
            conn.query_row(
                "SELECT id, content_hash, embedding IS NOT NULL FROM knowledge_items WHERE content_hash = ?1",
                params![content_hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        };

        if let Some((eid, old_hash, has_emb)) = &existing_id
            && old_hash == &content_hash
            && (*has_emb || emb_bytes.is_none())
        {
            return Ok((eid.clone(), false));
        }

        let item_id = existing_id
            .map(|(eid, _, _)| eid)
            .or_else(|| id.map(str::to_string))
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let tx = conn.transaction()?;
        tx.execute(
            "
            INSERT INTO knowledge_items (
                id, kind, title, content, tags_json, source_agent, file_path,
                line_start, line_end, content_hash, embedding_model, embedding,
                created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)
            ON CONFLICT(id) DO UPDATE SET
                kind = excluded.kind,
                title = excluded.title,
                content = excluded.content,
                tags_json = excluded.tags_json,
                source_agent = excluded.source_agent,
                file_path = excluded.file_path,
                line_start = excluded.line_start,
                line_end = excluded.line_end,
                content_hash = excluded.content_hash,
                embedding_model = COALESCE(excluded.embedding_model, knowledge_items.embedding_model),
                embedding = COALESCE(excluded.embedding, knowledge_items.embedding),
                updated_at = excluded.updated_at
            ",
            params![
                item_id,
                input.kind,
                input.title,
                input.content,
                tags_json,
                input.source_agent,
                input.file_path,
                input.line_start,
                input.line_end,
                content_hash,
                input.embedding_model,
                emb_bytes,
                now,
            ],
        )?;

        tx.execute("DELETE FROM knowledge_fts WHERE id = ?1", params![item_id])?;
        tx.execute(
            "INSERT INTO knowledge_fts (id, title, content, tags, file_path) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                item_id,
                input.title,
                input.content,
                tags_joined,
                input.file_path.as_deref().unwrap_or(""),
            ],
        )?;
        tx.commit()?;
        Ok((item_id, true))
    }

    pub fn knowledge_delete_for_file(&self, kind: &str, file_path: &str) -> Result<usize> {
        let mut conn = self.conn.lock().expect("db mutex");
        let tx = conn.transaction()?;
        let mut stmt = tx.prepare(
            "SELECT id FROM knowledge_items WHERE kind = ?1 AND file_path = ?2",
        )?;
        let ids: Vec<String> = stmt
            .query_map(params![kind, file_path], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);

        for id in &ids {
            tx.execute("DELETE FROM knowledge_fts WHERE id = ?1", params![id])?;
        }
        let n = tx.execute(
            "DELETE FROM knowledge_items WHERE kind = ?1 AND file_path = ?2",
            params![kind, file_path],
        )?;
        tx.commit()?;
        Ok(n)
    }

    pub fn knowledge_delete(&self, id: &str) -> Result<bool> {
        let mut conn = self.conn.lock().expect("db mutex");
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM knowledge_fts WHERE id = ?1", params![id])?;
        let n = tx.execute("DELETE FROM knowledge_items WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn knowledge_list(&self, kind: Option<&str>, limit: usize) -> Result<Vec<KnowledgeRecord>> {
        let conn = self.conn.lock().expect("db mutex");
        let mut out = Vec::new();
        let sql = if kind.is_some() {
            "SELECT id, kind, title, content, tags_json, source_agent, file_path, line_start, line_end, updated_at
             FROM knowledge_items WHERE kind = ?1 ORDER BY updated_at DESC LIMIT ?2"
        } else {
            "SELECT id, kind, title, content, tags_json, source_agent, file_path, line_start, line_end, updated_at
             FROM knowledge_items ORDER BY updated_at DESC LIMIT ?1"
        };
        let mut stmt = conn.prepare(sql)?;
        let mapper = |r: &rusqlite::Row<'_>| -> rusqlite::Result<KnowledgeRecord> {
            let tags_json: String = r.get(4)?;
            Ok(KnowledgeRecord {
                id: r.get(0)?,
                kind: r.get(1)?,
                title: r.get(2)?,
                content: r.get(3)?,
                tags: serde_json::from_str(&tags_json).unwrap_or_default(),
                source_agent: r.get(5)?,
                file_path: r.get(6)?,
                line_start: r.get(7)?,
                line_end: r.get(8)?,
                score: 1.0,
                match_mode: "list".to_string(),
                updated_at: r.get(9)?,
            })
        };
        if let Some(k) = kind {
            for row in stmt.query_map(params![k, limit as i64], mapper)? {
                out.push(row?);
            }
        } else {
            for row in stmt.query_map(params![limit as i64], mapper)? {
                out.push(row?);
            }
        }
        Ok(out)
    }

    /// Hybrid FTS5 BM25 + Cosine Vector search merged with Reciprocal Rank Fusion (RRF).
    pub fn knowledge_query_hybrid(
        &self,
        query_text: &str,
        query_vec: Option<&[f32]>,
        kind_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<KnowledgeRecord>> {
        let conn = self.conn.lock().expect("db mutex");
        let fts_query = build_fts5_query(query_text);
        let candidate_limit = (limit * 4).max(20) as i64;

        let mut fts_ranks: HashMap<String, usize> = HashMap::new();
        if !fts_query.is_empty() {
            let sql = if kind_filter.is_some() {
                "SELECT f.id FROM knowledge_fts f
                 JOIN knowledge_items k ON k.id = f.id
                 WHERE knowledge_fts MATCH ?1 AND k.kind = ?2
                 ORDER BY bm25(knowledge_fts) LIMIT ?3"
            } else {
                "SELECT id FROM knowledge_fts
                 WHERE knowledge_fts MATCH ?1
                 ORDER BY bm25(knowledge_fts) LIMIT ?2"
            };
            let mut stmt = conn.prepare(sql)?;
            let ids: Vec<String> = if let Some(k) = kind_filter {
                stmt.query_map(params![fts_query, k, candidate_limit], |r| r.get(0))?
                    .filter_map(|r| r.ok())
                    .collect()
            } else {
                stmt.query_map(params![fts_query, candidate_limit], |r| r.get(0))?
                    .filter_map(|r| r.ok())
                    .collect()
            };
            for (idx, id) in ids.into_iter().enumerate() {
                fts_ranks.insert(id, idx + 1);
            }
        }

        let mut vec_ranks: HashMap<String, (usize, f32)> = HashMap::new();
        if let Some(qv) = query_vec {
            let sql = if kind_filter.is_some() {
                "SELECT id, embedding FROM knowledge_items WHERE embedding IS NOT NULL AND kind = ?1"
            } else {
                "SELECT id, embedding FROM knowledge_items WHERE embedding IS NOT NULL"
            };
            let mut stmt = conn.prepare(sql)?;
            let mut scored: Vec<(String, f32)> = Vec::new();
            let collect_fn = |r: &rusqlite::Row<'_>| -> rusqlite::Result<(String, Vec<u8>)> {
                Ok((r.get(0)?, r.get(1)?))
            };
            let rows: Vec<(String, Vec<u8>)> = if let Some(k) = kind_filter {
                stmt.query_map(params![k], collect_fn)?
                    .filter_map(|r| r.ok())
                    .collect()
            } else {
                stmt.query_map([], collect_fn)?
                    .filter_map(|r| r.ok())
                    .collect()
            };
            for (id, blob) in rows {
                let emb = decode_vec(&blob);
                let sim = cosine_similarity(qv, &emb);
                if sim > 0.15 {
                    scored.push((id, sim));
                }
            }
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (idx, (id, sim)) in scored.into_iter().take(candidate_limit as usize).enumerate() {
                vec_ranks.insert(id, (idx + 1, sim));
            }
        }

        let mut combined: HashMap<String, (f64, &'static str)> = HashMap::new();
        const RRF_K: f64 = 60.0;
        for (id, rank) in &fts_ranks {
            let entry = combined.entry(id.clone()).or_insert((0.0, "fts5"));
            entry.0 += 1.0 / (RRF_K + *rank as f64);
        }
        for (id, (rank, _sim)) in &vec_ranks {
            let had_fts = combined.contains_key(id);
            let entry = combined.entry(id.clone()).or_insert((0.0, "vector"));
            entry.0 += 1.2 / (RRF_K + *rank as f64);
            if had_fts {
                entry.1 = "hybrid";
            }
        }

        let mut ranked_ids: Vec<(String, f64, &'static str)> = combined
            .into_iter()
            .map(|(id, (score, mode))| (id, score, mode))
            .collect();
        ranked_ids.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked_ids.truncate(limit);

        let mut results = Vec::with_capacity(ranked_ids.len());
        let mut stmt = conn.prepare(
            "SELECT id, kind, title, content, tags_json, source_agent, file_path, line_start, line_end, updated_at
             FROM knowledge_items WHERE id = ?1",
        )?;
        for (id, score, mode) in ranked_ids {
            if let Some(mut rec) = stmt
                .query_row(params![id], |r| {
                    let tags_json: String = r.get(4)?;
                    Ok(KnowledgeRecord {
                        id: r.get(0)?,
                        kind: r.get(1)?,
                        title: r.get(2)?,
                        content: r.get(3)?,
                        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
                        source_agent: r.get(5)?,
                        file_path: r.get(6)?,
                        line_start: r.get(7)?,
                        line_end: r.get(8)?,
                        score,
                        match_mode: mode.to_string(),
                        updated_at: r.get(9)?,
                    })
                })
                .optional()?
            {
                rec.score = (score * 1000.0).round() / 1000.0;
                results.push(rec);
            }
        }
        Ok(results)
    }

    pub fn session_log(&self, agent: &str, summary: &str, files: &[String]) -> Result<SessionEvent> {
        let id = Uuid::new_v4().to_string();
        let now = now_unix();
        let files_json = serde_json::to_string(files)?;
        let conn = self.conn.lock().expect("db mutex");
        conn.execute(
            "INSERT INTO agent_sessions (id, agent, summary, files_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, agent, summary, files_json, now],
        )?;
        Ok(SessionEvent {
            id,
            agent: agent.to_string(),
            summary: summary.to_string(),
            files: files.to_vec(),
            created_at: now,
        })
    }

    pub fn session_recent(&self, limit: usize) -> Result<Vec<SessionEvent>> {
        let conn = self.conn.lock().expect("db mutex");
        let mut stmt = conn.prepare(
            "SELECT id, agent, summary, files_json, created_at FROM agent_sessions ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let files_json: String = r.get(3)?;
            Ok(SessionEvent {
                id: r.get(0)?,
                agent: r.get(1)?,
                summary: r.get(2)?,
                files: serde_json::from_str(&files_json).unwrap_or_default(),
                created_at: r.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }
}

pub fn normalize_prompt(input: &str) -> String {
    input
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

fn build_fts5_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|t| !t.is_empty())
        .take(12)
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect();
    tokens.join(" OR ")
}

fn collect_file_stamps(root: &Path, watch_paths: &[String]) -> Result<Vec<WatchedFileStamp>> {
    let mut stamps = Vec::with_capacity(watch_paths.len());
    for rel in watch_paths {
        let full = root.join(rel);
        if let Ok(meta) = fs::metadata(&full) {
            let modified_nanos = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            stamps.push(WatchedFileStamp {
                path: rel.clone(),
                modified_nanos,
                size: meta.len(),
            });
        } else {
            stamps.push(WatchedFileStamp {
                path: rel.clone(),
                modified_nanos: 0,
                size: 0,
            });
        }
    }
    Ok(stamps)
}

fn stamps_still_valid(root: &Path, stamps: &[WatchedFileStamp]) -> bool {
    for stamp in stamps {
        let full = root.join(&stamp.path);
        let Ok(meta) = fs::metadata(&full) else {
            return stamp.modified_nanos == 0 && stamp.size == 0;
        };
        let modified_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        if modified_nanos != stamp.modified_nanos || meta.len() != stamp.size {
            return false;
        }
    }
    true
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
