use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use futures::future::join_all;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, RANGE};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

use crate::models::{HttpBackendConfig, StreamSource};

const HTTP_PREFLIGHT_TIMEOUT_MS: u64 = 2_400;
const HTTP_PREFLIGHT_MAX_URLS: usize = 36;
const HTTP_STREAM_CACHE_TTL: Duration = Duration::from_secs(600);
const MERGED_STREAM_CACHE_TTL: Duration = Duration::from_secs(300);

type HttpStreamCacheMap = HashMap<String, (Instant, Vec<StreamSource>)>;

fn http_stream_cache() -> &'static Arc<RwLock<HttpStreamCacheMap>> {
    static CACHE: OnceLock<Arc<RwLock<HttpStreamCacheMap>>> = OnceLock::new();
    CACHE.get_or_init(|| Arc::new(RwLock::new(HashMap::new())))
}

fn merged_stream_cache() -> &'static Arc<RwLock<HttpStreamCacheMap>> {
    static CACHE: OnceLock<Arc<RwLock<HttpStreamCacheMap>>> = OnceLock::new();
    CACHE.get_or_init(|| Arc::new(RwLock::new(HashMap::new())))
}

/// Returns cached merged streams (HTTP/CDN + Debrid + P2P) within the last 5 minutes.
pub async fn cached_merged_streams_for_key(cache_key: &str) -> Option<Vec<StreamSource>> {
    let guard = merged_stream_cache().read().await;
    if let Some((stored_at, streams)) = guard.get(cache_key)
        && stored_at.elapsed() < MERGED_STREAM_CACHE_TTL
        && !streams.is_empty()
    {
        return Some(streams.clone());
    }
    None
}

/// Saves merged streams for `cache_key` (5-minute TTL) so reopening a Download Modal
/// or clicking Download after viewing Detail/Player resolves instantly.
pub async fn store_cached_merged_streams(cache_key: &str, streams: &[StreamSource]) {
    if streams.is_empty() {
        return;
    }
    let mut guard = merged_stream_cache().write().await;
    guard.retain(|_, (t, _)| t.elapsed() < MERGED_STREAM_CACHE_TTL);
    guard.insert(cache_key.to_owned(), (Instant::now(), streams.to_vec()));
}

/// Returns last-known alive HTTP/CDN streams cached within the last 10 minutes for `cache_key`.
pub async fn cached_http_streams_for_key(cache_key: &str) -> Vec<StreamSource> {
    let guard = http_stream_cache().read().await;
    if let Some((stored_at, streams)) = guard.get(cache_key)
        && stored_at.elapsed() < HTTP_STREAM_CACHE_TTL
    {
        return streams.clone();
    }
    Vec::new()
}

/// Saves verified alive HTTP/CDN streams for `cache_key` (10-minute TTL) so reopening a title
/// does not lose 4K streams when an upstream addon transiently times out.
pub async fn store_cached_http_streams(cache_key: &str, streams: &[StreamSource]) {
    if streams.is_empty() {
        return;
    }
    let mut guard = http_stream_cache().write().await;
    guard.retain(|_, (t, _)| t.elapsed() < HTTP_STREAM_CACHE_TTL);
    guard.insert(cache_key.to_owned(), (Instant::now(), streams.to_vec()));
}

pub const NATIVE_URL_SCHEME: &str = "native://";

/// Extracts the canonical native CDN route slug from a `native://<slug>` URL.
pub fn native_backend_slug(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix(NATIVE_URL_SCHEME)?;
    let slug = rest.trim_end_matches('/');
    crate::native_cdn::native_route_meta(slug).map(|m| m.slug)
}

/// Returns `true` if `raw` points to a built-in native CDN route (`native://<slug>`).
pub fn is_native_backend_url(raw: &str) -> bool {
    native_backend_slug(raw).is_some()
}

/// Returns Velvet's built-in HTTP/CDN backends: 4 Stremio HTTP addons plus 6 native CDN routes.
pub fn builtin_http_backends() -> Vec<HttpBackendConfig> {
    let mut backends = vec![
        HttpBackendConfig {
            id: "builtin-plaviohd".to_string(),
            name: "PlavioHD (Multi · 4K/1080p)".to_string(),
            url: "https://hd.plavio.site/%7B%22multi%22%3A%22on%22%2C%22en%22%3A%22on%22%2C%22plavioLangOnly%22%3A%22on%22%2C%22plavioDedupeBest%22%3A%22on%22%7D".to_string(),
            kind: "Stremio HTTP".to_string(),
            enabled: true,
        },
        HttpBackendConfig {
            id: "builtin-hdhub".to_string(),
            name: "HdHub (4K/1080p CDN)".to_string(),
            url: "https://hdhub.thevolecitor.qzz.io/eyJ0b3Jib3giOiJ1bnNldCIsInF1YWxpdGllcyI6IjIxNjBwLDEwODBwLDcyMHAiLCJzb3J0IjoiZGVzYyJ9".to_string(),
            kind: "Stremio HTTP".to_string(),
            enabled: true,
        },
        HttpBackendConfig {
            id: "builtin-hyper-moviebox".to_string(),
            name: "Hyper (MovieBox CDN)".to_string(),
            url: "https://hyper.stravo.site/local".to_string(),
            kind: "MovieBox".to_string(),
            enabled: true,
        },
        HttpBackendConfig {
            id: "builtin-stravo-moviebox".to_string(),
            name: "Stravo II (MovieBox Backup)".to_string(),
            url: "https://v2.stravo.site/local".to_string(),
            kind: "MovieBox".to_string(),
            enabled: true,
        },
    ];
    for meta in crate::native_cdn::NATIVE_ROUTES {
        backends.push(HttpBackendConfig {
            id: meta.id.to_string(),
            name: meta.name.to_string(),
            url: format!("{NATIVE_URL_SCHEME}{}", meta.slug),
            kind: "Native CDN".to_string(),
            enabled: meta.default_enabled,
        });
    }
    backends
}

/// Appends only missing built-in `native://` CDN routes into `backends` without re-adding
/// any user-deleted Stremio HTTP addons. Returns the count added.
pub fn merge_builtin_native_backends(backends: &mut Vec<HttpBackendConfig>) -> usize {
    let mut existing_urls: std::collections::HashSet<String> = backends
        .iter()
        .map(|b| {
            normalize_addon_base_url(&b.url)
                .unwrap_or_else(|_| b.url.trim().to_owned())
                .to_ascii_lowercase()
        })
        .collect();
    let mut added = 0;
    for b in builtin_http_backends() {
        if !is_native_backend_url(&b.url) {
            continue;
        }
        let key = normalize_addon_base_url(&b.url)
            .unwrap_or_else(|_| b.url.clone())
            .to_ascii_lowercase();
        if existing_urls.insert(key) {
            backends.push(b);
            added += 1;
        }
    }
    added
}

/// Appends any missing built-in HTTP/CDN backends into `backends`, deduplicating by normalized URL
/// so existing user priorities and custom entries remain untouched. Returns the count added.
pub fn merge_builtin_http_backends(backends: &mut Vec<HttpBackendConfig>) -> usize {
    let mut existing_urls: std::collections::HashSet<String> = backends
        .iter()
        .map(|b| {
            normalize_addon_base_url(&b.url)
                .unwrap_or_else(|_| b.url.trim().to_owned())
                .to_ascii_lowercase()
        })
        .collect();
    let mut added = 0;
    for b in builtin_http_backends() {
        let key = normalize_addon_base_url(&b.url)
            .unwrap_or_else(|_| b.url.clone())
            .to_ascii_lowercase();
        if existing_urls.insert(key) {
            backends.push(b);
            added += 1;
        }
    }
    added
}

pub const HTTP_ADDON_TIMEOUT_MS: u64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendProbeResult {
    pub ok: bool,
    pub name: String,
    pub kind: String,
    pub latency_ms: u64,
    pub error: Option<String>,
}

fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
}

fn is_forbidden_ipv6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() {
        return true;
    }
    let seg0 = ip.segments()[0];
    // Unique local (fc00::/7) or link-local (fe80::/10)
    if (seg0 & 0xfe00) == 0xfc00 || (seg0 & 0xffc0) == 0xfe80 {
        return true;
    }
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_forbidden_ipv4(mapped);
    }
    false
}

fn is_forbidden_host(host: &str, allow_loopback: bool) -> bool {
    let trimmed = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if trimmed.is_empty() {
        return true;
    }

    let unbracketed = trimmed
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(&trimmed);

    if unbracketed == "localhost" || unbracketed.ends_with(".localhost") {
        return !allow_loopback;
    }

    if let Ok(ip) = unbracketed.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => {
                if allow_loopback && v4.is_loopback() {
                    false
                } else {
                    is_forbidden_ipv4(v4)
                }
            }
            IpAddr::V6(v6) => {
                if allow_loopback && v6.is_loopback() {
                    false
                } else {
                    is_forbidden_ipv6(v6)
                }
            }
        };
    }

    false
}

fn validate_http_url(raw: &str, allow_loopback: bool) -> Result<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("URL cannot be empty");
    }

    let parsed = Url::parse(trimmed).with_context(|| format!("Invalid URL: {trimmed}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => bail!("Unsupported URL scheme '{other}'; only http:// and https:// are allowed"),
    }

    let host = parsed
        .host_str()
        .filter(|h| !h.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("URL is missing a host"))?;

    if is_forbidden_host(host, allow_loopback) {
        bail!("Blocked private or loopback host '{host}'");
    }

    Ok(parsed)
}

fn normalize_addon_base_url_inner(raw: &str, allow_loopback: bool) -> Result<String> {
    let trimmed = raw.trim();
    if let Some(slug) = native_backend_slug(trimmed) {
        return Ok(format!("{NATIVE_URL_SCHEME}{slug}"));
    }
    if trimmed.starts_with(NATIVE_URL_SCHEME) {
        bail!("Unknown native CDN route: {trimmed}");
    }
    let mut url = validate_http_url(raw, allow_loopback)?;
    url.set_fragment(None);
    url.set_query(None);

    let mut normalized = url.to_string();
    while normalized.ends_with('/') {
        normalized.pop();
    }

    const MANIFEST_SUFFIX: &str = "/manifest.json";
    if normalized.len() >= MANIFEST_SUFFIX.len()
        && normalized[normalized.len() - MANIFEST_SUFFIX.len()..]
            .eq_ignore_ascii_case(MANIFEST_SUFFIX)
    {
        normalized.truncate(normalized.len() - MANIFEST_SUFFIX.len());
    }

    while normalized.ends_with('/') {
        normalized.pop();
    }

    Ok(normalized)
}

/// Normalizes a Stremio HTTP addon base URL, stripping trailing `/manifest.json`
/// (case-insensitive) and trailing slashes while enforcing `http://`/`https://`
/// schemes and blocking loopback/private SSRF targets.
pub fn normalize_addon_base_url(raw: &str) -> Result<String> {
    normalize_addon_base_url_inner(raw, false)
}

#[derive(Deserialize)]
struct StremioManifest {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    resources: Vec<serde_json::Value>,
}

fn manifest_supports_stream(resources: &[serde_json::Value]) -> bool {
    resources.iter().any(|entry| {
        entry
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("stream"))
            || entry
                .get("name")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("stream"))
    })
}

fn infer_backend_kind(base_url: &str, manifest_id: Option<&str>, manifest_name: Option<&str>) -> String {
    let hay = format!(
        "{} {} {}",
        base_url.to_ascii_lowercase(),
        manifest_id.unwrap_or("").to_ascii_lowercase(),
        manifest_name.unwrap_or("").to_ascii_lowercase()
    );
    if hay.contains("aiostreams") {
        "AIOStreams".to_string()
    } else if hay.contains("nuvio") {
        "Nuvio".to_string()
    } else if hay.contains("moviebox") || hay.contains("stravo") || hay.contains("fayallc.hyper") {
        "MovieBox".to_string()
    } else {
        "Stremio HTTP".to_string()
    }
}

async fn test_http_backend_inner(
    client: &Client,
    raw_url: &str,
    allow_loopback: bool,
) -> BackendProbeResult {
    if let Some(slug) = native_backend_slug(raw_url) {
        return crate::native_cdn::test_native_route(client, slug).await;
    }
    let started = Instant::now();
    let base = match normalize_addon_base_url_inner(raw_url, allow_loopback) {
        Ok(b) => b,
        Err(err) => {
            return BackendProbeResult {
                ok: false,
                name: String::new(),
                kind: "Custom".to_string(),
                latency_ms: started.elapsed().as_millis() as u64,
                error: Some(err.to_string()),
            };
        }
    };

    let manifest_url = format!("{base}/manifest.json");
    let fetch_fut = async {
        let resp = client
            .get(&manifest_url)
            .send()
            .await
            .with_context(|| format!("Failed to reach {manifest_url}"))?;
        if !resp.status().is_success() {
            bail!("Addon manifest returned HTTP {}", resp.status());
        }
        let manifest: StremioManifest = resp
            .json()
            .await
            .context("Invalid Stremio manifest.json payload")?;
        Ok::<StremioManifest, anyhow::Error>(manifest)
    };

    let res = tokio::time::timeout(Duration::from_millis(HTTP_ADDON_TIMEOUT_MS), fetch_fut).await;
    let latency_ms = started.elapsed().as_millis() as u64;

    match res {
        Err(_) => BackendProbeResult {
            ok: false,
            name: String::new(),
            kind: infer_backend_kind(&base, None, None),
            latency_ms,
            error: Some(format!("Timed out after {HTTP_ADDON_TIMEOUT_MS}ms")),
        },
        Ok(Err(err)) => BackendProbeResult {
            ok: false,
            name: String::new(),
            kind: infer_backend_kind(&base, None, None),
            latency_ms,
            error: Some(err.to_string()),
        },
        Ok(Ok(manifest)) => {
            let kind = infer_backend_kind(
                &base,
                manifest.id.as_deref(),
                manifest.name.as_deref(),
            );
            let name = manifest
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or_else(|| kind.clone());

            if !manifest_supports_stream(&manifest.resources) {
                return BackendProbeResult {
                    ok: false,
                    name,
                    kind,
                    latency_ms,
                    error: Some("Addon manifest does not declare the 'stream' resource".to_string()),
                };
            }

            BackendProbeResult {
                ok: true,
                name,
                kind,
                latency_ms,
                error: None,
            }
        }
    }
}

pub async fn test_http_backend(client: &Client, raw_url: &str) -> BackendProbeResult {
    test_http_backend_inner(client, raw_url, false).await
}

#[derive(Deserialize)]
struct StremioStreamResponse {
    #[serde(default)]
    streams: Vec<StremioHttpStream>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StremioHttpStream {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    behavior_hints: Option<StremioBehaviorHints>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StremioBehaviorHints {
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    video_size: Option<u64>,
    #[serde(default)]
    proxy_headers: Option<StremioProxyHeaders>,
}

#[derive(Deserialize)]
struct StremioProxyHeaders {
    #[serde(default)]
    request: BTreeMap<String, String>,
}

fn has_token(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == needle)
}

fn detect_quality(s: &str) -> Option<&'static str> {
    if s.contains("2160P") || s.contains("4K") || s.contains("UHD") {
        Some("4K")
    } else if s.contains("1440P") || s.contains("QHD") || has_token(s, "2K") {
        Some("1440p")
    } else if s.contains("1080P") {
        Some("1080p")
    } else if s.contains("720P") {
        Some("720p")
    } else {
        None
    }
}

fn parse_size_from_text(text: &str) -> (Option<String>, Option<u64>) {
    // Support both Torrentio-style `💾 4.21 GB` and general `4.21 GB` / `850 MB` tokens.
    let tokens: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || matches!(c, '|' | '[' | ']' | '(' | ')' | '•' | '·'))
        .filter(|t| !t.is_empty())
        .collect();

    for window in tokens.windows(2) {
        let num_str = window[0].trim_start_matches('💾');
        let unit_raw = window[1].trim_end_matches([',', ';', '.']);
        let unit = unit_raw.to_ascii_uppercase();
        if matches!(unit.as_str(), "TB" | "GB" | "MB" | "GIB" | "MIB")
            && let Ok(val) = num_str.parse::<f64>()
            && val.is_finite()
            && val > 0.0
        {
            let mult = match unit.as_str() {
                "TB" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
                "GB" | "GIB" => 1024.0 * 1024.0 * 1024.0,
                "MB" | "MIB" => 1024.0 * 1024.0,
                _ => 1.0,
            };
            let normalized_unit = match unit.as_str() {
                "GIB" => "GB",
                "MIB" => "MB",
                _ => unit.as_str(),
            };
            return (
                Some(format!("{num_str} {normalized_unit}")),
                Some((val * mult) as u64),
            );
        }
    }
    (None, None)
}

fn format_bytes_label(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= GB {
        format!("{:.2} GB", bytes as f64 / GB)
    } else {
        format!("{:.0} MB", (bytes as f64 / MB).max(1.0))
    }
}

fn sanitize_proxy_headers(raw: BTreeMap<String, String>) -> Vec<(String, String)> {
    raw.into_iter()
        .filter_map(|(k, v)| {
            let kt = k.trim();
            let vt = v.trim();
            if kt.is_empty()
                || vt.is_empty()
                || kt.contains('\r')
                || kt.contains('\n')
                || vt.contains('\r')
                || vt.contains('\n')
            {
                return None;
            }
            Some((kt.to_string(), vt.to_string()))
        })
        .collect()
}

fn is_non_direct_html_locker(url: &str, addon_base_url: &str) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return true;
    };
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return true;
    };
    let path_low = parsed.path().to_ascii_lowercase();
    if path_low.ends_with(".html") || path_low.ends_with(".htm") {
        return true;
    }
    if host.contains("hubdrive.")
        || host.starts_with("gpdl.hubcloud.")
        || host.contains("gdflix.")
        || host.contains("filepress.")
        || host.contains("gdtot.")
        || host.contains("driveseed.")
        || host.contains("katfile.")
        || host.contains("rapidgator.")
    {
        return true;
    }
    // Skip dead internal HTML wrapper paths on HdHub (keep /extract/ or valid API proxy endpoints).
    if let Ok(base_parsed) = Url::parse(addon_base_url)
        && base_parsed
            .host_str()
            .is_some_and(|bh| bh.eq_ignore_ascii_case(&host))
        && host.contains("hdhub.")
        && !path_low.contains("extract")
    {
        return true;
    }
    false
}

fn parse_http_dub_languages(upper: &str) -> (Vec<String>, bool) {
    let mut langs = Vec::new();
    let checks: &[(&str, &[&str])] = &[
        ("English", &["ENGLISH", "ENG", "EN"]),
        ("Hindi", &["HINDI", "HIN"]),
        ("Spanish", &["SPANISH", "ESP", "LATINO", "CASTELLANO"]),
        ("French", &["FRENCH", "FRE", "VF"]),
        ("Japanese", &["JAPANESE", "JPN", "JAP"]),
        ("Korean", &["KOREAN", "KOR"]),
        ("German", &["GERMAN", "GER", "DEU"]),
        ("Italian", &["ITALIAN", "ITA"]),
        ("Portuguese", &["PORTUGUESE", "DUBLADO", "PT-BR", "LEGENDADO"]),
        ("Tamil", &["TAMIL"]),
        ("Telugu", &["TELUGU"]),
    ];
    for (label, tokens) in checks {
        if tokens.iter().any(|tok| has_token(upper, tok)) && !langs.iter().any(|l| l == label) {
            langs.push((*label).to_string());
        }
    }
    let multi = langs.len() >= 2
        || has_token(upper, "MULTI")
        || has_token(upper, "DUAL")
        || upper.contains("MULTI-AUDIO")
        || upper.contains("DUAL-AUDIO");
    (langs, multi)
}

fn host_reliability_pts(url: &str) -> i64 {
    let low = url.to_ascii_lowercase();
    if let Ok(parsed) = Url::parse(&low)
        && let Some(host) = parsed.host_str()
        && (host.ends_with(".workers.dev")
            || host == "workers.dev"
            || host.contains("hubcloud."))
    {
        return -250;
    }
    if low.contains("r2.cloudflarestorage.com")
        || low.contains("pixeldrain.dev")
        || low.contains("pixeldrain.com")
        || low.contains("video-downloads.googleusercontent.com")
        || low.contains("hd.plavio.site")
        || low.contains("proxy.yenime.net")
    {
        45
    } else if low.contains("sbcdnw.hakunaymatata.com") || low.contains(".mpd") || low.contains(".m3u8") {
        15
    } else {
        0
    }
}

fn parse_http_stream_entry(
    raw: StremioHttpStream,
    backend: &HttpBackendConfig,
    priority: usize,
    idx: usize,
    allow_loopback: bool,
) -> Option<StreamSource> {
    let url = raw.url?.trim().to_string();
    if validate_http_url(&url, allow_loopback).is_err()
        || is_non_direct_html_locker(&url, &backend.url)
    {
        return None;
    }

    let name = raw.name.unwrap_or_default();
    let title_field = raw.title.unwrap_or_default();
    let description = raw.description.unwrap_or_default();
    let combined = format!("{name}\n{title_field}\n{description}");
    let upper = combined.to_uppercase();

    let hint_filename = raw.behavior_hints.as_ref().and_then(|b| b.filename.clone());
    let hint_size = raw.behavior_hints.as_ref().and_then(|b| b.video_size);
    let http_headers = raw
        .behavior_hints
        .and_then(|b| b.proxy_headers)
        .map(|ph| sanitize_proxy_headers(ph.request))
        .unwrap_or_default();

    let filename_upper = hint_filename
        .as_deref()
        .or_else(|| title_field.lines().next())
        .or_else(|| description.lines().next())
        .unwrap_or("")
        .to_uppercase();

    let quality = detect_quality(&filename_upper)
        .or_else(|| detect_quality(&upper))
        .unwrap_or("SD")
        .to_string();

    let has_dv = upper.contains("DOLBY VISION")
        || upper.contains("DOVI")
        || has_token(&upper, "DV");
    let has_hdr10p = upper.contains("HDR10+");
    let has_hdr = upper.contains("HDR10")
        || (!upper.contains("HDRIP") && !upper.contains("HD-RIP") && has_token(&upper, "HDR"));
    let hdr = match (has_dv, has_hdr10p, has_hdr) {
        (true, _, true) => Some("DV + HDR".to_string()),
        (true, _, false) => Some("Dolby Vision".to_string()),
        (false, true, _) => Some("HDR10+".to_string()),
        (false, false, true) => Some("HDR".to_string()),
        _ => None,
    };

    let codec = if upper.contains("AV1") {
        Some("AV1".to_string())
    } else if upper.contains("HEVC")
        || upper.contains("X265")
        || upper.contains("H265")
        || upper.contains("H.265")
    {
        Some("HEVC".to_string())
    } else if upper.contains("X264")
        || upper.contains("H264")
        || upper.contains("H.264")
        || upper.contains("AVC")
    {
        Some("H.264".to_string())
    } else {
        None
    };

    let audio = if upper.contains("ATMOS") {
        Some("Atmos".to_string())
    } else if upper.contains("TRUEHD") {
        Some("TrueHD".to_string())
    } else if upper.contains("DTS") {
        Some("DTS".to_string())
    } else if upper.contains("DDP") || upper.contains("DD+") || upper.contains("EAC3") {
        Some("DDP 5.1".to_string())
    } else if upper.contains("AAC") {
        Some("AAC".to_string())
    } else {
        None
    };

    let (parsed_size_label, parsed_size_bytes) = parse_size_from_text(&combined);
    let size_bytes = parsed_size_bytes.or(hint_size);
    let size_label = parsed_size_label.or_else(|| size_bytes.map(format_bytes_label));

    let display_title = hint_filename
        .clone()
        .or_else(|| {
            title_field
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(String::from)
        })
        .or_else(|| {
            description
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(String::from)
        })
        .or_else(|| {
            name.lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(String::from)
        })
        .unwrap_or_else(|| format!("{quality} · {}", backend.name));

    let quality_pts: i64 = match quality.as_str() {
        "4K" => 1000,
        "1440p" => 750,
        "1080p" => 500,
        "720p" => 250,
        _ => 50,
    };
    let hdr_pts: i64 = match hdr.as_deref() {
        Some("DV + HDR") => 85,
        Some("Dolby Vision") => 78,
        Some("HDR10+") => 72,
        Some("HDR") => 60,
        Some(_) => 50,
        None => 0,
    };
    let codec_pts: i64 = match codec.as_deref() {
        Some("AV1") => 45,
        Some("HEVC") => 40,
        _ => 0,
    };
    let audio_pts: i64 = match audio.as_deref() {
        Some("Atmos") => 40,
        Some("TrueHD") => 32,
        Some("DTS") => 22,
        Some("DDP 5.1") => 16,
        Some("AAC") => 4,
        _ => 0,
    };
    let ten_bit_pts = if upper.contains("10BIT") || upper.contains("10-BIT") || upper.contains("HI10P") {
        14
    } else {
        0
    };
    let master_pts = if upper.contains("BLURAY") || upper.contains("BLU-RAY") {
        18
    } else if upper.contains("WEB-DL") || upper.contains("WEBDL") {
        14
    } else if upper.contains("WEBRIP") {
        4
    } else {
        0
    };

    let (dub_langs, is_multi_audio) = parse_http_dub_languages(&upper);
    let foreign_only_penalty: i64 = if !dub_langs.is_empty()
        && !is_multi_audio
        && !dub_langs.iter().any(|l| l == "English")
        && !upper.contains("ORIGINAL")
    {
        -450
    } else {
        0
    };
    let host_pts = host_reliability_pts(&url);
    let size_penalty: i64 = match size_bytes {
        Some(b) if b > 45 * 1024 * 1024 * 1024 => -140,
        Some(b) if b > 30 * 1024 * 1024 * 1024 => -85,
        _ => 0,
    } + if upper.contains("REMUX") { -35 } else { 0 };

    let score = quality_pts
        + hdr_pts
        + codec_pts
        + audio_pts
        + ten_bit_pts
        + master_pts
        + host_pts
        + size_penalty
        + foreign_only_penalty;
    let is_mp4 = hint_filename
        .as_deref()
        .map(|f| f.to_ascii_lowercase().ends_with(".mp4"))
        .unwrap_or_else(|| url.to_ascii_lowercase().contains(".mp4"));
    let is_browser_friendly = is_mp4 && hdr.is_none() && codec.as_deref() != Some("HEVC");

    Some(StreamSource {
        id: format!("http:{}:{idx}", backend.id),
        info_hash: String::new(),
        file_idx: None,
        title: display_title,
        provider: backend.name.clone(),
        quality,
        hdr,
        codec,
        audio,
        size_label,
        size_bytes,
        seeders: 0,
        filename: hint_filename,
        score,
        is_browser_friendly,
        trackers: Vec::new(),
        direct_url: Some(url),
        is_debrid_cached: false,
        debrid_provider: None,
        dub_langs,
        is_multi_audio,
        release_group: None,
        http_headers,
        is_http_cdn: true,
        http_backend_name: Some(backend.name.clone()),
        http_backend_priority: Some(priority),
    })
}

#[allow(clippy::too_many_arguments)]
async fn resolve_http_streams_inner(
    client: &Client,
    backends: &[HttpBackendConfig],
    media_type: &str,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
    allow_loopback: bool,
    run_preflight: bool,
) -> Vec<StreamSource> {
    let (stremio_type, stream_id) = if media_type == "tv" || media_type == "series" {
        let s = season.unwrap_or(1);
        let e = episode.unwrap_or(1);
        ("series", format!("{imdb_id}:{s}:{e}"))
    } else {
        ("movie", imdb_id.to_string())
    };

    let tasks = backends
        .iter()
        .enumerate()
        .filter(|(_, backend)| backend.enabled && !is_native_backend_url(&backend.url))
        .map(|(priority, backend)| {
            let stremio_type = stremio_type.to_string();
            let stream_id = stream_id.clone();
            async move {
                let Ok(base) = normalize_addon_base_url_inner(&backend.url, allow_loopback) else {
                    return Vec::new();
                };
                let req_url = format!("{base}/stream/{stremio_type}/{stream_id}.json");
                let fetch_fut = async {
                    let resp = client.get(&req_url).send().await.ok()?;
                    if !resp.status().is_success() {
                        return None;
                    }
                    resp.json::<StremioStreamResponse>().await.ok()
                };

                match tokio::time::timeout(
                    Duration::from_millis(HTTP_ADDON_TIMEOUT_MS),
                    fetch_fut,
                )
                .await
                {
                    Ok(Some(payload)) => payload
                        .streams
                        .into_iter()
                        .enumerate()
                        .filter_map(|(idx, raw)| {
                            parse_http_stream_entry(raw, backend, priority, idx, allow_loopback)
                        })
                        .collect(),
                    _ => Vec::new(),
                }
            }
        });

    let mut out: Vec<StreamSource> = join_all(tasks).await.into_iter().flatten().collect();
    out.sort_by(|a, b| {
        a.http_backend_priority
            .unwrap_or(usize::MAX)
            .cmp(&b.http_backend_priority.unwrap_or(usize::MAX))
            .then_with(|| b.score.cmp(&a.score))
    });
    if !allow_loopback && run_preflight {
        out = preflight_http_streams(client, out).await;
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProbeVerdict {
    Alive,
    Dead,
    TimedOut,
}

fn url_host_key(raw_url: &str) -> Option<String> {
    let host = Url::parse(raw_url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))?;
    if host == "workers.dev" || host.ends_with(".workers.dev") {
        Some("workers.dev".to_owned())
    } else {
        Some(host)
    }
}

#[cfg(test)]
fn select_preflight_candidates(streams: &[StreamSource]) -> Vec<(String, Vec<(String, String)>)> {
    select_preflight_candidates_with_limit(streams, HTTP_PREFLIGHT_MAX_URLS)
}

fn select_preflight_candidates_with_limit(
    streams: &[StreamSource],
    max_urls: usize,
) -> Vec<(String, Vec<(String, String)>)> {
    let mut picked: Vec<(String, Vec<(String, String)>)> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();

    // First guarantee every active backend priority gets up to 2 probes so lower-ranked
    // Native CDN routes are never starved by top Stremio addons returning 50+ streams.
    let mut per_backend_counts: HashMap<Option<usize>, usize> = HashMap::new();
    for src in streams {
        let Some(url) = src.direct_url.as_ref() else {
            continue;
        };
        let entry = per_backend_counts.entry(src.http_backend_priority).or_insert(0);
        if *entry >= 2 {
            continue;
        }
        if seen_urls.insert(url.clone()) {
            picked.push((url.clone(), src.http_headers.clone()));
            *entry += 1;
            if picked.len() >= max_urls {
                return picked;
            }
        }
    }

    // Balance remaining probes across 4K, 1440p, 1080p, and 720p/other so every tier gets verified.
    let quotas: [(&str, usize); 4] = [("4K", 10), ("1440p", 4), ("1080p", 10), ("720p", 6)];
    for (tier, limit) in quotas {
        let mut count = 0;
        for src in streams.iter().filter(|s| s.quality == tier) {
            let Some(url) = src.direct_url.as_ref() else {
                continue;
            };
            if seen_urls.insert(url.clone()) {
                picked.push((url.clone(), src.http_headers.clone()));
                count += 1;
                if count >= limit || picked.len() >= max_urls {
                    break;
                }
            }
        }
        if picked.len() >= max_urls {
            break;
        }
    }
    if picked.len() < max_urls {
        for src in streams {
            let Some(url) = src.direct_url.as_ref() else {
                continue;
            };
            if seen_urls.insert(url.clone()) {
                picked.push((url.clone(), src.http_headers.clone()));
                if picked.len() >= max_urls {
                    break;
                }
            }
        }
    }
    picked
}

async fn probe_single_stream_url(
    client: &Client,
    url: &str,
    headers: &[(String, String)],
) -> ProbeVerdict {
    probe_single_stream_url_with_timeout(client, url, headers, HTTP_PREFLIGHT_TIMEOUT_MS).await
}

async fn probe_single_stream_url_with_timeout(
    client: &Client,
    url: &str,
    headers: &[(String, String)],
    timeout_ms: u64,
) -> ProbeVerdict {
    let mut req_headers = HeaderMap::new();
    req_headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));
    for (k, v) in headers {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            req_headers.insert(name, val);
        }
    }

    let fut = client.get(url).headers(req_headers).send();
    match tokio::time::timeout(Duration::from_millis(timeout_ms), fut).await {
        Ok(Ok(resp)) => {
            let code = resp.status().as_u16();
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_html =
                content_type.contains("text/html") || content_type.contains("application/xhtml");
            if (resp.status().is_success() || code == 206) && !is_html {
                ProbeVerdict::Alive
            } else {
                ProbeVerdict::Dead
            }
        }
        Ok(Err(err)) => {
            if err.is_timeout() || err.is_connect() {
                ProbeVerdict::TimedOut
            } else {
                ProbeVerdict::Dead
            }
        }
        Err(_) => ProbeVerdict::TimedOut,
    }
}

/// Probes a single direct HTTP/CDN URL with `Range: bytes=0-0` (`2.4s` timeout),
/// returning `true` when it responds `200`/`206` with a non-HTML content type.
pub async fn verify_http_stream_url(
    client: &Client,
    url: &str,
    headers: &[(String, String)],
) -> bool {
    probe_single_stream_url(client, url, headers).await == ProbeVerdict::Alive
}

/// Probes top candidate direct HTTP/CDN URLs in parallel (`Range: bytes=0-0`, `2.4s` max)
/// to strip dead `403`/`404`/HTML responses and drop blocked/timed-out proxy hosts (e.g.
/// `*.workers.dev`) whenever working HTTP/CDN streams exist.
pub async fn preflight_http_streams(
    client: &Client,
    streams: Vec<StreamSource>,
) -> Vec<StreamSource> {
    preflight_http_streams_with_budget(
        client,
        streams,
        HTTP_PREFLIGHT_TIMEOUT_MS,
        HTTP_PREFLIGHT_MAX_URLS,
        true,
    )
    .await
}

/// Budgeted variant of [`preflight_http_streams`] for interactive modals where low latency
/// matters more than retrying timed-out hosts.
pub async fn preflight_http_streams_with_budget(
    client: &Client,
    streams: Vec<StreamSource>,
    timeout_ms: u64,
    max_urls: usize,
    allow_retry: bool,
) -> Vec<StreamSource> {
    if streams.is_empty() || max_urls == 0 {
        return streams;
    }
    let candidates = select_preflight_candidates_with_limit(&streams, max_urls);
    if candidates.is_empty() {
        return streams;
    }

    let results = join_all(candidates.iter().map(|(url, headers)| async move {
        let verdict = probe_single_stream_url_with_timeout(client, url, headers, timeout_ms).await;
        (url.clone(), headers.clone(), verdict)
    }))
    .await;

    let mut verdicts: HashMap<String, ProbeVerdict> = HashMap::new();
    let mut retry_list: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for (url, headers, verdict) in results {
        if allow_retry && verdict == ProbeVerdict::TimedOut {
            retry_list.push((url, headers));
        } else {
            verdicts.insert(url, verdict);
        }
    }

    // Retry timed-out probes once before marking their host unreachable so a single network blip
    // does not intermittently drop all 4K streams from a host on reopen.
    if allow_retry && !retry_list.is_empty() {
        let retry_results = join_all(retry_list.into_iter().map(|(url, headers)| async move {
            let verdict =
                probe_single_stream_url_with_timeout(client, &url, &headers, timeout_ms).await;
            (url, verdict)
        }))
        .await;
        for (url, verdict) in retry_results {
            verdicts.insert(url, verdict);
        }
    }

    let mut timed_out_hosts: HashSet<String> = HashSet::new();
    let mut any_alive = false;
    for (url, verdict) in &verdicts {
        match *verdict {
            ProbeVerdict::Alive => any_alive = true,
            ProbeVerdict::TimedOut => {
                if let Some(host) = url_host_key(url) {
                    timed_out_hosts.insert(host);
                }
            }
            ProbeVerdict::Dead => {}
        }
    }

    let total_in = streams.len();
    let probed_count = verdicts.len();
    let out: Vec<StreamSource> = streams
        .into_iter()
        .filter(|src| {
            let Some(url) = src.direct_url.as_deref() else {
                return true;
            };
            match verdicts.get(url).copied() {
                Some(ProbeVerdict::Dead) => false,
                Some(ProbeVerdict::TimedOut) => !any_alive,
                Some(ProbeVerdict::Alive) => true,
                None => !(any_alive
                    && url_host_key(url).is_some_and(|h| timed_out_hosts.contains(&h))),
            }
        })
        .collect();
    tracing::info!(
        input = total_in,
        probed = probed_count,
        kept = out.len(),
        any_alive,
        timed_out_hosts = ?timed_out_hosts,
        "HTTP/CDN preflight finished"
    );
    out
}

pub async fn resolve_http_streams(
    client: &Client,
    backends: &[HttpBackendConfig],
    media_type: &str,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<StreamSource> {
    resolve_http_streams_inner(
        client,
        backends,
        media_type,
        imdb_id,
        season,
        episode,
        false,
        true,
    )
    .await
}

/// Resolves Stremio HTTP addon streams without running preflight yet (used when combining
/// with native CDN streams before executing a single unified preflight pass).
pub async fn resolve_http_streams_unfiltered(
    client: &Client,
    backends: &[HttpBackendConfig],
    media_type: &str,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<StreamSource> {
    resolve_http_streams_inner(
        client,
        backends,
        media_type,
        imdb_id,
        season,
        episode,
        false,
        false,
    )
    .await
}

fn is_4k_hdr_debrid(src: &StreamSource) -> bool {
    !src.is_http_cdn && src.is_debrid_cached && src.quality == "4K" && src.hdr.is_some()
}

/// Merges HTTP/CDN streams with existing Debrid/P2P streams according to `use_cdn_first` and
/// `prefer_4k_debrid_over_http`:
/// - `use_cdn_first == false`: `Debrid → P2P → HTTP/CDN` (HTTP/CDN acts strictly as backup)
/// - `use_cdn_first == true, prefer_4k_debrid_over_http == false`:
///   `HTTP #1 → HTTP #2 → HTTP #3 → Debrid → Torrentio P2P`
/// - `use_cdn_first == true, prefer_4k_debrid_over_http == true`:
///   `4K HDR Debrid → HTTP #1 → HTTP #2 → HTTP #3 → other Debrid → Torrentio P2P`
pub fn merge_and_sort_streams_with_prefs(
    http_streams: Vec<StreamSource>,
    existing_streams: Vec<StreamSource>,
    use_cdn_first: bool,
    prefer_4k_debrid_over_http: bool,
) -> Vec<StreamSource> {
    let mut combined = Vec::with_capacity(http_streams.len() + existing_streams.len());
    combined.extend(http_streams);
    combined.extend(existing_streams);

    let tier_of = |src: &StreamSource| -> u8 {
        if !use_cdn_first {
            if src.is_debrid_cached {
                0
            } else if !src.is_http_cdn {
                1
            } else {
                2
            }
        } else if prefer_4k_debrid_over_http {
            if is_4k_hdr_debrid(src) {
                0
            } else if src.is_http_cdn {
                1
            } else if src.is_debrid_cached {
                2
            } else {
                3
            }
        } else if src.is_http_cdn {
            0
        } else if src.is_debrid_cached {
            1
        } else {
            2
        }
    };

    combined.sort_by(|a, b| {
        tier_of(a)
            .cmp(&tier_of(b))
            .then_with(|| {
                if a.is_http_cdn && b.is_http_cdn {
                    a.http_backend_priority
                        .unwrap_or(usize::MAX)
                        .cmp(&b.http_backend_priority.unwrap_or(usize::MAX))
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| b.seeders.cmp(&a.seeders))
    });

    combined
}

/// Backward-compatible alias assuming `use_cdn_first == true`.
pub fn merge_and_sort_streams(
    http_streams: Vec<StreamSource>,
    existing_streams: Vec<StreamSource>,
    prefer_4k_debrid_over_http: bool,
) -> Vec<StreamSource> {
    merge_and_sort_streams_with_prefs(
        http_streams,
        existing_streams,
        true,
        prefer_4k_debrid_over_http,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{Json, Router, routing::get};
    use serde_json::json;

    #[test]
    fn normalize_addon_base_url_strips_manifest_and_blocks_ssrf() {
        assert_eq!(
            normalize_addon_base_url("  https://addon.example.com/manifest.json  ").unwrap(),
            "https://addon.example.com"
        );
        assert_eq!(
            normalize_addon_base_url("https://aiostreams.example.com/cfg/token/MANIFEST.JSON/")
                .unwrap(),
            "https://aiostreams.example.com/cfg/token"
        );
        assert_eq!(
            normalize_addon_base_url("http://nuvio.example.org///").unwrap(),
            "http://nuvio.example.org"
        );

        // SSRF & non-HTTP schemes must be rejected in production
        assert!(normalize_addon_base_url("file:///etc/passwd").is_err());
        assert!(normalize_addon_base_url("ftp://example.com/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://127.0.0.1:4242/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://localhost:4242/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://[::1]:4242/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://0.0.0.0:4242/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://192.168.1.1/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://10.0.0.5/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://172.16.0.1/manifest.json").is_err());
        assert!(normalize_addon_base_url("http://169.254.169.254/latest/meta-data").is_err());
    }

    #[test]
    fn parses_stremio_http_stream_with_proxy_headers_and_scores_quality() {
        let backend = HttpBackendConfig {
            id: "nuvio-1".to_string(),
            name: "Nuvio Streams".to_string(),
            url: "https://nuvio.example.com".to_string(),
            kind: "Nuvio".to_string(),
            enabled: true,
        };
        let payload: StremioStreamResponse = serde_json::from_value(json!({
            "streams": [
                {
                    "name": "Nuvio 4K",
                    "title": "Dune.Part.Two.2024.2160p.WEB-DL.DV.HDR10+.HEVC.Atmos.mkv\n💾 14.5 GB",
                    "url": "https://cdn.example.com/stream/dune-4k.mkv",
                    "behaviorHints": {
                        "filename": "Dune.Part.Two.2024.2160p.WEB-DL.DV.HDR10+.HEVC.Atmos.mkv",
                        "proxyHeaders": {
                            "request": {
                                "Referer": "https://origin.example.com/",
                                "User-Agent": "VelvetTest/1.0"
                            }
                        }
                    }
                },
                {
                    "name": "Bad Loopback",
                    "title": "Should be skipped",
                    "url": "http://127.0.0.1:4242/secret"
                },
                {
                    "name": "Bad Scheme",
                    "title": "Should be skipped",
                    "url": "file:///C:/Windows/win.ini"
                }
            ]
        }))
        .unwrap();

        let parsed: Vec<StreamSource> = payload
            .streams
            .into_iter()
            .enumerate()
            .filter_map(|(i, raw)| parse_http_stream_entry(raw, &backend, 0, i, false))
            .collect();

        assert_eq!(parsed.len(), 1);
        let src = &parsed[0];
        assert!(src.is_http_cdn);
        assert_eq!(src.http_backend_name.as_deref(), Some("Nuvio Streams"));
        assert_eq!(src.http_backend_priority, Some(0));
        assert_eq!(
            src.direct_url.as_deref(),
            Some("https://cdn.example.com/stream/dune-4k.mkv")
        );
        assert_eq!(src.quality, "4K");
        assert_eq!(src.hdr.as_deref(), Some("DV + HDR"));
        assert_eq!(src.codec.as_deref(), Some("HEVC"));
        assert_eq!(src.audio.as_deref(), Some("Atmos"));
        assert_eq!(src.size_label.as_deref(), Some("14.5 GB"));
        assert!(src.size_bytes.unwrap() > 14 * 1024 * 1024 * 1024);
        assert!(src.score > 1150);
        assert_eq!(
            src.http_headers,
            vec![
                ("Referer".to_string(), "https://origin.example.com/".to_string()),
                ("User-Agent".to_string(), "VelvetTest/1.0".to_string()),
            ]
        );
    }

    #[tokio::test]
    async fn parallel_http_resolution_survives_hanging_backend_and_tests_manifest() {
        let app = Router::new()
            .route(
                "/slow/manifest.json",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(15)).await;
                    Json(json!({"name": "Slow", "resources": ["stream"]}))
                }),
            )
            .route(
                "/slow/stream/movie/{id}",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(15)).await;
                    Json(json!({"streams": []}))
                }),
            )
            .route(
                "/fast/manifest.json",
                get(|| async {
                    Json(json!({
                        "id": "org.aiostreams.addon",
                        "name": "Fast AIOStreams",
                        "resources": [
                            {"name": "stream", "types": ["movie", "series"]}
                        ]
                    }))
                }),
            )
            .route(
                "/fast/stream/movie/{id}",
                get(|| async {
                    Json(json!({
                        "streams": [
                            {
                                "name": "Fast CDN",
                                "description": "Movie.2025.1080p.WEB-DL.HEVC.AAC 2.4 GB",
                                "url": "http://127.0.0.1:9999/fast.mp4",
                                "behaviorHints": {
                                    "proxyHeaders": {
                                        "request": { "X-Token": "abc123" }
                                    }
                                }
                            }
                        ]
                    }))
                }),
            );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let client = Client::new();
        let fast_url = format!("http://{addr}/fast/manifest.json");
        let probe = test_http_backend_inner(&client, &fast_url, true).await;
        assert!(probe.ok, "probe error: {:?}", probe.error);
        assert_eq!(probe.name, "Fast AIOStreams");
        assert_eq!(probe.kind, "AIOStreams");

        let backends = vec![
            HttpBackendConfig {
                id: "slow".to_string(),
                name: "Hanging #1".to_string(),
                url: format!("http://{addr}/slow"),
                kind: "Custom".to_string(),
                enabled: true,
            },
            HttpBackendConfig {
                id: "fast".to_string(),
                name: "Healthy #2".to_string(),
                url: format!("http://{addr}/fast/manifest.json"),
                kind: "AIOStreams".to_string(),
                enabled: true,
            },
        ];

        let started = Instant::now();
        let streams = resolve_http_streams_inner(
            &client,
            &backends,
            "movie",
            "tt1234567",
            None,
            None,
            true,
            true,
        )
        .await;
        let elapsed = started.elapsed();

        server.abort();

        assert!(
            elapsed < Duration::from_millis(HTTP_ADDON_TIMEOUT_MS + 1_500),
            "parallel timeout should finish near {}ms, took {:?}",
            HTTP_ADDON_TIMEOUT_MS,
            elapsed
        );
        assert_eq!(streams.len(), 1);
        assert_eq!(streams[0].http_backend_name.as_deref(), Some("Healthy #2"));
        assert_eq!(streams[0].http_backend_priority, Some(1));
        assert_eq!(streams[0].quality, "1080p");
        assert_eq!(
            streams[0].http_headers,
            vec![("X-Token".to_string(), "abc123".to_string())]
        );
    }

    #[test]
    fn merge_and_sort_streams_respects_priority_ladder_and_4k_debrid_preference() {
        let http_p2_4k = StreamSource {
            id: "http-2-4k".to_string(),
            quality: "4K".to_string(),
            score: 1150,
            is_http_cdn: true,
            http_backend_name: Some("Backend #2".to_string()),
            http_backend_priority: Some(1),
            ..Default::default()
        };
        let http_p1_1080 = StreamSource {
            id: "http-1-1080".to_string(),
            quality: "1080p".to_string(),
            score: 540,
            is_http_cdn: true,
            http_backend_name: Some("Backend #1".to_string()),
            http_backend_priority: Some(0),
            ..Default::default()
        };
        let debrid_4k_hdr = StreamSource {
            id: "debrid-4k-hdr".to_string(),
            quality: "4K".to_string(),
            hdr: Some("DV + HDR".to_string()),
            score: 2100,
            is_debrid_cached: true,
            ..Default::default()
        };
        let debrid_1080 = StreamSource {
            id: "debrid-1080".to_string(),
            quality: "1080p".to_string(),
            score: 1600,
            is_debrid_cached: true,
            ..Default::default()
        };
        let p2p_4k = StreamSource {
            id: "p2p-4k".to_string(),
            quality: "4K".to_string(),
            score: 1200,
            seeders: 250,
            ..Default::default()
        };

        // Default: HTTP #1 -> HTTP #2 -> Debrid -> P2P
        let default_order = merge_and_sort_streams(
            vec![http_p2_4k.clone(), http_p1_1080.clone()],
            vec![p2p_4k.clone(), debrid_1080.clone(), debrid_4k_hdr.clone()],
            false,
        );
        let default_ids: Vec<&str> = default_order.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            default_ids,
            vec!["http-1-1080", "http-2-4k", "debrid-4k-hdr", "debrid-1080", "p2p-4k"]
        );

        // prefer_4k_debrid_over_http = true: 4K HDR Debrid -> HTTP #1 -> HTTP #2 -> other Debrid -> P2P
        let debrid_first = merge_and_sort_streams(
            vec![http_p2_4k.clone(), http_p1_1080.clone()],
            vec![p2p_4k.clone(), debrid_1080.clone(), debrid_4k_hdr.clone()],
            true,
        );
        let debrid_first_ids: Vec<&str> = debrid_first.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            debrid_first_ids,
            vec!["debrid-4k-hdr", "http-1-1080", "http-2-4k", "debrid-1080", "p2p-4k"]
        );

        // use_cdn_first = false: Debrid -> P2P -> HTTP #1 -> HTTP #2
        let p2p_first = merge_and_sort_streams_with_prefs(
            vec![http_p2_4k, http_p1_1080],
            vec![p2p_4k, debrid_1080, debrid_4k_hdr],
            false,
            false,
        );
        let p2p_first_ids: Vec<&str> = p2p_first.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            p2p_first_ids,
            vec!["debrid-4k-hdr", "debrid-1080", "p2p-4k", "http-1-1080", "http-2-4k"]
        );
    }

    #[test]
    fn builtin_http_backends_merge_dedup_and_filter_html_lockers() {
        let builtins = builtin_http_backends();
        assert!(builtins.len() >= 3);
        assert!(builtins.iter().all(|b| {
            normalize_addon_base_url(&b.url).is_ok()
                && if b.id == "native-soapertv" || b.id == "native-vixsrc" {
                    !b.enabled
                } else {
                    b.enabled
                }
        }));

        let mut list = vec![HttpBackendConfig {
            id: "custom-plavio".to_string(),
            name: "My Plavio".to_string(),
            url: format!("{}/manifest.json", builtins[0].url),
            kind: "Stremio HTTP".to_string(),
            enabled: true,
        }];
        let added = merge_builtin_http_backends(&mut list);
        assert_eq!(added, builtins.len() - 1);
        assert_eq!(list.len(), builtins.len());
        assert_eq!(list[0].id, "custom-plavio");

        // HTML locker URL must be filtered while direct pixeldrain/R2 links pass and parse langs.
        let hdhub = &builtins[1];
        let locker_raw = StremioHttpStream {
            url: Some("https://hubdrive.blog/file/47594547667".to_string()),
            name: Some("4KHDHub 4K".to_string()),
            title: None,
            description: None,
            behavior_hints: None,
        };
        assert!(parse_http_stream_entry(locker_raw, hdhub, 1, 0, false).is_none());

        let direct_raw = StremioHttpStream {
            url: Some("https://pixeldrain.dev/api/file/AfTp464t?download".to_string()),
            name: Some("MoviesHunt 2160p".to_string()),
            title: Some("Hindi, English · 4.9 GB".to_string()),
            description: None,
            behavior_hints: None,
        };
        let parsed = parse_http_stream_entry(direct_raw, hdhub, 1, 1, false).unwrap();
        assert_eq!(parsed.quality, "4K");
        assert!(parsed.is_multi_audio);
        assert!(parsed.dub_langs.contains(&"English".to_string()));
    }

    #[tokio::test]
    async fn preflight_http_streams_drops_dead_and_timed_out_urls_when_alive_exist() {
        let app = Router::new()
            .route(
                "/alive.mkv",
                get(|| async {
                    (
                        axum::http::StatusCode::PARTIAL_CONTENT,
                        [(axum::http::header::CONTENT_TYPE, "video/x-matroska")],
                        "x",
                    )
                }),
            )
            .route(
                "/forbidden.mkv",
                get(|| async { (axum::http::StatusCode::FORBIDDEN, "NotEntitled") }),
            )
            .route(
                "/locker.mkv",
                get(|| async {
                    (
                        axum::http::StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
                        "<html>Wait</html>",
                    )
                }),
            )
            .route(
                "/hang.mkv",
                get(|| async {
                    tokio::time::sleep(Duration::from_secs(6)).await;
                    "slow"
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let make = |id: &str, path: &str, quality: &str| StreamSource {
            id: id.to_string(),
            info_hash: String::new(),
            file_idx: None,
            title: id.to_string(),
            provider: "HdHub".to_string(),
            quality: quality.to_string(),
            hdr: None,
            codec: None,
            audio: None,
            size_label: None,
            size_bytes: None,
            seeders: 0,
            filename: None,
            score: 500,
            is_browser_friendly: false,
            trackers: Vec::new(),
            direct_url: Some(format!("http://{addr}{path}")),
            is_debrid_cached: false,
            debrid_provider: None,
            dub_langs: Vec::new(),
            is_multi_audio: false,
            release_group: None,
            http_headers: Vec::new(),
            is_http_cdn: true,
            http_backend_name: Some("HdHub".to_string()),
            http_backend_priority: Some(0),
        };

        let streams = vec![
            make("dead-403", "/forbidden.mkv", "4K"),
            make("dead-html", "/locker.mkv", "4K"),
            make("hung-4k", "/hang.mkv", "4K"),
            make("alive-1080", "/alive.mkv", "1080p"),
        ];
        let client = Client::new();
        let verified = preflight_http_streams(&client, streams).await;
        let ids: Vec<&str> = verified.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["alive-1080"]);
    }

    #[test]
    fn native_scheme_defaults_and_interleaving_work() {
        assert!(is_native_backend_url("native://4khdhub"));
        assert!(is_native_backend_url("native://VixSrc/"));
        assert!(!is_native_backend_url("native://unknown-route"));
        assert!(!is_native_backend_url("https://hd.plavio.site/local"));
        assert_eq!(
            normalize_addon_base_url("native://4khdhub").unwrap(),
            "native://4khdhub"
        );
        assert!(normalize_addon_base_url("native://nope").is_err());

        let builtins = builtin_http_backends();
        let native: Vec<&HttpBackendConfig> = builtins
            .iter()
            .filter(|b| is_native_backend_url(&b.url))
            .collect();
        assert_eq!(native.len(), 6);
        for b in &native {
            if b.id == "native-soapertv" || b.id == "native-vixsrc" {
                assert!(!b.enabled, "{} should default disabled", b.id);
            } else {
                assert!(b.enabled, "{} should default enabled", b.id);
            }
            assert_eq!(b.kind, "Native CDN");
        }

        let make_src = |id: &str, prio: usize, name: &str| StreamSource {
            id: id.to_string(),
            info_hash: String::new(),
            file_idx: None,
            title: id.to_string(),
            provider: name.to_string(),
            quality: "1080p".to_string(),
            hdr: None,
            codec: None,
            audio: None,
            size_label: None,
            size_bytes: None,
            seeders: 0,
            filename: None,
            score: 700,
            is_browser_friendly: true,
            trackers: Vec::new(),
            direct_url: Some(format!("https://cdn.example/{id}.mkv")),
            is_debrid_cached: false,
            debrid_provider: None,
            dub_langs: Vec::new(),
            is_multi_audio: false,
            release_group: None,
            http_headers: Vec::new(),
            is_http_cdn: true,
            http_backend_name: Some(name.to_string()),
            http_backend_priority: Some(prio),
        };
        let merged = merge_and_sort_streams_with_prefs(
            vec![
                make_src("addon-low", 2, "Addon"),
                make_src("native-mid", 1, "4KHDHub"),
                make_src("addon-top", 0, "PlavioHD"),
            ],
            Vec::new(),
            true,
            false,
        );
        let ids: Vec<&str> = merged.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["addon-top", "native-mid", "addon-low"]);
    }

    #[test]
    fn url_host_key_collapses_workers_dev_and_preflight_covers_native_backends() {
        assert_eq!(
            url_host_key("https://lucky-glade.jehopet198.workers.dev/foo/bar.mkv").as_deref(),
            Some("workers.dev")
        );
        assert_eq!(
            url_host_key("https://dl.amazonserver.workers.dev/foo.mkv").as_deref(),
            Some("workers.dev")
        );
        assert_eq!(
            url_host_key("https://abc.r2.cloudflarestorage.com/hub/123").as_deref(),
            Some("abc.r2.cloudflarestorage.com")
        );

        let mut streams = Vec::new();
        for i in 0..40 {
            streams.push(StreamSource {
                id: format!("top-{i}"),
                info_hash: String::new(),
                file_idx: None,
                title: format!("top-{i}"),
                provider: "PlavioHD".to_string(),
                quality: "4K".to_string(),
                hdr: None,
                codec: None,
                audio: None,
                size_label: None,
                size_bytes: None,
                seeders: 0,
                filename: None,
                score: 900 - i as i64,
                is_browser_friendly: true,
                trackers: Vec::new(),
                direct_url: Some(format!("https://top.example/{i}.mkv")),
                is_debrid_cached: false,
                debrid_provider: None,
                dub_langs: Vec::new(),
                is_multi_audio: false,
                release_group: None,
                http_headers: Vec::new(),
                is_http_cdn: true,
                http_backend_name: Some("PlavioHD".to_string()),
                http_backend_priority: Some(0),
            });
        }
        streams.push(StreamSource {
            id: "native-4k".to_string(),
            info_hash: String::new(),
            file_idx: None,
            title: "native-4k".to_string(),
            provider: "4KHDHub".to_string(),
            quality: "4K".to_string(),
            hdr: None,
            codec: None,
            audio: None,
            size_label: None,
            size_bytes: None,
            seeders: 0,
            filename: None,
            score: 800,
            is_browser_friendly: true,
            trackers: Vec::new(),
            direct_url: Some("https://r2.example/native.mkv".to_string()),
            is_debrid_cached: false,
            debrid_provider: None,
            dub_langs: Vec::new(),
            is_multi_audio: false,
            release_group: None,
            http_headers: Vec::new(),
            is_http_cdn: true,
            http_backend_name: Some("4KHDHub".to_string()),
            http_backend_priority: Some(5),
        });
        let picked = select_preflight_candidates(&streams);
        assert!(picked.iter().any(|(u, _)| u == "https://r2.example/native.mkv"));
    }

    #[tokio::test]
    async fn http_stream_cache_stores_and_retrieves_entries() {
        let key = "movie:tt9999999:0:0";
        let src = StreamSource {
            id: "native:4KHDHub:0".to_string(),
            info_hash: String::new(),
            file_idx: None,
            title: "Test 4K".to_string(),
            provider: "4KHDHub".to_string(),
            quality: "4K".to_string(),
            hdr: None,
            codec: None,
            audio: None,
            size_label: None,
            size_bytes: None,
            seeders: 0,
            filename: None,
            score: 800,
            is_browser_friendly: true,
            trackers: Vec::new(),
            direct_url: Some("https://r2.example/test4k.mkv".to_string()),
            is_debrid_cached: false,
            debrid_provider: None,
            dub_langs: Vec::new(),
            is_multi_audio: false,
            release_group: None,
            http_headers: Vec::new(),
            is_http_cdn: true,
            http_backend_name: Some("4KHDHub".to_string()),
            http_backend_priority: Some(0),
        };
        store_cached_http_streams(key, &[src]).await;
        let cached = cached_http_streams_for_key(key).await;
        assert_eq!(cached.len(), 1);
        assert_eq!(cached[0].quality, "4K");
    }
}
