pub mod analyzer;
pub mod code_graph;
pub mod config;
pub mod database;
pub mod diff_audit;
pub mod export;
pub mod llm;
pub mod mcp;
pub mod secrets;
pub mod updater;

use config::{
    config_dir, get_api_key, get_github_token, load_config, provider_base_url, save_config,
    set_api_key, set_github_token, AppConfig,
};
use database::{
    append_chat_message, create_chat_thread, delete_chat_thread, delete_session,
    get_chat_thread_messages, get_session, health_stats, insert_session, list_chat_threads,
    list_sessions, ChatMessageRecord, ChatThreadRecord, HealthStats, SessionRecord,
};
use llm::{fetch_models, generate_completion, generate_completion_stream, ChatMessage};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Emitter};

fn chat_cancel_flag() -> Arc<AtomicBool> {
    static FLAG: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    FLAG.get_or_init(|| Arc::new(AtomicBool::new(false))).clone()
}

fn log_file_path() -> std::path::PathBuf {
    let dir = config_dir().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("codeatlas.log")
}

fn append_log_line(level: &str, message: &str) {
    let path = log_file_path();
    // Rotate log if it exceeds 1 MB
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 1_048_576 {
            let rotated = path.with_extension("log.1");
            let _ = std::fs::rename(&path, rotated);
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let ts = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ");
        let _ = writeln!(file, "[{ts}] [{level}] {message}");
    }
}

#[derive(Debug, Deserialize)]
struct SaveConfigInput {
    provider_preset: Option<String>,
    base_url: Option<String>,
    model_id: Option<String>,
    api_key: Option<String>,
    github_token: Option<String>,
    theme: Option<String>,
    first_run_complete: Option<bool>,
}

#[derive(Debug, Serialize)]
struct AnalysisResultPayload {
    session_id: i64,
    repo_name: String,
    branch: String,
    file_count: i64,
    primary_language: String,
    languages: Vec<analyzer::LanguageStat>,
    source_license: String,
    secret_warnings: i64,
    redactions: Vec<secrets::RedactionItem>,
    dependencies: Vec<analyzer::DependencyItem>,
    estimated_tokens: usize,
    mode_used: String,
    symbol_count: i64,
    edge_count: i64,
    prompt: String,
}

#[derive(Debug, Serialize)]
struct DiagnosticsPayload {
    app_version: String,
    os: String,
    arch: String,
    provider: String,
    model: String,
    db_path: String,
    total_sessions: i64,
    log_path: String,
    recent_logs: String,
}

#[tauri::command]
fn cmd_get_config() -> AppConfig {
    load_config()
}

#[tauri::command]
fn cmd_save_config(input: SaveConfigInput) -> Result<bool, String> {
    let mut cfg = load_config();
    if let Some(p) = input.provider_preset {
        if let Some(url) = provider_base_url(&p) {
            cfg.base_url = url.to_string();
        }
        cfg.provider_preset = p;
    }
    if let Some(url) = input.base_url {
        cfg.base_url = url;
    }
    if let Some(m) = input.model_id {
        cfg.model_id = m;
    }
    if let Some(t) = input.theme {
        cfg.theme = t;
    }
    if let Some(done) = input.first_run_complete {
        cfg.first_run_complete = done;
    }
    if let Some(key) = input.api_key {
        set_api_key(&key)?;
    }
    if let Some(tok) = input.github_token {
        set_github_token(&tok)?;
    }
    save_config(&cfg)?;
    append_log_line(
        "INFO",
        &format!("Config saved (provider={}, model={})", cfg.provider_preset, cfg.model_id),
    );
    Ok(true)
}

#[tauri::command]
async fn cmd_list_models(
    base_url: Option<String>,
    api_key: Option<String>,
) -> Result<Vec<llm::ModelInfo>, String> {
    let cfg = load_config();
    let url = base_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or(cfg.base_url);
    let key = api_key
        .filter(|k| !k.trim().is_empty())
        .or_else(get_api_key);
    fetch_models(&url, key.as_deref()).await
}

#[tauri::command]
async fn cmd_test_connection(
    api_key: Option<String>,
    base_url: Option<String>,
    model_id: Option<String>,
) -> serde_json::Value {
    let cfg = load_config();
    let key = api_key
        .filter(|k| !k.trim().is_empty())
        .or_else(get_api_key);
    let url = base_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or(cfg.base_url);
    let model = model_id
        .filter(|m| !m.trim().is_empty())
        .unwrap_or(cfg.model_id);

    if model.trim().is_empty() {
        return serde_json::json!({
            "ok": false,
            "message": "No model selected. Fetch and choose a model first."
        });
    }

    let is_local = url.contains("localhost") || url.contains("127.0.0.1");
    if !is_local && key.as_deref().unwrap_or("").is_empty() {
        return serde_json::json!({ "ok": false, "message": "No API key configured." });
    }

    match generate_completion(
        &url,
        key.as_deref(),
        &model,
        vec![ChatMessage {
            role: "user".into(),
            content: "Reply with OK".into(),
        }],
    )
    .await
    {
        Ok(_) => serde_json::json!({ "ok": true, "message": format!("Connected to {} cleanly.", model) }),
        Err(e) => serde_json::json!({ "ok": false, "message": e }),
    }
}

#[tauri::command]
fn cmd_health() -> Result<HealthStats, String> {
    health_stats()
}

#[tauri::command]
fn cmd_get_diagnostics() -> Result<DiagnosticsPayload, String> {
    let cfg = load_config();
    let health = health_stats().unwrap_or(HealthStats {
        status: "error".into(),
        session_count: 0,
        complete_count: 0,
        db_path: "unknown".into(),
        db_size_kb: 0.0,
        disk_free_gb: 0.0,
    });
    let lp = log_file_path();
    let recent_logs = std::fs::read_to_string(&lp)
        .map(|content| {
            let lines: Vec<&str> = content.lines().collect();
            let start = lines.len().saturating_sub(25);
            lines[start..].join("\n")
        })
        .unwrap_or_else(|_| "No logs recorded yet.".into());

    Ok(DiagnosticsPayload {
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        provider: cfg.provider_preset,
        model: cfg.model_id,
        db_path: health.db_path,
        total_sessions: health.session_count,
        log_path: lp.to_string_lossy().to_string(),
        recent_logs,
    })
}

#[tauri::command]
fn cmd_list_sessions(query: Option<String>) -> Result<Vec<SessionRecord>, String> {
    list_sessions(query.as_deref())
}

#[tauri::command]
fn cmd_get_session(id: i64) -> Result<Option<SessionRecord>, String> {
    get_session(id)
}

#[tauri::command]
fn cmd_delete_session(id: i64) -> Result<(), String> {
    delete_session(id)
}

#[tauri::command]
fn cmd_window_minimize(window: tauri::WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
fn cmd_window_toggle_maximize(window: tauri::WebviewWindow) -> bool {
    let is_max = window.is_maximized().unwrap_or(false);
    if is_max {
        let _ = window.unmaximize();
        false
    } else {
        let _ = window.maximize();
        true
    }
}

#[tauri::command]
fn cmd_window_close(window: tauri::WebviewWindow) {
    let _ = window.close();
}

#[tauri::command]
fn cmd_window_start_dragging(window: tauri::WebviewWindow) {
    let _ = window.start_dragging();
}

#[tauri::command]
async fn cmd_pick_local_folder() -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(|| {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$owner = New-Object System.Windows.Forms.Form
$owner.TopMost = $true
$owner.ShowInTaskbar = $false
$owner.FormBorderStyle = 'None'
$owner.Size = New-Object System.Drawing.Size(1, 1)
$owner.StartPosition = 'CenterScreen'
$owner.Opacity = 0

$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = 'Select a local repository folder'
$dlg.ValidateNames = $false
$dlg.CheckFileExists = $false
$dlg.CheckPathExists = $true
$dlg.FileName = 'Select this folder'
$dlg.Filter = 'Folders|*.'

try {
  $owner.Show()
  $owner.Activate()
  if ($dlg.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) {
    $selected = [System.IO.Path]::GetDirectoryName($dlg.FileName)
    if (-not [string]::IsNullOrWhiteSpace($selected)) {
      [Console]::Out.Write($selected)
    }
  }
} finally {
  $dlg.Dispose()
  $owner.Close()
  $owner.Dispose()
}
"#;
            let output = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-STA", "-Command", script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Failed to open folder picker: {}", e))?;
            if !output.status.success() {
                let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
                if !err.is_empty() {
                    append_log_line("ERROR", &format!("Folder picker failed: {}", err));
                    return Err(format!("Folder picker failed: {}", err));
                }
            }
            let selected = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if selected.is_empty() {
                Ok(None)
            } else {
                Ok(Some(selected))
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err("Native folder picker is currently configured for Windows.".into())
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn cmd_analyze_repo(
    app: AppHandle,
    url: String,
    mode: Option<String>,
    token_budget: Option<usize>,
) -> Result<AnalysisResultPayload, String> {
    let trimmed = url.trim().trim_matches('"').trim_matches('\'').to_string();
    let mode_norm = mode
        .unwrap_or_else(|| "blueprint".into())
        .trim()
        .to_lowercase();
    let budget = token_budget.unwrap_or(32_000).clamp(4_000, 128_000);
    let is_local_dir = std::path::Path::new(&trimmed).is_dir();

    append_log_line(
        "INFO",
        &format!("Starting analysis target={} mode={} budget={}", trimmed, mode_norm, budget),
    );

    let summary = if is_local_dir {
        let _ = app.emit("codeatlas://progress", "Scanning local folder (respecting .gitignore)…");
        let dir_owned = trimmed.clone();
        tokio::task::spawn_blocking(move || analyzer::analyze_local_directory(&dir_owned, budget))
            .await
            .map_err(|e| e.to_string())??
    } else {
        let _ = app.emit("codeatlas://progress", "Downloading & scanning repository archive…");
        let gh_token = get_github_token();
        analyzer::download_and_analyze(&trimmed, gh_token.as_deref(), budget).await?
    };

    let _ = app.emit(
        "codeatlas://progress",
        format!(
            "Scanned {} files ({} secrets redacted, ~{} tokens). Synthesizing…",
            summary.file_count, summary.secret_warnings, summary.estimated_tokens
        ),
    );

    let cfg = load_config();
    let api_key = get_api_key();

    let deps_block = if summary.dependencies.is_empty() {
        "None detected in standard manifests.".to_string()
    } else {
        summary
            .dependencies
            .iter()
            .take(35)
            .map(|d| format!("- `{}` `{}` ({})", d.name, d.version, d.source))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let redaction_block = if summary.redactions.is_empty() {
        "0 secret patterns matched.".to_string()
    } else {
        summary
            .redactions
            .iter()
            .take(25)
            .map(|r| format!("- `{}:{}` — `{}` ({})", r.file, r.line, r.rule, r.preview))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let system_prompt = format!(
        "# System Recreation Blueprint — {}\n\n\
         - **Primary Language:** {}\n\
         - **Files Scanned:** {}\n\
         - **License:** {}\n\
         - **Estimated Context:** ~{} tokens (budget: {} tokens)\n\
         - **Secrets Scrubbed Locally:** {}\n\n\
         ## Detected Dependencies\n{}\n\n\
         ## Redaction Manifest\n{}\n\n\
         ## Key Files\n{}\n\n\
         ## Sanitized Code Digest\n{}",
        summary.repo_name,
        summary.primary_language,
        summary.file_count,
        summary.source_license,
        summary.estimated_tokens,
        budget,
        summary.secret_warnings,
        deps_block,
        redaction_block,
        summary.file_tree.iter().take(45).cloned().collect::<Vec<_>>().join("\n"),
        summary.digest
    );

    let want_ai = mode_norm != "offline" && mode_norm != "quick";
    let has_model = !cfg.model_id.trim().is_empty();
    let can_call_llm = want_ai && has_model && (cfg.provider_preset == "Ollama" || api_key.is_some());

    let (final_prompt, mode_used, model_label) = if can_call_llm {
        match generate_completion(
            &cfg.base_url,
            api_key.as_deref(),
            &cfg.model_id,
            vec![
                ChatMessage {
                    role: "system".into(),
                    content: "You are a principal software architect. Produce a concise, complete recreation blueprint prompt for the provided repository.".into(),
                },
                ChatMessage {
                    role: "user".into(),
                    content: system_prompt.clone(),
                },
            ],
        )
        .await
        {
            Ok(ai_text) if !ai_text.trim().is_empty() => (ai_text, "blueprint".to_string(), cfg.model_id.clone()),
            Err(e) => {
                append_log_line("WARN", &format!("AI blueprint fallback to offline audit: {}", e));
                (system_prompt, "offline".to_string(), "offline-rust".to_string())
            }
            _ => (system_prompt, "offline".to_string(), "offline-rust".to_string()),
        }
    } else {
        (system_prompt, "offline".to_string(), "offline-rust".to_string())
    };

    let session_id = insert_session(
        &trimmed,
        &summary.repo_name,
        &summary.primary_language,
        summary.file_count,
        &final_prompt,
        &model_label,
        &summary.source_license,
        summary.secret_warnings,
    )?;

    let (symbol_count, edge_count) = code_graph::index_session_graph(session_id, &summary.indexed_files)
        .unwrap_or((0, 0));

    append_log_line(
        "INFO",
        &format!(
            "Completed analysis session_id={} files={} symbols={} edges={} secrets={}",
            session_id, summary.file_count, symbol_count, edge_count, summary.secret_warnings
        ),
    );

    Ok(AnalysisResultPayload {
        session_id,
        repo_name: summary.repo_name,
        branch: summary.branch,
        file_count: summary.file_count,
        primary_language: summary.primary_language,
        languages: summary.languages,
        source_license: summary.source_license,
        secret_warnings: summary.secret_warnings,
        redactions: summary.redactions,
        dependencies: summary.dependencies,
        estimated_tokens: summary.estimated_tokens,
        mode_used,
        symbol_count,
        edge_count,
        prompt: final_prompt,
    })
}

fn build_chat_messages(
    message: String,
    history: Vec<ChatMessage>,
    session_id: Option<i64>,
    micro_context: Option<&str>,
) -> Vec<ChatMessage> {
    let mut msgs = Vec::new();
    if let Some(id) = session_id {
        if let Ok(Some(sess)) = get_session(id) {
            let ctx = match micro_context {
                Some(mc) if !mc.trim().is_empty() => format!(
                    "You are CodeAtlas Copilot for {}. Always cite exact `path/to/file:line` references from the local code slices below.\n\n{}",
                    sess.repo_name, mc
                ),
                _ => format!(
                    "You are CodeAtlas Copilot for {}. Always cite exact `path/to/file:line` references when available.\n\nRepository Blueprint Context:\n{}",
                    sess.repo_name,
                    sess.generated_prompt.chars().take(10000).collect::<String>()
                ),
            };
            msgs.push(ChatMessage {
                role: "system".into(),
                content: ctx,
            });
        }
    }
    let already_has_tail = history
        .last()
        .map(|m| m.role == "user" && m.content.trim() == message.trim())
        .unwrap_or(false);
    msgs.extend(history);
    if !already_has_tail {
        msgs.push(ChatMessage {
            role: "user".into(),
            content: message,
        });
    }
    msgs
}

#[tauri::command]
fn cmd_search_symbols(
    session_id: i64,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<code_graph::SymbolNode>, String> {
    code_graph::search_symbols(session_id, &query, limit.unwrap_or(20))
}

#[tauri::command]
fn cmd_get_file_slice(
    session_id: i64,
    file_path: String,
    line: usize,
    radius: Option<usize>,
) -> Result<code_graph::FileSlice, String> {
    code_graph::get_file_slice(session_id, &file_path, line, radius.unwrap_or(18))
}

#[tauri::command]
fn cmd_get_graph_summary(session_id: i64) -> Result<code_graph::GraphSummary, String> {
    code_graph::get_graph_summary(session_id)
}

#[tauri::command]
fn cmd_get_symbol_neighbors(
    session_id: i64,
    target: String,
) -> Result<serde_json::Value, String> {
    let (outgoing, incoming) = code_graph::get_neighbors(session_id, &target)?;
    Ok(serde_json::json!({ "outgoing": outgoing, "incoming": incoming }))
}

#[tauri::command]
async fn cmd_chat(
    message: String,
    history: Vec<ChatMessage>,
    session_id: Option<i64>,
) -> Result<String, String> {
    if let Some(sid) = session_id {
        let route = code_graph::route_copilot_query(sid, &message);
        if let Some(direct) = route.direct_answer {
            return Ok(direct);
        }
        let cfg = load_config();
        let api_key = get_api_key();
        let is_local = cfg.base_url.contains("localhost") || cfg.base_url.contains("127.0.0.1");
        if !is_local && api_key.as_deref().unwrap_or("").is_empty() {
            return Err("No API key configured. Open Settings to paste an OpenRouter, Groq, or OpenAI key.".into());
        }
        let mc = if route.tier == 1 {
            Some(route.context_block.as_str())
        } else {
            None
        };
        let msgs = build_chat_messages(message, history, session_id, mc);
        return generate_completion(&cfg.base_url, api_key.as_deref(), &cfg.model_id, msgs).await;
    }

    let cfg = load_config();
    let api_key = get_api_key();
    let is_local = cfg.base_url.contains("localhost") || cfg.base_url.contains("127.0.0.1");
    if !is_local && api_key.as_deref().unwrap_or("").is_empty() {
        return Err("No API key configured. Open Settings to paste an OpenRouter, Groq, or OpenAI key.".into());
    }
    let msgs = build_chat_messages(message, history, session_id, None);
    generate_completion(&cfg.base_url, api_key.as_deref(), &cfg.model_id, msgs).await
}

#[tauri::command]
fn cmd_stop_chat() {
    chat_cancel_flag().store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn cmd_chat_stream(
    window: tauri::WebviewWindow,
    message: String,
    history: Vec<ChatMessage>,
    session_id: Option<i64>,
) -> Result<String, String> {
    let route = session_id.map(|sid| code_graph::route_copilot_query(sid, &message));

    if let Some(ref r) = route {
        if let Ok(meta_json) = serde_json::to_string(&serde_json::json!({
            "tier": r.tier,
            "tier_label": r.tier_label,
            "estimated_tokens": r.estimated_tokens,
            "matched_symbols": r.matched_symbols,
        })) {
            let _ = window.eval(&format!(
                "window.dispatchEvent(new CustomEvent('codeatlas:chat-meta', {{ detail: {} }}));",
                meta_json
            ));
        }
        if let Some(ref direct) = r.direct_answer {
            if let Ok(json_delta) = serde_json::to_string(direct) {
                let _ = window.eval(&format!(
                    "window.dispatchEvent(new CustomEvent('codeatlas:chat-chunk', {{ detail: {} }}));",
                    json_delta
                ));
            }
            return Ok(direct.clone());
        }
    }

    let cfg = load_config();
    let api_key = get_api_key();
    let is_local = cfg.base_url.contains("localhost") || cfg.base_url.contains("127.0.0.1");
    if !is_local && api_key.as_deref().unwrap_or("").is_empty() {
        return Err("No API key configured. Open Settings to paste an OpenRouter, Groq, or OpenAI key.".into());
    }
    if cfg.model_id.trim().is_empty() {
        return Err("No model selected. Open Settings and pick a free or paid model first.".into());
    }

    let cancel = chat_cancel_flag();
    cancel.store(false, Ordering::Relaxed);

    let micro_ctx = route
        .as_ref()
        .filter(|r| r.tier == 1 && !r.context_block.is_empty())
        .map(|r| r.context_block.as_str());
    let msgs = build_chat_messages(message, history, session_id, micro_ctx);
    let win_chunk = window.clone();

    let result = generate_completion_stream(
        &cfg.base_url,
        api_key.as_deref(),
        &cfg.model_id,
        msgs,
        cancel,
        move |delta| {
            if let Ok(json_delta) = serde_json::to_string(delta) {
                let _ = win_chunk.eval(&format!(
                    "window.dispatchEvent(new CustomEvent('codeatlas:chat-chunk', {{ detail: {} }}));",
                    json_delta
                ));
            }
        },
    )
    .await;

    if let Err(ref e) = result {
        append_log_line("ERROR", &format!("Copilot stream failed: {}", e));
    }
    result
}

#[tauri::command]
fn cmd_export_prompt(id: i64, format: String) -> Result<export::ExportResult, String> {
    let session = get_session(id)?.ok_or_else(|| format!("Session {id} not found"))?;
    export::export_session(&session, &format)
}

#[tauri::command]
fn cmd_compute_blast_radius(session_id: i64) -> Result<diff_audit::BlastRadiusReport, String> {
    diff_audit::compute_blast_radius(session_id)
}

#[tauri::command]
fn cmd_list_chat_threads() -> Result<Vec<ChatThreadRecord>, String> {
    list_chat_threads()
}

#[tauri::command]
fn cmd_get_chat_messages(thread_id: i64) -> Result<Vec<ChatMessageRecord>, String> {
    get_chat_thread_messages(thread_id)
}

#[tauri::command]
fn cmd_create_chat_thread(
    session_id: Option<i64>,
    repo_name: String,
    title: String,
) -> Result<ChatThreadRecord, String> {
    create_chat_thread(session_id, &repo_name, &title)
}

#[tauri::command]
fn cmd_append_chat_message(
    thread_id: i64,
    role: String,
    content: String,
    route_meta_json: Option<String>,
) -> Result<i64, String> {
    append_chat_message(thread_id, &role, &content, route_meta_json.as_deref())
}

#[tauri::command]
fn cmd_delete_chat_thread(thread_id: i64) -> Result<(), String> {
    delete_chat_thread(thread_id)
}

#[tauri::command]
async fn cmd_check_for_update() -> Result<updater::UpdateInfo, String> {
    updater::check_for_update().await
}

#[tauri::command]
async fn cmd_install_update(download_url: String, asset_name: String) -> Result<String, String> {
    updater::download_and_install_update(&download_url, &asset_name).await
}

pub fn run_mcp_server() {
    mcp::run_stdio_mcp_server();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    use tauri::Manager;
    tauri::Builder::default()
        .setup(|app| {
            append_log_line("INFO", &format!("CodeAtlas v{} started", env!("CARGO_PKG_VERSION")));
            if let Some(win) = app.get_webview_window("main") {
                let cfg = load_config();
                if let Some(ws) = cfg.window_state {
                    if ws.width >= 640 && ws.height >= 480 {
                        let _ = win.set_size(tauri::PhysicalSize::new(ws.width, ws.height));
                    }
                    if ws.x > -10000 && ws.y > -10000 && ws.x < 10000 && ws.y < 10000 {
                        let _ = win.set_position(tauri::PhysicalPosition::new(ws.x, ws.y));
                    }
                    if ws.maximized {
                        let _ = win.maximize();
                    }
                }

                let win_handle = win.clone();
                win.on_window_event(move |event| match event {
                    tauri::WindowEvent::CloseRequested { .. } => {
                        let maximized = win_handle.is_maximized().unwrap_or(false);
                        let pos = win_handle.outer_position().ok();
                        let size = win_handle.inner_size().ok();
                        if let (Some(p), Some(s)) = (pos, size) {
                            if s.width >= 640 && s.height >= 480 {
                                let mut c = load_config();
                                c.window_state = Some(config::WindowState {
                                    x: p.x,
                                    y: p.y,
                                    width: s.width,
                                    height: s.height,
                                    maximized,
                                });
                                let _ = save_config(&c);
                            }
                        }
                    }
                    tauri::WindowEvent::DragDrop(drag_event) => match drag_event {
                        tauri::DragDropEvent::Enter { .. } => {
                            let _ = win_handle.eval(
                                "window.dispatchEvent(new CustomEvent('codeatlas:drag-state', { detail: true }));",
                            );
                        }
                        tauri::DragDropEvent::Leave => {
                            let _ = win_handle.eval(
                                "window.dispatchEvent(new CustomEvent('codeatlas:drag-state', { detail: false }));",
                            );
                        }
                        tauri::DragDropEvent::Drop { paths, .. } => {
                            let _ = win_handle.eval(
                                "window.dispatchEvent(new CustomEvent('codeatlas:drag-state', { detail: false }));",
                            );
                            if let Some(first) = paths.first() {
                                let target = if first.is_dir() {
                                    Some(first.clone())
                                } else {
                                    first.parent().map(|p| p.to_path_buf())
                                };
                                if let Some(dir) = target {
                                    let dir_str = dir.to_string_lossy().to_string();
                                    if let Ok(json_path) = serde_json::to_string(&dir_str) {
                                        let _ = win_handle.eval(&format!(
                                            "window.dispatchEvent(new CustomEvent('codeatlas:folder-dropped', {{ detail: {} }}));",
                                            json_path
                                        ));
                                    }
                                }
                            }
                        }
                        _ => {}
                    },
                    _ => {}
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            cmd_get_config,
            cmd_save_config,
            cmd_list_models,
            cmd_test_connection,
            cmd_health,
            cmd_get_diagnostics,
            cmd_list_sessions,
            cmd_get_session,
            cmd_delete_session,
            cmd_window_minimize,
            cmd_window_toggle_maximize,
            cmd_window_close,
            cmd_window_start_dragging,
            cmd_pick_local_folder,
            cmd_analyze_repo,
            cmd_search_symbols,
            cmd_get_file_slice,
            cmd_get_graph_summary,
            cmd_get_symbol_neighbors,
            cmd_chat,
            cmd_chat_stream,
            cmd_stop_chat,
            cmd_export_prompt,
            cmd_compute_blast_radius,
            cmd_list_chat_threads,
            cmd_get_chat_messages,
            cmd_create_chat_thread,
            cmd_append_chat_message,
            cmd_delete_chat_thread,
            cmd_check_for_update,
            cmd_install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running CodeAtlas Tauri desktop application");
}
