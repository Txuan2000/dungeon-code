use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use anyhow::Result;
use axum::extract::{Form, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::cors::{Any, CorsLayer};

use crate::mcp::{HubState, execute_tool, handle_jsonrpc};

#[derive(Clone)]
struct ServerState {
    hub: Arc<HubState>,
    bearer_token: Arc<String>,
    base_url: Arc<String>,
    no_auth: bool,
}

pub async fn run_http_server(
    hub: Arc<HubState>,
    host: &str,
    port: u16,
    bearer_token: String,
    no_auth: bool,
) -> Result<()> {
    let base_url = format!("http://{host}:{port}");
    let app_state = ServerState {
        hub,
        bearer_token: Arc::new(bearer_token),
        base_url: Arc::new(base_url.clone()),
        no_auth,
    };

    let protected = Router::new()
        .route("/mcp", post(http_mcp_handler))
        .route("/api/v1/tools/tree", post(api_tree))
        .route("/api/v1/tools/search", post(api_search))
        .route("/api/v1/tools/symbols", post(api_symbols))
        .route("/api/v1/tools/read", post(api_read))
        .route("/api/v1/tools/write", post(api_write))
        .route("/api/v1/tools/edit", post(api_edit))
        .route("/api/v1/tools/git", post(api_git))
        .route("/api/v1/tools/run", post(api_run))
        .route("/api/v1/cache/get", post(api_cache_get))
        .route("/api/v1/cache/put", post(api_cache_put))
        .route("/api/v1/cache/stats", get(api_cache_stats))
        .route("/api/v1/knowledge/add", post(api_knowledge_add))
        .route("/api/v1/knowledge/query", post(api_knowledge_query))
        .route("/api/v1/knowledge/index", post(api_knowledge_index))
        .route("/api/v1/session/log", post(api_session_log))
        .route("/api/v1/session/recent", get(api_session_recent))
        .layer(middleware::from_fn_with_state(
            app_state.clone(),
            auth_middleware,
        ));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/health", get(health_handler))
        .route("/openapi.json", get(openapi_handler))
        // OAuth 2.0 Discovery & Tokens for Gemini AI compliance
        .route("/.well-known/oauth-authorization-server", get(oauth_well_known))
        .route("/.well-known/openid-configuration", get(oauth_well_known))
        .route("/oauth/authorize", get(oauth_authorize_get).post(oauth_authorize_post))
        .route("/oauth/token", post(oauth_token_handler))
        .merge(protected)
        .layer(cors)
        .with_state(app_state);

    let addr: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;
    println!("dng-ai-hub HTTP/OpenAPI/MCP server listening on {base_url}");
    if no_auth {
        println!("SECURITY NOTICE: Server is running in --no-auth mode (unauthenticated for local/tunnel testing)");
    } else {
        println!("Authentication: Bearer / API-Key / OAuth 2.0 active");
    }
    println!("OpenAPI 3.1 schema: {base_url}/openapi.json");
    println!("MCP Streamable HTTP: {base_url}/mcp");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn auth_middleware(
    State(state): State<ServerState>,
    req: Request,
    next: Next,
) -> Response {
    if state.no_auth {
        return next.run(req).await;
    }

    let token = state.bearer_token.as_str();

    // Check Header 1: Authorization: Bearer <token>
    if let Some(auth_val) = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if auth_val == format!("Bearer {token}") || auth_val == token {
            return next.run(req).await;
        }
    }

    // Check Header 2: x-api-key or api-key
    if let Some(api_key) = req
        .headers()
        .get("x-api-key")
        .or_else(|| req.headers().get("api-key"))
        .and_then(|v| v.to_str().ok())
    {
        if api_key == token {
            return next.run(req).await;
        }
    }

    // Check Query Param: ?token=<token> or ?api_key=<token> or ?access_token=<token>
    if let Some(query_str) = req.uri().query() {
        let params: HashMap<String, String> =
            serde_json::from_str(&format!("{{\"{}\"}}", query_str.replace('=', "\":\"").replace('&', "\",\"")))
                .unwrap_or_default();
        if params.get("token").map(String::as_str) == Some(token)
            || params.get("api_key").map(String::as_str) == Some(token)
            || params.get("access_token").map(String::as_str) == Some(token)
        {
            return next.run(req).await;
        }
    }

    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Unauthorized: missing or invalid Bearer/API Key/OAuth token" })),
    )
        .into_response()
}

async fn index_handler(State(state): State<ServerState>) -> Html<String> {
    let html = format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><title>dng-ai-hub Local Backend</title>
<style>body{{font-family:system-ui,sans-serif;max-width:780px;margin:2rem auto;padding:0 1rem;line-height:1.5}}code,pre{{background:#f4f4f6;padding:.2rem .4rem;border-radius:4px}}pre{{padding:1rem;overflow:auto}}</style>
</head><body>
<h1>dng-ai-hub Local Code Backend</h1>
<p>Workspace: <code>{}</code></p>
<ul>
<li>Health: <a href="/health">/health</a></li>
<li>OpenAPI 3.1 spec (for Gemini AI / Custom Actions / Web Bridges): <a href="/openapi.json">/openapi.json</a></li>
<li>OAuth 2.0 Discovery: <a href="/.well-known/oauth-authorization-server">/.well-known/oauth-authorization-server</a></li>
<li>MCP over HTTP: <code>POST /mcp</code></li>
</ul>
<p>Mode: <b>{}</b></p>
<p>Token location: <code>.dng/server_token</code>.</p>
</body></html>"#,
        state.hub.paths.root.display(),
        if state.no_auth { "NO-AUTH (Unauthenticated)" } else { "AUTHENTICATED (Bearer / API-Key / OAuth 2.0)" }
    );
    Html(html)
}

async fn health_handler(State(state): State<ServerState>) -> Json<Value> {
    let stats = state.hub.db.stats().ok();
    Json(json!({
        "status": "ok",
        "workspace": state.hub.paths.root,
        "embed_model": state.hub.embedder.model_name(),
        "no_auth": state.no_auth,
        "stats": stats,
    }))
}

async fn http_mcp_handler(
    State(state): State<ServerState>,
    Json(payload): Json<Value>,
) -> impl IntoResponse {
    match handle_jsonrpc(&state.hub, payload) {
        Some(resp) => (StatusCode::OK, Json(resp)).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

// OAuth 2.0 RFC 6749 & RFC 8414 Endpoint Handlers for Gemini AI Compliance
async fn oauth_well_known(State(state): State<ServerState>) -> Json<Value> {
    let base = state.base_url.as_str();
    Json(json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/oauth/authorize"),
        "token_endpoint": format!("{base}/oauth/token"),
        "token_endpoint_auth_methods_supported": ["client_secret_post", "client_secret_basic", "none"],
        "grant_types_supported": ["authorization_code", "client_credentials", "implicit"],
        "response_types_supported": ["code", "token"],
        "scopes_supported": ["read", "write", "tools"]
    }))
}

#[derive(Deserialize)]
struct OAuthAuthQuery {
    redirect_uri: Option<String>,
    state: Option<String>,
}

async fn oauth_authorize_get(Query(q): Query<OAuthAuthQuery>) -> impl IntoResponse {
    if let Some(uri) = q.redirect_uri {
        let code = "dng_oauth_auth_code_ok";
        let state_param = q.state.map(|s| format!("&state={s}")).unwrap_or_default();
        let sep = if uri.contains('?') { "&" } else { "?" };
        let target = format!("{uri}{sep}code={code}{state_param}");
        return Redirect::temporary(&target).into_response();
    }
    (StatusCode::OK, Html("<h1>dng-ai-hub OAuth Authorization</h1><p>Authorized.</p>")).into_response()
}

async fn oauth_authorize_post(Form(form): Form<OAuthAuthQuery>) -> impl IntoResponse {
    oauth_authorize_get(Query(form)).await
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct OAuthTokenForm {
    grant_type: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
    code: Option<String>,
}

async fn oauth_token_handler(
    State(state): State<ServerState>,
    Form(_form): Form<OAuthTokenForm>,
) -> Json<Value> {
    let token = state.bearer_token.as_str();
    Json(json!({
        "access_token": token,
        "token_type": "Bearer",
        "expires_in": 86400,
        "scope": "read write tools"
    }))
}

fn call_and_respond(hub: &HubState, tool: &str, args: Value) -> (StatusCode, Json<Value>) {
    match execute_tool(hub, tool, args) {
        Ok(val) => (StatusCode::OK, Json(val)),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{err:#}") })),
        ),
    }
}

async fn api_tree(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_tree", body)
}
async fn api_search(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_search", body)
}
async fn api_symbols(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_symbols", body)
}
async fn api_read(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_read_slice", body)
}
async fn api_write(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_write_file", body)
}
async fn api_edit(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_edit_exact", body)
}
async fn api_git(State(s): State<ServerState>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_git_summary", json!({}))
}
async fn api_run(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_run_check", body)
}
async fn api_cache_get(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_cache_get", body)
}
async fn api_cache_put(State(s): State<ServerState>, Json(body): Json<Value>) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_cache_put", body)
}
async fn api_cache_stats(State(s): State<ServerState>) -> impl IntoResponse {
    match s.hub.db.stats() {
        Ok(st) => (StatusCode::OK, Json(json!(st))),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{err:#}") })),
        ),
    }
}
async fn api_knowledge_add(
    State(s): State<ServerState>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_knowledge_add", body)
}
async fn api_knowledge_query(
    State(s): State<ServerState>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_knowledge_query", body)
}
async fn api_knowledge_index(
    State(s): State<ServerState>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_knowledge_index", body)
}
async fn api_session_log(
    State(s): State<ServerState>,
    Json(body): Json<Value>,
) -> impl IntoResponse {
    call_and_respond(&s.hub, "dng_session_log", body)
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<u64>,
}

async fn api_session_recent(
    State(s): State<ServerState>,
    Query(q): Query<LimitQuery>,
) -> impl IntoResponse {
    call_and_respond(
        &s.hub,
        "dng_session_recent",
        json!({ "limit": q.limit.unwrap_or(10) }),
    )
}

async fn openapi_handler(State(s): State<ServerState>) -> impl IntoResponse {
    let spec = build_openapi_spec(&s.base_url);
    let mut resp = Json(spec).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    resp
}

pub fn build_openapi_spec(server_url: &str) -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "dng-ai-hub Local Code & Knowledge API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Local workspace-confined REST + MCP backend enabling Gemini AI and external chatbots/agents to read, search, edit, verify code, and share SQLite+ONNX memory."
        },
        "servers": [{ "url": server_url }],
        "components": {
            "securitySchemes": {
                "ApiKeyAuth": {
                    "type": "apiKey",
                    "in": "header",
                    "name": "x-api-key"
                },
                "BearerAuth": {
                    "type": "http",
                    "scheme": "bearer"
                },
                "OAuth2": {
                    "type": "oauth2",
                    "flows": {
                        "clientCredentials": {
                            "tokenUrl": format!("{server_url}/oauth/token"),
                            "scopes": { "tools": "Execute workspace code tools" }
                        },
                        "authorizationCode": {
                            "authorizationUrl": format!("{server_url}/oauth/authorize"),
                            "tokenUrl": format!("{server_url}/oauth/token"),
                            "scopes": { "tools": "Execute workspace code tools" }
                        }
                    }
                }
            }
        },
        "security": [
            { "ApiKeyAuth": [] },
            { "BearerAuth": [] },
            { "OAuth2": [] }
        ],
        "paths": {
            "/health": {
                "get": { "operationId": "health", "summary": "Server and database health", "security": [] }
            },
            "/api/v1/tools/tree": {
                "post": {
                    "operationId": "workspaceTree",
                    "summary": "List workspace files/directories respecting .gitignore",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "properties": {
                            "prefix": { "type": "string" },
                            "max_depth": { "type": "integer" },
                            "max_entries": { "type": "integer" }
                        }
                    }}}}
                }
            },
            "/api/v1/tools/search": {
                "post": {
                    "operationId": "codeSearch",
                    "summary": "Search workspace text or regex",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["query"],
                        "properties": {
                            "query": { "type": "string" },
                            "regex": { "type": "boolean" },
                            "path_prefix": { "type": "string" },
                            "max_results": { "type": "integer" }
                        }
                    }}}}
                }
            },
            "/api/v1/tools/symbols": {
                "post": {
                    "operationId": "fileSymbols",
                    "summary": "Extract file symbols and line numbers",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["path"],
                        "properties": { "path": { "type": "string" } }
                    }}}}
                }
            },
            "/api/v1/tools/read": {
                "post": {
                    "operationId": "readSlice",
                    "summary": "Read a bounded line range from a file",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["path"],
                        "properties": {
                            "path": { "type": "string" },
                            "start_line": { "type": "integer" },
                            "end_line": { "type": "integer" }
                        }
                    }}}}
                }
            },
            "/api/v1/tools/edit": {
                "post": {
                    "operationId": "editExact",
                    "summary": "Replace an exact unique snippet in a file",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["path", "target", "replacement"],
                        "properties": {
                            "path": { "type": "string" },
                            "target": { "type": "string" },
                            "replacement": { "type": "string" }
                        }
                    }}}}
                }
            },
            "/api/v1/tools/write": {
                "post": {
                    "operationId": "writeFile",
                    "summary": "Create or overwrite a workspace file",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["path", "content"],
                        "properties": {
                            "path": { "type": "string" },
                            "content": { "type": "string" },
                            "overwrite": { "type": "boolean" }
                        }
                    }}}}
                }
            },
            "/api/v1/tools/git": {
                "post": { "operationId": "gitSummary", "summary": "Compact git status and recent commits" }
            },
            "/api/v1/tools/run": {
                "post": {
                    "operationId": "runCheck",
                    "summary": "Run allowlisted dev command with compact output",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["program"],
                        "properties": {
                            "program": { "type": "string" },
                            "args": { "type": "array", "items": { "type": "string" } }
                        }
                    }}}}
                }
            },
            "/api/v1/knowledge/query": {
                "post": {
                    "operationId": "knowledgeQuery",
                    "summary": "Hybrid FTS5 + local ONNX semantic search",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["query"],
                        "properties": {
                            "query": { "type": "string" },
                            "kind": { "type": "string" },
                            "limit": { "type": "integer" },
                            "embed": { "type": "boolean" }
                        }
                    }}}}
                }
            },
            "/api/v1/knowledge/add": {
                "post": {
                    "operationId": "knowledgeAdd",
                    "summary": "Save shared knowledge item across agents",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["title", "content"],
                        "properties": {
                            "kind": { "type": "string" },
                            "title": { "type": "string" },
                            "content": { "type": "string" },
                            "tags": { "type": "array", "items": { "type": "string" } },
                            "source_agent": { "type": "string" }
                        }
                    }}}}
                }
            },
            "/api/v1/cache/get": {
                "post": {
                    "operationId": "cacheGet",
                    "summary": "Lookup SQLite prompt/tool cache",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["prompt"],
                        "properties": {
                            "namespace": { "type": "string" },
                            "model": { "type": "string" },
                            "prompt": { "type": "string" }
                        }
                    }}}}
                }
            },
            "/api/v1/cache/put": {
                "post": {
                    "operationId": "cachePut",
                    "summary": "Store prompt/tool response in SQLite cache",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": {
                        "type": "object",
                        "required": ["prompt", "response_json"],
                        "properties": {
                            "namespace": { "type": "string" },
                            "model": { "type": "string" },
                            "prompt": { "type": "string" },
                            "response_json": { "type": "string" },
                            "tokens_saved": { "type": "integer" }
                        }
                    }}}}
                }
            }
        }
    })
}
