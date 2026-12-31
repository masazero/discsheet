use serde_json::Value;
use std::path::PathBuf;

fn settings_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DiscSheet")
        .join("settings.json")
}

pub fn load_settings() -> Option<Value> {
    let text = std::fs::read_to_string(settings_path()).ok()?;
    serde_json::from_str::<Value>(&text).ok()
}

pub fn save_settings(settings: Value) -> Result<(), String> {
    let p = settings_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("設定フォルダ作成失敗: {}", e))?;
    }
    let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| format!("設定書き込み失敗: {}", e))?;
    if std::fs::rename(&tmp, &p).is_err() {
        std::fs::write(&p, json).map_err(|e| format!("設定保存失敗: {}", e))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}
