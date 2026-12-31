use crate::models::{AutoCoverResult, CdTocInfo, CoverCandidate, MetadataCandidate, MetadataTrack};
use encoding_rs::{EUC_JP, SHIFT_JIS};
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

const USER_AGENT: &str = "DiscSheet/0.1.3 (https://github.com/masazero/discsheet)";

fn http_client_timeout(secs: u64) -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(secs))
        .build()
        .map_err(|e| e.to_string())
}

fn http_client() -> Result<Client, String> {
    http_client_timeout(7)
}

fn fmt_ms(ms: u64) -> String {
    let sec = ms / 1000;
    format!("{}:{:02}", sec / 60, sec % 60)
}

/// Query MusicBrainz WS/2 by real DiscID, plus freedb 日本語 & GnuDB in parallel.
pub async fn lookup_by_toc(toc: &CdTocInfo) -> Vec<MetadataCandidate> {
    let (mb_res, freedb_res, gnudb_res) = tokio::join!(
        lookup_musicbrainz_discid(&toc.mb_disc_id),
        lookup_cddb_http("http://freedbtest.dyndns.org/~cddb/cddb.cgi", "freedb_jp", "freedb日本語", toc),
        lookup_cddb_http("http://gnudb.gnudb.org/~cddb/cddb.cgi", "gnudb", "GnuDB", toc),
    );

    let mut out = Vec::new();
    if let Ok(mut list) = mb_res {
        out.append(&mut list);
    }
    if let Ok(Some(cand)) = freedb_res {
        out.push(cand);
    }
    if let Ok(Some(cand)) = gnudb_res {
        out.push(cand);
    }
    out
}

async fn lookup_musicbrainz_discid(mb_disc_id: &str) -> Result<Vec<MetadataCandidate>, String> {
    let client = http_client()?;
    let url = format!(
        "https://musicbrainz.org/ws/2/discid/{}?inc=recordings+artists+artist-credits+labels+release-groups&fmt=json",
        mb_disc_id
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let releases = json.get("releases").and_then(|v| v.as_array()).cloned().unwrap_or_default();

    let mut candidates = Vec::new();
    for rel in releases.iter().take(4) {
        let rel_id = rel["id"].as_str().unwrap_or("").to_string();
        let rg_id = rel["release-group"]["id"].as_str().map(|s| s.to_string());
        let album = rel["title"].as_str().unwrap_or("").to_string();
        let year = rel["date"].as_str().unwrap_or("").chars().take(4).collect::<String>();
        let (album_artist, artist_sort) = extract_artist_credit(&rel["artist-credit"]);
        let catalog = rel["label-info"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|li| li["catalog-number"].as_str())
            .unwrap_or("")
            .to_string();

        let media = rel["media"].as_array().cloned().unwrap_or_default();
        let total_discs = media.len().max(1);
        let target_medium = media
            .iter()
            .find(|m| {
                m["discs"]
                    .as_array()
                    .map(|ds| ds.iter().any(|d| d["id"].as_str() == Some(mb_disc_id)))
                    .unwrap_or(false)
            })
            .or_else(|| media.first());

        let disc_pos = target_medium
            .and_then(|m| m["position"].as_u64())
            .unwrap_or(1);
        let tracks_json = target_medium
            .and_then(|m| m["tracks"].as_array())
            .cloned()
            .unwrap_or_default();

        let tracks = tracks_json
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let (t_artist, _) = extract_artist_credit(&t["artist-credit"]);
                let artist = if t_artist.is_empty() { album_artist.clone() } else { t_artist };
                let title = t["title"].as_str().unwrap_or("").to_string();
                let ms = t["length"].as_u64().or_else(|| t["recording"]["length"].as_u64()).unwrap_or(0);
                MetadataTrack {
                    num: format!("{:02}", i + 1),
                    title,
                    artist,
                    composer: String::new(),
                    title_sort: String::new(),
                    duration: fmt_ms(ms),
                }
            })
            .collect();

        let cover_url = if !rel_id.is_empty() {
            Some(format!("https://coverartarchive.org/release/{}/front-1200", rel_id))
        } else {
            None
        };

        candidates.push(MetadataCandidate {
            source: "musicbrainz".to_string(),
            source_label: "MusicBrainz".to_string(),
            confidence: 99,
            release_id: rel_id,
            release_group_id: rg_id,
            album,
            album_artist,
            artist_sort,
            album_sort: String::new(),
            year,
            genre: String::new(),
            disc: format!("{}/{}", disc_pos, total_discs),
            catalog,
            cover_url,
            tracks,
        });
    }
    Ok(candidates)
}

fn extract_artist_credit(val: &Value) -> (String, String) {
    let Some(arr) = val.as_array() else {
        return (String::new(), String::new());
    };
    let mut name = String::new();
    let mut sort = String::new();
    for item in arr {
        let part = item["name"]
            .as_str()
            .or_else(|| item["artist"]["name"].as_str())
            .unwrap_or("");
        let join = item["joinphrase"].as_str().unwrap_or("");
        name.push_str(part);
        name.push_str(join);

        if sort.is_empty() {
            if let Some(sn) = item["artist"]["sort-name"].as_str() {
                sort = sn.to_string();
            }
        }
    }
    (name.trim().to_string(), sort)
}

/// Query classic CDDB HTTP servers (freedb 日本語 / GnuDB).
async fn lookup_cddb_http(
    base_url: &str,
    source: &str,
    source_label: &str,
    toc: &CdTocInfo,
) -> Result<Option<MetadataCandidate>, String> {
    let client = http_client_timeout(4)?;
    let offsets: Vec<String> = toc.tracks.iter().map(|t| (t.start_lba + 150).to_string()).collect();
    let total_secs = (toc.leadout_lba + 150) / 75;
    let query_cmd = format!(
        "cddb query {} {} {} {}",
        toc.cddb_disc_id,
        toc.tracks.len(),
        offsets.join(" "),
        total_secs
    );

    let url = format!(
        "{}?cmd={}&hello=user+discsheet.local+DiscSheet+0.1.0&proto=6",
        base_url,
        url_encode_spaces(&query_cmd)
    );
    let resp = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(None);
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let text = decode_cddb_bytes(&bytes);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("");

    let (category, disc_id) = if first.starts_with("200 ") {
        let parts: Vec<&str> = first.split_whitespace().collect();
        if parts.len() >= 3 {
            (parts[1].to_string(), parts[2].to_string())
        } else {
            return Ok(None);
        }
    } else if first.starts_with("210 ") || first.starts_with("211 ") {
        let second = lines.next().unwrap_or("");
        let parts: Vec<&str> = second.split_whitespace().collect();
        if parts.len() >= 2 {
            (parts[0].to_string(), parts[1].to_string())
        } else {
            return Ok(None);
        }
    } else {
        return Ok(None);
    };

    // Fetch full XMCD entry
    let read_cmd = format!("cddb read {} {}", category, disc_id);
    let read_url = format!(
        "{}?cmd={}&hello=user+discsheet.local+DiscSheet+0.1.0&proto=6",
        base_url,
        url_encode_spaces(&read_cmd)
    );
    let r2 = client.get(&read_url).send().await.map_err(|e| e.to_string())?;
    if !r2.status().is_success() {
        return Ok(None);
    }
    let b2 = r2.bytes().await.map_err(|e| e.to_string())?;
    let xmcd = decode_cddb_bytes(&b2);

    Ok(Some(parse_xmcd(&xmcd, source, source_label, &disc_id, toc)))
}

fn url_encode_spaces(s: &str) -> String {
    s.replace(' ', "+")
}

fn decode_cddb_bytes(bytes: &[u8]) -> String {
    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return utf8.to_string();
    }
    // freedb 日本語 frequently uses EUC-JP or Shift_JIS
    let (euc, _, euc_err) = EUC_JP.decode(bytes);
    if !euc_err {
        return euc.into_owned();
    }
    let (sjis, _, _) = SHIFT_JIS.decode(bytes);
    sjis.into_owned()
}

fn parse_xmcd(
    xmcd: &str,
    source: &str,
    source_label: &str,
    disc_id: &str,
    toc: &CdTocInfo,
) -> MetadataCandidate {
    let mut dtitle = String::new();
    let mut dyear = String::new();
    let mut dgenre = String::new();
    let mut titles: Vec<String> = vec![String::new(); toc.tracks.len()];

    for line in xmcd.lines() {
        if let Some(v) = line.strip_prefix("DTITLE=") {
            dtitle.push_str(v.trim_end_matches('\r'));
        } else if let Some(v) = line.strip_prefix("DYEAR=") {
            dyear.push_str(v.trim());
        } else if let Some(v) = line.strip_prefix("DGENRE=") {
            dgenre.push_str(v.trim());
        } else if let Some(rest) = line.strip_prefix("TTITLE") {
            if let Some((idx_s, val)) = rest.split_once('=') {
                if let Ok(idx) = idx_s.parse::<usize>() {
                    if idx < titles.len() {
                        titles[idx].push_str(val.trim_end_matches('\r'));
                    }
                }
            }
        }
    }

    let (album_artist, album) = if let Some((a, b)) = dtitle.split_once(" / ") {
        (a.trim().to_string(), b.trim().to_string())
    } else {
        (String::new(), dtitle.trim().to_string())
    };

    let tracks = toc
        .tracks
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let raw = titles.get(i).cloned().unwrap_or_default();
            let (artist, title) = if let Some((a, b)) = raw.split_once(" / ") {
                (a.trim().to_string(), b.trim().to_string())
            } else {
                (album_artist.clone(), raw)
            };
            MetadataTrack {
                num: format!("{:02}", i + 1),
                title,
                artist,
                composer: String::new(),
                title_sort: String::new(),
                duration: t.duration_str.clone(),
            }
        })
        .collect();

    MetadataCandidate {
        source: source.to_string(),
        source_label: source_label.to_string(),
        confidence: 90,
        release_id: disc_id.to_string(),
        release_group_id: None,
        album,
        album_artist,
        artist_sort: String::new(),
        album_sort: String::new(),
        year: dyear,
        genre: dgenre,
        disc: "1/1".to_string(),
        catalog: String::new(),
        cover_url: None,
        tracks,
    }
}

/// Manual keyword / catalog-number search via iTunes Search API (Japan store) + MusicBrainz.
pub async fn search_metadata(query: &str) -> Result<Vec<MetadataCandidate>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let (itunes_res, mb_res) = tokio::join!(search_itunes_jp(q), search_musicbrainz_query(q));
    let mut out = Vec::new();
    if let Ok(mut list) = itunes_res {
        out.append(&mut list);
    }
    if let Ok(mut list) = mb_res {
        out.append(&mut list);
    }
    Ok(out)
}

async fn search_itunes_jp(query: &str) -> Result<Vec<MetadataCandidate>, String> {
    let client = http_client()?;
    let resp = client
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", query),
            ("country", "jp"),
            ("entity", "album"),
            ("limit", "6"),
        ])
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let results = json["results"].as_array().cloned().unwrap_or_default();

    let mut out = Vec::new();
    for item in results.iter().take(4) {
        let Some(col_id) = item["collectionId"].as_u64() else {
            continue;
        };
        let album = item["collectionName"].as_str().unwrap_or("").to_string();
        let album_artist = item["artistName"].as_str().unwrap_or("").to_string();
        let year = item["releaseDate"].as_str().unwrap_or("").chars().take(4).collect();
        let genre = item["primaryGenreName"].as_str().unwrap_or("").to_string();
        let cover_url = item["artworkUrl100"]
            .as_str()
            .map(|u| u.replace("100x100bb", "1200x1200bb"));

        // Fetch full tracklist for this album
        let track_resp = client
            .get("https://itunes.apple.com/lookup")
            .query(&[
                ("id", &col_id.to_string()),
                ("entity", &"song".to_string()),
                ("country", &"jp".to_string()),
            ])
            .send()
            .await;

        let mut tracks = Vec::new();
        if let Ok(tr) = track_resp {
            if let Ok(tj) = tr.json::<Value>().await {
                if let Some(arr) = tj["results"].as_array() {
                    for entry in arr {
                        if entry["wrapperType"].as_str() == Some("track") {
                            let tnum = entry["trackNumber"].as_u64().unwrap_or((tracks.len() + 1) as u64);
                            let ms = entry["trackTimeMillis"].as_u64().unwrap_or(0);
                            tracks.push(MetadataTrack {
                                num: format!("{:02}", tnum),
                                title: entry["trackName"].as_str().unwrap_or("").to_string(),
                                artist: entry["artistName"].as_str().unwrap_or(&album_artist).to_string(),
                                composer: String::new(),
                                title_sort: String::new(),
                                duration: fmt_ms(ms),
                            });
                        }
                    }
                }
            }
        }

        out.push(MetadataCandidate {
            source: "itunes".to_string(),
            source_label: "iTunes JP".to_string(),
            confidence: 95,
            release_id: col_id.to_string(),
            release_group_id: None,
            album,
            album_artist,
            artist_sort: String::new(),
            album_sort: String::new(),
            year,
            genre,
            disc: "1/1".to_string(),
            catalog: String::new(),
            cover_url,
            tracks,
        });
    }
    Ok(out)
}

async fn search_musicbrainz_query(query: &str) -> Result<Vec<MetadataCandidate>, String> {
    let client = http_client()?;
    let resp = client
        .get("https://musicbrainz.org/ws/2/release/")
        .query(&[("query", query), ("limit", "4"), ("fmt", "json")])
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let releases = json["releases"].as_array().cloned().unwrap_or_default();

    let mut out = Vec::new();
    for rel in releases.iter().take(3) {
        let rel_id = rel["id"].as_str().unwrap_or("").to_string();
        if rel_id.is_empty() {
            continue;
        }
        // Fetch tracks for this release
        let detail_url = format!(
            "https://musicbrainz.org/ws/2/release/{}?inc=recordings+artists+artist-credits+labels+release-groups&fmt=json",
            rel_id
        );
        let Ok(dr) = client.get(&detail_url).send().await else { continue };
        let Ok(dj) = dr.json::<Value>().await else { continue };

        let rg_id = dj["release-group"]["id"].as_str().map(|s| s.to_string());
        let album = dj["title"].as_str().unwrap_or("").to_string();
        let year = dj["date"].as_str().unwrap_or("").chars().take(4).collect();
        let (album_artist, artist_sort) = extract_artist_credit(&dj["artist-credit"]);
        let catalog = dj["label-info"]
            .as_array()
            .and_then(|arr| arr.first())
            .and_then(|li| li["catalog-number"].as_str())
            .unwrap_or("")
            .to_string();

        let tracks_json = dj["media"]
            .as_array()
            .and_then(|m| m.first())
            .and_then(|m| m["tracks"].as_array())
            .cloned()
            .unwrap_or_default();

        let tracks = tracks_json
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let (t_artist, _) = extract_artist_credit(&t["artist-credit"]);
                let artist = if t_artist.is_empty() { album_artist.clone() } else { t_artist };
                let ms = t["length"].as_u64().or_else(|| t["recording"]["length"].as_u64()).unwrap_or(0);
                MetadataTrack {
                    num: format!("{:02}", i + 1),
                    title: t["title"].as_str().unwrap_or("").to_string(),
                    artist,
                    composer: String::new(),
                    title_sort: String::new(),
                    duration: fmt_ms(ms),
                }
            })
            .collect();

        out.push(MetadataCandidate {
            source: "musicbrainz".to_string(),
            source_label: "MusicBrainz".to_string(),
            confidence: 92,
            release_id: rel_id.clone(),
            release_group_id: rg_id,
            album,
            album_artist,
            artist_sort,
            album_sort: String::new(),
            year,
            genre: String::new(),
            disc: "1/1".to_string(),
            catalog,
            cover_url: Some(format!("https://coverartarchive.org/release/{}/front-1200", rel_id)),
            tracks,
        });
    }
    Ok(out)
}

/// Search high-resolution album cover candidates from iTunes JP + Cover Art Archive.
pub async fn search_covers(album: &str, artist: &str, mb_release_id: Option<&str>) -> Result<Vec<CoverCandidate>, String> {
    let client = http_client()?;
    let mut out = Vec::new();

    if let Some(rel_id) = mb_release_id {
        if !rel_id.is_empty() {
            let url = format!("https://coverartarchive.org/release/{}/front-1200", rel_id);
            if let Ok(r) = client.get(&url).send().await {
                if r.status().is_success() {
                    if let Ok(bytes) = r.bytes().await {
                        if let Ok(res) = crate::tags::resize_image_bytes(&bytes, 1000) {
                            out.push(CoverCandidate {
                                source: "Cover Art Archive".to_string(),
                                label: "MusicBrainz 公式盤".to_string(),
                                url,
                                width: res.width,
                                height: res.height,
                                data_url: Some(res.data_url),
                            });
                        }
                    }
                }
            }
        }
    }

    let term = format!("{} {}", artist, album).trim().to_string();
    if !term.is_empty() {
        if let Ok(resp) = client
            .get("https://itunes.apple.com/search")
            .query(&[
                ("term", term.as_str()),
                ("country", "jp"),
                ("entity", "album"),
                ("limit", "6"),
            ])
            .send()
            .await
        {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(arr) = json["results"].as_array() {
                    for item in arr.iter().take(5) {
                        if let Some(u100) = item["artworkUrl100"].as_str() {
                            let hi_url = u100.replace("100x100bb", "1200x1200bb");
                            let title = item["collectionName"].as_str().unwrap_or(album).to_string();
                            let data_url = match client.get(&hi_url).send().await {
                                Ok(ir) if ir.status().is_success() => {
                                    ir.bytes().await.ok().and_then(|b| {
                                        crate::tags::resize_image_bytes(&b, 600).ok().map(|r| r.data_url)
                                    })
                                }
                                _ => None,
                            };
                            if data_url.is_some() {
                                out.push(CoverCandidate {
                                    source: "iTunes JP".to_string(),
                                    label: title,
                                    url: hi_url,
                                    width: 1200,
                                    height: 1200,
                                    data_url,
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(out)
}

pub async fn download_and_resize_cover(url: &str, max_dim: u32) -> Result<crate::models::ResizedImageResult, String> {
    let client = http_client()?;
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("ジャケット取得失敗 (HTTP {})", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    crate::tags::resize_image_bytes(&bytes, max_dim)
}

fn normalize_search_term(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

async fn try_download_cover(
    client: &Client,
    url: &str,
    max_dim: u32,
    source_label: &str,
) -> Option<AutoCoverResult> {
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    let resized = crate::tags::resize_image_bytes(&bytes, max_dim).ok()?;
    Some(AutoCoverResult {
        data_url: resized.data_url,
        width: resized.width,
        height: resized.height,
        source: source_label.to_string(),
    })
}

async fn try_itunes_cover(
    client: &Client,
    term: &str,
    country: &str,
    max_dim: u32,
) -> Option<AutoCoverResult> {
    if term.trim().is_empty() {
        return None;
    }
    let resp = client
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", term),
            ("country", country),
            ("entity", "album"),
            ("limit", "5"),
        ])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    let results = json["results"].as_array()?;
    let label = if country == "jp" { "iTunes JP" } else { "iTunes US" };
    for item in results.iter().take(3) {
        if let Some(u100) = item["artworkUrl100"].as_str() {
            let hi = u100.replace("100x100bb", "1200x1200bb");
            if let Some(res) = try_download_cover(client, &hi, max_dim, label).await {
                return Some(res);
            }
            let med = u100.replace("100x100bb", "600x600bb");
            if let Some(res) = try_download_cover(client, &med, max_dim, label).await {
                return Some(res);
            }
        }
    }
    None
}

/// 4-stage automatic album cover fetcher:
/// 1) Direct candidate URL -> 2) Cover Art Archive Release -> 3) Cover Art Archive Release Group -> 4) iTunes JP / US Search API
pub async fn auto_fetch_cover(
    cover_url: Option<&str>,
    mb_release_id: Option<&str>,
    mb_release_group_id: Option<&str>,
    album: &str,
    artist: &str,
    max_dim: u32,
) -> Result<Option<AutoCoverResult>, String> {
    let client = http_client()?;

    // Stage 1: Direct URL (e.g. iTunes search result or CAA front-1200)
    if let Some(url) = cover_url.filter(|u| !u.trim().is_empty()) {
        let label = if url.contains("mzstatic") || url.contains("itunes") {
            "iTunes JP"
        } else {
            "Cover Art Archive"
        };
        if let Some(res) = try_download_cover(&client, url, max_dim, label).await {
            return Ok(Some(res));
        }
    }

    // Stage 2: Cover Art Archive (Release /front fallback when /front-1200 is absent)
    if let Some(rel_id) = mb_release_id.filter(|s| s.len() >= 32) {
        let front_url = format!("https://coverartarchive.org/release/{}/front", rel_id);
        if let Some(res) = try_download_cover(&client, &front_url, max_dim, "Cover Art Archive").await {
            return Ok(Some(res));
        }
    }

    // Stage 3: Cover Art Archive (Release Group — covers other pressings of the same album!)
    if let Some(rg_id) = mb_release_group_id.filter(|s| s.len() >= 32) {
        let rg_1200 = format!("https://coverartarchive.org/release-group/{}/front-1200", rg_id);
        if let Some(res) = try_download_cover(&client, &rg_1200, max_dim, "Cover Art Archive").await {
            return Ok(Some(res));
        }
        let rg_front = format!("https://coverartarchive.org/release-group/{}/front", rg_id);
        if let Some(res) = try_download_cover(&client, &rg_front, max_dim, "Cover Art Archive").await {
            return Ok(Some(res));
        }
    }

    // Stage 4: iTunes Search API (JP first, then US; both "artist album" and album-only)
    let clean_album = normalize_search_term(album);
    let clean_artist = normalize_search_term(artist);
    let combined = format!("{} {}", clean_artist, clean_album).trim().to_string();

    if !combined.is_empty() {
        if let Some(res) = try_itunes_cover(&client, &combined, "jp", max_dim).await {
            return Ok(Some(res));
        }
    }
    if !clean_album.is_empty() && clean_album != combined {
        if let Some(res) = try_itunes_cover(&client, &clean_album, "jp", max_dim).await {
            return Ok(Some(res));
        }
    }
    if !combined.is_empty() {
        if let Some(res) = try_itunes_cover(&client, &combined, "us", max_dim).await {
            return Ok(Some(res));
        }
    }

    Ok(None)
}

/// Fetch AccurateRip v2 binary database entry and return map of track_index -> Vec<(crc, confidence)>.
pub async fn fetch_accuraterip_checksums(
    track_count: u8,
    id1: u32,
    id2: u32,
    cddb_id: &str,
) -> Vec<Vec<(u32, u8)>> {
    let mut per_track: Vec<Vec<(u32, u8)>> = vec![Vec::new(); track_count as usize];
    let c = format!("{:08x}", id1);
    let url = format!(
        "http://www.accuraterip.com/accuraterip/{}/{}/{}/dBAR-{:03}-{:08x}-{:08x}-{}.bin",
        &c[7..8],
        &c[6..7],
        &c[5..6],
        track_count,
        id1,
        id2,
        cddb_id
    );
    let Ok(client) = http_client() else { return per_track };
    let Ok(resp) = client.get(&url).send().await else { return per_track };
    if !resp.status().is_success() {
        return per_track;
    }
    let Ok(bytes) = resp.bytes().await else { return per_track };

    // Each chunk: 1 byte track_count, 4 bytes id1, 4 bytes id2, 4 bytes cddb_id, then track_count * (1 byte conf + 4 bytes crc + 4 bytes offset_crc)
    let mut pos = 0usize;
    while pos + 13 <= bytes.len() {
        let tc = bytes[pos] as usize;
        pos += 13;
        let needed = tc * 9;
        if pos + needed > bytes.len() {
            break;
        }
        for t in 0..tc {
            let off = pos + t * 9;
            let conf = bytes[off];
            let crc = u32::from_le_bytes([
                bytes[off + 1],
                bytes[off + 2],
                bytes[off + 3],
                bytes[off + 4],
            ]);
            if t < per_track.len() {
                per_track[t].push((crc, conf));
            }
        }
        pos += needed;
    }
    per_track
}
