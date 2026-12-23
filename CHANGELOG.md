# Changelog

All notable changes to **CodeAtlas** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.1.0] - 2026-12-23

### Added
- **Standalone `codeatlas` CLI (`src-tauri/src/bin/codeatlas.rs`):** Native command-line companion sharing `codeatlas_lib` and the local SQLite Code Graph (`codeatlas.db`) with `codeatlas-desktop`. Supports `analyze`, `repos`, `search`, `slice`, `neighbors`, `audit`, `export`, and `mcp` plus `--json` output for scripting and AI agent pipelines.
- **Cross-Platform Desktop + CLI Release Pipeline (`.github/workflows/release.yml`):** Automated GitHub Actions matrix building **Windows** (`.msi`, `codeatlas-desktop.exe`, `codeatlas-cli-windows-x64.exe`), **macOS** (`.dmg`, `codeatlas-cli-macos-x64`), and **Linux** (`.AppImage`, `.deb`, `codeatlas-cli-linux-x64`) with curated release notes and resilient artifact publishing.
- **Zero-Legacy Verification Gate (`frontend/scripts/verify-milestones.mjs`):** Expanded automated verification suite to 20+ deterministic checks covering IPC parity, CLI subcommands, rebrand hygiene, light-theme nav contrast, and cross-platform CI.

### Changed
- **Complete Rebrand to CodeAtlas (`v2.1.0`):** Renamed crate/binary (`codeatlas-desktop`, `codeatlas_lib`, `codeatlas`), Tauri bundle (`CodeAtlas`, `com.chethankumar.codeatlas`), frontend package (`codeatlas-desktop-ui`), storage paths (`CodeAtlas/codeatlas.db`, `codeatlas_config.json`, `logs/codeatlas.log`), OS keyring service (`CodeAtlas`), window events (`codeatlas:*`), and MCP config snippets (`codeatlas mcp`).
- **Seamless Legacy Migration:** Automatic one-time copy/fallback from legacy `GitReverse` config, SQLite DB, OS keyring (`GitReverseDesktop`), and `localStorage` state so existing indexed repositories and saved API keys carry over safely.
- **Streamlined Monorepo:** Removed unused Python FastAPI (`workspace/`) and unused Rust server (`crates/`) side-services so CodeAtlas is a focused, pure Rust + Tauri v2 + React 19 workbench.

### Fixed
- **Light-Theme FloatingNav Progress Badge Contrast:** Fixed invisible white-on-white active progress badge (`03/03`) in light mode by using an inverted translucent pill (`bg-background/15 border-background/30 text-background`).

---

## [2.0.1] - 2026-12-23

### Added
- **Persisted Copilot Chat History:** Local SQLite `chat_threads` and `chat_messages` tables with a slide-out **Recent chats** drawer, auto-titling, thread switching, **New chat**, and inline delete.
- **Directional Copilot Turn Animations:** Framer Motion right-aligned user bubbles and left-aligned editorial assistant blocks with `AnimatePresence` handoff from `AgentThinking`.
- **Cross-Platform Install Documentation:** Added Windows PowerShell, macOS, Linux, and npm wrapper status instructions to `README.md`.

### Fixed
- **Copilot Composer Clear Glitch:** Removed the `if (!text)` guard so typed or pasted text always clears immediately on Send/Enter submit.
- **macOS CI Runner Reliability:** Switched macOS builds from congested arm64 runners to `macos-15-intel` and allowed succeeded OS builds to publish even if one runner encounters an outage.

---

## [2.0.0] - 2026-12-22

### Added
- **Local SQLite Code Graph & 3-Tier Query Router:** Multi-language symbol and import-edge indexer (WAL + FTS5) with 0-token Tier 0 structural queries and Pre-Send Token Meter.
- **AI Elements Copilot & Clickable `file:line` Citations:** Syntax-highlighted code blocks, GFM tables, and right-side code slice preview drawer.
- **Local Stdio MCP Server (`--mcp`):** Read-only JSON-RPC 2.0 server exposing 5 code-graph tools to Cursor, Claude Desktop, and Windsurf.
- **Offline Blast-Radius Diff Analyzer & License Risk Badges:** Local git diff impact analysis, secret scanning, SPDX license classification, and 5 export formats (`AGENTS.md`, `.cursorrules`, `CLAUDE.md`, `Markdown`, `PDF`) with Local Redaction Certificates.
- **Floating Glassmorphism Top Navigation & Transparent App Icons:** Replaced left sidebar with a Framer Motion floating top navigation bar and regenerated transparent 5×5 Grid Shaper icons.
