mod cdrom;
mod encoder;
mod metadata;
mod models;
mod offsets;
mod tags;

use models::{
    AutoCoverResult, CdTocInfo, CoverCandidate, DriveInfo, EncoderPreset, MetadataCandidate,
    ResizedImageResult, RipCompleteResult, RipRequest, SteSaveItem, SteSaveResult, SteTrack,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, State};

pub struct RipCancelState(pub Arc<AtomicBool>);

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
) -> Result<Vec<CoverCandidate>, String> {
    metadata::search_covers(&album, &artist, mb_release_id.as_deref()).await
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
async fn fetch_cover_resized(url: String, max_dim: u32) -> Result<ResizedImageResult, String> {
    metadata::download_and_resize_cover(&url, max_dim).await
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
            get_default_music_dir,
            get_encoders_dir,
            list_optical_drives,
            read_cd_toc,
            eject_optical_drive,
            lookup_cd_metadata,
            search_cd_metadata,
            search_album_covers,
            auto_fetch_cover,
            fetch_cover_resized,
            resize_cover_data_url,
            scan_music_folder,
            save_ste_tracks,
            list_encoders,
            start_cd_rip,
            cancel_cd_rip,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DiscSheet");
}
