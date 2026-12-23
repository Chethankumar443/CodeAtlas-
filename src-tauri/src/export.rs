use crate::config::config_dir;
use crate::database::SessionRecord;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub success: bool,
    pub filename: String,
    pub path: String,
    pub format: String,
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('_');
    if trimmed.is_empty() {
        "codeatlas_export".to_string()
    } else {
        trimmed.to_string()
    }
}

fn export_dir() -> Result<PathBuf, String> {
    let base = dirs::download_dir().unwrap_or_else(|| config_dir().join("exports"));
    if !base.exists() {
        fs::create_dir_all(&base).map_err(|e| format!("Failed to create export directory: {e}"))?;
    }
    Ok(base)
}

fn build_markdown(session: &SessionRecord) -> String {
    format!(
        "# CodeAtlas Architecture Blueprint — {repo}\n\n\
         - **Repository:** {url}\n\
         - **Primary Language:** {lang}\n\
         - **Files Scanned:** {files}\n\
         - **Model Used:** {model}\n\
         - **Source License:** {license}\n\
         - **Secrets Redacted:** {secrets}\n\
         - **Created At:** {created}\n\n\
         ---\n\n\
         {prompt}\n",
        repo = session.repo_name,
        url = session.repo_url,
        lang = session.language,
        files = session.file_count,
        model = session.model_used,
        license = session.source_license,
        secrets = session.secret_warnings,
        created = session.created_at,
        prompt = session.generated_prompt
    )
}

fn to_pdf_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        let mapped = match ch {
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2022}' => '*',
            '\u{2026}' => '.',
            '\t' => ' ',
            c if c.is_ascii() && (c >= ' ' || c == '\n') => c,
            _ => ' ',
        };
        out.push(mapped);
    }
    out
}

fn escape_pdf_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c => out.push(c),
        }
    }
    out
}

fn wrap_line(line: &str, max_chars: usize) -> Vec<String> {
    if line.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    let mut current = String::new();

    for word in line.split_whitespace() {
        if word.len() > max_chars {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            let mut rest = word;
            while rest.len() > max_chars {
                lines.push(rest[..max_chars].to_string());
                rest = &rest[max_chars..];
            }
            if !rest.is_empty() {
                current.push_str(rest);
            }
            continue;
        }
        let needed = if current.is_empty() {
            word.len()
        } else {
            current.len() + 1 + word.len()
        };
        if needed <= max_chars {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            current.push_str(word);
        }
    }

    if !current.is_empty() {
        lines.push(current);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Builds a valid multi-page PDF 1.4 document using standard Type 1 Helvetica fonts.
/// Zero external font files or third-party PDF crates required.
fn build_pdf_bytes(session: &SessionRecord) -> Vec<u8> {
    const PAGE_WIDTH: f32 = 612.0; // US Letter width (pt)
    const PAGE_HEIGHT: f32 = 792.0; // US Letter height (pt)
    const MARGIN_LEFT: f32 = 48.0;
    const MARGIN_TOP: f32 = 744.0;
    const MARGIN_BOTTOM: f32 = 52.0;
    const LINE_HEIGHT: f32 = 13.5;
    const BODY_WRAP: usize = 92;

    let mut content_lines: Vec<(bool, f32, String)> = Vec::new();
    content_lines.push((
        true,
        16.0,
        to_pdf_ascii(&format!("GRIS Blueprint - {}", session.repo_name)),
    ));
    content_lines.push((false, 9.5, String::new()));

    let metadata = [
        format!("Repository: {}", session.repo_url),
        format!(
            "Language: {}   |   Files: {}   |   License: {}",
            session.language, session.file_count, session.source_license
        ),
        format!(
            "Model: {}   |   Secrets Redacted: {}   |   Created: {}",
            session.model_used, session.secret_warnings, session.created_at
        ),
    ];
    for m in metadata {
        for w in wrap_line(&to_pdf_ascii(&m), 100) {
            content_lines.push((false, 9.5, w));
        }
    }
    content_lines.push((
        false,
        9.5,
        "--------------------------------------------------------------------------------".into(),
    ));
    content_lines.push((false, 10.0, String::new()));

    for raw in to_pdf_ascii(&session.generated_prompt).lines() {
        let trimmed = raw.trim_end();
        if let Some(heading) = trimmed.strip_prefix("# ") {
            content_lines.push((true, 13.0, heading.to_string()));
        } else if let Some(heading) = trimmed.strip_prefix("## ") {
            content_lines.push((true, 11.5, heading.to_string()));
        } else if let Some(heading) = trimmed.strip_prefix("### ") {
            content_lines.push((true, 10.5, heading.to_string()));
        } else {
            for wrapped in wrap_line(trimmed, BODY_WRAP) {
                content_lines.push((false, 9.5, wrapped));
            }
        }
    }

    let mut pages_streams: Vec<String> = Vec::new();
    let mut current_stream = String::new();
    let mut y = MARGIN_TOP;

    for (is_bold, font_size, text) in content_lines {
        if y < MARGIN_BOTTOM {
            pages_streams.push(std::mem::take(&mut current_stream));
            y = MARGIN_TOP;
        }
        if !text.is_empty() {
            let font_key = if is_bold { "/F2" } else { "/F1" };
            let escaped = escape_pdf_literal(&text);
            current_stream.push_str(&format!(
                "BT {font_key} {font_size:.1} Tf 1 0 0 1 {MARGIN_LEFT:.1} {y:.1} Tm ({escaped}) Tj ET\n"
            ));
        }
        y -= if font_size > 12.0 {
            LINE_HEIGHT + 4.0
        } else {
            LINE_HEIGHT
        };
    }
    if !current_stream.is_empty() || pages_streams.is_empty() {
        pages_streams.push(current_stream);
    }

    let mut objects: Vec<Vec<u8>> = Vec::new();
    let page_count = pages_streams.len();
    let kids: Vec<String> = (0..page_count).map(|i| format!("{} 0 R", 5 + i * 2)).collect();

    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            page_count
        )
        .into_bytes(),
    );
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec());

    for (i, stream) in pages_streams.iter().enumerate() {
        let content_id = 6 + i * 2;
        let page_obj = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH:.0} {PAGE_HEIGHT:.0}] \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> \
             /Contents {content_id} 0 R >>"
        );
        objects.push(page_obj.into_bytes());

        let stream_bytes = stream.as_bytes();
        let mut content_obj = format!("<< /Length {} >>\nstream\n", stream_bytes.len()).into_bytes();
        content_obj.extend_from_slice(stream_bytes);
        content_obj.extend_from_slice(b"endstream");
        objects.push(content_obj);
    }

    let mut pdf = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = Vec::with_capacity(objects.len());
    for (idx, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", idx + 1).as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );

    pdf
}

fn build_redaction_certificate(session: &SessionRecord) -> String {
    let status = if session.secret_warnings == 0 {
        "VERIFIED CLEAN (0 secrets matched)"
    } else {
        "REDACTED OFFLINE (all matched patterns scrubbed prior to export)"
    };
    format!(
        "<!--\n\
         CodeAtlas Local Redaction Certificate\n\
         Repository: {repo}\n\
         Source: {url}\n\
         License: {license}\n\
         Files Indexed: {files}\n\
         Secrets Scrubbed Locally: {secrets}\n\
         Verification Status: {status}\n\
         Session Created: {created}\n\
         -->",
        repo = session.repo_name,
        url = session.repo_url,
        license = session.source_license,
        files = session.file_count,
        secrets = session.secret_warnings,
        status = status,
        created = session.created_at
    )
}

fn build_agents_md(session: &SessionRecord) -> String {
    format!(
        "{cert}\n\n\
         # AGENTS.md — {repo}\n\n\
         > Auto-generated by CodeAtlas (Local-First Code Graph & Architecture Spec)\n\n\
         ## Repository Context\n\
         - **Source:** `{url}`\n\
         - **Primary Language:** `{lang}`\n\
         - **Indexed Files:** `{files}`\n\
         - **License:** `{license}`\n\
         - **Secrets Scrubbed Locally:** `{secrets}`\n\n\
         ## Engineering Ground Rules\n\
         1. Preserve the existing module boundaries, dependency versions, and conventions documented below.\n\
         2. Never hardcode credentials or tokens—all sensitive patterns were redacted locally prior to spec generation.\n\
         3. Verify every change with the project's native type checker, linter, or build command before completing a task.\n\n\
         ## Architecture & Recreation Blueprint\n\n\
         {prompt}\n",
        cert = build_redaction_certificate(session),
        repo = session.repo_name,
        url = session.repo_url,
        lang = session.language,
        files = session.file_count,
        license = session.source_license,
        secrets = session.secret_warnings,
        prompt = session.generated_prompt
    )
}

fn build_cursorrules(session: &SessionRecord) -> String {
    format!(
        "{cert}\n\n\
         # Cursor Project Rules — {repo}\n\n\
         You are working on `{repo}` ({lang}, {files} indexed files, license: `{license}`).\n\n\
         ## Core Constraints\n\
         - Follow the exact directory structure, module boundaries, and dependency graph below.\n\
         - Prefer targeted edits over broad rewrites; cite exact `file:line` paths when explaining changes.\n\
         - Never introduce hardcoded API keys, tokens, or secrets ({secrets} patterns were scrubbed locally).\n\
         - Run the native type-checker / build / test suite after every non-trivial change.\n\n\
         ## CodeAtlas Architecture Blueprint\n\n\
         {prompt}\n",
        cert = build_redaction_certificate(session),
        repo = session.repo_name,
        lang = session.language,
        files = session.file_count,
        license = session.source_license,
        secrets = session.secret_warnings,
        prompt = session.generated_prompt
    )
}

fn build_claude_md(session: &SessionRecord) -> String {
    format!(
        "{cert}\n\n\
         # CLAUDE.md — {repo}\n\n\
         ## Project Overview\n\
         - **Repository:** `{repo}` (`{url}`)\n\
         - **Primary Language:** `{lang}`\n\
         - **Files Indexed:** `{files}`\n\
         - **Source License:** `{license}`\n\
         - **Local Secret Redactions:** `{secrets}`\n\n\
         ## Working Conventions for Claude Code\n\
         1. Read only the relevant files or query the CodeAtlas local MCP server (`search_symbols`, `get_file_slice`, `get_neighbors`) instead of loading the entire repository into context.\n\
         2. Keep edits minimal, typed, and aligned with existing dependencies and module boundaries.\n\
         3. Verify builds and tests before declaring any task complete.\n\n\
         ## Architecture Reference\n\n\
         {prompt}\n",
        cert = build_redaction_certificate(session),
        repo = session.repo_name,
        url = session.repo_url,
        lang = session.language,
        files = session.file_count,
        license = session.source_license,
        secrets = session.secret_warnings,
        prompt = session.generated_prompt
    )
}

pub fn export_session(session: &SessionRecord, format: &str) -> Result<ExportResult, String> {
    let dir = export_dir()?;
    let safe_name = sanitize_filename(&session.repo_name);
    let normalized = format.trim().to_ascii_lowercase();

    match normalized.as_str() {
        "markdown" | "md" => {
            let filename = format!("{safe_name}_gris_{}.md", session.id);
            let path = dir.join(&filename);
            let md = build_markdown(session);
            fs::write(&path, md.as_bytes())
                .map_err(|e| format!("Failed to write Markdown export: {e}"))?;
            Ok(ExportResult {
                success: true,
                filename,
                path: path.to_string_lossy().to_string(),
                format: "markdown".to_string(),
            })
        }
        "agents_md" | "agents" => {
            let filename = format!("{safe_name}_AGENTS.md");
            let path = dir.join(&filename);
            let content = build_agents_md(session);
            fs::write(&path, content.as_bytes())
                .map_err(|e| format!("Failed to write AGENTS.md export: {e}"))?;
            Ok(ExportResult {
                success: true,
                filename,
                path: path.to_string_lossy().to_string(),
                format: "agents_md".to_string(),
            })
        }
        "cursorrules" | "cursor" => {
            let filename = format!("{safe_name}.cursorrules");
            let path = dir.join(&filename);
            let content = build_cursorrules(session);
            fs::write(&path, content.as_bytes())
                .map_err(|e| format!("Failed to write .cursorrules export: {e}"))?;
            Ok(ExportResult {
                success: true,
                filename,
                path: path.to_string_lossy().to_string(),
                format: "cursorrules".to_string(),
            })
        }
        "claude_md" | "claude" => {
            let filename = format!("{safe_name}_CLAUDE.md");
            let path = dir.join(&filename);
            let content = build_claude_md(session);
            fs::write(&path, content.as_bytes())
                .map_err(|e| format!("Failed to write CLAUDE.md export: {e}"))?;
            Ok(ExportResult {
                success: true,
                filename,
                path: path.to_string_lossy().to_string(),
                format: "claude_md".to_string(),
            })
        }
        "pdf" => {
            let filename = format!("{safe_name}_gris_{}.pdf", session.id);
            let path = dir.join(&filename);
            let bytes = build_pdf_bytes(session);
            fs::write(&path, &bytes).map_err(|e| format!("Failed to write PDF export: {e}"))?;
            Ok(ExportResult {
                success: true,
                filename,
                path: path.to_string_lossy().to_string(),
                format: "pdf".to_string(),
            })
        }
        other => Err(format!(
            "Unsupported export format '{other}'. Use 'pdf', 'markdown', 'agents_md', 'cursorrules', or 'claude_md'."
        )),
    }
}
