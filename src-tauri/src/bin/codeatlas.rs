use codeatlas_lib::{analyzer, code_graph, config, database, diff_audit, export, mcp};
use std::path::Path;
use std::process::ExitCode;

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "CodeAtlas CLI v{VERSION} — Local-First Code Graph, Secret Redaction & MCP Tooling

USAGE:
  codeatlas <command> [arguments] [options]

COMMANDS:
  analyze <path|url> [--budget N] [--json]   Index a local folder or GitHub repo into SQLite
  repos [--query TEXT] [--json]              List all locally indexed repositories
  search <query> [--session ID] [--limit N] [--json]
                                             Search indexed symbols via local FTS5 (0 tokens)
  slice <file> <line> [--radius N] [--session ID] [--json]
                                             Print a redacted, line-numbered code slice
  neighbors <file> [--session ID] [--json]   Show incoming and outgoing import edges
  audit [--session ID] [--json]              Run offline git blast-radius, secret & license audit
  export <format> [--session ID] [--json]    Export agents_md | cursorrules | claude_md | markdown | pdf
  mcp                                        Start headless read-only JSON-RPC 2.0 stdio MCP server

GLOBAL OPTIONS:
  -h, --help                                 Show this help message
  -v, --version                              Print version information"
    );
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == flag)
        .map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn resolve_session_id(args: &[String]) -> Result<i64, String> {
    if let Some(raw) = flag_value(args, "--session") {
        return raw
            .parse::<i64>()
            .map_err(|_| format!("Invalid --session id: '{raw}'"));
    }
    let sessions = database::list_sessions(None)?;
    sessions
        .first()
        .map(|s| s.id)
        .ok_or_else(|| "No indexed repositories found. Run `codeatlas analyze <path|url>` first.".into())
}

fn cmd_analyze(args: &[String]) -> Result<(), String> {
    let target = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .ok_or_else(|| "Missing target. Usage: codeatlas analyze <path|github-url>".to_string())?;
    let budget = flag_value(args, "--budget")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(32_000);
    let as_json = has_flag(args, "--json");

    let summary = if Path::new(target).is_dir() {
        analyzer::analyze_local_directory(target, budget)?
    } else {
        let gh_token = config::get_github_token();
        let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
        rt.block_on(analyzer::download_and_analyze(
            target,
            gh_token.as_deref(),
            budget,
        ))?
    };

    let session_id = database::insert_session(
        target,
        &summary.repo_name,
        &summary.primary_language,
        summary.file_count as i64,
        &summary.digest,
        "offline-cli",
        &summary.source_license,
        summary.secret_warnings as i64,
    )?;

    let (sym_count, edge_count) =
        code_graph::index_session_graph(session_id, &summary.indexed_files)?;

    if as_json {
        let payload = serde_json::json!({
            "session_id": session_id,
            "repo_name": summary.repo_name,
            "primary_language": summary.primary_language,
            "file_count": summary.file_count,
            "symbol_count": sym_count,
            "edge_count": edge_count,
            "secret_warnings": summary.secret_warnings,
            "source_license": summary.source_license,
            "estimated_tokens": summary.estimated_tokens,
        });
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
    } else {
        println!(
            "Indexed {} (session #{})\n  Files: {} | Symbols: {} | Edges: {}\n  Language: {} | License: {} | Secrets redacted: {}",
            summary.repo_name,
            session_id,
            summary.file_count,
            sym_count,
            edge_count,
            summary.primary_language,
            summary.source_license,
            summary.secret_warnings
        );
    }
    Ok(())
}

fn cmd_repos(args: &[String]) -> Result<(), String> {
    let query = flag_value(args, "--query");
    let as_json = has_flag(args, "--json");
    let sessions = database::list_sessions(query.as_deref())?;

    if as_json {
        println!("{}", serde_json::to_string_pretty(&sessions).unwrap_or_default());
        return Ok(());
    }
    if sessions.is_empty() {
        println!("No indexed repositories yet. Run `codeatlas analyze <path|url>`.");
        return Ok(());
    }
    for s in sessions {
        println!(
            "#{:<4} {:<32} {:<12} {:>4} files  [{}]  {}",
            s.id, s.repo_name, s.language, s.file_count, s.source_license, s.created_at
        );
    }
    Ok(())
}

fn cmd_search(args: &[String]) -> Result<(), String> {
    let query = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .ok_or_else(|| "Missing query. Usage: codeatlas search <query> [--session ID]".to_string())?;
    let session_id = resolve_session_id(args)?;
    let limit = flag_value(args, "--limit")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(20);
    let as_json = has_flag(args, "--json");

    let hits = code_graph::search_symbols(session_id, query, limit)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&hits).unwrap_or_default());
        return Ok(());
    }
    if hits.is_empty() {
        println!("No symbols matching '{query}' in session #{session_id}.");
        return Ok(());
    }
    for sym in hits {
        println!(
            "{}:{}  [{}] {} — {}",
            sym.file_path, sym.line, sym.kind, sym.name, sym.signature
        );
    }
    Ok(())
}

fn cmd_slice(args: &[String]) -> Result<(), String> {
    let positionals: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
    if positionals.len() < 2 {
        return Err("Usage: codeatlas slice <file_path> <line> [--radius N] [--session ID]".into());
    }
    let file_path = positionals[0];
    let center_line = positionals[1]
        .parse::<usize>()
        .map_err(|_| format!("Invalid line number: '{}'", positionals[1]))?;
    let radius = flag_value(args, "--radius")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(15);
    let session_id = resolve_session_id(args)?;
    let as_json = has_flag(args, "--json");

    let slice = code_graph::get_file_slice(session_id, file_path, center_line, radius)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&slice).unwrap_or_default());
        return Ok(());
    }
    println!(
        "{} (lines {}-{} of {})",
        slice.file_path, slice.start_line, slice.end_line, slice.total_lines
    );
    for ln in slice.lines {
        let marker = if ln.line_number == slice.highlight_line { ">" } else { " " };
        println!("{marker} {:>5} | {}", ln.line_number, ln.text);
    }
    Ok(())
}

fn cmd_neighbors(args: &[String]) -> Result<(), String> {
    let target = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .ok_or_else(|| "Usage: codeatlas neighbors <file_path> [--session ID]".to_string())?;
    let session_id = resolve_session_id(args)?;
    let as_json = has_flag(args, "--json");

    let (outgoing, incoming) = code_graph::get_neighbors(session_id, target)?;
    if as_json {
        let payload = serde_json::json!({
            "session_id": session_id,
            "target": target,
            "outgoing": outgoing,
            "incoming": incoming,
        });
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
        return Ok(());
    }
    println!("Neighbors for {target} (session #{session_id}):");
    println!("  Outgoing imports ({}):", outgoing.len());
    for edge in outgoing {
        println!("    -> {}", edge.to_module);
    }
    println!("  Incoming importers ({}):", incoming.len());
    for edge in incoming {
        println!("    <- {}", edge.from_file);
    }
    Ok(())
}

fn cmd_audit(args: &[String]) -> Result<(), String> {
    let session_id = resolve_session_id(args)?;
    let as_json = has_flag(args, "--json");
    let report = diff_audit::compute_blast_radius(session_id)?;

    if as_json {
        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
        return Ok(());
    }
    println!(
        "Blast-Radius & License Audit — {} (session #{})\n  Diff source: {}\n  License: {} ({}) — {}\n  Changed files: {} | Impacted modules: {} | Diff secret warnings: {}",
        report.repo_name,
        report.session_id,
        report.diff_source,
        report.license_spdx,
        report.license_risk,
        report.license_note,
        report.changed_files.len(),
        report.impacted_modules.len(),
        report.secret_warnings_in_diff
    );
    for m in report.impacted_modules {
        println!("  [impact] {} — {}", m.file, m.reason);
    }
    Ok(())
}

fn cmd_export(args: &[String]) -> Result<(), String> {
    let format = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .ok_or_else(|| {
            "Missing format. Usage: codeatlas export <agents_md|cursorrules|claude_md|markdown|pdf> [--session ID]"
                .to_string()
        })?;
    let session_id = resolve_session_id(args)?;
    let as_json = has_flag(args, "--json");

    let session = database::get_session(session_id)?
        .ok_or_else(|| format!("Session #{session_id} not found"))?;
    let result = export::export_session(&session, format)?;

    if as_json {
        println!("{}", serde_json::to_string_pretty(&result).unwrap_or_default());
    } else {
        println!("Exported {} -> {}", result.format, result.path);
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_help();
        return ExitCode::SUCCESS;
    }
    if matches!(args[0].as_str(), "-v" | "--version" | "version") {
        println!("codeatlas {VERSION}");
        return ExitCode::SUCCESS;
    }

    let sub = args[0].as_str();
    let rest = &args[1..];

    let res = match sub {
        "analyze" => cmd_analyze(rest),
        "repos" => cmd_repos(rest),
        "search" => cmd_search(rest),
        "slice" => cmd_slice(rest),
        "neighbors" => cmd_neighbors(rest),
        "audit" => cmd_audit(rest),
        "export" => cmd_export(rest),
        "mcp" | "--mcp" => {
            mcp::run_stdio_mcp_server();
            Ok(())
        }
        other => Err(format!(
            "Unknown command '{other}'. Run `codeatlas --help` to see available commands."
        )),
    };

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
