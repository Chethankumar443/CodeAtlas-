use crate::code_graph::{get_file_slice, get_graph_summary, get_neighbors, search_symbols};
use crate::database::list_sessions;
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};

fn mcp_tools_schema() -> Value {
    json!({
        "tools": [
            {
                "name": "list_indexed_repos",
                "description": "List locally indexed repositories stored in CodeAtlas SQLite.",
                "inputSchema": { "type": "object", "properties": {}, "required": [] }
            },
            {
                "name": "search_symbols",
                "description": "Search functions, structs, classes, interfaces, and types in the local SQLite Code Graph.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "session_id": { "type": "integer", "description": "Indexed session ID" },
                        "query": { "type": "string", "description": "Symbol name, file path, or keyword" },
                        "limit": { "type": "integer", "description": "Max results (default 20)" }
                    },
                    "required": ["session_id", "query"]
                }
            },
            {
                "name": "get_file_slice",
                "description": "Fetch a secret-redacted, line-numbered code slice from the local CodeAtlas cache.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "session_id": { "type": "integer" },
                        "file_path": { "type": "string" },
                        "line": { "type": "integer", "description": "1-indexed center line number" },
                        "radius": { "type": "integer", "description": "Context lines above/below (default 18)" }
                    },
                    "required": ["session_id", "file_path", "line"]
                }
            },
            {
                "name": "get_neighbors",
                "description": "Fetch incoming and outgoing import edges for a file or module.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "session_id": { "type": "integer" },
                        "target": { "type": "string", "description": "File path or module name" }
                    },
                    "required": ["session_id", "target"]
                }
            },
            {
                "name": "get_graph_summary",
                "description": "Return indexed file, symbol, and import edge counts for a session.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "session_id": { "type": "integer" }
                    },
                    "required": ["session_id"]
                }
            }
        ]
    })
}

fn handle_tool_call(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "list_indexed_repos" => {
            let sessions = list_sessions(None)?;
            let slim: Vec<Value> = sessions
                .into_iter()
                .map(|s| {
                    json!({
                        "session_id": s.id,
                        "repo_name": s.repo_name,
                        "repo_url": s.repo_url,
                        "language": s.language,
                        "file_count": s.file_count,
                        "license": s.source_license,
                        "secret_warnings": s.secret_warnings,
                        "created_at": s.created_at
                    })
                })
                .collect();
            Ok(json!(slim))
        }
        "search_symbols" => {
            let sid = args.get("session_id").and_then(|v| v.as_i64()).ok_or("Missing session_id")?;
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
            let syms = search_symbols(sid, q, limit)?;
            Ok(json!(syms))
        }
        "get_file_slice" => {
            let sid = args.get("session_id").and_then(|v| v.as_i64()).ok_or("Missing session_id")?;
            let path = args.get("file_path").and_then(|v| v.as_str()).ok_or("Missing file_path")?;
            let line = args.get("line").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
            let radius = args.get("radius").and_then(|v| v.as_u64()).unwrap_or(18) as usize;
            let slice = get_file_slice(sid, path, line, radius)?;
            Ok(json!(slice))
        }
        "get_neighbors" => {
            let sid = args.get("session_id").and_then(|v| v.as_i64()).ok_or("Missing session_id")?;
            let target = args.get("target").and_then(|v| v.as_str()).ok_or("Missing target")?;
            let (outgoing, incoming) = get_neighbors(sid, target)?;
            Ok(json!({ "outgoing": outgoing, "incoming": incoming }))
        }
        "get_graph_summary" => {
            let sid = args.get("session_id").and_then(|v| v.as_i64()).ok_or("Missing session_id")?;
            let summary = get_graph_summary(sid)?;
            Ok(json!(summary))
        }
        other => Err(format!("Unknown MCP tool: {}", other)),
    }
}

/// Runs a local read-only Model Context Protocol (MCP) JSON-RPC 2.0 stdio server.
/// Launch with: `codeatlas mcp` or `codeatlas-desktop --mcp`
pub fn run_stdio_mcp_server() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();

    for line in stdin.lock().lines().flatten() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => continue,
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notifications have no id and require no response
        if id.is_none() {
            continue;
        }
        let req_id = id.unwrap();

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "codeatlas-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": mcp_tools_schema()
            }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let tool_args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match handle_tool_call(tool_name, &tool_args) {
                    Ok(payload) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [
                                {
                                    "type": "text",
                                    "text": serde_json::to_string_pretty(&payload).unwrap_or_default()
                                }
                            ]
                        }
                    }),
                    Err(err_msg) => json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "isError": true,
                            "content": [{ "type": "text", "text": err_msg }]
                        }
                    }),
                }
            }
            "ping" => json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }),
            _ => json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": { "code": -32601, "message": format!("Method not found: {}", method) }
            }),
        };

        if let Ok(serialized) = serde_json::to_string(&response) {
            let _ = writeln!(stdout, "{}", serialized);
            let _ = stdout.flush();
        }
    }
}
