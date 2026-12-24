## CodeAtlas v2.0.0 — Local-First Code Graph, AI Elements Copilot, MCP Server & Blast-Radius Audit

**CodeAtlas v2.0.0** is a native Windows desktop workbench (**Rust + Tauri v2 + SQLite WAL/FTS5 + React 19**) for indexing repositories locally, scrubbing credentials offline, querying codebases at minimal token cost, and sharing your local code graph with external AI IDEs over MCP.

### What's Included in This Build

* **Local SQLite Code Graph & 3-Tier Query Router:** Multi-language symbol and import-edge indexing (Rust, TS/JS, Python, Go) in SQLite FTS5. Routes Copilot queries across **Tier 0** (0-token instant local answers, works with no API key), **Tier 1** (surgical micro-slices), and **Tier 2** (full blueprint) with a live Pre-Send Token Meter.

* **AI Elements Copilot & Clickable `file:line` Drawer:** Structured Markdown, GFM tables, syntax-highlighted code blocks with 1-click Copy, and clickable `file:line` citations that open a right-side coss UI `Sheet` code preview drawer.

* **Local Read-Only Stdio MCP Server (`--mcp`):** Launch `git-reverse-desktop.exe --mcp` to expose 5 read-only graph tools (`list_indexed_repos`, `search_symbols`, `get_file_slice`, `get_neighbors`, `get_graph_summary`) to Cursor, Claude Desktop, and Windsurf—with 1-click **Copy MCP Config** in Settings.

* **Agent Spec Exports + Redaction Certificate:** One-click exports for `AGENTS.md`, `.cursorrules`, `CLAUDE.md`, `Markdown`, and offline `PDF`, stamped with a **CodeAtlas Local Redaction Certificate**.

* **Offline Blast-Radius Diff & License Risk Audit:** Inspect local git working-tree or last-commit changes against SQLite `graph_edges` to identify impacted downstream modules, scan diffs for accidental secrets, and classify SPDX licenses (`Permissive`, `Copyleft`, `Unknown`).

* **Floating Glassmorphism Navigation & Native Windows Polish:** Spring-animated floating glass navigation bar, single-source Topbar breadcrumb, native Windows Credential Manager keyring storage, modern folder picker, persistent Light/Dark theme, and transparent shortcut icon.

### Quick Start (Windows)

1. Download **`git-reverse-desktop.exe`** from the Assets below.

2. Run it directly—local indexing, Tier 0 symbol queries, Blast-Radius diff audits, MCP (`--mcp`), and all 5 exports work offline with **no API key**.

3. Optionally add an OpenRouter, Groq, Gemini, OpenAI, or Ollama key in **Settings** for Tier 1/2 Copilot streaming and AI Blueprints.
