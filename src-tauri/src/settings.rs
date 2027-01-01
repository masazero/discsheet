use crate::models::RipHistoryEntry;
use serde_json::Value;
use std::path::PathBuf;

const MAX_RIP_HISTORY: usize = 200;

fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DiscSheet")
}

fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

fn rip_history_path() -> PathBuf {
    config_dir().join("rip_history.json")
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

pub fn load_rip_history() -> Vec<RipHistoryEntry> {
    let Ok(text) = std::fs::read_to_string(rip_history_path()) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<RipHistoryEntry>>(&text).unwrap_or_default()
}

fn write_rip_history(entries: &[RipHistoryEntry]) -> Result<(), String> {
    let p = rip_history_path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("履歴フォルダ作成失敗: {}", e))?;
    }
    let json = serde_json::to_string_pretty(entries).map_err(|e| e.to_string())?;
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, &json).map_err(|e| format!("履歴書き込み失敗: {}", e))?;
    if std::fs::rename(&tmp, &p).is_err() {
        std::fs::write(&p, json).map_err(|e| format!("履歴保存失敗: {}", e))?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn append_rip_history(entry: RipHistoryEntry) -> Result<Vec<RipHistoryEntry>, String> {
    let mut entries = load_rip_history();
    entries.insert(0, entry);
    if entries.len() > MAX_RIP_HISTORY {
        entries.truncate(MAX_RIP_HISTORY);
    }
    write_rip_history(&entries)?;
    Ok(entries)
}

pub fn delete_rip_history_entry(id: &str) -> Result<Vec<RipHistoryEntry>, String> {
    let mut entries = load_rip_history();
    entries.retain(|e| e.id != id);
    write_rip_history(&entries)?;
    Ok(entries)
}

pub fn clear_rip_history() -> Result<(), String> {
    write_rip_history(&[])
}
