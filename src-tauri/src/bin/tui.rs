use codeatlas_lib::{
    analyzer, code_graph, config,
    database::{self, HealthStats, SessionRecord},
    diff_audit::{self, BlastRadiusReport},
    export, updater,
};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Wrap},
    Frame, Terminal,
};
use std::io::{self, Stdout};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

// Modern OpenCode / Antigravity inspired palette (true-color dark surfaces)
const BG_CANVAS: Color = Color::Rgb(11, 13, 18);
const BG_SIDEBAR: Color = Color::Rgb(15, 19, 26);
const BG_ELEVATED: Color = Color::Rgb(21, 26, 36);
const BG_HIGHLIGHT: Color = Color::Rgb(30, 41, 59);
const FG_PRIMARY: Color = Color::Rgb(235, 240, 248);
const FG_SECONDARY: Color = Color::Rgb(148, 163, 184);
const FG_MUTED: Color = Color::Rgb(90, 102, 122);
const ACCENT: Color = Color::Rgb(96, 165, 250);      // crisp sky blue
const ACCENT_SOFT: Color = Color::Rgb(56, 189, 248);
const OK_COLOR: Color = Color::Rgb(52, 211, 153);     // emerald
const WARN_COLOR: Color = Color::Rgb(251, 191, 36);   // amber
const ERR_COLOR: Color = Color::Rgb(248, 113, 113);   // rose
const BORDER_SUBTLE: Color = Color::Rgb(38, 46, 62);

const EXPORT_FORMATS: [(&str, &str); 5] = [
    ("agents_md", "AGENTS.md     universal AI agent instructions"),
    ("cursorrules", ".cursorrules  Cursor IDE project rules"),
    ("claude_md", "CLAUDE.md     Claude Code context guide"),
    ("markdown", "Markdown      full architecture digest"),
    ("pdf", "PDF           offline printable report"),
];

const SLASH_COMMANDS: [(&str, &str); 9] = [
    ("/analyze <path|url>", "Index a local folder or GitHub repository"),
    ("/search <query>", "0-token FTS5 symbol search"),
    ("/summary", "Show file, symbol & edge counts"),
    ("/audit", "Offline git blast-radius & license risk"),
    ("/export", "Export with Local Redaction Certificate"),
    ("/repos", "Switch or manage indexed repositories"),
    ("/update", "Check GitHub Releases for updates"),
    ("/help", "Show keyboard shortcuts"),
    ("/quit", "Exit CodeAtlas"),
];

const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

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

enum WorkerMsg {
    AnalyzeDone(Result<String, String>),
    AuditDone(Result<BlastRadiusReport, String>),
    UpdateDone(Result<String, String>),
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Terminal<ratatui::backend::CrosstermBackend<Stdout>>> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        let backend = ratatui::backend::CrosstermBackend::new(stdout);
        Terminal::new(backend)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

struct App {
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
    status_tone: Color,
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
            status_msg: String::from("Ready · Press / or Ctrl+K for commands"),
            status_tone: FG_SECONDARY,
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

    fn set_status(&mut self, msg: impl Into<String>, tone: Color) {
        self.status_msg = msg.into();
        self.status_tone = tone;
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
            Err(e) => self.set_status(format!("DB error: {e}"), ERR_COLOR),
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
            .unwrap_or("No repo")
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
            self.set_status("No repository indexed yet. Run /analyze .", WARN_COLOR);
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
                    self.set_status(format!("{count} symbol(s) for '{q}' · 0 tokens"), OK_COLOR);
                } else {
                    self.search_list_state.select(None);
                    self.current_slice = None;
                    self.current_neighbors = None;
                    self.set_status(format!("No matches for '{q}'"), WARN_COLOR);
                }
            }
            Err(e) => self.set_status(format!("Search error: {e}"), ERR_COLOR),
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
                        self.set_status("Type a symbol query in the command bar.", FG_SECONDARY);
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
                        self.set_status("Index a repository first with /analyze .", WARN_COLOR);
                    }
                }
                "update" => self.spawn_update_check(),
                "help" | "?" => self.input_mode = InputMode::HelpOverlay,
                "quit" | "exit" | "q" => self.should_quit = true,
                other => self.set_status(format!("Unknown command '/{other}'. Try Ctrl+K."), WARN_COLOR),
            }
        } else if Path::new(trimmed).is_dir() || trimmed.contains("github.com/") {
            self.spawn_analyze(trimmed.to_string());
        } else {
            self.run_search(trimmed.to_string());
        }
    }

    fn spawn_analyze(&mut self, target: String) {
        if self.busy {
            self.set_status("Task already running…", WARN_COLOR);
            return;
        }
        self.busy = true;
        self.set_status(format!("Indexing '{target}'…"), ACCENT);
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
                    "Indexed {} (#{session_id}) · {} files · {syms} symbols · {edges} edges",
                    summary.repo_name, summary.file_count
                ))
            })();
            let _ = tx.send(WorkerMsg::AnalyzeDone(res));
        });
    }

    fn spawn_audit(&mut self) {
        let Some(session_id) = self.active_session_id else {
            self.set_status("Select a repository first.", WARN_COLOR);
            return;
        };
        if self.busy {
            self.set_status("Task already running…", WARN_COLOR);
            return;
        }
        self.busy = true;
        self.set_status("Auditing git blast radius & license risk…", ACCENT);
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
                            self.set_status(msg, OK_COLOR);
                            self.reload_sessions();
                            self.tab = ActiveTab::Summary;
                        }
                        Err(e) => self.set_status(format!("Analyze failed: {e}"), ERR_COLOR),
                    }
                }
                WorkerMsg::AuditDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(report) => {
                            let tone = if report.secret_warnings_in_diff > 0 {
                                ERR_COLOR
                            } else {
                                OK_COLOR
                            };
                            self.set_status(
                                format!(
                                    "Audit done · {} changed · {} impacted · {} diff secrets",
                                    report.changed_files.len(),
                                    report.impacted_modules.len(),
                                    report.secret_warnings_in_diff
                                ),
                                tone,
                            );
                            self.audit = Some(report);
                        }
                        Err(e) => self.set_status(format!("Audit failed: {e}"), ERR_COLOR),
                    }
                }
                WorkerMsg::UpdateDone(res) => match res {
                    Ok(tag) if tag.starts_with("UPDATE:") => {
                        let ver = tag.trim_start_matches("UPDATE:");
                        self.update_badge = Some(format!("↑ {ver}"));
                        self.set_status(
                            format!("Release {ver} available · run `codeatlas update --install`"),
                            OK_COLOR,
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
                    self.set_status("No active repository to export.", WARN_COLOR);
                }
            }
            KeyCode::Char('u') => {
                self.set_status("Checking GitHub Releases…", ACCENT);
                self.spawn_update_check();
            }
            KeyCode::Char('r') => {
                if self.tab == ActiveTab::Audit {
                    self.spawn_audit();
                } else {
                    self.reload_sessions();
                    self.set_status("Refreshed local SQLite index", OK_COLOR);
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
                    self.set_status(
                        format!("Opened {} (#{}) · press 'i' to search", s.repo_name, s.id),
                        OK_COLOR,
                    );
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
                            format!("Exported {} → {}", res.format, res.path),
                            OK_COLOR,
                        ),
                        Err(e) => self.set_status(format!("Export failed: {e}"), ERR_COLOR),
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
                            self.set_status(format!("Deleted {}", s.repo_name), OK_COLOR);
                            self.reload_sessions();
                        }
                        Err(e) => self.set_status(format!("Delete failed: {e}"), ERR_COLOR),
                    }
                }
                self.input_mode = InputMode::Normal;
            }
            _ => {
                self.input_mode = InputMode::Normal;
                self.set_status("Delete canceled", FG_SECONDARY);
            }
        }
    }
}

fn fill_bg(f: &mut Frame, area: Rect, color: Color) {
    f.render_widget(Block::default().style(Style::default().bg(color)), area);
}

fn draw(f: &mut Frame, app: &mut App) {
    let root = f.area();
    fill_bg(f, root, BG_CANVAS);

    let shell = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // sleek top bar
            Constraint::Length(1), // hairline divider
            Constraint::Min(8),    // sidebar + open canvas
            Constraint::Length(3), // floating command bar
            Constraint::Length(1), // minimal footer
        ])
        .split(root);

    draw_topbar(f, app, shell[0]);
    draw_hairline(f, shell[1]);

    // Responsive sidebar: collapse gracefully on narrow terminals
    if root.width >= 96 {
        let body = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(24), Constraint::Length(1), Constraint::Min(40)])
            .split(shell[2]);
        draw_sidebar(f, app, body[0]);
        draw_vertical_divider(f, body[1]);
        draw_main(f, app, body[2]);
    } else {
        draw_main(f, app, shell[2]);
    }

    draw_command_bar(f, app, shell[3]);
    draw_footer(f, app, shell[4]);

    match app.input_mode {
        InputMode::CommandPalette => draw_command_palette(f, app),
        InputMode::ExportModal => draw_export_modal(f, app),
        InputMode::ConfirmDelete => {
            if let Some(s) = app.selected_session() {
                draw_confirm_popup(
                    f,
                    &format!("Delete '{}' (#{})? [y/N]", s.repo_name, s.id),
                );
            }
        }
        InputMode::HelpOverlay => draw_help_overlay(f),
        _ => {}
    }
}

fn draw_hairline(f: &mut Frame, area: Rect) {
    let line = "─".repeat(area.width as usize);
    f.render_widget(
        Paragraph::new(line).style(Style::default().fg(BORDER_SUBTLE).bg(BG_CANVAS)),
        area,
    );
}

fn draw_vertical_divider(f: &mut Frame, area: Rect) {
    let rows: Vec<Line> = (0..area.height)
        .map(|_| Line::styled("│", Style::default().fg(BORDER_SUBTLE)))
        .collect();
    f.render_widget(Paragraph::new(rows).style(Style::default().bg(BG_CANVAS)), area);
}

fn draw_topbar(f: &mut Frame, app: &App, area: Rect) {
    let spinner = SPINNER[app.tick % SPINNER.len()];
    let status_pill = if app.busy {
        Span::styled(format!(" {spinner} working "), Style::default().fg(WARN_COLOR).add_modifier(Modifier::BOLD))
    } else if let Some(ref up) = app.update_badge {
        Span::styled(format!(" {up} "), Style::default().fg(OK_COLOR).add_modifier(Modifier::BOLD))
    } else {
        Span::styled(" ● ready ", Style::default().fg(OK_COLOR))
    };

    let left = Line::from(vec![
        Span::styled(" ◆ CodeAtlas", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" v{}", env!("CARGO_PKG_VERSION")), Style::default().fg(FG_MUTED)),
        Span::styled("   ›  ", Style::default().fg(FG_MUTED)),
        Span::styled(app.tab.label(), Style::default().fg(FG_PRIMARY).add_modifier(Modifier::BOLD)),
        Span::styled("   ›  ", Style::default().fg(FG_MUTED)),
        Span::styled(app.active_session_name(), Style::default().fg(FG_SECONDARY)),
    ]);

    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(30), Constraint::Length(18)])
        .split(area);
    f.render_widget(Paragraph::new(left).style(Style::default().bg(BG_SIDEBAR)), cols[0]);
    f.render_widget(
        Paragraph::new(Line::from(status_pill))
            .alignment(Alignment::Right)
            .style(Style::default().bg(BG_SIDEBAR)),
        cols[1],
    );
}

fn draw_sidebar(f: &mut Frame, app: &App, area: Rect) {
    fill_bg(f, area, BG_SIDEBAR);
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(""));
    lines.push(Line::styled(
        "  WORKSPACE",
        Style::default().fg(FG_MUTED).add_modifier(Modifier::BOLD),
    ));
    lines.push(Line::from(""));

    for tab in ActiveTab::ALL {
        let active = tab == app.tab;
        let bar = if active {
            Span::styled("▎ ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD))
        } else {
            Span::raw("  ")
        };
        let label_style = if active {
            Style::default()
                .fg(FG_PRIMARY)
                .bg(BG_HIGHLIGHT)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(FG_SECONDARY)
        };
        lines.push(Line::from(vec![
            bar,
            Span::styled(format!("{} ", tab.key_hint()), Style::default().fg(FG_MUTED)),
            Span::styled(format!("{:<16}", tab.label()), label_style),
        ]));
    }

    lines.push(Line::from(""));
    lines.push(Line::styled(
        format!("  REPOS ({})", app.sessions.len()),
        Style::default().fg(FG_MUTED).add_modifier(Modifier::BOLD),
    ));
    lines.push(Line::from(""));

    if app.sessions.is_empty() {
        lines.push(Line::styled("  none indexed", Style::default().fg(FG_MUTED)));
    } else {
        for s in app.sessions.iter().take(12) {
            let is_active = Some(s.id) == app.active_session_id;
            let dot = if is_active {
                Span::styled("● ", Style::default().fg(ACCENT))
            } else {
                Span::styled("○ ", Style::default().fg(FG_MUTED))
            };
            let name = if s.repo_name.len() > 17 {
                format!("{}…", &s.repo_name[..16])
            } else {
                s.repo_name.clone()
            };
            let name_style = if is_active {
                Style::default().fg(FG_PRIMARY).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(FG_SECONDARY)
            };
            lines.push(Line::from(vec![Span::raw("  "), dot, Span::styled(name, name_style)]));
        }
    }

    f.render_widget(Paragraph::new(lines).style(Style::default().bg(BG_SIDEBAR)), area);
}

fn draw_main(f: &mut Frame, app: &mut App, area: Rect) {
    let inner = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(2), Constraint::Min(10), Constraint::Length(2)])
        .split(area)[1];

    match app.tab {
        ActiveTab::Home => draw_home(f, app, inner),
        ActiveTab::Repos => draw_repos(f, app, inner),
        ActiveTab::Search => draw_search(f, app, inner),
        ActiveTab::Summary => draw_summary(f, app, inner),
        ActiveTab::Audit => draw_audit(f, app, inner),
    }
}

fn draw_home(f: &mut Frame, app: &App, area: Rect) {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(12),
            Constraint::Min(1),
        ])
        .split(area);

    let repo_count = app.sessions.len();
    let db_kb = app.health.as_ref().map(|h| h.db_size_kb).unwrap_or(0.0);

    let lines = vec![
        Line::styled(
            "◆  C O D E A T L A S",
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ),
        Line::styled(
            "Local-first code graph · 0-token structural search · zero telemetry",
            Style::default().fg(FG_SECONDARY),
        ),
        Line::from(""),
        Line::styled(
            format!("{repo_count} indexed repo(s)  ·  SQLite {db_kb:.1} KB  ·  active: {}", app.active_session_name()),
            Style::default().fg(FG_MUTED),
        ),
        Line::from(""),
        Line::from(vec![
            Span::styled("  /analyze .  ", Style::default().fg(BG_CANVAS).bg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::raw("  "),
            Span::styled("  /search  ", Style::default().fg(FG_PRIMARY).bg(BG_ELEVATED)),
            Span::raw("  "),
            Span::styled("  /audit  ", Style::default().fg(FG_PRIMARY).bg(BG_ELEVATED)),
            Span::raw("  "),
            Span::styled("  /export  ", Style::default().fg(FG_PRIMARY).bg(BG_ELEVATED)),
        ]),
        Line::from(""),
        Line::styled(
            "Press i to type a symbol query or path, / for slash commands, or Ctrl+K to open the palette.",
            Style::default().fg(FG_MUTED),
        ),
    ];

    f.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false }),
        vertical[1],
    );
}

fn draw_repos(f: &mut Frame, app: &mut App, area: Rect) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(6)])
        .split(area);

    f.render_widget(
        Paragraph::new(vec![
            Line::from(""),
            Line::from(vec![
                Span::styled("Indexed Repositories", Style::default().fg(FG_PRIMARY).add_modifier(Modifier::BOLD)),
                Span::styled(
                    "   Enter open · a analyze · d delete · e export",
                    Style::default().fg(FG_MUTED),
                ),
            ]),
        ]),
        layout[0],
    );

    if app.sessions.is_empty() {
        f.render_widget(
            Paragraph::new("No repositories indexed yet.\n\nPress 'a' or run /analyze . to index your first repository.")
                .style(Style::default().fg(FG_SECONDARY)),
            layout[1],
        );
        return;
    }

    let header = Row::new(vec!["ID", "Repository", "Language", "Files", "Secrets", "License"])
        .style(Style::default().fg(FG_MUTED).add_modifier(Modifier::BOLD))
        .bottom_margin(1);

    let rows: Vec<Row> = app
        .sessions
        .iter()
        .map(|s| {
            let sec_style = if s.secret_warnings > 0 {
                Style::default().fg(WARN_COLOR)
            } else {
                Style::default().fg(OK_COLOR)
            };
            Row::new(vec![
                Cell::from(format!("#{}", s.id)).style(Style::default().fg(FG_MUTED)),
                Cell::from(s.repo_name.clone()).style(Style::default().fg(FG_PRIMARY)),
                Cell::from(s.language.clone()).style(Style::default().fg(ACCENT_SOFT)),
                Cell::from(s.file_count.to_string()).style(Style::default().fg(FG_SECONDARY)),
                Cell::from(s.secret_warnings.to_string()).style(sec_style),
                Cell::from(s.source_license.clone()).style(Style::default().fg(FG_SECONDARY)),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(6),
            Constraint::Percentage(38),
            Constraint::Length(14),
            Constraint::Length(8),
            Constraint::Length(9),
            Constraint::Percentage(22),
        ],
    )
    .header(header)
    .row_highlight_style(
        Style::default()
            .bg(BG_HIGHLIGHT)
            .fg(FG_PRIMARY)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▎ ");

    f.render_stateful_widget(table, layout[1], &mut app.repo_table_state);
}

fn draw_search(f: &mut Frame, app: &mut App, area: Rect) {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(6)])
        .split(area);

    let q_display = if app.search_query.is_empty() {
        "no active query — press 'i' to search symbols".to_string()
    } else {
        format!("query: \"{}\"  ({} hits · n: toggle neighbors)", app.search_query, app.search_hits.len())
    };
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Explorer  ", Style::default().fg(FG_PRIMARY).add_modifier(Modifier::BOLD)),
            Span::styled(q_display, Style::default().fg(FG_MUTED)),
        ])),
        vert[0],
    );

    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(38), Constraint::Length(1), Constraint::Percentage(62)])
        .split(vert[1]);

    let items: Vec<ListItem> = app
        .search_hits
        .iter()
        .map(|sym| {
            let kind_color = match sym.kind.as_str() {
                "fn" | "function" | "method" => ACCENT,
                "struct" | "class" | "interface" => OK_COLOR,
                _ => WARN_COLOR,
            };
            ListItem::new(Line::from(vec![
                Span::styled(format!("{:<7}", sym.kind), Style::default().fg(kind_color)),
                Span::styled(sym.name.clone(), Style::default().fg(FG_PRIMARY).add_modifier(Modifier::BOLD)),
                Span::styled(format!("  {}:{}", sym.file_path, sym.line), Style::default().fg(FG_MUTED)),
            ]))
        })
        .collect();

    let list = List::new(items)
        .highlight_style(Style::default().bg(BG_HIGHLIGHT).fg(FG_PRIMARY))
        .highlight_symbol("▎ ");
    f.render_stateful_widget(list, split[0], &mut app.search_list_state);
    draw_vertical_divider(f, split[1]);

    if app.show_neighbors {
        let mut lines = vec![Line::styled(
            "IMPORT NEIGHBORS  (n: back to code slice)",
            Style::default().fg(FG_MUTED).add_modifier(Modifier::BOLD),
        ), Line::from("")];
        if let Some((ref outgoing, ref incoming)) = app.current_neighbors {
            lines.push(Line::styled(
                format!("Outgoing ({})", outgoing.len()),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ));
            for e in outgoing {
                lines.push(Line::styled(format!("  → {}", e.to_module), Style::default().fg(FG_PRIMARY)));
            }
            lines.push(Line::from(""));
            lines.push(Line::styled(
                format!("Incoming ({})", incoming.len()),
                Style::default().fg(OK_COLOR).add_modifier(Modifier::BOLD),
            ));
            for e in incoming {
                lines.push(Line::styled(format!("  ← {}", e.from_file), Style::default().fg(FG_PRIMARY)));
            }
        } else {
            lines.push(Line::styled("Select a symbol to inspect imports.", Style::default().fg(FG_MUTED)));
        }
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), split[2]);
    } else {
        let mut lines = Vec::new();
        if let Some(ref slice) = app.current_slice {
            lines.push(Line::from(vec![
                Span::styled(format!(" {} ", slice.file_path), Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
                Span::styled(
                    format!("lines {}-{} of {}", slice.start_line, slice.end_line, slice.total_lines),
                    Style::default().fg(FG_MUTED),
                ),
            ]));
            lines.push(Line::styled("─".repeat(split[2].width.saturating_sub(1) as usize), Style::default().fg(BORDER_SUBTLE)));
            for ln in &slice.lines {
                let is_hl = ln.line_number == slice.highlight_line;
                let line_style = if is_hl {
                    Style::default().bg(BG_HIGHLIGHT).fg(FG_PRIMARY)
                } else {
                    Style::default().fg(FG_SECONDARY)
                };
                let gutter_style = if is_hl {
                    Style::default().bg(BG_HIGHLIGHT).fg(ACCENT).add_modifier(Modifier::BOLD)
                } else {
                    Style::default().fg(FG_MUTED)
                };
                lines.push(Line::from(vec![
                    Span::styled(format!(" {:>4} │ ", ln.line_number), gutter_style),
                    Span::styled(ln.text.clone(), line_style),
                ]));
            }
        } else {
            lines.push(Line::styled(
                "Secret-redacted code slice preview will appear here.",
                Style::default().fg(FG_MUTED),
            ));
        }
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), split[2]);
    }
}

fn draw_kpi_card(f: &mut Frame, area: Rect, label: &str, value: String, color: Color) {
    let block = Block::default().style(Style::default().bg(BG_ELEVATED));
    f.render_widget(block, area);
    let content = vec![
        Line::from(""),
        Line::styled(format!("  {label}"), Style::default().fg(FG_MUTED).add_modifier(Modifier::BOLD)),
        Line::styled(format!("  {value}"), Style::default().fg(color).add_modifier(Modifier::BOLD)),
    ];
    f.render_widget(Paragraph::new(content), area);
}

fn draw_summary(f: &mut Frame, app: &App, area: Rect) {
    let Some(ref sum) = app.summary else {
        f.render_widget(
            Paragraph::new("No active repository. Run /analyze . first.").style(Style::default().fg(FG_MUTED)),
            area,
        );
        return;
    };

    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(4), Constraint::Length(1), Constraint::Min(6)])
        .split(area);

    let kpis = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(25),
            Constraint::Length(2),
            Constraint::Percentage(25),
            Constraint::Length(2),
            Constraint::Percentage(25),
            Constraint::Length(2),
            Constraint::Percentage(25),
        ])
        .split(vert[1]);

    let secrets = app.active_session().map(|s| s.secret_warnings).unwrap_or(0);
    draw_kpi_card(f, kpis[0], "FILES", sum.file_count.to_string(), ACCENT);
    draw_kpi_card(f, kpis[2], "SYMBOLS", sum.symbol_count.to_string(), OK_COLOR);
    draw_kpi_card(f, kpis[4], "EDGES", sum.edge_count.to_string(), ACCENT_SOFT);
    draw_kpi_card(
        f,
        kpis[6],
        "SECRETS",
        secrets.to_string(),
        if secrets > 0 { WARN_COLOR } else { OK_COLOR },
    );

    let rows: Vec<Row> = sum
        .top_symbols
        .iter()
        .map(|sym| {
            Row::new(vec![
                Cell::from(sym.kind.clone()).style(Style::default().fg(ACCENT)),
                Cell::from(sym.name.clone()).style(Style::default().fg(FG_PRIMARY)),
                Cell::from(format!("{}:{}", sym.file_path, sym.line)).style(Style::default().fg(FG_MUTED)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [Constraint::Length(12), Constraint::Percentage(38), Constraint::Percentage(50)],
    )
    .header(Row::new(vec!["Kind", "Symbol", "Location"]).style(Style::default().fg(FG_MUTED)));
    f.render_widget(table, vert[3]);
}

fn draw_audit(f: &mut Frame, app: &App, area: Rect) {
    let Some(ref rep) = app.audit else {
        let text = if app.busy {
            "Computing offline git blast-radius & SPDX license risk…"
        } else {
            "No audit report yet. Press 'r' or run /audit."
        };
        f.render_widget(Paragraph::new(text).style(Style::default().fg(FG_SECONDARY)), area);
        return;
    };

    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(6), Constraint::Min(6)])
        .split(area);

    let risk_color = match rep.license_risk.to_lowercase().as_str() {
        "high" => ERR_COLOR,
        "medium" => WARN_COLOR,
        _ => OK_COLOR,
    };
    let head = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(format!("{} ", rep.repo_name), Style::default().fg(FG_PRIMARY).add_modifier(Modifier::BOLD)),
            Span::styled(format!("via {}  ", rep.diff_source), Style::default().fg(FG_MUTED)),
            Span::styled(
                format!(" {} {} ", rep.license_spdx, rep.license_risk.to_uppercase()),
                Style::default().fg(BG_CANVAS).bg(risk_color).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::styled(rep.license_note.clone(), Style::default().fg(FG_SECONDARY)),
        Line::styled(
            format!(
                "{} changed files  ·  {} impacted modules  ·  {} diff secret warnings",
                rep.changed_files.len(),
                rep.impacted_modules.len(),
                rep.secret_warnings_in_diff
            ),
            Style::default().fg(FG_MUTED),
        ),
    ];
    f.render_widget(Paragraph::new(head), vert[0]);

    let items: Vec<ListItem> = if rep.impacted_modules.is_empty() {
        vec![ListItem::new(Line::styled(
            "● No downstream impacted modules detected.",
            Style::default().fg(OK_COLOR),
        ))]
    } else {
        rep.impacted_modules
            .iter()
            .map(|m| {
                ListItem::new(Line::from(vec![
                    Span::styled("▎ ", Style::default().fg(WARN_COLOR)),
                    Span::styled(m.file.clone(), Style::default().fg(FG_PRIMARY)),
                    Span::styled(format!("  — {}", m.reason), Style::default().fg(FG_MUTED)),
                ]))
            })
            .collect()
    };
    f.render_widget(List::new(items), vert[1]);
}

fn draw_command_bar(f: &mut Frame, app: &App, area: Rect) {
    let focused = app.input_mode == InputMode::CommandBar;
    let border_color = if focused { ACCENT } else { BORDER_SUBTLE };
    let text = if focused {
        Line::from(vec![
            Span::styled(" ❯ ", Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
            Span::styled(app.command_input.clone(), Style::default().fg(FG_PRIMARY)),
            Span::styled("█", Style::default().fg(ACCENT)),
        ])
    } else {
        Line::from(vec![
            Span::styled(" ❯ ", Style::default().fg(FG_MUTED)),
            Span::styled(
                "Search symbols, paste path/URL, or press / for commands…",
                Style::default().fg(FG_MUTED),
            ),
        ])
    };
    let bar = Paragraph::new(text).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(border_color))
            .style(Style::default().bg(BG_ELEVATED)),
    );
    f.render_widget(bar, area);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(30), Constraint::Length(38)])
        .split(area);

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw(" "),
            Span::styled(app.status_msg.clone(), Style::default().fg(app.status_tone)),
        ]))
        .style(Style::default().bg(BG_SIDEBAR)),
        cols[0],
    );
    f.render_widget(
        Paragraph::new(Line::styled(
            "Tab switch · Ctrl+K palette · ? help · q quit ",
            Style::default().fg(FG_MUTED),
        ))
        .alignment(Alignment::Right)
        .style(Style::default().bg(BG_SIDEBAR)),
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
    let popup = centered_rect(58, (SLASH_COMMANDS.len() as u16) + 2, f.area());
    f.render_widget(Clear, popup);
    let items: Vec<ListItem> = SLASH_COMMANDS
        .iter()
        .enumerate()
        .map(|(i, (cmd, desc))| {
            let selected = i == app.palette_idx;
            let style = if selected {
                Style::default().bg(BG_HIGHLIGHT).fg(FG_PRIMARY).add_modifier(Modifier::BOLD)
            } else {
                Style::default().bg(BG_ELEVATED).fg(FG_SECONDARY)
            };
            ListItem::new(Line::styled(format!("  {cmd:<22} {desc}"), style))
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .style(Style::default().bg(BG_ELEVATED))
            .title(" Command Palette (Enter run · Esc close) "),
    );
    f.render_widget(list, popup);
}

fn draw_export_modal(f: &mut Frame, app: &App) {
    let popup = centered_rect(60, 9, f.area());
    f.render_widget(Clear, popup);
    let items: Vec<ListItem> = EXPORT_FORMATS
        .iter()
        .enumerate()
        .map(|(i, (code, desc))| {
            let style = if i == app.export_idx {
                Style::default().bg(ACCENT).fg(BG_CANVAS).add_modifier(Modifier::BOLD)
            } else {
                Style::default().bg(BG_ELEVATED).fg(FG_SECONDARY)
            };
            ListItem::new(Line::styled(format!("  {code:<12} {desc}"), style))
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .style(Style::default().bg(BG_ELEVATED))
            .title(" Export with Local Redaction Certificate "),
    );
    f.render_widget(list, popup);
}

fn draw_confirm_popup(f: &mut Frame, prompt: &str) {
    let popup = centered_rect(52, 5, f.area());
    f.render_widget(Clear, popup);
    let p = Paragraph::new(Line::from(format!("  {prompt}"))).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ERR_COLOR))
            .style(Style::default().bg(BG_ELEVATED))
            .title(" Confirm Delete "),
    );
    f.render_widget(p, popup);
}

fn draw_help_overlay(f: &mut Frame) {
    let popup = centered_rect(56, 13, f.area());
    f.render_widget(Clear, popup);
    let lines = vec![
        Line::styled("  1-5 / Tab       Switch workspace views", Style::default().fg(FG_PRIMARY)),
        Line::styled("  i / s           Focus command & search bar", Style::default().fg(FG_PRIMARY)),
        Line::styled("  /               Open slash command input", Style::default().fg(FG_PRIMARY)),
        Line::styled("  Ctrl+K          Open command palette", Style::default().fg(FG_PRIMARY)),
        Line::styled("  j / k / arrows  Navigate lists & repos", Style::default().fg(FG_PRIMARY)),
        Line::styled("  n               Toggle import neighbors in Explorer", Style::default().fg(FG_PRIMARY)),
        Line::styled("  a               Quick /analyze .", Style::default().fg(FG_PRIMARY)),
        Line::styled("  e               Export with Redaction Certificate", Style::default().fg(FG_PRIMARY)),
        Line::styled("  u / r           Check updates / Refresh", Style::default().fg(FG_PRIMARY)),
        Line::styled("  q / Ctrl+C      Quit CodeAtlas", Style::default().fg(FG_PRIMARY)),
    ];
    let p = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(ACCENT))
            .style(Style::default().bg(BG_ELEVATED))
            .title(" Keyboard Shortcuts (Esc to close) "),
    );
    f.render_widget(p, popup);
}

pub fn run() -> Result<(), String> {
    let mut terminal = TerminalGuard::enter().map_err(|e| format!("Failed to init terminal: {e}"))?;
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
    use super::ActiveTab;

    #[test]
    fn tab_navigation_wraps_cleanly() {
        assert_eq!(ActiveTab::Home.next(), ActiveTab::Repos);
        assert_eq!(ActiveTab::Audit.next(), ActiveTab::Home);
        assert_eq!(ActiveTab::Home.prev(), ActiveTab::Audit);
        assert_eq!(ActiveTab::Repos.prev(), ActiveTab::Home);
    }
}
