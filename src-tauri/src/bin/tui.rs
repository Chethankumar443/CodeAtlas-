use codeatlas_lib::{
    analyzer, code_graph, config,
    database::{self, HealthStats, SessionRecord},
    diff_audit::{self, BlastRadiusReport},
    export, updater,
};
use crossterm::{
    cursor::{Hide, Show},
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{
        Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState,
        Wrap,
    },
    Frame, Terminal,
};
use std::io::{self, Stdout};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

const EXPORT_FORMATS: [(&str, &str); 5] = [
    ("agents_md", "AGENTS.md     universal agent instructions"),
    ("cursorrules", ".cursorrules  Cursor IDE rules"),
    ("claude_md", "CLAUDE.md     Claude Code guide"),
    ("markdown", "Markdown      full architecture digest"),
    ("pdf", "PDF           offline printable report"),
];

const SLASH_COMMANDS: [(&str, &str); 9] = [
    ("/analyze <path|url>", "Index a local folder or GitHub repository"),
    ("/search <query>", "0-token FTS5 symbol search"),
    ("/summary", "Show file, symbol & import-edge counts"),
    ("/audit", "Offline git blast-radius & license check"),
    ("/export", "Export with Local Redaction Certificate"),
    ("/repos", "Manage indexed repositories"),
    ("/update", "Check GitHub Releases for updates"),
    ("/help", "Keyboard shortcuts"),
    ("/quit", "Exit CodeAtlas"),
];

const SPINNER: [&str; 4] = ["|", "/", "-", "\\"];

/// Monochrome-first theme that inherits the user's terminal background (works on
/// both light and dark terminals) and respects the standard `NO_COLOR` env var.
#[derive(Debug, Clone, Copy)]
struct Theme {
    no_color: bool,
    accent: Color,
}

impl Theme {
    fn detect() -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self {
            no_color,
            accent: if no_color { Color::Reset } else { Color::Cyan },
        }
    }

    fn primary(&self) -> Style {
        Style::default()
    }

    fn heading(&self) -> Style {
        Style::default().add_modifier(Modifier::BOLD)
    }

    fn muted(&self) -> Style {
        Style::default().add_modifier(Modifier::DIM)
    }

    fn accent(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(self.accent)
        }
    }

    fn accent_bold(&self) -> Style {
        self.accent().add_modifier(Modifier::BOLD)
    }

    fn selected(&self) -> Style {
        Style::default().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    }

    fn border(&self) -> Style {
        self.muted()
    }

    fn border_focused(&self) -> Style {
        self.accent()
    }

    fn status_ok(&self) -> Style {
        self.accent()
    }

    fn status_warn(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::Yellow)
        }
    }

    fn status_err(&self) -> Style {
        if self.no_color {
            Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::default().fg(Color::Red)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Home,
    Repos,
    Search,
    Summary,
    Audit,
}

impl ActiveTab {
    const ALL: [ActiveTab; 5] = [
        ActiveTab::Home,
        ActiveTab::Repos,
        ActiveTab::Search,
        ActiveTab::Summary,
        ActiveTab::Audit,
    ];

    fn label(self) -> &'static str {
        match self {
            ActiveTab::Home => "Home",
            ActiveTab::Repos => "Repos",
            ActiveTab::Search => "Explorer",
            ActiveTab::Summary => "Graph",
            ActiveTab::Audit => "Audit",
        }
    }

    fn key_hint(self) -> &'static str {
        match self {
            ActiveTab::Home => "1",
            ActiveTab::Repos => "2",
            ActiveTab::Search => "3",
            ActiveTab::Summary => "4",
            ActiveTab::Audit => "5",
        }
    }

    fn index(self) -> usize {
        match self {
            ActiveTab::Home => 0,
            ActiveTab::Repos => 1,
            ActiveTab::Search => 2,
            ActiveTab::Summary => 3,
            ActiveTab::Audit => 4,
        }
    }

    fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputMode {
    Normal,
    CommandBar,
    ExportModal,
    CommandPalette,
    ConfirmDelete,
    HelpOverlay,
}

impl InputMode {
    fn badge(self) -> &'static str {
        match self {
            InputMode::Normal => "NORMAL",
            InputMode::CommandBar => "INPUT",
            InputMode::ExportModal => "EXPORT",
            InputMode::CommandPalette => "PALETTE",
            InputMode::ConfirmDelete => "CONFIRM",
            InputMode::HelpOverlay => "HELP",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoticeKind {
    Info,
    Ok,
    Warn,
    Err,
}

enum WorkerMsg {
    AnalyzeDone(Result<String, String>),
    AuditDone(Result<BlastRadiusReport, String>),
    UpdateDone(Result<String, String>),
}

/// Panic-safe terminal guard: enters alt-screen, hides cursor, and restores
/// raw mode, screen, and cursor visibility unconditionally on drop.
struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Terminal<ratatui::backend::CrosstermBackend<Stdout>>> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, Hide)?;
        let backend = ratatui::backend::CrosstermBackend::new(stdout);
        Terminal::new(backend)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), Show, LeaveAlternateScreen);
    }
}

struct App {
    theme: Theme,
    tab: ActiveTab,
    input_mode: InputMode,
    sessions: Vec<SessionRecord>,
    repo_table_state: TableState,
    active_session_id: Option<i64>,
    health: Option<HealthStats>,

    command_input: String,
    search_query: String,
    search_hits: Vec<code_graph::SymbolNode>,
    search_list_state: ListState,
    current_slice: Option<code_graph::FileSlice>,
    current_neighbors: Option<(Vec<code_graph::ImportEdge>, Vec<code_graph::ImportEdge>)>,
    show_neighbors: bool,

    summary: Option<code_graph::GraphSummary>,
    audit: Option<BlastRadiusReport>,

    export_idx: usize,
    palette_idx: usize,

    status_msg: String,
    status_kind: NoticeKind,
    update_badge: Option<String>,
    busy: bool,
    tick: usize,
    should_quit: bool,

    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
}

impl App {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            theme: Theme::detect(),
            tab: ActiveTab::Home,
            input_mode: InputMode::Normal,
            sessions: Vec::new(),
            repo_table_state: TableState::default(),
            active_session_id: None,
            health: None,
            command_input: String::new(),
            search_query: String::new(),
            search_hits: Vec::new(),
            search_list_state: ListState::default(),
            current_slice: None,
            current_neighbors: None,
            show_neighbors: false,
            summary: None,
            audit: None,
            export_idx: 0,
            palette_idx: 0,
            status_msg: String::from("Ready"),
            status_kind: NoticeKind::Info,
            update_badge: None,
            busy: false,
            tick: 0,
            should_quit: false,
            tx,
            rx,
        };
        app.reload_sessions();
        app.spawn_update_check();
        app
    }

    fn set_status(&mut self, msg: impl Into<String>, kind: NoticeKind) {
        self.status_msg = msg.into();
        self.status_kind = kind;
    }

    fn reload_sessions(&mut self) {
        self.health = database::health_stats().ok();
        match database::list_sessions(None) {
            Ok(list) => {
                self.sessions = list;
                if self.sessions.is_empty() {
                    self.repo_table_state.select(None);
                    self.active_session_id = None;
                    self.summary = None;
                    self.audit = None;
                } else {
                    let selected = self
                        .repo_table_state
                        .selected()
                        .unwrap_or(0)
                        .min(self.sessions.len() - 1);
                    self.repo_table_state.select(Some(selected));
                    if self.active_session_id.is_none()
                        || !self.sessions.iter().any(|s| Some(s.id) == self.active_session_id)
                    {
                        self.active_session_id = Some(self.sessions[selected].id);
                    }
                    self.refresh_active_summary();
                }
            }
            Err(e) => self.set_status(format!("DB error: {e}"), NoticeKind::Err),
        }
    }

    fn selected_session(&self) -> Option<&SessionRecord> {
        self.repo_table_state
            .selected()
            .and_then(|i| self.sessions.get(i))
    }

    fn active_session(&self) -> Option<&SessionRecord> {
        self.active_session_id
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
    }

    fn active_session_name(&self) -> &str {
        self.active_session()
            .map(|s| s.repo_name.as_str())
            .unwrap_or("none")
    }

    fn refresh_active_summary(&mut self) {
        if let Some(id) = self.active_session_id {
            self.summary = code_graph::get_graph_summary(id).ok();
        } else {
            self.summary = None;
        }
    }

    fn run_search(&mut self, query_text: String) {
        let Some(session_id) = self.active_session_id else {
            self.set_status("No repository indexed. Run /analyze .", NoticeKind::Warn);
            return;
        };
        let q = query_text.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.search_query = q.clone();
        self.tab = ActiveTab::Search;
        match code_graph::search_symbols(session_id, &q, 50) {
            Ok(hits) => {
                let count = hits.len();
                self.search_hits = hits;
                if count > 0 {
                    self.search_list_state.select(Some(0));
                    self.load_selected_slice();
                    self.set_status(format!("{count} symbols for '{q}' (0 tokens)"), NoticeKind::Ok);
                } else {
                    self.search_list_state.select(None);
                    self.current_slice = None;
                    self.current_neighbors = None;
                    self.set_status(format!("No matches for '{q}'"), NoticeKind::Warn);
                }
            }
            Err(e) => self.set_status(format!("Search error: {e}"), NoticeKind::Err),
        }
    }

    fn load_selected_slice(&mut self) {
        let (Some(session_id), Some(idx)) =
            (self.active_session_id, self.search_list_state.selected())
        else {
            return;
        };
        let Some(sym) = self.search_hits.get(idx) else {
            return;
        };
        let file = sym.file_path.clone();
        let line = sym.line as usize;
        self.current_slice = code_graph::get_file_slice(session_id, &file, line, 16).ok();
        self.current_neighbors = code_graph::get_neighbors(session_id, &file).ok();
    }

    fn submit_command_bar(&mut self) {
        let raw = self.command_input.trim().to_string();
        self.command_input.clear();
        self.input_mode = InputMode::Normal;
        if raw.is_empty() {
            return;
        }
        self.execute_command(&raw);
    }

    fn execute_command(&mut self, raw: &str) {
        let trimmed = raw.trim();
        if let Some(rest) = trimmed.strip_prefix('/') {
            let mut parts = rest.splitn(2, char::is_whitespace);
            let cmd = parts.next().unwrap_or("").to_lowercase();
            let arg = parts.next().unwrap_or("").trim().to_string();
            match cmd.as_str() {
                "analyze" | "index" => {
                    let target = if arg.is_empty() { ".".to_string() } else { arg };
                    self.spawn_analyze(target);
                }
                "search" | "s" | "find" => {
                    if arg.is_empty() {
                        self.tab = ActiveTab::Search;
                        self.set_status("Enter a symbol query with i", NoticeKind::Info);
                    } else {
                        self.run_search(arg);
                    }
                }
                "repos" | "repo" => self.tab = ActiveTab::Repos,
                "summary" | "graph" => {
                    self.tab = ActiveTab::Summary;
                    self.refresh_active_summary();
                }
                "audit" | "risk" => {
                    self.tab = ActiveTab::Audit;
                    self.spawn_audit();
                }
                "export" => {
                    if self.active_session_id.is_some() {
                        self.input_mode = InputMode::ExportModal;
                    } else {
                        self.set_status("Index a repository first with /analyze .", NoticeKind::Warn);
                    }
                }
                "update" => self.spawn_update_check(),
                "help" | "?" => self.input_mode = InputMode::HelpOverlay,
                "quit" | "exit" | "q" => self.should_quit = true,
                other => self.set_status(format!("Unknown command '/{other}'"), NoticeKind::Warn),
            }
        } else if Path::new(trimmed).is_dir() || trimmed.contains("github.com/") {
            self.spawn_analyze(trimmed.to_string());
        } else {
            self.run_search(trimmed.to_string());
        }
    }

    fn spawn_analyze(&mut self, target: String) {
        if self.busy {
            self.set_status("Task already running", NoticeKind::Warn);
            return;
        }
        self.busy = true;
        self.set_status(format!("Indexing {target}"), NoticeKind::Info);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = (|| -> Result<String, String> {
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
                    "offline-tui",
                    &summary.source_license,
                    summary.secret_warnings,
                )?;
                let (syms, edges) =
                    code_graph::index_session_graph(session_id, &summary.indexed_files)?;
                Ok(format!(
                    "Indexed {} ({} files, {syms} symbols, {edges} edges)",
                    summary.repo_name, summary.file_count
                ))
            })();
            let _ = tx.send(WorkerMsg::AnalyzeDone(res));
        });
    }

    fn spawn_audit(&mut self) {
        let Some(session_id) = self.active_session_id else {
            self.set_status("Select a repository first", NoticeKind::Warn);
            return;
        };
        if self.busy {
            self.set_status("Task already running", NoticeKind::Warn);
            return;
        }
        self.busy = true;
        self.set_status("Running offline blast-radius audit", NoticeKind::Info);
        let tx = self.tx.clone();
        thread::spawn(move || {
            let res = diff_audit::compute_blast_radius(session_id);
            let _ = tx.send(WorkerMsg::AuditDone(res));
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
                        Ok(msg) => {
                            self.set_status(msg, NoticeKind::Ok);
                            self.reload_sessions();
                            self.tab = ActiveTab::Summary;
                        }
                        Err(e) => self.set_status(format!("Analyze failed: {e}"), NoticeKind::Err),
                    }
                }
                WorkerMsg::AuditDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(report) => {
                            let kind = if report.secret_warnings_in_diff > 0 {
                                NoticeKind::Err
                            } else {
                                NoticeKind::Ok
                            };
                            self.set_status(
                                format!(
                                    "{} changed, {} impacted, {} diff secrets",
                                    report.changed_files.len(),
                                    report.impacted_modules.len(),
                                    report.secret_warnings_in_diff
                                ),
                                kind,
                            );
                            self.audit = Some(report);
                        }
                        Err(e) => self.set_status(format!("Audit failed: {e}"), NoticeKind::Err),
                    }
                }
                WorkerMsg::UpdateDone(res) => match res {
                    Ok(tag) if tag.starts_with("UPDATE:") => {
                        let ver = tag.trim_start_matches("UPDATE:");
                        self.update_badge = Some(format!("update {ver}"));
                        self.set_status(
                            format!("Release {ver} available (run: codeatlas update --install)"),
                            NoticeKind::Ok,
                        );
                    }
                    Ok(_) => self.update_badge = None,
                    Err(_) => {}
                },
            }
        }
    }

    fn handle_key(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c')) {
            self.should_quit = true;
            return;
        }
        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('k')) {
            self.input_mode = if self.input_mode == InputMode::CommandPalette {
                InputMode::Normal
            } else {
                InputMode::CommandPalette
            };
            return;
        }

        // Route input strictly through the active mode so printable keys in text
        // fields never trigger global navigation shortcuts.
        match self.input_mode {
            InputMode::Normal => self.handle_normal_key(code),
            InputMode::CommandBar => self.handle_command_bar(code),
            InputMode::ExportModal => self.handle_export_modal(code),
            InputMode::CommandPalette => self.handle_command_palette(code),
            InputMode::ConfirmDelete => self.handle_confirm_delete(code),
            InputMode::HelpOverlay => {
                if matches!(code, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('?') | KeyCode::Enter) {
                    self.input_mode = InputMode::Normal;
                }
            }
        }
    }

    fn handle_normal_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Char('?') => self.input_mode = InputMode::HelpOverlay,
            KeyCode::Tab => self.tab = self.tab.next(),
            KeyCode::BackTab => self.tab = self.tab.prev(),
            KeyCode::Char('1') => self.tab = ActiveTab::Home,
            KeyCode::Char('2') => self.tab = ActiveTab::Repos,
            KeyCode::Char('3') => self.tab = ActiveTab::Search,
            KeyCode::Char('4') => {
                self.tab = ActiveTab::Summary;
                self.refresh_active_summary();
            }
            KeyCode::Char('5') => {
                self.tab = ActiveTab::Audit;
                if self.audit.is_none() {
                    self.spawn_audit();
                }
            }
            KeyCode::Char('/') => {
                self.command_input.clear();
                self.command_input.push('/');
                self.input_mode = InputMode::CommandBar;
            }
            KeyCode::Char('i') | KeyCode::Char('s') => {
                self.command_input.clear();
                self.input_mode = InputMode::CommandBar;
            }
            KeyCode::Char('a') => {
                self.command_input = String::from("/analyze .");
                self.input_mode = InputMode::CommandBar;
            }
            KeyCode::Char('e') => {
                if self.active_session_id.is_some() {
                    self.input_mode = InputMode::ExportModal;
                } else {
                    self.set_status("No active repository to export", NoticeKind::Warn);
                }
            }
            KeyCode::Char('u') => {
                self.set_status("Checking GitHub Releases", NoticeKind::Info);
                self.spawn_update_check();
            }
            KeyCode::Char('r') => {
                if self.tab == ActiveTab::Audit {
                    self.spawn_audit();
                } else {
                    self.reload_sessions();
                    self.set_status("Refreshed local index", NoticeKind::Ok);
                }
            }
            KeyCode::Char('n') if self.tab == ActiveTab::Search => {
                self.show_neighbors = !self.show_neighbors;
            }
            KeyCode::Char('d') if self.tab == ActiveTab::Repos => {
                if self.selected_session().is_some() {
                    self.input_mode = InputMode::ConfirmDelete;
                }
            }
            KeyCode::Enter if self.tab == ActiveTab::Repos => {
                if let Some(s) = self.selected_session().cloned() {
                    self.active_session_id = Some(s.id);
                    self.audit = None;
                    self.search_hits.clear();
                    self.current_slice = None;
                    self.current_neighbors = None;
                    self.refresh_active_summary();
                    self.tab = ActiveTab::Search;
                    self.set_status(format!("Opened {}", s.repo_name), NoticeKind::Ok);
                }
            }
            KeyCode::Enter if self.tab == ActiveTab::Home => {
                self.command_input.clear();
                self.input_mode = InputMode::CommandBar;
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: isize) {
        match self.tab {
            ActiveTab::Repos if !self.sessions.is_empty() => {
                let cur = self.repo_table_state.selected().unwrap_or(0) as isize;
                let next = (cur + delta).clamp(0, (self.sessions.len() - 1) as isize) as usize;
                self.repo_table_state.select(Some(next));
                self.active_session_id = Some(self.sessions[next].id);
                self.refresh_active_summary();
            }
            ActiveTab::Search if !self.search_hits.is_empty() => {
                let cur = self.search_list_state.selected().unwrap_or(0) as isize;
                let next = (cur + delta).clamp(0, (self.search_hits.len() - 1) as isize) as usize;
                self.search_list_state.select(Some(next));
                self.load_selected_slice();
            }
            _ => {}
        }
    }

    fn handle_command_bar(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.command_input.clear();
                self.input_mode = InputMode::Normal;
            }
            KeyCode::Enter => self.submit_command_bar(),
            KeyCode::Backspace => {
                self.command_input.pop();
            }
            KeyCode::Char(c) => self.command_input.push(c),
            _ => {}
        }
    }

    fn handle_command_palette(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.input_mode = InputMode::Normal,
            KeyCode::Down | KeyCode::Char('j') => {
                self.palette_idx = (self.palette_idx + 1) % SLASH_COMMANDS.len();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.palette_idx =
                    (self.palette_idx + SLASH_COMMANDS.len() - 1) % SLASH_COMMANDS.len();
            }
            KeyCode::Enter => {
                let cmd = SLASH_COMMANDS[self.palette_idx].0.to_string();
                self.input_mode = InputMode::Normal;
                if cmd.contains('<') {
                    let base = cmd.split_whitespace().next().unwrap_or("/help");
                    self.command_input = format!("{base} ");
                    self.input_mode = InputMode::CommandBar;
                } else {
                    self.execute_command(&cmd);
                }
            }
            _ => {}
        }
    }

    fn handle_export_modal(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.input_mode = InputMode::Normal,
            KeyCode::Down | KeyCode::Char('j') => {
                self.export_idx = (self.export_idx + 1) % EXPORT_FORMATS.len();
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.export_idx =
                    (self.export_idx + EXPORT_FORMATS.len() - 1) % EXPORT_FORMATS.len();
            }
            KeyCode::Enter => {
                let format = EXPORT_FORMATS[self.export_idx].0;
                self.input_mode = InputMode::Normal;
                if let Some(id) = self.active_session_id {
                    match database::get_session(id).and_then(|opt| {
                        let s = opt.ok_or_else(|| format!("Session #{id} not found"))?;
                        export::export_session(&s, format)
                    }) {
                        Ok(res) => self.set_status(
                            format!("Exported {} -> {}", res.format, res.path),
                            NoticeKind::Ok,
                        ),
                        Err(e) => self.set_status(format!("Export failed: {e}"), NoticeKind::Err),
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_confirm_delete(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                if let Some(s) = self.selected_session().cloned() {
                    match database::delete_session(s.id) {
                        Ok(()) => {
                            self.set_status(format!("Deleted {}", s.repo_name), NoticeKind::Ok);
                            self.reload_sessions();
                        }
                        Err(e) => self.set_status(format!("Delete failed: {e}"), NoticeKind::Err),
                    }
                }
                self.input_mode = InputMode::Normal;
            }
            _ => {
                self.input_mode = InputMode::Normal;
                self.set_status("Delete canceled", NoticeKind::Info);
            }
        }
    }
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

fn draw(f: &mut Frame, app: &mut App) {
    let root = f.area();
    if root.width < 40 || root.height < 12 {
        let msg = Paragraph::new("Terminal too small (min 40x12). Resize to continue.")
            .alignment(Alignment::Center);
        f.render_widget(msg, root);
        return;
    }

    let shell = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // header
            Constraint::Length(1), // hairline
            Constraint::Min(6),    // workspace
            Constraint::Length(3), // command bar
            Constraint::Length(1), // status line
        ])
        .split(root);

    draw_header(f, app, shell[0]);
    draw_hairline(f, &app.theme, shell[1]);

    if root.width >= 90 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(22), Constraint::Length(1), Constraint::Min(40)])
            .split(shell[2]);
        draw_sidebar(f, app, cols[0]);
        draw_vdivider(f, &app.theme, cols[1]);
        draw_workspace(f, app, cols[2]);
    } else {
        draw_workspace(f, app, shell[2]);
    }

    draw_command_bar(f, app, shell[3]);
    draw_status_bar(f, app, shell[4]);

    match app.input_mode {
        InputMode::CommandPalette => draw_command_palette(f, app),
        InputMode::ExportModal => draw_export_modal(f, app),
        InputMode::ConfirmDelete => {
            if let Some(s) = app.selected_session() {
                draw_confirm_popup(
                    f,
                    &app.theme,
                    &format!("Delete '{}' (#{})? [y/N]", s.repo_name, s.id),
                );
            }
        }
        InputMode::HelpOverlay => draw_help_overlay(f, &app.theme),
        _ => {}
    }
}

fn draw_hairline(f: &mut Frame, theme: &Theme, area: Rect) {
    f.render_widget(
        Paragraph::new("─".repeat(area.width as usize)).style(theme.muted()),
        area,
    );
}

fn draw_vdivider(f: &mut Frame, theme: &Theme, area: Rect) {
    let lines: Vec<Line> = (0..area.height)
        .map(|_| Line::styled("│", theme.muted()))
        .collect();
    f.render_widget(Paragraph::new(lines), area);
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let right_text = if app.busy {
        Span::styled(
            format!("[{}] working ", SPINNER[app.tick % SPINNER.len()]),
            t.status_warn(),
        )
    } else if let Some(ref up) = app.update_badge {
        Span::styled(format!("[{up}] "), t.status_ok())
    } else {
        Span::styled("ready ", t.muted())
    };

    let left = Line::from(vec![
        Span::styled(" CodeAtlas", t.heading()),
        Span::styled(format!(" v{}", env!("CARGO_PKG_VERSION")), t.muted()),
        Span::styled("  /  ", t.muted()),
        Span::styled(app.tab.label(), t.accent_bold()),
        Span::styled("  /  ", t.muted()),
        Span::styled(truncate(app.active_session_name(), 28), t.primary()),
    ]);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(24), Constraint::Length(18)])
        .split(area);
    f.render_widget(Paragraph::new(left), cols[0]);
    f.render_widget(
        Paragraph::new(Line::from(right_text)).alignment(Alignment::Right),
        cols[1],
    );
}

fn draw_sidebar(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(""));
    lines.push(Line::styled("  VIEWS", t.muted()));
    lines.push(Line::from(""));

    for tab in ActiveTab::ALL {
        let active = tab == app.tab;
        let marker = if active {
            Span::styled("▸ ", t.accent_bold())
        } else {
            Span::raw("  ")
        };
        let label = format!("{}  {}", tab.key_hint(), tab.label());
        lines.push(Line::from(vec![
            marker,
            Span::styled(label, if active { t.heading() } else { t.muted() }),
        ]));
    }

    lines.push(Line::from(""));
    lines.push(Line::styled(format!("  REPOS ({})", app.sessions.len()), t.muted()));
    lines.push(Line::from(""));

    if app.sessions.is_empty() {
        lines.push(Line::styled("  (empty)", t.muted()));
    } else {
        for s in app.sessions.iter().take(12) {
            let active = Some(s.id) == app.active_session_id;
            let dot = if active { "● " } else { "○ " };
            let name = truncate(&s.repo_name, 16);
            lines.push(Line::from(vec![
                Span::raw("  "),
                Span::styled(dot, if active { t.accent() } else { t.muted() }),
                Span::styled(name, if active { t.heading() } else { t.primary() }),
            ]));
        }
    }

    f.render_widget(Paragraph::new(lines), area);
}

fn draw_workspace(f: &mut Frame, app: &mut App, area: Rect) {
    let padded = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(2), Constraint::Min(10), Constraint::Length(2)])
        .split(area)[1];

    match app.tab {
        ActiveTab::Home => draw_home(f, app, padded),
        ActiveTab::Repos => draw_repos(f, app, padded),
        ActiveTab::Search => draw_search(f, app, padded),
        ActiveTab::Summary => draw_summary(f, app, padded),
        ActiveTab::Audit => draw_audit(f, app, padded),
    }
}

fn draw_home(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(10), Constraint::Min(1)])
        .split(area);

    let db_info = app
        .health
        .as_ref()
        .map(|h| format!("{} repos · {:.1} KB SQLite · {:.1} GB free", h.session_count, h.db_size_kb, h.disk_free_gb))
        .unwrap_or_else(|| "SQLite ready".into());

    let lines = vec![
        Line::styled("CodeAtlas", t.heading()),
        Line::styled("Local code graph, secret redaction, and 0-token symbol search", t.muted()),
        Line::from(""),
        Line::styled(db_info, t.muted()),
        Line::from(""),
        Line::from(vec![
            Span::styled("/analyze .", t.accent_bold()),
            Span::styled("  index folder    ", t.muted()),
            Span::styled("/search", t.accent_bold()),
            Span::styled("  find symbols", t.muted()),
        ]),
        Line::from(vec![
            Span::styled("/audit", t.accent_bold()),
            Span::styled("      blast radius    ", t.muted()),
            Span::styled("/export", t.accent_bold()),
            Span::styled("  agent specs", t.muted()),
        ]),
        Line::from(""),
        Line::styled("Press i to type, / for commands, or Ctrl+K for palette.", t.muted()),
    ];

    f.render_widget(Paragraph::new(lines).alignment(Alignment::Center), vert[1]);
}

fn draw_repos(f: &mut Frame, app: &mut App, area: Rect) {
    let t = &app.theme;
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(4)])
        .split(area);

    f.render_widget(
        Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled("Indexed Repositories", t.heading()),
                Span::styled("   Enter open · a analyze · d delete · e export", t.muted()),
            ]),
        ]),
        layout[0],
    );

    if app.sessions.is_empty() {
        f.render_widget(
            Paragraph::new("No repositories indexed yet.\n\nPress 'a' or run /analyze . to index this folder.")
                .style(t.muted()),
            layout[1],
        );
        return;
    }

    let header = Row::new(vec![
        Cell::from("ID"),
        Cell::from("REPOSITORY"),
        Cell::from("LANGUAGE"),
        Cell::from(Line::from("FILES").alignment(Alignment::Right)),
        Cell::from(Line::from("SECRETS").alignment(Alignment::Right)),
        Cell::from("LICENSE"),
    ])
    .style(t.muted())
    .bottom_margin(1);

    let rows: Vec<Row> = app
        .sessions
        .iter()
        .map(|s| {
            let sec_style = if s.secret_warnings > 0 {
                t.status_warn()
            } else {
                t.muted()
            };
            Row::new(vec![
                Cell::from(format!("#{}", s.id)).style(t.muted()),
                Cell::from(truncate(&s.repo_name, 34)),
                Cell::from(truncate(&s.language, 12)).style(t.muted()),
                Cell::from(Line::from(s.file_count.to_string()).alignment(Alignment::Right)),
                Cell::from(Line::from(s.secret_warnings.to_string()).alignment(Alignment::Right))
                    .style(sec_style),
                Cell::from(truncate(&s.source_license, 18)).style(t.muted()),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(6),
            Constraint::Percentage(38),
            Constraint::Length(14),
            Constraint::Length(7),
            Constraint::Length(9),
            Constraint::Percentage(22),
        ],
    )
    .header(header)
    .row_highlight_style(t.selected())
    .highlight_symbol("▸ ");

    f.render_stateful_widget(table, layout[1], &mut app.repo_table_state);
}

fn draw_search(f: &mut Frame, app: &mut App, area: Rect) {
    let t = &app.theme;
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(5)])
        .split(area);

    let subtitle = if app.search_query.is_empty() {
        "press i to search symbols".to_string()
    } else {
        format!(
            "\"{}\" ({} hits · n: toggle imports)",
            app.search_query,
            app.search_hits.len()
        )
    };
    f.render_widget(
        Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled("Explorer  ", t.heading()),
                Span::styled(subtitle, t.muted()),
            ]),
        ]),
        vert[0],
    );

    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(38), Constraint::Length(1), Constraint::Percentage(62)])
        .split(vert[1]);

    if app.search_hits.is_empty() {
        f.render_widget(
            Paragraph::new("No symbols loaded.\n\nPress i and enter a symbol name.")
                .style(t.muted()),
            split[0],
        );
    } else {
        let max_name = split[0].width.saturating_sub(14) as usize;
        let items: Vec<ListItem> = app
            .search_hits
            .iter()
            .map(|sym| {
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{:<8}", truncate(&sym.kind, 7)), t.muted()),
                    Span::styled(truncate(&sym.name, max_name), t.primary()),
                ]))
            })
            .collect();
        let list = List::new(items)
            .highlight_style(t.selected())
            .highlight_symbol("▸ ");
        f.render_stateful_widget(list, split[0], &mut app.search_list_state);
    }

    draw_vdivider(f, t, split[1]);

    if app.show_neighbors {
        let mut lines = vec![
            Line::styled("Import Neighbors (n: code slice)", t.heading()),
            Line::from(""),
        ];
        if let Some((ref outgoing, ref incoming)) = app.current_neighbors {
            lines.push(Line::styled(format!("Outgoing ({})", outgoing.len()), t.muted()));
            for e in outgoing {
                lines.push(Line::from(format!("  -> {}", e.to_module)));
            }
            lines.push(Line::from(""));
            lines.push(Line::styled(format!("Incoming ({})", incoming.len()), t.muted()));
            for e in incoming {
                lines.push(Line::from(format!("  <- {}", e.from_file)));
            }
        } else {
            lines.push(Line::styled("Select a symbol to view import edges.", t.muted()));
        }
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), split[2]);
    } else {
        let mut lines = Vec::new();
        if let Some(ref slice) = app.current_slice {
            lines.push(Line::from(vec![
                Span::styled(format!(" {}", slice.file_path), t.heading()),
                Span::styled(
                    format!("  lines {}-{} of {}", slice.start_line, slice.end_line, slice.total_lines),
                    t.muted(),
                ),
            ]));
            lines.push(Line::styled("─".repeat(split[2].width.saturating_sub(1) as usize), t.muted()));
            for ln in &slice.lines {
                let hl = ln.line_number == slice.highlight_line;
                let style = if hl { t.selected() } else { t.primary() };
                lines.push(Line::styled(format!(" {:>4} | {}", ln.line_number, ln.text), style));
            }
        } else {
            lines.push(Line::styled("Redacted code preview appears here.", t.muted()));
        }
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), split[2]);
    }
}

fn draw_summary(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let Some(ref sum) = app.summary else {
        f.render_widget(
            Paragraph::new("No active repository. Run /analyze . first.").style(t.muted()),
            area,
        );
        return;
    };

    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(4), Constraint::Length(1), Constraint::Min(4)])
        .split(area);

    let secrets = app.active_session().map(|s| s.secret_warnings).unwrap_or(0);
    let metrics = vec![
        Line::from(""),
        Line::styled(format!("Graph Summary — {}", app.active_session_name()), t.heading()),
        Line::from(vec![
            Span::styled("Files ", t.muted()),
            Span::styled(format!("{:<8}", sum.file_count), t.heading()),
            Span::styled("Symbols ", t.muted()),
            Span::styled(format!("{:<8}", sum.symbol_count), t.heading()),
            Span::styled("Edges ", t.muted()),
            Span::styled(format!("{:<8}", sum.edge_count), t.heading()),
            Span::styled("Secrets ", t.muted()),
            Span::styled(secrets.to_string(), if secrets > 0 { t.status_warn() } else { t.heading() }),
        ]),
    ];
    f.render_widget(Paragraph::new(metrics), vert[0]);
    draw_hairline(f, t, vert[1]);

    let rows: Vec<Row> = sum
        .top_symbols
        .iter()
        .map(|sym| {
            Row::new(vec![
                Cell::from(sym.kind.clone()).style(t.muted()),
                Cell::from(sym.name.clone()),
                Cell::from(format!("{}:{}", sym.file_path, sym.line)).style(t.muted()),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [Constraint::Length(12), Constraint::Percentage(36), Constraint::Percentage(52)],
    )
    .header(Row::new(vec!["KIND", "SYMBOL", "LOCATION"]).style(t.muted()));
    f.render_widget(table, vert[2]);
}

fn draw_audit(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let Some(ref rep) = app.audit else {
        let text = if app.busy {
            "Computing offline blast-radius & SPDX license risk..."
        } else {
            "No audit report yet. Press r or run /audit."
        };
        f.render_widget(Paragraph::new(text).style(t.muted()), area);
        return;
    };

    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(5), Constraint::Min(4)])
        .split(area);

    let (risk_label, risk_style) = match rep.license_risk.to_lowercase().as_str() {
        "high" => ("[HIGH]", t.status_err()),
        "medium" => ("[MEDIUM]", t.status_warn()),
        _ => ("[LOW]", t.status_ok()),
    };
    let head = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(format!("{} ", rep.repo_name), t.heading()),
            Span::styled(format!("({}) ", rep.diff_source), t.muted()),
            Span::styled(format!("{} {risk_label}", rep.license_spdx), risk_style),
        ]),
        Line::styled(rep.license_note.clone(), t.muted()),
        Line::styled(
            format!(
                "{} changed · {} impacted · {} diff secrets",
                rep.changed_files.len(),
                rep.impacted_modules.len(),
                rep.secret_warnings_in_diff
            ),
            t.muted(),
        ),
    ];
    f.render_widget(Paragraph::new(head), vert[0]);

    let items: Vec<ListItem> = if rep.impacted_modules.is_empty() {
        vec![ListItem::new(Line::styled("[OK] No downstream impacted modules.", t.status_ok()))]
    } else {
        rep.impacted_modules
            .iter()
            .map(|m| {
                ListItem::new(Line::from(vec![
                    Span::styled("  - ", t.muted()),
                    Span::styled(m.file.clone(), t.primary()),
                    Span::styled(format!("  {}", m.reason), t.muted()),
                ]))
            })
            .collect()
    };
    f.render_widget(List::new(items), vert[1]);
}

fn draw_command_bar(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let focused = app.input_mode == InputMode::CommandBar;
    let text = if focused {
        Line::from(vec![
            Span::styled(" > ", t.accent_bold()),
            Span::raw(app.command_input.clone()),
            Span::styled("_", t.accent_bold()),
        ])
    } else {
        Line::styled(" > Search symbols, paste path/URL, or press / for commands", t.muted())
    };
    let bar = Paragraph::new(text).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(if focused { t.border_focused() } else { t.border() }),
    );
    f.render_widget(bar, area);
}

fn draw_status_bar(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    let (prefix, style) = match app.status_kind {
        NoticeKind::Ok => ("[OK] ", t.status_ok()),
        NoticeKind::Warn => ("[WARN] ", t.status_warn()),
        NoticeKind::Err => ("[ERR] ", t.status_err()),
        NoticeKind::Info => ("", t.muted()),
    };

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(28), Constraint::Length(36)])
        .split(area);

    let left = Line::from(vec![
        Span::styled(format!(" {} ", app.input_mode.badge()), t.heading()),
        Span::styled(" | ", t.muted()),
        Span::styled(format!("{prefix}{}", app.status_msg), style),
    ]);
    f.render_widget(Paragraph::new(left), cols[0]);
    f.render_widget(
        Paragraph::new(Line::styled(
            "Tab view · Ctrl+K menu · ? help · q quit ",
            t.muted(),
        ))
        .alignment(Alignment::Right),
        cols[1],
    );
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let width = area.width.saturating_mul(percent_x) / 100;
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    Rect::new(x, y, width.min(area.width), height.min(area.height))
}

fn draw_command_palette(f: &mut Frame, app: &App) {
    let t = &app.theme;
    let popup = centered_rect(58, (SLASH_COMMANDS.len() as u16) + 2, f.area());
    f.render_widget(Clear, popup);
    let items: Vec<ListItem> = SLASH_COMMANDS
        .iter()
        .enumerate()
        .map(|(i, (cmd, desc))| {
            let style = if i == app.palette_idx {
                t.selected()
            } else {
                t.primary()
            };
            ListItem::new(Line::styled(format!("  {cmd:<22} {desc}"), style))
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(t.border_focused())
            .title(" Commands (Enter run · Esc close) "),
    );
    f.render_widget(list, popup);
}

fn draw_export_modal(f: &mut Frame, app: &App) {
    let t = &app.theme;
    let popup = centered_rect(60, 7, f.area());
    f.render_widget(Clear, popup);
    let items: Vec<ListItem> = EXPORT_FORMATS
        .iter()
        .enumerate()
        .map(|(i, (code, desc))| {
            let style = if i == app.export_idx {
                t.selected()
            } else {
                t.primary()
            };
            ListItem::new(Line::styled(format!("  {code:<12} {desc}"), style))
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(t.border_focused())
            .title(" Export (Enter export · Esc close) "),
    );
    f.render_widget(list, popup);
}

fn draw_confirm_popup(f: &mut Frame, theme: &Theme, prompt: &str) {
    let popup = centered_rect(52, 5, f.area());
    f.render_widget(Clear, popup);
    let p = Paragraph::new(Line::from(format!("  {prompt}"))).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.status_err())
            .title(" Confirm Delete "),
    );
    f.render_widget(p, popup);
}

fn draw_help_overlay(f: &mut Frame, theme: &Theme) {
    let popup = centered_rect(54, 12, f.area());
    f.render_widget(Clear, popup);
    let lines = vec![
        Line::from("  1-5 / Tab       Switch views"),
        Line::from("  i / s           Focus command & search bar"),
        Line::from("  /               Open slash command"),
        Line::from("  Ctrl+K          Command palette"),
        Line::from("  j / k / arrows  Navigate lists"),
        Line::from("  n               Toggle imports in Explorer"),
        Line::from("  a               Quick /analyze ."),
        Line::from("  e               Export with Redaction Certificate"),
        Line::from("  u / r           Check update / Refresh"),
        Line::from("  q / Ctrl+C      Quit"),
    ];
    let p = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border_focused())
            .title(" Shortcuts (Esc close) "),
    );
    f.render_widget(p, popup);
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
            if let Event::Key(key) = event::read().map_err(|e| e.to_string())? {
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key.code, key.modifiers);
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{truncate, ActiveTab};

    #[test]
    fn tab_navigation_wraps_cleanly() {
        assert_eq!(ActiveTab::Home.next(), ActiveTab::Repos);
        assert_eq!(ActiveTab::Audit.next(), ActiveTab::Home);
        assert_eq!(ActiveTab::Home.prev(), ActiveTab::Audit);
        assert_eq!(ActiveTab::Repos.prev(), ActiveTab::Home);
    }

    #[test]
    fn truncate_adds_ellipsis_cleanly() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("abcdefghijkl", 6), "abcde…");
    }
}
