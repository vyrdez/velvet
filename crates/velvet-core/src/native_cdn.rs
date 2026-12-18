//! Native direct-API HTTP/CDN stream extractors (runs on user's own IP, no shared Stremio proxy).
//!
//! Supported extractors (6):
//! 1. `4KHDHub` (dynamic domain via `domains.json`, HubCloud / Pixeldrain)
//! 2. `HDHub4u` (dynamic domain via `domains.json`, HubCloud / Pixeldrain)
//! 3. `MoviesDrive` (dynamic domain via `domains.json`, HubCloud / Pixeldrain)
//! 4. `SoaperTV` (`soaper.cc` direct `.m3u8` via `GetEInfoAjax`)
//! 5. `BollyFlix` (dynamic domain via `domains.json`, HubCloud / Pixeldrain)
//! 6. `VixSrc` (`vixsrc.to` direct `.m3u8` playlist)

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use reqwest::Client;
use serde_json::Value;
use tokio::sync::RwLock;
use tracing::debug;

use crate::models::StreamSource;

const DOMAINS_JSON_URL: &str =
    "https://raw.githubusercontent.com/phisher98/TVVVV/refs/heads/main/domains.json";
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
const EXTRACTOR_TIMEOUT: Duration = Duration::from_secs(12);
const DOMAINS_CACHE_TTL: Duration = Duration::from_secs(1800);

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

async fn resolve_o_redirector(client: &Client, url: &str) -> Option<String> {
    let html = fetch_text(client, url, Some(url)).await?;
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
        (
            "bollyflix".to_owned(),
            "https://new1.bollyflix.tours".to_owned(),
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

fn title_matches(candidate: &str, target: &str) -> bool {
    let c_words: Vec<String> = clean_title_for_search(candidate)
        .to_ascii_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let t_words: Vec<String> = clean_title_for_search(target)
        .to_ascii_lowercase()
        .split_whitespace()
        .filter(|w| w.len() >= 2)
        .map(str::to_owned)
        .collect();
    if t_words.is_empty() {
        return true;
    }
    let hits = t_words.iter().filter(|w| c_words.contains(w)).count();
    hits * 2 >= t_words.len()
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

fn make_native_source(
    provider: &str,
    idx: usize,
    url: String,
    label: &str,
    referer: Option<&str>,
) -> StreamSource {
    let quality = infer_quality(label);
    let codec = infer_codec(label);
    let hdr = infer_hdr(label);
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
    StreamSource {
        id: format!("native:{provider}:{idx}"),
        info_hash: String::new(),
        file_idx: None,
        title: format!("{provider} · {label}"),
        provider: provider.to_owned(),
        quality,
        hdr,
        codec,
        audio: None,
        size_label: Some("CDN".to_owned()),
        size_bytes: None,
        seeders: 0,
        filename: Some(label.to_owned()),
        score: 720 + quality_bonus,
        is_browser_friendly: true,
        trackers: Vec::new(),
        direct_url: Some(url),
        is_debrid_cached: false,
        debrid_provider: None,
        dub_langs: vec!["EN".to_owned()],
        is_multi_audio: false,
        release_group: Some(provider.to_owned()),
        http_headers: headers,
        is_http_cdn: true,
        http_backend_name: Some(format!("{provider} (Native)")),
        http_backend_priority: Some(2),
    }
}

fn extract_all_hrefs(html: &str, base_url: Option<&str>) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = html;
    let base_trimmed = base_url.map(|b| b.trim_end_matches('/'));
    while let Some(pos) = rest.find("href=") {
        let after = &rest[pos + 5..];
        let quote = after.chars().next();
        if let Some(q @ ('"' | '\'')) = quote {
            let inner = &after[1..];
            if let Some(end) = inner.find(q) {
                let link = inner[..end].trim();
                if link.starts_with("http") {
                    out.push(link.to_owned());
                } else if link.starts_with('/')
                    && !link.starts_with("//")
                    && let Some(base) = base_trimmed
                {
                    out.push(format!("{base}{link}"));
                }
                rest = &inner[end + 1..];
                continue;
            }
        }
        rest = after;
    }
    out
}

fn extract_hrefs_matching<'a>(html: &'a str, needle: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("href=") {
        let after = &rest[pos + 5..];
        let quote = after.chars().next();
        if let Some(q @ ('"' | '\'')) = quote {
            let inner = &after[1..];
            if let Some(end) = inner.find(q) {
                let link = &inner[..end];
                if link.contains(needle) && link.starts_with("http") {
                    out.push(link);
                }
                rest = &inner[end + 1..];
                continue;
            }
        }
        rest = after;
    }
    out
}

fn extract_direct_media_urls(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for ext in [".m3u8", ".mp4", ".mkv"] {
        let mut rest = html;
        while let Some(pos) = rest.find("http") {
            let sub = &rest[pos..];
            let end = sub
                .find(['"', '\'', '<', '>', ' ', '\n', '\r', ')'])
                .unwrap_or(sub.len());
            let cand = &sub[..end];
            if cand.contains(ext)
                && (cand.starts_with("https://") || cand.starts_with("http://"))
                && seen.insert(cand.to_owned())
            {
                out.push(cand.to_owned());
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

async fn resolve_hubcloud_links(client: &Client, hubcloud_url: &str) -> Vec<(String, String)> {
    let normalized = hubcloud_url.replace("hubcloud.ink", "hubcloud.dad");
    let Some(html) = fetch_text(client, &normalized, Some(&normalized)).await else {
        return Vec::new();
    };
    let mut direct_urls = extract_direct_media_urls(&html);
    if let Some(pos) = html.find("var url")
        && let Some(eq) = html[pos..].find('\'')
    {
        let after = &html[pos + eq + 1..];
        if let Some(end) = after.find('\'') {
            let inner_url = &after[..end];
            if inner_url.starts_with("http")
                && let Some(inner_html) = fetch_text(client, inner_url, Some(&normalized)).await
            {
                direct_urls.extend(extract_direct_media_urls(&inner_html));
                direct_urls.extend(resolve_pixeldrain_urls(&inner_html));
            }
        }
    }
    direct_urls.extend(resolve_pixeldrain_urls(&html));
    direct_urls
        .into_iter()
        .map(|u| (u, normalized.clone()))
        .collect()
}

async fn resolve_wordpress_search_site(
    client: &Client,
    provider: &str,
    base_url: &str,
    query: &NativeMediaQuery,
) -> Vec<StreamSource> {
    let cleaned = clean_title_for_search(&query.title);
    let search_q = urlencoding::encode(&cleaned);
    let search_url = format!("{base_url}/?s={search_q}");
    let Some(search_html) = fetch_text(client, &search_url, Some(base_url)).await else {
        return Vec::new();
    };

    // Find first matching post URL (supports both absolute & relative hrefs)
    let mut post_url: Option<String> = None;
    for link in extract_all_hrefs(&search_html, Some(base_url)) {
        if !link.starts_with(base_url)
            || link == base_url
            || link == format!("{base_url}/")
            || link.contains("?s=")
            || link.contains("/search/")
            || link.contains("/feed")
            || link.contains("/category/")
            || link.contains("/tag/")
            || link.contains("/page/")
            || link.contains("wp-")
        {
            continue;
        }
        if title_matches(&link, &query.title) {
            post_url = Some(link);
            break;
        }
    }
    let Some(post_url) = post_url else {
        return Vec::new();
    };
    let Some(post_html) = fetch_text(client, &post_url, Some(base_url)).await else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for pd_url in resolve_pixeldrain_urls(&post_html) {
        if seen.insert(pd_url.clone()) {
            let idx = out.len();
            out.push(make_native_source(
                provider,
                idx,
                pd_url,
                &format!("{} · 1080p", query.title),
                Some(&post_url),
            ));
        }
    }

    let mut hubcloud_links: Vec<String> = extract_hrefs_matching(&post_html, "hubcloud")
        .into_iter()
        .take(4)
        .map(str::to_owned)
        .collect();

    if hubcloud_links.is_empty() {
        let redirectors: Vec<String> = extract_all_hrefs(&post_html, Some(base_url))
            .into_iter()
            .filter(|u| {
                !u.starts_with(base_url)
                    && (u.contains("?id=") || u.contains("greenmotors") || u.contains("gadgetsweb") || u.contains("techyboy"))
            })
            .take(4)
            .collect();
        let resolved = futures::future::join_all(
            redirectors.iter().map(|r| resolve_o_redirector(client, r)),
        )
        .await;
        for link in resolved.into_iter().flatten() {
            if link.contains("hubcloud") {
                hubcloud_links.push(link);
            } else if link.contains("pixeldrain") && let Some((_, id_part)) = link.rsplit_once("/u/") {
                let id = id_part.split(['/', '?', '#']).next().unwrap_or("").trim();
                if !id.is_empty() {
                    let pd = format!("https://pixeldrain.dev/api/file/{id}?download");
                    if seen.insert(pd.clone()) {
                        let idx = out.len();
                        out.push(make_native_source(
                            provider,
                            idx,
                            pd,
                            &format!("{} · 1080p", query.title),
                            Some(&post_url),
                        ));
                    }
                }
            }
        }
    }

    let hc_results = futures::future::join_all(
        hubcloud_links
            .iter()
            .take(4)
            .map(|hc| resolve_hubcloud_links(client, hc)),
    )
    .await;
    for pairs in hc_results {
        for (media_url, referer) in pairs {
            if seen.insert(media_url.clone()) {
                let idx = out.len();
                out.push(make_native_source(
                    provider,
                    idx,
                    media_url.clone(),
                    &format!("{} · {}", query.title, infer_quality(&media_url)),
                    Some(&referer),
                ));
            }
        }
    }

    for media_url in extract_direct_media_urls(&post_html) {
        if seen.insert(media_url.clone()) {
            let idx = out.len();
            out.push(make_native_source(
                provider,
                idx,
                media_url.clone(),
                &format!("{} · {}", query.title, infer_quality(&media_url)),
                Some(&post_url),
            ));
        }
    }

    out
}

async fn resolve_vixsrc(client: &Client, query: &NativeMediaQuery) -> Vec<StreamSource> {
    let Some(tmdb_id) = query.tmdb_id else {
        return Vec::new();
    };
    let page_url = if query.media_type.eq_ignore_ascii_case("tv") {
        let s = query.season.unwrap_or(1);
        let e = query.episode.unwrap_or(1);
        format!("https://vixsrc.to/tv/{tmdb_id}/{s}/{e}")
    } else {
        format!("https://vixsrc.to/movie/{tmdb_id}")
    };
    let Some(html) = fetch_text(client, &page_url, Some("https://vixsrc.to/")).await else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (idx, media_url) in extract_direct_media_urls(&html).into_iter().enumerate() {
        out.push(make_native_source(
            "VixSrc",
            idx,
            media_url,
            &format!("{} · 1080p", query.title),
            Some(&page_url),
        ));
    }
    out
}

async fn resolve_soapertv(client: &Client, query: &NativeMediaQuery) -> Vec<StreamSource> {
    let cleaned = clean_title_for_search(&query.title);
    let search_q = urlencoding::encode(&cleaned);
    let search_url = format!("https://soaper.cc/search.html?keyword={search_q}");
    let Some(html) = fetch_text(client, &search_url, Some("https://soaper.cc/")).await else {
        return Vec::new();
    };
    let needle = if query.media_type.eq_ignore_ascii_case("tv") {
        "/tv_"
    } else {
        "/movie_"
    };
    let mut item_path: Option<String> = None;
    let mut rest = html.as_str();
    while let Some(pos) = rest.find(needle) {
        let before = &rest[..pos];
        if let Some(q) = before.rfind('"') {
            let candidate = &rest[q + 1..];
            if let Some(end) = candidate.find('"') {
                let path = &candidate[..end];
                item_path = Some(if path.starts_with("http") {
                    path.to_owned()
                } else {
                    format!("https://soaper.cc{path}")
                });
                break;
            }
        }
        rest = &rest[pos + needle.len()..];
    }
    let Some(item_url) = item_path else {
        return Vec::new();
    };
    let Some(item_html) = fetch_text(client, &item_url, Some(&search_url)).await else {
        return Vec::new();
    };
    extract_direct_media_urls(&item_html)
        .into_iter()
        .enumerate()
        .map(|(idx, media_url)| {
            make_native_source(
                "SoaperTV",
                idx,
                media_url,
                &format!("{} · 1080p", query.title),
                Some(&item_url),
            )
        })
        .collect()
}

/// Runs all 6 native direct-API CDN extractors concurrently under a bounded timeout.
pub async fn resolve_native_cdn_streams(
    client: &Client,
    query: &NativeMediaQuery,
) -> Vec<StreamSource> {
    if query.title.trim().is_empty() {
        return Vec::new();
    }
    let domains = resolve_domains(client).await;
    let d_4khdhub = domains
        .get("4khdhub")
        .cloned()
        .unwrap_or_else(|| "https://4khdhub.lol".to_owned());
    let d_hdhub4u = domains
        .get("HDHUB4u")
        .cloned()
        .unwrap_or_else(|| "https://new18.hdhub4u.cl".to_owned());
    let d_moviesdrive = domains
        .get("moviesdrive")
        .cloned()
        .unwrap_or_else(|| "https://new6.moviesdrive.cyou".to_owned());
    let d_bollyflix = domains
        .get("bollyflix")
        .cloned()
        .unwrap_or_else(|| "https://new1.bollyflix.tours".to_owned());

    let fut = async {
        let (r1, r2, r3, r4, r5, r6) = tokio::join!(
            resolve_wordpress_search_site(client, "4KHDHub", &d_4khdhub, query),
            resolve_wordpress_search_site(client, "HDHub4u", &d_hdhub4u, query),
            resolve_wordpress_search_site(client, "MoviesDrive", &d_moviesdrive, query),
            resolve_wordpress_search_site(client, "BollyFlix", &d_bollyflix, query),
            resolve_soapertv(client, query),
            resolve_vixsrc(client, query),
        );
        let mut all = Vec::new();
        all.extend(r1);
        all.extend(r2);
        all.extend(r3);
        all.extend(r4);
        all.extend(r5);
        all.extend(r6);
        all
    };

    match tokio::time::timeout(EXTRACTOR_TIMEOUT, fut).await {
        Ok(streams) => {
            debug!(
                title = %query.title,
                count = streams.len(),
                "Native CDN extractors resolved streams"
            );
            streams
        }
        Err(_) => {
            debug!(title = %query.title, "Native CDN extractors timed out");
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
