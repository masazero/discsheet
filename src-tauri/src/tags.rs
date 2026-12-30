use crate::models::{ResizedImageResult, SteSaveItem, SteSaveResult, SteTrack};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const SUPPORTED_EXTS: &[&str] = &["flac", "mp3", "m4a", "mp4", "opus", "ogg", "wav", "aiff", "wv"];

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

fn read_single_track(path: &Path, idx: usize) -> Result<SteTrack, String> {
    let tagged = Probe::open(path)
        .map_err(|e| e.to_string())?
        .read()
        .map_err(|e| e.to_string())?;

    let props = tagged.properties();
    let dur_sec = props.duration().as_secs() as u32;
    let duration = format!("{}:{:02}", dur_sec / 60, dur_sec % 60);

    let ext_upper = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("AUDIO")
        .to_ascii_uppercase();
    let sr_khz = props
        .sample_rate()
        .map(|sr| format!("{:.1}kHz", sr as f64 / 1000.0))
        .unwrap_or_default();
    let bits = props
        .bit_depth()
        .map(|b| format!("{}bit/", b))
        .unwrap_or_default();
    let kbps = props
        .audio_bitrate()
        .map(|b| format!(" · {} kbps", b))
        .unwrap_or_default();
    let spec = format!("{} {}{}{}", ext_upper, bits, sr_khz, kbps).trim().to_string();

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
        duration,
        cover_data_url,
        cover_info,
    })
}

pub fn apply_tags_to_file(
    path: &Path,
    album: &str,
    album_artist: &str,
    artist_sort: &str,
    album_sort: &str,
    year: &str,
    genre: &str,
    disc: &str,
    catalog: &str,
    num: &str,
    title: &str,
    artist: &str,
    composer: &str,
    title_sort: &str,
    cover_bytes_opt: Option<(&[u8], MimeType)>,
) -> Result<(), String> {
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

    set_or_remove(tag, ItemKey::TrackTitle, title);
    set_or_remove(tag, ItemKey::TrackArtist, artist);
    set_or_remove(tag, ItemKey::AlbumTitle, album);
    set_or_remove(tag, ItemKey::AlbumArtist, album_artist);
    set_or_remove(tag, ItemKey::Composer, composer);
    set_or_remove(tag, ItemKey::Genre, genre);
    set_or_remove(tag, ItemKey::CatalogNumber, catalog);
    set_or_remove(tag, ItemKey::AlbumArtistSortOrder, artist_sort);
    set_or_remove(tag, ItemKey::TrackArtistSortOrder, artist_sort);
    set_or_remove(tag, ItemKey::AlbumTitleSortOrder, album_sort);
    set_or_remove(tag, ItemKey::TrackTitleSortOrder, title_sort);

    if let Ok(n) = num.trim().parse::<u32>() {
        tag.set_track(n);
    }
    if let Ok(y) = year.trim().parse::<u32>() {
        tag.set_year(y);
    }

    let disc_parts: Vec<&str> = disc.split('/').collect();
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

    tag.save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("ファイルへの書き込みに失敗（再生中・読取専用の可能性）: {}", e))?;

    Ok(())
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

            let write_res = apply_tags_to_file(
                &orig_path,
                &item.album,
                &item.album_artist,
                &item.artist_sort,
                &item.album_sort,
                &item.year,
                &item.genre,
                &item.disc,
                &item.catalog,
                &item.num,
                &item.title,
                &item.artist,
                &item.composer,
                &item.title_sort,
                cov_ref,
            );

            match write_res {
                Err(err) => SteSaveResult {
                    id: item.id,
                    ok: false,
                    new_path: item.original_path,
                    error: Some(err),
                },
                Ok(()) => {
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
                                error: Some(format!("タグは書込済ですがリネーム失敗: {}", e)),
                            };
                        }
                        final_path = candidate;
                    }
                    SteSaveResult {
                        id: item.id,
                        ok: true,
                        new_path: final_path.to_string_lossy().to_string(),
                        error: None,
                    }
                }
            }
        })
        .collect()
}
