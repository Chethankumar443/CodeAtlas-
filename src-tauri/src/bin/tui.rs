use codeatlas_lib::{
    analyzer, code_graph, config,
    database::{self, HealthStats, SessionRecord},
    diff_audit::{self, BlastRadiusReport},
    export, updater,
};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind, KeyModifiers},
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
const SLASH_COMMANDS: [(&str, &str, &str, bool); 15] = [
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
    ("/status", "RUN", "SQLite, config, model & keyring health", true),
    ("/update", "RUN", "Check GitHub Releases for updates", true),
    ("/clear", "RUN", "Clear stream & restore banner", true),
    ("/help", "RUN", "Show commands & keyboard shortcuts", true),
    ("/quit", "RUN", "Exit CodeAtlas", true),
];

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

enum WorkerMsg {
    AnalyzeDone(Result<(i64, Vec<StyledLine>), String>),
    AuditDone(Result<BlastRadiusReport, String>),
    ShellDone(Result<Vec<StyledLine>, String>),
    UpdateDone(Result<String, String>),
}

/// Panic-safe terminal guard: restores raw mode, alt-screen, and cursor.
struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Terminal<ratatui::backend::CrosstermBackend<Stdout>>> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, Hide, EnableBracketedPaste)?;
        let backend = ratatui::backend::CrosstermBackend::new(stdout);
        Terminal::new(backend)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), DisableBracketedPaste, Show, LeaveAlternateScreen);
    }
}

struct App {
    theme: Theme,
    sessions: Vec<SessionRecord>,
    active_session_id: Option<i64>,
    file_cache: Vec<String>,
    health: Option<HealthStats>,

    stream: Vec<StreamBlock>,
    scroll_offset: u16,

    input: String,
    cursor: usize, // char index within `input`
    history: Vec<String>,
    history_idx: Option<usize>,

    popup_idx: usize,
    popup_scroll: usize,
    pending_delete: Option<(i64, String)>,

    status_note: String,
    status_tone: LineTone,
    update_badge: Option<String>,
    busy: bool,
    tick: usize,
    last_esc: Option<Instant>,
    last_ctrl_c: Option<Instant>,
    should_quit: bool,

    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
}

impl App {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            theme: Theme::detect(),
            sessions: Vec::new(),
            active_session_id: None,
            file_cache: Vec::new(),
            health: None,
            stream: Vec::new(),
            scroll_offset: 0,
            input: String::new(),
            cursor: 0,
            history: load_history(),
            history_idx: None,
            popup_idx: 0,
            popup_scroll: 0,
            pending_delete: None,
            status_note: String::from("ready"),
            status_tone: LineTone::Dim,
            update_badge: None,
            busy: false,
            tick: 0,
            last_esc: None,
            last_ctrl_c: None,
            should_quit: false,
            tx,
            rx,
        };
        app.reload_sessions();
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

        self.run_search(&raw);
    }

    fn run_slash(&mut self, cmd: &str, arg: &str) {
        match cmd {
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
            "status" => self.run_status(),
            "update" => self.spawn_update_check(),
            "clear" => {
                self.stream.clear();
                self.scroll_offset = 0;
                self.set_status("cleared", LineTone::Dim);
            }
            "help" | "?" => self.run_help(),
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

    fn run_help(&mut self) {
        let mut lines = vec![StyledLine::new("  Commands", LineTone::Bold)];
        for (cmd, badge, desc, _) in SLASH_COMMANDS {
            lines.push(StyledLine::new(
                format!("    {cmd:<12} [{badge}]  {desc}"),
                LineTone::Normal,
            ));
        }
        lines.push(StyledLine::new("", LineTone::Dim));
        lines.push(StyledLine::new(
            "  Shortcuts:  Tab complete · ←→ edit · @file#line · ! cmd · Ctrl+O fold · PgUp/PgDn scroll · Esc×2 clear · Ctrl+C×2 quit",
            LineTone::Dim,
        ));
        self.push_block(StreamBlock::plain(lines));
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
            }
        }
    }

    fn toggle_last_collapsible(&mut self) {
        if let Some(block) = self.stream.iter_mut().rev().find(|b| b.collapsible) {
            block.collapsed = !block.collapsed;
            let state = if block.collapsed { "collapsed" } else { "expanded" };
            self.set_status(state, LineTone::Dim);
        }
    }

    fn handle_key(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c')) {
            let now = Instant::now();
            if self
                .last_ctrl_c
                .is_some_and(|prev| now.duration_since(prev) < Duration::from_secs(2))
            {
                self.should_quit = true;
            } else {
                self.last_ctrl_c = Some(now);
                self.set_input(String::new());
                self.pending_delete = None;
                self.set_status("press Ctrl+C again to quit", LineTone::Warn);
            }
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
            KeyCode::Up => self.history_prev(),
            KeyCode::Down => self.history_next(),
            KeyCode::PageUp => self.scroll_offset = self.scroll_offset.saturating_add(10),
            KeyCode::PageDown => self.scroll_offset = self.scroll_offset.saturating_sub(10),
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

fn draw(f: &mut Frame, app: &App) {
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
        draw_banner(f, app, content_col);
    } else {
        draw_stream(f, app, content_col);
    }

    let composer_col = centered_column(88, shell[1]);
    draw_composer(f, app, composer_col);
    draw_footer(f, app, shell[2]);

    // Centered, rounded floating slash / @ popup above the composer
    let popup_kind = app.active_popup();
    if popup_kind != PopupKind::None {
        draw_centered_popup(f, app, popup_kind, composer_col);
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
        Span::styled("/repos", t.accent_bold()),
        Span::styled(" switch   ", t.dim()),
        Span::styled("/search", t.accent_bold()),
        Span::styled(" symbols   ", t.dim()),
        Span::styled("/help", t.accent_bold()),
        Span::styled(" commands", t.dim()),
    ]));

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), v[1]);
}

fn draw_stream(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let mut rendered: Vec<Line> = Vec::new();
    rendered.push(Line::from(""));

    for block in &app.stream {
        if block.collapsed {
            for sl in block.lines.iter().take(COLLAPSE_PREVIEW_LINES) {
                rendered.push(Line::styled(sl.text.clone(), style_for_tone(t, sl.tone)));
            }
            let hidden = block.lines.len().saturating_sub(COLLAPSE_PREVIEW_LINES);
            rendered.push(Line::styled(
                format!("  … {hidden} more lines (Ctrl+O to expand)"),
                t.dim(),
            ));
        } else {
            for sl in &block.lines {
                rendered.push(Line::styled(sl.text.clone(), style_for_tone(t, sl.tone)));
            }
        }
        rendered.push(Line::from(""));
    }

    let total = rendered.len() as u16;
    let view_h = area.height;
    let max_scroll = total.saturating_sub(view_h);
    let scroll_top = max_scroll.saturating_sub(app.scroll_offset.min(max_scroll));

    let para = Paragraph::new(rendered)
        .scroll((scroll_top, 0))
        .wrap(Wrap { trim: false });
    f.render_widget(para, area);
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
        Line::from(vec![
            Span::styled(" ❯ ", t.accent_bold()),
            Span::styled(cursor_glyph, t.accent_bold()),
            Span::styled(
                "Search symbols, paste path/URL, / commands, @ file, or ! cmd",
                t.dim(),
            ),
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
    let hint_text = if area.width >= 92 {
        "/ commands · @ file · Ctrl+O fold · Ctrl+C×2 quit "
    } else {
        "/ cmds · @ file · Ctrl+C×2 quit "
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

    let left = Line::from(vec![
        Span::styled(format!(" {} ", app.active_session_name()), t.bold()),
        Span::styled(format!("· {db_kb:.1} KB · "), t.dim()),
        Span::styled(status, style_for_tone(t, app.status_tone)),
    ]);

    f.render_widget(Paragraph::new(left), cols[0]);
    f.render_widget(
        Paragraph::new(Line::styled(hint_text, t.dim())).alignment(Alignment::Right),
        cols[1],
    );
}

pub fn run() -> Result<(), String> {
    let mut terminal =
        TerminalGuard::enter().map_err(|e| format!("Failed to init terminal: {e}"))?;
    let mut app = App::new();

    while !app.should_quit {
        app.tick = app.tick.wrapping_add(1);
        app.poll_worker();
        terminal
            .draw(|f| draw(f, &mut app))
            .map_err(|e| format!("Render error: {e}"))?;

        if event::poll(Duration::from_millis(80)).map_err(|e| e.to_string())? {
            match event::read().map_err(|e| e.to_string())? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    app.handle_key(key.code, key.modifiers);
                }
                Event::Paste(text) => {
                    let clean = sanitize_paste(&text);
                    for c in clean.chars() {
                        app.insert_char(c);
                    }
                }
                _ => {}
            }
        }
    }

    Ok(())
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
