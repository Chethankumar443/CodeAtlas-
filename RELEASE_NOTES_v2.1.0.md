# CodeAtlas v2.1.0 — Desktop App, Standalone `codeatlas` CLI & Full Cross-Platform Release

**CodeAtlas v2.1.0** completes the full rebrand to **CodeAtlas**, introduces the standalone **`codeatlas` CLI** sharing the exact same local SQLite Code Graph as **CodeAtlas Desktop**, fixes light-theme navigation contrast, and ships native **Windows, macOS, and Linux** Desktop + CLI assets together.

---

## Downloads & Release Assets (Windows, macOS, Linux)

| Platform | Desktop App Asset | Standalone CLI Asset | Quick Install / Notes |
| :--- | :--- | :--- | :--- |
| **Windows (x64)** | `CodeAtlas_2.1.0_x64_en-US.msi`<br>`codeatlas-desktop.exe` | `codeatlas-cli-windows-x64.exe` | Run `.msi` or portable `.exe`; or run `install.ps1` to install CLI (and optional Desktop/MSI). |
| **macOS (x64 / Rosetta 2)** | `CodeAtlas_2.1.0_x64.dmg` | `codeatlas-cli-macos-x64` | Open `.dmg` and drag to `/Applications` (unsigned: `xattr -dr com.apple.quarantine /Applications/CodeAtlas.app`). Or run `sh install.sh`. |
| **Linux (x64)** | `CodeAtlas_2.1.0_amd64.AppImage`<br>`CodeAtlas_2.1.0_amd64.deb` | `codeatlas-cli-linux-x64` | `chmod +x *.AppImage` or `sudo dpkg -i *.deb`; or run `sh install.sh`. |
| **Installer Scripts** | `install.ps1` (Windows) | `install.sh` (macOS / Linux) | Download from **Assets** below and run directly to fetch and configure `codeatlas` on `PATH` (`gh` CLI required). |

> **Platform binary note:** Only Windows uses `.exe`. macOS builds native `.dmg` + `codeatlas-cli-macos-x64`, and Linux builds native `.AppImage` + `.deb` + `codeatlas-cli-linux-x64`.

### Quick CLI Download via GitHub CLI (`gh`)

**Windows (PowerShell):**
```powershell
gh release download v2.1.0 --repo Chethankumar443/CodeAtlas- --pattern "codeatlas-cli-windows-x64.exe" --dir "$env:LOCALAPPDATA\CodeAtlas" --clobber
Move-Item "$env:LOCALAPPDATA\CodeAtlas\codeatlas-cli-windows-x64.exe" "$env:LOCALAPPDATA\CodeAtlas\codeatlas.exe" -Force
```

**macOS:**
```bash
gh release download v2.1.0 --repo Chethankumar443/CodeAtlas- --pattern "codeatlas-cli-macos-x64" --dir /usr/local/bin
mv /usr/local/bin/codeatlas-cli-macos-x64 /usr/local/bin/codeatlas && chmod +x /usr/local/bin/codeatlas
```

**Linux:**
```bash
gh release download v2.1.0 --repo Chethankumar443/CodeAtlas- --pattern "codeatlas-cli-linux-x64" --dir ~/.local/bin
mv ~/.local/bin/codeatlas-cli-linux-x64 ~/.local/bin/codeatlas && chmod +x ~/.local/bin/codeatlas
```

---

## What's New in v2.1.0

### Standalone `codeatlas` CLI
- Shares `codeatlas_lib` and the local SQLite database (`codeatlas.db`) with **CodeAtlas Desktop**—zero duplicate indexing.
- **13 offline-first subcommands** with `--json` output: `analyze`, `repos`, `summary`, `search`, `slice`, `neighbors`, `audit`, `export`, `delete`, `status`, `update`, `open`, and `mcp`.
- Clean MCP integration for Cursor, Claude Desktop, and Windsurf via `codeatlas mcp`.

### Complete CodeAtlas Rebrand & Seamless Migration
- Renamed binaries (`codeatlas-desktop`, `codeatlas`), Tauri bundle (`CodeAtlas`, `com.chethankumar.codeatlas`), storage directory (`CodeAtlas/codeatlas.db`), OS keyring service (`CodeAtlas`), and window events (`codeatlas:*`).
- Automatic one-time fallback/migration preserves existing indexed repositories and API keys from earlier `v2.0.x` installs.
- Removed unused Python FastAPI (`workspace/`) and unused Rust server (`crates/`) side-services for a lean, single-stack Rust + Tauri v2 + React 19 repository.

### UI & Copilot Polish (Since v2.0.0)
- **Light-Theme FloatingNav Fix:** Fixed invisible white-on-white active progress badge (`03/03`) on the active **Analyze** pill.
- **Persisted Copilot Chat History:** Local SQLite chat threads with slide-out **Recent chats** drawer, auto-titling, **New chat**, and inline delete.
- **Composer Clear Fix & Directional Turn Animations:** Composer always clears on Send/Enter, with Framer Motion right-aligned user bubbles and left-aligned assistant replies.

---

## Verification
- Frontend production build (`tsc --noEmit && vite build`): **Passed**
- Automated verification suite (`node frontend/scripts/verify-milestones.mjs`): **22 passed, 0 failed** (IPC parity, 13 CLI subcommands, zero-legacy rebrand gate, updater, and cross-platform CI assertions).
