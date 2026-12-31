use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortReadingItem {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub kind: String, // "artist" | "album" | "title"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortReadingRequest {
    pub items: Vec<SortReadingItem>,
    #[serde(default = "default_script")]
    pub script: String, // "hiragana" | "katakana"
    #[serde(default = "default_true")]
    pub use_wikipedia: bool,
}

fn default_script() -> String {
    "hiragana".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortReadingResult {
    pub id: String,
    pub reading: String,
    pub source: String, // "wikipedia" | "msime" | "rule"
}

static WIKI_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

fn wiki_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    WIKI_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn contains_kanji(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{4E00}'..='\u{9FFF}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{F900}'..='\u{FAFF}'
                | '々'
                | '〆'
                | 'ヶ'
        )
    })
}

fn contains_japanese(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{3040}'..='\u{309F}'
                | '\u{30A0}'..='\u{30FF}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{FF65}'..='\u{FF9F}'
                | '々'
                | '〆'
        )
    })
}

fn to_half_width_basic(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mapped = match c {
            '！'..='～' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '　' => ' ',
            '’' | '‘' => '\'',
            '”' | '“' => '"',
            _ => c,
        };
        out.push(mapped);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Convert half-width katakana to full-width katakana (including dakuten/handakuten combinations).
fn halfwidth_kana_to_fullwidth(input: &str) -> String {
    const BASE: &[(char, char)] = &[
        ('ｦ', 'ヲ'), ('ｧ', 'ァ'), ('ｨ', 'ィ'), ('ｩ', 'ゥ'), ('ｪ', 'ェ'), ('ｫ', 'ォ'),
        ('ｬ', 'ャ'), ('ｭ', 'ュ'), ('ｮ', 'ョ'), ('ｯ', 'ッ'), ('ｰ', 'ー'),
        ('ｱ', 'ア'), ('ｲ', 'イ'), ('ｳ', 'ウ'), ('ｴ', 'エ'), ('ｵ', 'オ'),
        ('ｶ', 'カ'), ('ｷ', 'キ'), ('ｸ', 'ク'), ('ｹ', 'ケ'), ('ｺ', 'コ'),
        ('ｻ', 'サ'), ('ｼ', 'シ'), ('ｽ', 'ス'), ('ｾ', 'セ'), ('ｿ', 'ソ'),
        ('ﾀ', 'タ'), ('ﾁ', 'チ'), ('ﾂ', 'ツ'), ('ﾃ', 'テ'), ('ﾄ', 'ト'),
        ('ﾅ', 'ナ'), ('ﾆ', 'ニ'), ('ﾇ', 'ヌ'), ('ﾈ', 'ネ'), ('ﾉ', 'ノ'),
        ('ﾊ', 'ハ'), ('ﾋ', 'ヒ'), ('ﾌ', 'フ'), ('ﾍ', 'ヘ'), ('ﾎ', 'ホ'),
        ('ﾏ', 'マ'), ('ﾐ', 'ミ'), ('ﾑ', 'ム'), ('ﾒ', 'メ'), ('ﾓ', 'モ'),
        ('ﾔ', 'ヤ'), ('ﾕ', 'ユ'), ('ﾖ', 'ヨ'),
        ('ﾗ', 'ラ'), ('ﾘ', 'リ'), ('ﾙ', 'ル'), ('ﾚ', 'レ'), ('ﾛ', 'ロ'),
        ('ﾜ', 'ワ'), ('ﾝ', 'ン'),
    ];
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(&(_, full)) = BASE.iter().find(|&&(h, _)| h == c) {
            let next = chars.get(i + 1).copied();
            if next == Some('ﾞ') {
                let voiced = match full {
                    'ウ' => Some('ヴ'),
                    'カ' => Some('ガ'), 'キ' => Some('ギ'), 'ク' => Some('グ'), 'ケ' => Some('ゲ'), 'コ' => Some('ゴ'),
                    'サ' => Some('ザ'), 'シ' => Some('ジ'), 'ス' => Some('ズ'), 'セ' => Some('ゼ'), 'ソ' => Some('ゾ'),
                    'タ' => Some('ダ'), 'チ' => Some('ヂ'), 'ツ' => Some('ヅ'), 'テ' => Some('デ'), 'ト' => Some('ド'),
                    'ハ' => Some('バ'), 'ヒ' => Some('ビ'), 'フ' => Some('ブ'), 'ヘ' => Some('ベ'), 'ホ' => Some('ボ'),
                    _ => None,
                };
                if let Some(v) = voiced {
                    out.push(v);
                    i += 2;
                    continue;
                }
            } else if next == Some('ﾟ') {
                let semi = match full {
                    'ハ' => Some('パ'), 'ヒ' => Some('ピ'), 'フ' => Some('プ'), 'ヘ' => Some('ペ'), 'ホ' => Some('ポ'),
                    _ => None,
                };
                if let Some(s) = semi {
                    out.push(s);
                    i += 2;
                    continue;
                }
            }
            out.push(full);
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn katakana_to_hiragana(s: &str) -> String {
    s.chars()
        .map(|c| {
            if ('\u{30A1}'..='\u{30F6}').contains(&c) {
                char::from_u32(c as u32 - 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

fn hiragana_to_katakana(s: &str) -> String {
    s.chars()
        .map(|c| {
            if ('\u{3041}'..='\u{3096}').contains(&c) {
                char::from_u32(c as u32 + 0x60).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

fn strip_english_article(s: &str) -> String {
    let trimmed = s.trim();
    for prefix in ["The ", "the ", "THE ", "A ", "a ", "An ", "an ", "AN "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if !rest.trim().is_empty() {
                return rest.trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

fn finalize_reading(raw: &str, script: &str) -> String {
    let full = halfwidth_kana_to_fullwidth(raw);
    let half = to_half_width_basic(&full);
    let stripped = strip_english_article(&half);
    if script.eq_ignore_ascii_case("katakana") {
        hiragana_to_katakana(&stripped)
    } else {
        katakana_to_hiragana(&stripped)
    }
}

/// Extract the Japanese reading from a ja.wikipedia.org lead sentence.
/// Example: "米津 玄師（よねづ けんし、1991年3月10日 - ）は、..." -> Some("よねづけんし")
fn extract_wiki_reading(extract: &str) -> Option<String> {
    let first_line = extract.lines().next()?.trim();
    if first_line.is_empty() {
        return None;
    }

    // Look for the first parenthesized block near the beginning of the intro
    let open_idx = first_line.find('（').or_else(|| first_line.find('('))?;
    if open_idx > 120 {
        return None;
    }
    let after_open = &first_line[open_idx + first_line[open_idx..].chars().next()?.len_utf8()..];
    let close_idx = after_open.find('）').or_else(|| after_open.find(')'))?;
    let inside = &after_open[..close_idx];

    // Take the segment before the first separator (、, ,, ；, ;)
    let first_part = inside
        .split(['、', ',', '，', '；', ';', '・'])
        .next()
        .unwrap_or(inside)
        .trim();

    // Remove spaces and check that it is genuinely kana (hiragana / katakana / prolonged mark)
    let compact: String = first_part.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return None;
    }

    let is_kana_reading = compact.chars().all(|c| {
        matches!(
            c,
            '\u{3041}'..='\u{3096}'
                | '\u{30A1}'..='\u{30FA}'
                | 'ー'
                | '・'
                | '0'..='9'
                | 'a'..='z'
                | 'A'..='Z'
        )
    });
    let has_kana = compact
        .chars()
        .any(|c| matches!(c, '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}'));

    if is_kana_reading && has_kana {
        Some(compact)
    } else {
        None
    }
}

async fn lookup_wikipedia_reading(client: &Client, term: &str) -> Option<String> {
    let key = term.trim().to_string();
    if key.is_empty() || !contains_kanji(&key) {
        return None;
    }

    if let Ok(cache) = wiki_cache().lock() {
        if let Some(cached) = cache.get(&key) {
            return cached.clone();
        }
    }

    let resp = client
        .get("https://ja.wikipedia.org/w/api.php")
        .query(&[
            ("action", "query"),
            ("prop", "extracts"),
            ("exintro", "1"),
            ("explaintext", "1"),
            ("exsentences", "1"),
            ("redirects", "1"),
            ("format", "json"),
            ("titles", key.as_str()),
        ])
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let json: Value = resp.json().await.ok()?;
    let pages = json["query"]["pages"].as_object()?;
    let mut found: Option<String> = None;
    for (page_id, page) in pages {
        if page_id == "-1" {
            continue;
        }
        if let Some(extract) = page["extract"].as_str() {
            if let Some(reading) = extract_wiki_reading(extract) {
                found = Some(reading);
                break;
            }
        }
    }

    if let Ok(mut cache) = wiki_cache().lock() {
        cache.insert(key, found.clone());
    }
    found
}

/// Split a string into Japanese-bearing chunks vs non-Japanese chunks so that
/// ASCII English titles/parentheticals (e.g. "夜に駆ける (Remix)") stay untouched
/// while Japanese spans are passed cleanly through Windows MS-IME IFELanguage.
fn split_japanese_spans(input: &str) -> Vec<(bool, String)> {
    let mut spans: Vec<(bool, String)> = Vec::new();
    let mut cur_is_jp: Option<bool> = None;
    let mut buf = String::new();

    for c in input.chars() {
        let is_jp = matches!(
            c,
            '\u{3040}'..='\u{309F}'
                | '\u{30A0}'..='\u{30FF}'
                | '\u{4E00}'..='\u{9FFF}'
                | '\u{3400}'..='\u{4DBF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{FF65}'..='\u{FF9F}'
                | '々'
                | '〆'
        );
        match cur_is_jp {
            Some(flag) if flag == is_jp => buf.push(c),
            Some(flag) => {
                spans.push((flag, std::mem::take(&mut buf)));
                cur_is_jp = Some(is_jp);
                buf.push(c);
            }
            None => {
                cur_is_jp = Some(is_jp);
                buf.push(c);
            }
        }
    }
    if let Some(flag) = cur_is_jp {
        if !buf.is_empty() {
            spans.push((flag, buf));
        }
    }
    spans
}

#[cfg(windows)]
mod win_ime {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    type HRESULT = i32;
    type BSTR = *mut u16;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    // IID_IFELanguage = {019F7152-E6DB-11D0-83C3-00C04FDDB82E}
    const IID_IFELANGUAGE: GUID = GUID {
        data1: 0x019F7152,
        data2: 0xE6DB,
        data3: 0x11D0,
        data4: [0x83, 0xC3, 0x00, 0xC0, 0x4F, 0xDD, 0xB8, 0x2E],
    };

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const CLSCTX_INPROC_SERVER: u32 = 0x1;
    const CLSCTX_LOCAL_SERVER: u32 = 0x4;

    #[repr(C)]
    struct IFELanguageVtbl {
        query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        open: unsafe extern "system" fn(*mut c_void) -> HRESULT,
        close: unsafe extern "system" fn(*mut c_void) -> HRESULT,
        get_jmorph_result: unsafe extern "system" fn(
            *mut c_void,
            u32,
            u32,
            i32,
            *const u16,
            *const u32,
            *mut *mut c_void,
        ) -> HRESULT,
        get_conversion_mode_caps: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT,
        get_phonetic: unsafe extern "system" fn(*mut c_void, BSTR, i32, i32, *mut BSTR) -> HRESULT,
        get_conversion: unsafe extern "system" fn(*mut c_void, BSTR, i32, i32, *mut BSTR) -> HRESULT,
    }

    #[repr(C)]
    struct IFELanguage {
        vtbl: *const IFELanguageVtbl,
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> HRESULT;
        fn CoUninitialize();
        fn CLSIDFromProgID(lpsz_prog_id: *const u16, lp_clsid: *mut GUID) -> HRESULT;
        fn CoCreateInstance(
            rclsid: *const GUID,
            punk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> HRESULT;
    }

    #[link(name = "oleaut32")]
    extern "system" {
        fn SysAllocStringLen(str_in: *const u16, ui: u32) -> BSTR;
        fn SysStringLen(bstr: BSTR) -> u32;
        fn SysFreeString(bstr: BSTR);
    }

    /// Batch-convert a list of strings using Windows MS-IME IFELanguage::GetPhonetic on a single STA session.
    pub fn batch_get_phonetic(inputs: &[String]) -> Vec<Option<String>> {
        let mut results = vec![None; inputs.len()];
        if inputs.is_empty() {
            return results;
        }

        unsafe {
            let hr_init = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED);
            let should_uninit = hr_init >= 0;

            let mut clsid = GUID {
                data1: 0,
                data2: 0,
                data3: 0,
                data4: [0; 8],
            };

            let mut found_clsid = false;
            for prog_id in ["MSIME.Japan", "MSIME.Japan.10", "MSIME.Japan.9"] {
                let wide: Vec<u16> = prog_id.encode_utf16().chain(std::iter::once(0)).collect();
                if CLSIDFromProgID(wide.as_ptr(), &mut clsid) >= 0 {
                    found_clsid = true;
                    break;
                }
            }

            if !found_clsid {
                if should_uninit {
                    CoUninitialize();
                }
                return results;
            }

            let mut raw_ptr: *mut c_void = null_mut();
            let hr_create = CoCreateInstance(
                &clsid,
                null_mut(),
                CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER,
                &IID_IFELANGUAGE,
                &mut raw_ptr,
            );
            if hr_create < 0 || raw_ptr.is_null() {
                if should_uninit {
                    CoUninitialize();
                }
                return results;
            }

            let fe = raw_ptr as *mut IFELanguage;
            let vtbl = (*fe).vtbl;
            if ((*vtbl).open)(raw_ptr) < 0 {
                ((*vtbl).release)(raw_ptr);
                if should_uninit {
                    CoUninitialize();
                }
                return results;
            }

            for (idx, text) in inputs.iter().enumerate() {
                if text.is_empty() {
                    continue;
                }
                let utf16: Vec<u16> = text.encode_utf16().collect();
                let bstr_in = SysAllocStringLen(
                    if utf16.is_empty() { null() } else { utf16.as_ptr() },
                    utf16.len() as u32,
                );
                if bstr_in.is_null() {
                    continue;
                }
                let mut bstr_out: BSTR = null_mut();
                // IFELanguage::GetPhonetic uses 1-based start index; length = -1 converts entire string.
                let hr = ((*vtbl).get_phonetic)(raw_ptr, bstr_in, 1, -1, &mut bstr_out);
                if hr >= 0 && !bstr_out.is_null() {
                    let len = SysStringLen(bstr_out) as usize;
                    if len > 0 {
                        let slice = std::slice::from_raw_parts(bstr_out, len);
                        let converted = String::from_utf16_lossy(slice);
                        if !converted.trim().is_empty() {
                            results[idx] = Some(converted);
                        }
                    }
                    SysFreeString(bstr_out);
                }
                SysFreeString(bstr_in);
            }

            ((*vtbl).close)(raw_ptr);
            ((*vtbl).release)(raw_ptr);

            if should_uninit {
                CoUninitialize();
            }
        }

        results
    }
}

#[cfg(not(windows))]
mod win_ime {
    pub fn batch_get_phonetic(inputs: &[String]) -> Vec<Option<String>> {
        vec![None; inputs.len()]
    }
}

fn convert_text_with_ime_map(text: &str, ime_map: &HashMap<String, String>) -> (String, bool) {
    let mut out = String::with_capacity(text.len());
    let mut used_ime = false;
    for (is_jp, span) in split_japanese_spans(text) {
        if is_jp && contains_kanji(&span) {
            if let Some(conv) = ime_map.get(&span) {
                out.push_str(conv);
                used_ime = true;
                continue;
            }
        }
        out.push_str(&span);
    }
    (out, used_ime)
}

pub async fn generate_sort_readings(req: SortReadingRequest) -> Result<Vec<SortReadingResult>, String> {
    let script = if req.script.eq_ignore_ascii_case("katakana") {
        "katakana"
    } else {
        "hiragana"
    };

    // 1. Optional Wikipedia lookup for proper nouns (artists / albums with kanji)
    let mut wiki_hits: HashMap<String, String> = HashMap::new();
    if req.use_wikipedia {
        let mut unique_terms: Vec<String> = Vec::new();
        for item in &req.items {
            let trimmed = item.text.trim();
            if (item.kind == "artist" || item.kind == "album")
                && contains_kanji(trimmed)
                && !unique_terms.iter().any(|t| t == trimmed)
            {
                unique_terms.push(trimmed.to_string());
            }
        }

        if !unique_terms.is_empty() {
            if let Ok(client) = Client::builder()
                .user_agent("DiscSheet/0.5.0 (https://github.com/masazero/discsheet)")
                .timeout(Duration::from_secs(4))
                .build()
            {
                let futs = unique_terms.into_iter().take(6).map(|term| {
                    let cli = client.clone();
                    async move {
                        let r = lookup_wikipedia_reading(&cli, &term).await;
                        (term, r)
                    }
                });
                let joined = futures_join_all(futs).await;
                for (term, maybe_read) in joined {
                    if let Some(r) = maybe_read {
                        wiki_hits.insert(term, r);
                    }
                }
            }
        }
    }

    // 2. Collect unique Japanese spans that still contain kanji for batch MS-IME conversion
    let mut ime_inputs: Vec<String> = Vec::new();
    for item in &req.items {
        let trimmed = item.text.trim();
        if trimmed.is_empty() || wiki_hits.contains_key(trimmed) {
            continue;
        }
        if contains_kanji(trimmed) {
            for (is_jp, span) in split_japanese_spans(trimmed) {
                if is_jp && contains_kanji(&span) && !ime_inputs.iter().any(|s| s == &span) {
                    ime_inputs.push(span);
                }
            }
        }
    }

    let ime_map: HashMap<String, String> = if !ime_inputs.is_empty() {
        let inputs_clone = ime_inputs.clone();
        let outputs = tokio::task::spawn_blocking(move || win_ime::batch_get_phonetic(&inputs_clone))
            .await
            .unwrap_or_else(|_| vec![None; ime_inputs.len()]);
        let mut m = HashMap::new();
        for (src, dst) in ime_inputs.into_iter().zip(outputs.into_iter()) {
            if let Some(val) = dst {
                m.insert(src, val);
            }
        }
        m
    } else {
        HashMap::new()
    };

    // 3. Build final normalized readings
    let mut results = Vec::with_capacity(req.items.len());
    for item in req.items {
        let trimmed = item.text.trim();
        if trimmed.is_empty() {
            results.push(SortReadingResult {
                id: item.id,
                reading: String::new(),
                source: "rule".to_string(),
            });
            continue;
        }

        if let Some(w) = wiki_hits.get(trimmed) {
            results.push(SortReadingResult {
                id: item.id,
                reading: finalize_reading(w, script),
                source: "wikipedia".to_string(),
            });
            continue;
        }

        if contains_japanese(trimmed) {
            let (converted, used_ime) = convert_text_with_ime_map(trimmed, &ime_map);
            results.push(SortReadingResult {
                id: item.id,
                reading: finalize_reading(&converted, script),
                source: if used_ime { "msime" } else { "rule" }.to_string(),
            });
        } else {
            results.push(SortReadingResult {
                id: item.id,
                reading: finalize_reading(trimmed, script),
                source: "rule".to_string(),
            });
        }
    }

    Ok(results)
}

/// Lightweight concurrent join helper without needing the `futures` crate.
async fn futures_join_all<F, T>(iter: impl IntoIterator<Item = F>) -> Vec<T>
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let mut handles = Vec::new();
    for fut in iter {
        handles.push(tokio::spawn(fut));
    }
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(v) = h.await {
            out.push(v);
        }
    }
    out
}
