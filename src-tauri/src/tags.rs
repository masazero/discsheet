use crate::models::{ResizedImageResult, SteSaveItem, SteSaveResult, SteTrack};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const SUPPORTED_EXTS: &[&str] = &[
    "flac", "mp3", "m4a", "mp4", "aac", "opus", "ogg", "wav", "aiff", "aif", "wv", "ape", "mpc",
];

pub fn resize_image_bytes(raw: &[u8], max_dim: u32) -> Result<ResizedImageResult, String> {
    let img = image::load_from_memory(raw).map_err(|e| format!("画像の読み込みに失敗: {}", e))?;
    let orig_w = img.width();
    let orig_h = img.height();

    let resized = if max_dim > 0 && (orig_w > max_dim || orig_h > max_dim) {
        img.resize(max_dim, max_dim, FilterType::Lanczos3)
    } else {
        img
    };

    let out_w = resized.width();
    let out_h = resized.height();
    let rgb = resized.to_rgb8();
    let mut out_bytes = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out_bytes, 92);
    enc.encode_image(&rgb).map_err(|e| format!("JPEG変換失敗: {}", e))?;

    let b64 = STANDARD.encode(&out_bytes);
    Ok(ResizedImageResult {
        data_url: format!("data:image/jpeg;base64,{}", b64),
        width: out_w,
        height: out_h,
        original_width: orig_w,
        original_height: orig_h,
        bytes: out_bytes.len(),
    })
}

pub fn decode_data_url(data_url: &str) -> Result<(Vec<u8>, MimeType), String> {
    let (header, b64) = data_url
        .split_once(',')
        .ok_or_else(|| "無効な画像データURLです".to_string())?;
    let bytes = STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("画像デコード失敗: {}", e))?;
    let mime = if header.contains("image/png") {
        MimeType::Png
    } else {
        MimeType::Jpeg
    };
    Ok((bytes, mime))
}

pub fn scan_folder_tracks(folder_path: &str) -> Result<Vec<SteTrack>, String> {
    let root = Path::new(folder_path);
    if !root.exists() {
        return Err(format!("フォルダが見つかりません: {}", folder_path));
    }

    let mut files: Vec<PathBuf> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            p.extension()
                .and_then(|s| s.to_str())
                .map(|ext| SUPPORTED_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
                .unwrap_or(false)
        })
        .collect();

    files.sort();

    let mut tracks = Vec::with_capacity(files.len());
    for (idx, path) in files.iter().enumerate() {
        if let Ok(tr) = read_single_track(path, idx) {
            tracks.push(tr);
        }
    }
    Ok(tracks)
}

pub fn scan_paths_tracks(paths: Vec<String>) -> Result<Vec<SteTrack>, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    for raw in paths {
        let p = PathBuf::from(&raw);
        if !p.exists() {
            continue;
        }
        if p.is_file() {
            let ok_ext = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|ext| SUPPORTED_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
                .unwrap_or(false);
            if ok_ext && !files.contains(&p) {
                files.push(p);
            }
        } else if p.is_dir() {
            for entry in WalkDir::new(&p)
                .follow_links(false)
                .into_iter()
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
            {
                let fp = entry.into_path();
                let ok_ext = fp
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|ext| SUPPORTED_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
                    .unwrap_or(false);
                if ok_ext && !files.contains(&fp) {
                    files.push(fp);
                }
            }
        }
    }

    files.sort();
    let mut tracks = Vec::with_capacity(files.len());
    for (idx, path) in files.iter().enumerate() {
        if let Ok(tr) = read_single_track(path, idx) {
            tracks.push(tr);
        }
    }
    Ok(tracks)
}

fn detect_id3v2_version(path: &Path) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut hdr = [0u8; 12];
    let n = f.read(&mut hdr).ok()?;
    if n >= 5 && &hdr[0..3] == b"ID3" {
        return Some(format!("ID3v2.{}", hdr[3]));
    }

    // WAV (RIFF) or AIFF (FORM) embedded ID3 chunk detection
    if n >= 12 && (&hdr[0..4] == b"RIFF" || &hdr[0..4] == b"FORM") {
        let is_be = &hdr[0..4] == b"FORM";
        let mut pos: u64 = 12;
        for _ in 0..64 {
            if f.seek(SeekFrom::Start(pos)).is_err() {
                break;
            }
            let mut chdr = [0u8; 8];
            if f.read_exact(&mut chdr).is_err() {
                break;
            }
            let cid = &chdr[0..4];
            let csize = if is_be {
                u32::from_be_bytes([chdr[4], chdr[5], chdr[6], chdr[7]]) as u64
            } else {
                u32::from_le_bytes([chdr[4], chdr[5], chdr[6], chdr[7]]) as u64
            };
            if cid == b"id3 " || cid == b"ID3 " {
                let mut id3_hdr = [0u8; 5];
                if f.read_exact(&mut id3_hdr).is_ok() && &id3_hdr[0..3] == b"ID3" {
                    return Some(format!("ID3v2.{}", id3_hdr[3]));
                }
            }
            let padded = csize + (csize % 2);
            pos = pos.saturating_add(8).saturating_add(padded);
        }
    }

    None
}

struct Mp3ExtraInfo {
    channel_mode: &'static str,
    bitrate_mode: Option<&'static str>, // Some("VBR") | Some("CBR")
}

/// Inspect the first valid MPEG audio frame header for MP3 channel mode (Stereo / Joint Stereo / Dual Mono / Mono)
/// and VBR/CBR header markers (Xing / Info / VBRI).
fn inspect_mp3_frame(path: &Path) -> Option<Mp3ExtraInfo> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut start_offset: u64 = 0;

    let mut id3 = [0u8; 10];
    if f.read_exact(&mut id3).is_ok() && &id3[0..3] == b"ID3" {
        let size = ((id3[6] as u64 & 0x7F) << 21)
            | ((id3[7] as u64 & 0x7F) << 14)
            | ((id3[8] as u64 & 0x7F) << 7)
            | (id3[9] as u64 & 0x7F);
        let footer = if (id3[5] & 0x10) != 0 { 10 } else { 0 };
        start_offset = 10 + size + footer;
    }

    f.seek(SeekFrom::Start(start_offset)).ok()?;
    let mut buf = vec![0u8; 4096];
    let n = f.read(&mut buf).ok()?;
    if n < 4 {
        return None;
    }

    for i in 0..n.saturating_sub(4) {
        if buf[i] == 0xFF && (buf[i + 1] & 0xE0) == 0xE0 {
            let version = (buf[i + 1] >> 3) & 0x03;
            let layer = (buf[i + 1] >> 1) & 0x03;
            let bitrate_idx = (buf[i + 2] >> 4) & 0x0F;
            let sr_idx = (buf[i + 2] >> 2) & 0x03;
            if version == 1 || layer == 0 || bitrate_idx == 0x0F || sr_idx == 0x03 {
                continue;
            }
            let ch_bits = (buf[i + 3] >> 6) & 0x03;
            let channel_mode = match ch_bits {
                0 => "Stereo (2ch)",
                1 => "Joint Stereo (2ch)",
                2 => "Dual Mono (2ch)",
                _ => "Mono (1ch)",
            };
            let scan_end = (i + 256).min(n);
            let frame_slice = &buf[i..scan_end];
            let bitrate_mode = if frame_slice.windows(4).any(|w| w == b"Xing" || w == b"VBRI") {
                Some("VBR")
            } else if frame_slice.windows(4).any(|w| w == b"Info") {
                Some("CBR")
            } else {
                None
            };
            return Some(Mp3ExtraInfo {
                channel_mode,
                bitrate_mode,
            });
        }
    }
    None
}

fn format_channels(channels: Option<u8>) -> Option<String> {
    match channels {
        Some(1) => Some("Mono (1ch)".to_string()),
        Some(2) => Some("Stereo (2ch)".to_string()),
        Some(6) => Some("5.1ch (6ch)".to_string()),
        Some(8) => Some("7.1ch (8ch)".to_string()),
        Some(n) if n > 0 => Some(format!("{}ch", n)),
        _ => None,
    }
}

fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn build_audio_spec(path: &Path, tagged: &lofty::file::TaggedFile) -> String {
    let props = tagged.properties();
    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let dur_sec = props.duration().as_secs_f64();

    let mp3_extra = if tagged.file_type() == FileType::Mpeg {
        inspect_mp3_frame(path)
    } else {
        None
    };

    let codec_label = match tagged.file_type() {
        FileType::Flac => "FLAC".to_string(),
        FileType::Mpeg => match mp3_extra.as_ref().and_then(|m| m.bitrate_mode) {
            Some(mode) => format!("MP3 ({})", mode),
            None => "MP3".to_string(),
        },
        FileType::Mp4 => {
            if props.bit_depth().is_some() {
                "ALAC (M4A)".to_string()
            } else {
                "AAC (M4A)".to_string()
            }
        }
        FileType::Wav => "WAV (PCM)".to_string(),
        FileType::Aiff => "AIFF (PCM)".to_string(),
        FileType::Opus => "Opus".to_string(),
        FileType::Vorbis => "Ogg Vorbis".to_string(),
        FileType::WavPack => "WavPack".to_string(),
        FileType::Ape => "Monkey's Audio".to_string(),
        FileType::Mpc => "Musepack".to_string(),
        _ => path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("AUDIO")
            .to_ascii_uppercase(),
    };

    let mut parts: Vec<String> = vec![codec_label];

    // Sample rate & bit depth
    let sr_str = props.sample_rate().map(|sr| {
        if sr % 1000 == 0 {
            format!("{}kHz", sr / 1000)
        } else {
            format!("{:.1}kHz", sr as f64 / 1000.0)
        }
    });
    let bd_str = props.bit_depth().map(|b| format!("{}bit", b));
    match (sr_str, bd_str) {
        (Some(sr), Some(bd)) => parts.push(format!("{} / {}", sr, bd)),
        (Some(sr), None) => parts.push(sr),
        (None, Some(bd)) => parts.push(bd),
        (None, None) => {}
    }

    // Channel layout (Stereo / Joint Stereo / Mono / Multi-channel)
    if let Some(ch_str) = mp3_extra
        .as_ref()
        .map(|m| m.channel_mode.to_string())
        .or_else(|| format_channels(props.channels()))
    {
        parts.push(ch_str);
    }

    // Bitrate (audio_bitrate -> overall_bitrate -> estimated from size/duration)
    let kbps = props
        .audio_bitrate()
        .filter(|&b| b > 0)
        .or_else(|| props.overall_bitrate().filter(|&b| b > 0))
        .or_else(|| {
            if file_size > 0 && dur_sec > 0.5 {
                Some(((file_size as f64 * 8.0) / 1000.0 / dur_sec).round() as u32)
            } else {
                None
            }
        });
    if let Some(b) = kbps {
        parts.push(format!("{} kbps", b));
    }

    // File size
    if file_size > 0 {
        parts.push(format_file_size(file_size));
    }

    parts.join(" · ")
}

pub fn detect_tag_format(path: &Path, tagged: &lofty::file::TaggedFile) -> String {
    let mut parts: Vec<String> = Vec::new();
    for tag in tagged.tags() {
        let label = match tag.tag_type() {
            TagType::VorbisComments => "Vorbis Comment".to_string(),
            TagType::Id3v2 => detect_id3v2_version(path).unwrap_or_else(|| "ID3v2".to_string()),
            TagType::Id3v1 => "ID3v1".to_string(),
            TagType::Mp4Ilst => "MP4 Atom".to_string(),
            TagType::Ape => "APEv2".to_string(),
            TagType::RiffInfo => "RIFF INFO".to_string(),
            TagType::AiffText => "AIFF Text".to_string(),
            other => format!("{:?}", other),
        };
        if !parts.contains(&label) {
            parts.push(label);
        }
    }
    if parts.is_empty() {
        "タグなし".to_string()
    } else {
        parts.join(" + ")
    }
}

pub struct TagWriteFields<'a> {
    pub album: &'a str,
    pub album_artist: &'a str,
    pub artist_sort: &'a str,
    pub album_sort: &'a str,
    pub year: &'a str,
    pub genre: &'a str,
    pub disc: &'a str,
    pub catalog: &'a str,
    pub num: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub composer: &'a str,
    pub title_sort: &'a str,
    pub comment: &'a str,
    pub publisher: &'a str,
    pub bpm: &'a str,
    pub lyricist: &'a str,
    pub arranger: &'a str,
    pub grouping: &'a str,
    pub lyrics: &'a str,
    pub id3_version: Option<&'a str>,
}

fn read_single_track(path: &Path, idx: usize) -> Result<SteTrack, String> {
    let tagged = Probe::open(path)
        .map_err(|e| e.to_string())?
        .read()
        .map_err(|e| e.to_string())?;

    let props = tagged.properties();
    let dur_sec = props.duration().as_secs() as u32;
    let duration = format!("{}:{:02}", dur_sec / 60, dur_sec % 60);

    let spec = build_audio_spec(path, &tagged);
    let tag_format = detect_tag_format(path, &tagged);

    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());

    let get_str = |key: ItemKey| -> String {
        tag.and_then(|t| t.get_string(&key))
            .map(|s| s.to_string())
            .unwrap_or_default()
    };

    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let folder = path
        .parent()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();

    let title = tag
        .and_then(|t| t.title().map(|s| s.into_owned()))
        .filter(|s| !s.is_empty())
        .unwrap_or(stem);
    let artist = tag
        .and_then(|t| t.artist().map(|s| s.into_owned()))
        .unwrap_or_default();
    let album = tag
        .and_then(|t| t.album().map(|s| s.into_owned()))
        .unwrap_or_default();
    let album_artist = {
        let aa = get_str(ItemKey::AlbumArtist);
        if aa.is_empty() { artist.clone() } else { aa }
    };
    let year = tag
        .and_then(|t| t.year().map(|y| y.to_string()))
        .unwrap_or_default();
    let genre = tag
        .and_then(|t| t.genre().map(|s| s.into_owned()))
        .unwrap_or_default();
    let num = tag
        .and_then(|t| t.track().map(|n| format!("{:02}", n)))
        .unwrap_or_else(|| format!("{:02}", idx + 1));

    let disc = match (tag.and_then(|t| t.disk()), tag.and_then(|t| t.disk_total())) {
        (Some(d), Some(tot)) => format!("{}/{}", d, tot),
        (Some(d), None) => format!("{}/1", d),
        _ => "1/1".to_string(),
    };

    let composer = get_str(ItemKey::Composer);
    let catalog = get_str(ItemKey::CatalogNumber);
    let artist_sort = {
        let s = get_str(ItemKey::AlbumArtistSortOrder);
        if s.is_empty() { get_str(ItemKey::TrackArtistSortOrder) } else { s }
    };
    let album_sort = get_str(ItemKey::AlbumTitleSortOrder);
    let title_sort = get_str(ItemKey::TrackTitleSortOrder);
    let comment = get_str(ItemKey::Comment);
    let publisher = get_str(ItemKey::Publisher);
    let bpm = {
        let b = get_str(ItemKey::Bpm);
        if b.is_empty() { get_str(ItemKey::IntegerBpm) } else { b }
    };
    let lyricist = get_str(ItemKey::Lyricist);
    let arranger = get_str(ItemKey::Arranger);
    let grouping = get_str(ItemKey::ContentGroup);
    let lyrics = get_str(ItemKey::Lyrics);

    let (cover_data_url, cover_info) = if let Some(pic) = tag.and_then(|t| t.pictures().first()) {
        let raw = pic.data();
        let mime_str = pic.mime_type().map(|m| m.as_str()).unwrap_or("image/jpeg");
        let dims = image::load_from_memory(raw)
            .map(|im| format!("{}×{} · 埋込済", im.width(), im.height()))
            .unwrap_or_else(|_| "埋込ジャケット".to_string());
        (
            Some(format!("data:{};base64,{}", mime_str, STANDARD.encode(raw))),
            Some(dims),
        )
    } else {
        (None, None)
    };

    Ok(SteTrack {
        id: format!("file_{}_{}", idx, filename),
        file_path: path.to_string_lossy().to_string(),
        folder,
        filename,
        spec,
        tag_format,
        album,
        album_artist,
        artist_sort,
        album_sort,
        year,
        genre,
        disc,
        catalog,
        num,
        title,
        artist,
        composer,
        title_sort,
        comment,
        publisher,
        bpm,
        lyricist,
        arranger,
        grouping,
        lyrics,
        duration,
        cover_data_url,
        cover_info,
    })
}

pub fn apply_tags_to_file(
    path: &Path,
    fields: &TagWriteFields<'_>,
    cover_bytes_opt: Option<(&[u8], MimeType)>,
) -> Result<String, String> {
    let mut tagged = Probe::open(path)
        .map_err(|e| format!("ファイルを開けません（別アプリで使用中の可能性）: {}", e))?
        .read()
        .map_err(|e| format!("音声タグの解析に失敗: {}", e))?;

    let primary_type = tagged.primary_tag_type();
    if tagged.tag(primary_type).is_none() {
        tagged.insert_tag(Tag::new(primary_type));
    }

    let tag = if tagged.tag(primary_type).is_some() {
        tagged.tag_mut(primary_type)
    } else {
        tagged.first_tag_mut()
    }
    .ok_or_else(|| "タグ領域を作成できませんでした".to_string())?;

    set_or_remove(tag, ItemKey::TrackTitle, fields.title);
    set_or_remove(tag, ItemKey::TrackArtist, fields.artist);
    set_or_remove(tag, ItemKey::AlbumTitle, fields.album);
    set_or_remove(tag, ItemKey::AlbumArtist, fields.album_artist);
    set_or_remove(tag, ItemKey::Composer, fields.composer);
    set_or_remove(tag, ItemKey::Genre, fields.genre);
    set_or_remove(tag, ItemKey::CatalogNumber, fields.catalog);
    set_or_remove(tag, ItemKey::AlbumArtistSortOrder, fields.artist_sort);
    set_or_remove(tag, ItemKey::TrackArtistSortOrder, fields.artist_sort);
    set_or_remove(tag, ItemKey::AlbumTitleSortOrder, fields.album_sort);
    set_or_remove(tag, ItemKey::TrackTitleSortOrder, fields.title_sort);
    set_or_remove(tag, ItemKey::Comment, fields.comment);
    set_or_remove(tag, ItemKey::Publisher, fields.publisher);
    set_or_remove(tag, ItemKey::Bpm, fields.bpm);
    set_or_remove(tag, ItemKey::Lyricist, fields.lyricist);
    set_or_remove(tag, ItemKey::Arranger, fields.arranger);
    set_or_remove(tag, ItemKey::ContentGroup, fields.grouping);
    set_or_remove(tag, ItemKey::Lyrics, fields.lyrics);

    if let Ok(n) = fields.num.trim().parse::<u32>() {
        tag.set_track(n);
    }
    if let Ok(y) = fields.year.trim().parse::<u32>() {
        tag.set_year(y);
    }

    let disc_parts: Vec<&str> = fields.disc.split('/').collect();
    if let Some(d) = disc_parts.first().and_then(|s| s.trim().parse::<u32>().ok()) {
        tag.set_disk(d);
    }
    if let Some(dt) = disc_parts.get(1).and_then(|s| s.trim().parse::<u32>().ok()) {
        tag.set_disk_total(dt);
    }

    if let Some((img_bytes, mime)) = cover_bytes_opt {
        if tag.tag_type() != TagType::Id3v1 {
            tag.remove_picture_type(PictureType::CoverFront);
            let mut cursor = Cursor::new(img_bytes);
            if let Ok(mut pic) = Picture::from_reader(&mut cursor) {
                pic.set_pic_type(PictureType::CoverFront);
                tag.push_picture(pic);
            } else {
                let pic = Picture::new_unchecked(
                    PictureType::CoverFront,
                    Some(mime),
                    None,
                    img_bytes.to_vec(),
                );
                tag.push_picture(pic);
            }
        }
    }

    let mut write_opts = WriteOptions::default();
    if primary_type == TagType::Id3v2 {
        match fields.id3_version {
            Some("id3v23") => {
                write_opts = write_opts.use_id3v23(true);
            }
            Some("id3v24") => {
                write_opts = write_opts.use_id3v23(false);
            }
            _ => {
                // Keep existing ID3v2.3 if file was already ID3v2.3
                if detect_id3v2_version(path).as_deref() == Some("ID3v2.3") {
                    write_opts = write_opts.use_id3v23(true);
                }
            }
        }
    }

    tag.save_to_path(path, write_opts)
        .map_err(|e| format!("ファイルへの書き込みに失敗（再生中・読取専用の可能性）: {}", e))?;

    let refreshed_format = Probe::open(path)
        .ok()
        .and_then(|p| p.read().ok())
        .map(|tf| detect_tag_format(path, &tf))
        .unwrap_or_else(|| "保存済".to_string());

    Ok(refreshed_format)
}

fn set_or_remove(tag: &mut Tag, key: ItemKey, value: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        tag.remove_key(&key);
    } else {
        tag.insert_text(key, trimmed.to_string());
    }
}

pub fn save_ste_batch(items: Vec<SteSaveItem>, cover_max_dim: u32) -> Vec<SteSaveResult> {
    items
        .into_iter()
        .map(|item| {
            let orig_path = PathBuf::from(&item.original_path);
            let mut prepared_cover: Option<(Vec<u8>, MimeType)> = None;

            if item.cover_changed {
                if let Some(ref url) = item.cover_data_url {
                    if let Ok((raw, mime)) = decode_data_url(url) {
                        if let Ok(res) = resize_image_bytes(&raw, cover_max_dim) {
                            if let Ok((opt_bytes, opt_mime)) = decode_data_url(&res.data_url) {
                                prepared_cover = Some((opt_bytes, opt_mime));
                            }
                        } else {
                            prepared_cover = Some((raw, mime));
                        }
                    }
                }
            }

            let cov_ref = prepared_cover
                .as_ref()
                .map(|(b, m)| (b.as_slice(), m.clone()));

            let fields = TagWriteFields {
                album: &item.album,
                album_artist: &item.album_artist,
                artist_sort: &item.artist_sort,
                album_sort: &item.album_sort,
                year: &item.year,
                genre: &item.genre,
                disc: &item.disc,
                catalog: &item.catalog,
                num: &item.num,
                title: &item.title,
                artist: &item.artist,
                composer: &item.composer,
                title_sort: &item.title_sort,
                comment: &item.comment,
                publisher: &item.publisher,
                bpm: &item.bpm,
                lyricist: &item.lyricist,
                arranger: &item.arranger,
                grouping: &item.grouping,
                lyrics: &item.lyrics,
                id3_version: item.id3_version.as_deref(),
            };

            let write_res = apply_tags_to_file(&orig_path, &fields, cov_ref);

            match write_res {
                Err(err) => SteSaveResult {
                    id: item.id,
                    ok: false,
                    new_path: item.original_path,
                    tag_format: None,
                    error: Some(err),
                },
                Ok(fmt) => {
                    let mut final_path = orig_path.clone();
                    let cur_name = orig_path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    let clean_new = item.new_filename.trim();
                    if !clean_new.is_empty() && clean_new != cur_name {
                        let candidate = orig_path.with_file_name(clean_new);
                        if let Err(e) = std::fs::rename(&orig_path, &candidate) {
                            return SteSaveResult {
                                id: item.id,
                                ok: false,
                                new_path: item.original_path,
                                tag_format: Some(fmt),
                                error: Some(format!("タグは書込済ですがリネーム失敗: {}", e)),
                            };
                        }
                        final_path = candidate;
                    }
                    SteSaveResult {
                        id: item.id,
                        ok: true,
                        new_path: final_path.to_string_lossy().to_string(),
                        tag_format: Some(fmt),
                        error: None,
                    }
                }
            }
        })
        .collect()
}
