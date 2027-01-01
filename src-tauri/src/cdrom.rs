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
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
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

    fn scsi_read_cmd(handle: HANDLE, cdb: &[u8], data_buf: &mut [u8]) -> bool {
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
                time_out_value: 5,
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
    }

    /// Query Windows IOCTL_CDROM_READ_TOC_EX (Format 0x02 = Full TOC, MSF=1) to obtain exact
    /// session count and Session 1's true Lead-Out LBA (point 0xA2) per Blue Book / CD-Extra spec.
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
        let mut off = 4usize;
        while off + 11 <= total_bytes {
            let sess = out_buf[off];
            let adr = (out_buf[off + 1] >> 4) & 0x0F;
            let point = out_buf[off + 3];
            if sess == 1 && adr == 1 && point == 0xA2 {
                let m = out_buf[off + 8] as u32;
                let s = out_buf[off + 9] as u32;
                let f = out_buf[off + 10] as u32;
                session1_leadout_lba = Some(((m * 60 + s) * 75 + f).saturating_sub(150));
                break;
            }
            off += 11;
        }

        Some(FullTocSummary {
            session_count,
            session1_leadout_lba,
        })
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
            return Err("音楽CDが挿入されていないか、TOCを読み取れませんでした".to_string());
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
            return Err("オーディオトラックが含まれていません（データCD）".to_string());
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

pub fn check_drive_media_state(drive_letter: &str) -> crate::models::DriveMediaState {
    match read_toc(drive_letter) {
        Ok(toc) => crate::models::DriveMediaState {
            has_audio_cd: !toc.tracks.is_empty(),
            track_count: toc.tracks.len() as u8,
            cddb_disc_id: toc.cddb_disc_id,
        },
        Err(_) => crate::models::DriveMediaState {
            has_audio_cd: false,
            track_count: 0,
            cddb_disc_id: String::new(),
        },
    }
}
