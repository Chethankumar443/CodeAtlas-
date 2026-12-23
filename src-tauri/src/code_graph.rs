use crate::database::open_db;
use regex::Regex;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedFile {
    pub path: String,
    pub language: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymbolNode {
    pub id: i64,
    pub session_id: i64,
    pub file_path: String,
    pub name: String,
    pub kind: String,
    pub line: i64,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportEdge {
    pub from_file: String,
    pub to_module: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSliceLine {
    pub line_number: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSlice {
    pub file_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub total_lines: usize,
    pub highlight_line: usize,
    pub lines: Vec<FileSliceLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphSummary {
    pub session_id: i64,
    pub file_count: i64,
    pub symbol_count: i64,
    pub edge_count: i64,
    pub top_symbols: Vec<SymbolNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryRouteResult {
    pub tier: u8,
    pub tier_label: String,
    pub estimated_tokens: usize,
    pub direct_answer: Option<String>,
    pub context_block: String,
    pub matched_symbols: usize,
}

struct LangPatterns {
    rust_sym: Regex,
    rust_imp: Regex,
    ts_sym: Regex,
    ts_imp: Regex,
    py_sym: Regex,
    py_imp: Regex,
    go_sym: Regex,
    go_imp: Regex,
}

fn patterns() -> &'static LangPatterns {
    static PATS: OnceLock<LangPatterns> = OnceLock::new();
    PATS.get_or_init(|| LangPatterns {
        rust_sym: Regex::new(
            r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(fn|struct|enum|trait|mod)\s+([A-Za-z_][A-Za-z0-9_]*)",
        )
        .unwrap(),
        rust_imp: Regex::new(r"^\s*(?:pub\s+)?use\s+([^;]+);").unwrap(),
        ts_sym: Regex::new(
            r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?(function|class|interface|type|const)\s+([A-Za-z_$][A-Za-z0-9_$]*)",
        )
        .unwrap(),
        ts_imp: Regex::new(r#"^\s*import\s+.*?from\s+['"]([^'"]+)['"]"#).unwrap(),
        py_sym: Regex::new(r"^\s*(?:async\s+)?(def|class)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap(),
        py_imp: Regex::new(r"^\s*(?:from\s+([A-Za-z0-9_.]+)\s+import|import\s+([A-Za-z0-9_.]+))")
            .unwrap(),
        go_sym: Regex::new(
            r"^\s*(?:(func)\s+(?:\([^)]*\)\s+)?([A-Za-z_][A-Za-z0-9_]*)|(type)\s+([A-Za-z_][A-Za-z0-9_]*)\s+(?:struct|interface))",
        )
        .unwrap(),
        go_imp: Regex::new(r#"^\s*(?:import\s+)?"([^"]+)""#).unwrap(),
    })
}

fn extract_symbols_and_edges(
    file: &IndexedFile,
) -> (Vec<(String, String, i64, String)>, Vec<String>) {
    let p = patterns();
    let mut syms = Vec::new();
    let mut edges = Vec::new();
    let lang = file.language.as_str();

    for (idx, raw_line) in file.content.lines().enumerate() {
        let line_no = (idx + 1) as i64;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('#') {
            continue;
        }
        let sig: String = trimmed.chars().take(120).collect();

        match lang {
            "Rust" => {
                if let Some(c) = p.rust_sym.captures(raw_line) {
                    if let (Some(k), Some(n)) = (c.get(1), c.get(2)) {
                        syms.push((n.as_str().to_string(), k.as_str().to_string(), line_no, sig));
                    }
                } else if let Some(c) = p.rust_imp.captures(raw_line) {
                    if let Some(m) = c.get(1) {
                        edges.push(m.as_str().trim().to_string());
                    }
                }
            }
            "TypeScript" | "JavaScript" => {
                if let Some(c) = p.ts_sym.captures(raw_line) {
                    if let (Some(k), Some(n)) = (c.get(1), c.get(2)) {
                        let kind = k.as_str();
                        let name = n.as_str();
                        // Skip tiny local variables for const unless exported or arrow/component
                        if kind != "const"
                            || trimmed.starts_with("export ")
                            || trimmed.contains("=>")
                            || name.chars().next().map(|ch| ch.is_uppercase()).unwrap_or(false)
                        {
                            syms.push((name.to_string(), kind.to_string(), line_no, sig));
                        }
                    }
                } else if let Some(c) = p.ts_imp.captures(raw_line) {
                    if let Some(m) = c.get(1) {
                        edges.push(m.as_str().trim().to_string());
                    }
                }
            }
            "Python" => {
                if let Some(c) = p.py_sym.captures(raw_line) {
                    if let (Some(k), Some(n)) = (c.get(1), c.get(2)) {
                        syms.push((n.as_str().to_string(), k.as_str().to_string(), line_no, sig));
                    }
                } else if let Some(c) = p.py_imp.captures(raw_line) {
                    if let Some(m) = c.get(1).or_else(|| c.get(2)) {
                        edges.push(m.as_str().trim().to_string());
                    }
                }
            }
            "Go" => {
                if let Some(c) = p.go_sym.captures(raw_line) {
                    if let (Some(k), Some(n)) = (c.get(1), c.get(2)) {
                        syms.push((n.as_str().to_string(), k.as_str().to_string(), line_no, sig));
                    } else if let (Some(k), Some(n)) = (c.get(3), c.get(4)) {
                        syms.push((n.as_str().to_string(), k.as_str().to_string(), line_no, sig));
                    }
                } else if let Some(c) = p.go_imp.captures(raw_line) {
                    if let Some(m) = c.get(1) {
                        edges.push(m.as_str().trim().to_string());
                    }
                }
            }
            _ => {}
        }
    }

    (syms, edges)
}

pub fn index_session_graph(session_id: i64, files: &[IndexedFile]) -> Result<(i64, i64), String> {
    let mut conn = open_db()?;
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let mut symbol_count = 0i64;
    let mut edge_count = 0i64;

    for f in files.iter().take(350) {
        let _ = tx.execute(
            "INSERT OR REPLACE INTO graph_files (session_id, file_path, language, content) VALUES (?1, ?2, ?3, ?4)",
            params![session_id, f.path, f.language, f.content],
        );

        let (syms, edges) = extract_symbols_and_edges(f);
        for (name, kind, line, signature) in syms {
            let _ = tx.execute(
                "INSERT INTO graph_symbols (session_id, file_path, name, kind, line, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![session_id, f.path, name, kind, line, signature],
            );
            let sym_id = tx.last_insert_rowid();
            let _ = tx.execute(
                "INSERT INTO graph_symbols_fts (rowid, session_id, file_path, name, kind, signature) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![sym_id, session_id, f.path, name, kind, signature],
            );
            symbol_count += 1;
        }
        for to_mod in edges {
            let _ = tx.execute(
                "INSERT INTO graph_edges (session_id, from_file, to_module) VALUES (?1, ?2, ?3)",
                params![session_id, f.path, to_mod],
            );
            edge_count += 1;
        }
    }

    tx.commit().map_err(|e| e.to_string())?;
    Ok((symbol_count, edge_count))
}

pub fn search_symbols(session_id: i64, query: &str, limit: usize) -> Result<Vec<SymbolNode>, String> {
    let conn = open_db()?;
    let q = query.trim();
    let lim = limit.clamp(1, 50) as i64;
    let mut results = Vec::new();

    if q.is_empty() {
        let mut stmt = conn
            .prepare(
                "SELECT id, session_id, file_path, name, kind, line, signature
                 FROM graph_symbols WHERE session_id = ?1 ORDER BY id ASC LIMIT ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map(params![session_id, lim], |r| {
                Ok(SymbolNode {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    file_path: r.get(2)?,
                    name: r.get(3)?,
                    kind: r.get(4)?,
                    line: r.get(5)?,
                    signature: r.get(6)?,
                })
            })
            .map_err(|e| e.to_string())?;
        for r in rows.flatten() {
            results.push(r);
        }
        return Ok(results);
    }

    let like = format!("%{}%", q);
    let mut stmt = conn
        .prepare(
            "SELECT id, session_id, file_path, name, kind, line, signature
             FROM graph_symbols
             WHERE session_id = ?1 AND (name LIKE ?2 OR file_path LIKE ?2 OR signature LIKE ?2)
             ORDER BY CASE WHEN LOWER(name) = LOWER(?3) THEN 0 WHEN LOWER(name) LIKE LOWER(?2) THEN 1 ELSE 2 END, id ASC
             LIMIT ?4",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![session_id, like, q, lim], |r| {
            Ok(SymbolNode {
                id: r.get(0)?,
                session_id: r.get(1)?,
                file_path: r.get(2)?,
                name: r.get(3)?,
                kind: r.get(4)?,
                line: r.get(5)?,
                signature: r.get(6)?,
            })
        })
        .map_err(|e| e.to_string())?;
    for r in rows.flatten() {
        results.push(r);
    }
    Ok(results)
}

pub fn get_file_slice(
    session_id: i64,
    file_path: &str,
    center_line: usize,
    radius: usize,
) -> Result<FileSlice, String> {
    let conn = open_db()?;
    let norm = file_path.trim().replace('\\', "/");
    let suffix = format!("%{}", norm);
    let mut stmt = conn
        .prepare(
            "SELECT file_path, content FROM graph_files
             WHERE session_id = ?1 AND (file_path = ?2 OR file_path LIKE ?3)
             ORDER BY LENGTH(file_path) ASC LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query(params![session_id, norm, suffix])
        .map_err(|e| e.to_string())?;

    let (actual_path, content): (String, String) = if let Some(row) = rows.next().map_err(|e| e.to_string())? {
        (row.get(0).map_err(|e| e.to_string())?, row.get(1).map_err(|e| e.to_string())?)
    } else {
        return Err(format!("File '{}' not found in local graph cache for session {}", file_path, session_id));
    };

    let all_lines: Vec<&str> = content.lines().collect();
    let total_lines = all_lines.len();
    if total_lines == 0 {
        return Ok(FileSlice {
            file_path: actual_path,
            start_line: 1,
            end_line: 1,
            total_lines: 0,
            highlight_line: center_line.max(1),
            lines: vec![],
        });
    }

    let target = center_line.clamp(1, total_lines);
    let rad = radius.clamp(5, 80);
    let start_line = target.saturating_sub(rad).max(1);
    let end_line = (target + rad).min(total_lines);

    let lines = (start_line..=end_line)
        .map(|ln| FileSliceLine {
            line_number: ln,
            text: all_lines[ln - 1].to_string(),
        })
        .collect();

    Ok(FileSlice {
        file_path: actual_path,
        start_line,
        end_line,
        total_lines,
        highlight_line: target,
        lines,
    })
}

pub fn get_neighbors(session_id: i64, target: &str) -> Result<(Vec<ImportEdge>, Vec<ImportEdge>), String> {
    let conn = open_db()?;
    let like = format!("%{}%", target.trim().replace('\\', "/"));

    let mut out_stmt = conn
        .prepare("SELECT from_file, to_module FROM graph_edges WHERE session_id = ?1 AND from_file LIKE ?2 LIMIT 40")
        .map_err(|e| e.to_string())?;
    let outgoing: Vec<ImportEdge> = out_stmt
        .query_map(params![session_id, like], |r| {
            Ok(ImportEdge {
                from_file: r.get(0)?,
                to_module: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    let stem = target
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or(target)
        .split('.')
        .next()
        .unwrap_or(target);
    let mod_like = format!("%{}%", stem);
    let mut in_stmt = conn
        .prepare("SELECT from_file, to_module FROM graph_edges WHERE session_id = ?1 AND to_module LIKE ?2 LIMIT 40")
        .map_err(|e| e.to_string())?;
    let incoming: Vec<ImportEdge> = in_stmt
        .query_map(params![session_id, mod_like], |r| {
            Ok(ImportEdge {
                from_file: r.get(0)?,
                to_module: r.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?
        .flatten()
        .collect();

    Ok((outgoing, incoming))
}

pub fn get_graph_summary(session_id: i64) -> Result<GraphSummary, String> {
    let conn = open_db()?;
    let file_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM graph_files WHERE session_id = ?1", params![session_id], |r| r.get(0))
        .unwrap_or(0);
    let symbol_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM graph_symbols WHERE session_id = ?1", params![session_id], |r| r.get(0))
        .unwrap_or(0);
    let edge_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM graph_edges WHERE session_id = ?1", params![session_id], |r| r.get(0))
        .unwrap_or(0);
    let top_symbols = search_symbols(session_id, "", 24).unwrap_or_default();
    Ok(GraphSummary {
        session_id,
        file_count,
        symbol_count,
        edge_count,
        top_symbols,
    })
}

pub fn list_indexed_files(session_id: i64) -> Result<Vec<String>, String> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare("SELECT file_path FROM graph_files WHERE session_id = ?1 ORDER BY file_path ASC")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![session_id], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for row in rows {
        if let Ok(path) = row {
            files.push(path);
        }
    }
    Ok(files)
}

fn extract_query_terms(question: &str) -> Vec<String> {
    let stop: HashSet<&str> = [
        "what", "where", "when", "which", "does", "this", "that", "with", "from", "into", "about",
        "show", "list", "find", "explain", "describe", "tell", "code", "file", "files", "repo",
        "repository", "how", "why", "the", "and", "for", "are", "all", "import", "imports",
        "depend", "depends", "symbols", "functions", "classes", "defined", "used",
    ]
    .into_iter()
    .collect();

    let mut terms = Vec::new();
    for raw in question.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.' && c != '/') {
        let cleaned = raw.trim_matches('.').trim();
        if cleaned.len() >= 3 && !stop.contains(cleaned.to_lowercase().as_str()) {
            if !terms.iter().any(|t: &String| t.eq_ignore_ascii_case(cleaned)) {
                terms.push(cleaned.to_string());
            }
        }
    }
    terms
}

/// 3-Tier Query Router:
/// - Tier 0 (0 tokens): Deterministic structural lookup resolved directly from SQLite Code Graph.
/// - Tier 1 (1k-4k tokens): Targeted FTS/symbol match + 1-hop edges + exact file line slices.
/// - Tier 2 (Deep Blueprint): Broad architectural synthesis using the stored blueprint.
pub fn route_copilot_query(session_id: i64, question: &str) -> QueryRouteResult {
    let q_lower = question.trim().to_lowercase();
    let summary = match get_graph_summary(session_id) {
        Ok(s) if s.file_count > 0 => s,
        _ => {
            return QueryRouteResult {
                tier: 2,
                tier_label: "Tier 2 · Blueprint".into(),
                estimated_tokens: 2500,
                direct_answer: None,
                context_block: String::new(),
                matched_symbols: 0,
            };
        }
    };

    // Tier 0: Pure structural queries answered locally at 0 LLM tokens
    if q_lower.starts_with("list symbols")
        || q_lower.starts_with("show symbols")
        || q_lower.starts_with("list functions")
    {
        let syms = search_symbols(session_id, "", 35).unwrap_or_default();
        let body = syms
            .iter()
            .map(|s| format!("- `{}` ({}) — `{}:{}`", s.name, s.kind, s.file_path, s.line))
            .collect::<Vec<_>>()
            .join("\n");
        let answer = format!(
            "**Local Code Graph (Tier 0 · 0 LLM tokens)**\nIndexed **{} files**, **{} symbols**, and **{} import edges**.\n\n{}",
            summary.file_count, summary.symbol_count, summary.edge_count, body
        );
        return QueryRouteResult {
            tier: 0,
            tier_label: "Tier 0 · Local Graph (0 tok)".into(),
            estimated_tokens: 0,
            direct_answer: Some(answer),
            context_block: String::new(),
            matched_symbols: syms.len(),
        };
    }

    if q_lower.contains("who imports") || q_lower.contains("what imports") || q_lower.contains("depends on") {
        let terms = extract_query_terms(question);
        if let Some(target) = terms.first() {
            if let Ok((outgoing, incoming)) = get_neighbors(session_id, target) {
                let in_lines = if incoming.is_empty() {
                    "_No incoming local imports matched._".to_string()
                } else {
                    incoming
                        .iter()
                        .take(25)
                        .map(|e| format!("- `{}:1` imports `{}`", e.from_file, e.to_module))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                let out_lines = if outgoing.is_empty() {
                    "_No outgoing imports recorded for that target._".to_string()
                } else {
                    outgoing
                        .iter()
                        .take(20)
                        .map(|e| format!("- `{}:1` -> `{}`", e.from_file, e.to_module))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                let answer = format!(
                    "**Local Import Graph for `{}` (Tier 0 · 0 LLM tokens)**\n\n**Imported by ({}):**\n{}\n\n**Imports ({}):**\n{}",
                    target,
                    incoming.len(),
                    in_lines,
                    outgoing.len(),
                    out_lines
                );
                return QueryRouteResult {
                    tier: 0,
                    tier_label: "Tier 0 · Local Graph (0 tok)".into(),
                    estimated_tokens: 0,
                    direct_answer: Some(answer),
                    context_block: String::new(),
                    matched_symbols: incoming.len() + outgoing.len(),
                };
            }
        }
    }

    if q_lower.starts_with("where is ") || q_lower.starts_with("find symbol ") || q_lower.starts_with("locate ") {
        let terms = extract_query_terms(question);
        if let Some(term) = terms.first() {
            if let Ok(matches) = search_symbols(session_id, term, 20) {
                if !matches.is_empty() {
                    let lines = matches
                        .iter()
                        .map(|s| format!("- `{}` (`{}`) at `{}:{}` — `{}`", s.name, s.kind, s.file_path, s.line, s.signature))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let answer = format!(
                        "**Local Symbol Index for `{}` (Tier 0 · 0 LLM tokens)**\n\n{}",
                        term, lines
                    );
                    return QueryRouteResult {
                        tier: 0,
                        tier_label: "Tier 0 · Local Graph (0 tok)".into(),
                        estimated_tokens: 0,
                        direct_answer: Some(answer),
                        context_block: String::new(),
                        matched_symbols: matches.len(),
                    };
                }
            }
        }
    }

    // Tier 1: Micro-Slice context assembly from matched symbols + 1-hop neighbors
    let terms = extract_query_terms(question);
    let mut matched: Vec<SymbolNode> = Vec::new();
    let mut seen_ids: HashSet<i64> = HashSet::new();

    for term in terms.iter().take(4) {
        if let Ok(found) = search_symbols(session_id, term, 5) {
            for sym in found {
                if seen_ids.insert(sym.id) {
                    matched.push(sym);
                }
            }
        }
    }

    if !matched.is_empty() {
        let mut blocks = Vec::new();
        blocks.push(format!(
            "## Matched Local Symbols ({} files, {} total symbols indexed)",
            summary.file_count, summary.symbol_count
        ));
        for sym in matched.iter().take(6) {
            blocks.push(format!(
                "- {} `{}` at `{}:{}` — `{}`",
                sym.kind, sym.name, sym.file_path, sym.line, sym.signature
            ));
            if let Ok(slice) = get_file_slice(session_id, &sym.file_path, sym.line as usize, 14) {
                let code = slice
                    .lines
                    .iter()
                    .map(|l| format!("{:>4} | {}", l.line_number, l.text))
                    .collect::<Vec<_>>()
                    .join("\n");
                blocks.push(format!("### {}:{}\n```\n{}\n```", slice.file_path, sym.line, code));
            }
        }
        let context_block = blocks.join("\n\n");
        let est_tokens = (context_block.len() / 4).max(150);
        return QueryRouteResult {
            tier: 1,
            tier_label: format!("Tier 1 · Micro-Slice (~{} tok)", est_tokens),
            estimated_tokens: est_tokens,
            direct_answer: None,
            context_block,
            matched_symbols: matched.len(),
        };
    }

    // Tier 2: Broad architectural question — fall back to full blueprint
    QueryRouteResult {
        tier: 2,
        tier_label: "Tier 2 · Blueprint".into(),
        estimated_tokens: 2500,
        direct_answer: None,
        context_block: String::new(),
        matched_symbols: 0,
    }
}
