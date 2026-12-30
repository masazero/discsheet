use crate::models::{CdTocInfo, CdTrackToc, DriveInfo};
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

/// Compute AccurateRip v2 CRC for a single track's raw 16-bit stereo PCM bytes.
pub fn compute_accuraterip_v2_crc(
    pcm_bytes: &[u8],
    is_first_track: bool,
    is_last_track: bool,
) -> u32 {
    let total_samples = pcm_bytes.len() / 4; // 4 bytes per stereo 16-bit sample frame
    let skip_start = if is_first_track { 5 * 588 } else { 0 };
    let skip_end = if is_last_track { 5 * 588 } else { 0 };

    let mut crc: u32 = 0;
    for i in 0..total_samples {
        if i < skip_start || i >= total_samples.saturating_sub(skip_end) {
            continue;
        }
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
        crc = crc.wrapping_add(lo).wrapping_add(hi);
    }
    crc
}

pub fn format_duration_sec(sec: u32) -> String {
    format!("{}:{:02}", sec / 60, sec % 60)
}

// =============================================================================
// WINDOWS NATIVE WIN32 CD-ROM IMPLEMENTATION
// =============================================================================
#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetDriveTypeW, GetLogicalDriveStringsW, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::{
        IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_QUERY_PROPERTY,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const DRIVE_CDROM_TYPE: u32 = 5;
    const IOCTL_CDROM_READ_TOC: u32 = 0x00024000;
    const IOCTL_CDROM_RAW_READ: u32 = 0x0002403E;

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

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn open_drive_handle(drive_letter: &str) -> Result<HANDLE, String> {
        let letter = drive_letter.trim_end_matches('\\').trim_end_matches(':');
        let path = format!("\\\\.\\{}:", letter);
        let wide = to_wide_null(&path);
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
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

    fn query_drive_model(handle: HANDLE, fallback: &str) -> String {
        let query = StoragePropertyQuery {
            property_id: 0, // StorageDeviceProperty
            query_type: 0,  // PropertyStandardQuery
            additional_parameters: [0],
        };
        let mut out_buf = vec![0u8; 512];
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
            return fallback.to_string();
        }
        let vendor_off = u32::from_le_bytes(out_buf[12..16].try_into().unwrap_or([0; 4])) as usize;
        let product_off = u32::from_le_bytes(out_buf[16..20].try_into().unwrap_or([0; 4])) as usize;

        let read_cstr = |off: usize| -> String {
            if off == 0 || off >= out_buf.len() {
                return String::new();
            }
            let end = out_buf[off..]
                .iter()
                .position(|&b| b == 0)
                .map(|p| off + p)
                .unwrap_or(out_buf.len());
            String::from_utf8_lossy(&out_buf[off..end]).trim().to_string()
        };

        let vendor = read_cstr(vendor_off);
        let product = read_cstr(product_off);
        let combined = format!("{} {}", vendor, product).trim().to_string();
        if combined.is_empty() {
            fallback.to_string()
        } else {
            combined
        }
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
                let mut has_audio_cd = false;
                let mut track_count = 0u8;

                if let Ok(h) = open_drive_handle(&letter) {
                    label = query_drive_model(h, &label);
                    unsafe { CloseHandle(h) };
                    if let Ok(toc) = read_toc(&letter) {
                        has_audio_cd = !toc.tracks.is_empty();
                        track_count = toc.tracks.len() as u8;
                    }
                }
                let (read_offset, offset_verified) = lookup_drive_offset(&label);
                drives.push(DriveInfo {
                    letter,
                    label,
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
            return Err("音楽CDが挿入されていないか、TOCを読み取れませんでした".to_string());
        }

        let count = (toc.last_track - toc.first_track + 1) as usize;
        if count == 0 || count > 99 {
            return Err("有効なトラックが見つかりませんでした".to_string());
        }

        let leadout_lba = msf_to_lba(toc.track_data[count].address);
        let mut audio_starts = Vec::new();
        let mut tracks = Vec::new();

        for i in 0..count {
            let td = toc.track_data[i];
            let is_audio = (td.control_adr & 0x04) == 0;
            let start_lba = msf_to_lba(td.address);
            let next_lba = msf_to_lba(toc.track_data[i + 1].address);
            let length_sectors = next_lba.saturating_sub(start_lba);
            let duration_sec = length_sectors / SECTORS_PER_SECOND;
            if is_audio {
                audio_starts.push(start_lba);
            }
            tracks.push(CdTrackToc {
                track_number: td.track_number,
                start_lba,
                length_sectors,
                duration_sec,
                duration_str: format_duration_sec(duration_sec),
                is_audio,
            });
        }

        let audio_only: Vec<CdTrackToc> = tracks.into_iter().filter(|t| t.is_audio).collect();
        if audio_only.is_empty() {
            return Err("オーディオトラックが含まれていません（データCD）".to_string());
        }

        let cddb_disc_id = compute_cddb_disc_id(&audio_starts, leadout_lba);
        let mb_disc_id = compute_mb_disc_id(
            toc.first_track,
            audio_only.last().map(|t| t.track_number).unwrap_or(toc.last_track),
            leadout_lba,
            &audio_starts,
        );
        let (ar_id1, ar_id2) = compute_accuraterip_ids(&audio_starts, leadout_lba);
        let total_duration_sec = audio_only.iter().map(|t| t.duration_sec).sum();
        let (read_offset, offset_verified) = lookup_drive_offset(&drive_label);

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
            leadout_lba,
            tracks: audio_only,
        })
    }

    pub fn read_audio_sectors(
        drive_letter: &str,
        start_lba: u32,
        sector_count: u32,
        secure_verify: bool,
    ) -> Result<(Vec<u8>, bool), String> {
        let handle = open_drive_handle(drive_letter)?;
        let res = read_chunk_with_handle(handle, start_lba, sector_count, secure_verify);
        unsafe { CloseHandle(handle) };
        res
    }

    fn read_chunk_with_handle(
        handle: HANDLE,
        start_lba: u32,
        sector_count: u32,
        secure_verify: bool,
    ) -> Result<(Vec<u8>, bool), String> {
        let info = RawReadInfo {
            disk_offset: (start_lba as i64) * 2048,
            sector_count,
            track_mode: 2, // CDDA
        };
        let byte_len = (sector_count as usize) * CD_SECTOR_SIZE;
        let mut buf1 = vec![0u8; byte_len];
        let mut returned: u32 = 0;

        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_CDROM_RAW_READ,
                &info as *const _ as *const _,
                std::mem::size_of::<RawReadInfo>() as u32,
                buf1.as_mut_ptr() as *mut _,
                byte_len as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(format!("セクタ {} のCDDA読み取りに失敗しました", start_lba));
        }

        let mut retried = false;
        if secure_verify {
            // Burst pass + quick verification retry only if needed; here verify 2nd read on mismatch
            let mut buf2 = vec![0u8; byte_len];
            let ok2 = unsafe {
                DeviceIoControl(
                    handle,
                    IOCTL_CDROM_RAW_READ,
                    &info as *const _ as *const _,
                    std::mem::size_of::<RawReadInfo>() as u32,
                    buf2.as_mut_ptr() as *mut _,
                    byte_len as u32,
                    &mut returned,
                    std::ptr::null_mut(),
                )
            };
            if ok2 != 0 && buf1 != buf2 {
                retried = true;
                // 3rd tie-break read
                let mut buf3 = vec![0u8; byte_len];
                let ok3 = unsafe {
                    DeviceIoControl(
                        handle,
                        IOCTL_CDROM_RAW_READ,
                        &info as *const _ as *const _,
                        std::mem::size_of::<RawReadInfo>() as u32,
                        buf3.as_mut_ptr() as *mut _,
                        byte_len as u32,
                        &mut returned,
                        std::ptr::null_mut(),
                    )
                };
                if ok3 != 0 && buf2 == buf3 {
                    buf1 = buf2;
                }
            }
        }

        Ok((buf1, retried))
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

    pub fn eject_drive(_drive_letter: &str) -> Result<(), String> {
        Ok(())
    }
}

pub use platform::{eject_drive, list_drives, read_audio_sectors, read_toc};
