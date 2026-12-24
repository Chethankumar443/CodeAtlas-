use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const REPO_OWNER: &str = "Chethankumar443";
const REPO_NAME: &str = "CodeAtlas-";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub release_notes: String,
    pub asset_name: Option<String>,
    pub asset_download_url: Option<String>,
    pub published_at: Option<String>,
}

fn latest_release_api_url() -> String {
    format!("https://{}/repos/{}/{}/releases/latest", "api.github.com", REPO_OWNER, REPO_NAME)
}

fn releases_page_url() -> String {
    format!("https://{}/{}/{}/releases", "github.com", REPO_OWNER, REPO_NAME)
}

fn allowed_download_prefix() -> String {
    format!("https://{}/{}/{}/releases/download/", "github.com", REPO_OWNER, REPO_NAME)
}

fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let trimmed = raw
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V');
    let core = trimmed.split('-').next().unwrap_or(trimmed);
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    (major, minor, patch)
}

fn pick_platform_asset(assets: &[serde_json::Value]) -> (Option<String>, Option<String>) {
    let find_matching = |predicate: &dyn Fn(&str) -> bool| -> Option<(String, String)> {
        for asset in assets {
            let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let url = asset
                .get("browser_download_url")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !name.is_empty() && !url.is_empty() && predicate(&name.to_ascii_lowercase()) {
                return Some((name.to_string(), url.to_string()));
            }
        }
        None
    };

    #[cfg(target_os = "windows")]
    let found = find_matching(&|n| n.ends_with(".msi"))
        .or_else(|| find_matching(&|n| n == "codeatlas-desktop.exe"))
        .or_else(|| find_matching(&|n| n.ends_with(".exe") && !n.contains("-cli-")));

    #[cfg(target_os = "macos")]
    let found = find_matching(&|n| n.ends_with(".dmg"));

    #[cfg(target_os = "linux")]
    let found = find_matching(&|n| n.ends_with(".appimage"))
        .or_else(|| find_matching(&|n| n.ends_with(".deb")));

    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let found: Option<(String, String)> = None;

    match found {
        Some((name, url)) => (Some(name), Some(url)),
        None => (None, None),
    }
}

pub async fn check_for_update() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .user_agent(format!("CodeAtlas/{current}"))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(latest_release_api_url())
        .send()
        .await
        .map_err(|e| format!("Failed to check GitHub Releases: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub Releases returned HTTP {}", resp.status()));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid release response: {e}"))?;

    let latest_tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let fallback_url = releases_page_url();
    let release_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or(&fallback_url)
        .to_string();
    let release_notes = json
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(1200)
        .collect::<String>();
    let published_at = json
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let (asset_name, asset_download_url) = pick_platform_asset(&assets);

    let update_available =
        !latest_tag.is_empty() && parse_semver(&latest_tag) > parse_semver(&current);

    Ok(UpdateInfo {
        current_version: current,
        latest_version: latest_tag.trim_start_matches(['v', 'V']).to_string(),
        update_available,
        release_url,
        release_notes,
        asset_name,
        asset_download_url,
        published_at,
    })
}

fn safe_asset_filename(name: &str) -> Result<String, String> {
    let cleaned = PathBuf::from(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    if cleaned.is_empty() || cleaned.contains("..") {
        return Err("Invalid update asset filename.".into());
    }
    Ok(cleaned)
}

/// Downloads the verified GitHub Release installer into a temporary directory
/// and launches it. User data in `CodeAtlas/codeatlas.db`, `codeatlas_config.json`,
/// and OS Keyring credentials are never modified or removed.
pub async fn download_and_install_update(
    download_url: &str,
    asset_name: &str,
) -> Result<String, String> {
    if !download_url.starts_with(&allowed_download_prefix()) {
        return Err("Blocked untrusted download URL outside CodeAtlas GitHub Releases.".into());
    }
    let safe_name = safe_asset_filename(asset_name)?;
    let temp_dir = std::env::temp_dir().join("codeatlas-update");
    fs::create_dir_all(&temp_dir).map_err(|e| format!("Failed to create temp dir: {e}"))?;
    let target_path = temp_dir.join(&safe_name);

    let client = reqwest::Client::builder()
        .user_agent(format!("CodeAtlas/{}", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(180))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| format!("Failed to download update: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Update download failed with HTTP {}", resp.status()));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading update payload: {e}"))?;
    if bytes.is_empty() {
        return Err("Downloaded update file is empty.".into());
    }

    fs::write(&target_path, &bytes).map_err(|e| format!("Failed to save update file: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        let lower = safe_name.to_ascii_lowercase();
        if lower.ends_with(".msi") {
            Command::new("msiexec")
                .args(["/i", &target_path.to_string_lossy()])
                .spawn()
                .map_err(|e| format!("Failed to launch MSI installer: {e}"))?;
            return Ok(format!(
                "Downloaded {safe_name} and launched the Windows installer. Your SQLite history, indexed repos, and API keys remain intact."
            ));
        }
        if lower.ends_with(".exe") {
            if lower.contains("setup") || lower.contains("installer") {
                Command::new(&target_path)
                    .spawn()
                    .map_err(|e| format!("Failed to launch setup installer: {e}"))?;
                return Ok(format!(
                    "Downloaded {safe_name} and launched the setup installer. Your SQLite history, indexed repos, and API keys remain intact."
                ));
            }
            let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let pid = std::process::id();
            let script_path = temp_dir.join("apply-update.ps1");
            let script = format!(
                "Wait-Process -Id {pid} -ErrorAction SilentlyContinue\nStart-Sleep -Milliseconds 600\nCopy-Item -LiteralPath '{src}' -Destination '{dst}' -Force\nStart-Process -FilePath '{dst}'\n",
                src = target_path.to_string_lossy().replace('\'', "''"),
                dst = current_exe.to_string_lossy().replace('\'', "''"),
            );
            fs::write(&script_path, script)
                .map_err(|e| format!("Failed to prepare updater script: {e}"))?;
            Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-WindowStyle",
                    "Hidden",
                    "-File",
                    &script_path.to_string_lossy(),
                ])
                .spawn()
                .map_err(|e| format!("Failed to launch updater script: {e}"))?;
            return Ok(format!(
                "Downloaded {safe_name}. Close CodeAtlas to complete the automatic swap and relaunch—all history and API keys stay preserved."
            ));
        }
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&target_path)
            .spawn()
            .map_err(|e| format!("Failed to open DMG installer: {e}"))?;
        return Ok(format!(
            "Downloaded {safe_name} and opened it. Drag CodeAtlas into Applications—all local history and API keys stay preserved."
        ));
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        if safe_name.to_ascii_lowercase().ends_with(".appimage") {
            if let Ok(meta) = fs::metadata(&target_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(&target_path, perms);
            }
        }
        let _ = Command::new("xdg-open").arg(&temp_dir).spawn();
        return Ok(format!(
            "Downloaded {safe_name} to {}. Run or install it to upgrade—all local history and API keys stay preserved.",
            temp_dir.to_string_lossy()
        ));
    }

    #[allow(unreachable_code)]
    Ok(format!(
        "Downloaded {safe_name} to {}.",
        target_path.to_string_lossy()
    ))
}
