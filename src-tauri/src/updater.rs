use crate::models::{
    UpdateCheckResult, UpdateInstallRequest, UpdateProgressEvent, UpdaterConfigStatus,
};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

pub const GITHUB_REPO: &str = "masazero/discsheet";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoredUpdaterConfig {
    github_token: Option<String>,
}

fn config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DiscSheet")
        .join("updater.json")
}

fn load_stored_token() -> Option<String> {
    let text = std::fs::read_to_string(config_path()).ok()?;
    let cfg: StoredUpdaterConfig = serde_json::from_str(&text).ok()?;
    cfg.github_token
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn get_config_status() -> UpdaterConfigStatus {
    UpdaterConfigStatus {
        has_token: load_stored_token().is_some(),
        repo: GITHUB_REPO.to_string(),
    }
}

pub fn save_github_token(token: Option<String>) -> Result<UpdaterConfigStatus, String> {
    let p = config_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("設定フォルダ作成失敗: {}", e))?;
    }
    let cleaned = token.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let cfg = StoredUpdaterConfig {
        github_token: cleaned,
    };
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    std::fs::write(&p, json).map_err(|e| format!("設定保存失敗: {}", e))?;
    Ok(get_config_status())
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn parse_semver(ver: &str) -> (u32, u32, u32) {
    let clean = ver.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

fn build_client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .user_agent(format!("DiscSheet/{}", current_version()))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| e.to_string())
}

pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let cur = current_version();
    let token = load_stored_token();
    let client = build_client(10)?;
    let url = format!("https://api.github.com/repos/{}/releases/latest", GITHUB_REPO);

    let mut req = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");

    if let Some(ref tk) = token {
        req = req.header("Authorization", format!("Bearer {}", tk));
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("アップデート確認に接続できません: {}", e))?;

    let status = resp.status();
    if status.as_u16() == 404 || status.as_u16() == 401 || status.as_u16() == 403 {
        let msg = if token.is_some() {
            "GitHubリリースへアクセスできません（トークン権限に Contents: Read が必要です）"
        } else {
            "Privateリポジトリのため自動確認にはGitHubトークン（またはPublic化）が必要です"
        };
        return Ok(UpdateCheckResult {
            current_version: cur.clone(),
            latest_version: cur,
            has_update: false,
            auth_required: true,
            release_url: format!("https://github.com/{}/releases", GITHUB_REPO),
            release_notes: String::new(),
            published_at: String::new(),
            asset_name: None,
            asset_api_url: None,
            download_url: None,
            asset_size: 0,
            message: msg.to_string(),
        });
    }

    if !status.is_success() {
        return Err(format!("GitHub API エラー (HTTP {})", status));
    }

    let json: Value = resp
        .json()
        .await
        .map_err(|e| format!("リリース情報の解析に失敗: {}", e))?;

    let tag = json["tag_name"].as_str().unwrap_or("").trim().to_string();
    let latest_clean = tag.trim_start_matches(['v', 'V']).to_string();
    let has_update = parse_semver(&latest_clean) > parse_semver(&cur);
    let release_url = json["html_url"]
        .as_str()
        .unwrap_or(&format!("https://github.com/{}/releases", GITHUB_REPO))
        .to_string();
    let release_notes = json["body"].as_str().unwrap_or("").trim().to_string();
    let published_at = json["published_at"].as_str().unwrap_or("").to_string();

    let assets = json["assets"].as_array().cloned().unwrap_or_default();
    let chosen = assets
        .iter()
        .find(|a| {
            a["name"]
                .as_str()
                .map(|n| n.to_ascii_lowercase().ends_with("-setup.exe"))
                .unwrap_or(false)
        })
        .or_else(|| {
            assets.iter().find(|a| {
                a["name"]
                    .as_str()
                    .map(|n| n.to_ascii_lowercase().ends_with(".exe"))
                    .unwrap_or(false)
            })
        })
        .or_else(|| {
            assets.iter().find(|a| {
                a["name"]
                    .as_str()
                    .map(|n| n.to_ascii_lowercase().ends_with(".msi"))
                    .unwrap_or(false)
            })
        });

    let asset_name = chosen.and_then(|a| a["name"].as_str().map(|s| s.to_string()));
    let asset_api_url = chosen.and_then(|a| a["url"].as_str().map(|s| s.to_string()));
    let download_url = chosen.and_then(|a| a["browser_download_url"].as_str().map(|s| s.to_string()));
    let asset_size = chosen.and_then(|a| a["size"].as_u64()).unwrap_or(0);

    let message = if has_update {
        format!("新しいバージョン v{} が利用可能です", latest_clean)
    } else {
        format!("最新バージョン (v{}) を使用中です", cur)
    };

    Ok(UpdateCheckResult {
        current_version: cur,
        latest_version: if latest_clean.is_empty() {
            current_version()
        } else {
            latest_clean
        },
        has_update,
        auth_required: false,
        release_url,
        release_notes,
        published_at,
        asset_name,
        asset_api_url,
        download_url,
        asset_size,
        message,
    })
}

pub async fn download_and_install_update(
    app: AppHandle,
    req: UpdateInstallRequest,
) -> Result<(), String> {
    let token = load_stored_token();
    let client = build_client(180)?;

    let mut request = if let (Some(ref tk), Some(ref api_url)) = (&token, &req.asset_api_url) {
        client
            .get(api_url)
            .header("Accept", "application/octet-stream")
            .header("Authorization", format!("Bearer {}", tk))
            .header("X-GitHub-Api-Version", "2022-11-28")
    } else {
        client.get(&req.download_url)
    };

    // Keep GitHub-friendly accept header when downloading directly
    if token.is_none() {
        request = request.header("Accept", "application/octet-stream");
    }

    let mut resp = request
        .send()
        .await
        .map_err(|e| format!("アップデートのダウンロードに失敗: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("インストーラ取得失敗 (HTTP {})", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    let safe_name: String = req
        .asset_name
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' | '-' => c,
            _ => '_',
        })
        .collect();
    let filename = if safe_name.is_empty() {
        "DiscSheet-setup.exe".to_string()
    } else {
        safe_name
    };

    let update_dir = std::env::temp_dir().join("DiscSheet_Update");
    std::fs::create_dir_all(&update_dir)
        .map_err(|e| format!("一時フォルダ作成失敗: {}", e))?;
    let dest_path = update_dir.join(&filename);
    let mut file = std::fs::File::create(&dest_path)
        .map_err(|e| format!("ダウンロードファイル作成失敗: {}", e))?;

    let mut downloaded: u64 = 0;
    let mut last_pct: u8 = 255;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("ダウンロード中に通信エラー: {}", e))?
    {
        file.write_all(&chunk)
            .map_err(|e| format!("ファイル書き込み失敗: {}", e))?;
        downloaded += chunk.len() as u64;
        let pct = if total > 0 {
            ((downloaded as f64 / total as f64) * 100.0).min(100.0) as u8
        } else {
            0
        };
        if pct != last_pct {
            last_pct = pct;
            let _ = app.emit(
                "update-progress",
                UpdateProgressEvent {
                    downloaded,
                    total,
                    percent: pct,
                    stage: "downloading".to_string(),
                },
            );
        }
    }

    file.flush().map_err(|e| e.to_string())?;
    drop(file);

    let _ = app.emit(
        "update-progress",
        UpdateProgressEvent {
            downloaded,
            total: total.max(downloaded),
            percent: 100,
            stage: "launching".to_string(),
        },
    );

    // Launch downloaded Windows installer (NSIS .exe or MSI)
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".msi") {
        Command::new("msiexec")
            .args(["/i", &dest_path.to_string_lossy()])
            .spawn()
            .map_err(|e| format!("MSIインストーラ起動失敗: {}", e))?;
    } else {
        Command::new(&dest_path)
            .spawn()
            .map_err(|e| format!("インストーラ起動失敗: {}", e))?;
    }

    // Give the installer a moment to launch, then gracefully exit current app so files can be updated cleanly
    tokio::time::sleep(Duration::from_millis(450)).await;
    app.exit(0);

    Ok(())
}
