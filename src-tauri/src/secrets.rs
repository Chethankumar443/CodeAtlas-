use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactionItem {
    pub file: String,
    pub line: usize,
    pub rule: String,
    pub preview: String,
}

fn patterns() -> &'static Vec<(&'static str, Regex)> {
    static PATTERNS: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let defs: Vec<(&'static str, &str)> = vec![
            ("openai_api_key", r"sk-[A-Za-z0-9]{20,}"),
            ("openrouter_key", r"sk-or-v1-[A-Za-z0-9]{32,}"),
            ("anthropic_key", r"sk-ant-[A-Za-z0-9\-_]{24,}"),
            ("groq_key", r"gsk_[A-Za-z0-9]{24,}"),
            ("github_pat", r"ghp_[A-Za-z0-9]{36}"),
            ("github_oauth", r"gho_[A-Za-z0-9]{36}"),
            ("github_fine_grained", r"github_pat_[A-Za-z0-9_]{30,}"),
            ("aws_access_key", r"AKIA[0-9A-Z]{16}"),
            ("google_api_key", r"AIza[0-9A-Za-z\-_]{35}"),
            ("slack_token", r"xox[baprs]-[0-9A-Za-z\-]{10,}"),
            ("stripe_secret", r"sk_live_[0-9A-Za-z]{24,}"),
            ("private_key_block", r"-----BEGIN (RSA |EC |OPENSSH |DSA )?PRIVATE KEY-----"),
            ("huggingface_token", r"hf_[A-Za-z0-9]{24,}"),
            ("twilio_sid", r"AC[a-f0-9]{32}"),
            ("sendgrid_key", r"SG\.[A-Za-z0-9\-_]{22}\.[A-Za-z0-9\-_]{43}"),
        ];
        defs.into_iter()
            .filter_map(|(name, pat)| Regex::new(pat).ok().map(|re| (name, re)))
            .collect()
    })
}

fn mask_match(matched: &str, rule: &str) -> String {
    let prefix: String = matched.chars().take(6).collect();
    format!("{}•••[REDACTED:{}]", prefix, rule)
}

pub fn scrub_secrets_with_lines(file: &str, input: &str) -> (String, usize, Vec<RedactionItem>) {
    let mut out_lines: Vec<String> = Vec::new();
    let mut total = 0usize;
    let mut findings: Vec<RedactionItem> = Vec::new();

    for (idx, line) in input.lines().enumerate() {
        let mut current = line.to_string();
        for (name, re) in patterns() {
            let matches: Vec<String> = re
                .find_iter(&current)
                .map(|m| m.as_str().to_string())
                .collect();
            if !matches.is_empty() {
                total += matches.len();
                for m in matches {
                    if findings.len() < 120 {
                        findings.push(RedactionItem {
                            file: file.to_string(),
                            line: idx + 1,
                            rule: (*name).to_string(),
                            preview: mask_match(&m, name),
                        });
                    }
                }
                current = re
                    .replace_all(&current, format!("[REDACTED:{}]", name))
                    .to_string();
            }
        }
        out_lines.push(current);
    }

    (out_lines.join("\n"), total, findings)
}
