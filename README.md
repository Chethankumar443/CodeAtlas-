<div align="center">

# CodeAtlas

### Understand any codebase locally. Spend zero tokens on structure.

A local-first desktop workbench for indexing GitHub repositories and local folders into a native SQLite Code Graph, scrubbing secrets offline, auditing git blast radius and license risk, and exposing your repository graph to Cursor, Claude Desktop, and Windsurf over MCP.

**`v2.0.0` · MIT License · Native Rust + Tauri v2 · Local Stdio MCP · Zero Telemetry**

</div>

| Metric | Guarantee |
| :--- | :--- |
| **0 tokens** | Tier 0 structural queries answered directly from local SQLite FTS5—no API key required |
| **5 MCP tools** | Read-only JSON-RPC 2.0 stdio server (`--mcp`) for Cursor, Claude Desktop, and Windsurf |
| **15 redaction rules** | Local credential & private-key scrubbing before any context leaves your machine |
| **5 export formats** | `AGENTS.md`, `.cursorrules`, `CLAUDE.md`, `Markdown`, and offline `PDF` with Redaction Certificate |

---

## Why CodeAtlas

Most AI coding tools dump entire repositories into a prompt on every turn—burning context windows, leaking secrets, and hallucinating file paths.

CodeAtlas builds a **persistent local SQLite Code Graph** on your machine once, strips credentials offline before anything touches an LLM, and routes every Copilot question through the cheapest accurate tier.

### How it works in three steps

**01 · Index once locally**
Paste a GitHub URL or drop a local repository folder. The embedded Rust engine scans files, runs 15 local secret-redaction rules, detects SPDX licenses and dependency manifests, and indexes functions, structs, classes, interfaces, and import edges into SQLite (`graph_files`, `graph_symbols`, `graph_symbols_fts`, `graph_edges`).

**02 · Query and slice surgically**
Ask CodeAtlas Copilot—or connect your external IDE via `--mcp`. Structural questions (`"List symbols in this repository"`, `"Who imports config.rs?"`) execute locally at **Tier 0 (0 tokens)**. Targeted questions pull surgical **Tier 1** file slices with clickable `file:line` citations that open a syntax-highlighted code drawer. Broad architectural synthesis uses **Tier 2**.

**03 · Export and audit offline**
Export ready-to-commit `AGENTS.md`, `.cursorrules`, `CLAUDE.md`, Markdown, or offline PDF specs—each stamped with a **CodeAtlas Local Redaction Certificate**. Inspect local git working-tree or last-commit changes in the **Blast Radius & Risk** tab to see every impacted downstream module and catch credentials before pushing.

---

## Core Capabilities

| Capability | What it does | Runs offline? |
| :--- | :--- | :---: |
| **Local SQLite Code Graph** | Multi-language symbol & import-edge indexer (Rust, TS/JS, Python, Go) backed by SQLite WAL + FTS5. | Yes |
| **3-Tier Query Router** | Routes Copilot prompts across `Tier 0` (0-token local graph), `Tier 1` (micro-slice), and `Tier 2` (full blueprint) with a live Pre-Send Token Meter. | Tier 0: Yes |
| **AI Elements Copilot & Citations** | Structured Markdown, GFM tables, syntax-highlighted code blocks, and clickable `file:line` citations opening a right-side code preview drawer. | Preview: Yes |
| **Local Stdio MCP Server (`--mcp`)** | Headless read-only JSON-RPC 2.0 server exposing `list_indexed_repos`, `search_symbols`, `get_file_slice`, `get_neighbors`, and `get_graph_summary`. | Yes |
| **Agent Spec Exports** | Generates `AGENTS.md`, `.cursorrules`, `CLAUDE.md`, Markdown, and native Rust PDF with a **Local Redaction Certificate** header. | Yes |
| **Blast-Radius & License Audit** | Computes offline git diff blast radius (`working_tree` → `HEAD~1..HEAD` → `graph_snapshot`), scans diffs for secrets, and classifies SPDX licenses (`Permissive`, `Copyleft`, `Unknown`). | Yes |
| **Encrypted Credential Storage** | Stores optional LLM API keys (OpenRouter, OpenAI, Groq, Gemini, DeepSeek, xAI, Ollama) and GitHub PATs in **Windows Credential Manager** via OS Keyring. | Yes |

---

## Installation

### Windows (PowerShell)

Download and launch the latest `v2.0.0` release binary with the GitHub CLI (or grab `git-reverse-desktop.exe` / the `.msi` installer from the **Releases** tab):

```powershell
gh release download v2.0.0 --repo Chethankumar443/codeatlas --pattern "git-reverse-desktop.exe" --dir "$env:LOCALAPPDATA\CodeAtlas" --clobber
Start-Process "$env:LOCALAPPDATA\CodeAtlas\git-reverse-desktop.exe"
```

### macOS

Download the `.dmg` asset produced by the cross-platform release workflow, drag **CodeAtlas** into `/Applications`, and clear Gatekeeper quarantine if the build is unsigned:

```bash
gh release download v2.0.0 --repo Chethankumar443/codeatlas --pattern "*.dmg" --dir ~/Downloads
open ~/Downloads/*.dmg
# If macOS blocks an unsigned community build:
xattr -dr com.apple.quarantine /Applications/CodeAtlas.app
```

### Linux (AppImage or `.deb`)

Download either the portable **AppImage** or the Debian/Ubuntu **`.deb`** package from the release assets:

```bash
# Portable AppImage
gh release download v2.0.0 --repo Chethankumar443/codeatlas --pattern "*.AppImage" --dir ~/.local/bin
chmod +x ~/.local/bin/*.AppImage
~/.local/bin/*.AppImage

# Debian / Ubuntu (.deb)
gh release download v2.0.0 --repo Chethankumar443/codeatlas --pattern "*.deb" --dir /tmp
sudo dpkg -i /tmp/*.deb
```

### npm (Wrapper Status) & Build from Source

CodeAtlas ships as a native Rust + Tauri v2 desktop binary rather than a pure Node.js package. A thin npm launcher wrapper (`npm install -g codeatlas`) is **not yet published** on the npm registry. Until that wrapper is published, build locally with npm + Tauri:

**Prerequisites:** Node.js 22+, Rust toolchain (`rustup`), and platform WebView dependencies (WebView2 on Windows, Xcode CLT on macOS, or `libwebkit2gtk-4.1-dev` on Ubuntu/Debian).

```powershell
gh repo clone Chethankumar443/codeatlas
cd codeatlas
npm --prefix frontend install
npm --prefix frontend run build
.\frontend\node_modules\.bin\tauri.cmd build --no-bundle
```

The standalone native Windows executable is written to:
```text
src-tauri\target\release\git-reverse-desktop.exe
```

---

## Local MCP Server

CodeAtlas doubles as a headless, read-only **Model Context Protocol (MCP)** server over `stdio`. Any repository you index in the desktop app becomes immediately queryable from Cursor, Claude Desktop, or Windsurf without re-uploading your codebase.

Open **Settings → Local MCP Server** and click **Copy MCP Config**, or add this directly to your MCP client configuration:

```json
{
  "mcpServers": {
    "codeatlas": {
      "command": "C:\\path\\to\\git-reverse-desktop.exe",
      "args": ["--mcp"]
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

## Architecture

CodeAtlas is built as a single native desktop binary with zero Python or Electron runtime overhead:

- **Backend (`src-tauri/src/`):** Rust + Tauri v2, embedded SQLite (`rusqlite` WAL + FTS5), Windows Credential Manager (`keyring` `windows-native`), local secret scrubber (`secrets.rs`), deterministic symbol/import graph engine (`code_graph.rs`), headless stdio MCP server (`mcp.rs`), offline git blast-radius & SPDX risk auditor (`diff_audit.rs`), and zero-dependency native PDF/Markdown/Agent exporter (`export.rs`).
- **Frontend (`frontend/src/`):** React 19 + TypeScript + Vite + Tailwind CSS v4, official coss UI (`@base-ui/react`) primitives, Framer Motion floating glassmorphism navigation, copy-in AI Elements (`MarkdownMessage` + syntax-highlighted `CodeBlock`), Primer Octicons, and `thinking-orbs`.

### Automated Verification

```powershell
npm --prefix frontend run build
node frontend/scripts/verify-milestones.mjs
```

---

## What CodeAtlas Will Not Do

Trust comes from clear boundaries, not inflated promises:

- **No telemetry or cloud sync:** Your SQLite index, blueprints, and source caches stay strictly on your local disk.
- **No silent secret uploads:** Every indexed file and git diff passes through 15 local redaction rules before entering SQLite or any LLM prompt.
- **No remote write access via MCP:** The `--mcp` server is strictly read-only over local `stdio`—it cannot modify files, run shell commands, or push commits.
- **No fabricated citations:** Clickable `file:line` citations resolve directly against your local SQLite file cache; if a file is not indexed, the preview drawer tells you plainly.

---

## FAQ

**Does CodeAtlas require an API key or subscription?**
No. Local folder/GitHub scanning, secret redaction, SQLite Code Graph indexing, Tier 0 symbol queries, Blast-Radius diff analysis, MCP server access, and all 5 export formats work 100% free offline. An LLM key is only needed for Tier 1/2 Copilot synthesis and AI-generated blueprints.

**Why did a previously indexed repository fall back to Tier 2?**
Sessions indexed before the SQLite Code Graph was added do not have `graph_symbols` populated yet. Re-analyze the repository once to populate the local graph and unlock instant Tier 0 queries and clickable `file:line` previews.

**Where are my API keys stored?**
Encrypted inside Windows Credential Manager via the native OS keyring—never written in plaintext to config files or SQLite.

---

<div align="center">

Built and maintained by **Chethan Kumar Jagadish Ulavi** (`@Chethankumar443`)

Licensed under the [MIT License](./LICENSE).

</div>
