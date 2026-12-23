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
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table, TableState, Tabs, Wrap},
    Frame, Terminal,
};
use std::io::{self, Stdout};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

const EXPORT_FORMATS: [(&str, &str); 5] = [
    ("agents_md", "AGENTS.md (OpenAI / Codex / universal agent rules)"),
    ("cursorrules", ".cursorrules (Cursor IDE rules)"),
    ("claude_md", "CLAUDE.md (Claude Code project guide)"),
    ("markdown", "Markdown (Full architecture spec)"),
    ("pdf", "PDF (Offline printable report)"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTab {
    Repos,
    Search,
    Summary,
    Audit,
}

impl ActiveTab {
    const ALL: [ActiveTab; 4] = [
        ActiveTab::Repos,
        ActiveTab::Search,
        ActiveTab::Summary,
        ActiveTab::Audit,
    ];

    fn title(self) -> &'static str {
        match self {
            ActiveTab::Repos => " 1 Repos ",
            ActiveTab::Search => " 2 Search & Slice ",
            ActiveTab::Summary => " 3 Summary ",
            ActiveTab::Audit => " 4 Blast Radius ",
        }
    }

    fn index(self) -> usize {
        match self {
            ActiveTab::Repos => 0,
            ActiveTab::Search => 1,
            ActiveTab::Summary => 2,
            ActiveTab::Audit => 3,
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
    SearchInput,
    AnalyzeInput,
    ExportModal,
    ConfirmDelete,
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

    search_query: String,
    search_hits: Vec<code_graph::SymbolNode>,
    search_list_state: ListState,
    current_slice: Option<code_graph::FileSlice>,
    current_neighbors: Option<(Vec<code_graph::ImportEdge>, Vec<code_graph::ImportEdge>)>,
    show_neighbors: bool,

    summary: Option<code_graph::GraphSummary>,
    audit: Option<BlastRadiusReport>,

    analyze_input: String,
    export_idx: usize,

    status_msg: String,
    update_badge: Option<String>,
    busy: bool,
    should_quit: bool,

    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
}

impl App {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            tab: ActiveTab::Repos,
            input_mode: InputMode::Normal,
            sessions: Vec::new(),
            repo_table_state: TableState::default(),
            active_session_id: None,
            health: None,
            search_query: String::new(),
            search_hits: Vec::new(),
            search_list_state: ListState::default(),
            current_slice: None,
            current_neighbors: None,
            show_neighbors: false,
            summary: None,
            audit: None,
            analyze_input: String::from("."),
            export_idx: 0,
            status_msg: String::from("Ready. Press Tab/1-4 to switch views, ? for help hints."),
            update_badge: None,
            busy: false,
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
            Err(e) => self.status_msg = format!("DB error: {e}"),
        }
    }

    fn selected_session(&self) -> Option<&SessionRecord> {
        self.repo_table_state
            .selected()
            .and_then(|i| self.sessions.get(i))
    }

    fn active_session_name(&self) -> &str {
        self.active_session_id
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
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

    fn run_search(&mut self) {
        let Some(session_id) = self.active_session_id else {
            self.status_msg = "No indexed repository selected. Press 'a' to analyze one.".into();
            return;
        };
        let q = self.search_query.trim();
        if q.is_empty() {
            self.search_hits.clear();
            self.search_list_state.select(None);
            self.current_slice = None;
            self.current_neighbors = None;
            return;
        }
        match code_graph::search_symbols(session_id, q, 40) {
            Ok(hits) => {
                let count = hits.len();
                self.search_hits = hits;
                if count > 0 {
                    self.search_list_state.select(Some(0));
                    self.load_selected_slice();
                    self.status_msg = format!("Found {count} symbols for '{q}' (0 tokens).");
                } else {
                    self.search_list_state.select(None);
                    self.current_slice = None;
                    self.current_neighbors = None;
                    self.status_msg = format!("No symbols matched '{q}'.");
                }
            }
            Err(e) => self.status_msg = format!("Search error: {e}"),
        }
    }

    fn load_selected_slice(&mut self) {
        let (Some(session_id), Some(idx)) = (self.active_session_id, self.search_list_state.selected()) else {
            return;
        };
        let Some(sym) = self.search_hits.get(idx) else {
            return;
        };
        let file = sym.file_path.clone();
        let line = sym.line as usize;
        self.current_slice = code_graph::get_file_slice(session_id, &file, line, 14).ok();
        self.current_neighbors = code_graph::get_neighbors(session_id, &file).ok();
    }

    fn spawn_analyze(&mut self, target: String) {
        if self.busy {
            self.status_msg = "Background task already running...".into();
            return;
        }
        self.busy = true;
        self.status_msg = format!("Indexing '{target}'...");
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
                let (syms, edges) = code_graph::index_session_graph(session_id, &summary.indexed_files)?;
                Ok(format!(
                    "Indexed {} (#{session_id}) — {} files, {syms} symbols, {edges} edges",
                    summary.repo_name, summary.file_count
                ))
            })();
            let _ = tx.send(WorkerMsg::AnalyzeDone(res));
        });
    }

    fn spawn_audit(&mut self) {
        let Some(session_id) = self.active_session_id else {
            self.status_msg = "Select an indexed repository first.".into();
            return;
        };
        if self.busy {
            self.status_msg = "Background task already running...".into();
            return;
        }
        self.busy = true;
        self.status_msg = format!("Running offline blast-radius audit for session #{session_id}...");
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
                            self.status_msg = msg;
                            self.reload_sessions();
                        }
                        Err(e) => self.status_msg = format!("Analyze failed: {e}"),
                    }
                }
                WorkerMsg::AuditDone(res) => {
                    self.busy = false;
                    match res {
                        Ok(report) => {
                            self.status_msg = format!(
                                "Audit complete: {} changed files, {} impacted modules, {} diff secrets.",
                                report.changed_files.len(),
                                report.impacted_modules.len(),
                                report.secret_warnings_in_diff
                            );
                            self.audit = Some(report);
                        }
                        Err(e) => self.status_msg = format!("Audit failed: {e}"),
                    }
                }
                WorkerMsg::UpdateDone(res) => match res {
                    Ok(tag) if tag.starts_with("UPDATE:") => {
                        let ver = tag.trim_start_matches("UPDATE:");
                        self.update_badge = Some(format!("Update {ver} available"));
                        self.status_msg = format!("New release {ver} available — run `codeatlas update --install`.");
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

        match self.input_mode {
            InputMode::Normal => self.handle_normal_key(code),
            InputMode::SearchInput => self.handle_search_input(code),
            InputMode::AnalyzeInput => self.handle_analyze_input(code),
            InputMode::ExportModal => self.handle_export_modal(code),
            InputMode::ConfirmDelete => self.handle_confirm_delete(code),
        }
    }

    fn handle_normal_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Tab => self.tab = self.tab.next(),
            KeyCode::BackTab => self.tab = self.tab.prev(),
            KeyCode::Char('1') => self.tab = ActiveTab::Repos,
            KeyCode::Char('2') => self.tab = ActiveTab::Search,
            KeyCode::Char('3') => {
                self.tab = ActiveTab::Summary;
                self.refresh_active_summary();
            }
            KeyCode::Char('4') => {
                self.tab = ActiveTab::Audit;
                if self.audit.is_none() {
                    self.spawn_audit();
                }
            }
            KeyCode::Char('a') => {
                self.input_mode = InputMode::AnalyzeInput;
                self.status_msg = "Enter local folder path or GitHub URL, then press Enter (Esc to cancel).".into();
            }
            KeyCode::Char('e') => {
                if self.active_session_id.is_some() {
                    self.input_mode = InputMode::ExportModal;
                } else {
                    self.status_msg = "No active repository to export.".into();
                }
            }
            KeyCode::Char('u') => {
                self.status_msg = "Checking GitHub Releases for updates...".into();
                self.spawn_update_check();
            }
            KeyCode::Char('r') => {
                if self.tab == ActiveTab::Audit {
                    self.spawn_audit();
                } else {
                    self.reload_sessions();
                    self.status_msg = "Refreshed local SQLite index.".into();
                }
            }
            KeyCode::Char('/') => {
                self.tab = ActiveTab::Search;
                self.input_mode = InputMode::SearchInput;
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
                    self.status_msg = format!("Opened {} (#{}). Press '/' to search symbols.", s.repo_name, s.id);
                }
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

    fn handle_search_input(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => self.input_mode = InputMode::Normal,
            KeyCode::Enter => {
                self.input_mode = InputMode::Normal;
                self.run_search();
            }
            KeyCode::Backspace => {
                self.search_query.pop();
            }
            KeyCode::Char(c) => self.search_query.push(c),
            _ => {}
        }
    }

    fn handle_analyze_input(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.input_mode = InputMode::Normal;
                self.status_msg = "Analyze canceled.".into();
            }
            KeyCode::Enter => {
                let target = self.analyze_input.trim().to_string();
                self.input_mode = InputMode::Normal;
                if !target.is_empty() {
                    self.spawn_analyze(target);
                }
            }
            KeyCode::Backspace => {
                self.analyze_input.pop();
            }
            KeyCode::Char(c) => self.analyze_input.push(c),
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
                self.export_idx = (self.export_idx + EXPORT_FORMATS.len() - 1) % EXPORT_FORMATS.len();
            }
            KeyCode::Enter => {
                let format = EXPORT_FORMATS[self.export_idx].0;
                self.input_mode = InputMode::Normal;
                if let Some(id) = self.active_session_id {
                    match database::get_session(id).and_then(|opt| {
                        let s = opt.ok_or_else(|| format!("Session #{id} not found"))?;
                        export::export_session(&s, format)
                    }) {
                        Ok(res) => self.status_msg = format!("Exported {} -> {}", res.format, res.path),
                        Err(e) => self.status_msg = format!("Export failed: {e}"),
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
                            self.status_msg = format!("Deleted session #{} ({}).", s.id, s.repo_name);
                            self.reload_sessions();
                        }
                        Err(e) => self.status_msg = format!("Delete failed: {e}"),
                    }
                }
                self.input_mode = InputMode::Normal;
            }
            _ => {
                self.input_mode = InputMode::Normal;
                self.status_msg = "Delete canceled.".into();
            }
        }
    }
}

fn draw(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(f.area());

    draw_header(f, app, chunks[0]);
    match app.tab {
        ActiveTab::Repos => draw_repos(f, app, chunks[1]),
        ActiveTab::Search => draw_search(f, app, chunks[1]),
        ActiveTab::Summary => draw_summary(f, app, chunks[1]),
        ActiveTab::Audit => draw_audit(f, app, chunks[1]),
    }
    draw_footer(f, app, chunks[2]);

    match app.input_mode {
        InputMode::AnalyzeInput => draw_input_popup(
            f,
            " Analyze Repository ",
            "Path or GitHub URL (Enter to index, Esc to cancel):",
            &app.analyze_input,
        ),
        InputMode::ExportModal => draw_export_modal(f, app),
        InputMode::ConfirmDelete => {
            if let Some(s) = app.selected_session() {
                draw_confirm_popup(f, &format!("Delete '{}' (session #{})? [y/N]", s.repo_name, s.id));
            }
        }
        _ => {}
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let row = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(40), Constraint::Length(34)])
        .split(area);

    let titles: Vec<Line> = ActiveTab::ALL.iter().map(|t| Line::from(t.title())).collect();
    let tabs = Tabs::new(titles)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" CodeAtlas v{} ", env!("CARGO_PKG_VERSION"))),
        )
        .select(app.tab.index())
        .style(Style::default().fg(Color::DarkGray))
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    f.render_widget(tabs, row[0]);

    let badge = if app.busy {
        Span::styled(" WORKING ", Style::default().fg(Color::Black).bg(Color::Yellow))
    } else if let Some(ref up) = app.update_badge {
        Span::styled(format!(" {up} "), Style::default().fg(Color::Black).bg(Color::Green))
    } else {
        Span::styled(
            format!(" Repo: {} ", app.active_session_name()),
            Style::default().fg(Color::White),
        )
    };
    let info = Paragraph::new(Line::from(badge))
        .block(Block::default().borders(Borders::ALL).title(" Active "));
    f.render_widget(info, row[1]);
}

fn draw_repos(f: &mut Frame, app: &mut App, area: Rect) {
    if app.sessions.is_empty() {
        let empty = Paragraph::new(
            "No indexed repositories yet.\n\nPress 'a' to index the current folder or paste a GitHub URL.",
        )
        .block(Block::default().borders(Borders::ALL).title(" Indexed Repositories "))
        .wrap(Wrap { trim: true });
        f.render_widget(empty, area);
        return;
    }

    let header = Row::new(vec!["#", "Repository", "Language", "Files", "Secrets", "License"])
        .style(Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD));

    let rows: Vec<Row> = app
        .sessions
        .iter()
        .map(|s| {
            Row::new(vec![
                Cell::from(s.id.to_string()),
                Cell::from(s.repo_name.clone()),
                Cell::from(s.language.clone()),
                Cell::from(s.file_count.to_string()),
                Cell::from(s.secret_warnings.to_string()),
                Cell::from(s.source_license.clone()),
            ])
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(5),
            Constraint::Percentage(38),
            Constraint::Length(14),
            Constraint::Length(8),
            Constraint::Length(9),
            Constraint::Percentage(20),
        ],
    )
    .header(header)
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Indexed Repositories (Enter: Open · a: Analyze · d: Delete · e: Export) "),
    )
    .row_highlight_style(
        Style::default()
            .bg(Color::DarkGray)
            .fg(Color::White)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("> ");

    f.render_stateful_widget(table, area, &mut app.repo_table_state);
}

fn draw_search(f: &mut Frame, app: &mut App, area: Rect) {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(6)])
        .split(area);

    let border_style = if app.input_mode == InputMode::SearchInput {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default()
    };
    let search_box = Paragraph::new(app.search_query.as_str()).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(" FTS5 Symbol Search — 0 tokens ('/' to type, Enter to search, n: toggle neighbors) "),
    );
    f.render_widget(search_box, vert[0]);

    let split = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(42), Constraint::Percentage(58)])
        .split(vert[1]);

    let items: Vec<ListItem> = app
        .search_hits
        .iter()
        .map(|sym| {
            ListItem::new(Line::from(vec![
                Span::styled(format!("[{}] ", sym.kind), Style::default().fg(Color::Yellow)),
                Span::styled(sym.name.clone(), Style::default().add_modifier(Modifier::BOLD)),
                Span::raw(format!("  {}:{}", sym.file_path, sym.line)),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title(format!(" Symbols ({}) ", app.search_hits.len())),
        )
        .highlight_style(Style::default().bg(Color::DarkGray).fg(Color::White))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, split[0], &mut app.search_list_state);

    if app.show_neighbors {
        let mut lines = Vec::new();
        if let Some((ref outgoing, ref incoming)) = app.current_neighbors {
            lines.push(Line::styled(
                format!("Outgoing imports ({}):", outgoing.len()),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            ));
            for e in outgoing {
                lines.push(Line::from(format!("  -> {}", e.to_module)));
            }
            lines.push(Line::from(""));
            lines.push(Line::styled(
                format!("Incoming importers ({}):", incoming.len()),
                Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
            ));
            for e in incoming {
                lines.push(Line::from(format!("  <- {}", e.from_file)));
            }
        } else {
            lines.push(Line::from("Select a symbol to inspect import neighbors."));
        }
        let para = Paragraph::new(lines)
            .block(Block::default().borders(Borders::ALL).title(" Import Neighbors (n: code slice) "))
            .wrap(Wrap { trim: false });
        f.render_widget(para, split[1]);
    } else {
        let (title, body) = if let Some(ref slice) = app.current_slice {
            let lines: Vec<Line> = slice
                .lines
                .iter()
                .map(|ln| {
                    let is_hl = ln.line_number == slice.highlight_line;
                    let prefix = format!("{}{:>5} | ", if is_hl { ">" } else { " " }, ln.line_number);
                    let style = if is_hl {
                        Style::default().bg(Color::DarkGray).fg(Color::White)
                    } else {
                        Style::default()
                    };
                    Line::styled(format!("{prefix}{}", ln.text), style)
                })
                .collect();
            (
                format!(" {} ({}-{} of {}) ", slice.file_path, slice.start_line, slice.end_line, slice.total_lines),
                lines,
            )
        } else {
            (
                " Redacted Code Slice (n: neighbors) ".to_string(),
                vec![Line::from("Press '/' to search indexed symbols and preview redacted source.")],
            )
        };
        let slice_view = Paragraph::new(body)
            .block(Block::default().borders(Borders::ALL).title(title))
            .wrap(Wrap { trim: false });
        f.render_widget(slice_view, split[1]);
    }
}

fn draw_summary(f: &mut Frame, app: &App, area: Rect) {
    let Some(ref sum) = app.summary else {
        let empty = Paragraph::new("No active session selected.")
            .block(Block::default().borders(Borders::ALL).title(" Graph Summary "));
        f.render_widget(empty, area);
        return;
    };

    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(5), Constraint::Min(6)])
        .split(area);

    let metrics = Paragraph::new(vec![
        Line::from(format!("Session:      #{} ({})", sum.session_id, app.active_session_name())),
        Line::from(format!(
            "Files: {}   |   Symbols: {}   |   Import edges: {}",
            sum.file_count, sum.symbol_count, sum.edge_count
        )),
    ])
    .block(Block::default().borders(Borders::ALL).title(" Graph Summary "));
    f.render_widget(metrics, vert[0]);

    let rows: Vec<Row> = sum
        .top_symbols
        .iter()
        .map(|sym| {
            Row::new(vec![
                Cell::from(sym.kind.clone()),
                Cell::from(sym.name.clone()),
                Cell::from(format!("{}:{}", sym.file_path, sym.line)),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [Constraint::Length(14), Constraint::Percentage(36), Constraint::Percentage(50)],
    )
    .header(Row::new(vec!["Kind", "Symbol", "Location"]).style(Style::default().fg(Color::Cyan)))
    .block(Block::default().borders(Borders::ALL).title(" Top Symbols "));
    f.render_widget(table, vert[1]);
}

fn draw_audit(f: &mut Frame, app: &App, area: Rect) {
    let Some(ref rep) = app.audit else {
        let text = if app.busy {
            "Computing offline git blast-radius & license risk..."
        } else {
            "No audit report yet. Press 'r' to run offline blast-radius analysis."
        };
        let p = Paragraph::new(text)
            .block(Block::default().borders(Borders::ALL).title(" Blast Radius & License Risk "));
        f.render_widget(p, area);
        return;
    };

    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(6), Constraint::Min(6)])
        .split(area);

    let risk_color = match rep.license_risk.to_lowercase().as_str() {
        "high" => Color::Red,
        "medium" => Color::Yellow,
        _ => Color::Green,
    };
    let head = Paragraph::new(vec![
        Line::from(format!("Repository: {} (session #{}) · Diff: {}", rep.repo_name, rep.session_id, rep.diff_source)),
        Line::from(vec![
            Span::raw(format!("License: {} ", rep.license_spdx)),
            Span::styled(format!("[{}]", rep.license_risk), Style::default().fg(risk_color).add_modifier(Modifier::BOLD)),
            Span::raw(format!(" — {}", rep.license_note)),
        ]),
        Line::from(format!(
            "Changed files: {}  |  Impacted modules: {}  |  Diff secret warnings: {}",
            rep.changed_files.len(),
            rep.impacted_modules.len(),
            rep.secret_warnings_in_diff
        )),
    ])
    .block(Block::default().borders(Borders::ALL).title(" Blast Radius & License Risk (r: refresh) "));
    f.render_widget(head, vert[0]);

    let items: Vec<ListItem> = if rep.impacted_modules.is_empty() {
        vec![ListItem::new("No downstream impacted modules detected.")]
    } else {
        rep.impacted_modules
            .iter()
            .map(|m| ListItem::new(format!("{} — {}", m.file, m.reason)))
            .collect()
    };
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(" Impacted Modules "));
    f.render_widget(list, vert[1]);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let db_info = app
        .health
        .as_ref()
        .map(|h| format!("DB: {:.1} KB · {} repos · {:.1} GB free", h.db_size_kb, h.session_count, h.disk_free_gb))
        .unwrap_or_else(|| "DB: unavailable".into());

    let lines = vec![
        Line::from(vec![
            Span::styled(format!(" {db_info}  |  "), Style::default().fg(Color::DarkGray)),
            Span::raw(app.status_msg.clone()),
        ]),
        Line::from(Span::styled(
            " [Tab/1-4] Switch  [/] Search  [a] Analyze  [e] Export  [u] Check Update  [r] Refresh  [q] Quit ",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    f.render_widget(Paragraph::new(lines), area);
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let width = area.width.saturating_mul(percent_x) / 100;
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    Rect::new(x, y, width.min(area.width), height.min(area.height))
}

fn draw_input_popup(f: &mut Frame, title: &str, prompt: &str, value: &str) {
    let popup = centered_rect(64, 6, f.area());
    f.render_widget(Clear, popup);
    let content = vec![
        Line::from(prompt),
        Line::from(""),
        Line::styled(format!("> {value}_"), Style::default().fg(Color::Cyan)),
    ];
    let p = Paragraph::new(content).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(title),
    );
    f.render_widget(p, popup);
}

fn draw_export_modal(f: &mut Frame, app: &App) {
    let popup = centered_rect(60, 10, f.area());
    f.render_widget(Clear, popup);
    let items: Vec<ListItem> = EXPORT_FORMATS
        .iter()
        .enumerate()
        .map(|(i, (code, desc))| {
            let style = if i == app.export_idx {
                Style::default().bg(Color::Cyan).fg(Color::Black).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(Line::styled(format!(" {code:<12} — {desc} "), style))
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(" Export with Redaction Certificate (Enter: export · Esc: close) "),
    );
    f.render_widget(list, popup);
}

fn draw_confirm_popup(f: &mut Frame, prompt: &str) {
    let popup = centered_rect(54, 5, f.area());
    f.render_widget(Clear, popup);
    let p = Paragraph::new(Line::from(prompt)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Red))
            .title(" Confirm Delete "),
    );
    f.render_widget(p, popup);
}

pub fn run() -> Result<(), String> {
    let mut terminal = TerminalGuard::enter().map_err(|e| format!("Failed to init terminal: {e}"))?;
    let mut app = App::new();

    while !app.should_quit {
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
        assert_eq!(ActiveTab::Repos.next(), ActiveTab::Search);
        assert_eq!(ActiveTab::Audit.next(), ActiveTab::Repos);
        assert_eq!(ActiveTab::Repos.prev(), ActiveTab::Audit);
        assert_eq!(ActiveTab::Search.prev(), ActiveTab::Repos);
    }
}
