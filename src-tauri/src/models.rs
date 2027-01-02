use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    pub letter: String,        // e.g. "D:"
    pub label: String,         // e.g. "PIONEER BD-RW BDR-XD08"
    pub vendor: String,        // e.g. "PIONEER"
    pub product: String,       // e.g. "BD-RW BDR-XD08"
    pub firmware: String,      // e.g. "1.02"
    pub serial_number: String, // e.g. "ABC123456"
    pub bus_type: String,      // e.g. "USB", "SATA", "ATAPI"
    pub loading_mechanism: String, // e.g. "トレイ式", "スロットイン"
    pub buffer_kb: u32,        // Drive cache buffer in KB (e.g. 4096)
    pub max_read_speed_kbps: u32,
    pub max_read_speed_x: u32,
    pub current_read_speed_x: u32,
    pub cdda_supported: Option<bool>,
    pub accurate_stream: Option<bool>,
    pub c2_pointers: Option<bool>,
    pub rw_subchannel: Option<bool>,
    pub isrc_supported: Option<bool>,
    pub upc_supported: Option<bool>,
    #[serde(default)]
    pub multi_session_supported: Option<bool>,
    #[serde(default)]
    pub cd_text_supported: Option<bool>,
    #[serde(default)]
    pub full_toc_supported: Option<bool>,
    pub current_media: String, // e.g. "CD-ROM (音楽CD)", "CD-R", "メディア未挿入"
    pub supported_media: Vec<String>,
    pub has_audio_cd: bool,
    pub track_count: u8,
    pub read_offset: i32,
    pub offset_verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdTrackToc {
    pub track_number: u8,
    pub start_lba: u32,
    pub length_sectors: u32,
    pub duration_sec: u32,
    pub duration_str: String,
    pub is_audio: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdTocInfo {
    pub drive_letter: String,
    pub drive_label: String,
    pub read_offset: i32,
    pub offset_verified: bool,
    pub cddb_disc_id: String,
    pub mb_disc_id: String,
    pub ar_id1: u32,
    pub ar_id2: u32,
    pub total_duration_sec: u32,
    pub leadout_lba: u32,
    #[serde(default)]
    pub is_multisession: bool,
    #[serde(default)]
    pub session_count: u8,
    #[serde(default)]
    pub data_track_count: u8,
    #[serde(default)]
    pub disc_type_label: String, // "Audio CD (CD-DA)" | "CD-Extra / マルチセッション" | "Mixed Mode CD (データ併載)"
    pub tracks: Vec<CdTrackToc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataTrack {
    pub num: String,
    pub title: String,
    pub artist: String,
    pub composer: String,
    #[serde(default)]
    pub lyricist: String,
    #[serde(default)]
    pub arranger: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub publisher: String,
    pub title_sort: String,
    pub duration: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataCandidate {
    pub source: String, // "musicbrainz" | "freedb_jp" | "gnudb" | "itunes"
    pub source_label: String,
    pub confidence: u8,
    pub release_id: String,
    #[serde(default)]
    pub release_group_id: Option<String>,
    pub album: String,
    pub album_artist: String,
    pub artist_sort: String,
    pub album_sort: String,
    pub year: String,
    pub genre: String,
    pub disc: String,
    pub catalog: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub comment: String,
    pub cover_url: Option<String>,
    pub tracks: Vec<MetadataTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverCandidate {
    pub source: String,
    pub label: String,
    pub url: String,
    #[serde(default)]
    pub fallback_url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteTrack {
    pub id: String,
    pub file_path: String,
    pub folder: String,
    pub filename: String,
    pub spec: String,
    pub tag_format: String,
    pub album: String,
    pub album_artist: String,
    pub artist_sort: String,
    pub album_sort: String,
    pub year: String,
    pub genre: String,
    pub disc: String,
    pub catalog: String,
    pub num: String,
    pub title: String,
    pub artist: String,
    pub composer: String,
    pub title_sort: String,
    pub comment: String,
    pub publisher: String,
    pub bpm: String,
    pub lyricist: String,
    pub arranger: String,
    pub grouping: String,
    pub lyrics: String,
    pub duration: String,
    pub cover_data_url: Option<String>,
    pub cover_info: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteSaveItem {
    pub id: String,
    pub original_path: String,
    pub new_filename: String,
    pub album: String,
    pub album_artist: String,
    pub artist_sort: String,
    pub album_sort: String,
    pub year: String,
    pub genre: String,
    pub disc: String,
    pub catalog: String,
    pub num: String,
    pub title: String,
    pub artist: String,
    pub composer: String,
    pub title_sort: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub bpm: String,
    #[serde(default)]
    pub lyricist: String,
    #[serde(default)]
    pub arranger: String,
    #[serde(default)]
    pub grouping: String,
    #[serde(default)]
    pub lyrics: String,
    #[serde(default)]
    pub id3_version: Option<String>, // "keep" | "id3v23" | "id3v24"
    pub cover_data_url: Option<String>,
    pub cover_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteSaveResult {
    pub id: String,
    pub ok: bool,
    pub new_path: String,
    pub tag_format: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EncoderPreset {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub extension: String,
    pub executable: String,
    pub args: Vec<String>,
    pub lossless: bool,
    pub builtin: bool,
    pub description: String,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub resolved_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipTrackInput {
    pub track_number: u8,
    pub start_lba: u32,
    pub length_sectors: u32,
    pub num: String,
    pub title: String,
    pub artist: String,
    pub composer: String,
    pub title_sort: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub bpm: String,
    #[serde(default)]
    pub lyricist: String,
    #[serde(default)]
    pub arranger: String,
    #[serde(default)]
    pub grouping: String,
    #[serde(default)]
    pub lyrics: String,
    pub duration: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipRequest {
    pub drive_letter: String,
    pub drive_label: String,
    pub read_offset: i32,
    pub cddb_disc_id: String,
    pub ar_id1: u32,
    pub ar_id2: u32,
    pub total_tracks_on_disc: u8,
    #[serde(default)]
    pub disc_leadout_lba: u32,
    pub codec_id: String,
    pub threads: u8,
    pub output_base_dir: String,
    pub path_pattern: String,
    pub write_cue: bool,
    pub accurate_rip: bool,
    pub auto_eject: bool,
    pub save_folder_jpg: bool,
    pub cover_max_dim: u32,
    #[serde(default = "default_existing_policy")]
    pub existing_policy: String, // "skip" | "overwrite"
    #[serde(default)]
    pub id3_version: Option<String>, // "id3v23" | "id3v24" | "keep"
    #[serde(default)]
    pub add_replay_gain: bool, // Default false! Metadata-only Vorbis Comment via metaflac
    #[serde(default)]
    pub multi_disc_mode: String, // "normal" | "subfolder" | "prefix"
    pub album: String,
    pub album_artist: String,
    pub artist_sort: String,
    pub album_sort: String,
    pub year: String,
    pub genre: String,
    pub disc: String,
    pub catalog: String,
    pub cover_data_url: Option<String>,
    pub tracks: Vec<RipTrackInput>,
}

fn default_existing_policy() -> String {
    "skip".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveMediaState {
    pub has_audio_cd: bool,
    pub track_count: u8,
    pub cddb_disc_id: String,
    #[serde(default)]
    pub media_present: bool,
    #[serde(default)]
    pub media_profile: String,
    #[serde(default)]
    pub disc_category: String,
    #[serde(default)]
    pub disc_label: String,
    #[serde(default)]
    pub volume_label: String,
    #[serde(default)]
    pub media_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscTrackEntry {
    pub track_number: u8,
    pub session: u8,
    pub kind: String, // "audio" | "data"
    pub start_lba: u32,
    pub end_lba: u32,
    pub length_sectors: u32,
    pub start_msf: String,
    pub duration_str: String,
    pub size_mb: f64,
    pub pre_emphasis: bool,
    pub copy_permitted: bool,
    pub four_channel: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscInspectionResult {
    pub drive_letter: String,
    pub drive_label: String,
    pub media_present: bool,
    pub is_audio_rippable: bool,
    pub media_profile: String,
    pub media_family: String, // "CD" | "DVD" | "Blu-ray" | "None" | "Unknown"
    pub disc_category: String,
    pub disc_title: String,
    pub disc_explanation: String,
    pub disc_status: String,
    pub erasable: Option<bool>,
    pub session_count: u8,
    pub audio_track_count: u8,
    pub data_track_count: u8,
    pub total_duration_str: String,
    pub total_capacity_bytes: u64,
    pub used_bytes: u64,
    pub mcn_upc: Option<String>,
    pub has_cd_text: bool,
    pub cd_text_title: Option<String>,
    pub cd_text_performer: Option<String>,
    pub cddb_disc_id: Option<String>,
    pub mb_disc_id: Option<String>,
    pub ar_id1: Option<u32>,
    pub ar_id2: Option<u32>,
    pub atip_manufacturer: Option<String>,
    pub atip_lead_in: Option<String>,
    pub atip_disc_type: Option<String>,
    pub volume_label: Option<String>,
    pub file_system: Option<String>,
    pub detected_features: Vec<String>,
    pub root_entries: Vec<String>,
    pub tracks: Vec<DiscTrackEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OffsetCalibrationResult {
    pub drive_label: String,
    pub detected_offset: i32,
    pub current_offset: i32,
    pub matched_tracks: usize,
    pub checked_tracks: usize,
    pub confidence: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipHistoryTrack {
    pub track_number: u8,
    pub num: String,
    pub title: String,
    pub artist: String,
    pub ar_status: String,
    pub ar_text: String,
    pub verify_status: String,
    pub verify_text: String,
    pub ratio: String,
    pub output_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipHistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub album: String,
    pub album_artist: String,
    pub disc: String,
    pub cddb_disc_id: String,
    pub drive_label: String,
    pub read_offset: i32,
    pub codec_name: String,
    pub output_dir: String,
    pub cue_path: Option<String>,
    pub completed_tracks: usize,
    pub skipped_tracks: usize,
    pub accurate_count: usize,
    pub mismatch_count: usize,
    pub unregistered_count: usize,
    pub verify_ok_count: usize,
    pub replay_gain_applied: bool,
    pub tracks: Vec<RipHistoryTrack>,
    pub log_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipProgressEvent {
    pub track_number: u8,
    pub status: String, // "reading" | "retry" | "encoding" | "done" | "skipped" | "error"
    pub progress: u8,
    pub speed: String,
    pub ratio: String,
    pub ar_status: String,     // "" | "accurate" | "unregistered" | "mismatch" | "disabled"
    pub ar_text: String,
    pub verify_status: String, // "" | "ok" | "fail" | "na"
    pub verify_text: String,
    pub output_path: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipCompleteResult {
    pub output_dir: String,
    pub log_text: String,
    pub cue_path: Option<String>,
    pub completed_tracks: usize,
    pub skipped_tracks: usize,
    pub ejected: bool,
    #[serde(default)]
    pub replay_gain_applied: bool,
    #[serde(default)]
    pub history_entry: Option<RipHistoryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingFileCheckTrack {
    pub track_number: u8,
    pub num: String,
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingFileCheckRequest {
    pub output_base_dir: String,
    pub path_pattern: String,
    pub extension: String,
    pub album: String,
    pub album_artist: String,
    pub year: String,
    #[serde(default)]
    pub disc: String,
    #[serde(default)]
    pub multi_disc_mode: String,
    pub tracks: Vec<ExistingFileCheckTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExistingFileCheckResult {
    pub track_number: u8,
    pub exists: bool,
    pub file_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioVerifyResult {
    pub id: String,
    pub file_path: String,
    pub status: String, // "ok" | "fail" | "unsupported"
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CdPreviewResult {
    pub wav_path: String,
    pub duration_sec: u32,
    pub is_partial: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResizedImageResult {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoCoverResult {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub auth_required: bool,
    pub release_url: String,
    pub release_notes: String,
    pub published_at: String,
    pub asset_name: Option<String>,
    pub asset_api_url: Option<String>,
    pub download_url: Option<String>,
    pub asset_size: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstallRequest {
    pub asset_name: String,
    pub asset_api_url: Option<String>,
    pub download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub downloaded: u64,
    pub total: u64,
    pub percent: u8,
    pub stage: String, // "downloading" | "launching"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdaterConfigStatus {
    pub has_token: bool,
    pub repo: String,
}
