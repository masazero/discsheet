use crate::cdrom::{read_audio_sectors, CD_SECTOR_SIZE};
use std::collections::HashMap;
use std::sync::OnceLock;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

static PREVIEW_PORT: OnceLock<u16> = OnceLock::new();
static CD_DRIVE_LOCK: OnceLock<std::sync::Mutex<()>> = OnceLock::new();

/// Start a localhost-only HTTP/1.1 streaming WAV server for instant, full-length, seekable CD audition.
pub fn ensure_preview_server() -> u16 {
    *PREVIEW_PORT.get_or_init(|| {
        let std_listener =
            std::net::TcpListener::bind("127.0.0.1:0").expect("failed to bind CD preview server");
        std_listener
            .set_nonblocking(true)
            .expect("failed to set nonblocking");
        let port = std_listener.local_addr().unwrap().port();

        tauri::async_runtime::spawn(async move {
            let Ok(listener) = TcpListener::from_std(std_listener) else {
                return;
            };
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => {
                        tauri::async_runtime::spawn(async move {
                            let _ = handle_connection(stream).await;
                        });
                    }
                    Err(_) => break,
                }
            }
        });

        port
    })
}

fn build_wav_header(pcm_len: u32) -> [u8; 44] {
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36u32.saturating_add(pcm_len)).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&2u16.to_le_bytes());
    h[24..28].copy_from_slice(&44100u32.to_le_bytes());
    h[28..32].copy_from_slice(&(44100u32 * 4).to_le_bytes());
    h[32..34].copy_from_slice(&4u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&pcm_len.to_le_bytes());
    h
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(path_and_query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some((_, q)) = path_and_query.split_once('?') else {
        return map;
    };
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k), percent_decode(v));
        }
    }
    map
}

fn parse_range_header(req: &str, total_len: u64) -> Option<(u64, u64)> {
    for line in req.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("range:") {
            let trimmed = rest.trim();
            if let Some(spec) = trimmed.strip_prefix("bytes=") {
                let first_range = spec.split(',').next()?.trim();
                let (s_str, e_str) = first_range.split_once('-')?;
                if s_str.is_empty() {
                    let suffix: u64 = e_str.parse().ok()?;
                    let start = total_len.saturating_sub(suffix);
                    return Some((start, total_len.saturating_sub(1)));
                } else {
                    let start: u64 = s_str.parse().ok()?;
                    let end: u64 = if e_str.is_empty() {
                        total_len.saturating_sub(1)
                    } else {
                        e_str.parse::<u64>().ok()?.min(total_len.saturating_sub(1))
                    };
                    if start <= end && start < total_len {
                        return Some((start, end));
                    }
                }
            }
        }
    }
    None
}

async fn handle_connection(mut stream: TcpStream) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).await?;
    if n == 0 {
        return Ok(());
    }
    let req_str = String::from_utf8_lossy(&buf[..n]);
    let first_line = req_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n";
        stream.write_all(resp.as_bytes()).await?;
        return Ok(());
    }

    if (method != "GET" && method != "HEAD") || !target.starts_with("/cd") {
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    }

    let query = parse_query(target);
    let drive = query.get("drive").cloned().unwrap_or_default();
    let start_lba: u32 = query.get("lba").and_then(|v| v.parse().ok()).unwrap_or(0);
    let length_sectors: u32 = query.get("sectors").and_then(|v| v.parse().ok()).unwrap_or(0);

    if drive.is_empty() || length_sectors == 0 {
        stream
            .write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    }

    let pcm_len = (length_sectors as u64) * (CD_SECTOR_SIZE as u64);
    let total_len = 44u64 + pcm_len;
    let wav_hdr = build_wav_header(pcm_len.min(u32::MAX as u64) as u32);

    let range_opt = parse_range_header(&req_str, total_len);
    let (byte_start, byte_end, status_line) = match range_opt {
        Some((s, e)) => (s, e, "HTTP/1.1 206 Partial Content"),
        None => (0, total_len.saturating_sub(1), "HTTP/1.1 200 OK"),
    };
    let content_len = byte_end.saturating_sub(byte_start) + 1;

    let mut headers = format!(
        "{}\r\nContent-Type: audio/wav\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n",
        status_line, content_len
    );
    if range_opt.is_some() {
        headers.push_str(&format!(
            "Content-Range: bytes {}-{}/{}\r\n",
            byte_start, byte_end, total_len
        ));
    }
    headers.push_str("\r\n");
    stream.write_all(headers.as_bytes()).await?;
    stream.flush().await?;

    if method == "HEAD" {
        return Ok(());
    }

    let mut cursor = byte_start;

    // 1. Send WAV header bytes if requested range starts within 0..44
    if cursor < 44 {
        let hdr_end = (byte_end + 1).min(44) as usize;
        stream.write_all(&wav_hdr[cursor as usize..hdr_end]).await?;
        stream.flush().await?;
        cursor = hdr_end as u64;
    }

    // 2. Stream raw PCM sectors directly from CD drive in small low-latency chunks (~0.2s per chunk)
    let sector_size_u64 = CD_SECTOR_SIZE as u64;
    let chunk_sectors: u32 = 16; // ~0.21 sec of audio -> ultra-fast time-to-first-sound!

    while cursor <= byte_end {
        let pcm_pos = cursor - 44;
        let rel_sector = (pcm_pos / sector_size_u64) as u32;
        if rel_sector >= length_sectors {
            break;
        }
        let in_sector_offset = (pcm_pos % sector_size_u64) as usize;
        let sectors_left_in_track = length_sectors - rel_sector;
        let bytes_remaining = (byte_end - cursor + 1) as usize;
        let needed_sectors = ((in_sector_offset + bytes_remaining + CD_SECTOR_SIZE - 1) / CD_SECTOR_SIZE) as u32;
        let count = needed_sectors.min(chunk_sectors).min(sectors_left_in_track).max(1);

        let drv = drive.clone();
        let lba = start_lba + rel_sector;
        let read_res = tokio::task::spawn_blocking(move || {
            let lock = CD_DRIVE_LOCK.get_or_init(|| std::sync::Mutex::new(()));
            let _guard = lock.lock().ok();
            read_audio_sectors(&drv, lba, count, false)
        })
        .await;

        let Ok(Ok((raw_chunk, _))) = read_res else {
            break;
        };

        let slice_end = (in_sector_offset + bytes_remaining).min(raw_chunk.len());
        if in_sector_offset >= slice_end {
            break;
        }
        let to_send = &raw_chunk[in_sector_offset..slice_end];

        // If client stopped playback or seeked away, write_all returns BrokenPipe and we exit immediately
        if stream.write_all(to_send).await.is_err() {
            break;
        }
        cursor += to_send.len() as u64;
    }

    let _ = stream.flush().await;
    Ok(())
}
