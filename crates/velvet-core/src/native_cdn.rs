//! Native direct-API HTTP/CDN stream extractors (runs on user's own IP, no shared Stremio proxy).
//!
//! Supported routes (6), exposed inside `harbor.http_backends` via `native://<slug>`:
//! 1. `4KHDHub` (dynamic domain via `domains.json`, redirectors + HubCloud / Pixeldrain)
//! 2. `HDHub4u` (Typesense `search.pingora.fyi` JSON API + post redirectors / HubCloud / Pixeldrain)
//! 3. `MoviesDrive` (`/search.php?q=` JSON API + `mdrive.*` archive pages / HubCloud / Pixeldrain)
//! 1. `4KHDHub` (dynamic domain via `domains.json` + HubCloud / Pixeldrain / R2)
//! 2. `HDHub4u` (dynamic domain via `domains.json` + Typesense search + HubCloud / Pixeldrain / R2)
//! 3. `MoviesDrive` (dynamic domain via `domains.json` + `search.php` + HubCloud / Pixeldrain / R2)

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use futures::future::join_all;
use reqwest::{Client, Url};
use serde_json::Value;
use tokio::sync::RwLock;
use tracing::info;

use crate::http_addon::BackendProbeResult;
use crate::models::StreamSource;

const DOMAINS_JSON_URL: &str =
    "https://raw.githubusercontent.com/phisher98/TVVVV/refs/heads/main/domains.json";
const HDHUB4U_TYPESENSE_URL: &str =
    "https://search.pingora.fyi/collections/post/documents/search";
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
const PER_ROUTE_TIMEOUT: Duration = Duration::from_secs(14);
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);
const DOMAINS_CACHE_TTL: Duration = Duration::from_secs(1800);
const MAX_REDIRECTORS: usize = 14;
const MAX_HUBCLOUD_LINKS: usize = 8;
const MAX_INTERMEDIATE_PAGES: usize = 8;

#[derive(Debug, Clone, Copy)]
pub struct NativeRouteMeta {
    pub slug: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub default_enabled: bool,
}

pub const NATIVE_ROUTES: &[NativeRouteMeta] = &[
    NativeRouteMeta {
        slug: "4khdhub",
        id: "native-4khdhub",
        name: "4KHDHub",
        default_enabled: true,
    },
    NativeRouteMeta {
        slug: "hdhub4u",
        id: "native-hdhub4u",
        name: "HDHub4u",
        default_enabled: true,
    },
    NativeRouteMeta {
        slug: "moviesdrive",
        id: "native-moviesdrive",
        name: "MoviesDrive",
        default_enabled: true,
    },
];

pub const NATIVE_ROUTE_SLUGS: &[&str] = &[
    "4khdhub",
    "hdhub4u",
    "moviesdrive",
];

pub const REMOVED_NATIVE_BACKEND_IDS: &[&str] = &[
    "native-bollyflix",
    "native-soapertv",
    "native-vixsrc",
];

pub const REMOVED_NATIVE_ROUTE_SLUGS: &[&str] = &[
    "bollyflix",
    "soapertv",
    "vixsrc",
];

pub fn is_native_cdn_source(src: &StreamSource) -> bool {
    src.is_http_cdn && src.id.starts_with("native:")
}

pub fn native_route_meta(slug: &str) -> Option<&'static NativeRouteMeta> {
    NATIVE_ROUTES
        .iter()
        .find(|m| m.slug.eq_ignore_ascii_case(slug.trim()))
}

#[derive(Clone, Debug)]
struct RouteExecCtx<'a> {
    priority: usize,
    backend_name: &'a str,
    provider: &'a str,
}

fn b64_decode(input: &str) -> Option<String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return None;
    }
    let val = |b: u8| -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' | b'-' => Some(62),
            b'/' | b'_' => Some(63),
            _ => None,
        }
    };
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits: u8 = 0;
    for b in clean {
        if b == b'=' {
            break;
        }
        let v = val(b)?;
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    String::from_utf8(out).ok()
}

fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='m' | 'A'..='M' => ((c as u8) + 13) as char,
            'n'..='z' | 'N'..='Z' => ((c as u8) - 13) as char,
            _ => c,
        })
        .collect()
}

fn unescape_html_url(raw: &str) -> String {
    raw.trim()
        .replace("&amp;", "&")
        .replace("&#38;", "&")
        .replace("&#x26;", "&")
        .replace("&#X26;", "&")
}

fn normalize_media_url(raw: &str) -> String {
    unescape_html_url(raw)
        .replace(' ', "%20")
        .replace('[', "%5B")
        .replace(']', "%5D")
}

async fn resolve_o_redirector(client: &Client, url: &str) -> Option<String> {
    let clean_url = unescape_html_url(url);
    let html = fetch_text(client, &clean_url, Some(&clean_url)).await?;
    let marker = "'o','";
    let start = html.find(marker)? + marker.len();
    let end = html[start..].find('\'')?;
    let raw = &html[start..start + end];
    let s1 = b64_decode(raw)?;
    let s2 = b64_decode(&s1)?;
    let s3 = rot13(&s2);
    let s4 = b64_decode(&s3)?;
    let json: Value = serde_json::from_str(&s4).ok()?;
    let o_b64 = json.get("o")?.as_str()?;
    let resolved = b64_decode(o_b64)?;
    let resolved = unescape_html_url(&resolved);
    resolved.starts_with("http").then_some(resolved)
}

#[derive(Clone)]
struct CachedDomains {
    fetched_at: Instant,
    map: HashMap<String, String>,
}

static DOMAINS_CACHE: OnceLock<Arc<RwLock<Option<CachedDomains>>>> = OnceLock::new();

fn domains_cache() -> &'static Arc<RwLock<Option<CachedDomains>>> {
    DOMAINS_CACHE.get_or_init(|| Arc::new(RwLock::new(None)))
}

#[derive(Debug, Clone)]
pub struct NativeMediaQuery {
    pub media_type: String,
    pub title: String,
    pub year: Option<String>,
    pub tmdb_id: Option<u64>,
    pub imdb_id: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

fn default_domains() -> HashMap<String, String> {
    HashMap::from([
        ("4khdhub".to_owned(), "https://4khdhub.lol".to_owned()),
        ("HDHUB4u".to_owned(), "https://new18.hdhub4u.cl".to_owned()),
        (
            "moviesdrive".to_owned(),
            "https://new6.moviesdrive.cyou".to_owned(),
        ),
    ])
}

async fn resolve_domains(client: &Client) -> HashMap<String, String> {
    {
        let guard = domains_cache().read().await;
        if let Some(ref cached) = *guard
            && cached.fetched_at.elapsed() < DOMAINS_CACHE_TTL
        {
            return cached.map.clone();
        }
    }

    let mut map = default_domains();
    if let Ok(resp) = client
        .get(DOMAINS_JSON_URL)
        .header(reqwest::header::USER_AGENT, DEFAULT_UA)
        .timeout(Duration::from_secs(4))
        .send()
        .await
        && resp.status().is_success()
        && let Ok(parsed) = resp.json::<HashMap<String, Value>>().await
    {
        for (k, v) in parsed {
            if let Some(s) = v.as_str().map(str::trim).filter(|s| s.starts_with("http")) {
                map.insert(k, s.trim_end_matches('/').to_owned());
            }
        }
    }

    let mut guard = domains_cache().write().await;
    *guard = Some(CachedDomains {
        fetched_at: Instant::now(),
        map: map.clone(),
    });
    map
}

fn domain_for_slug(domains: &HashMap<String, String>, slug: &str) -> String {
    match slug {
        "4khdhub" => domains
            .get("4khdhub")
            .cloned()
            .unwrap_or_else(|| "https://4khdhub.lol".to_owned()),
        "hdhub4u" => domains
            .get("HDHUB4u")
            .or_else(|| domains.get("hdhub4u"))
            .cloned()
            .unwrap_or_else(|| "https://new18.hdhub4u.cl".to_owned()),
        "moviesdrive" => domains
            .get("moviesdrive")
            .cloned()
            .unwrap_or_else(|| "https://new6.moviesdrive.cyou".to_owned()),
        _ => String::new(),
    }
}

async fn fetch_text(client: &Client, url: &str, referer: Option<&str>) -> Option<String> {
    let mut req = client
        .get(url)
        .header(reqwest::header::USER_AGENT, DEFAULT_UA)
        .header(
            reqwest::header::ACCEPT,
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        )
        .timeout(Duration::from_secs(5));
    if let Some(r) = referer {
        req = req.header(reqwest::header::REFERER, r);
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.text().await.ok()
}

async fn fetch_json(client: &Client, url: &str, referer: Option<&str>) -> Option<Value> {
    let mut req = client
        .get(url)
        .header(reqwest::header::USER_AGENT, DEFAULT_UA)
        .header(reqwest::header::ACCEPT, "application/json,text/plain,*/*")
        .timeout(Duration::from_secs(5));
    if let Some(r) = referer {
        req = req.header(reqwest::header::REFERER, r);
        if let Ok(parsed) = Url::parse(r)
            && let Some(host) = parsed.host_str()
        {
            let origin = format!("{}://{host}", parsed.scheme());
            req = req.header(reqwest::header::ORIGIN, origin);
        }
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<Value>().await.ok()
}

fn clean_title_for_search(title: &str) -> String {
    title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_rejected_post_url(url: &str) -> bool {
    let low = url.to_ascii_lowercase();
    low.contains("?s=")
        || low.contains("/search/")
        || low.contains("/search.html")
        || low.contains("/search.php")
        || low.contains("/feed")
        || low.contains("/rss")
        || low.contains("/category/")
        || low.contains("/tag/")
        || low.contains("/page/")
        || low.contains("wp-")
}

fn extract_four_digit_years(text: &str) -> Vec<u32> {
    let mut years = Vec::new();
    for tok in text.split(|c: char| !c.is_ascii_digit()) {
        if tok.len() == 4
            && let Ok(y) = tok.parse::<u32>()
            && (1920..=2099).contains(&y)
        {
            years.push(y);
        }
    }
    years
}

fn is_season_boundary_before(bytes: &[u8], idx: usize) -> bool {
    idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric()
}

fn read_u32_digits(bytes: &[u8], start: usize, max_len: usize) -> Option<(u32, usize)> {
    let mut j = start;
    let mut val: u32 = 0;
    while j < bytes.len() && bytes[j].is_ascii_digit() && j - start < max_len {
        val = val * 10 + u32::from(bytes[j] - b'0');
        j += 1;
    }
    if j > start && (j >= bytes.len() || !bytes[j].is_ascii_digit()) {
        Some((val, j))
    } else {
        None
    }
}

fn skip_sep_bytes(bytes: &[u8], mut idx: usize) -> usize {
    while idx < bytes.len() && matches!(bytes[idx], b' ' | b'-' | b'_' | b'.' | b':' | b'/') {
        idx += 1;
    }
    idx
}

/// Extracts explicit season numbers mentioned in `text`.
/// Returns `(seasons, is_wildcard)` where `is_wildcard` is true for "complete series" / "all seasons".
fn extract_explicit_seasons(text: &str) -> (Vec<u32>, bool) {
    let low = text.to_ascii_lowercase();
    let is_wildcard = low.contains("complete series")
        || low.contains("all seasons")
        || low.contains("complete collection");
    let bytes = low.as_bytes();
    let mut seasons = Vec::new();
    let mut push_season = |s: u32| {
        if (1..=40).contains(&s) && !seasons.contains(&s) {
            seasons.push(s);
        }
    };

    let mut i = 0;
    while i < bytes.len() {
        if !is_season_boundary_before(bytes, i) {
            i += 1;
            continue;
        }
        // "season 1-8", "season 1 to 8", "season 3"
        if bytes[i..].starts_with(b"season") {
            let after_kw = i + 6;
            if after_kw < bytes.len() && matches!(bytes[after_kw], b' ' | b'-' | b'_' | b'.' | b':' | b'/') {
                let num_start = skip_sep_bytes(bytes, after_kw);
                if let Some((s1, mut pos)) = read_u32_digits(bytes, num_start, 2) {
                    let after_s1 = pos;
                    pos = skip_sep_bytes(bytes, pos);
                    let range_end = if pos < bytes.len() && bytes[after_s1..pos].contains(&b'-') {
                        read_u32_digits(bytes, pos, 2)
                    } else if bytes[pos..].starts_with(b"to") {
                        let to_num = skip_sep_bytes(bytes, pos + 2);
                        read_u32_digits(bytes, to_num, 2)
                    } else {
                        None
                    };
                    if let Some((s2, end_pos)) = range_end
                        && s2 >= s1
                        && s2 <= 40
                    {
                        for s in s1..=s2 {
                            push_season(s);
                        }
                        i = end_pos;
                        continue;
                    }
                    push_season(s1);
                    i = after_s1;
                    continue;
                }
            }
        }
        // "s01-s08", "s01-08", "s03", "s3", "s03e04"
        if bytes[i] == b's'
            && let Some((s1, pos_after_s1)) = read_u32_digits(bytes, i + 1, 2)
        {
            let next_ok = pos_after_s1 >= bytes.len()
                || !bytes[pos_after_s1].is_ascii_alphanumeric()
                || bytes[pos_after_s1] == b'e';
            if next_ok && (1..=40).contains(&s1) {
                // Check for range like "s01-s08" or "s01-08" (not "s01-e02")
                if pos_after_s1 < bytes.len() && bytes[pos_after_s1] == b'-' {
                    let mut p = skip_sep_bytes(bytes, pos_after_s1);
                    if p < bytes.len() && bytes[p] == b's' {
                        p += 1;
                    }
                    if let Some((s2, end_pos)) = read_u32_digits(bytes, p, 2)
                        && (s1..=40).contains(&s2)
                        && (end_pos >= bytes.len() || !bytes[end_pos].is_ascii_alphanumeric())
                    {
                        for s in s1..=s2 {
                            push_season(s);
                        }
                        i = end_pos;
                        continue;
                    }
                }
                push_season(s1);
                i = pos_after_s1;
                continue;
            }
        }
        i += 1;
    }

    (seasons, is_wildcard)
}

fn score_title_words(cand_words: &[String], target: &str) -> Option<i64> {
    let t_words: Vec<String> = clean_title_for_search(target)
        .to_ascii_lowercase()
        .split_whitespace()
        .filter(|w| w.len() >= 2)
        .map(str::to_owned)
        .collect();
    if t_words.is_empty() {
        return None;
    }
    let hits = t_words.iter().filter(|w| cand_words.contains(w)).count();
    if hits == 0 || hits * 2 < t_words.len() {
        return None;
    }
    let mut s = ((hits as i64) * 200) / (t_words.len() as i64);
    if hits == t_words.len() {
        s += 80;
    }
    Some(s)
}

fn score_post_match(
    candidate_text: &str,
    candidate_url: &str,
    candidate_imdb_id: Option<&str>,
    query: &NativeMediaQuery,
) -> Option<i64> {
    if is_rejected_post_url(candidate_url) {
        return None;
    }

    let imdb_matched = candidate_imdb_id.is_some_and(|id| {
        !id.trim().is_empty()
            && !query.imdb_id.trim().is_empty()
            && id.trim().eq_ignore_ascii_case(query.imdb_id.trim())
    });

    let combined = format!("{candidate_text} {candidate_url}");
    let combined_low = combined.to_ascii_lowercase();
    let c_words: Vec<String> = clean_title_for_search(&combined)
        .to_ascii_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();

    let mut score: i64 = 0;
    if imdb_matched {
        score += 1_000;
    } else {
        let mut best_title = score_title_words(&c_words, &query.title);
        if let Some((primary, _)) = query.title.split_once(':') {
            let primary_trimmed = primary.trim();
            if primary_trimmed.split_whitespace().count() >= 2 {
                let p_score = score_title_words(&c_words, primary_trimmed);
                if p_score > best_title {
                    best_title = p_score;
                }
            }
        }
        score += best_title?;
    }

    let is_tv = query.media_type.eq_ignore_ascii_case("tv")
        || query.media_type.eq_ignore_ascii_case("series");
    let (explicit_seasons, is_season_wildcard) = extract_explicit_seasons(&combined_low);
    let has_tv_marker = is_season_wildcard
        || !explicit_seasons.is_empty()
        || combined_low.contains("season")
        || combined_low.contains("episode")
        || combined_low.contains("series")
        || extract_episode_marker(&combined_low).is_some();
    let has_movie_marker = combined_low.contains("the movie")
        || combined_low.contains("-movie-")
        || combined_low.contains(" movie ")
        || combined_low.contains("(movie)")
        || combined_low.contains("[movie]")
        || combined_low.contains(" film ");

    if is_tv {
        // Never allow movie posts (e.g. Demon Slayer Infinity Castle / Mugen Train) for a TV series.
        if !has_tv_marker || (has_movie_marker && !is_season_wildcard) {
            return None;
        }
        score += 90;
        if let Some(req_s) = query.season {
            if !is_season_wildcard && !explicit_seasons.is_empty() {
                if explicit_seasons.contains(&req_s) {
                    score += 120;
                } else {
                    return None;
                }
            } else if is_season_wildcard {
                score += 60;
            }
        }
    } else if has_tv_marker && !imdb_matched {
        return None;
    }

    if let Some(target_year) = query
        .year
        .as_deref()
        .and_then(|y| y.trim().get(..4))
        .and_then(|y| y.parse::<u32>().ok())
    {
        let cand_years = extract_four_digit_years(&combined);
        if !cand_years.is_empty() {
            if cand_years.contains(&target_year) {
                score += 150;
            } else if !imdb_matched {
                if is_tv {
                    score -= 40;
                } else {
                    // Reject clearly wrong release years for movies.
                    return None;
                }
            }
        }
    }

    if !imdb_matched && score < 50 {
        return None;
    }
    Some(score)
}

#[cfg(test)]
fn title_matches(candidate: &str, target: &str) -> bool {
    let q = NativeMediaQuery {
        media_type: "movie".to_owned(),
        title: target.to_owned(),
        year: None,
        tmdb_id: None,
        imdb_id: String::new(),
        season: None,
        episode: None,
    };
    score_post_match(candidate, candidate, None, &q).is_some()
}

fn resolve_relative_url(base_url: &str, raw: &str) -> Option<String> {
    let link = unescape_html_url(raw);
    if link.starts_with("https://") || link.starts_with("http://") {
        return Some(link);
    }
    if link.starts_with("//") {
        return Some(format!("https:{link}"));
    }
    if link.starts_with('/') {
        let base = base_url.trim_end_matches('/');
        return Some(format!("{base}{link}"));
    }
    None
}

fn detect_interstitial_or_spa(html: &str) -> Option<&'static str> {
    if html.contains("gdprAppliesGlobally")
        || (html.contains("<title></title>")
            && html.len() < 40_000
            && !html.contains("/movie_")
            && !html.contains("/tv_"))
    {
        return Some("JS interstitial / consent wall");
    }
    if html.contains("/_next/static/chunks/")
        && !html.contains(".m3u8")
        && !html.contains("masterPlaylist")
    {
        return Some("Next.js SPA — no playlist");
    }
    None
}

fn infer_quality(text: &str) -> String {
    let low = text.to_ascii_lowercase();
    if low.contains("2160p") || low.contains("4k") || low.contains("uhd") {
        "4K".to_owned()
    } else if low.contains("1440p") || low.contains("2k") {
        "2K".to_owned()
    } else if low.contains("1080p") || low.contains("fhd") {
        "1080p".to_owned()
    } else if low.contains("720p") {
        "720p".to_owned()
    } else if low.contains("480p") {
        "480p".to_owned()
    } else {
        "1080p".to_owned()
    }
}

fn infer_codec(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    if low.contains("x265") || low.contains("hevc") || low.contains("h.265") {
        Some("HEVC".to_owned())
    } else if low.contains("av1") {
        Some("AV1".to_owned())
    } else if low.contains("x264") || low.contains("h.264") || low.contains("avc") {
        Some("H.264".to_owned())
    } else {
        None
    }
}

fn infer_hdr(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    if low.contains("dolby vision") || low.contains("dovi") || low.contains(".dv.") {
        Some("DV".to_owned())
    } else if low.contains("hdr10+") {
        Some("HDR10+".to_owned())
    } else if low.contains("hdr") {
        Some("HDR".to_owned())
    } else {
        None
    }
}

fn host_reliability_bonus(url: &str) -> i64 {
    let low = url.to_ascii_lowercase();
    if let Ok(parsed) = Url::parse(&low)
        && let Some(host) = parsed.host_str()
        && (host.ends_with(".workers.dev") || host == "workers.dev" || host.contains("hubcloud."))
    {
        return -250;
    }
    if low.contains("r2.cloudflarestorage.com")
        || low.contains("pixeldrain.dev")
        || low.contains("pixeldrain.com")
        || low.contains("video-downloads.googleusercontent.com")
        || low.contains("fsl")
    {
        45
    } else if low.contains(".m3u8") || low.contains(".mpd") {
        15
    } else {
        0
    }
}

fn extract_filename_from_url(url: &str) -> Option<String> {
    let decoded = decoded_media_label_text(url);
    if let Some(pos) = decoded.to_ascii_lowercase().find("filename=") {
        let after = &decoded[pos + 9..];
        let trimmed = after.trim_start_matches(['"', '\'']);
        let end = trimmed
            .find(['"', '\'', '&', '#'])
            .unwrap_or(trimmed.len());
        let name = trimmed[..end].trim();
        if !name.is_empty() && name.len() >= 6 {
            return Some(name.to_owned());
        }
    }
    let path = decoded.split(['?', '#']).next().unwrap_or(&decoded);
    let last = path.rsplit('/').next().unwrap_or("").trim();
    let low = last.to_ascii_lowercase();
    if (low.contains(".mkv") || low.contains(".mp4") || low.contains(".m3u8")) && last.len() >= 6 {
        return Some(last.to_owned());
    }
    None
}

fn infer_audio(text: &str) -> Option<String> {
    let low = text.to_ascii_lowercase();
    if low.contains("atmos") {
        Some("Atmos".to_owned())
    } else if low.contains("truehd") {
        Some("TrueHD".to_owned())
    } else if low.contains("ddp7.1") || low.contains("ddp 7.1") || low.contains("ddpa7.1") {
        Some("DDP 7.1".to_owned())
    } else if low.contains("ddp5.1") || low.contains("ddp 5.1") || low.contains("ddpa5.1") || low.contains("eac3") {
        Some("DDP 5.1".to_owned())
    } else if low.contains("dd5.1") || low.contains("dd 5.1") || low.contains("ac3") {
        Some("DD 5.1".to_owned())
    } else if low.contains("aac") {
        Some("AAC".to_owned())
    } else {
        None
    }
}

fn infer_languages(text: &str) -> (Vec<String>, bool) {
    let low = text.to_ascii_lowercase();
    let mut langs = Vec::new();
    let checks: &[(&str, &[&str])] = &[
        ("English", &["english", ".eng.", "-eng-", " eng "]),
        ("Hindi", &["hindi", ".hin.", "-hin-", " hin "]),
        ("Japanese", &["japanese", ".jpn.", "-jpn-", " jpn "]),
        ("Korean", &["korean", ".kor.", "-kor-", " kor "]),
        ("Tamil", &["tamil", ".tam.", "-tam-", " tam "]),
        ("Telugu", &["telugu", ".tel.", "-tel-", " tel "]),
        ("Malayalam", &["malayalam", ".mal.", "-mal-"]),
        ("Spanish", &["spanish", ".spa.", "-spa-"]),
        ("French", &["french", ".fre.", "-fre-"]),
        ("German", &["german", ".ger.", "-ger-"]),
        ("Chinese", &["chinese", ".chi.", "-chi-"]),
        ("Indonesian", &["indonesian", ".ind.", "-ind-"]),
    ];
    for (name, pats) in checks {
        if pats.iter().any(|p| low.contains(p)) && !langs.iter().any(|l: &String| l == *name) {
            langs.push((*name).to_owned());
        }
    }
    let multi = low.contains("multi")
        || low.contains("dual audio")
        || low.contains("dual-audio")
        || low.contains("dual.")
        || langs.len() >= 2;
    (langs, multi)
}

fn make_native_source(
    ctx: &RouteExecCtx<'_>,
    idx: usize,
    url: String,
    label: &str,
    referer: Option<&str>,
) -> StreamSource {
    let normalized = normalize_media_url(&url);
    let extracted_name = extract_filename_from_url(&normalized);
    let meta_text = extracted_name.as_deref().unwrap_or(label);
    let quality = infer_quality(meta_text);
    let codec = infer_codec(meta_text);
    let hdr = infer_hdr(meta_text);
    let audio = infer_audio(meta_text);
    let (dub_langs, is_multi_audio) = infer_languages(meta_text);
    let display_title = match &extracted_name {
        Some(name) => name.clone(),
        None => format!("{} · {label}", ctx.provider),
    };
    let mut headers = vec![("User-Agent".to_owned(), DEFAULT_UA.to_owned())];
    if let Some(r) = referer {
        headers.push(("Referer".to_owned(), r.to_owned()));
    }
    let quality_bonus: i64 = match quality.as_str() {
        "4K" => 120,
        "2K" => 95,
        "1080p" => 85,
        "720p" => 55,
        _ => 20,
    };
    let host_pts = host_reliability_bonus(&normalized);
    StreamSource {
        id: format!("native:{}:{idx}", ctx.provider),
        info_hash: String::new(),
        file_idx: None,
        title: display_title,
        provider: ctx.provider.to_owned(),
        quality,
        hdr,
        codec,
        audio,
        size_label: Some("CDN".to_owned()),
        size_bytes: None,
        seeders: 0,
        filename: extracted_name.or_else(|| Some(label.to_owned())),
        score: 720 + quality_bonus + host_pts,
        is_browser_friendly: true,
        trackers: Vec::new(),
        direct_url: Some(normalized),
        is_debrid_cached: false,
        debrid_provider: None,
        dub_langs,
        is_multi_audio,
        release_group: Some(ctx.provider.to_owned()),
        http_headers: headers,
        is_http_cdn: true,
        http_backend_name: Some(ctx.backend_name.to_owned()),
        http_backend_priority: Some(ctx.priority),
    }
}

fn extract_all_hrefs(html: &str, base_url: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("href=") {
        let after = &rest[pos + 5..];
        let quote = after.chars().next();
        if let Some(q @ ('"' | '\'')) = quote {
            let inner = &after[1..];
            if let Some(end) = inner.find(q) {
                let raw = inner[..end].trim();
                let resolved = if let Some(base) = base_url {
                    resolve_relative_url(base, raw)
                } else if raw.starts_with("http") {
                    Some(unescape_html_url(raw))
                } else {
                    None
                };
                if let Some(url) = resolved {
                    out.push(url);
                }
                rest = &inner[end + 1..];
                continue;
            }
        }
        rest = after;
    }
    out
}

fn extract_hrefs_matching(html: &str, needle: &str) -> Vec<String> {
    extract_all_hrefs(html, None)
        .into_iter()
        .filter(|u| u.to_ascii_lowercase().contains(&needle.to_ascii_lowercase()))
        .collect()
}

fn extract_quoted_url_candidates(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = html.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let start = i + 1;
            if let Some(rel_end) = html[start..].find(b as char) {
                let end = start + rel_end;
                let inner = html[start..end].trim();
                if inner.len() <= 2048
                    && (inner.starts_with("https://") || inner.starts_with("http://"))
                    && !inner.contains('<')
                    && !inner.contains('>')
                    && !inner.contains('\n')
                    && !inner.contains('\r')
                {
                    out.push(inner.to_owned());
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn looks_like_media_url(url_low: &str) -> bool {
    // Reject obvious player wrappers, Telegram redirects, and social/docs links.
    if url_low.contains("play4u.pages.dev")
        || url_low.contains("/tg/go")
        || url_low.contains("t.me/")
        || url_low.contains("telegram")
        || url_low.contains("google.com/search")
        || url_low.contains("fonts.")
        || url_low.contains(".css")
        || url_low.contains(".js")
        || url_low.contains(".jpg")
        || url_low.contains(".jpeg")
        || url_low.contains(".png")
        || url_low.contains(".webp")
        || url_low.contains(".svg")
    {
        return false;
    }
    let path = url_low.split(['?', '#']).next().unwrap_or(url_low);
    for ext in [".m3u8", ".mp4", ".mkv"] {
        if path.contains(ext) {
            return true;
        }
    }
    // Cloudflare R2 and direct S3/GCS presigned URLs put `.mkv`/`.mp4` in query `filename=`.
    if (url_low.contains("r2.cloudflarestorage.com")
        || url_low.contains("video-downloads.googleusercontent.com")
        || url_low.contains("response-content-disposition=")
        || url_low.contains("filename="))
        && (url_low.contains(".mkv") || url_low.contains(".mp4") || url_low.contains(".m3u8"))
    {
        return true;
    }
    false
}

fn decoded_media_label_text(url: &str) -> String {
    urlencoding::decode(url)
        .map(|s| s.into_owned())
        .unwrap_or_else(|_| url.to_owned())
}

fn extract_episode_marker(text: &str) -> Option<(u32, u32)> {
    let low = text.to_ascii_lowercase();
    let bytes = low.as_bytes();
    let mut i = 0;
    while i + 3 < bytes.len() {
        // S03E04, S3E4, S03.E04, S03_E04, S03-E04, S03 E04
        if bytes[i] == b's'
            && is_season_boundary_before(bytes, i)
            && let Some((s, mut pos)) = read_u32_digits(bytes, i + 1, 2)
        {
            pos = skip_sep_bytes(bytes, pos);
            if pos < bytes.len()
                && bytes[pos] == b'e'
                && let Some((e, end_pos)) = read_u32_digits(bytes, pos + 1, 3)
                && s > 0
                && e > 0
                && (end_pos >= bytes.len() || !bytes[end_pos].is_ascii_alphanumeric())
            {
                return Some((s, e));
            }
        }
        // 3x04, 03x04 (exclude resolutions like 1920x1080)
        if bytes[i].is_ascii_digit()
            && is_season_boundary_before(bytes, i)
            && let Some((s, pos)) = read_u32_digits(bytes, i, 2)
            && pos < bytes.len()
            && bytes[pos] == b'x'
            && let Some((e, end_pos)) = read_u32_digits(bytes, pos + 1, 3)
            && (1..=40).contains(&s)
            && (1..=999).contains(&e)
            && (end_pos >= bytes.len() || !bytes[end_pos].is_ascii_alphanumeric())
        {
            return Some((s, e));
        }
        // "season 3 episode 4", "season 3 ep 4", "season 3 - ep 4"
        if bytes[i..].starts_with(b"season")
            && is_season_boundary_before(bytes, i)
            && i + 6 < bytes.len()
            && matches!(bytes[i + 6], b' ' | b'-' | b'_' | b'.' | b':')
        {
            let s_start = skip_sep_bytes(bytes, i + 6);
            if let Some((s, pos)) = read_u32_digits(bytes, s_start, 2) {
                let ep_pos = skip_sep_bytes(bytes, pos);
                let ep_kw_len = if bytes[ep_pos..].starts_with(b"episode") {
                    Some(7)
                } else if bytes[ep_pos..].starts_with(b"ep") {
                    Some(2)
                } else {
                    None
                };
                if let Some(kw_len) = ep_kw_len {
                    let e_start = skip_sep_bytes(bytes, ep_pos + kw_len);
                    if let Some((e, _)) = read_u32_digits(bytes, e_start, 3)
                        && (1..=40).contains(&s)
                        && (1..=999).contains(&e)
                    {
                        return Some((s, e));
                    }
                }
            }
        }
        i += 1;
    }
    None
}

fn extract_episode_only_marker(text: &str) -> Option<u32> {
    let low = text.to_ascii_lowercase();
    let bytes = low.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if !is_season_boundary_before(bytes, i) {
            i += 1;
            continue;
        }
        let kw_len = if bytes[i..].starts_with(b"episode") {
            Some(7)
        } else if bytes[i..].starts_with(b"ep") {
            let next = bytes.get(i + 2).copied().unwrap_or(0);
            if next.is_ascii_digit() || matches!(next, b' ' | b'-' | b'_' | b'.' | b':') {
                Some(2)
            } else {
                None
            }
        } else if bytes[i] == b'e' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
            Some(1)
        } else {
            None
        };
        if let Some(len) = kw_len {
            let num_start = skip_sep_bytes(bytes, i + len);
            if let Some((e, end_pos)) = read_u32_digits(bytes, num_start, 3)
                && (1..=999).contains(&e)
                && (end_pos >= bytes.len() || !bytes[end_pos].is_ascii_alphanumeric())
            {
                return Some(e);
            }
        }
        i += 1;
    }
    None
}

fn matches_requested_episode_strict(
    filename_or_url: &str,
    context: &str,
    query: &NativeMediaQuery,
) -> bool {
    let is_tv = query.media_type.eq_ignore_ascii_case("tv")
        || query.media_type.eq_ignore_ascii_case("series");
    if !is_tv {
        return true;
    }
    let (Some(req_s), Some(req_e)) = (query.season, query.episode) else {
        return true;
    };
    if let Some((found_s, found_e)) = extract_episode_marker(filename_or_url) {
        return found_s == req_s && found_e == req_e;
    }
    if let Some((found_s, found_e)) = extract_episode_marker(context) {
        return found_s == req_s && found_e == req_e;
    }
    let (fn_seasons, fn_wild) = extract_explicit_seasons(filename_or_url);
    if !fn_wild && !fn_seasons.is_empty() && !fn_seasons.contains(&req_s) {
        return false;
    }
    let (ctx_seasons, ctx_wild) = extract_explicit_seasons(context);
    if !ctx_wild && !ctx_seasons.is_empty() && !ctx_seasons.contains(&req_s) {
        return false;
    }
    if let Some(found_e) = extract_episode_only_marker(filename_or_url) {
        return found_e == req_e;
    }
    if let Some(found_e) = extract_episode_only_marker(context) {
        return found_e == req_e;
    }
    false
}

/// Anchor-level filter: tolerates generic season-level redirector links (no episode marker)
/// while rejecting links whose context explicitly names a different season or episode.
fn anchor_allows_episode(anchor_ctx: &str, query: &NativeMediaQuery) -> bool {
    let is_tv = query.media_type.eq_ignore_ascii_case("tv")
        || query.media_type.eq_ignore_ascii_case("series");
    if !is_tv {
        return true;
    }
    let (Some(req_s), Some(req_e)) = (query.season, query.episode) else {
        return true;
    };
    if let Some((found_s, found_e)) = extract_episode_marker(anchor_ctx) {
        return found_s == req_s && found_e == req_e;
    }
    let (seasons, is_wild) = extract_explicit_seasons(anchor_ctx);
    if !is_wild && !seasons.is_empty() && !seasons.contains(&req_s) {
        return false;
    }
    if let Some(found_e) = extract_episode_only_marker(anchor_ctx) {
        return found_e == req_e;
    }
    true
}

#[cfg(test)]
fn matches_requested_episode(text: &str, query: &NativeMediaQuery) -> bool {
    matches_requested_episode_strict(text, "", query)
}

fn extract_hrefs_with_context(html: &str, base_url: Option<&str>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = html;
    let mut offset = 0usize;
    while let Some(pos) = rest.find("href=") {
        let abs_pos = offset + pos;
        let ctx_start = abs_pos.saturating_sub(240);
        let ctx_start = html.floor_char_boundary(ctx_start);
        let after = &rest[pos + 5..];
        let quote = after.chars().next();
        if let Some(q @ ('"' | '\'')) = quote {
            let inner = &after[1..];
            if let Some(end) = inner.find(q) {
                let raw = inner[..end].trim();
                let ctx_end = (abs_pos + 5 + 1 + end + 1 + 120).min(html.len());
                let ctx_end = html.ceil_char_boundary(ctx_end);
                let resolved = if let Some(base) = base_url {
                    resolve_relative_url(base, raw)
                } else if raw.starts_with("http") {
                    Some(unescape_html_url(raw))
                } else {
                    None
                };
                if let Some(url) = resolved {
                    out.push((url, html[ctx_start..ctx_end].to_owned()));
                }
                let advance = pos + 5 + 1 + end + 1;
                offset += advance;
                rest = &rest[advance..];
                continue;
            }
        }
        offset += pos + 5;
        rest = after;
    }
    out
}

fn link_quality_priority(ctx: &str) -> i32 {
    let low = ctx.to_ascii_lowercase();
    if low.contains("2160p") || low.contains("4k") || low.contains("uhd") {
        0
    } else if low.contains("1080p") || low.contains("fhd") {
        1
    } else if low.contains("720p") {
        2
    } else if low.contains("480p") {
        4
    } else {
        3
    }
}

fn extract_direct_media_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for cand in extract_quoted_url_candidates(html) {
        let normalized = normalize_media_url(&cand);
        let low = normalized.to_ascii_lowercase();
        if looks_like_media_url(&low) && seen.insert(normalized.clone()) {
            out.push(normalized);
        }
    }

    // Fallback for bare unquoted URLs (only if not already captured).
    for ext in [".m3u8", ".mp4", ".mkv"] {
        let mut rest = html;
        while let Some(pos) = rest.find("http") {
            let sub = &rest[pos..];
            let end = sub
                .find(['"', '\'', '<', '>', ' ', '\n', '\r'])
                .unwrap_or(sub.len());
            let cand = normalize_media_url(&sub[..end]);
            let low = cand.to_ascii_lowercase();
            if (low.starts_with("https://") || low.starts_with("http://"))
                && low.contains(ext)
                && looks_like_media_url(&low)
                && seen.insert(cand.clone())
            {
                out.push(cand);
            }
            rest = &sub[end.max(1)..];
        }
    }

    out
}

fn resolve_pixeldrain_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for link in extract_hrefs_matching(html, "pixeldrain") {
        if let Some((_, id_part)) = link.rsplit_once("/u/") {
            let id = id_part.split(['/', '?', '#']).next().unwrap_or("").trim();
            if !id.is_empty() && seen.insert(id.to_owned()) {
                out.push(format!("https://pixeldrain.dev/api/file/{id}?download"));
            }
        }
    }
    out
}

fn is_hubdrive_only_url(url: &str) -> bool {
    url.to_ascii_lowercase().contains("hubdrive.")
}

fn push_unique_stream(
    out: &mut Vec<StreamSource>,
    seen: &mut HashSet<String>,
    ctx: &RouteExecCtx<'_>,
    url: String,
    label: &str,
    referer: Option<&str>,
) {
    let norm = normalize_media_url(&url);
    if seen.insert(norm.clone()) {
        let idx = out.len();
        out.push(make_native_source(ctx, idx, norm, label, referer));
    }
}

async fn resolve_hubcloud_links(client: &Client, hubcloud_url: &str) -> Vec<(String, String)> {
    let normalized = unescape_html_url(hubcloud_url).replace("hubcloud.ink", "hubcloud.dad");
    let Some(html) = fetch_text(client, &normalized, Some(&normalized)).await else {
        return Vec::new();
    };
    let mut direct_urls = extract_direct_media_urls(&html);
    direct_urls.extend(resolve_pixeldrain_urls(&html));

    let mut next_pages: Vec<String> = Vec::new();
    if let Some(pos) = html.find("var url")
        && let Some(q_offset) = html[pos..].find(['\'', '"'])
    {
        let quote = html.as_bytes()[pos + q_offset] as char;
        let after = &html[pos + q_offset + 1..];
        if let Some(end) = after.find(quote) {
            let inner_url = unescape_html_url(&after[..end]);
            if inner_url.starts_with("http") && !next_pages.contains(&inner_url) {
                next_pages.push(inner_url);
            }
        }
    }
    if next_pages.is_empty() {
        for href in extract_hrefs_matching(&html, "gamerxyt.") {
            if !next_pages.contains(&href) {
                next_pages.push(href);
            }
        }
    }

    let fetched = join_all(
        next_pages
            .iter()
            .take(2)
            .map(|u| fetch_text(client, u, Some(&normalized))),
    )
    .await;
    for inner_html in fetched.into_iter().flatten() {
        direct_urls.extend(extract_direct_media_urls(&inner_html));
        direct_urls.extend(resolve_pixeldrain_urls(&inner_html));
    }

    let mut seen = HashSet::new();
    direct_urls
        .into_iter()
        .filter(|u| seen.insert(u.clone()))
        .map(|u| (u, normalized.clone()))
        .collect()
}

async fn extract_streams_from_html_pages(
    client: &Client,
    ctx: &RouteExecCtx<'_>,
    base_url: &str,
    pages: &[(String, String)],
    query: &NativeMediaQuery,
) -> Vec<StreamSource> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut hubcloud_candidates: Vec<(i32, String, String, String)> = Vec::new();
    let mut redirector_candidates: Vec<(i32, String, String, String)> = Vec::new();
    let mut seen_hc = HashSet::new();
    let mut seen_redir = HashSet::new();

    for (page_url, html) in pages {
        for pd_url in resolve_pixeldrain_urls(html) {
            let decoded = decoded_media_label_text(&pd_url);
            if !matches_requested_episode_strict(&decoded, page_url, query) {
                continue;
            }
            push_unique_stream(
                &mut out,
                &mut seen,
                ctx,
                pd_url,
                &format!("{} · 1080p", query.title),
                Some(page_url),
            );
        }
        for media_url in extract_direct_media_urls(html) {
            let decoded = decoded_media_label_text(&media_url);
            if !matches_requested_episode_strict(&decoded, page_url, query) {
                continue;
            }
            let label = format!("{} · {}", query.title, infer_quality(&decoded));
            push_unique_stream(&mut out, &mut seen, ctx, media_url, &label, Some(page_url));
        }
        for (href, anchor_ctx) in extract_hrefs_with_context(html, Some(base_url)) {
            if !anchor_allows_episode(&anchor_ctx, query) {
                continue;
            }
            let low = href.to_ascii_lowercase();
            let q_prio = link_quality_priority(&anchor_ctx);
            if low.contains("hubcloud") && seen_hc.insert(href.clone()) {
                hubcloud_candidates.push((q_prio, href, anchor_ctx, page_url.clone()));
            } else if !href.starts_with(base_url)
                && !is_hubdrive_only_url(&href)
                && (href.contains("?id=")
                    || low.contains("greenmotors")
                    || low.contains("gadgetsweb")
                    || low.contains("techyboy"))
                && seen_redir.insert(href.clone())
            {
                redirector_candidates.push((q_prio, href, anchor_ctx, page_url.clone()));
            }
        }
    }

    hubcloud_candidates.sort_by_key(|(p, _, _, _)| *p);
    redirector_candidates.sort_by_key(|(p, _, _, _)| *p);

    let mut hubcloud_links: Vec<(String, String, String)> = hubcloud_candidates
        .into_iter()
        .map(|(_, u, anchor_ctx, page_url)| (u, anchor_ctx, page_url))
        .collect();

    if hubcloud_links.len() < MAX_HUBCLOUD_LINKS && !redirector_candidates.is_empty() {
        let resolved = join_all(
            redirector_candidates
                .iter()
                .take(MAX_REDIRECTORS)
                .map(|(_, r, anchor_ctx, page_url)| async move {
                    let link = resolve_o_redirector(client, r).await?;
                    Some((link, anchor_ctx.clone(), page_url.clone()))
                }),
        )
        .await;
        for (link, anchor_ctx, page_url) in resolved.into_iter().flatten() {
            if is_hubdrive_only_url(&link) {
                continue;
            }
            if link.to_ascii_lowercase().contains("hubcloud") {
                if seen_hc.insert(link.clone()) {
                    hubcloud_links.push((link, anchor_ctx, page_url));
                }
            } else if link.to_ascii_lowercase().contains("pixeldrain")
                && let Some((_, id_part)) = link.rsplit_once("/u/")
            {
                let id = id_part.split(['/', '?', '#']).next().unwrap_or("").trim();
                if !id.is_empty() {
                    let pd = format!("https://pixeldrain.dev/api/file/{id}?download");
                    let decoded = decoded_media_label_text(&pd);
                    let combined_ctx = format!("{anchor_ctx} {page_url}");
                    if !matches_requested_episode_strict(&decoded, &combined_ctx, query) {
                        continue;
                    }
                    push_unique_stream(
                        &mut out,
                        &mut seen,
                        ctx,
                        pd,
                        &format!("{} · 1080p", query.title),
                        Some(&page_url),
                    );
                }
            }
        }
    }

    let hc_results = join_all(
        hubcloud_links
            .iter()
            .take(MAX_HUBCLOUD_LINKS)
            .map(|(hc, anchor_ctx, page_url)| async move {
                let pairs = resolve_hubcloud_links(client, hc).await;
                (pairs, anchor_ctx.clone(), page_url.clone())
            }),
    )
    .await;
    for (pairs, anchor_ctx, page_url) in hc_results {
        let combined_ctx = format!("{anchor_ctx} {page_url}");
        for (media_url, referer) in pairs {
            let decoded = decoded_media_label_text(&media_url);
            if !matches_requested_episode_strict(&decoded, &combined_ctx, query) {
                continue;
            }
            let label = format!("{} · {}", query.title, infer_quality(&decoded));
            push_unique_stream(&mut out, &mut seen, ctx, media_url, &label, Some(&referer));
        }
    }

    out
}

fn find_best_html_post(
    search_html: &str,
    base_url: &str,
    query: &NativeMediaQuery,
) -> Option<String> {
    let base_trimmed = base_url.trim_end_matches('/');
    let mut best: Option<(i64, String)> = None;
    for link in extract_all_hrefs(search_html, Some(base_url)) {
        if !link.starts_with(base_trimmed)
            || link == base_trimmed
            || link == format!("{base_trimmed}/")
        {
            continue;
        }
        if let Some(score) = score_post_match(&link, &link, None, query)
            && best.as_ref().is_none_or(|(b, _)| score > *b)
        {
            best = Some((score, link));
        }
    }
    best.map(|(_, url)| url)
}

fn parse_typesense_style_hits(
    json: &Value,
    base_url: &str,
    query: &NativeMediaQuery,
) -> Vec<String> {
    let Some(hits) = json.get("hits").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut scored: Vec<(i64, String)> = Vec::new();
    for hit in hits {
        let doc = hit.get("document").unwrap_or(hit);
        let title = doc
            .get("post_title")
            .or_else(|| doc.get("title"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let imdb_id = doc.get("imdb_id").and_then(Value::as_str);
        let raw_link = doc
            .get("permalink")
            .or_else(|| doc.get("url"))
            .or_else(|| doc.get("slug"))
            .and_then(Value::as_str)
            .unwrap_or("");
        if raw_link.is_empty() {
            continue;
        }
        let Some(url) = resolve_relative_url(base_url, raw_link) else {
            continue;
        };
        if let Some(score) = score_post_match(title, &url, imdb_id, query) {
            scored.push((score, url));
        }
    }
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored.into_iter().map(|(_, u)| u).collect()
}

fn parse_hdhub4u_typesense_hits(
    json: &Value,
    base_url: &str,
    query: &NativeMediaQuery,
) -> Vec<String> {
    parse_typesense_style_hits(json, base_url, query)
}

fn parse_moviesdrive_search_hits(
    json: &Value,
    base_url: &str,
    query: &NativeMediaQuery,
) -> Vec<String> {
    parse_typesense_style_hits(json, base_url, query)
}

async fn resolve_4khdhub(
    client: &Client,
    ctx: &RouteExecCtx<'_>,
    base_url: &str,
    query: &NativeMediaQuery,
) -> Vec<StreamSource> {
    let cleaned = clean_title_for_search(&query.title);
    let search_q = urlencoding::encode(&cleaned);
    let search_url = format!("{base_url}/?s={search_q}");
    let Some(search_html) = fetch_text(client, &search_url, Some(base_url)).await else {
        return Vec::new();
    };
    let Some(post_url) = find_best_html_post(&search_html, base_url, query) else {
        return Vec::new();
    };
    let Some(post_html) = fetch_text(client, &post_url, Some(base_url)).await else {
        return Vec::new();
    };
    extract_streams_from_html_pages(client, ctx, base_url, &[(post_url, post_html)], query).await
}

async fn resolve_hdhub4u(
    client: &Client,
    ctx: &RouteExecCtx<'_>,
    base_url: &str,
    typesense_url: &str,
    query: &NativeMediaQuery,
) -> Vec<StreamSource> {
    let cleaned = clean_title_for_search(&query.title);
    let search_q = urlencoding::encode(&cleaned);
    let api_url =
        format!("{typesense_url}?q={search_q}&query_by=post_title,category&per_page=8");
    let Some(json) = fetch_json(client, &api_url, Some(base_url)).await else {
        return Vec::new();
    };
    let hits = parse_hdhub4u_typesense_hits(&json, base_url, query);
    let Some(post_url) = hits.into_iter().next() else {
        return Vec::new();
    };
    let Some(post_html) = fetch_text(client, &post_url, Some(base_url)).await else {
        return Vec::new();
    };
    extract_streams_from_html_pages(client, ctx, base_url, &[(post_url, post_html)], query).await
}

async fn resolve_moviesdrive(
    client: &Client,
    ctx: &RouteExecCtx<'_>,
    base_url: &str,
    query: &NativeMediaQuery,
) -> Vec<StreamSource> {
    let cleaned = clean_title_for_search(&query.title);
    let search_q = urlencoding::encode(&cleaned);
    let api_url = format!("{base_url}/search.php?q={search_q}");
    let Some(json) = fetch_json(client, &api_url, Some(base_url)).await else {
        return Vec::new();
    };
    let hits = parse_moviesdrive_search_hits(&json, base_url, query);
    let Some(post_url) = hits.into_iter().next() else {
        return Vec::new();
    };
    let Some(post_html) = fetch_text(client, &post_url, Some(base_url)).await else {
        return Vec::new();
    };

    let mut archive_candidates: Vec<(i32, String)> = extract_hrefs_with_context(&post_html, Some(base_url))
        .into_iter()
        .filter(|(u, _)| {
            let low = u.to_ascii_lowercase();
            low.contains("mdrive.") && low.contains("/archive/")
        })
        .map(|(u, ctx)| (link_quality_priority(&ctx), u))
        .collect();
    archive_candidates.sort_by_key(|(p, _)| *p);
    let mut seen_arch = HashSet::new();
    let archive_links: Vec<String> = archive_candidates
        .into_iter()
        .map(|(_, u)| u)
        .filter(|u| seen_arch.insert(u.clone()))
        .take(MAX_INTERMEDIATE_PAGES)
        .collect();

    let mut pages = vec![(post_url.clone(), post_html)];
    if !archive_links.is_empty() {
        let fetched = join_all(
            archive_links
                .iter()
                .map(|u| fetch_text(client, u, Some(&post_url))),
        )
        .await;
        for (url, html_opt) in archive_links.into_iter().zip(fetched) {
            if let Some(html) = html_opt {
                pages.push((url, html));
            }
        }
    }
    extract_streams_from_html_pages(client, ctx, base_url, &pages, query).await
}

/// Probes a single built-in native CDN route against its real upstream endpoint.
pub async fn test_native_route(client: &Client, slug: &str) -> BackendProbeResult {
    let started = Instant::now();
    let Some(meta) = native_route_meta(slug) else {
        return BackendProbeResult {
            ok: false,
            name: slug.to_owned(),
            kind: "Native CDN".to_owned(),
            latency_ms: started.elapsed().as_millis() as u64,
            error: Some(format!("Unknown native route '{slug}'")),
        };
    };

    let domains = resolve_domains(client).await;
    let base_url = domain_for_slug(&domains, meta.slug);

    let probe_fut: Result<(), String> = match tokio::time::timeout(PROBE_TIMEOUT, async {
        match meta.slug {
            "4khdhub" => {
                let url = format!("{base_url}/?s=inception");
                let html = fetch_text(client, &url, Some(&base_url))
                    .await
                    .ok_or_else(|| format!("Failed to reach {base_url}"))?;
                if let Some(reason) = detect_interstitial_or_spa(&html) {
                    return Err(reason.to_owned());
                }
                Ok(())
            }
            "hdhub4u" => {
                let url = format!(
                    "{HDHUB4U_TYPESENSE_URL}?q=inception&query_by=post_title,category&per_page=1"
                );
                let json = fetch_json(client, &url, Some(&base_url))
                    .await
                    .ok_or_else(|| "Typesense search API unreachable".to_owned())?;
                if json.get("hits").and_then(Value::as_array).is_none() {
                    return Err("Typesense returned unexpected JSON".to_owned());
                }
                Ok(())
            }
            "moviesdrive" => {
                let url = format!("{base_url}/search.php?q=inception");
                let json = fetch_json(client, &url, Some(&base_url))
                    .await
                    .ok_or_else(|| format!("MoviesDrive search API unreachable ({base_url})"))?;
                if json.get("hits").and_then(Value::as_array).is_none() && !json.is_array() {
                    return Err("MoviesDrive returned unexpected JSON".to_owned());
                }
                Ok(())
            }
            _ => Err(format!("Unsupported native route '{}'", meta.slug)),
        }
    })
    .await
    {
        Ok(r) => r,
        Err(_) => Err(format!("Timed out after {}ms", PROBE_TIMEOUT.as_millis())),
    };

    let latency_ms = started.elapsed().as_millis() as u64;
    match probe_fut {
        Ok(()) => BackendProbeResult {
            ok: true,
            name: meta.name.to_owned(),
            kind: "Native CDN".to_owned(),
            latency_ms,
            error: None,
        },
        Err(msg) => BackendProbeResult {
            ok: false,
            name: meta.name.to_owned(),
            kind: "Native CDN".to_owned(),
            latency_ms,
            error: Some(msg),
        },
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_single_native_route(
    client: &Client,
    query: &NativeMediaQuery,
    priority: usize,
    slug: &str,
    backend_name: &str,
    base_url: &str,
    hdhub4u_typesense_url: &str,
    timeout: Duration,
) -> Vec<StreamSource> {
    let provider = native_route_meta(slug).map(|m| m.name).unwrap_or(backend_name);
    let ctx = RouteExecCtx {
        priority,
        backend_name,
        provider,
    };
    let fut = async {
        match slug {
            "4khdhub" => resolve_4khdhub(client, &ctx, base_url, query).await,
            "hdhub4u" => {
                resolve_hdhub4u(client, &ctx, base_url, hdhub4u_typesense_url, query).await
            }
            "moviesdrive" => resolve_moviesdrive(client, &ctx, base_url, query).await,
            _ => Vec::new(),
        }
    };
    let started = Instant::now();
    match tokio::time::timeout(timeout, fut).await {
        Ok(streams) => {
            info!(
                route = slug,
                title = %query.title,
                count = streams.len(),
                elapsed_ms = started.elapsed().as_millis() as u64,
                "Native CDN route finished"
            );
            streams
        }
        Err(_) => {
            info!(
                route = slug,
                title = %query.title,
                timeout_ms = timeout.as_millis() as u64,
                "Native CDN route timed out"
            );
            Vec::new()
        }
    }
}

/// Runs only the enabled native routes concurrently, each isolated behind its own `8s` timeout
/// so a slow/stalled route never discards fast results from sibling routes.
/// Each tuple in `enabled_routes` is `(ladder_priority, route_slug, backend_display_name)`.
pub async fn resolve_native_cdn_streams(
    client: &Client,
    query: &NativeMediaQuery,
    enabled_routes: &[(usize, String, String)],
) -> Vec<StreamSource> {
    if query.title.trim().is_empty() || enabled_routes.is_empty() {
        return Vec::new();
    }
    let domains = resolve_domains(client).await;
    let tasks = enabled_routes
        .iter()
        .map(|(priority, slug, backend_name)| {
            let base_url = domain_for_slug(&domains, slug);
            async move {
                if base_url.is_empty() {
                    return Vec::new();
                }
                run_single_native_route(
                    client,
                    query,
                    *priority,
                    slug,
                    backend_name,
                    &base_url,
                    HDHUB4U_TYPESENSE_URL,
                    PER_ROUTE_TIMEOUT,
                )
                .await
            }
        });
    let streams: Vec<StreamSource> = join_all(tasks).await.into_iter().flatten().collect();
    info!(
        title = %query.title,
        routes = enabled_routes.len(),
        count = streams.len(),
        "Native CDN extractors resolved streams"
    );
    streams
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Router, routing::get};

    #[test]
    fn title_matches_and_pixeldrain_extraction_work() {
        assert!(title_matches(
            "https://4khdhub.lol/the-matrix-1999-bluray-1080p/",
            "The Matrix"
        ));
        assert!(!title_matches(
            "https://4khdhub.lol/unrelated-comedy-2025/",
            "The Matrix"
        ));
        let html = r#"<a href="https://pixeldrain.com/u/abc123XYZ">Download</a>"#;
        assert_eq!(
            resolve_pixeldrain_urls(html),
            vec!["https://pixeldrain.dev/api/file/abc123XYZ?download".to_owned()]
        );
    }

    #[test]
    fn extract_direct_media_urls_preserves_spaces_and_unescapes_amp() {
        let html = r#"
            <a href="https://cdn.example.com/Inception (2010) 2160p HDR.mkv?token=1&amp;exp=2">DL</a>
            <script>var url = 'https://host.example.com/Show [4K].mp4?a=1&amp;b=2';</script>
        "#;
        let urls = extract_direct_media_urls(html);
        assert!(urls.contains(
            &"https://cdn.example.com/Inception%20(2010)%202160p%20HDR.mkv?token=1&exp=2".to_owned()
        ));
        assert!(urls.contains(
            &"https://host.example.com/Show%20%5B4K%5D.mp4?a=1&b=2".to_owned()
        ));
    }

    #[test]
    fn r2_presigned_urls_extract_and_wrappers_are_rejected() {
        let html = r#"
            <a href="https://89849b04be0098bb9cdf4caa3b1d92ee.r2.cloudflarestorage.com/hub/6e592f5ef6b7eb086360af42cb5bf1a5?X-Amz-Algorithm=AWS4-HMAC-SHA256&amp;response-content-disposition=attachment%3B%20filename%3D%22Tantara.2026.S01E01.2160p.WEB-DL.mkv%22">R2</a>
            <a href="https://play4u.pages.dev/?u=abc&amp;t=Tantara.mkv">Play4u</a>
            <a href="https://hubcloud.mov/tg/go?id=xyz.mkv">TG</a>
        "#;
        let urls = extract_direct_media_urls(html);
        assert_eq!(urls.len(), 1);
        assert!(urls[0].contains("r2.cloudflarestorage.com"));
        let decoded = decoded_media_label_text(&urls[0]);
        assert_eq!(infer_quality(&decoded), "4K");

        let tv_q = NativeMediaQuery {
            media_type: "tv".to_owned(),
            title: "Tantara".to_owned(),
            year: Some("2026".to_owned()),
            tmdb_id: Some(256726),
            imdb_id: "tt35685457".to_owned(),
            season: Some(1),
            episode: Some(1),
        };
        assert!(matches_requested_episode(&decoded, &tv_q));
        assert!(!matches_requested_episode("Tantara.2026.S01E02.1080p.mkv", &tv_q));
    }

    #[test]
    fn make_native_source_enriches_filename_codec_hdr_audio_and_langs() {
        let ctx = RouteExecCtx {
            priority: 4,
            backend_name: "4KHDHub",
            provider: "4KHDHub",
        };
        let url = "https://abc.r2.cloudflarestorage.com/hub/hash?response-content-disposition=attachment%3B%20filename%3D%22Spider-Man.Brand.New.Day.2026.2160p.DV.HDR.HEVC.Atmos.Hindi-English.Multi.mkv%22".to_owned();
        let src = make_native_source(&ctx, 0, url, "Spider-Man · 4K", None);
        assert!(is_native_cdn_source(&src));
        assert_eq!(src.quality, "4K");
        assert_eq!(src.codec.as_deref(), Some("HEVC"));
        assert_eq!(src.hdr.as_deref(), Some("DV"));
        assert_eq!(src.audio.as_deref(), Some("Atmos"));
        assert!(src.is_multi_audio);
        assert!(src.dub_langs.contains(&"English".to_owned()));
        assert!(src.dub_langs.contains(&"Hindi".to_owned()));
        assert!(src.title.contains("Spider-Man.Brand.New.Day.2026"));
    }

    #[test]
    fn parse_typesense_and_moviesdrive_hits_match_imdb_year_and_reject_feeds() {
        let query = NativeMediaQuery {
            media_type: "movie".to_owned(),
            title: "Inception".to_owned(),
            year: Some("2010".to_owned()),
            tmdb_id: Some(27205),
            imdb_id: "tt1375666".to_owned(),
            season: None,
            episode: None,
        };
        let payload = serde_json::json!({
            "hits": [
                {"document": {"post_title": "Inception 2010 Feed", "permalink": "/inception-2010/feed/", "imdb_id": "tt1375666"}},
                {"document": {"post_title": "Inception Remake 2024", "permalink": "/inception-2024/"}},
                {"document": {"post_title": "Inception (2010) 4K", "permalink": "/inception-2010/", "imdb_id": "tt1375666"}}
            ]
        });
        assert_eq!(
            parse_hdhub4u_typesense_hits(&payload, "https://hdhub.example", &query),
            vec!["https://hdhub.example/inception-2010/".to_owned()]
        );
        assert_eq!(
            parse_moviesdrive_search_hits(&payload, "https://md.example", &query),
            vec!["https://md.example/inception-2010/".to_owned()]
        );
    }

    #[test]
    fn detect_interstitial_or_spa_identifies_soapertv_and_vixsrc() {
        let soaper = "<html><head><title></title></head><script>var gdprAppliesGlobally=true;</script></html>";
        assert_eq!(
            detect_interstitial_or_spa(soaper),
            Some("JS interstitial / consent wall")
        );
        let vixsrc = r#"<html><head><script src="/_next/static/chunks/main.js"></script><title>VixSrc</title></head><body></body></html>"#;
        assert_eq!(
            detect_interstitial_or_spa(vixsrc),
            Some("Next.js SPA — no playlist")
        );
        assert_eq!(detect_interstitial_or_spa("<html><a href=\"/movie_1\">ok</a></html>"), None);
    }

    #[tokio::test]
    async fn per_route_timeout_preserves_fast_route_and_ladder_metadata() {
        let fast_app = Router::new().route(
            "/",
            get(|| async { r#"<a href="/inception-2010/">Inception 2010</a>"# }),
        ).route(
            "/inception-2010/",
            get(|| async {
                r#"<a href="https://cdn.example.com/Inception (2010) 1080p.mkv">DL</a>"#
            }),
        );
        let slow_app = Router::new().route(
            "/",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(3)).await;
                "late"
            }),
        );

        let fast_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let fast_addr = fast_listener.local_addr().unwrap();
        tokio::spawn(async move { let _ = axum::serve(fast_listener, fast_app).await; });

        let slow_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let slow_addr = slow_listener.local_addr().unwrap();
        tokio::spawn(async move { let _ = axum::serve(slow_listener, slow_app).await; });

        let query = NativeMediaQuery {
            media_type: "movie".to_owned(),
            title: "Inception".to_owned(),
            year: Some("2010".to_owned()),
            tmdb_id: Some(27205),
            imdb_id: "tt1375666".to_owned(),
            season: None,
            episode: None,
        };
        let client = Client::new();
        let fast_base = format!("http://{fast_addr}");
        let slow_base = format!("http://{slow_addr}");
        let (r_fast, r_slow) = tokio::join!(
            run_single_native_route(&client, &query, 4, "4khdhub", "4KHDHub Custom", &fast_base, "", Duration::from_millis(800)),
            run_single_native_route(&client, &query, 5, "hdhub4u", "HDHub4u Slow", &slow_base, "", Duration::from_millis(400)),
        );
        assert!(r_slow.is_empty());
        assert_eq!(r_fast.len(), 1);
        assert_eq!(r_fast[0].http_backend_priority, Some(4));
        assert_eq!(r_fast[0].http_backend_name.as_deref(), Some("4KHDHub Custom"));
        assert_eq!(
            r_fast[0].direct_url.as_deref(),
            Some("https://cdn.example.com/Inception%20(2010)%201080p.mkv")
        );
    }

    #[test]
    fn tv_demon_slayer_rejects_movie_posts_and_accepts_season_1() {
        let query = NativeMediaQuery {
            media_type: "tv".to_owned(),
            title: "Demon Slayer: Kimetsu no Yaiba".to_owned(),
            year: Some("2019".to_owned()),
            tmdb_id: Some(85937),
            imdb_id: "tt9335498".to_owned(),
            season: Some(1),
            episode: Some(1),
        };
        assert_eq!(
            score_post_match(
                "Demon Slayer: Kimetsu no Yaiba Infinity Castle (2025) 1080p",
                "https://cdn.example/demon-slayer-infinity-castle-2025/",
                None,
                &query,
            ),
            None
        );
        assert_eq!(
            score_post_match(
                "Demon Slayer: Kimetsu no Yaiba - The Movie: Mugen Train (2020)",
                "https://cdn.example/demon-slayer-mugen-train-2020/",
                Some("tt9335498"),
                &query,
            ),
            None
        );
        assert!(
            score_post_match(
                "Demon Slayer Season 1 S01E01 1080p Dual Audio",
                "https://cdn.example/demon-slayer-season-1/",
                None,
                &query,
            )
            .is_some()
        );
    }

    #[test]
    fn tv_got_s03e04_rejects_season1_and_wrong_episode() {
        let query = NativeMediaQuery {
            media_type: "tv".to_owned(),
            title: "Game of Thrones".to_owned(),
            year: Some("2011".to_owned()),
            tmdb_id: Some(1399),
            imdb_id: "tt0944947".to_owned(),
            season: Some(3),
            episode: Some(4),
        };
        assert_eq!(
            score_post_match(
                "Game of Thrones Season 1 1080p BluRay",
                "https://cdn.example/game-of-thrones-season-1/",
                Some("tt0944947"),
                &query,
            ),
            None
        );
        assert!(
            score_post_match(
                "Game of Thrones Season 3 1080p BluRay",
                "https://cdn.example/game-of-thrones-season-3/",
                None,
                &query,
            )
            .is_some()
        );
        assert!(
            score_post_match(
                "Game of Thrones Complete Series S01-S08",
                "https://cdn.example/game-of-thrones-complete/",
                None,
                &query,
            )
            .is_some()
        );
        assert!(!matches_requested_episode_strict("Game.of.Thrones.S01E01.1080p.mkv", "", &query));
        assert!(!matches_requested_episode_strict("Game.of.Thrones.S03E01.1080p.mkv", "", &query));
        assert!(!matches_requested_episode_strict("Game.of.Thrones.3x01.1080p.mkv", "", &query));
        assert!(!matches_requested_episode_strict("Episode 1 1080p.mkv", "Season 3", &query));
        assert!(!matches_requested_episode_strict("Demon.Slayer.Infinity.Castle.2025.mkv", "", &query));
        assert!(matches_requested_episode_strict("Game.of.Thrones.S03E04.1080p.mkv", "", &query));
        assert!(matches_requested_episode_strict("Game.of.Thrones.3x04.1080p.mkv", "", &query));
        assert!(matches_requested_episode_strict("Episode 4 1080p.mkv", "Season 3", &query));
        // Multi-byte UTF-8 regression guard (must never panic on non-ASCII chars).
        assert!(matches_requested_episode_strict("Kimetsu no Yaiba – 鬼滅の刃 S03E04.mkv", "日本語 Season 3", &query));
        assert!(!matches_requested_episode_strict("Kimetsu no Yaiba – 鬼滅の刃 S01E01.mkv", "日本語", &query));
        let _ = extract_explicit_seasons("Demon Slayer – 劇場版 無限列車編 Season 1");
    }

    #[test]
    fn movie_query_rejects_tv_season_posts() {
        let query = NativeMediaQuery {
            media_type: "movie".to_owned(),
            title: "Demon Slayer".to_owned(),
            year: Some("2025".to_owned()),
            tmdb_id: Some(1311031),
            imdb_id: "tt32820897".to_owned(),
            season: None,
            episode: None,
        };
        assert_eq!(
            score_post_match(
                "Demon Slayer Season 1 1080p",
                "https://cdn.example/demon-slayer-season-1/",
                None,
                &query,
            ),
            None
        );
    }
}
