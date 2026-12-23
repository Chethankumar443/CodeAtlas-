use crate::code_graph::get_neighbors;
use crate::database::get_session;
use crate::secrets::scrub_secrets_with_lines;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct ChangedFileEntry {
    pub path: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpactedModule {
    pub file: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BlastRadiusReport {
    pub session_id: i64,
    pub repo_name: String,
    pub diff_source: String,
    pub changed_files: Vec<ChangedFileEntry>,
    pub impacted_modules: Vec<ImpactedModule>,
    pub license_spdx: String,
    pub license_risk: String,
    pub license_note: String,
    pub secret_warnings_in_diff: usize,
}

pub fn classify_license_risk(raw_spdx: &str) -> (&'static str, &'static str) {
    let upper = raw_spdx.trim().to_ascii_uppercase();
    if upper.is_empty() || upper == "UNKNOWN" || upper == "NONE" || upper == "NOASSERTION" {
        return (
            "Unknown",
            "No recognized SPDX license detected — treat as all rights reserved until verified.",
        );
    }

    let copyleft_markers = [
        "AGPL", "GPL", "LGPL", "MPL", "EUPL", "SSPL", "CC-BY-SA", "CDDL", "EPL", "CPL", "OSL",
    ];
    if copyleft_markers.iter().any(|m| upper.contains(m)) {
        return (
            "Copyleft",
            "Copyleft or weak-copyleft terms detected — review redistribution and source-disclosure obligations.",
        );
    }

    let permissive_markers = [
        "MIT", "APACHE", "BSD", "ISC", "UNLICENSE", "0BSD", "ZLIB", "CC0", "WTFPL", "BOOST", "BSL",
    ];
    if permissive_markers.iter().any(|m| upper.contains(m)) {
        return (
            "Permissive",
            "Permissive SPDX license — generally safe for commercial and proprietary reuse with attribution.",
        );
    }

    (
        "Unknown",
        "Custom or uncommon license identifier — manually review LICENSE terms before reuse.",
    )
}

fn map_status_code(code: &str) -> String {
    let trimmed = code.trim();
    if trimmed.starts_with('A') {
        "Added".to_string()
    } else if trimmed.starts_with('M') {
        "Modified".to_string()
    } else if trimmed.starts_with('D') {
        "Deleted".to_string()
    } else if trimmed.starts_with('R') {
        "Renamed".to_string()
    } else if trimmed.starts_with('?') {
        "Untracked".to_string()
    } else {
        "Changed".to_string()
    }
}

fn run_git_cmd(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).to_string())
}

fn parse_porcelain_changes(raw: &str) -> Vec<ChangedFileEntry> {
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.len() < 4 {
            continue;
        }
        let code = &line[..2];
        let mut path = line[3..].trim().to_string();
        if let Some((_, rhs)) = path.split_once(" -> ") {
            path = rhs.trim().to_string();
        }
        let path = path.trim_matches('"').replace('\\', "/");
        if !path.is_empty() {
            out.push(ChangedFileEntry {
                path,
                status: map_status_code(code),
            });
        }
    }
    out
}

fn parse_name_status_changes(raw: &str) -> Vec<ChangedFileEntry> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        if parts.len() < 2 {
            continue;
        }
        let code = parts[0];
        let path = parts
            .last()
            .copied()
            .unwrap_or("")
            .trim()
            .replace('\\', "/");
        if !path.is_empty() {
            out.push(ChangedFileEntry {
                path,
                status: map_status_code(code),
            });
        }
    }
    out
}

pub fn compute_blast_radius(session_id: i64) -> Result<BlastRadiusReport, String> {
    let session = get_session(session_id)?
        .ok_or_else(|| format!("Session {session_id} not found"))?;

    let (license_risk, license_note) = classify_license_risk(&session.source_license);
    let mut diff_source = "graph_snapshot".to_string();
    let mut changed_files: Vec<ChangedFileEntry> = Vec::new();
    let mut secret_warnings_in_diff = session.secret_warnings.max(0) as usize;

    let candidate_dir = Path::new(&session.repo_url);
    if candidate_dir.is_dir() && candidate_dir.join(".git").exists() {
        let working_tree = run_git_cmd(candidate_dir, &["status", "--porcelain"])
            .map(|s| parse_porcelain_changes(&s))
            .unwrap_or_default();

        if !working_tree.is_empty() {
            diff_source = "working_tree".to_string();
            changed_files = working_tree;
            let diff_text = run_git_cmd(candidate_dir, &["diff", "--unified=0"]).unwrap_or_default();
            let capped: String = diff_text.chars().take(131_072).collect();
            let (_, count, _) = scrub_secrets_with_lines("working_tree.diff", &capped);
            secret_warnings_in_diff = count;
        } else if let Some(last_commit_raw) =
            run_git_cmd(candidate_dir, &["diff", "--name-status", "HEAD~1..HEAD"])
        {
            let parsed = parse_name_status_changes(&last_commit_raw);
            if !parsed.is_empty() {
                diff_source = "last_commit".to_string();
                changed_files = parsed;
                let diff_text =
                    run_git_cmd(candidate_dir, &["diff", "--unified=0", "HEAD~1..HEAD"])
                        .unwrap_or_default();
                let capped: String = diff_text.chars().take(131_072).collect();
                let (_, count, _) = scrub_secrets_with_lines("last_commit.diff", &capped);
                secret_warnings_in_diff = count;
            }
        }
    }

    let changed_set: HashSet<String> = changed_files
        .iter()
        .map(|f| f.path.to_ascii_lowercase())
        .collect();
    let mut seen_impacts: HashSet<(String, String)> = HashSet::new();
    let mut impacted_modules: Vec<ImpactedModule> = Vec::new();

    for entry in &changed_files {
        if let Ok((_, incoming)) = get_neighbors(session_id, &entry.path) {
            for edge in incoming {
                if changed_set.contains(&edge.from_file.to_ascii_lowercase()) {
                    continue;
                }
                let reason = format!("Imports '{}' (touched by {})", edge.to_module, entry.path);
                let key = (edge.from_file.clone(), reason.clone());
                if seen_impacts.insert(key) && impacted_modules.len() < 80 {
                    impacted_modules.push(ImpactedModule {
                        file: edge.from_file,
                        reason,
                    });
                }
            }
        }
    }

    Ok(BlastRadiusReport {
        session_id,
        repo_name: session.repo_name,
        diff_source,
        changed_files,
        impacted_modules,
        license_spdx: if session.source_license.trim().is_empty() {
            "unknown".to_string()
        } else {
            session.source_license
        },
        license_risk: license_risk.to_string(),
        license_note: license_note.to_string(),
        secret_warnings_in_diff,
    })
}
