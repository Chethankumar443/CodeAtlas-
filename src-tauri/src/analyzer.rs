use crate::code_graph::IndexedFile;
use crate::secrets::{scrub_secrets_with_lines, RedactionItem};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageStat {
    pub name: String,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DependencyItem {
    pub name: String,
    pub version: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoSummary {
    pub repo_name: String,
    pub branch: String,
    pub file_count: i64,
    pub total_lines: i64,
    pub primary_language: String,
    pub languages: Vec<LanguageStat>,
    pub source_license: String,
    pub secret_warnings: i64,
    pub redactions: Vec<RedactionItem>,
    pub dependencies: Vec<DependencyItem>,
    pub estimated_tokens: usize,
    pub file_tree: Vec<String>,
    pub digest: String,
    pub indexed_files: Vec<IndexedFile>,
}

fn detect_language(path: &str) -> Option<&'static str> {
    let ext = Path::new(path).extension()?.to_str()?.to_lowercase();
    match ext.as_str() {
        "rs" => Some("Rust"),
        "py" => Some("Python"),
        "ts" | "tsx" => Some("TypeScript"),
        "js" | "jsx" | "mjs" => Some("JavaScript"),
        "go" => Some("Go"),
        "java" => Some("Java"),
        "cs" => Some("C#"),
        "cpp" | "cc" | "h" | "hpp" => Some("C++"),
        "rb" => Some("Ruby"),
        "php" => Some("PHP"),
        "css" | "scss" => Some("CSS"),
        "html" => Some("HTML"),
        _ => None,
    }
}

fn extract_dependencies(rel: &str, content: &str, out: &mut Vec<DependencyItem>) {
    if out.len() >= 80 {
        return;
    }
    let file_name = Path::new(rel)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");

    match file_name {
        "package.json" => {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(content) {
                for section in ["dependencies", "devDependencies"] {
                    if let Some(obj) = json.get(section).and_then(|v| v.as_object()) {
                        for (k, v) in obj {
                            if out.len() >= 80 {
                                break;
                            }
                            out.push(DependencyItem {
                                name: k.clone(),
                                version: v.as_str().unwrap_or("*").to_string(),
                                source: format!("package.json ({})", section),
                            });
                        }
                    }
                }
            }
        }
        "Cargo.toml" => {
            let mut in_deps = false;
            for line in content.lines() {
                let t = line.trim();
                if t.starts_with('[') {
                    in_deps = t == "[dependencies]" || t == "[dev-dependencies]";
                    continue;
                }
                if in_deps && !t.is_empty() && !t.starts_with('#') {
                    if let Some((name, rest)) = t.split_once('=') {
                        if out.len() >= 80 {
                            break;
                        }
                        let ver = rest.trim().trim_matches('"').to_string();
                        out.push(DependencyItem {
                            name: name.trim().to_string(),
                            version: if ver.len() > 36 {
                                format!("{}…", &ver[..36])
                            } else {
                                ver
                            },
                            source: "Cargo.toml".into(),
                        });
                    }
                }
            }
        }
        "requirements.txt" => {
            for line in content.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') || t.starts_with('-') {
                    continue;
                }
                if out.len() >= 80 {
                    break;
                }
                let (name, ver) = if let Some((n, v)) = t.split_once("==") {
                    (n, format!("=={}", v))
                } else if let Some((n, v)) = t.split_once(">=") {
                    (n, format!(">={}", v))
                } else {
                    (t, "*".to_string())
                };
                out.push(DependencyItem {
                    name: name.trim().to_string(),
                    version: ver.trim().to_string(),
                    source: "requirements.txt".into(),
                });
            }
        }
        "go.mod" => {
            let mut in_req = false;
            for line in content.lines() {
                let t = line.trim();
                if t.starts_with("require (") {
                    in_req = true;
                    continue;
                }
                if in_req && t == ")" {
                    in_req = false;
                    continue;
                }
                let candidate = if in_req {
                    Some(t)
                } else {
                    t.strip_prefix("require ")
                };
                if let Some(c) = candidate {
                    let parts: Vec<&str> = c.split_whitespace().collect();
                    if parts.len() >= 2 && !parts[0].starts_with("//") {
                        if out.len() >= 80 {
                            break;
                        }
                        out.push(DependencyItem {
                            name: parts[0].to_string(),
                            version: parts[1].to_string(),
                            source: "go.mod".into(),
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn parse_github_url(url: &str) -> Result<(String, String), String> {
    let cleaned = url.trim().trim_end_matches('/').trim_end_matches(".git");
    let parts: Vec<&str> = cleaned.split('/').collect();
    if parts.len() < 5 || !cleaned.contains("github.com") {
        return Err("Invalid GitHub URL. Expected https://github.com/owner/repository".into());
    }
    Ok((parts[3].to_string(), parts[4].to_string()))
}

pub async fn download_and_analyze(
    url: &str,
    github_token: Option<&str>,
    token_budget: usize,
) -> Result<RepoSummary, String> {
    let (owner, repo) = parse_github_url(url)?;
    let repo_name = format!("{}/{}", owner, repo);

    let client = reqwest::Client::builder()
        .user_agent("GRIS-Rust-Desktop/2.0")
        .build()
        .map_err(|e| e.to_string())?;

    let mut meta_req = client.get(format!("https://api.github.com/repos/{}/{}", owner, repo));
    if let Some(tok) = github_token {
        if !tok.is_empty() {
            meta_req = meta_req.bearer_auth(tok);
        }
    }

    let mut branch = "main".to_string();
    let mut license = "Unknown".to_string();
    if let Ok(resp) = meta_req.send().await {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if let Some(b) = json.get("default_branch").and_then(|v| v.as_str()) {
                branch = b.to_string();
            }
            if let Some(spdx) = json
                .get("license")
                .and_then(|l| l.get("spdx_id"))
                .and_then(|v| v.as_str())
            {
                license = spdx.to_string();
            }
        }
    }

    let zip_url = format!(
        "https://codeload.github.com/{}/{}/zip/refs/heads/{}",
        owner, repo, branch
    );
    let mut zip_req = client.get(&zip_url);
    if let Some(tok) = github_token {
        if !tok.is_empty() {
            zip_req = zip_req.bearer_auth(tok);
        }
    }

    let bytes = zip_req
        .send()
        .await
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| format!("Failed to download repository archive: {}", e))?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;

    let max_digest_chars = token_budget.clamp(2_000, 128_000) * 4;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut lang_counts: HashMap<String, usize> = HashMap::new();
    let mut file_tree: Vec<String> = Vec::new();
    let mut digest_parts: Vec<String> = Vec::new();
    let mut digest_chars = 0usize;
    let mut redactions: Vec<RedactionItem> = Vec::new();
    let mut dependencies: Vec<DependencyItem> = Vec::new();
    let mut indexed_files: Vec<IndexedFile> = Vec::new();
    let mut total_lines = 0i64;
    let mut secret_warnings = 0i64;
    let mut file_count = 0i64;

    for i in 0..archive.len() {
        let mut file = match archive.by_index(i) {
            Ok(f) => f,
            Err(_) => continue,
        };
        if file.is_dir() {
            continue;
        }
        let raw_name = file.name().to_string();
        let rel = raw_name
            .split_once('/')
            .map(|(_, rest)| rest)
            .unwrap_or(&raw_name);
        if rel.is_empty()
            || rel.contains("node_modules/")
            || rel.contains("/target/")
            || rel.contains(".git/")
            || rel.ends_with(".lock")
        {
            continue;
        }

        file_count += 1;
        if file_tree.len() < 180 {
            file_tree.push(rel.to_string());
        }

        let detected_lang = detect_language(rel);
        if let Some(lang) = detected_lang {
            *lang_counts.entry(lang.to_string()).or_insert(0) += 1;
        }

        if file.size() < 80_000 {
            let mut content = String::new();
            if file.read_to_string(&mut content).is_ok() {
                total_lines += content.lines().count() as i64;
                extract_dependencies(rel, &content, &mut dependencies);

                let (scrubbed, found, mut items) = scrub_secrets_with_lines(rel, &content);
                secret_warnings += found as i64;
                if redactions.len() < 120 {
                    redactions.append(&mut items);
                }

                if indexed_files.len() < 350 && scrubbed.len() <= 60_000 {
                    if let Some(lang) = detected_lang {
                        indexed_files.push(IndexedFile {
                            path: rel.to_string(),
                            language: lang.to_string(),
                            content: scrubbed.clone(),
                        });
                    }
                }

                let is_manifest = rel.ends_with("Cargo.toml")
                    || rel.ends_with("package.json")
                    || rel.ends_with("pyproject.toml")
                    || rel.ends_with("go.mod")
                    || rel.ends_with("README.md");
                if (is_manifest || detected_lang.is_some()) && digest_chars < max_digest_chars {
                    let per_file_cap = if is_manifest { 2400 } else { 1400 };
                    let remaining = max_digest_chars.saturating_sub(digest_chars);
                    let take_chars = per_file_cap.min(remaining);
                    if take_chars > 120 {
                        let snippet: String = scrubbed.chars().take(take_chars).collect();
                        let block = format!("### {}\n```\n{}\n```", rel, snippet);
                        digest_chars += block.len();
                        digest_parts.push(block);
                    }
                }
            }
        }
    }

    let digest = digest_parts.join("\n\n");
    let estimated_tokens = (digest.len() + file_tree.iter().map(|s| s.len() + 1).sum::<usize>()) / 4;

    let total_lang: usize = lang_counts.values().sum::<usize>().max(1);
    let mut languages: Vec<LanguageStat> = lang_counts
        .into_iter()
        .map(|(name, count)| LanguageStat {
            name,
            percentage: ((count as f64 / total_lang as f64) * 1000.0).round() / 10.0,
        })
        .collect();
    languages.sort_by(|a, b| b.percentage.partial_cmp(&a.percentage).unwrap_or(std::cmp::Ordering::Equal));
    let primary_language = languages
        .first()
        .map(|l| l.name.clone())
        .unwrap_or_else(|| "Unknown".into());

    Ok(RepoSummary {
        repo_name,
        branch,
        file_count,
        total_lines,
        primary_language,
        languages,
        source_license: license,
        secret_warnings,
        redactions,
        dependencies,
        estimated_tokens,
        file_tree,
        digest,
        indexed_files,
    })
}

fn detect_local_branch(root: &Path) -> String {
    let head_path = root.join(".git").join("HEAD");
    if let Ok(head) = std::fs::read_to_string(head_path) {
        let trimmed = head.trim();
        if let Some(branch) = trimmed.strip_prefix("ref: refs/heads/") {
            if !branch.is_empty() {
                return branch.to_string();
            }
        }
    }
    "local".to_string()
}

fn detect_local_license(root: &Path) -> String {
    for candidate in ["LICENSE", "LICENSE.md", "LICENSE.txt", "COPYING"] {
        let p = root.join(candidate);
        if let Ok(text) = std::fs::read_to_string(p) {
            let head: String = text.chars().take(600).collect();
            let lower = head.to_lowercase();
            if lower.contains("apache license") {
                return "Apache-2.0".into();
            }
            if lower.contains("mit license") || lower.contains("permission is hereby granted, free of charge") {
                return "MIT".into();
            }
            if lower.contains("gnu general public license") {
                return "GPL-3.0".into();
            }
            if lower.contains("bsd 3-clause") {
                return "BSD-3-Clause".into();
            }
            if lower.contains("isc license") {
                return "ISC".into();
            }
            return "Custom".into();
        }
    }
    "Local".into()
}

pub fn analyze_local_directory(dir_path: &str, token_budget: usize) -> Result<RepoSummary, String> {
    let cleaned = dir_path.trim().trim_matches('"').trim_matches('\'');
    let root = Path::new(cleaned);
    if !root.exists() || !root.is_dir() {
        return Err(format!("Local folder not found: {}", cleaned));
    }

    let folder_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("workspace");
    let repo_name = format!("local/{}", folder_name);
    let branch = detect_local_branch(root);
    let license = detect_local_license(root);

    let max_digest_chars = token_budget.clamp(2_000, 128_000) * 4;
    let mut lang_counts: HashMap<String, usize> = HashMap::new();
    let mut file_tree: Vec<String> = Vec::new();
    let mut digest_parts: Vec<String> = Vec::new();
    let mut digest_chars = 0usize;
    let mut redactions: Vec<RedactionItem> = Vec::new();
    let mut dependencies: Vec<DependencyItem> = Vec::new();
    let mut indexed_files: Vec<IndexedFile> = Vec::new();
    let mut total_lines = 0i64;
    let mut secret_warnings = 0i64;
    let mut file_count = 0i64;

    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .max_filesize(Some(250_000))
        .build();

    for entry in walker.flatten() {
        if !entry.file_type().map(|ft| ft.is_file()).unwrap_or(false) {
            continue;
        }
        let path = entry.path();
        let rel_path = match path.strip_prefix(root) {
            Ok(p) => p,
            Err(_) => continue,
        };
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        if rel.is_empty()
            || rel.starts_with(".git/")
            || rel.contains("/.git/")
            || rel.contains("node_modules/")
            || rel.contains("/target/")
            || rel.starts_with("target/")
            || rel.ends_with(".lock")
        {
            continue;
        }

        file_count += 1;
        if file_tree.len() < 180 {
            file_tree.push(rel.clone());
        }

        let detected_lang = detect_language(&rel);
        if let Some(lang) = detected_lang {
            *lang_counts.entry(lang.to_string()).or_insert(0) += 1;
        }

        let file_size = entry.metadata().map(|m| m.len()).unwrap_or(u64::MAX);
        if file_size < 80_000 {
            if let Ok(content) = std::fs::read_to_string(path) {
                total_lines += content.lines().count() as i64;
                extract_dependencies(&rel, &content, &mut dependencies);

                let (scrubbed, found, mut items) = scrub_secrets_with_lines(&rel, &content);
                secret_warnings += found as i64;
                if redactions.len() < 120 {
                    redactions.append(&mut items);
                }

                if indexed_files.len() < 350 && scrubbed.len() <= 60_000 {
                    if let Some(lang) = detected_lang {
                        indexed_files.push(IndexedFile {
                            path: rel.clone(),
                            language: lang.to_string(),
                            content: scrubbed.clone(),
                        });
                    }
                }

                let is_manifest = rel.ends_with("Cargo.toml")
                    || rel.ends_with("package.json")
                    || rel.ends_with("pyproject.toml")
                    || rel.ends_with("go.mod")
                    || rel.ends_with("README.md");
                if (is_manifest || detected_lang.is_some()) && digest_chars < max_digest_chars {
                    let per_file_cap = if is_manifest { 2400 } else { 1400 };
                    let remaining = max_digest_chars.saturating_sub(digest_chars);
                    let take_chars = per_file_cap.min(remaining);
                    if take_chars > 120 {
                        let snippet: String = scrubbed.chars().take(take_chars).collect();
                        let block = format!("### {}\n```\n{}\n```", rel, snippet);
                        digest_chars += block.len();
                        digest_parts.push(block);
                    }
                }
            }
        }
    }

    if file_count == 0 {
        return Err("Selected folder contains no readable source files.".into());
    }

    let digest = digest_parts.join("\n\n");
    let estimated_tokens = (digest.len() + file_tree.iter().map(|s| s.len() + 1).sum::<usize>()) / 4;

    let total_lang: usize = lang_counts.values().sum::<usize>().max(1);
    let mut languages: Vec<LanguageStat> = lang_counts
        .into_iter()
        .map(|(name, count)| LanguageStat {
            name,
            percentage: ((count as f64 / total_lang as f64) * 1000.0).round() / 10.0,
        })
        .collect();
    languages.sort_by(|a, b| b.percentage.partial_cmp(&a.percentage).unwrap_or(std::cmp::Ordering::Equal));
    let primary_language = languages
        .first()
        .map(|l| l.name.clone())
        .unwrap_or_else(|| "Unknown".into());

    Ok(RepoSummary {
        repo_name,
        branch,
        file_count,
        total_lines,
        primary_language,
        languages,
        source_license: license,
        secret_warnings,
        redactions,
        dependencies,
        estimated_tokens,
        file_tree,
        digest,
        indexed_files,
    })
}
