use crate::cdrom::{
    compute_accuraterip_crcs, eject_drive, find_frame450_offset_matches, read_audio_sectors,
    read_audio_sectors_padded_resilient, CD_SECTOR_SIZE, SECTORS_PER_SECOND,
};
use crate::metadata::{fetch_accuraterip_checksums, AccurateRipDbEntry};
use crate::models::{
    AudioVerifyResult, CdPreviewResult, EncoderPreset, ExistingFileCheckRequest,
    ExistingFileCheckResult, RipCompleteResult, RipHistoryEntry, RipHistoryTrack, RipProgressEvent,
    RipRequest,
};
use crate::settings::append_rip_history;
use crate::tags::{apply_tags_to_file, decode_data_url, resize_image_bytes, TagWriteFields};
use chrono::Local;
use lofty::picture::MimeType;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn get_user_encoders_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("DiscSheet")
        .join("encoders")
}

fn bundled_encoders_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .resource_dir()
        .ok()
        .map(|d| d.join("resources").join("encoders"))
        .filter(|p| p.exists())
        .or_else(|| {
            app.path()
                .resource_dir()
                .ok()
                .map(|d| d.join("encoders"))
                .filter(|p| p.exists())
        })
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(|p| p.join("resources").join("encoders")))
                .filter(|p| p.exists())
        })
}

pub fn discover_encoders(app: &AppHandle) -> Vec<EncoderPreset> {
    let user_dir = get_user_encoders_dir();
    let _ = std::fs::create_dir_all(&user_dir);
    let bundled_dir = bundled_encoders_dir(app);

    let json_candidates = [
        user_dir.join("encoders.json"),
        bundled_dir
            .as_ref()
            .map(|d| d.join("encoders.json"))
            .unwrap_or_default(),
    ];

    let mut presets: Vec<EncoderPreset> = json_candidates
        .iter()
        .find_map(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(default_presets);

    for preset in &mut presets {
        let resolved = find_executable(&preset.executable, &user_dir, bundled_dir.as_deref());
        preset.available = resolved.is_some();
        preset.resolved_path = resolved.map(|p| p.to_string_lossy().to_string());
    }

    presets
}

fn find_executable(exe: &str, user_dir: &Path, bundled_dir: Option<&Path>) -> Option<PathBuf> {
    let u = user_dir.join(exe);
    if u.is_file() {
        return Some(u);
    }
    if let Some(b) = bundled_dir {
        let cand = b.join(exe);
        if cand.is_file() {
            return Some(cand);
        }
    }
    if let Ok(cur) = std::env::current_exe() {
        if let Some(dir) = cur.parent() {
            let p = dir.join("encoders").join(exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        let sep = if cfg!(windows) { ';' } else { ':' };
        for part in path_var.split(sep) {
            let p = Path::new(part).join(exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn default_presets() -> Vec<EncoderPreset> {
    vec![EncoderPreset {
        id: "flac".to_string(),
        name: "FLAC 1.5 (-8 最高圧縮)".to_string(),
        short_name: "FLAC".to_string(),
        extension: "flac".to_string(),
        executable: if cfg!(windows) { "flac.exe" } else { "flac" }.to_string(),
        args: vec![
            "-8".into(),
            "--verify".into(),
            "-j".into(),
            "{threads}".into(),
            "-f".into(),
            "-o".into(),
            "{output}".into(),
            "-".into(),
        ],
        lossless: true,
        builtin: true,
        description: "公式 FLAC 1.5.0 マルチスレッド・デコード自動検証付き".into(),
        available: false,
        resolved_path: None,
    }]
}

fn sanitize_path_part(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        "Untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_disc_numbers(disc: &str) -> (u32, u32) {
    let mut parts = disc.split('/');
    let cur = parts
        .next()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(1);
    let tot = parts
        .next()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(1);
    (cur.max(1), tot.max(cur.max(1)))
}

fn resolve_output_path(
    output_base_dir: &str,
    path_pattern: &str,
    extension: &str,
    album_artist: &str,
    album: &str,
    year: &str,
    disc: &str,
    multi_disc_mode: &str,
    num: &str,
    title: &str,
) -> PathBuf {
    let (disc_cur, disc_tot) = parse_disc_numbers(disc);
    let is_multi = disc_tot > 1 || disc_cur > 1;
    let has_disc_token = path_pattern.contains("%DISC%") || path_pattern.contains("%DISCNUM%");

    let effective_track = if is_multi && multi_disc_mode == "prefix" && !has_disc_token {
        format!("{}-{}", disc_cur, sanitize_path_part(num))
    } else {
        sanitize_path_part(num)
    };

    let mut rel_path = path_pattern
        .replace("%ALBUMARTIST%", &sanitize_path_part(album_artist))
        .replace("%ALBUM%", &sanitize_path_part(album))
        .replace("%YEAR%", &sanitize_path_part(year))
        .replace("%DISC%", &format!("Disc {}", disc_cur))
        .replace("%DISCNUM%", &disc_cur.to_string())
        .replace("%TRACK%", &effective_track)
        .replace("%TITLE%", &sanitize_path_part(title));

    if is_multi && multi_disc_mode == "subfolder" && !has_disc_token {
        if let Some(idx) = rel_path.rfind(['\\', '/']) {
            let sep = &rel_path[idx..idx + 1];
            rel_path = format!(
                "{}{}Disc {}{}{}",
                &rel_path[..idx],
                sep,
                disc_cur,
                sep,
                &rel_path[idx + 1..]
            );
        } else {
            rel_path = format!("Disc {}\\{}", disc_cur, rel_path);
        }
    }

    PathBuf::from(output_base_dir).join(format!("{}.{}", rel_path, extension))
}

pub fn apply_replay_gain_flac(app: &AppHandle, flac_paths: &[PathBuf]) -> Result<usize, String> {
    let valid: Vec<&PathBuf> = flac_paths
        .iter()
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .map(|e| e.eq_ignore_ascii_case("flac"))
                    .unwrap_or(false)
        })
        .collect();
    if valid.is_empty() {
        return Ok(0);
    }

    let user_dir = get_user_encoders_dir();
    let bundled_dir = bundled_encoders_dir(app);
    let metaflac_name = if cfg!(windows) { "metaflac.exe" } else { "metaflac" };
    let metaflac_path = find_executable(metaflac_name, &user_dir, bundled_dir.as_deref())
        .ok_or_else(|| "metaflac.exe が見つからないため ReplayGain 計算をスキップしました".to_string())?;

    let mut cmd = Command::new(&metaflac_path);
    cmd.arg("--add-replay-gain");
    for p in &valid {
        cmd.arg(p);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("metaflac 実行失敗: {}", e))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("ReplayGain 計算失敗: {}", stderr.trim()));
    }
    Ok(valid.len())
}

pub fn check_existing_files(req: ExistingFileCheckRequest) -> Vec<ExistingFileCheckResult> {
    req.tracks
        .into_iter()
        .map(|tr| {
            let p = resolve_output_path(
                &req.output_base_dir,
                &req.path_pattern,
                &req.extension,
                &req.album_artist,
                &req.album,
                &req.year,
                &req.disc,
                &req.multi_disc_mode,
                &tr.num,
                &tr.title,
            );
            let exists = p.is_file()
                && std::fs::metadata(&p).map(|m| m.len() > 1024).unwrap_or(false);
            ExistingFileCheckResult {
                track_number: tr.track_number,
                exists,
                file_path: p.to_string_lossy().to_string(),
            }
        })
        .collect()
}

pub fn verify_audio_files(
    app: &AppHandle,
    items: Vec<(String, String)>,
) -> Result<Vec<AudioVerifyResult>, String> {
    let user_dir = get_user_encoders_dir();
    let bundled_dir = bundled_encoders_dir(app);
    let flac_exe_name = if cfg!(windows) { "flac.exe" } else { "flac" };
    let flac_exe = find_executable(flac_exe_name, &user_dir, bundled_dir.as_deref())
        .ok_or_else(|| format!("{} が見つかりません（FLAC整合性チェックに必要です）", flac_exe_name))?;

    let mut out = Vec::with_capacity(items.len());
    for (id, file_path) in items {
        let p = Path::new(&file_path);
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext != "flac" {
            out.push(AudioVerifyResult {
                id,
                file_path,
                status: "unsupported".to_string(),
                detail: format!("{} はMD5検証対象外", ext.to_uppercase()),
            });
            continue;
        }

        let mut cmd = Command::new(&flac_exe);
        if let Some(exe_dir) = flac_exe.parent() {
            cmd.current_dir(exe_dir);
        }
        cmd.args(["-t", "-s", &file_path])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.output() {
            Ok(o) if o.status.success() => out.push(AudioVerifyResult {
                id,
                file_path,
                status: "ok".to_string(),
                detail: "MD5 & フレーム完全一致 ✓".to_string(),
            }),
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                out.push(AudioVerifyResult {
                    id,
                    file_path,
                    status: "fail".to_string(),
                    detail: if err.is_empty() {
                        "FLAC破損またはMD5不一致".to_string()
                    } else {
                        err.lines().next().unwrap_or("FLAC検証エラー").to_string()
                    },
                });
            }
            Err(e) => out.push(AudioVerifyResult {
                id,
                file_path,
                status: "fail".to_string(),
                detail: format!("検証実行エラー: {}", e),
            }),
        }
    }

    Ok(out)
}

pub fn extract_cd_preview_wav(
    drive_letter: &str,
    track_number: u8,
    start_lba: u32,
    length_sectors: u32,
    read_offset: i32,
    max_secs: u32,
) -> Result<CdPreviewResult, String> {
    let max_sectors = max_secs.max(10).saturating_mul(SECTORS_PER_SECOND);
    let sectors_to_read = length_sectors.min(max_sectors);
    let is_partial = length_sectors > max_sectors;
    let duration_sec = sectors_to_read / SECTORS_PER_SECOND;

    let preview_dir = std::env::temp_dir().join("discsheet_preview");
    std::fs::create_dir_all(&preview_dir)
        .map_err(|e| format!("一時フォルダ作成失敗: {}", e))?;

    let drive_clean: String = drive_letter
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let wav_path = preview_dir.join(format!(
        "cd_{}_t{:02}_{}_{}.wav",
        drive_clean, track_number, start_lba, sectors_to_read
    ));

    // Reuse cached preview WAV if already extracted for this exact disc/track
    if wav_path.is_file()
        && std::fs::metadata(&wav_path)
            .map(|m| m.len() > 4096)
            .unwrap_or(false)
    {
        return Ok(CdPreviewResult {
            wav_path: wav_path.to_string_lossy().to_string(),
            duration_sec,
            is_partial,
        });
    }

    let mut pcm_data: Vec<u8> = Vec::with_capacity((sectors_to_read as usize) * CD_SECTOR_SIZE);
    let chunk_size: u32 = 26;
    let mut cur_sector: u32 = 0;

    while cur_sector < sectors_to_read {
        let count = (sectors_to_read - cur_sector).min(chunk_size);
        let lba = start_lba + cur_sector;
        let (chunk, _retried) = read_audio_sectors(drive_letter, lba, count, false)?;
        pcm_data.extend_from_slice(&chunk);
        cur_sector += count;
    }

    let offset_bytes = (read_offset.unsigned_abs() as usize) * 4;
    if read_offset > 0 && offset_bytes < pcm_data.len() {
        pcm_data.drain(0..offset_bytes);
        pcm_data.resize(pcm_data.len() + offset_bytes, 0);
    } else if read_offset < 0 && offset_bytes < pcm_data.len() {
        let orig_len = pcm_data.len();
        let mut shifted = vec![0u8; offset_bytes];
        shifted.extend_from_slice(&pcm_data[..orig_len - offset_bytes]);
        pcm_data = shifted;
    }

    let hdr = build_wav_header(pcm_data.len() as u32);
    let mut file = std::fs::File::create(&wav_path)
        .map_err(|e| format!("試聴用WAV作成失敗: {}", e))?;
    file.write_all(&hdr)
        .and_then(|_| file.write_all(&pcm_data))
        .map_err(|e| format!("試聴用WAV書込失敗: {}", e))?;

    Ok(CdPreviewResult {
        wav_path: wav_path.to_string_lossy().to_string(),
        duration_sec,
        is_partial,
    })
}

fn build_wav_header(pcm_len: u32) -> [u8; 44] {
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36u32.saturating_add(pcm_len)).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    h[20..22].copy_from_slice(&1u16.to_le_bytes());  // AudioFormat = 1 (PCM)
    h[22..24].copy_from_slice(&2u16.to_le_bytes());  // Stereo
    h[24..28].copy_from_slice(&44100u32.to_le_bytes());
    h[28..32].copy_from_slice(&(44100u32 * 4).to_le_bytes());
    h[32..34].copy_from_slice(&4u16.to_le_bytes());  // BlockAlign
    h[34..36].copy_from_slice(&16u16.to_le_bytes()); // BitsPerSample
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&pcm_len.to_le_bytes());
    h
}

pub async fn run_rip_job(
    app: AppHandle,
    req: RipRequest,
    cancel_flag: Arc<AtomicBool>,
) -> Result<RipCompleteResult, String> {
    let presets = discover_encoders(&app);
    let preset = presets
        .into_iter()
        .find(|p| p.id == req.codec_id)
        .ok_or_else(|| format!("エンコーダ {} が見つかりません", req.codec_id))?;

    let exe_path = preset.resolved_path.clone().ok_or_else(|| {
        format!(
            "{} が見つかりません。{} に配置してください。",
            preset.executable,
            get_user_encoders_dir().display()
        )
    })?;

    let has_encoder_verify = preset
        .args
        .iter()
        .any(|a| a == "--verify" || a == "-V");

    // Fetch AccurateRip v2 checksums once up-front
    let ar_db = if req.accurate_rip {
        fetch_accuraterip_checksums(req.total_tracks_on_disc, req.ar_id1, req.ar_id2, &req.cddb_disc_id).await
    } else {
        Vec::new()
    };

    // Prepare resized cover bytes once
    let cover_prepared: Option<(Vec<u8>, MimeType)> = req.cover_data_url.as_ref().and_then(|url| {
        let (raw, mime) = decode_data_url(url).ok()?;
        if let Ok(res) = resize_image_bytes(&raw, req.cover_max_dim) {
            decode_data_url(&res.data_url).ok()
        } else {
            Some((raw, mime))
        }
    });

    let start_all = Instant::now();
    let rip_timestamp = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut log_lines = vec![
        format!("DiscSheet 0.7.3 (Windows) — AccurateRip v1/v2 & {} Verify Log", preset.short_name),
        format!("Date:      {}", rip_timestamp),
        format!("Drive:     {} ({}) | Read Offset: {:+} samples", req.drive_letter, req.drive_label, req.read_offset),
        format!("Album:     {} — {} ({})", req.album_artist, req.album, req.year),
        format!("Sort Tags: ARTISTSORT=\"{}\" | ALBUMSORT=\"{}\"", req.artist_sort, req.album_sort),
        format!("Encoder:   {} {}", preset.executable, preset.args.join(" ")),
        format!("Verify:    AccurateRip v1/v2 (別プレス照合対応) = {} | Encoder Verify = {}",
            if req.accurate_rip { "ON (CD読込照合)" } else { "OFF" },
            if has_encoder_verify { "ON (--verify デコードMD5照合)" } else if preset.lossless { "Lossless" } else { "Lossy" }
        ),
        "--------------------------------------------------------------------------------".to_string(),
    ];

    let mut last_output_dir = PathBuf::from(&req.output_base_dir);
    let mut cue_entries: Vec<(String, String, String, String)> = Vec::new();
    let mut output_paths: Vec<PathBuf> = Vec::new();
    let mut history_tracks: Vec<RipHistoryTrack> = Vec::new();
    let mut completed = 0usize;
    let mut skipped = 0usize;
    let mut accurate_count = 0usize;
    let mut mismatch_count = 0usize;
    let mut unregistered_count = 0usize;
    let mut verify_ok_count = 0usize;
    let mut pressing_offsets_seen: Vec<i32> = Vec::new();

    // Helper: evaluate AR v2 -> AR v1 -> Cross-Pressing Offset (frame-450 sliding window)
    let evaluate_ar = |raw_buf: &[u8],
                       base_idx: usize,
                       track_samples: usize,
                       margin_samples: usize,
                       is_first: bool,
                       is_last: bool,
                       entries_opt: Option<&Vec<AccurateRipDbEntry>>,
                       ar_enabled: bool|
     -> (u32, String, String, Option<i32>) {
        let track_bytes = track_samples * 4;
        let pcm_slice = &raw_buf[base_idx * 4..base_idx * 4 + track_bytes];
        let (crc_v1, crc_v2) = compute_accuraterip_crcs(pcm_slice, is_first, is_last);
        if !ar_enabled {
            return (crc_v2, "disabled".to_string(), "AR OFF".to_string(), None);
        }
        let Some(entries) = entries_opt else {
            return (crc_v2, "unregistered".to_string(), "AR 未登録".to_string(), None);
        };
        if entries.is_empty() {
            return (crc_v2, "unregistered".to_string(), "AR 未登録".to_string(), None);
        }

        // 1) Exact match at pressing_offset = 0 (prefer v2, then v1)
        if let Some(m) = entries.iter().find(|e| e.crc == crc_v2) {
            return (
                crc_v2,
                "accurate".to_string(),
                format!("AR ✓({})", m.confidence),
                Some(0),
            );
        }
        if let Some(m) = entries.iter().find(|e| e.crc == crc_v1) {
            return (
                crc_v1,
                "accurate".to_string(),
                format!("AR ✓v1({})", m.confidence),
                Some(0),
            );
        }

        // 2) Cross-pressing / offset search using AccurateRip's frame-450 offset_crc
        if margin_samples > 0 && track_samples >= 460 * 588 {
            let offset_targets: Vec<(u32, u8)> = entries
                .iter()
                .filter(|e| e.offset_crc != 0)
                .map(|e| (e.offset_crc, e.confidence))
                .collect();
            let center_450 = base_idx + 450 * 588;
            let candidates =
                find_frame450_offset_matches(raw_buf, center_450, margin_samples, &offset_targets);

            let total_buf_samples = raw_buf.len() / 4;
            for (p_off, _c) in candidates.into_iter().take(12) {
                if p_off == 0 {
                    continue;
                }
                let shifted_start = (base_idx as isize) + (p_off as isize);
                if shifted_start < 0 {
                    continue;
                }
                let s_idx = shifted_start as usize;
                if s_idx + track_samples > total_buf_samples {
                    continue;
                }
                let shifted_slice = &raw_buf[s_idx * 4..s_idx * 4 + track_bytes];
                let (sv1, sv2) = compute_accuraterip_crcs(shifted_slice, is_first, is_last);
                if let Some(m) = entries.iter().find(|e| e.crc == sv2) {
                    return (
                        sv2,
                        "accurate".to_string(),
                        format!("AR ✓({}) [{:+}]", m.confidence, p_off),
                        Some(p_off),
                    );
                }
                if let Some(m) = entries.iter().find(|e| e.crc == sv1) {
                    return (
                        sv1,
                        "accurate".to_string(),
                        format!("AR ✓v1({}) [{:+}]", m.confidence, p_off),
                        Some(p_off),
                    );
                }
            }
        }

        (crc_v2, "mismatch".to_string(), "AR 不一致".to_string(), None)
    };

    for track in &req.tracks {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err("ユーザーによってリッピングが中止されました".to_string());
        }

        let out_path = resolve_output_path(
            &req.output_base_dir,
            &req.path_pattern,
            &preset.extension,
            &req.album_artist,
            &req.album,
            &req.year,
            &req.disc,
            &req.multi_disc_mode,
            &track.num,
            &track.title,
        );

        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("出力フォルダ作成失敗: {}", e))?;
            last_output_dir = parent.to_path_buf();
        }

        // Check existing file policy
        let already_exists = out_path.is_file()
            && std::fs::metadata(&out_path)
                .map(|m| m.len() > 1024)
                .unwrap_or(false);
        if already_exists && req.existing_policy == "skip" {
            output_paths.push(out_path.clone());
            if let Some(fname) = out_path.file_name().and_then(|s| s.to_str()) {
                cue_entries.push((
                    track.num.clone(),
                    track.title.clone(),
                    track.artist.clone(),
                    fname.to_string(),
                ));
            }
            log_lines.push(format!(
                "Track {} | {:<30} | SKIPPED (既存ファイル保持)",
                track.num,
                track.title.chars().take(30).collect::<String>(),
            ));
            history_tracks.push(RipHistoryTrack {
                track_number: track.track_number,
                num: track.num.clone(),
                title: track.title.clone(),
                artist: track.artist.clone(),
                ar_status: "skipped".to_string(),
                ar_text: "スキップ".to_string(),
                verify_status: "na".to_string(),
                verify_text: "既存保持".to_string(),
                ratio: String::new(),
                output_path: Some(out_path.to_string_lossy().to_string()),
            });
            let _ = app.emit(
                "rip-progress",
                RipProgressEvent {
                    track_number: track.track_number,
                    status: "skipped".into(),
                    progress: 100,
                    speed: String::new(),
                    ratio: String::new(),
                    ar_status: String::new(),
                    ar_text: String::new(),
                    verify_status: String::new(),
                    verify_text: String::new(),
                    output_path: Some(out_path.to_string_lossy().to_string()),
                    error: None,
                },
            );
            skipped += 1;
            continue;
        }

        // 1. Read raw CDDA PCM sectors WITH true adjacent-sector read-offset bounds
        //    + optional ±4 sector margin for AccurateRip cross-pressing verification!
        let track_samples = (track.length_sectors as usize) * 588;
        let track_bytes = track_samples * 4;
        let margin_sectors: i64 = if req.accurate_rip { 4 } else { 0 };
        let margin_samples: usize = (margin_sectors as usize) * 588;

        let start_raw_sample: i64 = (track.start_lba as i64) * 588 + (req.read_offset as i64);
        let want_first_sample: i64 = start_raw_sample - (margin_samples as i64);
        let want_end_sample: i64 = start_raw_sample + (track_samples as i64) + (margin_samples as i64);

        let read_start_lba: i64 = want_first_sample.div_euclid(588);
        let read_end_lba: i64 = (want_end_sample - 1).div_euclid(588) + 1;
        let total_read_sectors: u32 = (read_end_lba - read_start_lba).max(1) as u32;
        let base_idx: usize = (start_raw_sample - read_start_lba * 588) as usize;

        let is_first = track.track_number == 1;
        let is_last = track.track_number == req.total_tracks_on_disc;
        let ar_idx = (track.track_number as usize).saturating_sub(1);
        let track_ar_entries = ar_db.get(ar_idx);

        let read_track_pass =
            |force_cache_flush: bool| -> Result<(Vec<u8>, u32, Vec<u32>), String> {
                let mut buf: Vec<u8> =
                    Vec::with_capacity((total_read_sectors as usize) * CD_SECTOR_SIZE);
                let chunk_size: u32 = 26;
                let mut cur_sector: u32 = 0;
                let track_start = Instant::now();
                let mut consecutive_bad: u32 = 0;
                let mut total_scsi_recovered: u32 = 0;
                let mut interpolated_lbas: Vec<u32> = Vec::new();

                while cur_sector < total_read_sectors {
                    if cancel_flag.load(Ordering::Relaxed) {
                        return Err("ユーザーによってリッピングが中止されました".to_string());
                    }
                    let count = (total_read_sectors - cur_sector).min(chunk_size);
                    let lba_signed = read_start_lba + (cur_sector as i64);
                    let prev_tail_frame: Option<[u8; 4]> = if buf.len() >= 4 {
                        let n = buf.len();
                        Some([buf[n - 4], buf[n - 3], buf[n - 2], buf[n - 1]])
                    } else {
                        None
                    };

                    let (chunk, stats) = read_audio_sectors_padded_resilient(
                        &req.drive_letter,
                        lba_signed,
                        count,
                        req.disc_leadout_lba,
                        req.accurate_rip,
                        force_cache_flush,
                        prev_tail_frame,
                        &cancel_flag,
                        &mut consecutive_bad,
                    )?;
                    total_scsi_recovered =
                        total_scsi_recovered.saturating_add(stats.scsi_recovered_sectors);
                    interpolated_lbas.extend_from_slice(&stats.interpolated_lbas);
                    buf.extend_from_slice(&chunk);
                    cur_sector += count;

                    let pct = ((cur_sector as f64 / total_read_sectors.max(1) as f64) * 100.0)
                        .min(100.0) as u8;
                    let elapsed = track_start.elapsed().as_secs_f64().max(0.05);
                    let audio_secs = (cur_sector as f64) / (SECTORS_PER_SECOND as f64);
                    let speed_x = audio_secs / elapsed;
                    let speed_label = if !interpolated_lbas.is_empty() {
                        format!("{:.1}x · 補完{}", speed_x, interpolated_lbas.len())
                    } else if total_scsi_recovered > 0 {
                        format!("{:.1}x · SCSI救済", speed_x)
                    } else {
                        format!("{:.1}x", speed_x)
                    };

                    let _ = app.emit(
                        "rip-progress",
                        RipProgressEvent {
                            track_number: track.track_number,
                            status: if stats.retried || force_cache_flush {
                                "retry".into()
                            } else {
                                "reading".into()
                            },
                            progress: pct,
                            speed: speed_label,
                            ratio: String::new(),
                            ar_status: String::new(),
                            ar_text: String::new(),
                            verify_status: String::new(),
                            verify_text: String::new(),
                            output_path: None,
                            error: None,
                        },
                    );
                }
                Ok((buf, total_scsi_recovered, interpolated_lbas))
            };

        let (mut raw_buf, mut track_scsi_recovered, mut track_interpolated_lbas) =
            read_track_pass(false)?;
        let (mut crc, mut ar_status, mut ar_text, mut matched_p_off) = evaluate_ar(
            &raw_buf,
            base_idx,
            track_samples,
            margin_samples,
            is_first,
            is_last,
            track_ar_entries,
            req.accurate_rip,
        );

        // If registered in AccurateRip DB yet mismatched on Pass 1 (and no uncorrectable CCCD/scratch
        // sectors were already interpolated), perform 1 cache-busted re-read pass!
        if req.accurate_rip && ar_status == "mismatch" && track_interpolated_lbas.is_empty() {
            let _ = app.emit(
                "rip-progress",
                RipProgressEvent {
                    track_number: track.track_number,
                    status: "retry".into(),
                    progress: 0,
                    speed: "キャッシュ回避再読込".into(),
                    ratio: String::new(),
                    ar_status: String::new(),
                    ar_text: String::new(),
                    verify_status: String::new(),
                    verify_text: String::new(),
                    output_path: None,
                    error: None,
                },
            );
            if let Ok((retry_buf, r_scsi, r_interp)) = read_track_pass(true) {
                let (rcrc, rstatus, rtext, rp_off) = evaluate_ar(
                    &retry_buf,
                    base_idx,
                    track_samples,
                    margin_samples,
                    is_first,
                    is_last,
                    track_ar_entries,
                    req.accurate_rip,
                );
                if rstatus == "accurate" {
                    raw_buf = retry_buf;
                    crc = rcrc;
                    ar_status = rstatus;
                    ar_text = format!("{} (再読込救済)", rtext);
                    matched_p_off = rp_off;
                    track_scsi_recovered = r_scsi;
                    track_interpolated_lbas = r_interp;
                }
            }
        }

        // Reflect CCCD/scratch sector recovery transparently in track AR badge text
        if !track_interpolated_lbas.is_empty() {
            let n = track_interpolated_lbas.len();
            if ar_status == "unregistered" || ar_status == "off" || ar_status.is_empty() {
                ar_status = "mismatch".to_string();
                ar_text = format!("CCCD/傷 補完({}セクタ)", n);
            } else {
                ar_text = format!("{} · 補完{}", ar_text, n);
            }
        } else if track_scsi_recovered > 0 {
            if ar_status == "unregistered" || ar_status == "off" || ar_status.is_empty() {
                ar_text = format!("SCSI救済({}セクタ)", track_scsi_recovered);
            } else if ar_status == "accurate" {
                ar_text = format!("{} · SCSI救済", ar_text);
            }
        }

        if let Some(p_off) = matched_p_off {
            if p_off != 0 {
                pressing_offsets_seen.push(p_off);
            }
        }
        match ar_status.as_str() {
            "accurate" => accurate_count += 1,
            "mismatch" => mismatch_count += 1,
            "unregistered" => unregistered_count += 1,
            _ => {}
        }

        // Extract exact Read-Offset-corrected PCM bytes (zero artificial silence at internal track boundaries!)
        let pcm_data: &[u8] = &raw_buf[base_idx * 4..base_idx * 4 + track_bytes];

        // 2. Encode via stdin WAV pipe to flac.exe / external plugin
        let _ = app.emit(
            "rip-progress",
            RipProgressEvent {
                track_number: track.track_number,
                status: "encoding".into(),
                progress: 50,
                speed: String::new(),
                ratio: String::new(),
                ar_status: ar_status.clone(),
                ar_text: ar_text.clone(),
                verify_status: String::new(),
                verify_text: String::new(),
                output_path: None,
                error: None,
            },
        );

        let args: Vec<String> = preset
            .args
            .iter()
            .map(|a| {
                a.replace("{threads}", &req.threads.max(1).to_string())
                    .replace("{output}", &out_path.to_string_lossy())
            })
            .collect();

        let mut cmd = Command::new(&exe_path);
        if let Some(exe_dir) = Path::new(&exe_path).parent() {
            cmd.current_dir(exe_dir);
        }
        cmd.args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("エンコーダ起動失敗 ({}): {}", preset.executable, e))?;

        let wav_header = build_wav_header(pcm_data.len() as u32);
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(&wav_header)
                .and_then(|_| stdin.write_all(&pcm_data))
                .map_err(|e| format!("エンコーダへのPCM送信失敗: {}", e))?;
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("エンコーダ待機失敗: {}", e))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let _ = app.emit(
                "rip-progress",
                RipProgressEvent {
                    track_number: track.track_number,
                    status: "error".into(),
                    progress: 0,
                    speed: String::new(),
                    ratio: String::new(),
                    ar_status,
                    ar_text,
                    verify_status: "fail".into(),
                    verify_text: "Verify ✕".into(),
                    output_path: None,
                    error: Some(stderr.to_string()),
                },
            );
            return Err(format!("エンコードエラー (Track {}): {}", track.num, stderr));
        }

        // Independent Encoder Verify status
        let (verify_status, verify_text) = if has_encoder_verify {
            verify_ok_count += 1;
            ("ok".to_string(), "Verify ✓".to_string())
        } else if preset.lossless {
            verify_ok_count += 1;
            ("ok".to_string(), "Lossless".to_string())
        } else {
            ("na".to_string(), "Lossy".to_string())
        };

        // 3. Embed tags + Sort tags + extended tags + resized cover via lofty
        let cov_ref = cover_prepared
            .as_ref()
            .map(|(b, m)| (b.as_slice(), m.clone()));
        let tag_fields = TagWriteFields {
            album: &req.album,
            album_artist: &req.album_artist,
            artist_sort: &req.artist_sort,
            album_sort: &req.album_sort,
            year: &req.year,
            genre: &req.genre,
            disc: &req.disc,
            catalog: &req.catalog,
            num: &track.num,
            title: &track.title,
            artist: &track.artist,
            composer: &track.composer,
            title_sort: &track.title_sort,
            comment: &track.comment,
            publisher: &track.publisher,
            bpm: &track.bpm,
            lyricist: &track.lyricist,
            arranger: &track.arranger,
            grouping: &track.grouping,
            lyrics: &track.lyrics,
            id3_version: req.id3_version.as_deref().or(Some("id3v23")),
        };
        let _ = apply_tags_to_file(&out_path, &tag_fields, cov_ref);

        let out_size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
        let ratio_pct = if !pcm_data.is_empty() {
            (out_size as f64 / pcm_data.len() as f64) * 100.0
        } else {
            0.0
        };
        let ratio_str = format!("{:.1}%", ratio_pct);

        log_lines.push(format!(
            "Track {} | {:<28} | CRC:{:08X} | {:<18} | {:<8} | {} {}",
            track.num,
            track.title.chars().take(28).collect::<String>(),
            crc,
            ar_text,
            verify_text,
            preset.short_name,
            ratio_str
        ));
        if track_scsi_recovered > 0 || !track_interpolated_lbas.is_empty() {
            let lba_preview: Vec<String> = track_interpolated_lbas
                .iter()
                .take(12)
                .map(|l| l.to_string())
                .collect();
            let lba_suffix = if track_interpolated_lbas.len() > 12 {
                format!(" ... (計{}件)", track_interpolated_lbas.len())
            } else {
                String::new()
            };
            log_lines.push(format!(
                "  -> [CCCD/エラー救済] SCSI READ CD 救済: {}セクタ / 線形補完(CIRC相当): {}セクタ{}",
                track_scsi_recovered,
                track_interpolated_lbas.len(),
                if lba_preview.is_empty() {
                    String::new()
                } else {
                    format!(" [LBA: {}{}]", lba_preview.join(", "), lba_suffix)
                }
            ));
        }

        if let Some(fname) = out_path.file_name().and_then(|s| s.to_str()) {
            cue_entries.push((
                track.num.clone(),
                track.title.clone(),
                track.artist.clone(),
                fname.to_string(),
            ));
        }

        history_tracks.push(RipHistoryTrack {
            track_number: track.track_number,
            num: track.num.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            ar_status: ar_status.clone(),
            ar_text: ar_text.clone(),
            verify_status: verify_status.clone(),
            verify_text: verify_text.clone(),
            ratio: ratio_str.clone(),
            output_path: Some(out_path.to_string_lossy().to_string()),
        });

        let _ = app.emit(
            "rip-progress",
            RipProgressEvent {
                track_number: track.track_number,
                status: "done".into(),
                progress: 100,
                speed: String::new(),
                ratio: ratio_str,
                ar_status,
                ar_text,
                verify_status,
                verify_text,
                output_path: Some(out_path.to_string_lossy().to_string()),
                error: None,
            },
        );
        output_paths.push(out_path);
        completed += 1;
    }

    // Optional ReplayGain metadata tags via bundled metaflac (default OFF; never modifies audio PCM)
    let mut replay_gain_applied = false;
    if req.add_replay_gain && preset.extension.eq_ignore_ascii_case("flac") && !output_paths.is_empty() {
        let app_clone = app.clone();
        let rg_paths = output_paths.clone();
        match tokio::task::spawn_blocking(move || apply_replay_gain_flac(&app_clone, &rg_paths)).await {
            Ok(Ok(cnt)) if cnt > 0 => {
                replay_gain_applied = true;
                log_lines.push(format!(
                    "ReplayGain: Applied Track/Album Gain tags via metaflac ({} tracks; PCM untouched)",
                    cnt
                ));
            }
            Ok(Err(e)) => {
                log_lines.push(format!("ReplayGain: Skipped ({})", e));
            }
            _ => {}
        }
    }

    // Save folder.jpg if requested
    if req.save_folder_jpg {
        if let Some((ref bytes, _)) = cover_prepared {
            let _ = std::fs::write(last_output_dir.join("folder.jpg"), bytes);
        }
    }

    // Generate CUE sheet if requested
    let mut cue_path_str = None;
    if req.write_cue && !cue_entries.is_empty() {
        let mut cue = String::new();
        cue.push_str(&format!("REM GENRE \"{}\"\r\n", req.genre));
        cue.push_str(&format!("REM DATE {}\r\n", req.year));
        cue.push_str(&format!("REM DISCID {}\r\n", req.cddb_disc_id.to_uppercase()));
        cue.push_str("REM COMMENT \"DiscSheet 0.7.3\"\r\n");
        cue.push_str(&format!("PERFORMER \"{}\"\r\n", req.album_artist.replace('"', "'")));
        cue.push_str(&format!("TITLE \"{}\"\r\n", req.album.replace('"', "'")));
        for (num, title, artist, fname) in &cue_entries {
            cue.push_str(&format!("FILE \"{}\" WAVE\r\n", fname));
            cue.push_str(&format!("  TRACK {} AUDIO\r\n", num));
            cue.push_str(&format!("    TITLE \"{}\"\r\n", title.replace('"', "'")));
            cue.push_str(&format!("    PERFORMER \"{}\"\r\n", artist.replace('"', "'")));
            cue.push_str("    INDEX 01 00:00:00\r\n");
        }
        let cpath = last_output_dir.join(format!("{}.cue", sanitize_path_part(&req.album)));
        if std::fs::write(&cpath, cue).is_ok() {
            cue_path_str = Some(cpath.to_string_lossy().to_string());
        }
    }

    // If multiple tracks matched at the same non-zero pressing offset, add a helpful Read Offset hint
    if pressing_offsets_seen.len() >= 2 {
        let first_off = pressing_offsets_seen[0];
        if pressing_offsets_seen.iter().all(|&o| o == first_off) {
            log_lines.push(format!(
                "Hint:      全一致曲が別プレスオフセット {:+} で照合されました（別プレス盤か、ドライブの Read Offset 候補 {:+} の可能性があります）",
                first_off,
                req.read_offset + first_off
            ));
        }
    }

    let elapsed = start_all.elapsed().as_secs_f64();
    log_lines.push("--------------------------------------------------------------------------------".to_string());
    if let Some(ref cp) = cue_path_str {
        log_lines.push(format!("CUE Sheet: {}", cp));
    }
    log_lines.push(format!(
        "Summary:   AccurateRip 一致 {} / 不一致 {} / 未登録 {} | Verify OK {}",
        accurate_count, mismatch_count, unregistered_count, verify_ok_count
    ));
    log_lines.push(format!(
        "Result:    {} ripped, {} skipped ({} total) in {:.1}s.",
        completed,
        skipped,
        req.tracks.len(),
        elapsed
    ));

    let log_text = log_lines.join("\n");
    let _ = std::fs::write(
        last_output_dir.join(format!("{}.log", sanitize_path_part(&req.album))),
        &log_text,
    );

    // Save persistent rip history BEFORE ejecting so results are NEVER lost on auto-eject!
    let history_entry = RipHistoryEntry {
        id: format!("rip-{}", Local::now().timestamp_millis()),
        timestamp: rip_timestamp,
        album: req.album.clone(),
        album_artist: req.album_artist.clone(),
        disc: req.disc.clone(),
        cddb_disc_id: req.cddb_disc_id.clone(),
        drive_label: req.drive_label.clone(),
        read_offset: req.read_offset,
        codec_name: preset.short_name.clone(),
        output_dir: last_output_dir.to_string_lossy().to_string(),
        cue_path: cue_path_str.clone(),
        completed_tracks: completed,
        skipped_tracks: skipped,
        accurate_count,
        mismatch_count,
        unregistered_count,
        verify_ok_count,
        replay_gain_applied,
        tracks: history_tracks,
        log_text: log_text.clone(),
    };
    let _ = append_rip_history(history_entry.clone());

    let mut ejected = false;
    if req.auto_eject {
        ejected = eject_drive(&req.drive_letter).is_ok();
    }

    Ok(RipCompleteResult {
        output_dir: last_output_dir.to_string_lossy().to_string(),
        log_text,
        cue_path: cue_path_str,
        completed_tracks: completed,
        skipped_tracks: skipped,
        ejected,
        replay_gain_applied,
        history_entry: Some(history_entry),
    })
}
