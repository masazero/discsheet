mod cdrom;
mod encoder;
mod lyrics;
mod metadata;
mod models;
mod offsets;
mod organizer;
mod preview;
mod reading;
mod settings;
mod tags;
mod updater;

use lyrics::{LyricsFetchRequest, LyricsFetchResult};
use models::{
    AudioVerifyResult, AutoCoverResult, CdPreviewResult, CdTocInfo, CoverCandidate,
    DiscInspectionResult, DriveInfo, DriveMediaState, EncoderPreset, ExistingFileCheckRequest,
    ExistingFileCheckResult, MetadataCandidate, OffsetCalibrationResult, ResizedImageResult,
    RipCompleteResult, RipHistoryEntry, RipRequest, SteSaveItem, SteSaveResult, SteTrack,
    UpdateCheckResult, UpdateInstallRequest, UpdaterConfigStatus,
};
use organizer::{OrganizeFilesRequest, OrganizeFilesResponse};
use reading::{SortReadingRequest, SortReadingResult};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

pub struct RipCancelState(pub Arc<AtomicBool>);

#[tauri::command]
fn load_app_settings() -> Option<Value> {
    settings::load_settings()
}

#[tauri::command]
fn save_app_settings(settings_data: Value) -> Result<(), String> {
    settings::save_settings(settings_data)
}

#[tauri::command]
fn load_rip_history() -> Vec<RipHistoryEntry> {
    settings::load_rip_history()
}

#[tauri::command]
fn delete_rip_history_entry(id: String) -> Result<Vec<RipHistoryEntry>, String> {
    settings::delete_rip_history_entry(&id)
}

#[tauri::command]
fn clear_rip_history() -> Result<(), String> {
    settings::clear_rip_history()
}

#[tauri::command]
async fn calibrate_drive_offset(drive_letter: String) -> Result<OffsetCalibrationResult, String> {
    cdrom::calibrate_drive_offset(drive_letter).await
}

#[tauri::command]
async fn generate_sort_readings(request: SortReadingRequest) -> Result<Vec<SortReadingResult>, String> {
    reading::generate_sort_readings(request).await
}

#[tauri::command]
async fn fetch_lyrics_batch(request: LyricsFetchRequest) -> Result<Vec<LyricsFetchResult>, String> {
    lyrics::fetch_lyrics_batch(request).await
}

#[tauri::command]
fn scan_dropped_paths(paths: Vec<String>) -> Result<Vec<SteTrack>, String> {
    tags::scan_paths_tracks(paths)
}

#[tauri::command]
fn organize_files_by_tags(request: OrganizeFilesRequest) -> OrganizeFilesResponse {
    organizer::organize_files_by_tags(request)
}

#[tauri::command]
fn get_startup_open_paths() -> Vec<String> {
    organizer::get_startup_open_paths()
}

#[tauri::command]
fn get_explorer_menu_status() -> bool {
    organizer::get_explorer_menu_status()
}

#[tauri::command]
fn set_explorer_menu_enabled(enabled: bool) -> Result<bool, String> {
    organizer::set_explorer_menu_enabled(enabled)
}

#[tauri::command]
fn check_drive_media_state(drive_letter: String) -> DriveMediaState {
    cdrom::check_drive_media_state(&drive_letter)
}

#[tauri::command]
async fn inspect_optical_disc(drive_letter: String) -> Result<DiscInspectionResult, String> {
    tokio::task::spawn_blocking(move || cdrom::inspect_disc(&drive_letter))
        .await
        .map_err(|e| format!("ディスク素性調査タスク失敗: {}", e))?
}

#[tauri::command]
async fn apply_replay_gain_flac(app: AppHandle, paths: Vec<String>) -> Result<usize, String> {
    let pbufs: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    tokio::task::spawn_blocking(move || encoder::apply_replay_gain_flac(&app, &pbufs))
        .await
        .map_err(|e| format!("ReplayGain タスク失敗: {}", e))?
}

#[tauri::command]
fn get_app_version() -> String {
    updater::current_version()
}

#[tauri::command]
fn get_updater_config() -> UpdaterConfigStatus {
    updater::get_config_status()
}

#[tauri::command]
fn save_updater_token(token: Option<String>) -> Result<UpdaterConfigStatus, String> {
    updater::save_github_token(token)
}

#[tauri::command]
async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    updater::check_for_updates().await
}

#[tauri::command]
async fn download_and_install_update(
    app: AppHandle,
    request: UpdateInstallRequest,
) -> Result<(), String> {
    updater::download_and_install_update(app, request).await
}

#[tauri::command]
fn get_default_music_dir() -> String {
    dirs::audio_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| "C:\\Users\\Music".into()))
        .join("FLAC")
        .to_string_lossy()
        .to_string()
}

#[tauri::command]
fn get_encoders_dir() -> String {
    encoder::get_user_encoders_dir().to_string_lossy().to_string()
}

#[tauri::command]
fn list_optical_drives() -> Vec<DriveInfo> {
    cdrom::list_drives()
}

#[tauri::command]
fn read_cd_toc(drive_letter: String) -> Result<CdTocInfo, String> {
    cdrom::read_toc(&drive_letter)
}

#[tauri::command]
fn eject_optical_drive(drive_letter: String) -> Result<(), String> {
    cdrom::eject_drive(&drive_letter)
}

#[tauri::command]
async fn lookup_cd_metadata(toc: CdTocInfo) -> Vec<MetadataCandidate> {
    metadata::lookup_by_toc(&toc).await
}

#[tauri::command]
async fn search_cd_metadata(query: String) -> Result<Vec<MetadataCandidate>, String> {
    metadata::search_metadata(&query).await
}

#[tauri::command]
async fn search_album_covers(
    album: String,
    artist: String,
    mb_release_id: Option<String>,
    mb_release_group_id: Option<String>,
) -> Result<Vec<CoverCandidate>, String> {
    metadata::search_covers(
        &album,
        &artist,
        mb_release_id.as_deref(),
        mb_release_group_id.as_deref(),
    )
    .await
}

#[tauri::command]
async fn search_web_covers(query: String) -> Result<Vec<CoverCandidate>, String> {
    metadata::search_web_covers(&query).await
}

#[tauri::command]
async fn auto_fetch_cover(
    cover_url: Option<String>,
    mb_release_id: Option<String>,
    mb_release_group_id: Option<String>,
    album: String,
    artist: String,
    max_dim: u32,
) -> Result<Option<AutoCoverResult>, String> {
    metadata::auto_fetch_cover(
        cover_url.as_deref(),
        mb_release_id.as_deref(),
        mb_release_group_id.as_deref(),
        &album,
        &artist,
        max_dim,
    )
    .await
}

#[tauri::command]
async fn fetch_cover_resized(
    url: String,
    fallback_url: Option<String>,
    max_dim: u32,
) -> Result<ResizedImageResult, String> {
    metadata::download_and_resize_cover(&url, fallback_url.as_deref(), max_dim).await
}

#[tauri::command]
fn resize_cover_data_url(data_url: String, max_dim: u32) -> Result<ResizedImageResult, String> {
    let (bytes, _) = tags::decode_data_url(&data_url)?;
    tags::resize_image_bytes(&bytes, max_dim)
}

#[tauri::command]
fn scan_music_folder(folder_path: String) -> Result<Vec<SteTrack>, String> {
    tags::scan_folder_tracks(&folder_path)
}

#[tauri::command]
fn save_ste_tracks(items: Vec<SteSaveItem>, cover_max_dim: u32) -> Vec<SteSaveResult> {
    tags::save_ste_batch(items, cover_max_dim)
}

#[tauri::command]
fn list_encoders(app: AppHandle) -> Vec<EncoderPreset> {
    encoder::discover_encoders(&app)
}

#[tauri::command]
fn check_existing_rip_files(request: ExistingFileCheckRequest) -> Vec<ExistingFileCheckResult> {
    encoder::check_existing_files(request)
}

#[tauri::command]
async fn verify_audio_files(
    app: AppHandle,
    items: Vec<(String, String)>,
) -> Result<Vec<AudioVerifyResult>, String> {
    tokio::task::spawn_blocking(move || encoder::verify_audio_files(&app, items))
        .await
        .map_err(|e| format!("検証タスク実行失敗: {}", e))?
}

#[tauri::command]
fn get_cd_stream_url(drive_letter: String, start_lba: u32, length_sectors: u32) -> String {
    let port = preview::ensure_preview_server();
    let drv_enc = drive_letter.replace(':', "%3A");
    format!(
        "http://127.0.0.1:{}/cd?drive={}&lba={}&sectors={}",
        port, drv_enc, start_lba, length_sectors
    )
}

#[tauri::command]
async fn extract_cd_preview_wav(
    drive_letter: String,
    track_number: u8,
    start_lba: u32,
    length_sectors: u32,
    read_offset: i32,
    max_secs: Option<u32>,
) -> Result<CdPreviewResult, String> {
    let secs = max_secs.unwrap_or(60);
    tokio::task::spawn_blocking(move || {
        encoder::extract_cd_preview_wav(
            &drive_letter,
            track_number,
            start_lba,
            length_sectors,
            read_offset,
            secs,
        )
    })
    .await
    .map_err(|e| format!("CD試聴読込失敗: {}", e))?
}

#[tauri::command]
fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("無効なURLです".to_string());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("ブラウザを開けません: {}", e))
}

#[tauri::command]
async fn start_cd_rip(
    app: AppHandle,
    cancel_state: State<'_, RipCancelState>,
    request: RipRequest,
) -> Result<RipCompleteResult, String> {
    cancel_state.0.store(false, Ordering::Relaxed);
    encoder::run_rip_job(app, request, Arc::clone(&cancel_state.0)).await
}

#[tauri::command]
fn cancel_cd_rip(cancel_state: State<'_, RipCancelState>) {
    cancel_state.0.store(true, Ordering::Relaxed);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(RipCancelState(Arc::new(AtomicBool::new(false))))
        .invoke_handler(tauri::generate_handler![
            load_app_settings,
            save_app_settings,
            load_rip_history,
            delete_rip_history_entry,
            clear_rip_history,
            calibrate_drive_offset,
            generate_sort_readings,
            fetch_lyrics_batch,
            scan_dropped_paths,
            organize_files_by_tags,
            get_startup_open_paths,
            get_explorer_menu_status,
            set_explorer_menu_enabled,
            check_drive_media_state,
            inspect_optical_disc,
            apply_replay_gain_flac,
            get_app_version,
            get_updater_config,
            save_updater_token,
            check_for_updates,
            download_and_install_update,
            get_default_music_dir,
            get_encoders_dir,
            list_optical_drives,
            read_cd_toc,
            eject_optical_drive,
            lookup_cd_metadata,
            search_cd_metadata,
            search_album_covers,
            search_web_covers,
            auto_fetch_cover,
            fetch_cover_resized,
            resize_cover_data_url,
            scan_music_folder,
            save_ste_tracks,
            list_encoders,
            check_existing_rip_files,
            verify_audio_files,
            get_cd_stream_url,
            extract_cd_preview_wav,
            open_external_url,
            start_cd_rip,
            cancel_cd_rip,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DiscSheet");
}
