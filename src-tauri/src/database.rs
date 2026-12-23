use crate::config::config_dir;
use chrono::Local;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: i64,
    pub repo_url: String,
    pub repo_name: String,
    pub language: String,
    pub file_count: i64,
    pub generated_prompt: String,
    pub model_used: String,
    pub source_license: String,
    pub created_at: String,
    pub status: String,
    pub secret_warnings: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthStats {
    pub status: String,
    pub session_count: i64,
    pub complete_count: i64,
    pub db_path: String,
    pub db_size_kb: f64,
    pub disk_free_gb: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatThreadRecord {
    pub id: i64,
    pub session_id: Option<i64>,
    pub repo_name: String,
    pub title: String,
    pub message_count: i64,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default = "default_thread_source")]
    pub source: String,
    #[serde(default)]
    pub thread_key: String,
}

fn default_thread_source() -> String {
    "desktop".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessageRecord {
    pub id: i64,
    pub thread_id: i64,
    pub role: String,
    pub content: String,
    pub route_meta_json: Option<String>,
    pub created_at: String,
}

pub fn db_path() -> PathBuf {
    let target = config_dir().join("codeatlas.db");
    if !target.exists() {
        let legacy = crate::config::legacy_config_dir().join("git_reverse.db");
        if legacy.exists() {
            let _ = std::fs::copy(&legacy, &target);
        }
    }
    target
}

pub fn open_db() -> Result<Connection, String> {
    let path = db_path();
    let conn = Connection::open(&path).map_err(|e| e.to_string())?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA busy_timeout=5000;
         CREATE TABLE IF NOT EXISTS session_records (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             repo_url TEXT NOT NULL,
             repo_name TEXT NOT NULL,
             language TEXT DEFAULT 'Unknown',
             file_count INTEGER DEFAULT 0,
             generated_prompt TEXT DEFAULT '',
             model_used TEXT DEFAULT 'gpt-4o',
             source_license TEXT DEFAULT 'none',
             created_at TEXT NOT NULL,
             status TEXT DEFAULT 'complete',
             secret_warnings INTEGER DEFAULT 0
         );
         CREATE VIRTUAL TABLE IF NOT EXISTS sessions_fts USING fts5(
             repo_name, language, generated_prompt, content='session_records', content_rowid='id'
         );
         CREATE TABLE IF NOT EXISTS graph_files (
             session_id INTEGER NOT NULL,
             file_path TEXT NOT NULL,
             language TEXT DEFAULT 'Unknown',
             content TEXT NOT NULL,
             PRIMARY KEY (session_id, file_path)
         );
         CREATE TABLE IF NOT EXISTS graph_symbols (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             session_id INTEGER NOT NULL,
             file_path TEXT NOT NULL,
             name TEXT NOT NULL,
             kind TEXT NOT NULL,
             line INTEGER NOT NULL,
             signature TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_graph_symbols_session ON graph_symbols(session_id, name);
         CREATE VIRTUAL TABLE IF NOT EXISTS graph_symbols_fts USING fts5(
             session_id UNINDEXED, file_path, name, kind, signature
         );
         CREATE TABLE IF NOT EXISTS graph_edges (
             session_id INTEGER NOT NULL,
             from_file TEXT NOT NULL,
             to_module TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_graph_edges_session ON graph_edges(session_id, from_file);
         CREATE TABLE IF NOT EXISTS chat_threads (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             session_id INTEGER,
             repo_name TEXT DEFAULT '',
             title TEXT NOT NULL,
             message_count INTEGER DEFAULT 0,
             created_at TEXT NOT NULL,
             updated_at TEXT NOT NULL,
             source TEXT DEFAULT 'desktop',
             thread_key TEXT DEFAULT ''
         );
         CREATE INDEX IF NOT EXISTS idx_chat_threads_updated ON chat_threads(updated_at DESC, id DESC);
         CREATE TABLE IF NOT EXISTS chat_messages (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             thread_id INTEGER NOT NULL,
             role TEXT NOT NULL,
             content TEXT NOT NULL,
             route_meta_json TEXT,
             created_at TEXT NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_chat_messages_thread ON chat_messages(thread_id, id ASC);",
    )
    .map_err(|e| e.to_string())?;
    let _ = conn.execute("ALTER TABLE chat_threads ADD COLUMN source TEXT DEFAULT 'desktop'", []);
    let _ = conn.execute("ALTER TABLE chat_threads ADD COLUMN thread_key TEXT DEFAULT ''", []);
    Ok(conn)
}

pub fn insert_session(
    repo_url: &str,
    repo_name: &str,
    language: &str,
    file_count: i64,
    generated_prompt: &str,
    model_used: &str,
    source_license: &str,
    secret_warnings: i64,
) -> Result<i64, String> {
    let conn = open_db()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO session_records
         (repo_url, repo_name, language, file_count, generated_prompt, model_used, source_license, created_at, status, secret_warnings)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'complete', ?9)",
        params![
            repo_url,
            repo_name,
            language,
            file_count,
            generated_prompt,
            model_used,
            source_license,
            now,
            secret_warnings
        ],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    let _ = conn.execute(
        "INSERT INTO sessions_fts(rowid, repo_name, language, generated_prompt) VALUES (?1, ?2, ?3, ?4)",
        params![id, repo_name, language, generated_prompt],
    );
    Ok(id)
}

pub fn list_sessions(query: Option<&str>) -> Result<Vec<SessionRecord>, String> {
    let conn = open_db()?;
    let sql = if query.map(|q| !q.trim().is_empty()).unwrap_or(false) {
        "SELECT id, repo_url, repo_name, language, file_count, generated_prompt, model_used, source_license, created_at, status, secret_warnings
         FROM session_records
         WHERE repo_name LIKE ?1 OR language LIKE ?1 OR generated_prompt LIKE ?1
         ORDER BY id DESC LIMIT 100"
    } else {
        "SELECT id, repo_url, repo_name, language, file_count, generated_prompt, model_used, source_license, created_at, status, secret_warnings
         FROM session_records
         ORDER BY id DESC LIMIT 100"
    };

    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let map_row = |row: &rusqlite::Row<'_>| -> rusqlite::Result<SessionRecord> {
        Ok(SessionRecord {
            id: row.get(0)?,
            repo_url: row.get(1)?,
            repo_name: row.get(2)?,
            language: row.get(3)?,
            file_count: row.get(4)?,
            generated_prompt: row.get(5)?,
            model_used: row.get(6)?,
            source_license: row.get(7)?,
            created_at: row.get(8)?,
            status: row.get(9)?,
            secret_warnings: row.get(10)?,
        })
    };

    let rows = if let Some(q) = query.filter(|q| !q.trim().is_empty()) {
        let like = format!("%{}%", q.trim());
        stmt.query_map(params![like], map_row)
    } else {
        stmt.query_map([], map_row)
    }
    .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for item in rows.flatten() {
        out.push(item);
    }
    Ok(out)
}

pub fn get_session(id: i64) -> Result<Option<SessionRecord>, String> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, repo_url, repo_name, language, file_count, generated_prompt, model_used, source_license, created_at, status, secret_warnings
             FROM session_records WHERE id = ?1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params![id], |row| {
            Ok(SessionRecord {
                id: row.get(0)?,
                repo_url: row.get(1)?,
                repo_name: row.get(2)?,
                language: row.get(3)?,
                file_count: row.get(4)?,
                generated_prompt: row.get(5)?,
                model_used: row.get(6)?,
                source_license: row.get(7)?,
                created_at: row.get(8)?,
                status: row.get(9)?,
                secret_warnings: row.get(10)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.next().and_then(|r| r.ok()))
}

pub fn delete_session(id: i64) -> Result<(), String> {
    let conn = open_db()?;
    let _ = conn.execute("DELETE FROM graph_files WHERE session_id = ?1", params![id]);
    let _ = conn.execute("DELETE FROM graph_symbols WHERE session_id = ?1", params![id]);
    let _ = conn.execute("DELETE FROM graph_edges WHERE session_id = ?1", params![id]);
    conn.execute("DELETE FROM session_records WHERE id = ?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn health_stats() -> Result<HealthStats, String> {
    let conn = open_db()?;
    let path = db_path();
    let session_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM session_records", [], |r| r.get(0))
        .unwrap_or(0);
    let complete_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM session_records WHERE status = 'complete'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let db_size_kb = std::fs::metadata(&path)
        .map(|m| (m.len() as f64 / 1024.0 * 10.0).round() / 10.0)
        .unwrap_or(0.0);

    Ok(HealthStats {
        status: "ok".into(),
        session_count,
        complete_count,
        db_path: path.to_string_lossy().to_string(),
        db_size_kb,
        disk_free_gb: 0.0,
    })
}

fn generate_thread_key() -> String {
    let raw = uuid::Uuid::new_v4().simple().to_string();
    format!("ca_{}", &raw[..8])
}

pub fn create_chat_thread(
    session_id: Option<i64>,
    repo_name: &str,
    title: &str,
) -> Result<ChatThreadRecord, String> {
    create_chat_thread_with_source(session_id, repo_name, title, "desktop")
}

pub fn create_chat_thread_with_source(
    session_id: Option<i64>,
    repo_name: &str,
    title: &str,
    source: &str,
) -> Result<ChatThreadRecord, String> {
    let conn = open_db()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let clean_source = if source.eq_ignore_ascii_case("cli") {
        "cli".to_string()
    } else {
        "desktop".to_string()
    };
    let thread_key = generate_thread_key();
    let clean_title = {
        let t = title.trim();
        if t.is_empty() {
            "New chat".to_string()
        } else {
            t.chars().take(120).collect()
        }
    };
    conn.execute(
        "INSERT INTO chat_threads (session_id, repo_name, title, message_count, created_at, updated_at, source, thread_key)
         VALUES (?1, ?2, ?3, 0, ?4, ?4, ?5, ?6)",
        params![session_id, repo_name.trim(), clean_title, now, clean_source, thread_key],
    )
    .map_err(|e| e.to_string())?;
    let id = conn.last_insert_rowid();
    Ok(ChatThreadRecord {
        id,
        session_id,
        repo_name: repo_name.trim().to_string(),
        title: clean_title,
        message_count: 0,
        created_at: now.clone(),
        updated_at: now,
        source: clean_source,
        thread_key,
    })
}

pub fn find_chat_thread_by_key_or_id(key_or_id: &str) -> Result<Option<ChatThreadRecord>, String> {
    let conn = open_db()?;
    let needle = key_or_id.trim();
    if needle.is_empty() {
        return Ok(None);
    }
    let id_opt = needle.strip_prefix("ca_").unwrap_or(needle).parse::<i64>().ok();
    let mut stmt = conn
        .prepare(
            "SELECT id, session_id, repo_name, title, message_count, created_at, updated_at,
                    COALESCE(NULLIF(source, ''), 'desktop'),
                    CASE WHEN thread_key IS NULL OR thread_key = '' THEN 'ca_' || id ELSE thread_key END
             FROM chat_threads
             WHERE thread_key = ?1 OR id = ?2
             LIMIT 1",
        )
        .map_err(|e| e.to_string())?;
    let mut rows = stmt
        .query_map(params![needle, id_opt.unwrap_or(-1)], |row| {
            Ok(ChatThreadRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                repo_name: row.get(2)?,
                title: row.get(3)?,
                message_count: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                source: row.get(7)?,
                thread_key: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    Ok(rows.next().and_then(|r| r.ok()))
}

pub fn list_chat_threads() -> Result<Vec<ChatThreadRecord>, String> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, session_id, repo_name, title, message_count, created_at, updated_at,
                    COALESCE(NULLIF(source, ''), 'desktop'),
                    CASE WHEN thread_key IS NULL OR thread_key = '' THEN 'ca_' || id ELSE thread_key END
             FROM chat_threads
             ORDER BY updated_at DESC, id DESC
             LIMIT 100",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(ChatThreadRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                repo_name: row.get(2)?,
                title: row.get(3)?,
                message_count: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
                source: row.get(7)?,
                thread_key: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for item in rows.flatten() {
        out.push(item);
    }
    Ok(out)
}

pub fn get_chat_thread_messages(thread_id: i64) -> Result<Vec<ChatMessageRecord>, String> {
    let conn = open_db()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, thread_id, role, content, route_meta_json, created_at
             FROM chat_messages
             WHERE thread_id = ?1
             ORDER BY id ASC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map(params![thread_id], |row| {
            Ok(ChatMessageRecord {
                id: row.get(0)?,
                thread_id: row.get(1)?,
                role: row.get(2)?,
                content: row.get(3)?,
                route_meta_json: row.get(4)?,
                created_at: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for item in rows.flatten() {
        out.push(item);
    }
    Ok(out)
}

pub fn append_chat_message(
    thread_id: i64,
    role: &str,
    content: &str,
    route_meta_json: Option<&str>,
) -> Result<i64, String> {
    let conn = open_db()?;
    let now = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    conn.execute(
        "INSERT INTO chat_messages (thread_id, role, content, route_meta_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![thread_id, role, content, route_meta_json, now],
    )
    .map_err(|e| e.to_string())?;
    let msg_id = conn.last_insert_rowid();
    let _ = conn.execute(
        "UPDATE chat_threads
         SET message_count = message_count + 1, updated_at = ?1
         WHERE id = ?2",
        params![now, thread_id],
    );
    Ok(msg_id)
}

pub fn delete_chat_thread(thread_id: i64) -> Result<(), String> {
    let conn = open_db()?;
    let _ = conn.execute(
        "DELETE FROM chat_messages WHERE thread_id = ?1",
        params![thread_id],
    );
    conn.execute(
        "DELETE FROM chat_threads WHERE id = ?1",
        params![thread_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
