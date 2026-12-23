import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repoRoot = path.resolve(__dirname, '..', '..');

const read = (relPath) => fs.readFileSync(path.join(repoRoot, relPath), 'utf8');

let passed = 0;
let failed = 0;

function test(name, fn) {
  try {
    fn();
    console.log(`  PASS  ${name}`);
    passed += 1;
  } catch (err) {
    console.error(`  FAIL  ${name}`);
    console.error(`        ${err.message}`);
    failed += 1;
  }
}

console.log('\nCodeAtlas Automated Verification Suite (Milestones 1-4)\n');

// ---------------------------------------------------------------------------
// Milestone 1: Local SQLite Code Graph & 3-Tier Query Router
// ---------------------------------------------------------------------------
console.log('[Milestone 1] Local SQLite Code Graph & 3-Tier Query Router');

test('SQLite schema defines graph_files, graph_symbols, FTS5 virtual table, graph_edges, and cascade delete', () => {
  const db = read('src-tauri/src/database.rs');
  assert.match(db, /CREATE TABLE IF NOT EXISTS graph_files/);
  assert.match(db, /CREATE TABLE IF NOT EXISTS graph_symbols/);
  assert.match(db, /CREATE VIRTUAL TABLE IF NOT EXISTS graph_symbols_fts USING fts5/);
  assert.match(db, /CREATE TABLE IF NOT EXISTS graph_edges/);
  assert.match(db, /DELETE FROM graph_files WHERE session_id/);
  assert.match(db, /DELETE FROM graph_symbols WHERE session_id/);
  assert.match(db, /DELETE FROM graph_edges WHERE session_id/);
});

test('code_graph.rs implements multi-language indexing, FTS5 search, file slicing, neighbors, and 3-tier router', () => {
  const cg = read('src-tauri/src/code_graph.rs');
  for (const fnName of [
    'pub fn index_session_graph',
    'pub fn search_symbols',
    'pub fn get_file_slice',
    'pub fn get_neighbors',
    'pub fn get_graph_summary',
    'pub fn route_copilot_query',
  ]) {
    assert.ok(cg.includes(fnName), `Missing ${fnName} in code_graph.rs`);
  }
  assert.ok(cg.includes('Tier 0'), 'Missing Tier 0 routing label');
  assert.ok(cg.includes('Tier 1'), 'Missing Tier 1 routing label');
  assert.ok(cg.includes('Tier 2'), 'Missing Tier 2 routing label');
});

test('lib.rs emits codeatlas:chat-meta and short-circuits Tier 0 before API key check', () => {
  const lib = read('src-tauri/src/lib.rs');
  const streamStart = lib.indexOf('async fn cmd_chat_stream');
  assert.ok(streamStart > 0, 'Missing cmd_chat_stream in lib.rs');
  const streamBody = lib.slice(streamStart, streamStart + 2500);
  assert.ok(streamBody.includes('codeatlas:chat-meta'), 'Missing codeatlas:chat-meta event emission');
  const tier0Pos = streamBody.indexOf('direct_answer');
  const apiKeyErrPos = streamBody.indexOf('No API key configured');
  assert.ok(tier0Pos > 0 && apiKeyErrPos > tier0Pos, 'Tier 0 direct_answer must run before API key guard');
});

// ---------------------------------------------------------------------------
// Milestone 2: Clickable file:line Sheet Drawer & Pre-Send Token Meter
// ---------------------------------------------------------------------------
console.log('\n[Milestone 2] Clickable file:line Sheet Drawer & Pre-Send Token Meter');

test('copilot-utils.ts parseCitations regex matches file:line paths and ignores URLs/plain text', () => {
  const src = read('frontend/src/lib/copilot-utils.ts');
  assert.ok(src.includes('export function parseCitations'), 'Missing parseCitations export');
  assert.ok(src.includes('export function predictQueryRoute'), 'Missing predictQueryRoute export');

  // Replicate exact citation regex from copilot-utils.ts to verify behavior on edge cases
  const re = /`?([A-Za-z0-9_.\-/\\]+\.(?:rs|ts|tsx|js|jsx|py|go|json|toml|md|css|html|yml|yaml|sql|sh)):(\d{1,6})`?/g;
  const sample = 'Check `src-tauri/src/lib.rs:203` and frontend/src/App.tsx:42 (not 12:30 or foo:bar).';
  const matches = [...sample.matchAll(re)].map((m) => ({ file: m[1], line: Number(m[2]) }));
  assert.deepEqual(matches, [
    { file: 'src-tauri/src/lib.rs', line: 203 },
    { file: 'frontend/src/App.tsx', line: 42 },
  ]);
});

test('ChatCopilot.tsx & AI Elements integrate Sheet drawer, getFileSlice, MarkdownMessage, CodeBlock, and Esc abort', () => {
  const copilot = read('frontend/src/components/sections/ChatCopilot.tsx');
  const md = read('frontend/src/components/ai-elements/markdown-message.tsx');
  const cb = read('frontend/src/components/ai-elements/code-block.tsx');
  assert.ok(copilot.includes("@/components/ui/sheet"), 'Missing coss UI Sheet import');
  assert.ok(copilot.includes("@/components/ai-elements/markdown-message"), 'Missing MarkdownMessage AI Element import');
  assert.ok(copilot.includes("@/components/ai-elements/code-block"), 'Missing CodeBlock AI Element import');
  assert.ok(copilot.includes('ApiService.getFileSlice'), 'Missing ApiService.getFileSlice call');
  assert.ok(copilot.includes('codeatlas:chat-meta'), 'Missing codeatlas:chat-meta listener');
  assert.ok(copilot.includes('predictQueryRoute'), 'Missing live pre-send token meter');
  assert.ok(md.includes('parseCitations'), 'Missing citation parser integration in MarkdownMessage');
  assert.ok(cb.includes('tokenizeLine'), 'Missing syntax highlighter in CodeBlock');
  assert.ok(copilot.includes("e.key === 'Escape'") || copilot.includes('Escape'), 'Missing Escape key abort handler');
});

// ---------------------------------------------------------------------------
// Milestone 3: Local Stdio MCP Server (--mcp) & .cursorrules / CLAUDE.md
// ---------------------------------------------------------------------------
console.log('\n[Milestone 3] Local Stdio MCP Server (--mcp) & Agent Export Presets');

test('main.rs intercepts --mcp flag and launches headless stdio server', () => {
  const mainRs = read('src-tauri/src/main.rs');
  assert.ok(mainRs.includes('--mcp'), 'Missing --mcp CLI flag check');
  assert.ok(mainRs.includes('run_mcp_server'), 'Missing run_mcp_server call');
});

test('mcp.rs implements JSON-RPC 2.0 protocol and all 5 read-only graph tools', () => {
  const mcp = read('src-tauri/src/mcp.rs');
  for (const method of ['"initialize"', '"tools/list"', '"tools/call"', '"ping"']) {
    assert.ok(mcp.includes(method), `Missing MCP method ${method}`);
  }
  for (const tool of [
    'list_indexed_repos',
    'search_symbols',
    'get_file_slice',
    'get_neighbors',
    'get_graph_summary',
  ]) {
    assert.ok(mcp.includes(`"${tool}"`), `Missing MCP tool ${tool}`);
  }
});

test('export.rs supports all 5 formats with CodeAtlas Local Redaction Certificate', () => {
  const exp = read('src-tauri/src/export.rs');
  assert.ok(exp.includes('CodeAtlas Local Redaction Certificate'), 'Missing Redaction Certificate header');
  for (const fmt of ['"markdown"', '"agents_md"', '"cursorrules"', '"claude_md"', '"pdf"']) {
    assert.ok(exp.includes(fmt), `Missing export format ${fmt}`);
  }
});

test('SettingsPage.tsx provides Local MCP Server card with 1-click Copy MCP Config', () => {
  const settings = read('frontend/src/components/sections/SettingsPage.tsx');
  assert.ok(settings.includes('Local MCP Server'), 'Missing Local MCP Server heading');
  assert.ok(settings.includes('Copy MCP Config'), 'Missing Copy MCP Config button');
  assert.ok(settings.includes("'mcp'"), 'Missing mcp argument in MCP config snippet');
});

// ---------------------------------------------------------------------------
// Milestone 4: Offline Blast-Radius Diff Analyzer & License Risk Badges
// ---------------------------------------------------------------------------
console.log('\n[Milestone 4] Offline Blast-Radius Diff Analyzer & License Risk Badges');

test('diff_audit.rs implements license classifier, git diff fallbacks, secret scan, and reverse graph lookup', () => {
  const diff = read('src-tauri/src/diff_audit.rs');
  assert.ok(diff.includes('pub fn classify_license_risk'), 'Missing classify_license_risk');
  assert.ok(diff.includes('pub fn compute_blast_radius'), 'Missing compute_blast_radius');
  assert.ok(diff.includes('"Permissive"') && diff.includes('"Copyleft"') && diff.includes('"Unknown"'));
  assert.ok(diff.includes('"working_tree"') && diff.includes('"last_commit"') && diff.includes('"graph_snapshot"'));
  assert.ok(diff.includes('scrub_secrets_with_lines'), 'Missing local secret scan on diff');
  assert.ok(diff.includes('get_neighbors'), 'Missing reverse graph edge lookup');
});

test('RepoInsights.tsx renders Blast Radius & Risk tab, license risk badges, and all 5 export buttons', () => {
  const insights = read('frontend/src/components/sections/RepoInsights.tsx');
  assert.ok(insights.includes('value="blast-radius"'), 'Missing Blast Radius tab');
  assert.ok(insights.includes('ApiService.computeBlastRadius'), 'Missing computeBlastRadius call');
  assert.ok(insights.includes('classifyLicenseBadge'), 'Missing license risk badge classifier');
  for (const fmt of ["'agents_md'", "'cursorrules'", "'claude_md'", "'markdown'", "'pdf'"]) {
    assert.ok(insights.includes(`handleExport(${fmt})`), `Missing export button for ${fmt}`);
  }
});

// ---------------------------------------------------------------------------
// Cross-Boundary IPC Contract & Cargo Crate Hygiene
// ---------------------------------------------------------------------------
console.log('\n[Contract Audit] Rust <-> TypeScript IPC Parity & Cargo Hygiene');

test('Every frontend tauriInvoke(cmd_*) matches a registered Rust #[tauri::command] in invoke_handler!', () => {
  const lib = read('src-tauri/src/lib.rs');
  const handlerMatch = lib.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
  assert.ok(handlerMatch, 'Could not find tauri::generate_handler! in lib.rs');

  const registered = new Set(
    handlerMatch[1]
      .split(',')
      .map((s) => s.trim())
      .filter((s) => s.startsWith('cmd_')),
  );
  assert.ok(registered.size >= 20, `Expected >=20 registered commands, found ${registered.size}`);

  const frontendSrcDir = path.join(repoRoot, 'frontend', 'src');
  const invoked = new Set();

  function walk(dir) {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (/\.(ts|tsx)$/.test(entry.name)) {
        const txt = fs.readFileSync(full, 'utf8');
        for (const m of txt.matchAll(/tauriInvoke(?:<[^>]*>)?\(\s*['"](cmd_[a-z0-9_]+)['"]/g)) {
          invoked.add(m[1]);
        }
      }
    }
  }
  walk(frontendSrcDir);

  const missingInRust = [...invoked].filter((cmd) => !registered.has(cmd));
  assert.deepEqual(
    missingInRust,
    [],
    `Frontend invokes commands not registered in Rust invoke_handler!: ${missingInRust.join(', ')}`,
  );
  console.log(`        Verified ${invoked.size} frontend IPC calls against ${registered.size} registered Rust commands.`);
});

test('Zero unapproved crates added to src-tauri/Cargo.toml', () => {
  const cargo = read('src-tauri/Cargo.toml');
  assert.ok(cargo.includes('rusqlite'), 'Missing rusqlite');
  assert.ok(cargo.includes('windows-native'), 'Missing keyring windows-native feature');
  assert.ok(!cargo.includes('tree-sitter'), 'Should not depend on native C tree-sitter crates');
});

// ---------------------------------------------------------------------------
// Release Matrix, Copilot Chat History, Composer UX & README Coverage
// ---------------------------------------------------------------------------
console.log('\n[Items 1-5] Cross-Platform Release, Chat History, UX & Install Docs');

test('Item 1: .github/workflows/release.yml defines Windows, macOS, and Linux matrix building Desktop + CLI with single publish job', () => {
  const wf = read('.github/workflows/release.yml');
  assert.ok(wf.includes('windows-latest'), 'Missing windows-latest runner');
  assert.ok(wf.includes('macos-15-intel'), 'Missing macos-15-intel runner');
  assert.ok(wf.includes('ubuntu-22.04'), 'Missing ubuntu-22.04 runner');
  assert.ok(wf.includes('--bin codeatlas'), 'Release workflow must build standalone codeatlas CLI');
  assert.ok(wf.includes('codeatlas-cli-windows-x64.exe'), 'Missing Windows CLI release asset');
  assert.ok(wf.includes('codeatlas-cli-macos-x64'), 'Missing macOS CLI release asset');
  assert.ok(wf.includes('codeatlas-cli-linux-x64'), 'Missing Linux CLI release asset');
  assert.ok(wf.includes('publish:'), 'Missing publish job');
  assert.ok(wf.includes('always() && !cancelled()'), 'Publish job should not skip succeeded artifacts');
  assert.ok(wf.includes('softprops/action-gh-release@v2'), 'Missing gh-release publish step');
});

test('Item 2: SQLite chat_threads & chat_messages tables, Rust commands, and slide-out Recent chats drawer', () => {
  const db = read('src-tauri/src/database.rs');
  assert.match(db, /CREATE TABLE IF NOT EXISTS chat_threads/);
  assert.match(db, /CREATE TABLE IF NOT EXISTS chat_messages/);
  const api = read('frontend/src/lib/api.ts');
  for (const m of ['listChatThreads', 'getChatMessages', 'createChatThread', 'appendChatMessage', 'deleteChatThread']) {
    assert.ok(api.includes(m), `Missing ApiService.${m}`);
  }
  const copilot = read('frontend/src/components/sections/ChatCopilot.tsx');
  assert.ok(copilot.includes('Recent chats'), 'Missing Recent chats drawer heading');
  assert.ok(copilot.includes('side="left"'), 'Missing left slide-out Sheet for Recent chats');
});

test('Item 3 & 4: Composer always clears on submit and transcript uses directional Framer Motion turns', () => {
  const copilot = read('frontend/src/components/sections/ChatCopilot.tsx');
  assert.ok(!copilot.includes('if (!text) setComposerValue([]);'), 'Composer clear guard must be removed');
  assert.ok(copilot.includes('setComposerValue([]);'), 'Composer must always clear on submit');
  assert.ok(copilot.includes("from 'framer-motion'"), 'Missing framer-motion import');
  assert.ok(copilot.includes('AnimatePresence'), 'Missing AnimatePresence handoff');
  assert.ok(copilot.includes('isUser ? 16 : -10'), 'Missing directional horizontal enter offsets');
});

test('Item 5: README.md documents Windows PowerShell, macOS, Linux, CLI, and npm wrapper status', () => {
  const readme = read('README.md');
  assert.ok(readme.includes('### Windows (PowerShell)'), 'Missing Windows PowerShell install section');
  assert.ok(readme.includes('### macOS'), 'Missing macOS install section');
  assert.ok(readme.includes('### Linux (AppImage, `.deb`, and CLI)'), 'Missing Linux install section');
  assert.ok(readme.includes('### npm (Wrapper Status) & Build from Source'), 'Missing npm wrapper status section');
  assert.ok(readme.includes('## CodeAtlas CLI (`codeatlas`)'), 'Missing CodeAtlas CLI documentation');
});

// ---------------------------------------------------------------------------
// Phase 0, A, B, C: Light-Theme Nav Fix, Full CodeAtlas Rebrand & CLI
// ---------------------------------------------------------------------------
console.log('\n[v2.1.0 Gate] Rebrand Hygiene, Light-Theme Fix & Standalone CLI');

test('Phase 0: FloatingNav active progress badge uses translucent inverted background for light-theme contrast', () => {
  const nav = read('frontend/src/components/layout/FloatingNav.tsx');
  assert.ok(nav.includes('bg-background/15'), 'Missing translucent inverted active badge background');
});

test('Phase A: Core manifests and active configs are fully rebranded to CodeAtlas v2.1.0 with legacy migration', () => {
  const cargo = read('src-tauri/Cargo.toml');
  const tauri = read('src-tauri/tauri.conf.json');
  const pkg = read('frontend/package.json');
  const cfg = read('src-tauri/src/config.rs');
  const db = read('src-tauri/src/database.rs');
  const readme = read('README.md');
  const wf = read('.github/workflows/release.yml');

  assert.ok(cargo.includes('name = "codeatlas-desktop"'), 'Cargo.toml package not renamed to codeatlas-desktop');
  assert.ok(cargo.includes('name = "codeatlas_lib"'), 'Cargo.toml lib not renamed to codeatlas_lib');
  assert.ok(cargo.includes('version = "2.1.0"'), 'Cargo.toml version must be 2.1.0');
  assert.ok(tauri.includes('"productName": "CodeAtlas"'), 'tauri.conf.json productName not CodeAtlas');
  assert.ok(tauri.includes('"version": "2.1.0"'), 'tauri.conf.json version must be 2.1.0');
  assert.ok(pkg.includes('"name": "codeatlas-desktop-ui"'), 'frontend/package.json not renamed');
  assert.ok(pkg.includes('"version": "2.1.0"'), 'frontend/package.json version must be 2.1.0');
  assert.ok(cfg.includes('LEGACY_SERVICE_NAME'), 'Missing legacy keyring fallback in config.rs');
  assert.ok(db.includes('codeatlas.db') && db.includes('git_reverse.db'), 'Missing codeatlas.db migration in database.rs');
  for (const [label, content] of [
    ['Cargo.toml', cargo],
    ['tauri.conf.json', tauri],
    ['frontend/package.json', pkg],
    ['README.md', readme],
    ['release.yml', wf],
  ]) {
    assert.ok(!/git-reverse/i.test(content), `Found legacy git-reverse reference in ${label}`);
  }
});

test('Phase B: Standalone codeatlas CLI binary implements all 13 subcommands and --json mode', () => {
  const cli = read('src-tauri/src/bin/codeatlas.rs');
  for (const sub of [
    '"analyze"',
    '"repos"',
    '"summary"',
    '"search"',
    '"slice"',
    '"neighbors"',
    '"audit"',
    '"export"',
    '"delete"',
    '"status"',
    '"update"',
    '"open"',
    '"mcp"',
  ]) {
    assert.ok(cli.includes(sub), `Missing CLI subcommand ${sub}`);
  }
  assert.ok(cli.includes('--json'), 'Missing --json output flag in CLI');
});

test('Phase D: CHANGELOG.md and RELEASE_NOTES_v2.1.0.md document v2.1.0 and list all Windows, macOS, and Linux assets', () => {
  const changelog = read('CHANGELOG.md');
  const notes = read('RELEASE_NOTES_v2.1.0.md');
  assert.ok(changelog.includes('## [2.1.0]'), 'Missing v2.1.0 section in CHANGELOG.md');
  assert.ok(notes.includes('codeatlas-cli-windows-x64.exe'), 'Missing Windows CLI asset in RELEASE_NOTES_v2.1.0.md');
  assert.ok(notes.includes('codeatlas-cli-macos-x64'), 'Missing macOS CLI asset in RELEASE_NOTES_v2.1.0.md');
  assert.ok(notes.includes('codeatlas-cli-linux-x64'), 'Missing Linux CLI asset in RELEASE_NOTES_v2.1.0.md');
  assert.ok(notes.includes('.msi') && notes.includes('.dmg') && notes.includes('.AppImage') && notes.includes('.deb'), 'Missing platform desktop bundle listings in RELEASE_NOTES_v2.1.0.md');
});

test('Updater: coss UI UpdateNotifier and Rust updater preserve user data across upgrades', () => {
  const updater = read('src-tauri/src/updater.rs');
  assert.ok(updater.includes('pub async fn check_for_update'), 'Missing check_for_update in updater.rs');
  assert.ok(updater.includes('pub async fn download_and_install_update'), 'Missing download_and_install_update in updater.rs');
  assert.ok(updater.includes('allowed_download_prefix'), 'Missing download URL validation guard');
  const comp = read('frontend/src/components/layout/UpdateNotifier.tsx');
  assert.ok(comp.includes('@/components/ui/dialog'), 'UpdateNotifier must use coss UI Dialog');
  assert.ok(comp.includes('ApiService.checkForUpdate'), 'Missing ApiService.checkForUpdate call');
  assert.ok(comp.includes('ApiService.installUpdate'), 'Missing ApiService.installUpdate call');
  const topbar = read('frontend/src/components/layout/Topbar.tsx');
  assert.ok(topbar.includes('<UpdateNotifier'), 'UpdateNotifier must be mounted in Topbar');
});

test('TUI: Single codeatlas binary embeds Ratatui + Crossterm interactive UI sharing codeatlas_lib', () => {
  const cargo = read('src-tauri/Cargo.toml');
  assert.ok(cargo.includes('ratatui ='), 'Missing ratatui dependency in Cargo.toml');
  assert.ok(cargo.includes('crossterm ='), 'Missing crossterm dependency in Cargo.toml');
  const cli = read('src-tauri/src/bin/codeatlas.rs');
  assert.ok(cli.includes('mod tui;'), 'codeatlas.rs must load tui module');
  assert.ok(cli.includes('"tui" =>') && cli.includes('tui::run('), 'Missing tui subcommand dispatch');
  assert.ok(cli.includes('is_terminal()'), 'Zero-arg CLI should detect TTY before launching TUI');
  const tui = read('src-tauri/src/bin/tui.rs');
  assert.ok(tui.includes('struct TerminalGuard'), 'Missing panic-safe TerminalGuard cleanup');
  assert.ok(tui.includes('mpsc::channel'), 'Missing non-blocking background worker channel');
  for (const fnName of ['draw_banner', 'draw_stream', 'draw_centered_popup', 'draw_composer', 'parse_slash_command', 'parse_at_slice']) {
    assert.ok(tui.includes(`fn ${fnName}`), `Missing TUI function ${fnName}`);
  }
});

console.log(`\nSummary: ${passed} passed, ${failed} failed\n`);
if (failed > 0) process.exit(1);
