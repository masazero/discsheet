use crate::models::{CdTocInfo, CdTrackToc, DiscInspectionResult, DiscTrackEntry, DriveInfo};
use crate::offsets::lookup_drive_offset;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use sha1::{Digest, Sha1};

pub const CD_SECTOR_SIZE: usize = 2352;
pub const SECTORS_PER_SECOND: u32 = 75;

/// Compute classic 8-hex-digit CDDB / freedb Disc ID from track start LBAs (0-based, +150 pregap applied) and leadout LBA.
pub fn compute_cddb_disc_id(track_starts_lba: &[u32], leadout_lba: u32) -> String {
    let mut sum: u32 = 0;
    for &lba in track_starts_lba {
        let mut secs = (lba + 150) / SECTORS_PER_SECOND;
        while secs > 0 {
            sum += secs % 10;
            secs /= 10;
        }
    }
    let first_sec = (track_starts_lba.first().copied().unwrap_or(0) + 150) / SECTORS_PER_SECOND;
    let last_sec = (leadout_lba + 150) / SECTORS_PER_SECOND;
    let total_len = last_sec.saturating_sub(first_sec);
    let id = ((sum % 0xff) << 24) | (total_len << 8) | (track_starts_lba.len() as u32);
    format!("{:08x}", id)
}

/// Compute official MusicBrainz DiscID (SHA-1 over hex TOC string, custom base64url).
pub fn compute_mb_disc_id(first_track: u8, last_track: u8, leadout_lba: u32, track_starts_lba: &[u32]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(format!("{:02X}", first_track).as_bytes());
    hasher.update(format!("{:02X}", last_track).as_bytes());
    hasher.update(format!("{:08X}", leadout_lba + 150).as_bytes());
    for i in 0..99 {
        let offset = track_starts_lba.get(i).map(|&lba| lba + 150).unwrap_or(0);
        hasher.update(format!("{:08X}", offset).as_bytes());
    }
    let digest = hasher.finalize();
    STANDARD
        .encode(digest)
        .replace('+', ".")
        .replace('/', "_")
        .replace('=', "-")
}

/// Compute AccurateRip DiscID1 and DiscID2.
pub fn compute_accuraterip_ids(track_starts_lba: &[u32], leadout_lba: u32) -> (u32, u32) {
    let mut id1: u32 = 0;
    let mut id2: u32 = 0;
    for (idx, &lba) in track_starts_lba.iter().enumerate() {
        let track_num = (idx + 1) as u32;
        id1 = id1.wrapping_add(lba);
        id2 = id2.wrapping_add(lba.max(1).wrapping_mul(track_num));
    }
    let count = track_starts_lba.len() as u32;
    id1 = id1.wrapping_add(leadout_lba);
    id2 = id2.wrapping_add(leadout_lba.max(1).wrapping_mul(count + 1));
    (id1, id2)
}

/// Compute BOTH AccurateRip v1 and v2 CRCs for a single track's raw 16-bit stereo PCM bytes.
/// Returns `(ar_v1_crc, ar_v2_crc)`.
pub fn compute_accuraterip_crcs(
    pcm_bytes: &[u8],
    is_first_track: bool,
    is_last_track: bool,
) -> (u32, u32) {
    let total_samples = pcm_bytes.len() / 4; // 4 bytes per stereo 16-bit sample frame
    let skip_start = if is_first_track { 5 * 588 } else { 0 };
    let skip_end = if is_last_track { 5 * 588 } else { 0 };
    let end_idx = total_samples.saturating_sub(skip_end);

    let mut crc_v1: u32 = 0;
    let mut crc_v2: u32 = 0;
    for i in skip_start..end_idx {
        let off = i * 4;
        let sample_u32 = u32::from_le_bytes([
            pcm_bytes[off],
            pcm_bytes[off + 1],
            pcm_bytes[off + 2],
            pcm_bytes[off + 3],
        ]);
        let mult = (sample_u32 as u64) * ((i + 1) as u64);
        let hi = (mult >> 32) as u32;
        let lo = (mult & 0xFFFF_FFFF) as u32;
        crc_v1 = crc_v1.wrapping_add(lo);
        crc_v2 = crc_v2.wrapping_add(lo).wrapping_add(hi);
    }
    (crc_v1, crc_v2)
}

/// Sliding-window AccurateRip frame-450 offset detector (O(1) per sample).
/// Searches `delta` in `[-max_search .. +max_search]` around `center_sample` for any 588-sample
/// window whose AR v1 CRC (multiplier 1..=588) matches one of `target_offset_crcs`.
/// Returns deduplicated `(delta_samples, best_confidence)` sorted by confidence descending.
pub fn find_frame450_offset_matches(
    pcm_bytes: &[u8],
    center_sample: usize,
    max_search: usize,
    target_offset_crcs: &[(u32, u8)],
) -> Vec<(i32, u8)> {
    const WIN: usize = 588;
    let total_samples = pcm_bytes.len() / 4;
    if total_samples < WIN || target_offset_crcs.is_empty() {
        return Vec::new();
    }

    // Filter out zero target CRCs (silent frame 450 cannot identify offsets)
    let targets: Vec<(u32, u8)> = target_offset_crcs
        .iter()
        .copied()
        .filter(|&(c, _)| c != 0)
        .collect();
    if targets.is_empty() {
        return Vec::new();
    }

    let win_start = center_sample.saturating_sub(max_search);
    let max_k = total_samples - WIN;
    let win_end = center_sample.saturating_add(max_search).min(max_k);
    if win_start > win_end {
        return Vec::new();
    }

    let sample_at = |idx: usize| -> u32 {
        let off = idx * 4;
        u32::from_le_bytes([
            pcm_bytes[off],
            pcm_bytes[off + 1],
            pcm_bytes[off + 2],
            pcm_bytes[off + 3],
        ])
    };

    // Initial window [win_start .. win_start + 588)
    let mut w: u32 = 0;
    let mut s: u32 = 0;
    for j in 0..WIN {
        let x = sample_at(win_start + j);
        s = s.wrapping_add(x);
        w = w.wrapping_add(x.wrapping_mul((j + 1) as u32));
    }

    let mut matches: std::collections::HashMap<i32, u8> = std::collections::HashMap::new();
    let check_k = |k: usize, crc_val: u32, map: &mut std::collections::HashMap<i32, u8>| {
        if crc_val == 0 {
            return;
        }
        for &(target_crc, conf) in &targets {
            if crc_val == target_crc {
                let delta = (k as isize - center_sample as isize) as i32;
                let entry = map.entry(delta).or_insert(0);
                if conf > *entry {
                    *entry = conf;
                }
            }
        }
    };

    check_k(win_start, w, &mut matches);
    for k in win_start..win_end {
        let x_out = sample_at(k);
        let x_in = sample_at(k + WIN);
        w = w.wrapping_sub(s).wrapping_add(x_in.wrapping_mul(WIN as u32));
        s = s.wrapping_sub(x_out).wrapping_add(x_in);
        check_k(k + 1, w, &mut matches);
    }

    let mut out: Vec<(i32, u8)> = matches.into_iter().collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.abs().cmp(&b.0.abs())));
    out
}

pub fn format_duration_sec(sec: u32) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}

pub fn lba_to_msf_string(lba: u32) -> String {
    let total_frames = lba.saturating_add(150);
    let f = total_frames % 75;
    let total_sec = total_frames / 75;
    let s = total_sec % 60;
    let m = total_sec / 60;
    format!("{:02}:{:02}:{:02}", m, s, f)
}

pub fn media_family_from_profile(profile: u16) -> &'static str {
    match profile {
        0x0000 => "None",
        0x0008..=0x000A => "CD",
        0x0010..=0x002B => "DVD",
        0x0040..=0x0043 => "Blu-ray",
        0x0050..=0x0053 => "HD DVD",
        _ => "Unknown",
    }
}

/// Orange Book ATIP Lead-In Start Time (M, S, F) -> CD-R / CD-RW manufacturer lookup.
pub fn lookup_atip_manufacturer(m: u8, s: u8, f: u8) -> Option<&'static str> {
    let f_group = f / 10;
    match (m, s, f_group) {
        (97, 24, 0) => Some("Taiyo Yuden (太陽誘電)"),
        (97, 24, 1) => Some("Sony Corporation"),
        (97, 24, 2) | (97, 34, 2) => Some("Mitsubishi Chemical / Verbatim (三菱化学)"),
        (97, 25, 2) => Some("Hitachi Maxell (日立マクセル)"),
        (97, 15, 0) | (97, 32, 0) => Some("TDK Corporation"),
        (97, 15, 1) | (97, 31, 0) => Some("Ritek Co."),
        (97, 26, 6) => Some("CMC Magnetics"),
        (97, 27, 6) => Some("Ricoh Company (リコー)"),
        (97, 27, 5) => Some("Mitsui Chemicals (三井化学)"),
        (97, 28, 2) | (97, 17, 0) => Some("Moser Baer India"),
        (97, 26, 4) => Some("Fujifilm (富士フイルム)"),
        (97, 27, 4) => Some("Eastman Kodak"),
        (97, 26, 5) => Some("Lead Data"),
        (97, 32, 1) => Some("Prodisc Technology"),
        (97, 27, 1) => Some("Plasmon Data Systems"),
        (97, 26, 1) => Some("Postech Corporation"),
        (97, 22, 6) => Some("Acer / BenQ (Daxon)"),
        (97, 28, 6) => Some("Pioneer Video (パイオニア)"),
        (97, 25, 3) => Some("Infodisc Technology"),
        (97, 27, 2) | (97, 29, 0) => Some("Princo Corporation"),
        (97, 26, 2) => Some("SKC Co."),
        (97, 25, 6) | (97, 28, 1) => Some("Gigastorage"),
        _ => None,
    }
}

pub fn atip_dye_hint(f: u8, is_rw: bool) -> &'static str {
    if is_rw {
        return "Phase Change (CD-RW 書換型)";
    }
    match f % 10 {
        0..=4 => "Cyanine / Azo / Long Strategy (シアニン・アゾ系)",
        _ => "Phthalocyanine / Short Strategy (フタロシアニン系)",
    }
}

pub struct DiscClassification {
    pub category: String,
    pub title: String,
    pub explanation: String,
    pub features: Vec<String>,
}

#[allow(clippy::too_many_arguments)]
pub fn classify_disc(
    media_present: bool,
    media_family: &str,
    media_profile: &str,
    is_blank: bool,
    audio_track_count: u8,
    data_track_count: u8,
    session_count: u8,
    first_track_is_data: bool,
    pre_emphasis_count: usize,
    has_cd_text: bool,
    volume_label: Option<&str>,
    root_entries: &[String],
) -> DiscClassification {
    let mut features: Vec<String> = Vec::new();
    if !media_present {
        return DiscClassification {
            category: "empty".to_string(),
            title: "メディア未挿入".to_string(),
            explanation: "ドライブにディスクが挿入されていません。".to_string(),
            features,
        };
    }

    let prof = if media_profile.is_empty() {
        media_family
    } else {
        media_profile
    };

    if is_blank {
        features.push("未記録ブランクメディア (Empty)".to_string());
        return DiscClassification {
            category: "blank".to_string(),
            title: format!("ブランク {} (空ディスク)", prof),
            explanation: "未記録の空メディアです。音楽CDではないため取り込み対象外です。".to_string(),
            features,
        };
    }

    let lower_entries: Vec<String> = root_entries.iter().map(|e| e.to_ascii_lowercase()).collect();
    let has_entry = |name: &str| lower_entries.iter().any(|e| e == name);
    let has_prefix = |pfx: &str| lower_entries.iter().any(|e| e.starts_with(pfx));

    let has_video_ts = has_entry("video_ts");
    let has_audio_ts = has_entry("audio_ts");
    let has_bdmv = has_entry("bdmv");
    let has_ps_cnf = has_entry("system.cnf") || has_entry("psx.exe");
    let has_ps3 = has_entry("ps3_game");
    let has_xbox = has_entry("default.xbe") || has_entry("$systemupdate");
    let has_autorun = has_entry("autorun.inf") || has_entry("setup.exe");
    let has_cdplus = has_entry("cdplus");
    let has_cccd_hint = [
        "cdsplayer.exe",
        "labelgate",
        "magiqlip",
        "key2audio",
        "cactus",
        "xcp",
        "player.exe",
        "start.exe",
    ]
    .iter()
    .any(|kw| lower_entries.iter().any(|e| e.contains(kw)));

    if has_video_ts {
        features.push("VIDEO_TS 検出 (DVD-Video 構造)".to_string());
    }
    if has_audio_ts && !has_video_ts {
        features.push("AUDIO_TS 検出 (DVD-Audio 構造)".to_string());
    }
    if has_bdmv {
        features.push("BDMV 検出 (Blu-ray Video 構造)".to_string());
    }
    if has_ps_cnf || has_prefix("slpm_") || has_prefix("slps_") || has_prefix("scps_") || has_prefix("slus_") {
        features.push("PlayStation 系データ構造 (SYSTEM.CNF 等)".to_string());
    }
    if has_ps3 {
        features.push("PS3_GAME 検出 (PlayStation 3)".to_string());
    }
    if has_xbox {
        features.push("Xbox ゲーム構造検出".to_string());
    }
    if has_cdplus {
        features.push("CDPLUS フォルダ検出 (Blue Book CD-Extra)".to_string());
    }
    if has_autorun && audio_track_count == 0 {
        features.push("AUTORUN / SETUP 検出 (PCアプリ/ゲーム)".to_string());
    }
    if session_count > 1 {
        features.push(format!("マルチセッション ({} セッション)", session_count));
    }
    if data_track_count > 0 && audio_track_count > 0 {
        features.push(format!(
            "データトラック {} 件併載（取り込み時は自動除外）",
            data_track_count
        ));
    }
    if has_cccd_hint && audio_track_count > 0 && data_track_count > 0 {
        features.push("PC用再生ソフト／CCCD・LabelGate系データ領域の痕跡あり".to_string());
    }
    if pre_emphasis_count > 0 {
        features.push(format!(
            "Pre-emphasis フラグ検出 ({} トラック · 80年代CD等に多い高域強調)",
            pre_emphasis_count
        ));
    }
    if has_cd_text {
        features.push("CD-TEXT メタデータ収録".to_string());
    }
    if let Some(v) = volume_label.filter(|v| !v.trim().is_empty()) {
        features.push(format!("ボリューム名: {}", v.trim()));
    }

    // 1. Audio-rippable discs (CD-DA present)
    if audio_track_count > 0 {
        if first_track_is_data && data_track_count > 0 {
            if has_ps_cnf {
                return DiscClassification {
                    category: "game_disc".to_string(),
                    title: "ゲームディスク (PlayStation / Mixed Mode CD)".to_string(),
                    explanation: "先頭のデータトラック（ゲーム本体）と後半の音楽トラック（CD-DA BGM）が混在するディスクです。データトラックを自動除外して BGM のみ取り込めます。".to_string(),
                    features,
                };
            }
            return DiscClassification {
                category: "mixed_mode".to_string(),
                title: "Mixed Mode CD (先頭データ＋音楽トラック)".to_string(),
                explanation: "Track 1 がデータ領域（ゲームや PC データ等）、後半が CD-DA 音楽トラックの構成です。データ領域を安全に除外し、音楽トラックのみ取り込めます。".to_string(),
                features,
            };
        }
        if session_count > 1 && data_track_count > 0 {
            if has_cccd_hint {
                return DiscClassification {
                    category: "cd_extra".to_string(),
                    title: "CD-Extra / CCCD・LabelGate系マルチセッション".to_string(),
                    explanation: "Session 1 に音楽トラック、Session 2 に PC 用データ領域（専用プレーヤー等）を持つマルチセッション盤です。Session 1 の厳密な Lead-Out 範囲で CD-DA のみ安全に抽出します。".to_string(),
                    features,
                };
            }
            return DiscClassification {
                category: "cd_extra".to_string(),
                title: "CD-Extra / マルチセッション CD".to_string(),
                explanation: "Session 1 に音楽トラック、Session 2 に PC 用データ（特典映像・画像等）を収録した Blue Book 準拠ディスクです。音楽領域のみ安全に取り込めます。".to_string(),
                features,
            };
        }
        if data_track_count > 0 {
            return DiscClassification {
                category: "mixed_mode".to_string(),
                title: "Mixed Mode CD (データ併載)".to_string(),
                explanation: "音楽トラックとデータトラックが併載されたディスクです。データトラックを自動除外し、音楽トラックのみ取り込めます。".to_string(),
                features,
            };
        }
        return DiscClassification {
            category: "audio_cd".to_string(),
            title: "Audio CD (CD-DA)".to_string(),
            explanation: "標準的な Red Book 準拠の音楽CDです。そのまま AccurateRip / ビットパーフェクト取り込みに対応しています。".to_string(),
            features,
        };
    }

    // 2. Non-audio / non-CD discs
    if has_bdmv {
        return DiscClassification {
            category: "bd_video".to_string(),
            title: "Blu-ray Video (BDMV)".to_string(),
            explanation: "映像用 Blu-ray ディスクです。音楽CD（CD-DA）ではないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if has_ps3 {
        return DiscClassification {
            category: "game_disc".to_string(),
            title: "ゲームディスク (PlayStation 3 / BD)".to_string(),
            explanation: "PlayStation 3 用の Blu-ray ゲームディスクです。音楽CDではないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if has_video_ts {
        return DiscClassification {
            category: "dvd_video".to_string(),
            title: "DVD-Video".to_string(),
            explanation: "映像用 DVD-Video ディスクです。音楽CD（CD-DA）ではないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if has_audio_ts {
        return DiscClassification {
            category: "dvd_audio".to_string(),
            title: "DVD-Audio".to_string(),
            explanation: "DVD-Audio ディスクです。音楽CD（CD-DA）形式ではないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if has_ps_cnf {
        return DiscClassification {
            category: "game_disc".to_string(),
            title: format!("ゲームディスク (PlayStation / {})", prof),
            explanation: "PlayStation 系ゲームディスクです。CD-DA 音楽トラックを含まないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if has_xbox {
        return DiscClassification {
            category: "game_disc".to_string(),
            title: format!("ゲームディスク (Xbox / {})", prof),
            explanation: "Xbox 系ゲームディスクです。音楽CDではないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if media_family == "Blu-ray" {
        return DiscClassification {
            category: "bd_data".to_string(),
            title: format!("データ Blu-ray ({})", prof),
            explanation: "Blu-ray データディスクです。音楽CD（CD-DA）ではないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if media_family == "DVD" {
        return DiscClassification {
            category: "dvd_data".to_string(),
            title: format!("データ DVD ({})", prof),
            explanation: "DVD データディスクです。音楽CD（CD-DA）ではないため取り込み対象外です。".to_string(),
            features,
        };
    }
    if media_family == "CD" {
        if has_autorun {
            return DiscClassification {
                category: "data_cd".to_string(),
                title: format!("PC データ / ゲーム CD ({})", prof),
                explanation: "オーディオトラックを含まない PC 向けデータ／ゲーム CD です。音楽CDではないため取り込み対象外です。".to_string(),
                features,
            };
        }
        return DiscClassification {
            category: "data_cd".to_string(),
            title: format!("データ CD ({})", prof),
            explanation: "オーディオトラックを含まないデータ専用 CD です。音楽CD（CD-DA）ではないため取り込み対象外です。".to_string(),
            features,
        };
    }

    DiscClassification {
        category: "unknown".to_string(),
        title: format!("非音楽メディア ({})", if prof.is_empty() { "不明" } else { prof }),
        explanation: "音楽CD（CD-DA）ではないディスクが挿入されています。".to_string(),
        features,
    }
}

#[derive(Debug, Clone, Default)]
pub struct ChunkReadStats {
    pub retried: bool,
    pub scsi_recovered_sectors: u32,
    pub interpolated_lbas: Vec<u32>,
}

/// Click-free linear stereo 16-bit LE PCM interpolation over uncorrectable CD-DA sectors
/// (mimicking a hardware CD player's CIRC error concealment for intentional CCCD/scratch errors).
pub fn interpolate_bad_sectors(buf: &mut [u8], bad_flags: &[bool], prev_tail_frame: Option<[u8; 4]>) {
    const FRAMES_PER_SECTOR: usize = 588;
    let sector_count = bad_flags.len();
    if sector_count == 0 || buf.len() < sector_count * CD_SECTOR_SIZE {
        return;
    }

    let read_frame = |data: &[u8], frame_idx: usize| -> (i32, i32) {
        let off = frame_idx * 4;
        let l = i16::from_le_bytes([data[off], data[off + 1]]) as i32;
        let r = i16::from_le_bytes([data[off + 2], data[off + 3]]) as i32;
        (l, r)
    };

    let mut s = 0usize;
    while s < sector_count {
        if !bad_flags[s] {
            s += 1;
            continue;
        }
        let run_start = s;
        while s < sector_count && bad_flags[s] {
            s += 1;
        }
        let run_end = s;

        let (l0, r0) = if run_start > 0 {
            read_frame(buf, run_start * FRAMES_PER_SECTOR - 1)
        } else if let Some(prev) = prev_tail_frame {
            (
                i16::from_le_bytes([prev[0], prev[1]]) as i32,
                i16::from_le_bytes([prev[2], prev[3]]) as i32,
            )
        } else {
            (0, 0)
        };

        let (l1, r1) = if run_end < sector_count {
            read_frame(buf, run_end * FRAMES_PER_SECTOR)
        } else {
            (0, 0)
        };

        let start_frame = run_start * FRAMES_PER_SECTOR;
        let end_frame = run_end * FRAMES_PER_SECTOR;
        let total_frames = end_frame - start_frame;
        let denom = (total_frames + 1) as f64;

        for i in 0..total_frames {
            let t = ((i + 1) as f64) / denom;
            let l = ((l0 as f64) + ((l1 - l0) as f64) * t)
                .round()
                .clamp(i16::MIN as f64, i16::MAX as f64) as i16;
            let r = ((r0 as f64) + ((r1 - r0) as f64) * t)
                .round()
                .clamp(i16::MIN as f64, i16::MAX as f64) as i16;
            let off = (start_frame + i) * 4;
            let lb = l.to_le_bytes();
            let rb = r.to_le_bytes();
            buf[off] = lb[0];
            buf[off + 1] = lb[1];
            buf[off + 2] = rb[0];
            buf[off + 3] = rb[1];
        }
    }
}

// =============================================================================
// WINDOWS NATIVE WIN32 CD-ROM IMPLEMENTATION
// =============================================================================
#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW,
        GetVolumeInformationW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Diagnostics::Debug::{
        SetThreadErrorMode, SEM_FAILCRITICALERRORS,
    };
    use windows_sys::Win32::System::Ioctl::{
        IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_QUERY_PROPERTY,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const DRIVE_CDROM_TYPE: u32 = 5;
    const IOCTL_CDROM_READ_TOC: u32 = 0x00024000;
    const IOCTL_CDROM_READ_TOC_EX: u32 = 0x00024054;
    const IOCTL_CDROM_RAW_READ: u32 = 0x0002403E;
    const IOCTL_SCSI_PASS_THROUGH_DIRECT: u32 = 0x0004D014;
    const SCSI_IOCTL_DATA_IN: u8 = 1;
    // Standard Blue Book (CD-Extra / Multisession) Lead-Out (6750) + Lead-In (4500) + Pregap (150) = 11400 sectors (2:32)
    const MULTISESSION_GAP_SECTORS: u32 = 11_400;

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct CdromReadTocEx {
        // Bitfield in ntddcdrm.h: Format (bits 0..3), Reserved1 (bits 4..6), Msf (bit 7)
        format_and_msf: u8,
        session_track: u8,
        reserved2: u8,
        reserved3: u8,
    }

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct TrackData {
        reserved: u8,
        control_adr: u8,
        track_number: u8,
        reserved1: u8,
        address: [u8; 4], // MSF: [0]=0, [1]=M, [2]=S, [3]=F
    }

    #[repr(C)]
    struct CdromToc {
        length: [u8; 2],
        first_track: u8,
        last_track: u8,
        track_data: [TrackData; 100],
    }

    #[repr(C)]
    struct RawReadInfo {
        disk_offset: i64,
        sector_count: u32,
        track_mode: u32, // 2 = CDDA
    }

    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional_parameters: [u8; 1],
    }

    #[repr(C)]
    struct ScsiPassThroughDirect {
        length: u16,
        scsi_status: u8,
        path_id: u8,
        target_id: u8,
        lun: u8,
        cdb_length: u8,
        sense_info_length: u8,
        data_in: u8,
        data_transfer_length: u32,
        time_out_value: u32,
        data_buffer: *mut c_void,
        sense_info_offset: u32,
        cdb: [u8; 16],
    }

    #[repr(C)]
    struct ScsiPassThroughDirectWithSense {
        sptd: ScsiPassThroughDirect,
        sense: [u8; 32],
    }

    #[derive(Default)]
    struct StorageDescriptorInfo {
        vendor: String,
        product: String,
        firmware: String,
        serial_number: String,
        bus_type: String,
    }

    #[derive(Default)]
    struct ScsiCapabilitiesInfo {
        loading_mechanism: String,
        buffer_kb: u32,
        max_read_speed_kbps: u32,
        max_read_speed_x: u32,
        current_read_speed_x: u32,
        cdda_supported: Option<bool>,
        accurate_stream: Option<bool>,
        c2_pointers: Option<bool>,
        rw_subchannel: Option<bool>,
        isrc_supported: Option<bool>,
        upc_supported: Option<bool>,
        multi_session_supported: Option<bool>,
        cd_text_supported: Option<bool>,
        full_toc_supported: Option<bool>,
        current_media: String,
        supported_media: Vec<String>,
    }

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn open_drive_handle_access(drive_letter: &str, access: u32) -> Result<HANDLE, String> {
        let letter = drive_letter.trim_end_matches('\\').trim_end_matches(':');
        let path = format!("\\\\.\\{}:", letter);
        let wide = to_wide_null(&path);
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            Err(format!("光学ドライブ {}: を開けませんでした（権限またはメディア未挿入）", letter))
        } else {
            Ok(handle)
        }
    }

    fn open_drive_handle(drive_letter: &str) -> Result<HANDLE, String> {
        open_drive_handle_access(drive_letter, GENERIC_READ)
    }

    fn open_drive_handle_rw_or_r(drive_letter: &str) -> Result<HANDLE, String> {
        open_drive_handle_access(drive_letter, GENERIC_READ | GENERIC_WRITE)
            .or_else(|_| open_drive_handle_access(drive_letter, GENERIC_READ))
    }

    fn bus_type_name(code: u32) -> String {
        match code {
            1 => "SCSI",
            2 => "ATAPI",
            3 => "ATA",
            4 => "IEEE 1394",
            5 => "SSA",
            6 => "Fibre Channel",
            7 => "USB",
            8 => "RAID",
            9 => "iSCSI",
            10 => "SAS",
            11 => "SATA",
            12 => "SD",
            13 => "MMC",
            14 => "Virtual",
            15 => "File-Backed Virtual",
            17 => "NVMe",
            _ => "",
        }
        .to_string()
    }

    fn query_storage_descriptor(handle: HANDLE) -> StorageDescriptorInfo {
        let mut info = StorageDescriptorInfo::default();
        let query = StoragePropertyQuery {
            property_id: 0, // StorageDeviceProperty
            query_type: 0,  // PropertyStandardQuery
            additional_parameters: [0],
        };
        let mut out_buf = vec![0u8; 1024];
        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                &query as *const _ as *const _,
                std::mem::size_of::<StoragePropertyQuery>() as u32,
                out_buf.as_mut_ptr() as *mut _,
                out_buf.len() as u32,
                &mut bytes_returned,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || bytes_returned < 32 {
            return info;
        }
        let vendor_off = u32::from_le_bytes(out_buf[12..16].try_into().unwrap_or([0; 4])) as usize;
        let product_off = u32::from_le_bytes(out_buf[16..20].try_into().unwrap_or([0; 4])) as usize;
        let rev_off = u32::from_le_bytes(out_buf[20..24].try_into().unwrap_or([0; 4])) as usize;
        let serial_off = u32::from_le_bytes(out_buf[24..28].try_into().unwrap_or([0; 4])) as usize;
        let bus_code = u32::from_le_bytes(out_buf[28..32].try_into().unwrap_or([0; 4]));

        let read_cstr = |off: usize| -> String {
            if off == 0 || off >= out_buf.len() {
                return String::new();
            }
            let end = out_buf[off..]
                .iter()
                .position(|&b| b == 0)
                .map(|p| off + p)
                .unwrap_or(out_buf.len());
            String::from_utf8_lossy(&out_buf[off..end])
                .chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .to_string()
        };

        info.vendor = read_cstr(vendor_off);
        info.product = read_cstr(product_off);
        info.firmware = read_cstr(rev_off);
        info.serial_number = read_cstr(serial_off);
        info.bus_type = bus_type_name(bus_code);
        info
    }

    fn query_drive_model(handle: HANDLE, fallback: &str) -> String {
        let d = query_storage_descriptor(handle);
        let combined = format!("{} {}", d.vendor, d.product).trim().to_string();
        if combined.is_empty() {
            fallback.to_string()
        } else {
            combined
        }
    }

    fn scsi_read_cmd_timeout(handle: HANDLE, cdb: &[u8], data_buf: &mut [u8], timeout_sec: u32) -> bool {
        if cdb.len() > 16 || data_buf.is_empty() {
            return false;
        }
        let mut cdb_arr = [0u8; 16];
        cdb_arr[..cdb.len()].copy_from_slice(cdb);

        let mut req = ScsiPassThroughDirectWithSense {
            sptd: ScsiPassThroughDirect {
                length: std::mem::size_of::<ScsiPassThroughDirect>() as u16,
                scsi_status: 0,
                path_id: 0,
                target_id: 0,
                lun: 0,
                cdb_length: cdb.len() as u8,
                sense_info_length: 32,
                data_in: SCSI_IOCTL_DATA_IN,
                data_transfer_length: data_buf.len() as u32,
                time_out_value: timeout_sec.max(1),
                data_buffer: data_buf.as_mut_ptr() as *mut c_void,
                sense_info_offset: std::mem::size_of::<ScsiPassThroughDirect>() as u32,
                cdb: cdb_arr,
            },
            sense: [0u8; 32],
        };

        let mut bytes_returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_SCSI_PASS_THROUGH_DIRECT,
                &mut req as *mut _ as *mut _,
                std::mem::size_of::<ScsiPassThroughDirectWithSense>() as u32,
                &mut req as *mut _ as *mut _,
                std::mem::size_of::<ScsiPassThroughDirectWithSense>() as u32,
                &mut bytes_returned,
                std::ptr::null_mut(),
            )
        };
        ok != 0 && req.sptd.scsi_status == 0
    }

    fn scsi_read_cmd(handle: HANDLE, cdb: &[u8], data_buf: &mut [u8]) -> bool {
        scsi_read_cmd_timeout(handle, cdb, data_buf, 5)
    }

    fn mmc_profile_name(profile: u16) -> Option<&'static str> {
        match profile {
            0x0008 => Some("CD-ROM"),
            0x0009 => Some("CD-R"),
            0x000A => Some("CD-RW"),
            0x0010 => Some("DVD-ROM"),
            0x0011 => Some("DVD-R"),
            0x0012 => Some("DVD-RAM"),
            0x0013 | 0x0014 => Some("DVD-RW"),
            0x0015 | 0x0016 => Some("DVD-R DL"),
            0x001A => Some("DVD+RW"),
            0x001B => Some("DVD+R"),
            0x002B => Some("DVD+R DL"),
            0x0040 => Some("BD-ROM"),
            0x0041 | 0x0042 => Some("BD-R"),
            0x0043 => Some("BD-RE"),
            _ => None,
        }
    }

    fn query_scsi_capabilities(handle: HANDLE, has_audio_cd: bool) -> ScsiCapabilitiesInfo {
        let mut caps = ScsiCapabilitiesInfo::default();
        let mut media_list: Vec<String> = Vec::new();
        let mut push_media = |label: &str| {
            if !media_list.iter().any(|m| m == label) {
                media_list.push(label.to_string());
            }
        };

        // 1. SCSI MODE SENSE (10) — Page 0x2A (MM Capabilities & Mechanical Status)
        let mut page_buf = [0u8; 128];
        let cdb_mode_sense = [0x5A, 0x00, 0x2A, 0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x00];
        if scsi_read_cmd(handle, &cdb_mode_sense, &mut page_buf) {
            let bd_len = u16::from_be_bytes([page_buf[6], page_buf[7]]) as usize;
            let off = 8 + bd_len;
            if off + 16 <= page_buf.len() && (page_buf[off] & 0x3F) == 0x2A {
                let page = &page_buf[off..];
                let r_caps = page[2];
                let w_caps = page[3];
                let multi_flags = page[4];
                let cdda_flags = page[5];
                let mech_flags = page[6];

                if (r_caps & 0x01) != 0 || (w_caps & 0x01) != 0 {
                    push_media("CD-R");
                }
                if (r_caps & 0x02) != 0 || (w_caps & 0x02) != 0 {
                    push_media("CD-RW");
                }
                if (r_caps & 0x08) != 0 {
                    push_media("DVD-ROM");
                }
                if (r_caps & 0x10) != 0 || (w_caps & 0x10) != 0 {
                    push_media("DVD-R");
                }
                if (r_caps & 0x20) != 0 || (w_caps & 0x20) != 0 {
                    push_media("DVD-RAM");
                }

                // MMC-3/MMC-6 Mode Page 0x2A byte 4 bit 6 = Multi-Session support (CD-Extra / Multisession)
                caps.multi_session_supported = Some((multi_flags & 0x40) != 0);
                caps.cdda_supported = Some((cdda_flags & 0x01) != 0);
                caps.accurate_stream = Some((cdda_flags & 0x02) != 0);
                caps.rw_subchannel = Some((cdda_flags & 0x04) != 0);
                caps.c2_pointers = Some((cdda_flags & 0x10) != 0);
                caps.upc_supported = Some((cdda_flags & 0x40) != 0);
                caps.isrc_supported = Some((cdda_flags & 0x80) != 0);

                caps.loading_mechanism = match (mech_flags >> 5) & 0x07 {
                    0 => "キャディ式",
                    1 => "トレイ式",
                    2 => "ポップアップ式 (スリム)",
                    4 => "チェンジャー式",
                    5 => "スロットイン式",
                    _ => "",
                }
                .to_string();

                let max_kbps = u16::from_be_bytes([page[8], page[9]]) as u32;
                let buf_kb = u16::from_be_bytes([page[12], page[13]]) as u32;
                let cur_kbps = u16::from_be_bytes([page[14], page[15]]) as u32;

                caps.max_read_speed_kbps = max_kbps;
                if max_kbps > 0 {
                    caps.max_read_speed_x = ((max_kbps as f64) / 176.4).round() as u32;
                }
                if cur_kbps > 0 {
                    caps.current_read_speed_x = ((cur_kbps as f64) / 176.4).round() as u32;
                }
                caps.buffer_kb = buf_kb;
            }
        }

        // 2. SCSI GET CONFIGURATION (0x46) — Current Profile & Supported Profile List (Feature 0x0000)
        let mut cfg_buf = [0u8; 256];
        let cdb_get_cfg = [0x46, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00];
        if scsi_read_cmd(handle, &cdb_get_cfg, &mut cfg_buf) {
            let cur_profile = u16::from_be_bytes([cfg_buf[6], cfg_buf[7]]);
            if cur_profile == 0 {
                caps.current_media = "メディア未挿入".to_string();
            } else if let Some(name) = mmc_profile_name(cur_profile) {
                caps.current_media = if has_audio_cd && (cur_profile == 0x0008 || cur_profile == 0x0009 || cur_profile == 0x000A) {
                    format!("{} (音楽CD)", name)
                } else {
                    name.to_string()
                };
            }

            // Parse Profile List Feature (0x0000) if present at byte 8
            if cfg_buf.len() >= 12 && cfg_buf[8] == 0x00 && cfg_buf[9] == 0x00 {
                let add_len = cfg_buf[11] as usize;
                let end = (12 + add_len).min(cfg_buf.len());
                let mut idx = 12;
                while idx + 4 <= end {
                    let prof = u16::from_be_bytes([cfg_buf[idx], cfg_buf[idx + 1]]);
                    if let Some(name) = mmc_profile_name(prof) {
                        push_media(name);
                    }
                    idx += 4;
                }
            }
        }

        // 3. SCSI GET CONFIGURATION (0x46) — Feature 0x001E (CD Read: CD-Text, C2, DAP)
        let mut cdread_buf = [0u8; 32];
        let cdb_cdread = [0x46, 0x02, 0x00, 0x1E, 0x00, 0x00, 0x00, 0x00, 0x20, 0x00];
        if scsi_read_cmd(handle, &cdb_cdread, &mut cdread_buf)
            && cdread_buf[8] == 0x00
            && cdread_buf[9] == 0x1E
            && cdread_buf[11] >= 1
        {
            let flags = cdread_buf[12];
            caps.cd_text_supported = Some((flags & 0x01) != 0);
            if caps.c2_pointers.is_none() {
                caps.c2_pointers = Some((flags & 0x02) != 0);
            }
        } else if caps.cd_text_supported.is_none() {
            caps.cd_text_supported = caps.rw_subchannel;
        }

        // 4. Probe Full TOC (IOCTL_CDROM_READ_TOC_EX Format 0x02) when a disc is inserted
        if has_audio_cd {
            caps.full_toc_supported = Some(query_full_toc(handle).is_some());
        }

        if caps.current_media.is_empty() {
            caps.current_media = if has_audio_cd {
                "音楽CD".to_string()
            } else {
                "メディア未挿入".to_string()
            };
        }

        caps.supported_media = media_list;
        caps
    }

    struct FullTocSummary {
        session_count: u8,
        session1_leadout_lba: Option<u32>,
        track_sessions: std::collections::HashMap<u8, u8>,
    }

    /// Query Windows IOCTL_CDROM_READ_TOC_EX (Format 0x02 = Full TOC, MSF=1) to obtain exact
    /// session count, per-track sessions, and Session 1's true Lead-Out LBA (point 0xA2) per Blue Book spec.
    fn query_full_toc(handle: HANDLE) -> Option<FullTocSummary> {
        let req = CdromReadTocEx {
            format_and_msf: 0x02 | 0x80, // CDROM_READ_TOC_EX_FORMAT_FULL_TOC (2) | Msf (bit 7)
            session_track: 0,
            reserved2: 0,
            reserved3: 0,
        };
        let mut out_buf = vec![0u8; 4096];
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_CDROM_READ_TOC_EX,
                &req as *const _ as *const _,
                std::mem::size_of::<CdromReadTocEx>() as u32,
                out_buf.as_mut_ptr() as *mut _,
                out_buf.len() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || returned < 15 {
            return None;
        }
        let data_len = u16::from_be_bytes([out_buf[0], out_buf[1]]) as usize;
        let total_bytes = (data_len + 2).min(returned as usize).min(out_buf.len());
        if total_bytes < 15 {
            return None;
        }
        let first_sess = out_buf[2].max(1);
        let last_sess = out_buf[3].max(first_sess);
        let session_count = last_sess.saturating_sub(first_sess).saturating_add(1);

        let mut session1_leadout_lba: Option<u32> = None;
        let mut track_sessions: std::collections::HashMap<u8, u8> = std::collections::HashMap::new();
        let mut off = 4usize;
        while off + 11 <= total_bytes {
            let sess = out_buf[off];
            let adr = (out_buf[off + 1] >> 4) & 0x0F;
            let point = out_buf[off + 3];
            if adr == 1 {
                if sess == 1 && point == 0xA2 && session1_leadout_lba.is_none() {
                    let m = out_buf[off + 8] as u32;
                    let s = out_buf[off + 9] as u32;
                    let f = out_buf[off + 10] as u32;
                    session1_leadout_lba = Some(((m * 60 + s) * 75 + f).saturating_sub(150));
                } else if (1..=99).contains(&point) {
                    track_sessions.entry(point).or_insert(sess.max(1));
                }
            }
            off += 11;
        }

        Some(FullTocSummary {
            session_count,
            session1_leadout_lba,
            track_sessions,
        })
    }

    fn query_current_profile(handle: HANDLE) -> u16 {
        let mut cfg_buf = [0u8; 16];
        let cdb = [0x46, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00];
        if scsi_read_cmd(handle, &cdb, &mut cfg_buf) {
            u16::from_be_bytes([cfg_buf[6], cfg_buf[7]])
        } else {
            0
        }
    }

    #[derive(Default)]
    struct ScsiDiscInfo {
        disc_status_code: Option<u8>, // 0=Empty, 1=Incomplete, 2=Complete, 3=Other
        erasable: Option<bool>,
        session_count: Option<u8>,
    }

    /// SCSI READ DISC INFORMATION (0x51) — read-only query for finalized/appendable/blank status & sessions.
    fn query_disc_info(handle: HANDLE) -> ScsiDiscInfo {
        let mut buf = [0u8; 32];
        let cdb = [0x51, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x00];
        if !scsi_read_cmd(handle, &cdb, &mut buf) {
            return ScsiDiscInfo::default();
        }
        let status_code = buf[2] & 0x03;
        let erasable = (buf[2] & 0x10) != 0;
        let sessions = ((buf[9] as u16) << 8) | (buf[4] as u16);
        ScsiDiscInfo {
            disc_status_code: Some(status_code),
            erasable: Some(erasable),
            session_count: if sessions > 0 && sessions <= 99 {
                Some(sessions as u8)
            } else {
                None
            },
        }
    }

    /// SCSI READ CAPACITY (10) (0x25) — returns total disc capacity in bytes.
    fn query_read_capacity(handle: HANDLE) -> Option<u64> {
        let mut buf = [0u8; 8];
        let cdb = [0x25, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        if !scsi_read_cmd(handle, &cdb, &mut buf) {
            return None;
        }
        let last_lba = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as u64;
        let block_len = u32::from_be_bytes([buf[4], buf[5], buf[6], buf[7]]) as u64;
        if block_len == 0 || last_lba == 0 {
            return None;
        }
        Some(last_lba.saturating_add(1).saturating_mul(block_len))
    }

    /// SCSI READ SUB-CHANNEL (0x42) Format 0x02 — Media Catalog Number (UPC/EAN barcode).
    fn query_mcn_upc(handle: HANDLE) -> Option<String> {
        let mut buf = [0u8; 24];
        let cdb = [0x42, 0x00, 0x40, 0x02, 0x00, 0x00, 0x00, 0x00, 0x18, 0x00];
        if !scsi_read_cmd(handle, &cdb, &mut buf) {
            return None;
        }
        if (buf[8] & 0x80) == 0 {
            return None;
        }
        let raw = String::from_utf8_lossy(&buf[9..22]).trim().to_string();
        if raw.len() >= 12 && raw.chars().all(|c| c.is_ascii_digit()) && raw.chars().any(|c| c != '0') {
            Some(raw)
        } else {
            None
        }
    }

    /// SCSI READ TOC/PMA/ATIP (0x43) Format 0x04 — CD-R / CD-RW manufacturer & dye hint.
    fn query_atip(handle: HANDLE) -> (Option<String>, Option<String>, Option<String>) {
        let mut buf = [0u8; 32];
        let cdb = [0x43, 0x02, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x00];
        if !scsi_read_cmd(handle, &cdb, &mut buf) {
            return (None, None, None);
        }
        let data_len = u16::from_be_bytes([buf[0], buf[1]]) as usize;
        if data_len < 10 {
            return (None, None, None);
        }
        let is_rw = (buf[6] & 0x40) != 0;
        let m = buf[8];
        let s = buf[9];
        let f = buf[10];
        if m == 0 && s == 0 && f == 0 {
            return (None, None, None);
        }
        let lead_in = format!("{:02}m{:02}s{:02}f", m, s, f);
        let maker = lookup_atip_manufacturer(m, s, f)
            .map(|x| x.to_string())
            .or_else(|| Some(format!("不明メーカー (ATIP {})", lead_in)));
        let disc_type = Some(atip_dye_hint(f, is_rw).to_string());
        (maker, Some(lead_in), disc_type)
    }

    /// SCSI READ TOC/PMA/ATIP (0x43) Format 0x05 — detect CD-TEXT & extract album title / performer (Track 0).
    fn query_cd_text(handle: HANDLE) -> (bool, Option<String>, Option<String>) {
        let mut buf = vec![0u8; 2048];
        let cdb = [0x43, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00];
        if !scsi_read_cmd(handle, &cdb, &mut buf) {
            return (false, None, None);
        }
        let data_len = u16::from_be_bytes([buf[0], buf[1]]) as usize;
        if data_len < 18 {
            return (false, None, None);
        }
        let total = (data_len + 2).min(buf.len());
        let mut title_bytes: Vec<u8> = Vec::new();
        let mut perf_bytes: Vec<u8> = Vec::new();
        let mut title_done = false;
        let mut perf_done = false;
        let mut off = 4usize;
        let mut pack_count = 0usize;

        while off + 18 <= total {
            let pack_type = buf[off];
            let track_num = buf[off + 1] & 0x7F;
            let block_char = buf[off + 3];
            let block_num = (block_char >> 4) & 0x07;
            if (0x80..=0x8F).contains(&pack_type) {
                pack_count += 1;
            }
            if block_num == 0 && track_num == 0 {
                let payload = &buf[off + 4..off + 16];
                if pack_type == 0x80 && !title_done {
                    for &b in payload {
                        if b == 0 {
                            title_done = true;
                            break;
                        }
                        title_bytes.push(b);
                    }
                } else if pack_type == 0x81 && !perf_done {
                    for &b in payload {
                        if b == 0 {
                            perf_done = true;
                            break;
                        }
                        perf_bytes.push(b);
                    }
                }
            }
            off += 18;
        }

        let decode_ct = |bytes: &[u8]| -> Option<String> {
            if bytes.is_empty() {
                return None;
            }
            let s = if let Ok(u) = std::str::from_utf8(bytes) {
                u.to_string()
            } else {
                let (cow, _, _) = encoding_rs::SHIFT_JIS.decode(bytes);
                cow.into_owned()
            };
            let trimmed = s.trim().to_string();
            if trimmed.is_empty() { None } else { Some(trimmed) }
        };

        (pack_count > 0, decode_ct(&title_bytes), decode_ct(&perf_bytes))
    }

    #[derive(Default)]
    struct VolumeFsInfo {
        volume_label: Option<String>,
        file_system: Option<String>,
        total_bytes: u64,
        root_entries: Vec<String>,
    }

    /// Safely query Windows volume metadata and root entries (guarded by SEM_FAILCRITICALERRORS so
    /// Windows never pops up a "Please insert a disk" system modal dialog).
    fn query_volume_and_root_safe(drive_letter: &str, read_root: bool) -> VolumeFsInfo {
        let mut info = VolumeFsInfo::default();
        let letter = drive_letter.trim_end_matches('\\').trim_end_matches(':');
        let root_str = format!("{}:\\", letter);
        let root_wide = to_wide_null(&root_str);

        let mut old_mode: u32 = 0;
        unsafe {
            SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut old_mode);
        }

        let mut vol_buf = [0u16; 260];
        let mut fs_buf = [0u16; 64];
        let ok = unsafe {
            GetVolumeInformationW(
                root_wide.as_ptr(),
                vol_buf.as_mut_ptr(),
                vol_buf.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_buf.as_mut_ptr(),
                fs_buf.len() as u32,
            )
        };
        if ok != 0 {
            let vlen = vol_buf.iter().position(|&c| c == 0).unwrap_or(vol_buf.len());
            let v = String::from_utf16_lossy(&vol_buf[..vlen]).trim().to_string();
            if !v.is_empty() {
                info.volume_label = Some(v);
            }
            let flen = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
            let f = String::from_utf16_lossy(&fs_buf[..flen]).trim().to_string();
            if !f.is_empty() {
                info.file_system = Some(f);
            }

            let mut total: u64 = 0;
            let sz_ok = unsafe {
                GetDiskFreeSpaceExW(
                    root_wide.as_ptr(),
                    std::ptr::null_mut(),
                    &mut total,
                    std::ptr::null_mut(),
                )
            };
            if sz_ok != 0 {
                info.total_bytes = total;
            }

            if read_root {
                if let Ok(rd) = std::fs::read_dir(&root_str) {
                    let mut names: Vec<String> = rd
                        .flatten()
                        .filter_map(|e| e.file_name().into_string().ok())
                        .collect();
                    names.sort_by_key(|a| a.to_ascii_lowercase());
                    names.truncate(24);
                    info.root_entries = names;
                }
            }
        }

        unsafe {
            let mut _discard: u32 = 0;
            SetThreadErrorMode(old_mode, &mut _discard);
        }

        info
    }

    fn msf_to_lba(addr: [u8; 4]) -> u32 {
        let m = addr[1] as u32;
        let s = addr[2] as u32;
        let f = addr[3] as u32;
        ((m * 60 + s) * 75 + f).saturating_sub(150)
    }

    pub fn list_drives() -> Vec<DriveInfo> {
        let mut buf = vec![0u16; 256];
        let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) } as usize;
        let mut drives = Vec::new();
        if len == 0 {
            return drives;
        }
        for slice in buf[..len].split(|&c| c == 0) {
            if slice.is_empty() {
                continue;
            }
            let root = String::from_utf16_lossy(slice);
            let wide = to_wide_null(&root);
            let dtype = unsafe { GetDriveTypeW(wide.as_ptr()) };
            if dtype == DRIVE_CDROM_TYPE {
                let letter = root.trim_end_matches('\\').to_string();
                let mut label = format!("Optical Drive ({})", letter);
                let mut desc = StorageDescriptorInfo::default();
                let mut caps = ScsiCapabilitiesInfo::default();
                let mut has_audio_cd = false;
                let mut track_count = 0u8;

                if let Ok(toc) = read_toc(&letter) {
                    has_audio_cd = !toc.tracks.is_empty();
                    track_count = toc.tracks.len() as u8;
                }

                if let Ok(h) = open_drive_handle_rw_or_r(&letter) {
                    desc = query_storage_descriptor(h);
                    let combined = format!("{} {}", desc.vendor, desc.product).trim().to_string();
                    if !combined.is_empty() {
                        label = combined;
                    }
                    caps = query_scsi_capabilities(h, has_audio_cd);
                    unsafe { CloseHandle(h) };
                }

                let (read_offset, offset_verified) = lookup_drive_offset(&label);
                drives.push(DriveInfo {
                    letter,
                    label,
                    vendor: desc.vendor,
                    product: desc.product,
                    firmware: desc.firmware,
                    serial_number: desc.serial_number,
                    bus_type: desc.bus_type,
                    loading_mechanism: caps.loading_mechanism,
                    buffer_kb: caps.buffer_kb,
                    max_read_speed_kbps: caps.max_read_speed_kbps,
                    max_read_speed_x: caps.max_read_speed_x,
                    current_read_speed_x: caps.current_read_speed_x,
                    cdda_supported: caps.cdda_supported,
                    accurate_stream: caps.accurate_stream,
                    c2_pointers: caps.c2_pointers,
                    rw_subchannel: caps.rw_subchannel,
                    isrc_supported: caps.isrc_supported,
                    upc_supported: caps.upc_supported,
                    multi_session_supported: caps.multi_session_supported,
                    cd_text_supported: caps.cd_text_supported,
                    full_toc_supported: caps.full_toc_supported,
                    current_media: caps.current_media,
                    supported_media: caps.supported_media,
                    has_audio_cd,
                    track_count,
                    read_offset,
                    offset_verified,
                });
            }
        }
        drives
    }

    pub fn read_toc(drive_letter: &str) -> Result<CdTocInfo, String> {
        let handle = open_drive_handle(drive_letter)?;
        let drive_label = query_drive_model(handle, drive_letter);
        let full_toc = query_full_toc(handle);
        let mut toc = CdromToc {
            length: [0; 2],
            first_track: 0,
            last_track: 0,
            track_data: [TrackData::default(); 100],
        };
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_CDROM_READ_TOC,
                std::ptr::null(),
                0,
                &mut toc as *mut _ as *mut _,
                std::mem::size_of::<CdromToc>() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        unsafe { CloseHandle(handle) };

        if ok == 0 || toc.last_track < toc.first_track {
            if let Ok(info) = inspect_disc(drive_letter) {
                if info.media_present {
                    let vol = info
                        .volume_label
                        .as_deref()
                        .filter(|v| !v.is_empty())
                        .map(|v| format!("『{}』", v))
                        .unwrap_or_default();
                    return Err(format!("{}{} が挿入されています（{}）", info.disc_title, vol, info.disc_explanation));
                }
            }
            return Err("ディスクが挿入されていないか、TOCを読み取れませんでした".to_string());
        }

        let count = (toc.last_track - toc.first_track + 1) as usize;
        if count == 0 || count > 99 {
            return Err("有効なトラックが見つかりませんでした".to_string());
        }

        let raw_leadout_lba = msf_to_lba(toc.track_data[count].address);
        let mut raw_entries: Vec<(u8, u32, bool)> = Vec::with_capacity(count);
        for i in 0..count {
            let td = toc.track_data[i];
            let is_audio = (td.control_adr & 0x04) == 0;
            let start_lba = msf_to_lba(td.address);
            raw_entries.push((td.track_number, start_lba, is_audio));
        }

        let data_track_count = raw_entries.iter().filter(|&&(_, _, a)| !a).count() as u8;
        let audio_count = raw_entries.iter().filter(|&&(_, _, a)| a).count();
        if audio_count == 0 {
            if let Ok(info) = inspect_disc(drive_letter) {
                if info.media_present {
                    let vol = info
                        .volume_label
                        .as_deref()
                        .filter(|v| !v.is_empty())
                        .map(|v| format!("『{}』", v))
                        .unwrap_or_default();
                    return Err(format!("{}{} が挿入されています（{}）", info.disc_title, vol, info.disc_explanation));
                }
            }
            return Err("オーディオトラックが含まれていません（データディスク）".to_string());
        }

        // Determine Session 1's exact audio Lead-Out (Blue Book / CD-Extra standard):
        // 1) Prefer exact Session 1 Point 0xA2 from Full TOC when multisession (session_count > 1)
        // 2) Fallback: if an audio track is immediately followed by a data track, subtract the
        //    standard 11,400-sector Blue Book multisession gap (2m32s) so we never read into Session 2!
        let mut session_count = full_toc.as_ref().map(|f| f.session_count).unwrap_or(1);
        let last_audio_idx = raw_entries.iter().rposition(|&(_, _, a)| a).unwrap_or(0);
        let has_trailing_data = last_audio_idx + 1 < raw_entries.len() && !raw_entries[last_audio_idx + 1].2;

        if has_trailing_data && session_count == 1 {
            // Check if the gap looks like a standard multisession CD-Extra even if Full TOC wasn't supported
            let last_audio_start = raw_entries[last_audio_idx].1;
            let next_data_start = raw_entries[last_audio_idx + 1].1;
            if next_data_start > last_audio_start.saturating_add(MULTISESSION_GAP_SECTORS) {
                session_count = 2;
            }
        }

        let is_multisession = session_count > 1 || data_track_count > 0;
        let audio_leadout_lba = if let Some(s1_lo) = full_toc.as_ref().and_then(|f| f.session1_leadout_lba) {
            if session_count > 1 && s1_lo > raw_entries[last_audio_idx].1 {
                s1_lo
            } else {
                raw_leadout_lba
            }
        } else if has_trailing_data && session_count > 1 {
            let next_data_start = raw_entries[last_audio_idx + 1].1;
            next_data_start.saturating_sub(MULTISESSION_GAP_SECTORS)
        } else {
            raw_leadout_lba
        };

        let mut audio_starts = Vec::with_capacity(audio_count);
        let mut audio_only = Vec::with_capacity(audio_count);

        for i in 0..count {
            let (track_number, start_lba, is_audio) = raw_entries[i];
            if !is_audio {
                continue;
            }
            let next_boundary = if i == last_audio_idx && (session_count > 1 || has_trailing_data) {
                audio_leadout_lba
            } else if i + 1 < count {
                raw_entries[i + 1].1
            } else {
                raw_leadout_lba
            };
            let length_sectors = next_boundary.saturating_sub(start_lba);
            let duration_sec = length_sectors / SECTORS_PER_SECOND;
            audio_starts.push(start_lba);
            audio_only.push(CdTrackToc {
                track_number,
                start_lba,
                length_sectors,
                duration_sec,
                duration_str: format_duration_sec(duration_sec),
                is_audio: true,
            });
        }

        let first_audio_track = audio_only.first().map(|t| t.track_number).unwrap_or(toc.first_track);
        let last_audio_track = audio_only.last().map(|t| t.track_number).unwrap_or(toc.last_track);

        // MusicBrainz & AccurateRip require Session 1's audio leadout for CD-Extra / Multisession discs!
        let cddb_disc_id = compute_cddb_disc_id(&audio_starts, audio_leadout_lba);
        let mb_disc_id = compute_mb_disc_id(first_audio_track, last_audio_track, audio_leadout_lba, &audio_starts);
        let (ar_id1, ar_id2) = compute_accuraterip_ids(&audio_starts, audio_leadout_lba);
        let total_duration_sec = audio_only.iter().map(|t| t.duration_sec).sum();
        let (read_offset, offset_verified) = lookup_drive_offset(&drive_label);

        let disc_type_label = if session_count > 1 && data_track_count > 0 {
            "CD-Extra / マルチセッション".to_string()
        } else if session_count > 1 {
            "マルチセッション CD".to_string()
        } else if data_track_count > 0 {
            "Mixed Mode CD (データ併載)".to_string()
        } else {
            "Audio CD (CD-DA)".to_string()
        };

        Ok(CdTocInfo {
            drive_letter: drive_letter.to_string(),
            drive_label,
            read_offset,
            offset_verified,
            cddb_disc_id,
            mb_disc_id,
            ar_id1,
            ar_id2,
            total_duration_sec,
            leadout_lba: audio_leadout_lba,
            is_multisession,
            session_count,
            data_track_count,
            disc_type_label,
            tracks: audio_only,
        })
    }

    pub fn read_audio_sectors(
        drive_letter: &str,
        start_lba: u32,
        sector_count: u32,
        secure_verify: bool,
    ) -> Result<(Vec<u8>, bool), String> {
        read_audio_sectors_opts(drive_letter, start_lba, sector_count, secure_verify, false, 0)
    }

    pub fn read_audio_sectors_opts(
        drive_letter: &str,
        start_lba: u32,
        sector_count: u32,
        secure_verify: bool,
        force_cache_flush: bool,
        disc_leadout_lba: u32,
    ) -> Result<(Vec<u8>, bool), String> {
        let handle = open_drive_handle(drive_letter)?;
        let res = read_chunk_with_handle(
            handle,
            start_lba,
            sector_count,
            secure_verify,
            force_cache_flush,
            disc_leadout_lba,
        );
        unsafe { CloseHandle(handle) };
        res
    }

    fn raw_read_once(handle: HANDLE, start_lba: u32, sector_count: u32, buf: &mut [u8]) -> bool {
        let info = RawReadInfo {
            disk_offset: (start_lba as i64) * 2048,
            sector_count,
            track_mode: 2, // CDDA
        };
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_CDROM_RAW_READ,
                &info as *const _ as *const _,
                std::mem::size_of::<RawReadInfo>() as u32,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        ok != 0
    }

    /// Defeat optical drive read-ahead cache by seeking to a distant audio sector (~2000 sectors away).
    fn flush_drive_cache_seek(handle: HANDLE, current_lba: u32, disc_leadout_lba: u32) {
        let target_lba = if current_lba >= 2500 {
            current_lba - 2500
        } else if disc_leadout_lba > current_lba + 2500 {
            current_lba + 2500
        } else if disc_leadout_lba > 300 {
            disc_leadout_lba.saturating_sub(150)
        } else {
            0
        };
        if target_lba != current_lba {
            let mut dummy = [0u8; CD_SECTOR_SIZE];
            let _ = raw_read_once(handle, target_lba, 1, &mut dummy);
        }
    }

    fn read_chunk_with_handle(
        handle: HANDLE,
        start_lba: u32,
        sector_count: u32,
        secure_verify: bool,
        force_cache_flush: bool,
        disc_leadout_lba: u32,
    ) -> Result<(Vec<u8>, bool), String> {
        let byte_len = (sector_count as usize) * CD_SECTOR_SIZE;
        if force_cache_flush {
            flush_drive_cache_seek(handle, start_lba, disc_leadout_lba);
        }

        let mut buf1 = vec![0u8; byte_len];
        if !raw_read_once(handle, start_lba, sector_count, &mut buf1) {
            return Err(format!("セクタ {} のCDDA読み取りに失敗しました", start_lba));
        }

        let mut retried = false;
        if secure_verify {
            let mut buf2 = vec![0u8; byte_len];
            if force_cache_flush {
                flush_drive_cache_seek(handle, start_lba, disc_leadout_lba);
            }
            let ok2 = raw_read_once(handle, start_lba, sector_count, &mut buf2);
            if ok2 && buf1 != buf2 {
                retried = true;
                // Cache-busted consensus retry (up to 4 extra reads to find matching pair)
                let mut seen: Vec<Vec<u8>> = vec![buf1.clone(), buf2];
                for _ in 0..4 {
                    flush_drive_cache_seek(handle, start_lba, disc_leadout_lba);
                    let mut candidate = vec![0u8; byte_len];
                    if raw_read_once(handle, start_lba, sector_count, &mut candidate) {
                        if seen.iter().any(|prev| prev == &candidate) {
                            buf1 = candidate;
                            break;
                        }
                        seen.push(candidate);
                    }
                }
            }
        }

        Ok((buf1, retried))
    }

    /// Direct SCSI READ CD (0xBE) for a multi-sector audio chunk using Any Sector Type (0x00) + User Data (0x10).
    /// Bypasses Windows cdrom.sys strict mode rejection on CCCD discs with tampered Q-subchannels/TOC.
    fn scsi_read_cd_chunk(handle: HANDLE, start_lba: u32, sector_count: u32, buf: &mut [u8]) -> bool {
        if sector_count == 0 || buf.len() < (sector_count as usize) * CD_SECTOR_SIZE {
            return false;
        }
        let b = start_lba.to_be_bytes();
        let cdb = [
            0xBE,
            0x00, // Expected Sector Type: Any
            b[0],
            b[1],
            b[2],
            b[3],
            ((sector_count >> 16) & 0xFF) as u8,
            ((sector_count >> 8) & 0xFF) as u8,
            (sector_count & 0xFF) as u8,
            0x10, // User Data (2352 bytes/sector)
            0x00, // Sub-channel: none
            0x00,
        ];
        scsi_read_cmd_timeout(handle, &cdb, buf, 6)
    }

    /// Direct SCSI READ CD (0xBE) for a single 2352-byte CD-DA sector.
    /// Supports flags=0x10 (User Data only, 2352B) and flags=0x12 (User Data + 294B C2 pointers).
    fn scsi_read_cd_sector(
        handle: HANDLE,
        lba: u32,
        expected_type: u8,
        flags: u8,
        out_sector: &mut [u8],
    ) -> bool {
        if out_sector.len() < CD_SECTOR_SIZE {
            return false;
        }
        let b = lba.to_be_bytes();
        let cdb = [
            0xBE,
            expected_type,
            b[0],
            b[1],
            b[2],
            b[3],
            0x00,
            0x00,
            0x01,
            flags,
            0x00,
            0x00,
        ];
        if flags == 0x12 {
            let mut tmp = [0u8; CD_SECTOR_SIZE + 294];
            if scsi_read_cmd_timeout(handle, &cdb, &mut tmp, 4) {
                out_sector[..CD_SECTOR_SIZE].copy_from_slice(&tmp[..CD_SECTOR_SIZE]);
                true
            } else {
                false
            }
        } else {
            scsi_read_cmd_timeout(handle, &cdb, &mut out_sector[..CD_SECTOR_SIZE], 4)
        }
    }

    /// Resilient CD-DA chunk reader for ripping:
    /// 1) Fast path: standard 26-sector IOCTL_CDROM_RAW_READ (+ optional secure verify) — 100% identical to normal Audio CDs.
    /// 2) Fallback on error (e.g. avex CDS-200 CCCD intentional error sectors / scratches):
    ///    tries multi-sector SCSI READ CD (0xBE), then 1-sector-at-a-time RAW_READ / SCSI READ CD (AnyType, CD-DA+C2, retry),
    ///    and finally click-free linear stereo interpolation for genuinely uncorrectable 13.3ms sectors.
    #[allow(clippy::too_many_arguments)]
    pub fn read_audio_sectors_resilient(
        drive_letter: &str,
        start_lba: u32,
        sector_count: u32,
        secure_verify: bool,
        force_cache_flush: bool,
        disc_leadout_lba: u32,
        prev_tail_frame: Option<[u8; 4]>,
        cancel_flag: &std::sync::atomic::AtomicBool,
        consecutive_bad: &mut u32,
    ) -> Result<(Vec<u8>, ChunkReadStats), String> {
        let byte_len = (sector_count as usize) * CD_SECTOR_SIZE;
        let handle = open_drive_handle(drive_letter)?;

        if force_cache_flush {
            flush_drive_cache_seek(handle, start_lba, disc_leadout_lba);
        }

        let mut buf1 = vec![0u8; byte_len];
        let mut stats = ChunkReadStats::default();

        if raw_read_once(handle, start_lba, sector_count, &mut buf1) {
            *consecutive_bad = 0;
            if secure_verify {
                let mut buf2 = vec![0u8; byte_len];
                if force_cache_flush {
                    flush_drive_cache_seek(handle, start_lba, disc_leadout_lba);
                }
                let ok2 = raw_read_once(handle, start_lba, sector_count, &mut buf2);
                if ok2 && buf1 != buf2 {
                    stats.retried = true;
                    let mut seen: Vec<Vec<u8>> = vec![buf1.clone(), buf2];
                    for _ in 0..4 {
                        if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                            unsafe { CloseHandle(handle) };
                            return Err("ユーザーによってリッピングが中止されました".to_string());
                        }
                        flush_drive_cache_seek(handle, start_lba, disc_leadout_lba);
                        let mut candidate = vec![0u8; byte_len];
                        if raw_read_once(handle, start_lba, sector_count, &mut candidate) {
                            if seen.iter().any(|prev| prev == &candidate) {
                                buf1 = candidate;
                                break;
                            }
                            seen.push(candidate);
                        }
                    }
                }
            }
            unsafe { CloseHandle(handle) };
            return Ok((buf1, stats));
        }

        // Fallback path: open RW handle for direct SCSI Pass-Through READ CD (0xBE)
        stats.retried = true;
        let scsi_handle = open_drive_handle_rw_or_r(drive_letter).ok();

        // Tier 1: Try multi-sector SCSI READ CD (0xBE, Any Type, User Data)
        if let Some(sh) = scsi_handle {
            if scsi_read_cd_chunk(sh, start_lba, sector_count, &mut buf1) {
                *consecutive_bad = 0;
                stats.scsi_recovered_sectors = sector_count;
                unsafe {
                    CloseHandle(sh);
                    CloseHandle(handle);
                }
                return Ok((buf1, stats));
            }
        }

        // Tier 2: Sector-by-sector recovery (isolates CCCD intentional bad sectors while preserving healthy neighbors!)
        let mut bad_flags = vec![false; sector_count as usize];
        for i in 0..sector_count {
            if cancel_flag.load(std::sync::atomic::Ordering::Relaxed) {
                unsafe {
                    if let Some(sh) = scsi_handle {
                        CloseHandle(sh);
                    }
                    CloseHandle(handle);
                }
                return Err("ユーザーによってリッピングが中止されました".to_string());
            }

            let lba = start_lba + i;
            let off = (i as usize) * CD_SECTOR_SIZE;
            let sec_slice = &mut buf1[off..off + CD_SECTOR_SIZE];

            // 2a: Standard 1-sector RAW_READ (fast & lossless for the healthy sectors around a bad sector)
            if raw_read_once(handle, lba, 1, sec_slice) {
                *consecutive_bad = 0;
                continue;
            }

            // 2b: Direct SCSI READ CD (0xBE) escalation ladder
            let mut recovered = false;
            if let Some(sh) = scsi_handle {
                if scsi_read_cd_sector(sh, lba, 0x00, 0x10, sec_slice)
                    || scsi_read_cd_sector(sh, lba, 0x04, 0x12, sec_slice)
                    || scsi_read_cd_sector(sh, lba, 0x00, 0x12, sec_slice)
                {
                    recovered = true;
                } else {
                    flush_drive_cache_seek(handle, lba, disc_leadout_lba);
                    if scsi_read_cd_sector(sh, lba, 0x00, 0x10, sec_slice) {
                        recovered = true;
                    }
                }
            }

            if recovered {
                *consecutive_bad = 0;
                stats.scsi_recovered_sectors += 1;
            } else {
                bad_flags[i as usize] = true;
                stats.interpolated_lbas.push(lba);
                *consecutive_bad = consecutive_bad.saturating_add(1);
                if *consecutive_bad >= 50 {
                    unsafe {
                        if let Some(sh) = scsi_handle {
                            CloseHandle(sh);
                        }
                        CloseHandle(handle);
                    }
                    return Err(format!(
                        "連続 {} セクタの読み取りに失敗しました（ディスク排出または深刻な破損: LBA {}）",
                        *consecutive_bad, lba
                    ));
                }
            }
        }

        unsafe {
            if let Some(sh) = scsi_handle {
                CloseHandle(sh);
            }
            CloseHandle(handle);
        }

        if !stats.interpolated_lbas.is_empty() {
            interpolate_bad_sectors(&mut buf1, &bad_flags, prev_tail_frame);
        }

        Ok((buf1, stats))
    }

    pub fn eject_drive(drive_letter: &str) -> Result<(), String> {
        let handle = open_drive_handle(drive_letter)?;
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_EJECT_MEDIA,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        unsafe { CloseHandle(handle) };
        if ok == 0 {
            Err("ドライブトレイの排出に失敗しました".to_string())
        } else {
            Ok(())
        }
    }

    /// Comprehensive read-only optical disc inspector: combines SCSI MMC profile,
    /// READ DISC INFORMATION, READ CAPACITY, Full TOC + Track Control flags (pre-emphasis/SCMS/4ch),
    /// MCN/UPC, CD-TEXT, CD-R/RW ATIP manufacturer, and safe data-volume/root-folder inspection.
    pub fn inspect_disc(drive_letter: &str) -> Result<DiscInspectionResult, String> {
        let handle = open_drive_handle_rw_or_r(drive_letter)?;
        let drive_label = query_drive_model(handle, drive_letter);
        let cur_profile = query_current_profile(handle);
        let media_profile = mmc_profile_name(cur_profile).unwrap_or("").to_string();
        let media_family = media_family_from_profile(cur_profile).to_string();

        // Read SCSI Disc Information (0x51) & Capacity (0x25)
        let disc_info = if cur_profile != 0 {
            query_disc_info(handle)
        } else {
            ScsiDiscInfo::default()
        };
        let scsi_capacity_bytes = if cur_profile != 0 {
            query_read_capacity(handle).unwrap_or(0)
        } else {
            0
        };

        // Read standard TOC & Full TOC (safe even on DVD/BD/empty — fails cleanly when unsupported)
        let full_toc = if cur_profile == 0 || media_family == "CD" {
            query_full_toc(handle)
        } else {
            None
        };

        let mut toc = CdromToc {
            length: [0; 2],
            first_track: 0,
            last_track: 0,
            track_data: [TrackData::default(); 100],
        };
        let mut returned: u32 = 0;
        let toc_ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_CDROM_READ_TOC,
                std::ptr::null(),
                0,
                &mut toc as *mut _ as *mut _,
                std::mem::size_of::<CdromToc>() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        } != 0
            && toc.last_track >= toc.first_track
            && (toc.last_track - toc.first_track + 1) <= 99;

        // CD-specific read-only SCSI queries (only when CD family or TOC succeeded)
        let is_cd_family = media_family == "CD" || (cur_profile == 0 && toc_ok);
        let mcn_upc = if is_cd_family && toc_ok {
            query_mcn_upc(handle)
        } else {
            None
        };
        let (has_cd_text, cd_text_title, cd_text_performer) = if is_cd_family && toc_ok {
            query_cd_text(handle)
        } else {
            (false, None, None)
        };
        let (atip_manufacturer, atip_lead_in, atip_disc_type) =
            if cur_profile == 0x0009 || cur_profile == 0x000A {
                query_atip(handle)
            } else {
                (None, None, None)
            };

        unsafe { CloseHandle(handle) };

        let media_present = cur_profile != 0 || toc_ok;
        let is_blank = media_present && disc_info.disc_status_code == Some(0) && !toc_ok;
        let disc_status = match disc_info.disc_status_code {
            Some(0) => "ブランク (未記録)".to_string(),
            Some(1) => "追記可能 (Incomplete)".to_string(),
            Some(2) => "ファイナライズ済 (Complete)".to_string(),
            Some(3) => "ランダムアクセス / その他".to_string(),
            _ => {
                if !media_present {
                    "未挿入".to_string()
                } else if toc_ok {
                    "読取可能 (TOC検出)".to_string()
                } else {
                    "不明".to_string()
                }
            }
        };

        // Parse full track map (audio + data + control flags) when CD family & TOC available
        let mut tracks: Vec<DiscTrackEntry> = Vec::new();
        let mut audio_starts: Vec<u32> = Vec::new();
        let mut audio_track_count: u8 = 0;
        let mut data_track_count: u8 = 0;
        let mut first_track_is_data = false;
        let mut pre_emphasis_count: usize = 0;
        let mut session_count: u8 = full_toc
            .as_ref()
            .map(|f| f.session_count)
            .or(disc_info.session_count)
            .unwrap_or(if media_present { 1 } else { 0 });
        let mut audio_leadout_lba: u32 = 0;
        let mut first_audio_track: u8 = 1;
        let mut last_audio_track: u8 = 0;
        let mut total_audio_sec: u32 = 0;
        let mut total_toc_bytes: u64 = 0;

        if toc_ok && is_cd_family {
            let count = (toc.last_track - toc.first_track + 1) as usize;
            let raw_leadout_lba = msf_to_lba(toc.track_data[count].address);

            struct RawEntry {
                track_number: u8,
                start_lba: u32,
                control: u8,
                is_audio: bool,
            }

            let mut raw_entries: Vec<RawEntry> = Vec::with_capacity(count);
            for i in 0..count {
                let td = toc.track_data[i];
                let control = td.control_adr & 0x0F;
                let is_audio = (control & 0x04) == 0;
                raw_entries.push(RawEntry {
                    track_number: td.track_number,
                    start_lba: msf_to_lba(td.address),
                    control,
                    is_audio,
                });
            }

            if let Some(first) = raw_entries.first() {
                first_track_is_data = !first.is_audio;
            }
            audio_track_count = raw_entries.iter().filter(|e| e.is_audio).count() as u8;
            data_track_count = raw_entries.iter().filter(|e| !e.is_audio).count() as u8;

            let last_audio_idx = raw_entries.iter().rposition(|e| e.is_audio);
            let has_trailing_data = last_audio_idx
                .map(|idx| idx + 1 < raw_entries.len() && !raw_entries[idx + 1].is_audio)
                .unwrap_or(false);

            if has_trailing_data && session_count <= 1 {
                if let Some(idx) = last_audio_idx {
                    if raw_entries[idx + 1].start_lba
                        > raw_entries[idx].start_lba.saturating_add(MULTISESSION_GAP_SECTORS)
                    {
                        session_count = 2;
                    }
                }
            }

            audio_leadout_lba = if let (Some(idx), Some(s1_lo)) =
                (last_audio_idx, full_toc.as_ref().and_then(|f| f.session1_leadout_lba))
            {
                if session_count > 1 && s1_lo > raw_entries[idx].start_lba {
                    s1_lo
                } else {
                    raw_leadout_lba
                }
            } else if let Some(idx) = last_audio_idx {
                if has_trailing_data && session_count > 1 {
                    raw_entries[idx + 1]
                        .start_lba
                        .saturating_sub(MULTISESSION_GAP_SECTORS)
                } else {
                    raw_leadout_lba
                }
            } else {
                raw_leadout_lba
            };

            for (i, entry) in raw_entries.iter().enumerate() {
                let end_lba = if last_audio_idx == Some(i) && (session_count > 1 || has_trailing_data) {
                    audio_leadout_lba
                } else if i + 1 < raw_entries.len() {
                    raw_entries[i + 1].start_lba
                } else {
                    raw_leadout_lba
                };
                let length_sectors = end_lba.saturating_sub(entry.start_lba);
                let duration_sec = length_sectors / SECTORS_PER_SECOND;
                let sector_bytes: u64 = if entry.is_audio { 2352 } else { 2048 };
                let track_bytes = (length_sectors as u64).saturating_mul(sector_bytes);
                total_toc_bytes = total_toc_bytes.saturating_add(track_bytes);

                let pre_emphasis = entry.is_audio && (entry.control & 0x01) != 0;
                let copy_permitted = (entry.control & 0x02) != 0;
                let four_channel = entry.is_audio && (entry.control & 0x08) != 0;
                if pre_emphasis {
                    pre_emphasis_count += 1;
                }

                let sess = full_toc
                    .as_ref()
                    .and_then(|f| f.track_sessions.get(&entry.track_number).copied())
                    .unwrap_or_else(|| {
                        if !entry.is_audio && has_trailing_data && session_count > 1 {
                            session_count
                        } else {
                            1
                        }
                    });

                if entry.is_audio {
                    if audio_starts.is_empty() {
                        first_audio_track = entry.track_number;
                    }
                    last_audio_track = entry.track_number;
                    audio_starts.push(entry.start_lba);
                    total_audio_sec = total_audio_sec.saturating_add(duration_sec);
                }

                tracks.push(DiscTrackEntry {
                    track_number: entry.track_number,
                    session: sess,
                    kind: if entry.is_audio {
                        "audio".to_string()
                    } else {
                        "data".to_string()
                    },
                    start_lba: entry.start_lba,
                    end_lba,
                    length_sectors,
                    start_msf: lba_to_msf_string(entry.start_lba),
                    duration_str: format_duration_sec(duration_sec),
                    size_mb: ((track_bytes as f64) / (1024.0 * 1024.0) * 10.0).round() / 10.0,
                    pre_emphasis,
                    copy_permitted,
                    four_channel,
                });
            }
        }

        // Safely inspect Windows data volume & root entries ONLY when a data track or non-CD media is present!
        // Pure Audio CDs (CD-DA only) never touch Windows CDFS.
        let should_probe_fs =
            media_present && !is_blank && (data_track_count > 0 || !is_cd_family || audio_track_count == 0);
        let vol_info = if should_probe_fs {
            query_volume_and_root_safe(drive_letter, true)
        } else {
            VolumeFsInfo::default()
        };

        let cls = classify_disc(
            media_present,
            &media_family,
            &media_profile,
            is_blank,
            audio_track_count,
            data_track_count,
            session_count,
            first_track_is_data,
            pre_emphasis_count,
            has_cd_text,
            vol_info.volume_label.as_deref(),
            &vol_info.root_entries,
        );

        let (cddb_disc_id, mb_disc_id, ar_id1, ar_id2) = if !audio_starts.is_empty() {
            let (id1, id2) = compute_accuraterip_ids(&audio_starts, audio_leadout_lba);
            (
                Some(compute_cddb_disc_id(&audio_starts, audio_leadout_lba)),
                Some(compute_mb_disc_id(
                    first_audio_track,
                    last_audio_track,
                    audio_leadout_lba,
                    &audio_starts,
                )),
                Some(id1),
                Some(id2),
            )
        } else {
            (None, None, None, None)
        };

        let total_capacity_bytes = if scsi_capacity_bytes > 0 {
            scsi_capacity_bytes
        } else if vol_info.total_bytes > 0 {
            vol_info.total_bytes
        } else {
            total_toc_bytes
        };
        let used_bytes = if vol_info.total_bytes > 0 {
            vol_info.total_bytes
        } else {
            total_toc_bytes
        };

        Ok(DiscInspectionResult {
            drive_letter: drive_letter.to_string(),
            drive_label,
            media_present,
            is_audio_rippable: audio_track_count > 0,
            media_profile: if media_profile.is_empty() {
                if media_present {
                    media_family.clone()
                } else {
                    "なし".to_string()
                }
            } else {
                media_profile
            },
            media_family,
            disc_category: cls.category,
            disc_title: cls.title,
            disc_explanation: cls.explanation,
            disc_status,
            erasable: disc_info.erasable,
            session_count,
            audio_track_count,
            data_track_count,
            total_duration_str: if total_audio_sec > 0 {
                format_duration_sec(total_audio_sec)
            } else {
                String::new()
            },
            total_capacity_bytes,
            used_bytes,
            mcn_upc,
            has_cd_text,
            cd_text_title,
            cd_text_performer,
            cddb_disc_id,
            mb_disc_id,
            ar_id1,
            ar_id2,
            atip_manufacturer,
            atip_lead_in,
            atip_disc_type,
            volume_label: vol_info.volume_label,
            file_system: vol_info.file_system,
            detected_features: cls.features,
            root_entries: vol_info.root_entries,
            tracks,
        })
    }

    /// Lightweight non-audio disc probe used by background polling when `read_toc` finds no Audio CD.
    /// Does a single fast SCSI GET CONFIGURATION check first; returns immediately when tray is empty.
    pub fn probe_non_audio_media_state(drive_letter: &str) -> crate::models::DriveMediaState {
        let Ok(handle) = open_drive_handle_rw_or_r(drive_letter) else {
            return empty_media_state();
        };
        let cur_profile = query_current_profile(handle);
        unsafe { CloseHandle(handle) };

        if cur_profile == 0 {
            return empty_media_state();
        }

        if let Ok(info) = inspect_disc(drive_letter) {
            if info.media_present {
                let vol = info.volume_label.clone().unwrap_or_default();
                let media_key = format!("{}|{}|{}", info.media_profile, info.disc_category, vol);
                return crate::models::DriveMediaState {
                    has_audio_cd: false,
                    track_count: 0,
                    cddb_disc_id: String::new(),
                    media_present: true,
                    media_profile: info.media_profile,
                    disc_category: info.disc_category,
                    disc_label: info.disc_title,
                    volume_label: vol,
                    media_key,
                };
            }
        }
        empty_media_state()
    }
}

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub fn list_drives() -> Vec<DriveInfo> {
        Vec::new()
    }

    pub fn read_toc(_drive_letter: &str) -> Result<CdTocInfo, String> {
        Err("光学ドライブの直接読み取りは Windows 版で動作します".to_string())
    }

    pub fn read_audio_sectors(
        _drive_letter: &str,
        _start_lba: u32,
        sector_count: u32,
        _secure_verify: bool,
    ) -> Result<(Vec<u8>, bool), String> {
        Ok((vec![0u8; (sector_count as usize) * CD_SECTOR_SIZE], false))
    }

    pub fn read_audio_sectors_opts(
        _drive_letter: &str,
        _start_lba: u32,
        sector_count: u32,
        _secure_verify: bool,
        _force_cache_flush: bool,
        _disc_leadout_lba: u32,
    ) -> Result<(Vec<u8>, bool), String> {
        Ok((vec![0u8; (sector_count as usize) * CD_SECTOR_SIZE], false))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn read_audio_sectors_resilient(
        _drive_letter: &str,
        _start_lba: u32,
        sector_count: u32,
        _secure_verify: bool,
        _force_cache_flush: bool,
        _disc_leadout_lba: u32,
        _prev_tail_frame: Option<[u8; 4]>,
        _cancel_flag: &std::sync::atomic::AtomicBool,
        _consecutive_bad: &mut u32,
    ) -> Result<(Vec<u8>, ChunkReadStats), String> {
        Ok((
            vec![0u8; (sector_count as usize) * CD_SECTOR_SIZE],
            ChunkReadStats::default(),
        ))
    }

    pub fn eject_drive(_drive_letter: &str) -> Result<(), String> {
        Ok(())
    }

    pub fn inspect_disc(_drive_letter: &str) -> Result<DiscInspectionResult, String> {
        Err("ディスク素性インスペクタは Windows 版の光学ドライブで動作します".to_string())
    }

    pub fn probe_non_audio_media_state(_drive_letter: &str) -> crate::models::DriveMediaState {
        empty_media_state()
    }
}

pub use platform::{
    eject_drive, inspect_disc, list_drives, read_audio_sectors, read_audio_sectors_opts,
    read_audio_sectors_resilient, read_toc,
};

fn empty_media_state() -> crate::models::DriveMediaState {
    crate::models::DriveMediaState {
        has_audio_cd: false,
        track_count: 0,
        cddb_disc_id: String::new(),
        media_present: false,
        media_profile: String::new(),
        disc_category: "empty".to_string(),
        disc_label: String::new(),
        volume_label: String::new(),
        media_key: String::new(),
    }
}

/// Read `sector_count` sectors starting at signed `start_lba`.
/// Sectors strictly within `[0 .. disc_leadout_lba)` are read directly from the optical drive
/// (including real adjacent audio across internal track boundaries!).
/// Out-of-disc overhang sectors (Lead-In `< 0` or past Audio Lead-Out `>= disc_leadout_lba`)
/// are safely zero-filled so drives without overread never fail on Track 1 / Last Track.
pub fn read_audio_sectors_padded(
    drive_letter: &str,
    start_lba: i64,
    sector_count: u32,
    disc_leadout_lba: u32,
    secure_verify: bool,
    force_cache_flush: bool,
) -> Result<(Vec<u8>, bool), String> {
    let total_bytes = (sector_count as usize) * CD_SECTOR_SIZE;
    let mut out = vec![0u8; total_bytes];
    if sector_count == 0 {
        return Ok((out, false));
    }

    let req_end = start_lba + (sector_count as i64);
    let max_lba = if disc_leadout_lba > 0 {
        disc_leadout_lba as i64
    } else {
        i64::MAX
    };

    let valid_start = start_lba.max(0);
    let valid_end = req_end.min(max_lba);
    if valid_start >= valid_end {
        return Ok((out, false));
    }

    let valid_count = (valid_end - valid_start) as u32;
    let (chunk, retried) = read_audio_sectors_opts(
        drive_letter,
        valid_start as u32,
        valid_count,
        secure_verify,
        force_cache_flush,
        disc_leadout_lba,
    )?;

    let dest_offset = ((valid_start - start_lba) as usize) * CD_SECTOR_SIZE;
    let copy_len = chunk.len().min(out.len().saturating_sub(dest_offset));
    out[dest_offset..dest_offset + copy_len].copy_from_slice(&chunk[..copy_len]);
    Ok((out, retried))
}

/// Resilient padded reader for CD ripping with SCSI READ CD (0xBE) fallback and click-free
/// linear interpolation over uncorrectable CCCD/scratch error sectors.
#[allow(clippy::too_many_arguments)]
pub fn read_audio_sectors_padded_resilient(
    drive_letter: &str,
    start_lba: i64,
    sector_count: u32,
    disc_leadout_lba: u32,
    secure_verify: bool,
    force_cache_flush: bool,
    prev_tail_frame: Option<[u8; 4]>,
    cancel_flag: &std::sync::atomic::AtomicBool,
    consecutive_bad: &mut u32,
) -> Result<(Vec<u8>, ChunkReadStats), String> {
    let total_bytes = (sector_count as usize) * CD_SECTOR_SIZE;
    let mut out = vec![0u8; total_bytes];
    if sector_count == 0 {
        return Ok((out, ChunkReadStats::default()));
    }

    let req_end = start_lba + (sector_count as i64);
    let max_lba = if disc_leadout_lba > 0 {
        disc_leadout_lba as i64
    } else {
        i64::MAX
    };

    let valid_start = start_lba.max(0);
    let valid_end = req_end.min(max_lba);
    if valid_start >= valid_end {
        return Ok((out, ChunkReadStats::default()));
    }

    let valid_count = (valid_end - valid_start) as u32;
    let (chunk, stats) = read_audio_sectors_resilient(
        drive_letter,
        valid_start as u32,
        valid_count,
        secure_verify,
        force_cache_flush,
        disc_leadout_lba,
        prev_tail_frame,
        cancel_flag,
        consecutive_bad,
    )?;

    let dest_offset = ((valid_start - start_lba) as usize) * CD_SECTOR_SIZE;
    let copy_len = chunk.len().min(out.len().saturating_sub(dest_offset));
    out[dest_offset..dest_offset + copy_len].copy_from_slice(&chunk[..copy_len]);
    Ok((out, stats))
}

pub fn check_drive_media_state(drive_letter: &str) -> crate::models::DriveMediaState {
    match read_toc(drive_letter) {
        Ok(toc) => {
            let has_audio = !toc.tracks.is_empty();
            let category = if toc.is_multisession && toc.data_track_count > 0 {
                "cd_extra"
            } else if toc.data_track_count > 0 {
                "mixed_mode"
            } else {
                "audio_cd"
            };
            crate::models::DriveMediaState {
                has_audio_cd: has_audio,
                track_count: toc.tracks.len() as u8,
                cddb_disc_id: toc.cddb_disc_id.clone(),
                media_present: true,
                media_profile: "CD".to_string(),
                disc_category: category.to_string(),
                disc_label: toc.disc_type_label,
                volume_label: String::new(),
                media_key: format!("audio|{}", toc.cddb_disc_id),
            }
        }
        Err(_) => platform::probe_non_audio_media_state(drive_letter),
    }
}

/// Automatically calibrate the optical drive's exact AccurateRip Read Offset (in samples)
/// using the currently inserted commercial Audio CD and AccurateRip's frame-450 offset CRC.
pub async fn calibrate_drive_offset(
    drive_letter: String,
) -> Result<crate::models::OffsetCalibrationResult, String> {
    let dl = drive_letter.clone();
    let toc = tokio::task::spawn_blocking(move || read_toc(&dl))
        .await
        .map_err(|e| format!("TOC読取タスク失敗: {}", e))??;

    if toc.tracks.is_empty() {
        return Err("音楽CDが挿入されていません。メジャーな市販音楽CDを挿入してから実行してください。".to_string());
    }

    let ar_db = crate::metadata::fetch_accuraterip_checksums(
        toc.tracks.len() as u8,
        toc.ar_id1,
        toc.ar_id2,
        &toc.cddb_disc_id,
    )
    .await;

    let has_any = ar_db.iter().any(|entries| !entries.is_empty());
    if !has_any {
        return Err(
            "このCDは AccurateRip データベースに未登録のため自動検出できません。別のメジャーな市販音楽CDを挿入して再度お試しください。"
                .to_string(),
        );
    }

    let dl2 = drive_letter.clone();
    let toc_clone = toc.clone();
    tokio::task::spawn_blocking(move || {
        use std::collections::HashMap;
        // Read 11 sectors around frame 450 (-5 .. +5 sectors = ±2940 samples) for up to 8 eligible tracks
        const PAD_SECTORS: i64 = 5;
        const READ_SECTORS: u32 = 11;
        const CENTER_SAMPLE: usize = (PAD_SECTORS as usize) * 588;
        const MAX_SEARCH: usize = 2400;

        let mut votes: HashMap<i32, (usize, u32)> = HashMap::new(); // offset -> (matched_tracks, sum_conf)
        let mut checked_tracks = 0usize;

        for (idx, tr) in toc_clone.tracks.iter().enumerate() {
            if checked_tracks >= 8 {
                break;
            }
            if tr.length_sectors < 462 {
                continue;
            }
            let Some(entries) = ar_db.get(idx) else {
                continue;
            };
            let targets: Vec<(u32, u8)> = entries
                .iter()
                .filter(|e| e.offset_crc != 0)
                .map(|e| (e.offset_crc, e.confidence))
                .collect();
            if targets.is_empty() {
                continue;
            }

            let center_lba = (tr.start_lba as i64) + 450;
            let Ok((buf, _)) = read_audio_sectors_padded(
                &dl2,
                center_lba - PAD_SECTORS,
                READ_SECTORS,
                toc_clone.leadout_lba,
                false,
                false,
            ) else {
                continue;
            };

            checked_tracks += 1;
            let matches = find_frame450_offset_matches(&buf, CENTER_SAMPLE, MAX_SEARCH, &targets);
            for (delta, conf) in matches {
                let entry = votes.entry(delta).or_insert((0, 0));
                entry.0 += 1;
                entry.1 = entry.1.saturating_add(conf as u32);
            }
        }

        if checked_tracks == 0 {
            return Err(
                "オフセット検出に十分な長さのトラックが見つかりませんでした（別の市販音楽CDでお試しください）。"
                    .to_string(),
            );
        }

        let best = votes
            .into_iter()
            .max_by(|a, b| {
                a.1 .0
                    .cmp(&b.1 .0)
                    .then_with(|| a.1 .1.cmp(&b.1 .1))
                    .then_with(|| b.0.abs().cmp(&a.0.abs()))
            });

        let Some((detected_offset, (matched_tracks, total_conf))) = best else {
            return Err(
                "オフセットを特定できませんでした（別マスタリング盤・盤面キズ等の可能性があります。別のメジャーな市販音楽CDでお試しください）。"
                    .to_string(),
            );
        };

        if checked_tracks >= 2 && matched_tracks < 2 {
            return Err(format!(
                "複数トラックで一致するオフセットを確定できませんでした（候補: {:+} samples / 1曲のみ一致）。別のメジャーな市販音楽CDでお試しください。",
                detected_offset
            ));
        }

        let message = format!(
            "Read Offset {:+} samples を検出しました（{}/{} トラック一致 · 信頼度 {}）",
            detected_offset, matched_tracks, checked_tracks, total_conf
        );

        Ok(crate::models::OffsetCalibrationResult {
            drive_label: toc_clone.drive_label,
            detected_offset,
            current_offset: toc_clone.read_offset,
            matched_tracks,
            checked_tracks,
            confidence: total_conf,
            message,
        })
    })
    .await
    .map_err(|e| format!("オフセット自動検出タスク失敗: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lba_to_msf_string() {
        assert_eq!(lba_to_msf_string(0), "00:02:00");
        assert_eq!(lba_to_msf_string(75 * 58), "01:00:00");
        assert_eq!(lba_to_msf_string(150), "00:04:00");
    }

    #[test]
    fn test_atip_lookup() {
        assert_eq!(lookup_atip_manufacturer(97, 24, 1), Some("Taiyo Yuden (太陽誘電)"));
        assert_eq!(lookup_atip_manufacturer(97, 34, 22), Some("Mitsubishi Chemical / Verbatim (三菱化学)"));
        assert_eq!(lookup_atip_manufacturer(97, 25, 20), Some("Hitachi Maxell (日立マクセル)"));
        assert_eq!(lookup_atip_manufacturer(97, 26, 66), Some("CMC Magnetics"));
        assert_eq!(lookup_atip_manufacturer(90, 0, 0), None);
    }

    #[test]
    fn test_classify_disc_matrix() {
        // 1. Standard Audio CD with Pre-emphasis
        let c = classify_disc(true, "CD", "CD-ROM", false, 10, 0, 1, false, 2, true, None, &[]);
        assert_eq!(c.category, "audio_cd");
        assert!(c.features.iter().any(|f| f.contains("Pre-emphasis")));
        assert!(c.features.iter().any(|f| f.contains("CD-TEXT")));

        // 2. DVD-Video
        let c = classify_disc(
            true,
            "DVD",
            "DVD-ROM",
            false,
            0,
            0,
            1,
            false,
            0,
            false,
            Some("MOVIE_DISC"),
            &["VIDEO_TS".to_string(), "AUDIO_TS".to_string()],
        );
        assert_eq!(c.category, "dvd_video");
        assert_eq!(c.title, "DVD-Video");

        // 3. Blu-ray Video
        let c = classify_disc(
            true,
            "Blu-ray",
            "BD-ROM",
            false,
            0,
            0,
            1,
            false,
            0,
            false,
            Some("ANIME_BD"),
            &["BDMV".to_string(), "CERTIFICATE".to_string()],
        );
        assert_eq!(c.category, "bd_video");

        // 4. PS1 Mixed Mode Game CD (Track 1 Data + BGM Audio)
        let c = classify_disc(
            true,
            "CD",
            "CD-ROM",
            false,
            12,
            1,
            1,
            true,
            0,
            false,
            Some("SLPM_86001"),
            &["SYSTEM.CNF".to_string(), "SLPM_860.01".to_string()],
        );
        assert_eq!(c.category, "game_disc");
        assert!(c.title.contains("PlayStation"));

        // 5. CCCD / LabelGate multisession CD-Extra
        let c = classify_disc(
            true,
            "CD",
            "CD-ROM",
            false,
            11,
            1,
            2,
            false,
            0,
            false,
            Some("LABELGATE_CD"),
            &["CDSPLAYER.EXE".to_string(), "AUTORUN.INF".to_string()],
        );
        assert_eq!(c.category, "cd_extra");
        assert!(c.title.contains("CCCD"));

        // 6. Blank CD-R
        let c = classify_disc(true, "CD", "CD-R", true, 0, 0, 0, false, 0, false, None, &[]);
        assert_eq!(c.category, "blank");
        assert!(c.title.contains("ブランク CD-R"));
    }

    #[test]
    fn test_interpolate_bad_sectors() {
        // 3 sectors: sector 0 = (+1000, -1000), sector 1 = bad, sector 2 = (+2000, -2000)
        let mut buf = vec![0u8; CD_SECTOR_SIZE * 3];
        for f in 0..588 {
            let off0 = f * 4;
            buf[off0..off0 + 2].copy_from_slice(&1000i16.to_le_bytes());
            buf[off0 + 2..off0 + 4].copy_from_slice(&(-1000i16).to_le_bytes());

            let off2 = CD_SECTOR_SIZE * 2 + f * 4;
            buf[off2..off2 + 2].copy_from_slice(&2000i16.to_le_bytes());
            buf[off2 + 2..off2 + 4].copy_from_slice(&(-2000i16).to_le_bytes());
        }
        interpolate_bad_sectors(&mut buf, &[false, true, false], None);
        // Midpoint of sector 1 (frame 294 of 588) should be near (+1500, -1500)
        let mid_off = CD_SECTOR_SIZE + 294 * 4;
        let mid_l = i16::from_le_bytes([buf[mid_off], buf[mid_off + 1]]);
        let mid_r = i16::from_le_bytes([buf[mid_off + 2], buf[mid_off + 3]]);
        assert!((mid_l - 1500).abs() <= 2, "mid_l={}", mid_l);
        assert!((mid_r + 1500).abs() <= 2, "mid_r={}", mid_r);
        // Healthy neighbor sectors must remain untouched
        assert_eq!(i16::from_le_bytes([buf[0], buf[1]]), 1000);
        assert_eq!(i16::from_le_bytes([buf[CD_SECTOR_SIZE * 2], buf[CD_SECTOR_SIZE * 2 + 1]]), 2000);
    }
}

