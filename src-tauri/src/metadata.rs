use crate::models::{AutoCoverResult, CdTocInfo, CoverCandidate, MetadataCandidate, MetadataTrack};
use encoding_rs::{EUC_JP, SHIFT_JIS};
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;

const USER_AGENT: &str = "DiscSheet/0.7.3 (https://github.com/masazero/discsheet)";

fn http_client_timeout(secs: u64) -> Result<Client, String> {
    Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(secs))
        .build()
        .map_err(|e| e.to_string())
}

fn http_client() -> Result<Client, String> {
    http_client_timeout(8)
}

fn fmt_ms(ms: u64) -> String {
    let sec = ms / 1000;
    format!("{}:{:02}", sec / 60, sec % 60)
}

/// Format a MusicBrainz lowercase genre slug into clean title casing (e.g. "j-pop" -> "J-Pop").
fn format_genre_name(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    let lower = t.to_ascii_lowercase();
    match lower.as_str() {
        "j-pop" | "jpop" => return "J-Pop".to_string(),
        "j-rock" | "jrock" => return "J-Rock".to_string(),
        "k-pop" | "kpop" => return "K-Pop".to_string(),
        "c-pop" | "cpop" => return "C-Pop".to_string(),
        "r&b" | "rnb" => return "R&B".to_string(),
        "edm" => return "EDM".to_string(),
        "idm" => return "IDM".to_string(),
        "ost" => return "Soundtrack".to_string(),
        "hip hop" | "hip-hop" => return "Hip-Hop".to_string(),
        "lo-fi" | "lofi" => return "Lo-Fi".to_string(),
        "synth-pop" | "synthpop" => return "Synth-Pop".to_string(),
        "city pop" => return "City Pop".to_string(),
        "kayokyoku" | "kayōkyoku" => return "歌謡曲".to_string(),
        _ => {}
    }
    // Preserve non-ASCII (e.g. Japanese genre names) as-is
    if !t.is_ascii() {
        return t.to_string();
    }
    // Capitalize first letter after space, '-', or '/'
    let mut out = String::with_capacity(t.len());
    let mut cap_next = true;
    for ch in t.chars() {
        if cap_next && ch.is_ascii_alphabetic() {
            out.push(ch.to_ascii_uppercase());
            cap_next = false;
        } else {
            out.push(ch);
            cap_next = ch == ' ' || ch == '-' || ch == '/';
        }
    }
    out
}

fn best_mb_tag_from_array(arr_val: &Value) -> Option<String> {
    let arr = arr_val.as_array()?;
    let mut best: Option<(&str, i64)> = None;
    for item in arr {
        let name = item["name"].as_str().unwrap_or("").trim();
        let count = item["count"].as_i64().unwrap_or(0);
        if name.is_empty() || count <= 0 {
            continue;
        }
        // Skip noisy non-genre folksonomy tags like years ("2023") or country codes
        if name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if best.map(|(_, bc)| count > bc).unwrap_or(true) {
            best = Some((name, count));
        }
    }
    best.map(|(n, _)| format_genre_name(n))
}

fn extract_mb_genre(rel: &Value, tracks_json: &[Value]) -> String {
    // 1) Release genres -> 2) Release-group genres -> 3) Main artist genres
    if let Some(g) = best_mb_tag_from_array(&rel["genres"]) {
        return g;
    }
    if let Some(g) = best_mb_tag_from_array(&rel["release-group"]["genres"]) {
        return g;
    }
    if let Some(first_ac) = rel["artist-credit"].as_array().and_then(|a| a.first()) {
        if let Some(g) = best_mb_tag_from_array(&first_ac["artist"]["genres"]) {
            return g;
        }
    }
    // 4) Tally recording genres across tracks
    let mut track_genre_scores: std::collections::HashMap<String, i64> =
        std::collections::HashMap::new();
    for tr in tracks_json {
        if let Some(arr) = tr["recording"]["genres"].as_array() {
            for item in arr {
                let name = item["name"].as_str().unwrap_or("").trim();
                let count = item["count"].as_i64().unwrap_or(0);
                if !name.is_empty() && count > 0 {
                    *track_genre_scores
                        .entry(name.to_ascii_lowercase())
                        .or_insert(0) += count;
                }
            }
        }
    }
    if let Some((top_name, _)) = track_genre_scores.into_iter().max_by_key(|(_, score)| *score) {
        return format_genre_name(&top_name);
    }
    // 5) Fallback to release-group / release / artist folksonomy tags
    if let Some(g) = best_mb_tag_from_array(&rel["release-group"]["tags"]) {
        return g;
    }
    if let Some(g) = best_mb_tag_from_array(&rel["tags"]) {
        return g;
    }
    if let Some(first_ac) = rel["artist-credit"].as_array().and_then(|a| a.first()) {
        if let Some(g) = best_mb_tag_from_array(&first_ac["artist"]["tags"]) {
            return g;
        }
    }
    String::new()
}

fn extract_mb_label_info(rel: &Value) -> (String, String) {
    let mut catalog = String::new();
    let mut publisher = String::new();
    if let Some(arr) = rel["label-info"].as_array() {
        for li in arr {
            if catalog.is_empty() {
                if let Some(c) = li["catalog-number"].as_str().map(str::trim) {
                    if !c.is_empty() && !c.eq_ignore_ascii_case("[none]") {
                        catalog = c.to_string();
                    }
                }
            }
            if publisher.is_empty() {
                if let Some(lbl) = li["label"]["name"].as_str().map(str::trim) {
                    if !lbl.is_empty() && !lbl.eq_ignore_ascii_case("[no label]") {
                        publisher = lbl.to_string();
                    }
                }
            }
            if !catalog.is_empty() && !publisher.is_empty() {
                break;
            }
        }
    }
    (catalog, publisher)
}

fn push_unique(list: &mut Vec<String>, name: &str) {
    let t = name.trim();
    if t.is_empty() {
        return;
    }
    if !list.iter().any(|x| x.eq_ignore_ascii_case(t)) {
        list.push(t.to_string());
    }
}

fn relation_artist_name(rel_obj: &Value) -> Option<&str> {
    let credited = rel_obj["target-credit"].as_str().map(str::trim).unwrap_or("");
    if !credited.is_empty() {
        return Some(credited);
    }
    let name = rel_obj["artist"]["name"].as_str().map(str::trim).unwrap_or("");
    if !name.is_empty() {
        return Some(name);
    }
    None
}

/// Extract (composer, lyricist, arranger) from MusicBrainz recording & linked work relations.
fn extract_mb_track_credits(track: &Value) -> (String, String, String) {
    let mut composers: Vec<String> = Vec::new();
    let mut lyricists: Vec<String> = Vec::new();
    let mut arrangers: Vec<String> = Vec::new();
    let mut writers: Vec<String> = Vec::new();

    let mut classify_rel = |r: &Value| {
        let rtype = r["type"].as_str().unwrap_or("").to_ascii_lowercase();
        let Some(name) = relation_artist_name(r) else {
            return;
        };
        match rtype.as_str() {
            "composer" => push_unique(&mut composers, name),
            "lyricist" => push_unique(&mut lyricists, name),
            "writer" => push_unique(&mut writers, name),
            "arranger" | "instrument arranger" | "vocal arranger" | "orchestrator" => {
                push_unique(&mut arrangers, name)
            }
            _ => {}
        }
    };

    if let Some(rec_rels) = track["recording"]["relations"].as_array() {
        for r in rec_rels {
            classify_rel(r);
            // Walk linked Work relations (where MusicBrainz stores composer / lyricist / writer!)
            if let Some(work_rels) = r["work"]["relations"].as_array() {
                for wr in work_rels {
                    classify_rel(wr);
                }
            }
        }
    }

    // If composer was empty but generic "writer" exists, populate composer from writer
    if composers.is_empty() && !writers.is_empty() {
        composers = writers.clone();
    }
    if lyricists.is_empty() && !writers.is_empty() {
        lyricists = writers;
    }

    (
        composers.join(" / "),
        lyricists.join(" / "),
        arrangers.join(" / "),
    )
}

fn parse_mb_release(
    rel: &Value,
    mb_disc_id: Option<&str>,
    confidence: u8,
) -> MetadataCandidate {
    let rel_id = rel["id"].as_str().unwrap_or("").to_string();
    let rg_id = rel["release-group"]["id"].as_str().map(|s| s.to_string());
    let album = rel["title"].as_str().unwrap_or("").to_string();
    let year = rel["date"]
        .as_str()
        .or_else(|| rel["release-group"]["first-release-date"].as_str())
        .unwrap_or("")
        .chars()
        .take(4)
        .collect::<String>();
    let (album_artist, artist_sort) = extract_artist_credit(&rel["artist-credit"]);
    let (catalog, publisher) = extract_mb_label_info(rel);

    let media = rel["media"].as_array().cloned().unwrap_or_default();
    let total_discs = media.len().max(1);
    let target_medium = if let Some(did) = mb_disc_id {
        media
            .iter()
            .find(|m| {
                m["discs"]
                    .as_array()
                    .map(|ds| ds.iter().any(|d| d["id"].as_str() == Some(did)))
                    .unwrap_or(false)
            })
            .or_else(|| media.first())
    } else {
        media.first()
    };

    let disc_pos = target_medium
        .and_then(|m| m["position"].as_u64())
        .unwrap_or(1);
    let tracks_json = target_medium
        .and_then(|m| m["tracks"].as_array())
        .cloned()
        .unwrap_or_default();

    let genre = extract_mb_genre(rel, &tracks_json);

    let tracks = tracks_json
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let (t_artist, _) = extract_artist_credit(&t["artist-credit"]);
            let artist = if t_artist.is_empty() {
                album_artist.clone()
            } else {
                t_artist
            };
            let title = t["title"].as_str().unwrap_or("").to_string();
            let ms = t["length"]
                .as_u64()
                .or_else(|| t["recording"]["length"].as_u64())
                .unwrap_or(0);
            let (composer, lyricist, arranger) = extract_mb_track_credits(t);
            MetadataTrack {
                num: format!("{:02}", i + 1),
                title,
                artist,
                composer,
                lyricist,
                arranger,
                comment: String::new(),
                publisher: publisher.clone(),
                title_sort: String::new(),
                duration: fmt_ms(ms),
            }
        })
        .collect();

    let cover_url = if !rel_id.is_empty() {
        Some(format!(
            "https://coverartarchive.org/release/{}/front-1200",
            rel_id
        ))
    } else {
        None
    };

    MetadataCandidate {
        source: "musicbrainz".to_string(),
        source_label: "MusicBrainz".to_string(),
        confidence,
        release_id: rel_id,
        release_group_id: rg_id,
        album,
        album_artist,
        artist_sort,
        album_sort: String::new(),
        year,
        genre,
        disc: format!("{}/{}", disc_pos, total_discs),
        catalog,
        publisher,
        comment: String::new(),
        cover_url,
        tracks,
    }
}

/// Cross-enrich candidates from multiple matched DBs (MusicBrainz <-> freedb日本語 / GnuDB)
/// so whichever candidate is selected automatically gets missing genre/year/label/credits/comments!
fn merge_hybrid_candidates(candidates: &mut [MetadataCandidate]) {
    if candidates.len() < 2 {
        return;
    }
    let snapshot = candidates.to_vec();

    // Best fallback values from freedb / GnuDB (classic CDDB often has genre & EXTD/EXTT comments)
    let cddb_donor = snapshot
        .iter()
        .find(|c| c.source == "freedb_jp")
        .or_else(|| snapshot.iter().find(|c| c.source == "gnudb"));
    // Best fallback values from MusicBrainz (often has publisher, catalog, disc, composer/lyricist/arranger, cover)
    let mb_donor = snapshot.iter().find(|c| c.source == "musicbrainz");

    for cand in candidates.iter_mut() {
        if cand.source == "musicbrainz" {
            if let Some(donor) = cddb_donor {
                if cand.genre.is_empty() && !donor.genre.is_empty() {
                    cand.genre = donor.genre.clone();
                }
                if cand.year.is_empty() && !donor.year.is_empty() {
                    cand.year = donor.year.clone();
                }
                if cand.comment.is_empty() && !donor.comment.is_empty() {
                    cand.comment = donor.comment.clone();
                }
                if cand.tracks.len() == donor.tracks.len() {
                    for (t, dt) in cand.tracks.iter_mut().zip(donor.tracks.iter()) {
                        if t.comment.is_empty() && !dt.comment.is_empty() {
                            t.comment = dt.comment.clone();
                        }
                    }
                }
            }
        } else if let Some(donor) = mb_donor {
            if cand.genre.is_empty() && !donor.genre.is_empty() {
                cand.genre = donor.genre.clone();
            }
            if cand.year.is_empty() && !donor.year.is_empty() {
                cand.year = donor.year.clone();
            }
            if cand.publisher.is_empty() && !donor.publisher.is_empty() {
                cand.publisher = donor.publisher.clone();
            }
            if cand.catalog.is_empty() && !donor.catalog.is_empty() {
                cand.catalog = donor.catalog.clone();
            }
            if cand.disc == "1/1" && !donor.disc.is_empty() && donor.disc != "1/1" {
                cand.disc = donor.disc.clone();
            }
            if cand.artist_sort.is_empty() && !donor.artist_sort.is_empty() {
                cand.artist_sort = donor.artist_sort.clone();
            }
            if cand.cover_url.is_none() && donor.cover_url.is_some() {
                cand.cover_url = donor.cover_url.clone();
            }
            if cand.release_group_id.is_none() && donor.release_group_id.is_some() {
                cand.release_group_id = donor.release_group_id.clone();
            }
            if cand.tracks.len() == donor.tracks.len() {
                for (t, dt) in cand.tracks.iter_mut().zip(donor.tracks.iter()) {
                    if t.composer.is_empty() && !dt.composer.is_empty() {
                        t.composer = dt.composer.clone();
                    }
                    if t.lyricist.is_empty() && !dt.lyricist.is_empty() {
                        t.lyricist = dt.lyricist.clone();
                    }
                    if t.arranger.is_empty() && !dt.arranger.is_empty() {
                        t.arranger = dt.arranger.clone();
                    }
                    if t.publisher.is_empty() && !dt.publisher.is_empty() {
                        t.publisher = dt.publisher.clone();
                    }
                }
            }
        }
    }
}

/// Query MusicBrainz WS/2 by real DiscID, plus freedb 日本語 & GnuDB in parallel,
/// then cross-enrich missing tags across matched DBs.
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
    merge_hybrid_candidates(&mut out);
    out
}

async fn lookup_musicbrainz_discid(mb_disc_id: &str) -> Result<Vec<MetadataCandidate>, String> {
    let client = http_client()?;
    // Request full metadata: genres, tags, labels (publisher+catalog), and recording/work artist relations (composer/lyricist/arranger)
    let full_url = format!(
        "https://musicbrainz.org/ws/2/discid/{}?inc=recordings+artists+artist-credits+labels+release-groups+genres+tags+recording-level-rels+work-level-rels+artist-rels+work-rels&fmt=json",
        mb_disc_id
    );
    let resp = match client.get(&full_url).send().await {
        Ok(r) if r.status().is_success() => r,
        _ => {
            // Fallback to lighter query (genres + labels without deep rels) if release is huge or timed out
            let lite_url = format!(
                "https://musicbrainz.org/ws/2/discid/{}?inc=recordings+artists+artist-credits+labels+release-groups+genres+tags&fmt=json",
                mb_disc_id
            );
            let r2 = client.get(&lite_url).send().await.map_err(|e| e.to_string())?;
            if !r2.status().is_success() {
                return Ok(Vec::new());
            }
            r2
        }
    };

    let json: Value = resp.json().await.map_err(|e| e.to_string())?;
    let releases = json
        .get("releases")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut candidates = Vec::new();
    for rel in releases.iter().take(4) {
        candidates.push(parse_mb_release(rel, Some(mb_disc_id), 99));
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
        "{}?cmd={}&hello=user+discsheet.local+DiscSheet+0.7.3&proto=6",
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
        "{}?cmd={}&hello=user+discsheet.local+DiscSheet+0.7.3&proto=6",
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

fn unescape_xmcd_ext(s: &str) -> String {
    s.replace("\\n", " ")
        .replace("\\t", " ")
        .replace("\\\\", "\\")
        .trim()
        .to_string()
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
    let mut extd = String::new();
    let mut titles: Vec<String> = vec![String::new(); toc.tracks.len()];
    let mut extts: Vec<String> = vec![String::new(); toc.tracks.len()];

    for line in xmcd.lines() {
        if let Some(v) = line.strip_prefix("DTITLE=") {
            dtitle.push_str(v.trim_end_matches('\r'));
        } else if let Some(v) = line.strip_prefix("DYEAR=") {
            dyear.push_str(v.trim());
        } else if let Some(v) = line.strip_prefix("DGENRE=") {
            dgenre.push_str(v.trim());
        } else if let Some(v) = line.strip_prefix("EXTD=") {
            extd.push_str(v.trim_end_matches('\r'));
        } else if let Some(rest) = line.strip_prefix("TTITLE") {
            if let Some((idx_s, val)) = rest.split_once('=') {
                if let Ok(idx) = idx_s.parse::<usize>() {
                    if idx < titles.len() {
                        titles[idx].push_str(val.trim_end_matches('\r'));
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("EXTT") {
            if let Some((idx_s, val)) = rest.split_once('=') {
                if let Ok(idx) = idx_s.parse::<usize>() {
                    if idx < extts.len() {
                        extts[idx].push_str(val.trim_end_matches('\r'));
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
    let album_comment = unescape_xmcd_ext(&extd);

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
            let track_ext = extts.get(i).map(|s| unescape_xmcd_ext(s)).unwrap_or_default();
            let comment = if !track_ext.is_empty() {
                track_ext
            } else {
                album_comment.clone()
            };
            MetadataTrack {
                num: format!("{:02}", i + 1),
                title,
                artist,
                composer: String::new(),
                lyricist: String::new(),
                arranger: String::new(),
                comment,
                publisher: String::new(),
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
        publisher: String::new(),
        comment: album_comment,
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
        let mut disc_num: u64 = 1;
        let mut disc_cnt: u64 = 1;
        if let Ok(tr) = track_resp {
            if let Ok(tj) = tr.json::<Value>().await {
                if let Some(arr) = tj["results"].as_array() {
                    for entry in arr {
                        if entry["wrapperType"].as_str() == Some("track") {
                            if let Some(dn) = entry["discNumber"].as_u64() {
                                if tracks.is_empty() && dn > 0 {
                                    disc_num = dn;
                                }
                            }
                            if let Some(dc) = entry["discCount"].as_u64() {
                                if dc > disc_cnt {
                                    disc_cnt = dc;
                                }
                            }
                            let tnum = entry["trackNumber"].as_u64().unwrap_or((tracks.len() + 1) as u64);
                            let ms = entry["trackTimeMillis"].as_u64().unwrap_or(0);
                            tracks.push(MetadataTrack {
                                num: format!("{:02}", tnum),
                                title: entry["trackName"].as_str().unwrap_or("").to_string(),
                                artist: entry["artistName"].as_str().unwrap_or(&album_artist).to_string(),
                                composer: String::new(),
                                lyricist: String::new(),
                                arranger: String::new(),
                                comment: String::new(),
                                publisher: String::new(),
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
            disc: format!("{}/{}", disc_num, disc_cnt.max(disc_num)),
            catalog: String::new(),
            publisher: String::new(),
            comment: String::new(),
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
        // Fetch full tracks + genres + labels + composer/lyricist/arranger relations
        let detail_url = format!(
            "https://musicbrainz.org/ws/2/release/{}?inc=recordings+artists+artist-credits+labels+release-groups+genres+tags+recording-level-rels+work-level-rels+artist-rels+work-rels&fmt=json",
            rel_id
        );
        let dr = match client.get(&detail_url).send().await {
            Ok(r) if r.status().is_success() => r,
            _ => {
                let lite = format!(
                    "https://musicbrainz.org/ws/2/release/{}?inc=recordings+artists+artist-credits+labels+release-groups+genres+tags&fmt=json",
                    rel_id
                );
                let Ok(r2) = client.get(&lite).send().await else { continue };
                if !r2.status().is_success() {
                    continue;
                }
                r2
            }
        };
        let Ok(dj) = dr.json::<Value>().await else { continue };
        out.push(parse_mb_release(&dj, None, 92));
    }
    Ok(out)
}

fn normalize_for_match(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mapped = match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            _ => c,
        };
        let lower = mapped.to_lowercase().to_string();
        for lc in lower.chars() {
            if lc.is_alphanumeric() || ('\u{3040}'..='\u{9FFF}').contains(&lc) {
                out.push(lc);
            }
        }
    }
    out
}

fn score_cover_match(target_album: &str, target_artist: &str, cand_album: &str, cand_artist: &str) -> u32 {
    let ta = normalize_for_match(target_album);
    let tr = normalize_for_match(target_artist);
    let ca = normalize_for_match(cand_album);
    let cr = normalize_for_match(cand_artist);

    if ta.is_empty() || ca.is_empty() {
        return 0;
    }

    let mut score = 0u32;
    if ta == ca {
        score += 65;
    } else if ca.contains(&ta) || ta.contains(&ca) {
        let min_len = ta.chars().count().min(ca.chars().count());
        let max_len = ta.chars().count().max(ca.chars().count()).max(1);
        if min_len >= 3 && (min_len * 100 / max_len) >= 35 {
            score += 45;
        } else if min_len >= 4 {
            score += 25;
        }
    } else {
        // Check shared word/character bigram overlap
        let ta_chars: Vec<char> = ta.chars().collect();
        let ca_chars: Vec<char> = ca.chars().collect();
        if ta_chars.len() >= 3 && ca_chars.len() >= 3 {
            let mut hits = 0usize;
            for w in ta_chars.windows(2) {
                if ca_chars.windows(2).any(|cw| cw == w) {
                    hits += 1;
                }
            }
            let ratio = hits * 100 / (ta_chars.len() - 1).max(1);
            if ratio >= 60 {
                score += 35;
            } else if ratio >= 40 {
                score += 20;
            }
        }
    }

    // Artist match bonus
    if !tr.is_empty() && !cr.is_empty() && tr != "variousartists" && tr != "various" {
        if tr == cr {
            score += 35;
        } else if cr.contains(&tr) || tr.contains(&cr) {
            score += 25;
        }
    } else if score >= 45 {
        // Various Artists or no artist specified: rely on strong album match
        score += 10;
    }

    score
}

/// Search high-resolution album cover candidates from Cover Art Archive + iTunes JP/US + Deezer.
pub async fn search_covers(
    album: &str,
    artist: &str,
    mb_release_id: Option<&str>,
    mb_release_group_id: Option<&str>,
) -> Result<Vec<CoverCandidate>, String> {
    let client = http_client()?;
    let mut raw_entries: Vec<(u32, String, String, String, u32, u32)> = Vec::new();
    let mut seen_urls: std::collections::HashSet<String> = std::collections::HashSet::new();

    // 1. Cover Art Archive (Release & Release Group)
    if let Some(rel_id) = mb_release_id.filter(|s| s.len() >= 32) {
        let url = format!("https://coverartarchive.org/release/{}/front-1200", rel_id);
        seen_urls.insert(url.clone());
        raw_entries.push((120, "Cover Art Archive".into(), "MusicBrainz 公式盤".into(), url, 1200, 1200));
    }
    if let Some(rg_id) = mb_release_group_id.filter(|s| s.len() >= 32) {
        let url = format!("https://coverartarchive.org/release-group/{}/front-1200", rg_id);
        if seen_urls.insert(url.clone()) {
            raw_entries.push((115, "Cover Art Archive".into(), "MusicBrainz 関連盤".into(), url, 1200, 1200));
        }
    }

    let clean_album = normalize_search_term(album);
    let clean_artist = normalize_search_term(artist);
    let term = format!("{} {}", clean_artist, clean_album).trim().to_string();

    if !term.is_empty() {
        let itunes_jp_fut = client
            .get("https://itunes.apple.com/search")
            .query(&[
                ("term", term.as_str()),
                ("country", "jp"),
                ("entity", "album"),
                ("limit", "8"),
            ])
            .send();

        let itunes_us_fut = client
            .get("https://itunes.apple.com/search")
            .query(&[
                ("term", term.as_str()),
                ("country", "us"),
                ("entity", "album"),
                ("limit", "5"),
            ])
            .send();

        let deezer_fut = client
            .get("https://api.deezer.com/search/album")
            .query(&[("q", term.as_str()), ("limit", "6")])
            .send();

        let (jp_res, us_res, dz_res) = tokio::join!(itunes_jp_fut, itunes_us_fut, deezer_fut);

        for (res, src) in [(jp_res, "iTunes JP"), (us_res, "iTunes US")] {
            if let Ok(resp) = res {
                if let Ok(json) = resp.json::<Value>().await {
                    if let Some(arr) = json["results"].as_array() {
                        for item in arr {
                            if let Some(u100) = item["artworkUrl100"].as_str() {
                                let hi_url = u100.replace("100x100bb", "1200x1200bb");
                                if !seen_urls.insert(hi_url.clone()) {
                                    continue;
                                }
                                let c_album = item["collectionName"].as_str().unwrap_or("");
                                let c_artist = item["artistName"].as_str().unwrap_or("");
                                let sc = score_cover_match(&clean_album, &clean_artist, c_album, c_artist);
                                let label = if c_artist.is_empty() {
                                    c_album.to_string()
                                } else {
                                    format!("{} — {}", c_album, c_artist)
                                };
                                raw_entries.push((sc, src.into(), label, hi_url, 1200, 1200));
                            }
                        }
                    }
                }
            }
        }

        if let Ok(resp) = dz_res {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(arr) = json["data"].as_array() {
                    for item in arr {
                        let url_opt = item["cover_xl"]
                            .as_str()
                            .or_else(|| item["cover_big"].as_str())
                            .filter(|u| !u.is_empty());
                        if let Some(hi_url) = url_opt {
                            if !seen_urls.insert(hi_url.to_string()) {
                                continue;
                            }
                            let c_album = item["title"].as_str().unwrap_or("");
                            let c_artist = item["artist"]["name"].as_str().unwrap_or("");
                            let sc = score_cover_match(&clean_album, &clean_artist, c_album, c_artist);
                            let label = if c_artist.is_empty() {
                                c_album.to_string()
                            } else {
                                format!("{} — {}", c_album, c_artist)
                            };
                            raw_entries.push((sc, "Deezer".into(), label, hi_url.to_string(), 1000, 1000));
                        }
                    }
                }
            }
        }
    }

    raw_entries.sort_by(|a, b| b.0.cmp(&a.0));
    raw_entries.truncate(12);

    // Download thumbnails concurrently (up to 12)
    let mut handles = Vec::new();
    for (_sc, source, label, url, w, h) in raw_entries {
        let cl = client.clone();
        handles.push(tokio::spawn(async move {
            let resp = cl.get(&url).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let bytes = resp.bytes().await.ok()?;
            let res = crate::tags::resize_image_bytes(&bytes, 420).ok()?;
            Some(CoverCandidate {
                source,
                label,
                url,
                fallback_url: None,
                width: res.original_width.max(w.min(res.original_width.max(1))),
                height: res.original_height.max(h.min(res.original_height.max(1))),
                data_url: Some(res.data_url),
            })
        }));
    }

    let mut out = Vec::new();
    for h in handles {
        if let Ok(Some(cand)) = h.await {
            out.push(cand);
        }
    }

    Ok(out)
}

fn browser_http_client(secs: u64) -> Result<Client, String> {
    Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0")
        .timeout(Duration::from_secs(secs))
        .build()
        .map_err(|e| e.to_string())
}

fn unescape_html_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Extract image entries (murl, turl, title) from Bing Images async HTML response.
fn parse_bing_image_cards(html: &str) -> Vec<(String, String, String)> {
    let mut results = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut rest = html;

    while let Some(pos) = rest.find(" m=\"{") {
        let after = &rest[pos + 4..];
        let Some(end_q) = after.find('"') else {
            break;
        };
        let raw_attr = &after[..end_q];
        rest = &after[end_q + 1..];

        let unescaped = unescape_html_entities(raw_attr);
        if let Ok(v) = serde_json::from_str::<Value>(&unescaped) {
            let murl = v["murl"].as_str().unwrap_or("").trim().to_string();
            let turl = v["turl"].as_str().unwrap_or("").trim().to_string();
            let title = v["t"].as_str().unwrap_or("Web画像").trim().to_string();
            if !murl.is_empty()
                && (murl.starts_with("https://") || murl.starts_with("http://"))
                && seen.insert(murl.clone())
            {
                results.push((murl, turl, title));
            }
        }
    }

    results
}

/// Search web images directly inside DiscSheet (Bing Images async + iTunes/Deezer fallback)
/// so users can visually pick any album cover with 1 click.
pub async fn search_web_covers(query: &str) -> Result<Vec<CoverCandidate>, String> {
    let clean_q = normalize_search_term(query);
    if clean_q.is_empty() {
        return Ok(Vec::new());
    }

    let web_client = browser_http_client(8)?;
    let search_q = if clean_q.contains("ジャケット") || clean_q.to_lowercase().contains("cover") || clean_q.to_lowercase().contains("album") {
        clean_q.clone()
    } else {
        format!("{} ジャケット", clean_q)
    };

    let mut entries: Vec<(String, String, String, String)> = Vec::new(); // (source, title, url, thumb_url)
    let mut seen = std::collections::HashSet::new();

    // 1. Bing Images async HTML (returns full-res murl + fast Bing CDN turl)
    if let Ok(resp) = web_client
        .get("https://www.bing.com/images/async")
        .header("Accept-Language", "ja,en-US;q=0.9,en;q=0.8")
        .query(&[
            ("q", search_q.as_str()),
            ("first", "1"),
            ("count", "24"),
            ("mmasync", "1"),
            ("adlt", "off"),
        ])
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                for (murl, turl, title) in parse_bing_image_cards(&html) {
                    if seen.insert(murl.clone()) {
                        let thumb = if turl.starts_with("http") { turl } else { murl.clone() };
                        entries.push(("Web検索".into(), title, murl, thumb));
                    }
                }
            }
        }
    }

    // 2. Supplement with iTunes JP & Deezer if Web search returned fewer than 8 items
    if entries.len() < 8 {
        if let Ok(api_client) = http_client() {
            if let Ok(resp) = api_client
                .get("https://itunes.apple.com/search")
                .query(&[
                    ("term", clean_q.as_str()),
                    ("country", "jp"),
                    ("entity", "album"),
                    ("limit", "6"),
                ])
                .send()
                .await
            {
                if let Ok(json) = resp.json::<Value>().await {
                    if let Some(arr) = json["results"].as_array() {
                        for item in arr {
                            if let Some(u100) = item["artworkUrl100"].as_str() {
                                let hi = u100.replace("100x100bb", "1200x1200bb");
                                let thumb = u100.replace("100x100bb", "400x400bb");
                                if seen.insert(hi.clone()) {
                                    let title = format!(
                                        "{} — {}",
                                        item["collectionName"].as_str().unwrap_or(""),
                                        item["artistName"].as_str().unwrap_or("")
                                    );
                                    entries.push(("iTunes JP".into(), title, hi, thumb));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    entries.truncate(16);

    // Fetch thumbnails concurrently via fast CDN URLs so WebView renders all cards instantly
    let mut handles = Vec::new();
    for (source, label, murl, turl) in entries {
        let cl = web_client.clone();
        handles.push(tokio::spawn(async move {
            let fetch_url = if !turl.is_empty() { &turl } else { &murl };
            let resp = match cl.get(fetch_url).send().await {
                Ok(r) if r.status().is_success() => r,
                _ if fetch_url != &murl => match cl.get(&murl).send().await {
                    Ok(r) if r.status().is_success() => r,
                    _ => return None,
                },
                _ => return None,
            };
            let bytes = resp.bytes().await.ok()?;
            let res = crate::tags::resize_image_bytes(&bytes, 360).ok()?;
            Some(CoverCandidate {
                source,
                label,
                url: murl,
                fallback_url: if !turl.is_empty() { Some(turl) } else { None },
                width: res.original_width,
                height: res.original_height,
                data_url: Some(res.data_url),
            })
        }));
    }

    let mut out = Vec::new();
    for h in handles {
        if let Ok(Some(cand)) = h.await {
            out.push(cand);
        }
    }

    Ok(out)
}

pub async fn download_and_resize_cover(
    url: &str,
    fallback_url: Option<&str>,
    max_dim: u32,
) -> Result<crate::models::ResizedImageResult, String> {
    let client = browser_http_client(10)?;
    let primary = client
        .get(url)
        .header("Accept", "image/avif,image/webp,image/apng,image/*,*/*;q=0.8")
        .send()
        .await;

    if let Ok(resp) = primary {
        if resp.status().is_success() {
            if let Ok(bytes) = resp.bytes().await {
                if let Ok(res) = crate::tags::resize_image_bytes(&bytes, max_dim) {
                    return Ok(res);
                }
            }
        }
    }

    if let Some(fb) = fallback_url.filter(|u| !u.trim().is_empty() && *u != url) {
        let resp = client.get(fb).send().await.map_err(|e| e.to_string())?;
        if resp.status().is_success() {
            let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
            return crate::tags::resize_image_bytes(&bytes, max_dim);
        }
    }

    Err("画像のダウンロードに失敗しました（サイト側で直接取得が制限されている可能性があります）".to_string())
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
    target_album: &str,
    target_artist: &str,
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
            ("limit", "6"),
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

    // Rank candidates by strict album + artist match score to avoid wrong covers
    let mut ranked: Vec<(u32, &str)> = results
        .iter()
        .filter_map(|item| {
            let u100 = item["artworkUrl100"].as_str()?;
            let c_album = item["collectionName"].as_str().unwrap_or("");
            let c_artist = item["artistName"].as_str().unwrap_or("");
            let sc = score_cover_match(target_album, target_artist, c_album, c_artist);
            if sc >= 55 {
                Some((sc, u100))
            } else {
                None
            }
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));

    for (_sc, u100) in ranked.into_iter().take(2) {
        let hi = u100.replace("100x100bb", "1200x1200bb");
        if let Some(res) = try_download_cover(client, &hi, max_dim, label).await {
            return Some(res);
        }
        let med = u100.replace("100x100bb", "600x600bb");
        if let Some(res) = try_download_cover(client, &med, max_dim, label).await {
            return Some(res);
        }
    }
    None
}

async fn try_deezer_cover(
    client: &Client,
    term: &str,
    target_album: &str,
    target_artist: &str,
    max_dim: u32,
) -> Option<AutoCoverResult> {
    if term.trim().is_empty() {
        return None;
    }
    let resp = client
        .get("https://api.deezer.com/search/album")
        .query(&[("q", term), ("limit", "5")])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    let results = json["data"].as_array()?;
    let mut ranked: Vec<(u32, &str)> = results
        .iter()
        .filter_map(|item| {
            let url = item["cover_xl"]
                .as_str()
                .or_else(|| item["cover_big"].as_str())
                .filter(|u| !u.is_empty())?;
            let c_album = item["title"].as_str().unwrap_or("");
            let c_artist = item["artist"]["name"].as_str().unwrap_or("");
            let sc = score_cover_match(target_album, target_artist, c_album, c_artist);
            if sc >= 55 {
                Some((sc, url))
            } else {
                None
            }
        })
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));

    for (_sc, url) in ranked.into_iter().take(2) {
        if let Some(res) = try_download_cover(client, url, max_dim, "Deezer").await {
            return Some(res);
        }
    }
    None
}

/// 5-stage automatic album cover fetcher with strict match verification:
/// 1) Direct candidate URL -> 2) CAA Release -> 3) CAA Release Group -> 4) iTunes JP/US (strict score) -> 5) Deezer (strict score)
pub async fn auto_fetch_cover(
    cover_url: Option<&str>,
    mb_release_id: Option<&str>,
    mb_release_group_id: Option<&str>,
    album: &str,
    artist: &str,
    max_dim: u32,
) -> Result<Option<AutoCoverResult>, String> {
    let client = http_client()?;

    // Stage 1: Direct URL (e.g. exact MusicBrainz release CAA front-1200 or selected iTunes release)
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

    // Stage 2: Cover Art Archive (Release /front fallback)
    if let Some(rel_id) = mb_release_id.filter(|s| s.len() >= 32) {
        let front_url = format!("https://coverartarchive.org/release/{}/front", rel_id);
        if let Some(res) = try_download_cover(&client, &front_url, max_dim, "Cover Art Archive").await {
            return Ok(Some(res));
        }
    }

    // Stage 3: Cover Art Archive (Release Group)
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

    // Stage 4 & 5: iTunes JP / US & Deezer with strict relevance check
    let clean_album = normalize_search_term(album);
    let clean_artist = normalize_search_term(artist);
    let combined = format!("{} {}", clean_artist, clean_album).trim().to_string();

    if !combined.is_empty() {
        if let Some(res) = try_itunes_cover(&client, &combined, &clean_album, &clean_artist, "jp", max_dim).await {
            return Ok(Some(res));
        }
        if let Some(res) = try_deezer_cover(&client, &combined, &clean_album, &clean_artist, max_dim).await {
            return Ok(Some(res));
        }
        if let Some(res) = try_itunes_cover(&client, &combined, &clean_album, &clean_artist, "us", max_dim).await {
            return Ok(Some(res));
        }
    }

    Ok(None)
}

#[derive(Debug, Clone, Copy)]
pub struct AccurateRipDbEntry {
    pub crc: u32,
    pub offset_crc: u32,
    pub confidence: u8,
}

/// Fetch AccurateRip v1/v2 binary database entry and return map of track_index -> Vec<AccurateRipDbEntry>.
pub async fn fetch_accuraterip_checksums(
    track_count: u8,
    id1: u32,
    id2: u32,
    cddb_id: &str,
) -> Vec<Vec<AccurateRipDbEntry>> {
    let mut per_track: Vec<Vec<AccurateRipDbEntry>> = vec![Vec::new(); track_count as usize];
    let c = format!("{:08x}", id1);
    let url = format!(
        "http://www.accuraterip.com/accuraterip/{}/{}/{}/dBAR-{:03}-{:08x}-{:08x}-{}.bin",
        &c[7..8],
        &c[6..7],
        &c[5..6],
        track_count,
        id1,
        id2,
        cddb_id.to_lowercase()
    );
    let Ok(client) = http_client() else { return per_track };
    let Ok(resp) = client.get(&url).send().await else { return per_track };
    if !resp.status().is_success() {
        return per_track;
    }
    let Ok(bytes) = resp.bytes().await else { return per_track };

    // Each chunk: 1 byte track_count, 4 bytes id1, 4 bytes id2, 4 bytes cddb_id,
    // then track_count * (1 byte conf + 4 bytes crc + 4 bytes offset_crc)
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
            let confidence = bytes[off];
            let crc = u32::from_le_bytes([
                bytes[off + 1],
                bytes[off + 2],
                bytes[off + 3],
                bytes[off + 4],
            ]);
            let offset_crc = u32::from_le_bytes([
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
                bytes[off + 8],
            ]);
            if t < per_track.len() {
                per_track[t].push(AccurateRipDbEntry {
                    crc,
                    offset_crc,
                    confidence,
                });
            }
        }
        pos += needed;
    }
    per_track
}
