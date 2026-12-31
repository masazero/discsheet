use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizePlanItem {
    pub id: String,
    pub original_path: String,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeFilesRequest {
    pub items: Vec<OrganizePlanItem>,
    #[serde(default = "default_true")]
    pub move_sidecars: bool,
    #[serde(default = "default_true")]
    pub remove_empty_dirs: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeFileResult {
    pub id: String,
    pub ok: bool,
    pub original_path: String,
    pub new_path: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrganizeFilesResponse {
    pub results: Vec<OrganizeFileResult>,
    pub moved_count: usize,
    pub skipped_count: usize,
    pub sidecars_moved: usize,
    pub removed_dirs: usize,
}

fn move_file_safe(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("フォルダ作成失敗: {}", e))?;
    }
    if let Err(_rename_err) = std::fs::rename(src, dst) {
        // Cross-drive fallback: copy then remove
        std::fs::copy(src, dst).map_err(|e| format!("ファイルコピー失敗: {}", e))?;
        std::fs::remove_file(src).map_err(|e| format!("元ファイル削除失敗: {}", e))?;
    }
    Ok(())
}

pub fn organize_files_by_tags(req: OrganizeFilesRequest) -> OrganizeFilesResponse {
    let mut results = Vec::with_capacity(req.items.len());
    let mut moved_count = 0usize;
    let mut skipped_count = 0usize;
    let mut sidecars_moved = 0usize;
    let mut removed_dirs = 0usize;

    let mut source_dirs_to_target: HashMap<PathBuf, HashSet<PathBuf>> = HashMap::new();
    let mut candidate_empty_dirs: HashSet<PathBuf> = HashSet::new();

    for item in req.items {
        let src = PathBuf::from(&item.original_path);
        let dst = PathBuf::from(&item.target_path);

        if src == dst {
            skipped_count += 1;
            results.push(OrganizeFileResult {
                id: item.id,
                ok: true,
                original_path: item.original_path.clone(),
                new_path: item.original_path,
                error: None,
            });
            continue;
        }

        if !src.exists() {
            results.push(OrganizeFileResult {
                id: item.id,
                ok: false,
                original_path: item.original_path.clone(),
                new_path: item.original_path,
                error: Some("移動元ファイルが見つかりません".to_string()),
            });
            continue;
        }

        // Prevent accidental overwrite of a different existing file (case-insensitive check on Windows)
        let same_ci = src
            .to_string_lossy()
            .eq_ignore_ascii_case(&dst.to_string_lossy());
        if dst.exists() && !same_ci {
            results.push(OrganizeFileResult {
                id: item.id,
                ok: false,
                original_path: item.original_path.clone(),
                new_path: item.original_path,
                error: Some("移動先に同名ファイルが既に存在するためスキップしました".to_string()),
            });
            continue;
        }

        match move_file_safe(&src, &dst) {
            Ok(()) => {
                moved_count += 1;
                if let (Some(src_dir), Some(dst_dir)) = (src.parent(), dst.parent()) {
                    if src_dir != dst_dir {
                        source_dirs_to_target
                            .entry(src_dir.to_path_buf())
                            .or_default()
                            .insert(dst_dir.to_path_buf());
                        candidate_empty_dirs.insert(src_dir.to_path_buf());
                    }
                }
                results.push(OrganizeFileResult {
                    id: item.id,
                    ok: true,
                    original_path: item.original_path,
                    new_path: dst.to_string_lossy().to_string(),
                    error: None,
                });
            }
            Err(e) => {
                results.push(OrganizeFileResult {
                    id: item.id,
                    ok: false,
                    original_path: item.original_path.clone(),
                    new_path: item.original_path,
                    error: Some(e),
                });
            }
        }
    }

    // Move sidecar files (folder.jpg, cover.jpg, .cue, .log) when an entire source folder moved to one destination
    if req.move_sidecars {
        const SIDECAR_EXTS: &[&str] = &["jpg", "jpeg", "png", "cue", "log", "lrc"];
        for (src_dir, dst_dirs) in &source_dirs_to_target {
            if dst_dirs.len() != 1 {
                continue;
            }
            let Some(target_dir) = dst_dirs.iter().next() else {
                continue;
            };
            if let Ok(entries) = std::fs::read_dir(src_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if !p.is_file() {
                        continue;
                    }
                    let is_sidecar = p
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|ext| SIDECAR_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
                        .unwrap_or(false);
                    if is_sidecar {
                        if let Some(fname) = p.file_name() {
                            let dst_side = target_dir.join(fname);
                            if !dst_side.exists() && move_file_safe(&p, &dst_side).is_ok() {
                                sidecars_moved += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    // Clean up empty source directories (up to 2 ancestor levels, never removing root)
    if req.remove_empty_dirs {
        let mut dirs_vec: Vec<PathBuf> = candidate_empty_dirs.into_iter().collect();
        dirs_vec.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        for dir in dirs_vec {
            let mut cur = Some(dir);
            for _ in 0..3 {
                let Some(d) = cur else { break };
                if d.parent().is_none() {
                    break;
                }
                let is_empty = std::fs::read_dir(&d)
                    .map(|mut it| it.next().is_none())
                    .unwrap_or(false);
                if is_empty && std::fs::remove_dir(&d).is_ok() {
                    removed_dirs += 1;
                    cur = d.parent().map(|p| p.to_path_buf());
                } else {
                    break;
                }
            }
        }
    }

    OrganizeFilesResponse {
        results,
        moved_count,
        skipped_count,
        sidecars_moved,
        removed_dirs,
    }
}

/// Return existing file/folder paths passed as CLI startup arguments (e.g. from Windows Explorer right-click menu).
pub fn get_startup_open_paths() -> Vec<String> {
    std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .filter(|a| Path::new(a).exists())
        .collect()
}

#[cfg(windows)]
mod explorer_menu {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x08000000;
    const KEY_DIR: &str = r"HKCU\Software\Classes\Directory\shell\DiscSheet";
    const KEY_BG: &str = r"HKCU\Software\Classes\Directory\Background\shell\DiscSheet";

    pub fn is_enabled() -> bool {
        Command::new("reg")
            .args(["query", KEY_DIR])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn set_enabled(enabled: bool) -> Result<bool, String> {
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("実行ファイルパス取得失敗: {}", e))?;
            let exe_str = exe.to_string_lossy().to_string();
            let icon_val = format!("{},0", exe_str);
            let cmd_dir = format!("\"{}\" \"%1\"", exe_str);
            let cmd_bg = format!("\"{}\" \"%V\"", exe_str);

            for (base_key, cmd_val) in [(KEY_DIR, &cmd_dir), (KEY_BG, &cmd_bg)] {
                let st1 = Command::new("reg")
                    .args(["add", base_key, "/ve", "/t", "REG_SZ", "/d", "DiscSheet でタグ編集", "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status()
                    .map_err(|e| format!("レジストリ登録失敗: {}", e))?;
                if !st1.success() {
                    return Err("エクスプローラ右クリックメニューの登録に失敗しました".to_string());
                }
                let _ = Command::new("reg")
                    .args(["add", base_key, "/v", "Icon", "/t", "REG_SZ", "/d", &icon_val, "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
                let cmd_key = format!(r"{}\command", base_key);
                let st2 = Command::new("reg")
                    .args(["add", &cmd_key, "/ve", "/t", "REG_SZ", "/d", cmd_val, "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status()
                    .map_err(|e| format!("コマンド登録失敗: {}", e))?;
                if !st2.success() {
                    return Err("右クリックメニュー実行コマンドの登録に失敗しました".to_string());
                }
            }
            Ok(true)
        } else {
            for base_key in [KEY_DIR, KEY_BG] {
                let _ = Command::new("reg")
                    .args(["delete", base_key, "/f"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
            }
            Ok(false)
        }
    }
}

#[cfg(not(windows))]
mod explorer_menu {
    pub fn is_enabled() -> bool {
        false
    }

    pub fn set_enabled(_enabled: bool) -> Result<bool, String> {
        Ok(false)
    }
}

pub fn get_explorer_menu_status() -> bool {
    explorer_menu::is_enabled()
}

pub fn set_explorer_menu_enabled(enabled: bool) -> Result<bool, String> {
    explorer_menu::set_enabled(enabled)
}
