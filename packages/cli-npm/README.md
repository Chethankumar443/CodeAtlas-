# CodeAtlas CLI (`codeatlas`)

Local-first SQLite Code Graph CLI, interactive monochrome Ratatui TUI, and read-only stdio MCP server.

## Install

```bash
npm install -g codeatlas
```

Or run without installing globally:

```bash
npx codeatlas --help
```

This thin zero-dependency wrapper automatically downloads the matching precompiled Rust binary from the `Chethankumar443/CodeAtlas-` GitHub Release (`windows-x64`, `macos-arm64`, `macos-x64`, `linux-x64`) and verifies its SHA-256 against `SHA256SUMS.txt`.
