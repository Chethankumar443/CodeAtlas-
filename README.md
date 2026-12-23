<div align="center">

# CodeAtlas

### Understand any codebase locally. Spend zero tokens on structure.

A local-first desktop workbench and standalone CLI (`codeatlas`) for indexing GitHub repositories and local folders into a native SQLite Code Graph, scrubbing 15 secret classes offline, auditing git blast radius and license risk, and exposing your repository graph to Cursor, Claude Desktop, and Windsurf over MCP.

**`v2.1.0` · MIT License · Native Rust + Tauri v2 · Desktop + CLI · Local Stdio MCP · Zero Telemetry**

</div>

| Metric | Guarantee |
| :--- | :--- |
| **0 tokens** | Tier 0 structural queries answered directly from local SQLite FTS5—no API key required |
| **Desktop + CLI** | Paired `codeatlas-desktop` GUI and standalone `codeatlas` CLI sharing one local SQLite Code Graph |
| **5 MCP tools** | Read-only JSON-RPC 2.0 stdio server (`codeatlas mcp`) for Cursor, Claude Desktop, and Windsurf |
| **15 redaction rules** | Local credential & private-key scrubbing before any context leaves your machine |
| **5 export formats** | `AGENTS.md`, `.cursorrules`, `CLAUDE.md`, `Markdown`, and offline `PDF` with Redaction Certificate |

---

## Why CodeAtlas

Most AI coding tools dump entire repositories into a prompt on every turn—burning context windows, leaking secrets, and hallucinating file paths.

CodeAtlas builds a **persistent local SQLite Code Graph** on your machine once, strips credentials offline before anything touches an LLM, and lets you query the exact same index from **CodeAtlas Desktop**, the **`codeatlas` CLI**, or your IDE over **MCP**.

### How it works in three steps

**01 · Index once locally**
Paste a GitHub URL or drop a local folder in the Desktop app—or run `codeatlas analyze .` in your terminal. The embedded Rust engine scans files, runs 15 local secret-redaction rules, detects SPDX licenses and dependency manifests, and indexes functions, structs, classes, interfaces, and import edges into SQLite (`codeatlas.db`).

**02 · Query and slice surgically**
Ask CodeAtlas Copilot (with persisted local chat threads), run `codeatlas search` / `codeatlas slice` in your terminal, or connect Cursor/Claude/Windsurf via `codeatlas mcp`. Structural queries run locally at **Tier 0 (0 tokens)**.

**03 · Export and audit offline**
Export ready-to-commit `AGENTS.md`, `.cursorrules`, `CLAUDE.md`, Markdown, or offline PDF specs—each stamped with a **CodeAtlas Local Redaction Certificate**. Run `codeatlas audit` or open **Blast Radius & Risk** to see every downstream module affected by your git diff before pushing.

---

## Installation

Download **installer scripts** (`install.ps1` for Windows, `install.sh` for macOS/Linux) or native platform binaries directly from the **Assets** section of `v2.1.0` on GitHub Releases:

- **Windows (x64):** `CodeAtlas_2.1.0_x64_en-US.msi`, `codeatlas-desktop.exe`, `codeatlas-cli-windows-x64.exe`, `install.ps1`
- **macOS (x64 / Rosetta 2):** `CodeAtlas_2.1.0_x64.dmg`, `codeatlas-cli-macos-x64`, `install.sh`
- **Linux (x64):** `CodeAtlas_2.1.0_amd64.AppImage`, `CodeAtlas_2.1.0_amd64.deb`, `codeatlas-cli-linux-x64`, `install.sh`

### Windows (PowerShell)

Download **CodeAtlas Desktop** and the standalone **`codeatlas` CLI** from `v2.1.0` (or run `.\install.ps1` with `$env:CODEATLAS_DESKTOP="1"`):

```powershell
# Desktop binary
gh release download v2.1.0 --repo Chethankumar443/codeatlas --pattern "codeatlas-desktop.exe" --dir "$env:LOCALAPPDATA\CodeAtlas" --clobber
Start-Process "$env:LOCALAPPDATA\CodeAtlas\codeatlas-desktop.exe"

# Standalone CLI (rename to codeatlas.exe and add folder to PATH)
gh release download v2.1.0 --repo Chethankumar443/codeatlas --pattern "codeatlas-cli-windows-x64.exe" --dir "$env:LOCALAPPDATA\CodeAtlas" --clobber
Move-Item "$env:LOCALAPPDATA\CodeAtlas\codeatlas-cli-windows-x64.exe" "$env:LOCALAPPDATA\CodeAtlas\codeatlas.exe" -Force
& "$env:LOCALAPPDATA\CodeAtlas\codeatlas.exe" --version
```

### macOS

Download the `.dmg` desktop installer and the standalone `codeatlas` CLI binary:

```bash
# Desktop installer (.dmg)
gh release download v2.1.0 --repo Chethankumar443/codeatlas --pattern "*.dmg" --dir ~/Downloads
open ~/Downloads/*.dmg
# If macOS blocks an unsigned community build:
xattr -dr com.apple.quarantine /Applications/CodeAtlas.app

# Standalone CLI
gh release download v2.1.0 --repo Chethankumar443/codeatlas --pattern "codeatlas-cli-macos-x64" --dir /usr/local/bin
mv /usr/local/bin/codeatlas-cli-macos-x64 /usr/local/bin/codeatlas
chmod +x /usr/local/bin/codeatlas
codeatlas --version
```

### Linux (AppImage, `.deb`, and CLI)

```bash
# Portable AppImage
gh release download v2.1.0 --repo Chethankumar443/codeatlas --pattern "*.AppImage" --dir ~/.local/bin
chmod +x ~/.local/bin/*.AppImage
~/.local/bin/*.AppImage

# Debian / Ubuntu (.deb)
gh release download v2.1.0 --repo Chethankumar443/codeatlas --pattern "*.deb" --dir /tmp
sudo dpkg -i /tmp/*.deb

# Standalone CLI
gh release download v2.1.0 --repo Chethankumar443/codeatlas --pattern "codeatlas-cli-linux-x64" --dir ~/.local/bin
mv ~/.local/bin/codeatlas-cli-linux-x64 ~/.local/bin/codeatlas
chmod +x ~/.local/bin/codeatlas
codeatlas --version
```

### npm (Wrapper Status) & Build from Source

CodeAtlas ships as native Rust + Tauri v2 binaries rather than a pure Node.js package. A thin npm launcher wrapper (`npm install -g codeatlas`) is **not yet published** on the npm registry. Until then, build both Desktop and CLI locally:

**Prerequisites:** Node.js 22+, Rust toolchain (`rustup`), and platform WebView dependencies (WebView2 on Windows, Xcode CLT on macOS, or `libwebkit2gtk-4.1-dev` on Ubuntu/Debian).

```powershell
gh repo clone Chethankumar443/codeatlas
cd codeatlas
npm --prefix frontend install
npm --prefix frontend run build
.\frontend\node_modules\.bin\tauri.cmd build --no-bundle
cargo build --release --manifest-path src-tauri/Cargo.toml --bin codeatlas
```

Built Windows binaries:
- Desktop: `src-tauri\target\release\codeatlas-desktop.exe`
- CLI: `src-tauri\target\release\codeatlas.exe`

---

## CodeAtlas CLI (`codeatlas`)

Every command shares the exact same local SQLite Code Graph (`codeatlas.db`) as **CodeAtlas Desktop** and supports `--json` for scripting and AI agent pipelines:

| Command | Description |
| :--- | :--- |
| `codeatlas analyze <path\|url> [--budget N] [--json]` | Index a local folder or GitHub repo into SQLite with 15-rule secret redaction |
| `codeatlas repos [--query TEXT] [--json]` | List all locally indexed repositories and session IDs |
| `codeatlas summary [--session ID] [--json]` | Show file, symbol, edge counts, and top symbols for a session |
| `codeatlas search <query> [--session ID] [--limit N] [--json]` | Instant 0-token FTS5 symbol search |
| `codeatlas slice <file> <line> [--radius N] [--session ID] [--json]` | Print a secret-redacted, line-numbered code slice |
| `codeatlas neighbors <file> [--session ID] [--json]` | Show incoming and outgoing import edges |
| `codeatlas audit [--session ID] [--json]` | Offline git blast-radius, diff secret scan, and SPDX license risk report |
| `codeatlas export <format> [--session ID] [--json]` | Export `agents_md`, `cursorrules`, `claude_md`, `markdown`, or `pdf` |
| `codeatlas delete <session_id> [--json]` | Delete an indexed repository session from SQLite |
| `codeatlas status [--json]` | Show local database path, size, session count, and disk health |
| `codeatlas update [--json]` | Check GitHub Releases for a newer CodeAtlas version |
| `codeatlas open` | Launch the paired `codeatlas-desktop` GUI application |
| `codeatlas mcp` | Start the headless read-only JSON-RPC 2.0 stdio MCP server |

---

## Local MCP Server

Any repository indexed by **CodeAtlas Desktop** or **`codeatlas analyze`** is immediately queryable from Cursor, Claude Desktop, or Windsurf over read-only `stdio` MCP.

Open **Settings → Local MCP Server** and click **Copy MCP Config**, or add this to your MCP client configuration:

```json
{
  "mcpServers": {
    "codeatlas": {
      "command": "codeatlas",
      "args": ["mcp"]
    }
  }
}
```

### Exposed Read-Only Tools

- `list_indexed_repos` — Lists all locally indexed repositories and session IDs in SQLite.
- `search_symbols` — Searches functions, structs, classes, interfaces, and types via FTS5.
- `get_file_slice` — Returns a secret-redacted, line-numbered code slice around a target line.
- `get_neighbors` — Returns incoming and outgoing import edges for any file or module.
- `get_graph_summary` — Returns indexed file, symbol, and import-edge counts for a session.

---

## Architecture & Verification

CodeAtlas is a single-stack **Rust + Tauri v2 + React 19** repository with zero Python or Electron runtime overhead:

- **Core Library & Binaries (`src-tauri/src/`):** Shared `codeatlas_lib` powering both `codeatlas-desktop` (Tauri v2 GUI) and `codeatlas` (standalone CLI), with embedded SQLite (`rusqlite` WAL + FTS5), OS Keyring credential storage, 15-rule local secret scrubber, deterministic symbol/import graph engine, stdio MCP server, offline git blast-radius auditor, and native PDF/Markdown/Agent exporter.
- **Desktop UI (`frontend/src/`):** React 19 + TypeScript + Vite + Tailwind CSS v4, coss UI (`@base-ui/react`), Framer Motion floating glassmorphism navigation and directional Copilot turn animations, persisted Copilot chat threads, AI Elements (`MarkdownMessage` + syntax-highlighted `CodeBlock`), Primer Octicons, and `thinking-orbs`.

```powershell
npm --prefix frontend run build
node frontend/scripts/verify-milestones.mjs
```

See [CHANGELOG.md](./CHANGELOG.md) for full release history.

---

<div align="center">

Built and maintained by **Chethan Kumar Jagadish Ulavi** (`@Chethankumar443`)

Licensed under the [MIT License](./LICENSE).

</div>
