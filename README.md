# CodeAtlas (formerly GRIS) — Local-First Repository Intelligence Workbench

> **CodeAtlas** is a native Windows desktop workbench (**Rust + Tauri v2 + React 19 + coss UI**) for reverse-engineering GitHub repositories and local folders—combining offline `.gitignore`-aware scanning, verifiable 15-rule local secret redaction, token-budget slicing, `AGENTS.md` / PDF / Markdown export, and a streaming BYOK Codebase Copilot.

## Why CodeAtlas?

- **100% Free Offline Audit Mode**: Ingest any local folder (drag-and-drop or `Ctrl+O`) or public GitHub repo with zero API keys and zero cloud uploads.
- **Verifiable Zero-Trust Redaction Manifest**: Runs 15 credential-detection rules in Rust before any context leaves your machine, surfacing exact `file:line` matches and masked previews in **Insights**.
- **Token-Budget Slicer (`8k` / `32k` / `128k`)**: Caps extracted repository digests so free-tier OpenRouter, Groq, and Gemini models never fail with `413` or context-overflow errors.
- **One-Click `AGENTS.md`, Markdown & PDF Export**: Export ready-to-use agent specifications (`AGENTS.md`), structured Markdown blueprints, or offline multi-page PDF 1.4 reports directly to your Downloads folder.
- **Streaming Codebase Copilot**: Select any indexed repository from SQLite **History** right inside the bottom composer, stream responses live via SSE with an instant **Stop** control, and store all API keys securely in Windows Credential Manager (`keyring`).
- **Native Desktop Polish**: Persistent window geometry across restarts, background scan execution across tab switches with live sidebar progress, `@cloudlet/toaster` notifications, first-launch-only `@cloudlet/onboarding` tour, and local rotating diagnostics logs.

## Architecture

| Layer | Technology | Responsibility |
|---|---|---|
| **Desktop Shell & Core Engine** | **Rust + Tauri v2** | Local `.gitignore`-aware directory walker (`ignore`), ZIP ingestion, 15-pattern line-accurate secret scrubber, offline dependency parser (`package.json`, `Cargo.toml`, `requirements.txt`, `go.mod`), SSE LLM streaming with cancellation, PDF 1.4 & `AGENTS.md` exporter. |
| **Local Storage & Secrets** | **SQLite (WAL + FTS5) + OS Keyring** | Offline session/blueprint history (`rusqlite` bundled), instant full-text search, Windows Credential Manager for API keys & GitHub PATs. |
| **Frontend Workbench** | **Vite + React 19 + TypeScript + Tailwind v4** | Minimalist 4+1 workbench (**Analyze**, **Insights**, **Copilot**, **History**, **Settings**) built on official **coss UI (`@base-ui/react`)**, **Primer Octicons**, **`thinking-orbs`**, and **Cloudlet** (`@cloudlet/toaster`, `@cloudlet/onboarding`). |

## Build & Run Locally (Windows)

### Prerequisites
- Node.js 20+
- Rust toolchain (`cargo` + MSVC Build Tools)

### Development & Production Build
```powershell
# Install frontend dependencies
npm --prefix frontend install

# Build standalone Windows .exe
.\frontend\node_modules\.bin\tauri.cmd build --no-bundle

# Launch the native desktop app
Start-Process ".\src-tauri\target\release\git-reverse-desktop.exe"
```

### Build Windows MSI Installer
```powershell
.\frontend\node_modules\.bin\tauri.cmd build --bundles msi
```

## Security & Local Data
- **Configuration & Logs**: `%LOCALAPPDATA%\GitReverse\git_reverse_config.json` and `%LOCALAPPDATA%\GitReverse\logs\gris.log` (auto-rotated at 1 MB).
- **Credentials**: Stored strictly in Windows Credential Manager via `keyring`—never written in plaintext to JSON or SQLite.

## License
MIT License — Created by **Chethan Kumar Jagadish Ulavi**.
