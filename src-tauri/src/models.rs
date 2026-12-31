use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    pub letter: String,        // e.g. "D:"
    pub label: String,         // e.g. "PIONEER BD-RW BDR-XD08"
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
    pub tracks: Vec<CdTrackToc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataTrack {
    pub num: String,
    pub title: String,
    pub artist: String,
    pub composer: String,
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
    pub cover_url: Option<String>,
    pub tracks: Vec<MetadataTrack>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverCandidate {
    pub source: String,
    pub label: String,
    pub url: String,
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
    pub cover_data_url: Option<String>,
    pub cover_changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SteSaveResult {
    pub id: String,
    pub ok: bool,
    pub new_path: String,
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
    pub codec_id: String,
    pub threads: u8,
    pub output_base_dir: String,
    pub path_pattern: String,
    pub write_cue: bool,
    pub accurate_rip: bool,
    pub auto_eject: bool,
    pub save_folder_jpg: bool,
    pub cover_max_dim: u32,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipProgressEvent {
    pub track_number: u8,
    pub status: String, // "reading" | "retry" | "encoding" | "done" | "error"
    pub progress: u8,
    pub speed: String,
    pub ratio: String,
    pub ar_text: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RipCompleteResult {
    pub output_dir: String,
    pub log_text: String,
    pub cue_path: Option<String>,
    pub completed_tracks: usize,
    pub ejected: bool,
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
