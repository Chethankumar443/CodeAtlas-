use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const SERVICE_NAME: &str = "CodeAtlas";
const LEGACY_SERVICE_NAME: &str = "GitReverseDesktop";
const KEY_API_KEY: &str = "openai_api_key";
const KEY_GITHUB_TOKEN: &str = "github_token";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub provider_preset: String,
    pub base_url: String,
    pub model_id: String,
    pub theme: String,
    pub export_dir: String,
    pub daily_spend_limit_usd: f64,
    pub monthly_spend_limit_usd: f64,
    pub spend_limit_action: String,
    pub telemetry_enabled: bool,
    pub first_run_complete: bool,
    #[serde(default)]
    pub has_api_key: bool,
    #[serde(default)]
    pub has_github_token: bool,
    #[serde(default)]
    pub window_state: Option<WindowState>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let export_dir = dirs::document_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .to_string_lossy()
            .to_string();
        Self {
            provider_preset: "OpenAI".into(),
            base_url: "https://api.openai.com/v1".into(),
            model_id: "gpt-4o".into(),
            theme: "dark".into(),
            export_dir,
            daily_spend_limit_usd: 0.0,
            monthly_spend_limit_usd: 0.0,
            spend_limit_action: "warn".into(),
            telemetry_enabled: false,
            first_run_complete: false,
            has_api_key: false,
            has_github_token: false,
            window_state: None,
        }
    }
}

pub fn legacy_config_dir() -> PathBuf {
    let base = dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("GitReverse")
}

pub fn config_dir() -> PathBuf {
    let base = dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("CodeAtlas");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    let target = config_dir().join("codeatlas_config.json");
    if !target.exists() {
        let legacy = legacy_config_dir().join("git_reverse_config.json");
        if legacy.exists() {
            let _ = fs::copy(&legacy, &target);
        }
    }
    target
}

pub fn provider_base_url(preset: &str) -> Option<&'static str> {
    match preset {
        "OpenAI" => Some("https://api.openai.com/v1"),
        "OpenRouter" => Some("https://openrouter.ai/api/v1"),
        "Groq" => Some("https://api.groq.com/openai/v1"),
        "Gemini" => Some("https://generativelanguage.googleapis.com/v1beta/openai"),
        "DeepSeek" => Some("https://api.deepseek.com/v1"),
        "xAI" => Some("https://api.x.ai/v1"),
        "HuggingFace" => Some("https://router.huggingface.co/v1"),
        "Fireworks" => Some("https://api.fireworks.ai/inference/v1"),
        "Together" => Some("https://api.together.xyz/v1"),
        "Anthropic" => Some("https://api.anthropic.com/v1"),
        "Ollama" => Some("http://localhost:11434/v1"),
        _ => None,
    }
}

pub fn get_secret(key: &str) -> Option<String> {
    for service in [SERVICE_NAME, LEGACY_SERVICE_NAME] {
        if let Ok(entry) = keyring::Entry::new(service, key) {
            if let Ok(val) = entry.get_password() {
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

pub fn set_secret(key: &str, value: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(SERVICE_NAME, key).map_err(|e| e.to_string())?;
    if value.trim().is_empty() {
        let _ = entry.delete_credential();
    } else {
        entry.set_password(value.trim()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn get_api_key() -> Option<String> {
    get_secret(KEY_API_KEY)
}

pub fn set_api_key(value: &str) -> Result<(), String> {
    set_secret(KEY_API_KEY, value)
}

pub fn get_github_token() -> Option<String> {
    get_secret(KEY_GITHUB_TOKEN)
}

pub fn set_github_token(value: &str) -> Result<(), String> {
    set_secret(KEY_GITHUB_TOKEN, value)
}

pub fn load_config() -> AppConfig {
    let path = config_path();
    let mut cfg = if let Ok(raw) = fs::read_to_string(&path) {
        serde_json::from_str::<AppConfig>(&raw).unwrap_or_default()
    } else {
        AppConfig::default()
    };
    cfg.has_api_key = get_api_key().is_some();
    cfg.has_github_token = get_github_token().is_some();
    cfg
}

pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let path = config_path();
    let mut clean = cfg.clone();
    clean.has_api_key = false;
    clean.has_github_token = false;
    let json = serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}
