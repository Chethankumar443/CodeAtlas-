use codeatlas_lib::{
    analyzer, code_graph, config,
    database::{self, HealthStats, SessionRecord},
    diff_audit::{self, BlastRadiusReport},
    export, llm, updater,
};
use crossterm::{
    cursor::{Hide, Show},
    event::{
        self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste,
        EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers, MouseEventKind,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame, Terminal,
};
use std::fs;
use std::io::{self, Stdout};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const BANNER: [&str; 5] = [
    " ██████  ██████  ██████  ███████  █████  ████████ ██       █████  ███████",
    "██      ██    ██ ██   ██ ██      ██   ██    ██    ██      ██   ██ ██     ",
    "██      ██    ██ ██   ██ █████   ███████    ██    ██      ███████ ███████",
    "██      ██    ██ ██   ██ ██      ██   ██    ██    ██      ██   ██      ██",
    " ██████  ██████  ██████  ███████ ██   ██    ██    ███████ ██   ██ ███████",
];

// (command, type_badge, description, runs_immediately)
const SLASH_COMMANDS: [(&str, &str, &str, bool); 21] = [
    ("/copilot", "ARG", "Ask CodeAtlas Copilot (default mode)", false),
    ("/analyze", "ARG", "Index local folder or GitHub URL", false),
    ("/repos", "RUN", "List locally indexed repositories", true),
    ("/use", "ARG", "Switch active repository (<id|name>)", false),
    ("/search", "ARG", "0-token FTS5 symbol search", false),
    ("/slice", "ARG", "Redacted code slice (<file> <line>)", false),
    ("/neighbors", "ARG", "Incoming & outgoing import edges", false),
    ("/summary", "RUN", "File, symbol, edge & secret counts", true),
    ("/audit", "RUN", "Offline git blast-radius & license risk", true),
    ("/export", "ARG", "Export spec + Redaction Certificate", false),
    ("/delete", "ARG", "Delete session with inline [y/N]", false),
    ("/connect", "RUN", "Connect provider & save API key", true),
    ("/settings", "RUN", "Provider, keys, limits & MCP config", true),
    ("/models", "RUN", "Fetch & pick active LLM model", true),
    ("/mcp", "RUN", "Show local stdio MCP server config", true),
    ("/status", "RUN", "SQLite, config, model & keyring health", true),
    ("/update", "RUN", "Check GitHub Releases for updates", true),
    ("/clear", "RUN", "Clear stream & restore banner", true),
    ("/setup", "RUN", "3-step first-run setup wizard", true),
    ("/help", "RUN", "Interactive commands & shortcuts guide", true),
    ("/quit", "RUN", "Exit CodeAtlas", true),
];

const PROVIDERS: [&str; 11] = [
    "OpenAI",
    "OpenRouter",
    "Groq",
    "Gemini",
    "DeepSeek",
    "xAI",
    "HuggingFace",
    "Fireworks",
    "Together",
    "Anthropic",
    "Ollama",
];

const SPEND_ACTIONS: [&str; 2] = ["warn", "block"];

const EXPORT_FORMATS: [&str; 5] = ["agents_md", "cursorrules", "claude_md", "markdown", "pdf"];
const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];
const COLLAPSE_PREVIEW_LINES: usize = 8;
const POPUP_MAX_ROWS: usize = 8;

/// Pure monochrome black-and-white palette aligned with CodeAtlas Desktop.
/// Uses neutral zinc/grayscale hierarchy and respects `NO_COLOR`.
#[derive(Debug, Clone, Copy)]
struct Theme {
    no_color: bool,
    fg_bright: Color,
    fg_muted: Color,
    bg_selected: Color,
    border_dim: Color,
    border_active: Color,
    warn: Color,
    err: Color,
}

impl Theme {
    fn detect() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self {
            no_color,
            fg_bright: Color::Rgb(250, 250, 250),     // zinc-50 (crisp white)
            fg_muted: Color::Rgb(140, 140, 150),      // neutral gray
            bg_selected: Color::Rgb(39, 39, 42),      // zinc-800 (subtle selection fill)
            border_dim: Color::Rgb(63, 63, 70),       // zinc-700
            border_active: Color::Rgb(228, 228, 231), // zinc-200
            warn: Color::Rgb(212, 212, 216),          // zinc-300 (quiet monochrome warn)
            err: Color::Rgb(248, 113, 113),           // soft red strictly for errors
        }
    }

    fn text(&self) -> Style {
        Style::default()
    }

    fn bold(&self) -> Style {
        Style::default().add_modifier(Modifier::BOLD)
    }

    fn dim(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::DIM)
        } else {
            Style::default().fg(self.fg_muted)
        }
    }

    fn accent(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.fg_bright)
        }
    }

    fn accent_bold(&self) -> Style {
        self.accent().add_modifier(Modifier::BOLD)
    }

    fn accent_border(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::DIM)
        } else {
            Style::default().fg(self.border_dim)
        }
    }

    fn selected(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
        } else {
            Style::default()
                .bg(self.bg_selected)
                .fg(self.fg_bright)
                .add_modifier(Modifier::BOLD)
        }
    }

    fn selected_muted(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            Style::default().bg(self.bg_selected).fg(self.fg_muted)
        }
    }

    fn badge_run(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.border_active)
        }
    }

    fn badge_arg(&self) -> Style {
        self.dim()
    }

    fn warn(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.warn).add_modifier(Modifier::BOLD)
        }
    }

    fn err(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::default().fg(self.err).add_modifier(Modifier::BOLD)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineTone {
    Normal,
    Bold,
    Dim,
    Accent,
    Warn,
    Err,
    Echo,
}

#[derive(Debug, Clone)]
struct StyledLine {
    text: String,
    tone: LineTone,
}

impl StyledLine {
    fn new(text: impl Into<String>, tone: LineTone) -> Self {
        Self {
            text: text.into(),
            tone,
        }
    }
}

#[derive(Debug, Clone)]
struct StreamBlock {
    lines: Vec<StyledLine>,
    collapsible: bool,
    collapsed: bool,
}

impl StreamBlock {
    fn plain(lines: Vec<StyledLine>) -> Self {
        Self {
            lines,
            collapsible: false,
            collapsed: false,
        }
    }

    fn collapsible(lines: Vec<StyledLine>) -> Self {
        let should_collapse = lines.len() > COLLAPSE_PREVIEW_LINES + 2;
        Self {
            lines,
            collapsible: should_collapse,
            collapsed: should_collapse,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PopupKind {
    None,
    Slash,
    FileAt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalKind {
    None,
    Settings,
    Models,
    Help,
    Onboarding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Keys,
    Model,
    Limits,
    Mcp,
}

impl SettingsTab {
    fn next(self) -> Self {
        match self {
            Self::Keys => Self::Model,
            Self::Model => Self::Limits,
            Self::Limits => Self::Mcp,
            Self::Mcp => Self::Keys,
        }
    }

    fn prev(self) -> Self {
        match self {
            Self::Keys => Self::Mcp,
            Self::Model => Self::Keys,
            Self::Limits => Self::Model,
            Self::Mcp => Self::Limits,
        }
    }
}

#[derive(Debug, Clone)]
struct EditField {
    label: String,
    key: &'static str,
    value: String,
    masked: bool,
}

enum WorkerMsg {
    AnalyzeDone(Result<(i64, Vec<StyledLine>), String>),
    AuditDone(Result<BlastRadiusReport, String>),
    ShellDone(Result<Vec<StyledLine>, String>),
    UpdateDone(Result<String, String>),
    ModelsLoaded(Result<Vec<llm::ModelInfo>, String>),
    ConnTested(Result<String, String>),
    CopilotChunk(String),
    CopilotDone(Result<String, String>),
}

/// Panic-safe terminal guard: owns the Terminal so Drop ALWAYS restores
/// raw mode, mouse capture, bracketed paste, cursor, and alternate screen.
struct TerminalGuard {
    terminal: Terminal<ratatui::backend::CrosstermBackend<Stdout>>,
}

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(
            stdout,
            EnterAlternateScreen,
            Hide,
            EnableBracketedPaste,
            EnableMouseCapture
        )?;
        let backend = ratatui::backend::CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend)?;
        Ok(Self { terminal })
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        use std::io::Write;
        let _ = disable_raw_mode();
        let _ = execute!(
            self.terminal.backend_mut(),
            DisableMouseCapture,
            DisableBracketedPaste,
            Show,
            LeaveAlternateScreen
        );
        let _ = self.terminal.backend_mut().flush();
    }
}

struct App {
    theme: Theme,
    cfg: config::AppConfig,
    sessions: Vec<SessionRecord>,
    active_session_id: Option<i64>,
    file_cache: Vec<String>,
    health: Option<HealthStats>,

    stream: Vec<StreamBlock>,
    scroll_offset: u16,
    max_scroll: u16,
    viewport_height: u16,

    input: String,
    cursor: usize, // char index within `input`
    history: Vec<String>,
    history_idx: Option<usize>,

    popup_idx: usize,
    popup_scroll: usize,
    pending_delete: Option<(i64, String)>,

    modal: ModalKind,
    settings_tab: SettingsTab,
    modal_idx: usize,
    modal_scroll: usize,
    edit_field: Option<EditField>,
    modal_note: Option<(String, LineTone)>,
    models_list: Vec<llm::ModelInfo>,
    models_filter: String,
    onboarding_step: usize,
    onboarding_target: String,

    copilot_mode: bool,
    copilot_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    copilot_messages: Vec<llm::ChatMessage>,
    copilot_stream_buf: String,
    copilot_stream_block_idx: Option<usize>,
    active_thread_id: Option<i64>,
    active_thread_key: Option<String>,

    status_note: String,
    status_tone: LineTone,
    update_badge: Option<String>,
    busy: bool,
    tick: usize,
    last_esc: Option<Instant>,
    should_quit: bool,

    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
}

impl App {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            theme: Theme::detect(),
            cfg: config::load_config(),
            sessions: Vec::new(),
            active_session_id: None,
            file_cache: Vec::new(),
            health: None,
            stream: Vec::new(),
            scroll_offset: 0,
            max_scroll: 0,
            viewport_height: 12,
            input: String::new(),
            cursor: 0,
            history: load_history(),
            history_idx: None,
            popup_idx: 0,
            popup_scroll: 0,
            pending_delete: None,
            modal: ModalKind::None,
            settings_tab: SettingsTab::Keys,
            modal_idx: 0,
            modal_scroll: 0,
            edit_field: None,
            modal_note: None,
            models_list: Vec::new(),
            models_filter: String::new(),
            onboarding_step: 0,
            onboarding_target: String::from("."),
            copilot_mode: true,
            copilot_cancel: None,
            copilot_messages: Vec::new(),
            copilot_stream_buf: String::new(),
            copilot_stream_block_idx: None,
            active_thread_id: None,
            active_thread_key: None,
            status_note: String::from("copilot ready"),
            status_tone: LineTone::Dim,
            update_badge: None,
            busy: false,
            tick: 0,
            last_esc: None,
            should_quit: false,
            tx,
            rx,
        };
        app.reload_sessions();
        if !app.cfg.first_run_complete && app.sessions.is_empty() {
            app.modal = ModalKind::Onboarding;
        }
        app.spawn_update_check();
        app
    }

    fn reload_sessions(&mut self) {
        self.health = database::health_stats().ok();
        if let Ok(list) = database::list_sessions(None) {
            self.sessions = list;
            if self.sessions.is_empty() {
                self.active_session_id = None;
                self.file_cache.clear();
            } else if self.active_session_id.is_none()
                || !self.sessions.iter().any(|s| Some(s.id) == self.active_session_id)
            {
                self.active_session_id = Some(self.sessions[0].id);
                self.refresh_file_cache();
            } else {
                self.refresh_file_cache();
            }
        }
    }

    fn refresh_file_cache(&mut self) {
        self.file_cache.clear();
        let Some(id) = self.active_session_id else {
            return;
        };
        if let Ok(files) = code_graph::list_indexed_files(id) {
            self.file_cache = files;
        }
    }

    fn active_session(&self) -> Option<&SessionRecord> {
        self.active_session_id
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
    }

    fn active_session_name(&self) -> &str {
        self.active_session()
            .map(|s| s.repo_name.as_str())
            .unwrap_or("no repo")
    }

    fn set_status(&mut self, msg: impl Into<String>, tone: LineTone) {
        self.status_note = msg.into();
        self.status_tone = tone;
    }

    fn set_input(&mut self, val: String) {
        self.cursor = val.chars().count();
        self.input = val;
        self.popup_idx = 0;
        self.popup_scroll = 0;
    }

    fn insert_char(&mut self, c: char) {
        let byte_idx = char_to_byte_idx(&self.input, self.cursor);
        self.input.insert(byte_idx, c);
        self.cursor += 1;
        self.popup_idx = 0;
        self.popup_scroll = 0;
    }

    fn delete_char_before_cursor(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev_char = self.cursor - 1;
        let byte_idx = char_to_byte_idx(&self.input, prev_char);
        self.input.remove(byte_idx);
        self.cursor = prev_char;
        self.popup_idx = 0;
        self.popup_scroll = 0;
    }

    fn push_block(&mut self, block: StreamBlock) {
        self.stream.push(block);
        self.scroll_offset = 0;
    }

    fn push_line(&mut self, text: impl Into<String>, tone: LineTone) {
        self.push_block(StreamBlock::plain(vec![StyledLine::new(text, tone)]));
    }

    fn push_echo(&mut self, cmd: &str) {
        self.push_line(format!("▸ {cmd}"), LineTone::Echo);
    }

    fn active_popup(&self) -> PopupKind {
        if self.pending_delete.is_some() {
            return PopupKind::None;
        }
        if self.input.starts_with('/') && !self.input.contains(' ') {
            return PopupKind::Slash;
        }
        if let Some(tok) = self.current_at_token() {
            if !tok.contains('#') {
                return PopupKind::FileAt;
            }
        }
        PopupKind::None
    }

    fn current_at_token(&self) -> Option<&str> {
        let last = self.input.split_whitespace().last()?;
        if last.starts_with('@') && !self.input.ends_with(' ') {
            Some(&last[1..])
        } else {
            None
        }
    }

    fn filtered_slash(&self) -> Vec<(&'static str, &'static str, &'static str, bool)> {
        let needle = self.input.to_lowercase();
        let raw_q = needle.trim_start_matches('/');
        SLASH_COMMANDS
            .iter()
            .copied()
            .filter(|(cmd, _, desc, _)| {
                cmd.starts_with(&needle) || desc.to_lowercase().contains(raw_q)
            })
            .collect()
    }

    fn filtered_files(&self) -> Vec<String> {
        let needle = self.current_at_token().unwrap_or("").to_lowercase();
        self.file_cache
            .iter()
            .filter(|f| needle.is_empty() || f.to_lowercase().contains(&needle))
            .cloned()
            .collect()
    }

    fn popup_len(&self) -> usize {
        match self.active_popup() {
            PopupKind::Slash => self.filtered_slash().len(),
            PopupKind::FileAt => self.filtered_files().len(),
            PopupKind::None => 0,
        }
    }

    fn sync_popup_scroll(&mut self, total: usize) {
        if total == 0 {
            self.popup_idx = 0;
            self.popup_scroll = 0;
            return;
        }
        if self.popup_idx >= total {
            self.popup_idx = total - 1;
        }
        if self.popup_idx < self.popup_scroll {
            self.popup_scroll = self.popup_idx;
        } else if self.popup_idx >= self.popup_scroll + POPUP_MAX_ROWS {
            self.popup_scroll = self.popup_idx + 1 - POPUP_MAX_ROWS;
        }
    }

    fn accept_popup(&mut self) {
        match self.active_popup() {
            PopupKind::Slash => {
                let items = self.filtered_slash();
                if let Some((cmd, _, _, _)) = items.get(self.popup_idx) {
                    self.set_input(format!("{cmd} "));
                }
            }
            PopupKind::FileAt => {
                let items = self.filtered_files();
                if let Some(file) = items.get(self.popup_idx) {
                    if let Some(pos) = self.input.rfind('@') {
                        let mut next = self.input[..pos].to_string();
                        next.push('@');
                        next.push_str(file);
                        next.push('#');
                        self.set_input(next);
                    }
                }
            }
            PopupKind::None => {}
        }
    }

    fn submit(&mut self) {
        let raw = self.input.trim().to_string();
        self.set_input(String::new());
        self.history_idx = None;
        if raw.is_empty() {
            return;
        }
        if self.history.last().map(|s| s.as_str()) != Some(raw.as_str()) {
            self.history.push(raw.clone());
            if self.history.len() > 80 {
                self.history.remove(0);
            }
            save_history(&self.history);
        }
        self.push_echo(&raw);

        if let Some(shell_cmd) = raw.strip_prefix('!') {
            let cmd = shell_cmd.trim().to_string();
            if cmd.is_empty() {
                self.push_line("  usage: ! <shell command>", LineTone::Dim);
            } else {
                self.spawn_shell(cmd);
            }
            return;
        }

        if let Some((file, line)) = parse_at_slice(&raw) {
            self.run_slice(&file, line);
            return;
        }

        if let Some(rest) = raw.strip_prefix('/') {
            let (cmd, arg) = parse_slash_command(rest);
            self.run_slash(&cmd, &arg);
            return;
        }

        if Path::new(&raw).is_dir() || raw.contains("github.com/") {
            self.spawn_analyze(raw);
            return;
        }

        if self.copilot_mode {
            self.run_copilot(&raw);
        } else {
            self.run_search(&raw);
        }
    }

    fn run_slash(&mut self, cmd: &str, arg: &str) {
        match cmd {
            "copilot" | "ask" | "chat" => {
                self.copilot_mode = true;
                if arg.is_empty() {
                    self.set_status("copilot mode active", LineTone::Accent);
                    self.push_line("  copilot mode active — ask anything about the active repo.", LineTone::Dim);
                } else {
                    self.run_copilot(arg);
                }
            }
            "analyze" | "index" => {
                let target = if arg.is_empty() { "." } else { arg };
                self.spawn_analyze(target.to_string());
            }
            "repos" | "repo" => self.run_repos(),
            "use" | "switch" => self.run_use(arg),
            "search" | "find" | "s" => {
                if arg.is_empty() {
                    self.push_line("  usage: /search <query>", LineTone::Dim);
                } else {
                    self.run_search(arg);
                }
            }
            "slice" => {
                let parts: Vec<&str> = arg.split_whitespace().collect();
                if parts.len() < 2 {
                    self.push_line("  usage: /slice <file> <line>", LineTone::Dim);
                    return;
                }
                match parts[1].parse::<usize>() {
                    Ok(line) => self.run_slice(parts[0], line),
                    Err(_) => self.push_line(
                        format!("  [ERR] invalid line number '{}'", parts[1]),
                        LineTone::Err,
                    ),
                }
            }
            "neighbors" | "imports" => {
                if arg.is_empty() {
                    self.push_line("  usage: /neighbors <file>", LineTone::Dim);
                } else {
                    self.run_neighbors(arg);
                }
            }
            "summary" | "graph" => self.run_summary(),
            "audit" | "risk" => self.spawn_audit(),
            "export" => self.run_export(arg),
            "delete" | "rm" => self.prompt_delete(arg),
            "connect" | "auth" | "keys" => self.open_settings(SettingsTab::Keys),
            "settings" | "config" => self.open_settings(SettingsTab::Keys),
            "models" | "model" => self.open_models(),
            "mcp" => self.run_mcp(),
            "status" => self.run_status(),
            "update" => self.spawn_update_check(),
            "clear" => {
                self.stream.clear();
                self.copilot_messages.clear();
                self.copilot_stream_buf.clear();
                self.copilot_stream_block_idx = None;
                self.scroll_offset = 0;
                self.set_status("cleared", LineTone::Dim);
            }
            "setup" | "onboarding" | "tour" => self.open_onboarding(),
            "help" | "?" => self.open_help(),
            "quit" | "exit" | "q" => self.should_quit = true,
            other => {
                self.push_line(
                    format!("  [WARN] unknown command '/{other}'. Type /help."),
                    LineTone::Warn,
                );
            }
        }
    }

    fn run_repos(&mut self) {
        self.reload_sessions();
        if self.sessions.is_empty() {
            self.push_line("  No repositories indexed yet. Run /analyze .", LineTone::Dim);
            return;
        }
        let mut lines = Vec::new();
        for s in &self.sessions {
            let active = Some(s.id) == self.active_session_id;
            let mark = if active { "▸" } else { " " };
            let tone = if active { LineTone::Bold } else { LineTone::Normal };
            lines.push(StyledLine::new(
                format!(
                    "  {mark} #{:<3} {:<28} {:<10} {:>4} files  [{}]",
                    s.id,
                    truncate(&s.repo_name, 27),
                    truncate(&s.language, 9),
                    s.file_count,
                    s.source_license
                ),
                tone,
            ));
        }
        self.push_block(StreamBlock::plain(lines));
    }

    fn run_use(&mut self, arg: &str) {
        if arg.is_empty() {
            self.push_line("  usage: /use <id|name>", LineTone::Dim);
            return;
        }
        let needle = arg.to_lowercase();
        let found = if let Ok(id) = arg.parse::<i64>() {
            self.sessions.iter().find(|s| s.id == id).cloned()
        } else {
            self.sessions
                .iter()
                .find(|s| s.repo_name.to_lowercase().contains(&needle))
                .cloned()
        };
        match found {
            Some(s) => {
                self.active_session_id = Some(s.id);
                self.refresh_file_cache();
                self.push_line(
                    format!("  [OK] active repo -> {} (#{})", s.repo_name, s.id),
                    LineTone::Accent,
                );
                self.set_status(format!("active: {}", s.repo_name), LineTone::Dim);
            }
            None => self.push_line(
                format!("  [WARN] no indexed repo matching '{arg}'"),
                LineTone::Warn,
            ),
        }
    }

    fn run_search(&mut self, query: &str) {
        let Some(session_id) = self.active_session_id else {
            self.push_line("  [WARN] no repository indexed. Run /analyze .", LineTone::Warn);
            return;
        };
        match code_graph::search_symbols(session_id, query, 30) {
            Ok(hits) if hits.is_empty() => {
                self.push_line(format!("  No symbols matching '{query}'."), LineTone::Dim);
            }
            Ok(hits) => {
                let count = hits.len();
                let mut lines = vec![StyledLine::new(
                    format!("  {count} symbol(s) for '{query}' (0 tokens):"),
                    LineTone::Dim,
                )];
                for sym in hits {
                    lines.push(StyledLine::new(
                        format!(
                            "  {:<8} {:<26} {}:{}",
                            sym.kind,
                            truncate(&sym.name, 25),
                            sym.file_path,
                            sym.line
                        ),
                        LineTone::Normal,
                    ));
                }
                self.push_block(StreamBlock::collapsible(lines));
                self.set_status(format!("{count} hit(s)"), LineTone::Accent);
            }
            Err(e) => self.push_line(format!("  [ERR] {e}"), LineTone::Err),
        }
    }

    fn run_slice(&mut self, file: &str, center_line: usize) {
        let Some(session_id) = self.active_session_id else {
            self.push_line("  [WARN] no repository indexed. Run /analyze .", LineTone::Warn);
            return;
        };
        match code_graph::get_file_slice(session_id, file, center_line, 12) {
            Ok(slice) => {
                let mut lines = vec![StyledLine::new(
                    format!(
                        "  {}  (lines {}-{} of {})",
                        slice.file_path, slice.start_line, slice.end_line, slice.total_lines
                    ),
                    LineTone::Bold,
                )];
                for ln in slice.lines {
                    let is_hl = ln.line_number == slice.highlight_line;
                    let mark = if is_hl { "▸" } else { " " };
                    lines.push(StyledLine::new(
                        format!("  {mark} {:>4} │ {}", ln.line_number, ln.text),
                        if is_hl { LineTone::Accent } else { LineTone::Normal },
                    ));
                }
                self.push_block(StreamBlock::collapsible(lines));
            }
            Err(e) => self.push_line(format!("  [ERR] {e}"), LineTone::Err),
        }
    }

    fn run_neighbors(&mut self, target: &str) {
        let Some(session_id) = self.active_session_id else {
            self.push_line("  [WARN] no repository indexed. Run /analyze .", LineTone::Warn);
            return;
        };
        match code_graph::get_neighbors(session_id, target) {
            Ok((outgoing, incoming)) => {
                let mut lines = vec![StyledLine::new(
                    format!("  Outgoing imports ({}):", outgoing.len()),
                    LineTone::Dim,
                )];
                for e in outgoing {
                    lines.push(StyledLine::new(format!("    → {}", e.to_module), LineTone::Normal));
                }
                lines.push(StyledLine::new(
                    format!("  Incoming importers ({}):", incoming.len()),
                    LineTone::Dim,
                ));
                for e in incoming {
                    lines.push(StyledLine::new(format!("    ← {}", e.from_file), LineTone::Normal));
                }
                self.push_block(StreamBlock::collapsible(lines));
            }
            Err(e) => self.push_line(format!("  [ERR] {e}"), LineTone::Err),
        }
    }

    fn run_summary(&mut self) {
        let Some(session_id) = self.active_session_id else {
            self.push_line("  [WARN] no repository indexed. Run /analyze .", LineTone::Warn);
            return;
        };
        match code_graph::get_graph_summary(session_id) {
            Ok(sum) => {
                let secrets = self.active_session().map(|s| s.secret_warnings).unwrap_or(0);
                let mut lines = vec![StyledLine::new(
                    format!(
                        "  {}  |  {} files  ·  {} symbols  ·  {} edges  ·  {} secrets",
                        self.active_session_name(),
                        sum.file_count,
                        sum.symbol_count,
                        sum.edge_count,
                        secrets
                    ),
                    LineTone::Bold,
                )];
                for sym in sum.top_symbols.iter().take(8) {
                    lines.push(StyledLine::new(
                        format!(
                            "    {:<8} {:<24} {}:{}",
                            sym.kind,
                            truncate(&sym.name, 23),
                            sym.file_path,
                            sym.line
                        ),
                        LineTone::Dim,
                    ));
                }
                self.push_block(StreamBlock::collapsible(lines));
            }
            Err(e) => self.push_line(format!("  [ERR] {e}"), LineTone::Err),
        }
    }

    fn run_export(&mut self, arg: &str) {
        let Some(session_id) = self.active_session_id else {
            self.push_line("  [WARN] no repository indexed. Run /analyze .", LineTone::Warn);
            return;
        };
        let fmt = if arg.is_empty() {
            self.push_line(
                format!("  formats: {}", EXPORT_FORMATS.join(" | ")),
                LineTone::Dim,
            );
            return;
        } else {
            arg.trim().to_lowercase()
        };
        match database::get_session(session_id).and_then(|opt| {
            let s = opt.ok_or_else(|| format!("Session #{session_id} not found"))?;
            export::export_session(&s, &fmt)
        }) {
            Ok(res) => self.push_line(
                format!("  [OK] exported {} -> {}", res.format, res.path),
                LineTone::Accent,
            ),
            Err(e) => self.push_line(format!("  [ERR] {e}"), LineTone::Err),
        }
    }

    fn prompt_delete(&mut self, arg: &str) {
        let Ok(id) = arg.trim().parse::<i64>() else {
            self.push_line("  usage: /delete <session_id>", LineTone::Dim);
            return;
        };
        let Some(s) = self.sessions.iter().find(|s| s.id == id).cloned() else {
            self.push_line(format!("  [WARN] session #{id} not found"), LineTone::Warn);
            return;
        };
        self.pending_delete = Some((s.id, s.repo_name.clone()));
        self.push_line(
            format!("  Delete '{}' (session #{})? [y/N]", s.repo_name, s.id),
            LineTone::Warn,
        );
    }

    fn run_status(&mut self) {
        self.reload_sessions();
        let cfg = config::load_config();
        let api_key = if config::get_api_key().is_some() { "set" } else { "not set" };
        let gh_tok = if config::get_github_token().is_some() { "set" } else { "not set" };
        let db = self
            .health
            .as_ref()
            .map(|h| {
                format!(
                    "{} ({:.1} KB, {} repos, {:.1} GB free)",
                    h.db_path, h.db_size_kb, h.session_count, h.disk_free_gb
                )
            })
            .unwrap_or_else(|| "unavailable".into());
        self.push_block(StreamBlock::plain(vec![
            StyledLine::new(format!("  CodeAtlas v{VERSION}"), LineTone::Bold),
            StyledLine::new(format!("  DB:       {db}"), LineTone::Normal),
            StyledLine::new(
                format!("  Provider: {} ({})", cfg.provider_preset, cfg.model_id),
                LineTone::Normal,
            ),
            StyledLine::new(
                format!("  Keyring:  API key={api_key} | GitHub token={gh_tok}"),
                LineTone::Dim,
            ),
        ]));
    }

    fn spawn_analyze(&mut self, target: String) {
        if self.busy {
            self.push_line("  [WARN] task already running", LineTone::Warn);
            return;
        }
        self.busy = true;
        self.set_status(format!("indexing {target}"), LineTone::Accent);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = (|| -> Result<(i64, Vec<StyledLine>), String> {
                let budget = 32_000;
                let summary = if Path::new(&target).is_dir() {
                    analyzer::analyze_local_directory(&target, budget)?
                } else {
                    let gh_token = config::get_github_token();
                    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
                    rt.block_on(analyzer::download_and_analyze(
                        &target,
                        gh_token.as_deref(),
                        budget,
                    ))?
                };
                let session_id = database::insert_session(
                    &target,
                    &summary.repo_name,
                    &summary.primary_language,
                    summary.file_count,
                    &summary.digest,
                    "offline-cli",
                    &summary.source_license,
                    summary.secret_warnings,
                )?;
                let (syms, edges) =
                    code_graph::index_session_graph(session_id, &summary.indexed_files)?;
                let lines = vec![
                    StyledLine::new(
                        format!("  [OK] indexed {} (session #{session_id})", summary.repo_name),
                        LineTone::Accent,
                    ),
                    StyledLine::new(
                        format!(
                            "       {} files · {syms} symbols · {edges} edges · {} · {} secrets redacted",
                            summary.file_count, summary.source_license, summary.secret_warnings
                        ),
                        LineTone::Dim,
                    ),
                ];
                Ok((session_id, lines))
            })();
            let _ = tx.send(WorkerMsg::AnalyzeDone(res));
        });
    }

    fn spawn_audit(&mut self) {
        let Some(session_id) = self.active_session_id else {
            self.push_line("  [WARN] no repository indexed. Run /analyze .", LineTone::Warn);
            return;
        };
        if self.busy {
            self.push_line("  [WARN] task already running", LineTone::Warn);
            return;
        }
        self.busy = true;
        self.set_status("auditing blast radius", LineTone::Accent);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let _ = tx.send(WorkerMsg::AuditDone(diff_audit::compute_blast_radius(session_id)));
        });
    }

    fn spawn_shell(&mut self, cmd: String) {
        if self.busy {
            self.push_line("  [WARN] task already running", LineTone::Warn);
            return;
        }
        self.busy = true;
        self.set_status(format!("running ! {cmd}"), LineTone::Dim);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let out = if cfg!(target_os = "windows") {
                Command::new("powershell")
                    .args(["-NoProfile", "-Command", &cmd])
                    .output()
            } else {
                Command::new("sh").args(["-c", &cmd]).output()
            };
            let res = out.map_err(|e| e.to_string()).map(|o| {
                let stdout = String::from_utf8_lossy(&o.stdout);
                let stderr = String::from_utf8_lossy(&o.stderr);
                let mut lines = Vec::new();
                for l in stdout.lines() {
                    lines.push(StyledLine::new(format!("  {l}"), LineTone::Normal));
                }
                for l in stderr.lines() {
                    lines.push(StyledLine::new(format!("  {l}"), LineTone::Err));
                }
                if lines.is_empty() {
                    lines.push(StyledLine::new("  (no output)", LineTone::Dim));
                }
                lines
            });
            let _ = tx.send(WorkerMsg::ShellDone(res));
        });
    }

    fn spawn_update_check(&mut self) {
        let tx = self.tx.clone();
        thread::spawn(move || {
            let rt = match tokio::runtime::Runtime::new() {
                Ok(r) => r,
                Err(e) => {
                    let _ = tx.send(WorkerMsg::UpdateDone(Err(e.to_string())));
                    return;
                }
            };
            let res = rt.block_on(updater::check_for_update()).map(|info| {
                if info.update_available {
                    format!("UPDATE:v{}", info.latest_version)
                } else {
                    format!("OK:v{}", info.current_version)
                }
            });
            let _ = tx.send(WorkerMsg::UpdateDone(res));
        });
    }

    fn poll_worker(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::AnalyzeDone(res) => {
                    self.busy = false;
                    match res {
                        Ok((id, lines)) => {
                            self.active_session_id = Some(id);
                            self.reload_sessions();
                            self.push_block(StreamBlock::plain(lines));
                            self.set_status("ready", LineTone::Dim);
                        }
                        Err(e) => {
                            self.push_line(format!("  [ERR] analyze failed: {e}"), LineTone::Err);
                            self.set_status("error", LineTone::Err);
                        }
                    }
                }
                WorkerMsg::AuditDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(rep) => {
                            let risk_tone = match rep.license_risk.to_lowercase().as_str() {
                                "high" => LineTone::Err,
                                "medium" => LineTone::Warn,
                                _ => LineTone::Accent,
                            };
                            let mut lines = vec![
                                StyledLine::new(
                                    format!(
                                        "  {} ({}) · license {} [{}]",
                                        rep.repo_name,
                                        rep.diff_source,
                                        rep.license_spdx,
                                        rep.license_risk.to_uppercase()
                                    ),
                                    risk_tone,
                                ),
                                StyledLine::new(
                                    format!(
                                        "  {} changed · {} impacted · {} diff secrets",
                                        rep.changed_files.len(),
                                        rep.impacted_modules.len(),
                                        rep.secret_warnings_in_diff
                                    ),
                                    LineTone::Dim,
                                ),
                            ];
                            for m in rep.impacted_modules {
                                lines.push(StyledLine::new(
                                    format!("    - {}  {}", m.file, m.reason),
                                    LineTone::Normal,
                                ));
                            }
                            self.push_block(StreamBlock::collapsible(lines));
                            self.set_status("audit complete", LineTone::Dim);
                        }
                        Err(e) => {
                            self.push_line(format!("  [ERR] audit failed: {e}"), LineTone::Err);
                            self.set_status("error", LineTone::Err);
                        }
                    }
                }
                WorkerMsg::ShellDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(lines) => {
                            self.push_block(StreamBlock::collapsible(lines));
                            self.set_status("ready", LineTone::Dim);
                        }
                        Err(e) => {
                            self.push_line(format!("  [ERR] shell failed: {e}"), LineTone::Err);
                            self.set_status("error", LineTone::Err);
                        }
                    }
                }
                WorkerMsg::UpdateDone(res) => match res {
                    Ok(tag) if tag.starts_with("UPDATE:") => {
                        let ver = tag.trim_start_matches("UPDATE:");
                        self.update_badge = Some(format!("↑ {ver}"));
                    }
                    Ok(_) => self.update_badge = None,
                    Err(_) => {}
                },
                WorkerMsg::ModelsLoaded(res) => {
                    self.busy = false;
                    match res {
                        Ok(list) => {
                            let count = list.len();
                            self.models_list = list;
                            self.modal_idx = 0;
                            self.modal_scroll = 0;
                            self.modal_note = Some((format!("Fetched {count} models."), LineTone::Accent));
                            self.set_status(format!("{count} models loaded"), LineTone::Dim);
                        }
                        Err(e) => {
                            self.modal_note = Some((format!("[ERR] {e}"), LineTone::Err));
                            self.set_status("model fetch failed", LineTone::Err);
                        }
                    }
                }
                WorkerMsg::ConnTested(res) => {
                    self.busy = false;
                    match res {
                        Ok(msg) => {
                            self.modal_note = Some((format!("[OK] {msg}"), LineTone::Accent));
                            self.set_status("connected", LineTone::Accent);
                        }
                        Err(e) => {
                            self.modal_note = Some((format!("[ERR] {e}"), LineTone::Err));
                            self.set_status("connection failed", LineTone::Err);
                        }
                    }
                }
                WorkerMsg::CopilotChunk(chunk) => {
                    self.copilot_stream_buf.push_str(&chunk);
                    let mut lines = vec![StyledLine::new("  copilot", LineTone::Dim)];
                    for l in self.copilot_stream_buf.lines() {
                        lines.push(StyledLine::new(format!("  {l}"), LineTone::Normal));
                    }
                    if self.copilot_stream_buf.ends_with('\n') {
                        lines.push(StyledLine::new("  ", LineTone::Normal));
                    }
                    if let Some(idx) = self.copilot_stream_block_idx {
                        if let Some(block) = self.stream.get_mut(idx) {
                            block.lines = lines;
                        }
                    }
                    self.scroll_offset = 0;
                }
                WorkerMsg::CopilotDone(res) => {
                    self.busy = false;
                    self.copilot_cancel = None;
                    let idx_opt = self.copilot_stream_block_idx.take();
                    match res {
                        Ok(full) => {
                            let final_text = if full.trim().is_empty() {
                                self.copilot_stream_buf.clone()
                            } else {
                                full
                            };
                            if !final_text.trim().is_empty() {
                                self.copilot_messages.push(llm::ChatMessage {
                                    role: "assistant".into(),
                                    content: final_text.clone(),
                                });
                                if let Some(tid) = self.active_thread_id {
                                    let _ = database::append_chat_message(
                                        tid,
                                        "assistant",
                                        &final_text,
                                        None,
                                    );
                                }
                            }
                            if let Some(idx) = idx_opt {
                                if let Some(block) = self.stream.get_mut(idx) {
                                    let mut lines = vec![StyledLine::new("  copilot", LineTone::Dim)];
                                    for l in final_text.lines() {
                                        lines.push(StyledLine::new(format!("  {l}"), LineTone::Normal));
                                    }
                                    block.lines = lines;
                                    block.collapsible = block.lines.len() > COLLAPSE_PREVIEW_LINES + 4;
                                }
                            }
                            self.copilot_stream_buf.clear();
                            self.set_status("ready", LineTone::Dim);
                        }
                        Err(e) => {
                            self.copilot_stream_buf.clear();
                            if e.to_lowercase().contains("cancel") {
                                self.push_line("  [WARN] copilot stream canceled.", LineTone::Warn);
                                self.set_status("canceled", LineTone::Dim);
                            } else {
                                self.push_line(format!("  [ERR] copilot failed: {e}"), LineTone::Err);
                                self.set_status("error", LineTone::Err);
                            }
                        }
                    }
                }
            }
        }
    }

    fn ensure_cli_thread(&mut self, title_seed: &str) -> Option<i64> {
        if let Some(tid) = self.active_thread_id {
            return Some(tid);
        }
        let repo = self.active_session_name();
        match database::create_chat_thread_with_source(
            self.active_session_id,
            &repo,
            title_seed,
            "cli",
        ) {
            Ok(rec) => {
                self.active_thread_id = Some(rec.id);
                self.active_thread_key = Some(rec.thread_key);
                Some(rec.id)
            }
            Err(_) => None,
        }
    }

    fn load_resumed_thread(&mut self, key_or_id: &str) {
        let Ok(Some(thread)) = database::find_chat_thread_by_key_or_id(key_or_id) else {
            self.push_line(
                format!("  [WARN] session '{key_or_id}' not found; starting fresh CLI session."),
                LineTone::Warn,
            );
            return;
        };
        if let Some(sid) = thread.session_id {
            if self.sessions.iter().any(|s| s.id == sid) {
                self.active_session_id = Some(sid);
                self.refresh_file_cache();
            }
        }
        self.active_thread_id = Some(thread.id);
        self.active_thread_key = Some(thread.thread_key.clone());
        let src = if thread.source == "cli" { "CLI" } else { "Desktop" };
        self.push_line(
            format!("  Resumed session {} [{}] · {}", thread.thread_key, src, thread.title),
            LineTone::Dim,
        );
        if let Ok(msgs) = database::get_chat_thread_messages(thread.id) {
            for m in msgs {
                if m.role == "user" {
                    self.push_echo(&m.content);
                } else {
                    let mut lines = vec![StyledLine::new("  copilot", LineTone::Dim)];
                    for l in m.content.lines() {
                        lines.push(StyledLine::new(format!("  {l}"), LineTone::Normal));
                    }
                    self.push_block(StreamBlock::collapsible(lines));
                }
                self.copilot_messages.push(llm::ChatMessage {
                    role: m.role,
                    content: m.content,
                });
            }
        }
        self.set_status(format!("resumed {}", thread.thread_key), LineTone::Dim);
    }

    fn open_help(&mut self) {
        self.modal = ModalKind::Help;
        self.modal_idx = 0;
        self.modal_scroll = 0;
        self.edit_field = None;
        self.modal_note = None;
    }

    fn open_onboarding(&mut self) {
        self.cfg = config::load_config();
        self.modal = ModalKind::Onboarding;
        self.onboarding_step = 0;
        self.modal_idx = 0;
        self.modal_scroll = 0;
        self.edit_field = None;
        self.modal_note = None;
    }

    fn finish_onboarding(&mut self) {
        self.modal = ModalKind::None;
        self.edit_field = None;
        self.modal_note = None;
        if !self.cfg.first_run_complete {
            self.cfg.first_run_complete = true;
            let _ = config::save_config(&self.cfg);
        }
    }

    fn run_copilot(&mut self, question: &str) {
        if self.busy {
            self.push_line("  [WARN] task already running (press Esc to cancel)", LineTone::Warn);
            return;
        }
        let Some(session_id) = self.active_session_id else {
            self.push_line(
                "  No repository indexed yet. Run /analyze . first.",
                LineTone::Warn,
            );
            return;
        };

        let thread_id = self.ensure_cli_thread(question);
        if let Some(tid) = thread_id {
            let _ = database::append_chat_message(tid, "user", question, None);
        }

        let route = code_graph::route_copilot_query(session_id, question);
        if let Some(direct) = route.direct_answer {
            if let Some(tid) = thread_id {
                let _ = database::append_chat_message(tid, "assistant", &direct, None);
            }
            let mut lines = vec![StyledLine::new(
                "  copilot · tier 0 local graph (0 tok)",
                LineTone::Dim,
            )];
            for l in direct.lines() {
                lines.push(StyledLine::new(format!("  {l}"), LineTone::Normal));
            }
            self.push_block(StreamBlock::collapsible(lines));
            self.set_status("tier 0 · 0 tok", LineTone::Dim);
            return;
        }

        let cfg = config::load_config();
        let url = cfg.base_url.clone();
        let model = cfg.model_id.clone();
        let key = config::get_api_key();
        let is_local = url.contains("localhost") || url.contains("127.0.0.1");
        if !is_local && key.as_deref().unwrap_or("").is_empty() {
            self.push_line(
                "  [WARN] No API key configured. Run /connect to add one (or use /search for 0-token lookup).",
                LineTone::Warn,
            );
            return;
        }

        let system_prompt = format!(
            "You are CodeAtlas Copilot, a concise local-first code graph assistant. \
Answer accurately using the repository context below. Cite file paths and line numbers when available.\n\n{}",
            route.context_block
        );
        self.copilot_messages.push(llm::ChatMessage {
            role: "user".into(),
            content: question.to_string(),
        });
        if self.copilot_messages.len() > 12 {
            let drop_n = self.copilot_messages.len() - 12;
            self.copilot_messages.drain(..drop_n);
        }

        let mut req_msgs = vec![llm::ChatMessage {
            role: "system".into(),
            content: system_prompt,
        }];
        req_msgs.extend(self.copilot_messages.clone());

        self.copilot_stream_buf.clear();
        self.stream.push(StreamBlock::plain(vec![StyledLine::new(
            format!("  copilot · {} · ~{} tok", model, route.estimated_tokens),
            LineTone::Dim,
        )]));
        self.copilot_stream_block_idx = Some(self.stream.len() - 1);
        self.scroll_offset = 0;

        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.copilot_cancel = Some(cancel.clone());
        self.busy = true;
        self.set_status(format!("copilot ({model})"), LineTone::Accent);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let tx_chunk = tx.clone();
            let res = tokio::runtime::Runtime::new()
                .map_err(|e| e.to_string())
                .and_then(|rt| {
                    rt.block_on(llm::generate_completion_stream(
                        &url,
                        key.as_deref(),
                        &model,
                        req_msgs,
                        cancel,
                        |chunk| {
                            let _ = tx_chunk.send(WorkerMsg::CopilotChunk(chunk.to_string()));
                        },
                    ))
                });
            let _ = tx.send(WorkerMsg::CopilotDone(res));
        });
    }

    fn toggle_last_collapsible(&mut self) {
        if let Some(block) = self.stream.iter_mut().rev().find(|b| b.collapsible) {
            block.collapsed = !block.collapsed;
            let state = if block.collapsed { "collapsed" } else { "expanded" };
            self.set_status(state, LineTone::Dim);
        }
    }

    fn scroll_up(&mut self, lines: u16) {
        self.scroll_offset = self.scroll_offset.saturating_add(lines).min(self.max_scroll);
    }

    fn scroll_down(&mut self, lines: u16) {
        self.scroll_offset = self.scroll_offset.saturating_sub(lines);
    }

    fn scroll_top(&mut self) {
        self.scroll_offset = self.max_scroll;
    }

    fn scroll_bottom(&mut self) {
        self.scroll_offset = 0;
    }

    fn open_settings(&mut self, tab: SettingsTab) {
        self.cfg = config::load_config();
        self.modal = ModalKind::Settings;
        self.settings_tab = tab;
        self.modal_idx = 0;
        self.modal_scroll = 0;
        self.edit_field = None;
        self.modal_note = None;
    }

    fn open_models(&mut self) {
        self.cfg = config::load_config();
        self.modal = ModalKind::Models;
        self.modal_idx = 0;
        self.modal_scroll = 0;
        self.models_filter.clear();
        self.edit_field = None;
        self.modal_note = None;
        if self.models_list.is_empty() {
            self.spawn_fetch_models();
        }
    }

    fn filtered_models(&self) -> Vec<&llm::ModelInfo> {
        let q = self.models_filter.trim().to_lowercase();
        self.models_list
            .iter()
            .filter(|m| q.is_empty() || m.id.to_lowercase().contains(&q) || m.name.to_lowercase().contains(&q))
            .collect()
    }

    fn cycle_provider(&mut self, dir: i32) {
        let cur = PROVIDERS
            .iter()
            .position(|p| p.eq_ignore_ascii_case(&self.cfg.provider_preset))
            .unwrap_or(0) as i32;
        let len = PROVIDERS.len() as i32;
        let next = (cur + dir).rem_euclid(len) as usize;
        let preset = PROVIDERS[next];
        self.cfg.provider_preset = preset.to_string();
        if let Some(url) = config::provider_base_url(preset) {
            self.cfg.base_url = url.to_string();
        }
        match config::save_config(&self.cfg) {
            Ok(()) => {
                self.modal_note = Some((format!("Provider set to {preset}"), LineTone::Accent));
            }
            Err(e) => {
                self.modal_note = Some((format!("[ERR] {e}"), LineTone::Err));
            }
        }
    }

    fn spawn_fetch_models(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.modal_note = Some(("Fetching models…".to_string(), LineTone::Dim));
        self.set_status("fetching models", LineTone::Accent);
        let url = self.cfg.base_url.clone();
        let key = config::get_api_key();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = tokio::runtime::Runtime::new()
                .map_err(|e| e.to_string())
                .and_then(|rt| rt.block_on(llm::fetch_models(&url, key.as_deref())));
            let _ = tx.send(WorkerMsg::ModelsLoaded(res));
        });
    }

    fn spawn_test_connection(&mut self) {
        if self.busy {
            return;
        }
        let model = self.cfg.model_id.clone();
        let url = self.cfg.base_url.clone();
        let key = config::get_api_key();
        if model.trim().is_empty() {
            self.modal_note = Some(("[WARN] Choose a model first.".to_string(), LineTone::Warn));
            return;
        }
        let is_local = url.contains("localhost") || url.contains("127.0.0.1");
        if !is_local && key.as_deref().unwrap_or("").is_empty() {
            self.modal_note = Some(("[WARN] Set an API key first.".to_string(), LineTone::Warn));
            return;
        }
        self.busy = true;
        self.modal_note = Some((format!("Testing {model}…"), LineTone::Dim));
        self.set_status("testing connection", LineTone::Accent);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = tokio::runtime::Runtime::new()
                .map_err(|e| e.to_string())
                .and_then(|rt| {
                    rt.block_on(llm::generate_completion(
                        &url,
                        key.as_deref(),
                        &model,
                        vec![llm::ChatMessage {
                            role: "user".into(),
                            content: "Reply with OK".into(),
                        }],
                    ))
                    .map(|_| format!("Connected to {model} cleanly."))
                });
            let _ = tx.send(WorkerMsg::ConnTested(res));
        });
    }

    fn handle_modal_scroll(&mut self, up: bool) {
        let len = match self.modal {
            ModalKind::Settings => settings_rows(self).len(),
            ModalKind::Models => self.filtered_models().len(),
            ModalKind::Help => SLASH_COMMANDS.len(),
            ModalKind::Onboarding => if self.onboarding_step < 2 { 3 } else { 1 },
            ModalKind::None => return,
        };
        if len == 0 {
            return;
        }
        if up {
            self.modal_idx = self.modal_idx.saturating_sub(1);
        } else {
            self.modal_idx = (self.modal_idx + 1).min(len - 1);
        }
        if matches!(self.modal, ModalKind::Models | ModalKind::Help) {
            let visible = if self.modal == ModalKind::Help { 16usize } else { 12usize };
            if self.modal_idx < self.modal_scroll {
                self.modal_scroll = self.modal_idx;
            } else if self.modal_idx >= self.modal_scroll + visible {
                self.modal_scroll = self.modal_idx + 1 - visible;
            }
        }
    }

    fn commit_edit_field(&mut self) {
        let Some(field) = self.edit_field.take() else {
            return;
        };
        let val = field.value.trim().to_string();
        let res: Result<String, String> = match field.key {
            "api_key" => config::set_api_key(&val).map(|_| {
                self.cfg = config::load_config();
                if val.is_empty() {
                    "API key cleared from OS Keyring.".to_string()
                } else {
                    "API key saved to OS Keyring.".to_string()
                }
            }),
            "github_token" => config::set_github_token(&val).map(|_| {
                self.cfg = config::load_config();
                if val.is_empty() {
                    "GitHub token cleared from OS Keyring.".to_string()
                } else {
                    "GitHub token saved to OS Keyring.".to_string()
                }
            }),
            "base_url" => {
                self.cfg.base_url = val;
                config::save_config(&self.cfg).map(|_| "Base URL updated.".to_string())
            }
            "model_id" => {
                self.cfg.model_id = val;
                config::save_config(&self.cfg).map(|_| "Active model updated.".to_string())
            }
            "daily_limit" => match val.parse::<f64>() {
                Ok(n) if n >= 0.0 => {
                    self.cfg.daily_spend_limit_usd = n;
                    config::save_config(&self.cfg).map(|_| format!("Daily limit set to ${n:.2}."))
                }
                _ => Err("Enter a non-negative number (e.g. 5.00).".to_string()),
            },
            "monthly_limit" => match val.parse::<f64>() {
                Ok(n) if n >= 0.0 => {
                    self.cfg.monthly_spend_limit_usd = n;
                    config::save_config(&self.cfg).map(|_| format!("Monthly limit set to ${n:.2}."))
                }
                _ => Err("Enter a non-negative number (e.g. 50.00).".to_string()),
            },
            "export_dir" => {
                self.cfg.export_dir = val;
                config::save_config(&self.cfg).map(|_| "Export directory updated.".to_string())
            }
            "onboarding_target" => {
                self.onboarding_target = if val.is_empty() { ".".to_string() } else { val };
                Ok(format!("Target set to {}", self.onboarding_target))
            }
            _ => Ok(String::new()),
        };
        match res {
            Ok(msg) if !msg.is_empty() => self.modal_note = Some((format!("[OK] {msg}"), LineTone::Accent)),
            Err(e) => self.modal_note = Some((format!("[ERR] {e}"), LineTone::Err)),
            _ => {}
        }
    }

    fn handle_modal_key(&mut self, code: KeyCode, _modifiers: KeyModifiers) {
        if self.edit_field.is_some() {
            match code {
                KeyCode::Esc => {
                    self.edit_field = None;
                    self.modal_note = Some(("Edit canceled.".to_string(), LineTone::Dim));
                }
                KeyCode::Enter => self.commit_edit_field(),
                KeyCode::Backspace => {
                    if let Some(ref mut field) = self.edit_field {
                        field.value.pop();
                    }
                }
                KeyCode::Char(c) => {
                    if let Some(ref mut field) = self.edit_field {
                        field.value.push(c);
                    }
                }
                _ => {}
            }
            return;
        }

        if self.modal == ModalKind::Onboarding {
            match code {
                KeyCode::Esc => self.finish_onboarding(),
                KeyCode::Up if self.onboarding_step < 2 => {
                    self.modal_idx = (self.modal_idx + 2) % 3;
                }
                KeyCode::Down if self.onboarding_step < 2 => {
                    self.modal_idx = (self.modal_idx + 1) % 3;
                }
                KeyCode::Left => {
                    if self.onboarding_step == 0 && self.modal_idx == 0 {
                        self.cycle_provider(-1);
                    } else if self.onboarding_step > 0 {
                        self.onboarding_step -= 1;
                        self.modal_idx = 0;
                        self.modal_note = None;
                    }
                }
                KeyCode::Right if self.onboarding_step == 0 && self.modal_idx == 0 => {
                    self.cycle_provider(1);
                }
                KeyCode::Char('s') if self.onboarding_step < 2 => {
                    self.onboarding_step += 1;
                    self.modal_idx = 0;
                    self.modal_note = None;
                }
                KeyCode::Enter => match (self.onboarding_step, self.modal_idx) {
                    (0, 0) => self.cycle_provider(1),
                    (0, 1) => {
                        self.edit_field = Some(EditField {
                            label: "API Key".to_string(),
                            key: "api_key",
                            value: String::new(),
                            masked: true,
                        });
                    }
                    (0, _) => {
                        self.onboarding_step = 1;
                        self.modal_idx = 0;
                        self.modal_note = None;
                    }
                    (1, 0) => {
                        self.edit_field = Some(EditField {
                            label: "Path / URL".to_string(),
                            key: "onboarding_target",
                            value: self.onboarding_target.clone(),
                            masked: false,
                        });
                    }
                    (1, 1) => {
                        let target = self.onboarding_target.clone();
                        self.finish_onboarding();
                        self.spawn_analyze(target);
                    }
                    (1, _) => {
                        self.onboarding_step = 2;
                        self.modal_idx = 0;
                        self.modal_note = None;
                    }
                    _ => self.finish_onboarding(),
                },
                _ => {}
            }
            return;
        }

        if self.modal == ModalKind::Help {
            match code {
                KeyCode::Esc | KeyCode::Char('q') => self.modal = ModalKind::None,
                KeyCode::Up => self.handle_modal_scroll(true),
                KeyCode::Down => self.handle_modal_scroll(false),
                KeyCode::Enter => {
                    if let Some((cmd, _, _, runs_now)) = SLASH_COMMANDS.get(self.modal_idx).copied() {
                        self.modal = ModalKind::None;
                        self.set_input(String::new());
                        if runs_now {
                            self.push_echo(cmd);
                            self.run_slash(cmd.trim_start_matches('/'), "");
                        } else {
                            self.set_input(format!("{cmd} "));
                        }
                    }
                }
                _ => {}
            }
            return;
        }

        if self.modal == ModalKind::Models {
            let filtered_ids: Vec<String> = self
                .filtered_models()
                .into_iter()
                .map(|m| m.id.clone())
                .collect();
            match code {
                KeyCode::Esc => self.modal = ModalKind::None,
                KeyCode::Up => self.handle_modal_scroll(true),
                KeyCode::Down => self.handle_modal_scroll(false),
                KeyCode::Char('r') if self.models_filter.is_empty() => self.spawn_fetch_models(),
                KeyCode::Backspace => {
                    self.models_filter.pop();
                    self.modal_idx = 0;
                    self.modal_scroll = 0;
                }
                KeyCode::Enter => {
                    if let Some(id) = filtered_ids.get(self.modal_idx) {
                        self.cfg.model_id = id.clone();
                        match config::save_config(&self.cfg) {
                            Ok(()) => {
                                self.push_line(
                                    format!("  [OK] active model set to {id}"),
                                    LineTone::Accent,
                                );
                                self.set_status(format!("model: {id}"), LineTone::Dim);
                            }
                            Err(e) => self.push_line(format!("  [ERR] {e}"), LineTone::Err),
                        }
                        self.modal = ModalKind::None;
                    }
                }
                KeyCode::Char(c) => {
                    self.models_filter.push(c);
                    self.modal_idx = 0;
                    self.modal_scroll = 0;
                }
                _ => {}
            }
            return;
        }

        // ModalKind::Settings
        let row_count = settings_rows(self).len();
        match code {
            KeyCode::Esc | KeyCode::Char('q') => self.modal = ModalKind::None,
            KeyCode::Tab => {
                self.settings_tab = self.settings_tab.next();
                self.modal_idx = 0;
                self.modal_note = None;
            }
            KeyCode::BackTab => {
                self.settings_tab = self.settings_tab.prev();
                self.modal_idx = 0;
                self.modal_note = None;
            }
            KeyCode::Char('1') => {
                self.settings_tab = SettingsTab::Keys;
                self.modal_idx = 0;
                self.modal_note = None;
            }
            KeyCode::Char('2') => {
                self.settings_tab = SettingsTab::Model;
                self.modal_idx = 0;
                self.modal_note = None;
            }
            KeyCode::Char('3') => {
                self.settings_tab = SettingsTab::Limits;
                self.modal_idx = 0;
                self.modal_note = None;
            }
            KeyCode::Char('4') => {
                self.settings_tab = SettingsTab::Mcp;
                self.modal_idx = 0;
                self.modal_note = None;
            }
            KeyCode::Up if row_count > 0 => {
                self.modal_idx = (self.modal_idx + row_count - 1) % row_count;
            }
            KeyCode::Down if row_count > 0 => {
                self.modal_idx = (self.modal_idx + 1) % row_count;
            }
            KeyCode::Left if self.settings_tab == SettingsTab::Keys && self.modal_idx == 0 => {
                self.cycle_provider(-1);
            }
            KeyCode::Right if self.settings_tab == SettingsTab::Keys && self.modal_idx == 0 => {
                self.cycle_provider(1);
            }
            KeyCode::Char('t') => self.spawn_test_connection(),
            KeyCode::Enter => match (self.settings_tab, self.modal_idx) {
                (SettingsTab::Keys, 0) => self.cycle_provider(1),
                (SettingsTab::Keys, 1) => {
                    self.edit_field = Some(EditField {
                        label: "Base URL".to_string(),
                        key: "base_url",
                        value: self.cfg.base_url.clone(),
                        masked: false,
                    });
                }
                (SettingsTab::Keys, 2) => {
                    self.edit_field = Some(EditField {
                        label: "API Key".to_string(),
                        key: "api_key",
                        value: String::new(),
                        masked: true,
                    });
                }
                (SettingsTab::Keys, 3) => {
                    self.edit_field = Some(EditField {
                        label: "GitHub Token".to_string(),
                        key: "github_token",
                        value: String::new(),
                        masked: true,
                    });
                }
                (SettingsTab::Model, 0) => {
                    self.edit_field = Some(EditField {
                        label: "Model ID".to_string(),
                        key: "model_id",
                        value: self.cfg.model_id.clone(),
                        masked: false,
                    });
                }
                (SettingsTab::Model, 1) => self.open_models(),
                (SettingsTab::Model, 2) => self.spawn_test_connection(),
                (SettingsTab::Limits, 0) => {
                    self.edit_field = Some(EditField {
                        label: "Daily ($)".to_string(),
                        key: "daily_limit",
                        value: format!("{:.2}", self.cfg.daily_spend_limit_usd),
                        masked: false,
                    });
                }
                (SettingsTab::Limits, 1) => {
                    self.edit_field = Some(EditField {
                        label: "Monthly ($)".to_string(),
                        key: "monthly_limit",
                        value: format!("{:.2}", self.cfg.monthly_spend_limit_usd),
                        masked: false,
                    });
                }
                (SettingsTab::Limits, 2) => {
                    let next = if self.cfg.spend_limit_action == SPEND_ACTIONS[0] {
                        SPEND_ACTIONS[1]
                    } else {
                        SPEND_ACTIONS[0]
                    };
                    self.cfg.spend_limit_action = next.to_string();
                    let _ = config::save_config(&self.cfg);
                    self.modal_note = Some((format!("Spend limit action set to '{next}'."), LineTone::Accent));
                }
                (SettingsTab::Limits, 3) => {
                    self.edit_field = Some(EditField {
                        label: "Export Dir".to_string(),
                        key: "export_dir",
                        value: self.cfg.export_dir.clone(),
                        masked: false,
                    });
                }
                (SettingsTab::Mcp, _) => {
                    self.run_mcp();
                    self.modal = ModalKind::None;
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn run_mcp(&mut self) {
        let mut lines = vec![
            StyledLine::new("  Local stdio MCP server config (add to Cursor / Claude Desktop / Windsurf):", LineTone::Bold),
            StyledLine::new("", LineTone::Dim),
        ];
        for l in mcp_config_json().lines() {
            lines.push(StyledLine::new(format!("    {l}"), LineTone::Normal));
        }
        self.push_block(StreamBlock::plain(lines));
    }

    fn handle_key(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c')) {
            if let Some(ref flag) = self.copilot_cancel {
                flag.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            self.should_quit = true;
            return;
        }
        if self.modal != ModalKind::None {
            self.handle_modal_key(code, modifiers);
            return;
        }

        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('o')) {
            self.toggle_last_collapsible();
            return;
        }
        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('l')) {
            self.stream.clear();
            self.scroll_offset = 0;
            return;
        }
        // Standard Readline editing shortcuts
        if modifiers.contains(KeyModifiers::CONTROL) {
            match code {
                KeyCode::Char('a') => {
                    self.cursor = 0;
                    return;
                }
                KeyCode::Char('e') => {
                    self.cursor = self.input.chars().count();
                    return;
                }
                KeyCode::Char('u') => {
                    let byte_idx = char_to_byte_idx(&self.input, self.cursor);
                    self.input.drain(..byte_idx);
                    self.cursor = 0;
                    self.popup_idx = 0;
                    self.popup_scroll = 0;
                    return;
                }
                KeyCode::Char('w') => {
                    let before_len = self.cursor;
                    let mut new_cur = before_len;
                    let chars: Vec<char> = self.input.chars().collect();
                    while new_cur > 0 && chars[new_cur - 1].is_whitespace() {
                        new_cur -= 1;
                    }
                    while new_cur > 0 && !chars[new_cur - 1].is_whitespace() {
                        new_cur -= 1;
                    }
                    let start_b = char_to_byte_idx(&self.input, new_cur);
                    let end_b = char_to_byte_idx(&self.input, before_len);
                    self.input.drain(start_b..end_b);
                    self.cursor = new_cur;
                    self.popup_idx = 0;
                    self.popup_scroll = 0;
                    return;
                }
                _ => {}
            }
        }

        if let Some((id, name)) = self.pending_delete.clone() {
            self.pending_delete = None;
            if matches!(code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                match database::delete_session(id) {
                    Ok(()) => {
                        self.reload_sessions();
                        self.push_line(
                            format!("  [OK] deleted {name} (#{id})"),
                            LineTone::Accent,
                        );
                    }
                    Err(e) => self.push_line(format!("  [ERR] {e}"), LineTone::Err),
                }
            } else {
                self.push_line("  canceled.", LineTone::Dim);
            }
            return;
        }

        let popup_len = self.popup_len();
        let input_len = self.input.chars().count();
        match code {
            KeyCode::Esc => {
                if let Some(ref flag) = self.copilot_cancel {
                    flag.store(true, std::sync::atomic::Ordering::Relaxed);
                    self.set_status("canceling copilot…", LineTone::Warn);
                    return;
                }
                let now = Instant::now();
                if self
                    .last_esc
                    .is_some_and(|prev| now.duration_since(prev) < Duration::from_millis(500))
                {
                    self.set_input(String::new());
                    self.last_esc = None;
                } else {
                    self.last_esc = Some(now);
                    self.popup_idx = 0;
                    self.popup_scroll = 0;
                }
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(input_len),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End if modifiers.contains(KeyModifiers::ALT) => self.scroll_bottom(),
            KeyCode::End => self.cursor = input_len,
            KeyCode::Tab if popup_len > 0 => self.accept_popup(),
            KeyCode::Up if popup_len > 0 => {
                self.popup_idx = (self.popup_idx + popup_len - 1) % popup_len;
                self.sync_popup_scroll(popup_len);
            }
            KeyCode::Down if popup_len > 0 => {
                self.popup_idx = (self.popup_idx + 1) % popup_len;
                self.sync_popup_scroll(popup_len);
            }
            KeyCode::Up if modifiers.contains(KeyModifiers::ALT) => self.scroll_up(1),
            KeyCode::Down if modifiers.contains(KeyModifiers::ALT) => self.scroll_down(1),
            KeyCode::Char('g') if modifiers.contains(KeyModifiers::CONTROL) => self.scroll_top(),
            KeyCode::Up => self.history_prev(),
            KeyCode::Down => self.history_next(),
            KeyCode::PageUp => {
                let step = self.viewport_height.saturating_sub(2).max(5);
                self.scroll_up(step);
            }
            KeyCode::PageDown => {
                let step = self.viewport_height.saturating_sub(2).max(5);
                self.scroll_down(step);
            }
            KeyCode::Enter => {
                if self.active_popup() == PopupKind::Slash
                    && !self.input.contains(' ')
                    && popup_len > 0
                {
                    let items = self.filtered_slash();
                    if let Some((cmd, _, _, runs_now)) = items.get(self.popup_idx) {
                        let cmd_str = (*cmd).to_string();
                        let immediate = *runs_now;
                        self.set_input(String::new());
                        if immediate {
                            self.push_echo(&cmd_str);
                            self.run_slash(cmd_str.trim_start_matches('/'), "");
                        } else {
                            self.set_input(format!("{cmd_str} "));
                        }
                        return;
                    }
                }
                if self.active_popup() == PopupKind::FileAt && popup_len > 0 {
                    self.accept_popup();
                    return;
                }
                self.submit();
            }
            KeyCode::Backspace => self.delete_char_before_cursor(),
            KeyCode::Char(c) => self.insert_char(c),
            _ => {}
        }
    }

    fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next_idx = match self.history_idx {
            Some(i) => i.saturating_sub(1),
            None => self.history.len() - 1,
        };
        self.history_idx = Some(next_idx);
        let entry = self.history[next_idx].clone();
        self.set_input(entry);
    }

    fn history_next(&mut self) {
        let Some(i) = self.history_idx else { return };
        if i + 1 < self.history.len() {
            self.history_idx = Some(i + 1);
            let entry = self.history[i + 1].clone();
            self.set_input(entry);
        } else {
            self.history_idx = None;
            self.set_input(String::new());
        }
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

fn parse_slash_command(rest: &str) -> (String, String) {
    let mut parts = rest.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("").to_lowercase();
    let arg = parts.next().unwrap_or("").trim().to_string();
    (cmd, arg)
}

fn parse_at_slice(raw: &str) -> Option<(String, usize)> {
    let token = raw.strip_prefix('@')?;
    let (file, line_str) = token.split_once('#')?;
    let line = line_str.split('-').next()?.trim().parse::<usize>().ok()?;
    if file.trim().is_empty() {
        return None;
    }
    Some((file.trim().to_string(), line))
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else if max_chars <= 1 {
        "…".to_string()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

fn centered_column(max_width: u16, area: Rect) -> Rect {
    let w = area.width.saturating_sub(2).min(max_width);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    Rect::new(x, area.y, w, area.height)
}

fn style_for_tone(theme: &Theme, tone: LineTone) -> Style {
    match tone {
        LineTone::Normal => theme.text(),
        LineTone::Bold => theme.bold(),
        LineTone::Dim => theme.dim(),
        LineTone::Accent => theme.accent_bold(),
        LineTone::Warn => theme.warn(),
        LineTone::Err => theme.err(),
        LineTone::Echo => theme.accent(),
    }
}

const MAX_HISTORY_ENTRIES: usize = 80;

fn history_path() -> PathBuf {
    config::config_dir().join("cli_history")
}

fn load_history() -> Vec<String> {
    let Ok(raw) = fs::read_to_string(history_path()) else {
        return Vec::new();
    };
    let mut items: Vec<String> = raw
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    if items.len() > MAX_HISTORY_ENTRIES {
        let start = items.len() - MAX_HISTORY_ENTRIES;
        items.drain(..start);
    }
    items
}

fn save_history(history: &[String]) {
    let path = history_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let start = history.len().saturating_sub(MAX_HISTORY_ENTRIES);
    let body = history[start..].join("\n");
    let _ = fs::write(path, body);
}

fn sanitize_paste(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_space = false;
    for ch in text.chars() {
        if ch == '\r' || ch == '\n' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = ch == ' ';
        }
    }
    out.trim_end().to_string()
}

fn settings_rows(app: &App) -> Vec<(&'static str, String)> {
    match app.settings_tab {
        SettingsTab::Keys => {
            let key_state = if app.cfg.has_api_key {
                "•••••••• (saved in OS Keyring)".to_string()
            } else {
                "not set (Enter to add)".to_string()
            };
            let gh_state = if app.cfg.has_github_token {
                "•••••••• (saved in OS Keyring)".to_string()
            } else {
                "not set (Enter to add)".to_string()
            };
            vec![
                ("Provider", format!("{}  (←→ or Enter to cycle)", app.cfg.provider_preset)),
                ("Base URL", app.cfg.base_url.clone()),
                ("API Key", key_state),
                ("GitHub Token", gh_state),
            ]
        }
        SettingsTab::Model => vec![
            ("Active Model", app.cfg.model_id.clone()),
            ("Fetch Models", "Enter to open /models picker".to_string()),
            ("Test Connection", "Enter (or press t) to verify".to_string()),
        ],
        SettingsTab::Limits => vec![
            ("Daily Limit ($)", format!("{:.2}", app.cfg.daily_spend_limit_usd)),
            ("Monthly ($)", format!("{:.2}", app.cfg.monthly_spend_limit_usd)),
            ("On Limit", format!("{}  (Enter to toggle)", app.cfg.spend_limit_action)),
            ("Export Dir", app.cfg.export_dir.clone()),
        ],
        SettingsTab::Mcp => vec![
            ("Mode", "stdio JSON-RPC 2.0 (`codeatlas mcp`)".to_string()),
            ("Print Config", "Enter to write snippet to stream".to_string()),
        ],
    }
}

fn mcp_config_json() -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.to_str().map(|s| s.replace('\\', "\\\\")))
        .unwrap_or_else(|| "codeatlas".to_string());
    format!(
        "{{\n  \"mcpServers\": {{\n    \"codeatlas\": {{\n      \"command\": \"{exe}\",\n      \"args\": [\"mcp\"]\n    }}\n  }}\n}}"
    )
}

fn draw(f: &mut Frame, app: &mut App) {
    let root = f.area();
    if root.width < 42 || root.height < 10 {
        f.render_widget(
            Paragraph::new("Terminal too small (min 42x10).").alignment(Alignment::Center),
            root,
        );
        return;
    }

    let shell = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(4),    // banner or scrollable stream
            Constraint::Length(3), // centered rounded composer
            Constraint::Length(1), // 1-line footer (zero truncation)
        ])
        .split(root);

    let content_col = centered_column(96, shell[0]);
    if app.stream.is_empty() {
        app.max_scroll = 0;
        app.viewport_height = content_col.height;
        draw_banner(f, app, content_col);
    } else {
        draw_stream(f, app, content_col);
    }

    let composer_col = centered_column(88, shell[1]);
    draw_composer(f, app, composer_col);
    draw_footer(f, app, shell[2]);

    // Centered, rounded floating slash / @ popup above the composer
    if app.modal == ModalKind::None {
        let popup_kind = app.active_popup();
        if popup_kind != PopupKind::None {
            draw_centered_popup(f, app, popup_kind, composer_col);
        }
    } else {
        draw_modal(f, app, root);
    }
}

fn draw_banner(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let wide = area.width >= 76;
    let content_h = if wide { 11 } else { 7 };
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(content_h),
            Constraint::Min(1),
        ])
        .split(area);

    let mut lines = Vec::new();
    if wide {
        for row in BANNER {
            lines.push(Line::styled(row, t.accent_bold()));
        }
    } else {
        lines.push(Line::styled("CODEATLAS", t.accent_bold()));
    }
    lines.push(Line::from(""));
    lines.push(Line::styled(
        format!("v{VERSION}  ·  local code graph  ·  0-token search  ·  zero telemetry"),
        t.dim(),
    ));
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("/analyze .", t.accent_bold()),
        Span::styled(" index   ", t.dim()),
        Span::styled("/connect", t.accent_bold()),
        Span::styled(" api key   ", t.dim()),
        Span::styled("/settings", t.accent_bold()),
        Span::styled(" config   ", t.dim()),
        Span::styled("/help", t.accent_bold()),
        Span::styled(" commands", t.dim()),
    ]));

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), v[1]);
}

fn wrapped_row_count(text: &str, width: usize) -> u16 {
    if width == 0 {
        return 1;
    }
    let len = text.chars().count();
    if len == 0 {
        1
    } else {
        len.div_ceil(width) as u16
    }
}

fn draw_stream(f: &mut Frame, app: &mut App, area: Rect) {
    let t = app.theme;
    let content_w = area.width.saturating_sub(2).max(1);
    let mut rendered: Vec<Line> = Vec::new();
    let mut visual_rows: u16 = 1;
    rendered.push(Line::from(""));

    for block in &app.stream {
        if block.collapsed {
            for sl in block.lines.iter().take(COLLAPSE_PREVIEW_LINES) {
                visual_rows = visual_rows.saturating_add(wrapped_row_count(&sl.text, content_w as usize));
                rendered.push(Line::styled(sl.text.clone(), style_for_tone(&t, sl.tone)));
            }
            let hidden = block.lines.len().saturating_sub(COLLAPSE_PREVIEW_LINES);
            let hint = format!("  … {hidden} more lines (Ctrl+O to expand)");
            visual_rows = visual_rows.saturating_add(wrapped_row_count(&hint, content_w as usize));
            rendered.push(Line::styled(hint, t.dim()));
        } else {
            for sl in &block.lines {
                visual_rows = visual_rows.saturating_add(wrapped_row_count(&sl.text, content_w as usize));
                rendered.push(Line::styled(sl.text.clone(), style_for_tone(&t, sl.tone)));
            }
        }
        visual_rows = visual_rows.saturating_add(1);
        rendered.push(Line::from(""));
    }

    let view_h = area.height.max(1);
    let max_scroll = visual_rows.saturating_sub(view_h);
    app.max_scroll = max_scroll;
    app.viewport_height = view_h;
    app.scroll_offset = app.scroll_offset.min(max_scroll);
    let scroll_top = max_scroll.saturating_sub(app.scroll_offset);

    let has_overflow = max_scroll > 0;
    let text_area = if has_overflow {
        Rect::new(area.x, area.y, area.width.saturating_sub(2), area.height)
    } else {
        area
    };

    let para = Paragraph::new(rendered)
        .scroll((scroll_top, 0))
        .wrap(Wrap { trim: false });
    f.render_widget(para, text_area);

    if has_overflow && area.width >= 4 {
        let bar_x = area.x + area.width.saturating_sub(1);
        let track_h = view_h as usize;
        let thumb_h = ((view_h as f32 / visual_rows.max(1) as f32) * track_h as f32)
            .round()
            .clamp(1.0, track_h as f32) as usize;
        let max_thumb_pos = track_h.saturating_sub(thumb_h);
        let progress = scroll_top as f32 / max_scroll.max(1) as f32;
        let thumb_start = (progress * max_thumb_pos as f32).round() as usize;

        for row in 0..track_h {
            let is_thumb = row >= thumb_start && row < thumb_start + thumb_h;
            let (glyph, style) = if is_thumb {
                ("┃", t.accent())
            } else {
                ("│", t.accent_border())
            };
            f.render_widget(
                Paragraph::new(Span::styled(glyph, style)),
                Rect::new(bar_x, area.y + row as u16, 1, 1),
            );
        }
    }
}

fn draw_centered_popup(f: &mut Frame, app: &App, kind: PopupKind, composer: Rect) {
    let t = &app.theme;
    let (title, total_items) = match kind {
        PopupKind::Slash => ("Commands", app.filtered_slash().len()),
        PopupKind::FileAt => ("Indexed Files", app.filtered_files().len()),
        PopupKind::None => return,
    };
    if total_items == 0 {
        return;
    }

    let visible = total_items.min(POPUP_MAX_ROWS);
    let box_h = (visible as u16) + 2;
    let box_w = composer.width.min(72);
    let x = composer.x + (composer.width.saturating_sub(box_w)) / 2;
    let y = composer.y.saturating_sub(box_h);
    let area = Rect::new(x, y, box_w, box_h);

    let scroll_start = app.popup_scroll.min(total_items.saturating_sub(visible));
    let mut lines: Vec<Line> = Vec::with_capacity(visible);

    match kind {
        PopupKind::Slash => {
            let items = app.filtered_slash();
            let desc_max = (box_w as usize).saturating_sub(24);
            for (offset, (cmd, badge, desc, _)) in
                items.into_iter().skip(scroll_start).take(visible).enumerate()
            {
                let idx = scroll_start + offset;
                let selected = idx == app.popup_idx;
                let desc_txt = truncate(desc, desc_max);
                if selected {
                    lines.push(Line::from(vec![
                        Span::styled(" ▸ ", t.selected()),
                        Span::styled(format!("{cmd:<12}"), t.selected()),
                        Span::styled(format!("[{badge}] "), t.selected_muted()),
                        Span::styled(format!("{desc_txt:<desc_max$} "), t.selected_muted()),
                    ]));
                } else {
                    let badge_style = if badge == "RUN" { t.badge_run() } else { t.badge_arg() };
                    lines.push(Line::from(vec![
                        Span::raw("   "),
                        Span::styled(format!("{cmd:<12}"), t.accent_bold()),
                        Span::styled(format!("[{badge}] "), badge_style),
                        Span::styled(desc_txt, t.dim()),
                    ]));
                }
            }
        }
        PopupKind::FileAt => {
            let items = app.filtered_files();
            let file_max = (box_w as usize).saturating_sub(8);
            for (offset, file) in items.into_iter().skip(scroll_start).take(visible).enumerate() {
                let idx = scroll_start + offset;
                let selected = idx == app.popup_idx;
                let label = truncate(&file, file_max);
                if selected {
                    lines.push(Line::from(vec![
                        Span::styled(" ▸ ", t.selected()),
                        Span::styled(format!("@{label:<file_max$} "), t.selected()),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::raw("   "),
                        Span::styled(format!("@{label}"), t.text()),
                    ]));
                }
            }
        }
        PopupKind::None => {}
    }

    let pos_label = format!(" {title} ({}/{}) ", app.popup_idx + 1, total_items);
    let hint_label = " ↑↓ · Tab · Enter ";
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.accent())
        .title(Span::styled(pos_label, t.accent_bold()))
        .title_bottom(Line::from(Span::styled(hint_label, t.dim())).alignment(Alignment::Right));

    f.render_widget(Clear, area);
    f.render_widget(Paragraph::new(lines).block(block), area);
}

fn draw_composer(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let blink_on = (app.tick / 6) % 2 == 0;
    let cursor_glyph = if blink_on { "▍" } else { " " };

    let line = if app.input.is_empty() {
        let hint = if app.copilot_mode {
            "Ask Copilot anything about the active repo, / commands, @ file, or ! cmd"
        } else {
            "Search symbols, paste path/URL, / commands, @ file, or ! cmd"
        };
        Line::from(vec![
            Span::styled(" ❯ ", t.accent_bold()),
            Span::styled(cursor_glyph, t.accent_bold()),
            Span::styled(hint, t.dim()),
        ])
    } else {
        let byte_idx = char_to_byte_idx(&app.input, app.cursor);
        let before = &app.input[..byte_idx];
        let after = &app.input[byte_idx..];
        Line::from(vec![
            Span::styled(" ❯ ", t.accent_bold()),
            Span::raw(before.to_string()),
            Span::styled(cursor_glyph, t.accent_bold()),
            Span::raw(after.to_string()),
        ])
    };

    let mode_tag = match app.active_popup() {
        PopupKind::Slash => " slash ",
        PopupKind::FileAt => " file ",
        PopupKind::None if app.input.starts_with('!') => " shell ",
        PopupKind::None if app.copilot_mode => " copilot ",
        PopupKind::None => "",
    };

    let mut block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.accent_border());
    if !mode_tag.is_empty() {
        block = block.title(Span::styled(mode_tag, t.accent_bold()));
    }

    f.render_widget(Paragraph::new(line).block(block), area);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let hint_text = if app.modal != ModalKind::None {
        "↑↓ · Enter edit · Tab tab · Esc close "
    } else if area.width >= 96 {
        "/ cmds · @ file · Ctrl+O fold · PgUp/Wheel scroll · Ctrl+C quit "
    } else {
        "/ cmds · @ file · Wheel scroll · Ctrl+C quit "
    };
    let right_w = (hint_text.chars().count() as u16).min(area.width / 2);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(20), Constraint::Length(right_w)])
        .split(area);

    let db_kb = app.health.as_ref().map(|h| h.db_size_kb).unwrap_or(0.0);
    let status = if app.busy {
        format!("{} {}", SPINNER[app.tick % SPINNER.len()], app.status_note)
    } else if let Some(ref up) = app.update_badge {
        format!("{} · {up}", app.status_note)
    } else {
        app.status_note.clone()
    };

    let mut left_spans = vec![
        Span::styled(format!(" {} ", app.active_session_name()), t.bold()),
        Span::styled(format!("· {db_kb:.1} KB · "), t.dim()),
        Span::styled(status, style_for_tone(t, app.status_tone)),
    ];
    if app.max_scroll > 0 && app.scroll_offset > 0 {
        let pos = if app.scroll_offset >= app.max_scroll {
            "top".to_string()
        } else {
            let pct = 100u16.saturating_sub(
                ((app.scroll_offset as f32 / app.max_scroll as f32) * 100.0).round() as u16,
            );
            format!("{pct}%")
        };
        left_spans.push(Span::styled(format!(" · {pos}"), t.accent_bold()));
    }

    f.render_widget(Paragraph::new(Line::from(left_spans)), cols[0]);
    f.render_widget(
        Paragraph::new(Line::styled(hint_text, t.dim())).alignment(Alignment::Right),
        cols[1],
    );
}

fn centered_rect(max_w: u16, max_h: u16, area: Rect) -> Rect {
    let w = area.width.saturating_sub(4).min(max_w).max(38);
    let h = area.height.saturating_sub(4).min(max_h).max(10);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

fn help_detail(cmd: &'static str) -> (&'static str, &'static str, &'static str) {
    match cmd {
        "/copilot" => (
            "Core & Copilot",
            "/copilot [question]",
            "Default mode. Routes simple lookups through Tier-0 local FTS5 (0 tokens) and streams reasoning answers from your configured LLM provider.",
        ),
        "/analyze" => (
            "Core & Copilot",
            "/analyze [path|github_url]",
            "Indexes a local directory or GitHub repository into SQLite (files, symbols, imports, secret count & license SPDX).",
        ),
        "/search" => (
            "Core & Copilot",
            "/search <query>",
            "Runs an instant, 0-token FTS5 symbol search across the active repository graph.",
        ),
        "/slice" => (
            "Core & Copilot",
            "/slice <file> <line>",
            "Opens a redacted code slice centered around <line>. Shortcut: type @file#line directly.",
        ),
        "/neighbors" => (
            "Core & Copilot",
            "/neighbors <file>",
            "Shows incoming and outgoing import edges for a file in the active dependency graph.",
        ),
        "/repos" => (
            "Repo & Graph",
            "/repos",
            "Lists all locally indexed repositories with session IDs, languages, file counts, and active marker.",
        ),
        "/use" => (
            "Repo & Graph",
            "/use <id|name>",
            "Switches the active repository session and refreshes @ file autocomplete.",
        ),
        "/summary" => (
            "Repo & Graph",
            "/summary",
            "Prints total files, symbols, import edges, and secret warnings for the active repo.",
        ),
        "/audit" => (
            "Repo & Graph",
            "/audit",
            "Runs offline git blast-radius diff analysis, impacted module lookup, and license risk scoring.",
        ),
        "/export" => (
            "Repo & Graph",
            "/export [format]",
            "Exports an agent spec (agents_md, cursorrules, claude_md, markdown, pdf) with a Local Redaction Certificate.",
        ),
        "/delete" => (
            "Repo & Graph",
            "/delete <id|name>",
            "Deletes an indexed session from local SQLite after inline [y/N] confirmation.",
        ),
        "/connect" => (
            "Setup & System",
            "/connect",
            "Opens the Keys tab to pick one of 11 providers and save your API key / GitHub token securely in the OS Keyring.",
        ),
        "/settings" => (
            "Setup & System",
            "/settings",
            "Opens the 4-tab monochrome settings dialog: Keys, Model, Limits, and MCP.",
        ),
        "/models" => (
            "Setup & System",
            "/models",
            "Fetches available models from your active provider with live search filtering and free-tier badges.",
        ),
        "/mcp" => (
            "Setup & System",
            "/mcp",
            "Prints the ready-to-paste stdio JSON-RPC 2.0 config for Cursor, Claude Desktop, or Windsurf.",
        ),
        "/status" => (
            "Setup & System",
            "/status",
            "Displays SQLite database path/size, session count, active model, keyring state, and free disk space.",
        ),
        "/update" => (
            "Setup & System",
            "/update",
            "Checks GitHub Releases for a newer CodeAtlas version without leaving the terminal.",
        ),
        "/clear" => (
            "Setup & System",
            "/clear",
            "Clears the stream, resets Copilot conversation context, and restores the startup banner.",
        ),
        "/setup" => (
            "Setup & System",
            "/setup",
            "Opens the 3-step first-run setup wizard (connect provider, index first repo, quick shortcuts). Shares completion state with Desktop.",
        ),
        "/help" => (
            "Setup & System",
            "/help",
            "Opens this interactive command guide. Use ↑↓ to browse and Enter to run or insert any command.",
        ),
        "/quit" => (
            "Setup & System",
            "/quit",
            "Cleanly exits CodeAtlas and restores raw mode, mouse capture, alt-screen, and cursor.",
        ),
        _ => ("General", cmd, "Run this command in CodeAtlas."),
    }
}

fn draw_modal(f: &mut Frame, app: &App, root: Rect) {
    match app.modal {
        ModalKind::None => {}
        ModalKind::Settings => draw_settings_modal(f, app, root),
        ModalKind::Models => draw_models_modal(f, app, root),
        ModalKind::Help => draw_help_modal(f, app, root),
        ModalKind::Onboarding => draw_onboarding_modal(f, app, root),
    }
}

fn draw_onboarding_modal(f: &mut Frame, app: &App, root: Rect) {
    let t = &app.theme;
    let area = centered_rect(76, 18, root);
    f.render_widget(Clear, area);

    let step_num = app.onboarding_step + 1;
    let step_title = match app.onboarding_step {
        0 => "Connect Provider (Optional)",
        1 => "Index Your First Repo",
        _ => "Ready to Go",
    };
    let title = format!(" Setup · Step {step_num}/3 · {step_title} ");
    let hint = if app.edit_field.is_some() {
        " Enter save · Esc cancel "
    } else if app.onboarding_step < 2 {
        " ↑↓ move · Enter select · s skip · Esc close "
    } else {
        " Enter start · ← back · Esc close "
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.accent())
        .title(Span::styled(title, t.accent_bold()))
        .title_bottom(Line::from(Span::styled(hint, t.dim())).alignment(Alignment::Right));

    let inner = block.inner(area);
    f.render_widget(block, area);

    let inner_w = inner.width.saturating_sub(4) as usize;
    let mut lines: Vec<Line> = vec![Line::from("")];

    // Monochrome step progress strip
    let mut dots = vec![Span::raw("  ")];
    for (idx, lbl) in ["1 Provider", "2 Repo", "3 Ready"].iter().enumerate() {
        if idx == app.onboarding_step {
            dots.push(Span::styled(format!("[{lbl}]"), t.selected()));
        } else if idx < app.onboarding_step {
            dots.push(Span::styled(format!(" ✓ {lbl} "), t.accent()));
        } else {
            dots.push(Span::styled(format!(" {lbl} "), t.dim()));
        }
        dots.push(Span::raw("  "));
    }
    lines.push(Line::from(dots));
    lines.push(Line::from(""));

    match app.onboarding_step {
        0 => {
            let key_state = if app.cfg.has_api_key {
                "•••••••• (saved in OS Keyring)".to_string()
            } else {
                "not set (Enter to add, or press s for offline Tier-0)".to_string()
            };
            let rows = [
                ("Provider", format!("{}  (←→ or Enter to cycle)", app.cfg.provider_preset)),
                ("API Key", key_state),
                ("Continue →", "Proceed to Step 2 (index repository)".to_string()),
            ];
            let val_max = inner_w.saturating_sub(18).max(12);
            for (i, (lbl, val)) in rows.iter().enumerate() {
                let sel = i == app.modal_idx && app.edit_field.is_none();
                let v = truncate(val, val_max);
                if sel {
                    lines.push(Line::from(vec![
                        Span::styled(" ▸ ", t.selected()),
                        Span::styled(format!("{lbl:<14}"), t.selected()),
                        Span::styled(format!("{v:<val_max$} "), t.selected_muted()),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::raw("   "),
                        Span::styled(format!("{lbl:<14}"), t.bold()),
                        Span::styled(v, t.dim()),
                    ]));
                }
            }
        }
        1 => {
            let cwd_label = std::env::current_dir()
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                .unwrap_or_else(|| ".".to_string());
            let target_disp = if app.onboarding_target == "." {
                format!(".  ({cwd_label})")
            } else {
                app.onboarding_target.clone()
            };
            let rows = [
                ("Target", format!("{target_disp}  (Enter to edit path/URL)")),
                ("Index Now →", "Build local SQLite code graph & start Copilot".to_string()),
                ("Skip →", "Continue without indexing yet".to_string()),
            ];
            let val_max = inner_w.saturating_sub(18).max(12);
            for (i, (lbl, val)) in rows.iter().enumerate() {
                let sel = i == app.modal_idx && app.edit_field.is_none();
                let v = truncate(val, val_max);
                if sel {
                    lines.push(Line::from(vec![
                        Span::styled(" ▸ ", t.selected()),
                        Span::styled(format!("{lbl:<14}"), t.selected()),
                        Span::styled(format!("{v:<val_max$} "), t.selected_muted()),
                    ]));
                } else {
                    lines.push(Line::from(vec![
                        Span::raw("   "),
                        Span::styled(format!("{lbl:<14}"), t.bold()),
                        Span::styled(v, t.dim()),
                    ]));
                }
            }
        }
        _ => {
            lines.push(Line::from(vec![
                Span::styled("  Ask anything   ", t.accent_bold()),
                Span::styled("Copilot mode is active (Tier-0 FTS5 → streaming LLM)", t.dim()),
            ]));
            lines.push(Line::from(vec![
                Span::styled("  / commands     ", t.accent_bold()),
                Span::styled("Slash palette · /help opens interactive command runner", t.dim()),
            ]));
            lines.push(Line::from(vec![
                Span::styled("  @file#line     ", t.accent_bold()),
                Span::styled("Redacted code slice · ! cmd runs shell commands", t.dim()),
            ]));
            lines.push(Line::from(vec![
                Span::styled("  Ctrl+C         ", t.accent_bold()),
                Span::styled("Clean exit with Session Key synced to Desktop [CLI]", t.dim()),
            ]));
            lines.push(Line::from(""));
            lines.push(Line::from(vec![
                Span::styled(" ▸ ", t.selected()),
                Span::styled(" Start using CodeAtlas (Enter) ", t.selected()),
            ]));
        }
    }

    if let Some(ref field) = app.edit_field {
        lines.push(Line::from(""));
        let shown = if field.masked {
            "•".repeat(field.value.chars().count())
        } else {
            field.value.clone()
        };
        let blink_on = (app.tick / 6) % 2 == 0;
        let cur = if blink_on { "▍" } else { " " };
        lines.push(Line::from(vec![
            Span::styled(format!("  {} ", field.label), t.accent_bold()),
            Span::styled("❯ ", t.accent()),
            Span::styled(truncate(&shown, inner_w.saturating_sub(24)), t.text()),
            Span::styled(cur, t.accent_bold()),
        ]));
    } else if let Some((ref note, tone)) = app.modal_note {
        lines.push(Line::from(""));
        lines.push(Line::styled(format!("  {note}"), style_for_tone(t, tone)));
    }

    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_help_modal(f: &mut Frame, app: &App, root: Rect) {
    let t = &app.theme;
    let area = centered_rect(90, 22, root);
    f.render_widget(Clear, area);

    let title = format!(" Help & Commands ({}/{}) ", app.modal_idx + 1, SLASH_COMMANDS.len());
    let hint = " ↑↓/Wheel browse · Enter run/insert · Esc close ";
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.accent())
        .title(Span::styled(title, t.accent_bold()))
        .title_bottom(Line::from(Span::styled(hint, t.dim())).alignment(Alignment::Right));

    let inner = block.inner(area);
    f.render_widget(block, area);

    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(if inner.width >= 68 {
            [Constraint::Percentage(46), Constraint::Percentage(54)]
        } else {
            [Constraint::Percentage(100), Constraint::Percentage(0)]
        })
        .split(inner);

    let visible = split[0].height.saturating_sub(2) as usize;
    let start = app
        .modal_scroll
        .min(SLASH_COMMANDS.len().saturating_sub(visible.max(1)));

    let mut list_lines: Vec<Line> = vec![Line::from("")];
    for (offset, (cmd, badge, _, _)) in SLASH_COMMANDS
        .iter()
        .skip(start)
        .take(visible.max(1))
        .enumerate()
    {
        let idx = start + offset;
        let selected = idx == app.modal_idx;
        let row_w = split[0].width.saturating_sub(11) as usize;
        if selected {
            list_lines.push(Line::from(vec![
                Span::styled(" ▸ ", t.selected()),
                Span::styled(format!("{cmd:<row_w$}"), t.selected()),
                Span::styled(format!("[{badge}] "), t.selected_muted()),
            ]));
        } else {
            let badge_style = if *badge == "RUN" { t.badge_run() } else { t.badge_arg() };
            list_lines.push(Line::from(vec![
                Span::raw("   "),
                Span::styled(format!("{cmd:<row_w$}"), t.accent_bold()),
                Span::styled(format!("[{badge}] "), badge_style),
            ]));
        }
    }
    f.render_widget(Paragraph::new(list_lines), split[0]);

    if split[1].width >= 20 {
        let (cmd, badge, _, runs_now) = SLASH_COMMANDS
            .get(app.modal_idx)
            .copied()
            .unwrap_or(SLASH_COMMANDS[0]);
        let (category, usage, detail) = help_detail(cmd);
        let action_note = if runs_now {
            "Enter executes immediately."
        } else {
            "Enter inserts into composer for arguments."
        };
        let detail_block = Block::default()
            .borders(Borders::LEFT)
            .border_style(t.accent_border());
        let d_inner = detail_block.inner(split[1]);
        f.render_widget(detail_block, split[1]);

        let mut d_lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(format!("  {cmd}  "), t.accent_bold()),
                Span::styled(format!("[{badge}]"), if badge == "RUN" { t.badge_run() } else { t.badge_arg() }),
            ]),
            Line::styled(format!("  {category}"), t.dim()),
            Line::from(""),
            Line::from(vec![
                Span::styled("  Usage:  ", t.bold()),
                Span::styled(usage, t.text()),
            ]),
            Line::from(""),
            Line::styled(format!("  {detail}"), t.text()),
            Line::from(""),
            Line::styled(format!("  ▸ {action_note}"), t.accent()),
            Line::from(""),
            Line::styled("  Shortcuts", t.bold()),
            Line::styled("  Wheel / PgUp / PgDn   scroll transcript", t.dim()),
            Line::styled("  Alt+↑↓                scroll 1 line", t.dim()),
            Line::styled("  Ctrl+G / Alt+End      top / bottom", t.dim()),
            Line::styled("  Ctrl+O                fold/expand output", t.dim()),
            Line::styled("  Ctrl+A/E/U/W          line edit", t.dim()),
            Line::styled("  Esc                   stop stream / close", t.dim()),
            Line::styled("  Ctrl+C                quit & print session key", t.dim()),
        ];
        if d_inner.height < 18 {
            d_lines.truncate(d_inner.height as usize);
        }
        f.render_widget(Paragraph::new(d_lines).wrap(Wrap { trim: false }), d_inner);
    }
}

fn draw_settings_modal(f: &mut Frame, app: &App, root: Rect) {
    let t = &app.theme;
    let area = centered_rect(76, 18, root);
    f.render_widget(Clear, area);

    let tabs = [
        (SettingsTab::Keys, "1 Keys"),
        (SettingsTab::Model, "2 Model"),
        (SettingsTab::Limits, "3 Limits"),
        (SettingsTab::Mcp, "4 MCP"),
    ];
    let mut title_spans = vec![Span::styled(" Settings · ", t.accent_bold())];
    for (tab, label) in tabs {
        if tab == app.settings_tab {
            title_spans.push(Span::styled(format!("[{label}]"), t.selected()));
        } else {
            title_spans.push(Span::styled(format!(" {label} "), t.dim()));
        }
        title_spans.push(Span::raw(" "));
    }

    let hint = if app.edit_field.is_some() {
        " Enter save · Esc cancel "
    } else {
        " ↑↓ move · Enter select/edit · Tab section · t test · Esc close "
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.accent())
        .title(Line::from(title_spans))
        .title_bottom(Line::from(Span::styled(hint, t.dim())).alignment(Alignment::Right));

    let inner = block.inner(area);
    f.render_widget(block, area);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(""));

    let rows = settings_rows(app);
    let inner_w = inner.width.saturating_sub(4) as usize;
    for (i, (label, value)) in rows.iter().enumerate() {
        let selected = i == app.modal_idx && app.edit_field.is_none();
        let val_max = inner_w.saturating_sub(18).max(10);
        let val_txt = truncate(value, val_max);
        if selected {
            lines.push(Line::from(vec![
                Span::styled(" ▸ ", t.selected()),
                Span::styled(format!("{label:<16}"), t.selected()),
                Span::styled(format!("{val_txt:<val_max$} "), t.selected_muted()),
            ]));
        } else {
            lines.push(Line::from(vec![
                Span::raw("   "),
                Span::styled(format!("{label:<16}"), t.bold()),
                Span::styled(val_txt, t.dim()),
            ]));
        }
    }

    if let Some(ref field) = app.edit_field {
        lines.push(Line::from(""));
        let shown = if field.masked {
            "•".repeat(field.value.chars().count())
        } else {
            field.value.clone()
        };
        let blink_on = (app.tick / 6) % 2 == 0;
        let cur = if blink_on { "▍" } else { " " };
        lines.push(Line::from(vec![
            Span::styled(format!("  {} ", field.label), t.accent_bold()),
            Span::styled("❯ ", t.accent()),
            Span::styled(truncate(&shown, inner_w.saturating_sub(24)), t.text()),
            Span::styled(cur, t.accent_bold()),
        ]));
        if field.masked {
            lines.push(Line::styled(
                "    Saved directly to OS Keyring. Leave empty + Enter to clear.",
                t.dim(),
            ));
        }
    } else if let Some((ref note, tone)) = app.modal_note {
        lines.push(Line::from(""));
        lines.push(Line::styled(format!("  {note}"), style_for_tone(t, tone)));
    } else if app.settings_tab == SettingsTab::Mcp {
        lines.push(Line::from(""));
        for l in mcp_config_json().lines() {
            lines.push(Line::styled(format!("  {l}"), t.dim()));
        }
    }

    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

fn draw_models_modal(f: &mut Frame, app: &App, root: Rect) {
    let t = &app.theme;
    let area = centered_rect(76, 18, root);
    f.render_widget(Clear, area);

    let filtered = app.filtered_models();
    let title = format!(" Models ({}) · {} ", filtered.len(), app.cfg.provider_preset);
    let hint = " ↑↓ · Enter select · r refresh · Esc back ";

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(t.accent())
        .title(Span::styled(title, t.accent_bold()))
        .title_bottom(Line::from(Span::styled(hint, t.dim())).alignment(Alignment::Right));

    let inner = block.inner(area);
    f.render_widget(block, area);

    let mut lines: Vec<Line> = Vec::new();
    let filter_disp = if app.models_filter.is_empty() {
        "type to filter models…".to_string()
    } else {
        app.models_filter.clone()
    };
    let filter_style = if app.models_filter.is_empty() { t.dim() } else { t.text() };
    lines.push(Line::from(vec![
        Span::styled("  ❯ ", t.accent_bold()),
        Span::styled(filter_disp, filter_style),
    ]));
    lines.push(Line::from(""));

    let visible = inner.height.saturating_sub(4) as usize;
    let max_w = inner.width.saturating_sub(14) as usize;
    if filtered.is_empty() {
        let msg = if app.busy {
            "  Fetching models from provider…"
        } else if let Some((ref note, _)) = app.modal_note {
            note.as_str()
        } else {
            "  No models loaded. Press r to fetch (or set model in /settings)."
        };
        lines.push(Line::styled(format!("  {}", msg.trim()), t.dim()));
    } else {
        let start = app.modal_scroll.min(filtered.len().saturating_sub(visible));
        for (offset, m) in filtered.iter().skip(start).take(visible).enumerate() {
            let idx = start + offset;
            let selected = idx == app.modal_idx;
            let active_mark = if m.id == app.cfg.model_id { "*" } else { " " };
            let tag = if m.is_free { "free" } else { "" };
            let label = truncate(&m.id, max_w.saturating_sub(6));
            if selected {
                lines.push(Line::from(vec![
                    Span::styled(" ▸ ", t.selected()),
                    Span::styled(format!("{active_mark} {label:<max_w$}"), t.selected()),
                    Span::styled(format!(" {tag:>4} "), t.selected_muted()),
                ]));
            } else {
                lines.push(Line::from(vec![
                    Span::raw("   "),
                    Span::styled(format!("{active_mark} "), t.accent_bold()),
                    Span::styled(format!("{label:<max_w$}"), t.text()),
                    Span::styled(format!(" {tag:>4}"), t.dim()),
                ]));
            }
        }
    }

    f.render_widget(Paragraph::new(lines), inner);
}

pub fn run(resume: Option<&str>) -> Result<(), String> {
    let mut app = App::new();
    if let Some(key) = resume {
        app.load_resumed_thread(key);
    }

    let mut guard =
        TerminalGuard::enter().map_err(|e| format!("Failed to init terminal: {e}"))?;

    while !app.should_quit {
        app.tick = app.tick.wrapping_add(1);
        app.poll_worker();
        guard
            .terminal
            .draw(|f| draw(f, &mut app))
            .map_err(|e| format!("Render error: {e}"))?;

        if event::poll(Duration::from_millis(80)).map_err(|e| e.to_string())? {
            match event::read().map_err(|e| e.to_string())? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    app.handle_key(key.code, key.modifiers);
                }
                Event::Paste(text) => {
                    let clean = sanitize_paste(&text);
                    if let Some(ref mut field) = app.edit_field {
                        field.value.push_str(&clean);
                    } else if app.modal == ModalKind::Models {
                        app.models_filter.push_str(&clean);
                        app.modal_idx = 0;
                        app.modal_scroll = 0;
                    } else {
                        for c in clean.chars() {
                            app.insert_char(c);
                        }
                    }
                }
                Event::Mouse(mouse) => match mouse.kind {
                    MouseEventKind::ScrollUp => {
                        if app.modal == ModalKind::None {
                            app.scroll_up(3);
                        } else {
                            app.handle_modal_scroll(true);
                        }
                    }
                    MouseEventKind::ScrollDown => {
                        if app.modal == ModalKind::None {
                            app.scroll_down(3);
                        } else {
                            app.handle_modal_scroll(false);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    // Explicitly drop TerminalGuard BEFORE printing exit summary so we are
    // cleanly back in the parent terminal with zero overlap.
    drop(guard);

    let repo = app.active_session_name();
    let (session_key, synced) = if let Some(ref key) = app.active_thread_key {
        (key.clone(), true)
    } else {
        // Ensure a CLI session key exists and is synced to Desktop Recent chats
        let fallback_title = format!("CLI session · {repo}");
        match database::create_chat_thread_with_source(
            app.active_session_id,
            &repo,
            &fallback_title,
            "cli",
        ) {
            Ok(t) => (t.thread_key, true),
            Err(_) => (format!("ca_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]), false),
        }
    };

    print_exit_banner(&session_key, &repo, synced, app.theme.no_color);

    Ok(())
}

fn print_exit_banner(session_key: &str, repo: &str, synced: bool, no_color: bool) {
    let (bold, dim, reset) = if no_color {
        ("", "", "")
    } else {
        ("\x1b[1;97m", "\x1b[90m", "\x1b[0m")
    };

    println!();
    for row in BANNER {
        println!("  {bold}{row}{reset}");
    }
    println!();

    let inner_w: usize = 68;
    let title = format!(" Session · v{VERSION} ");
    let top_fill = "─".repeat(inner_w.saturating_sub(title.chars().count() + 1));
    let bot_fill = "─".repeat(inner_w);

    let key_val = format!("{session_key}  [CLI]");
    let repo_val = truncate(repo, inner_w.saturating_sub(14));
    let resume_val = format!("codeatlas --resume {session_key}");
    let sync_val = if synced {
        "synced to Desktop Recent chats [CLI]"
    } else {
        "local CLI session"
    };

    let print_row = |label: &str, value: &str, highlight: bool| {
        let content_w = inner_w.saturating_sub(14);
        let val = truncate(value, content_w);
        let pad = content_w.saturating_sub(val.chars().count());
        let val_style = if highlight { bold } else { "" };
        println!(
            "  {dim}│{reset}  {dim}{label:<10}{reset} {val_style}{val}{reset}{} {dim}│{reset}",
            " ".repeat(pad)
        );
    };

    println!("  {dim}╭─{reset}{bold}{title}{reset}{dim}{top_fill}╮{reset}");
    print_row("Session", &key_val, true);
    print_row("Repo", &repo_val, false);
    print_row("Resume", &resume_val, true);
    print_row("Sync", sync_val, false);
    println!("  {dim}╰{bot_fill}╯{reset}");
    println!();
}

#[cfg(test)]
mod tests {
    use super::{char_to_byte_idx, parse_at_slice, parse_slash_command, sanitize_paste, truncate};

    #[test]
    fn parses_slash_commands_cleanly() {
        assert_eq!(parse_slash_command("search Auth"), ("search".into(), "Auth".into()));
        assert_eq!(parse_slash_command("repos"), ("repos".into(), "".into()));
    }

    #[test]
    fn parses_at_file_line_references() {
        assert_eq!(parse_at_slice("@src/main.rs#42"), Some(("src/main.rs".into(), 42)));
        assert_eq!(parse_at_slice("@src/main.rs#10-25"), Some(("src/main.rs".into(), 10)));
        assert_eq!(parse_at_slice("plain query"), None);
    }

    #[test]
    fn truncate_adds_ellipsis_cleanly() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("abcdefghijkl", 6), "abcde…");
    }

    #[test]
    fn char_index_handles_unicode_safely() {
        assert_eq!(char_to_byte_idx("▸ hi", 2), "▸ ".len());
    }

    #[test]
    fn sanitizes_bracketed_paste_without_newlines() {
        assert_eq!(sanitize_paste("foo\r\nbar\nbaz\n"), "foo bar baz");
        assert_eq!(sanitize_paste("\n\nhello"), "hello");
    }
}
