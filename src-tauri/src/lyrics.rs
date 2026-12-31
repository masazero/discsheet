use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsQueryItem {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_sec: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsFetchRequest {
    pub items: Vec<LyricsQueryItem>,
    #[serde(default)]
    pub prefer_synced: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsFetchResult {
    pub id: String,
    pub lyrics: Option<String>,
    pub synced: bool,
}

fn pick_lyrics(obj: &Value, prefer_synced: bool) -> Option<(String, bool)> {
    let synced = obj["syncedLyrics"]
        .as_str()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let plain = obj["plainLyrics"]
        .as_str()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    if prefer_synced {
        if let Some(s) = synced {
            return Some((s.to_string(), true));
        }
        if let Some(p) = plain {
            return Some((p.to_string(), false));
        }
    } else {
        if let Some(p) = plain {
            return Some((p.to_string(), false));
        }
        if let Some(s) = synced {
            return Some((s.to_string(), true));
        }
    }
    None
}

async fn fetch_one_lyrics(
    client: &Client,
    item: &LyricsQueryItem,
    prefer_synced: bool,
) -> Option<(String, bool)> {
    let title = item.title.trim();
    let artist = item.artist.trim();
    if title.is_empty() {
        return None;
    }

    // 1. Exact lookup via LRCLIB /api/get
    if !artist.is_empty() {
        let mut params: Vec<(&str, String)> = vec![
            ("track_name", title.to_string()),
            ("artist_name", artist.to_string()),
        ];
        if !item.album.trim().is_empty() {
            params.push(("album_name", item.album.trim().to_string()));
        }
        if item.duration_sec > 0 {
            params.push(("duration", item.duration_sec.to_string()));
        }
        if let Ok(resp) = client
            .get("https://lrclib.net/api/get")
            .query(&params)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<Value>().await {
                    if let Some(hit) = pick_lyrics(&json, prefer_synced) {
                        return Some(hit);
                    }
                }
            }
        }
    }

    // 2. Fuzzy search fallback via LRCLIB /api/search
    let q = if artist.is_empty() {
        title.to_string()
    } else {
        format!("{} {}", artist, title)
    };
    let resp = client
        .get("https://lrclib.net/api/search")
        .query(&[("q", q.as_str())])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let arr = resp.json::<Value>().await.ok()?;
    let list = arr.as_array()?;
    let title_low = title.to_ascii_lowercase();
    let artist_low = artist.to_ascii_lowercase();

    let mut best: Option<(i32, String, bool)> = None;
    for entry in list.iter().take(12) {
        let Some((text, is_synced)) = pick_lyrics(entry, prefer_synced) else {
            continue;
        };
        let mut score: i32 = 0;
        let tname = entry["trackName"].as_str().unwrap_or("").to_ascii_lowercase();
        let aname = entry["artistName"].as_str().unwrap_or("").to_ascii_lowercase();
        if tname == title_low {
            score += 40;
        } else if tname.contains(&title_low) || title_low.contains(&tname) {
            score += 20;
        }
        if !artist_low.is_empty() {
            if aname == artist_low {
                score += 30;
            } else if aname.contains(&artist_low) || artist_low.contains(&aname) {
                score += 15;
            }
        }
        if item.duration_sec > 0 {
            if let Some(d) = entry["duration"].as_f64() {
                let diff = (d - item.duration_sec as f64).abs();
                if diff <= 3.0 {
                    score += 25;
                } else if diff <= 8.0 {
                    score += 10;
                } else if diff > 25.0 {
                    score -= 15;
                }
            }
        }
        if best.as_ref().map(|b| score > b.0).unwrap_or(true) {
            best = Some((score, text, is_synced));
        }
    }

    best.filter(|b| b.0 >= 15).map(|(_, text, synced)| (text, synced))
}

pub async fn fetch_lyrics_batch(req: LyricsFetchRequest) -> Result<Vec<LyricsFetchResult>, String> {
    let client = Client::builder()
        .user_agent("DiscSheet/0.7.0 (https://github.com/masazero/discsheet)")
        .timeout(Duration::from_secs(7))
        .build()
        .map_err(|e| format!("通信クライアント初期化失敗: {}", e))?;

    let sem = Arc::new(Semaphore::new(4));
    let mut handles = Vec::with_capacity(req.items.len());

    for item in req.items {
        let cli = client.clone();
        let sem_c = Arc::clone(&sem);
        let prefer = req.prefer_synced;
        handles.push(tokio::spawn(async move {
            let _permit = sem_c.acquire().await;
            let hit = fetch_one_lyrics(&cli, &item, prefer).await;
            LyricsFetchResult {
                id: item.id,
                lyrics: hit.as_ref().map(|(s, _)| s.clone()),
                synced: hit.map(|(_, syn)| syn).unwrap_or(false),
            }
        }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(r) = h.await {
            results.push(r);
        }
    }
    Ok(results)
}
