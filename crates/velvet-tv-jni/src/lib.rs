use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jlong, jstring};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::runtime::Runtime;
use velvet_core::debrid::{DebridConfig, DebridProvider};
use velvet_core::models::{ActiveStreamInfo, AnimeKind, AnimeSeason, MediaItem, RowSource};
use velvet_core::profiles::MaturityLevel;
use velvet_core::{HarborSettings, HttpBackendConfig, VelvetEngine, cache};

/// Default rolling stream cache cap on Android TV (1 GiB).
const DEFAULT_TV_CACHE_BYTES: u64 = 1024 * 1024 * 1024;
const LOW_STORAGE_SLIDING_BYTES: u64 = 768 * 1024 * 1024;
const P2P_START_TIMEOUT: Duration = Duration::from_secs(30);
const P2P_HEADER_WARM_TIMEOUT: Duration = Duration::from_secs(6);
const P2P_HEADER_WARM_BYTES: u64 = 1024 * 1024;
const P2P_TAIL_WARM_BYTES: u64 = 512 * 1024;
const TRAILER_RESOLVE_TIMEOUT: Duration = Duration::from_secs(12);
const TRAILER_HTTP_TIMEOUT: Duration = Duration::from_secs(6);
const LOGO_HTTP_TIMEOUT: Duration = Duration::from_secs(6);
const DETAIL_FETCH_TIMEOUT: Duration = Duration::from_secs(10);
const DETAIL_OPTIONAL_TIMEOUT: Duration = Duration::from_secs(4);
const LOGO_429_RETRY_DELAY: Duration = Duration::from_millis(500);
const LOGO_CONCURRENCY_LIMIT: usize = 8;
const LOGO_NONE_SENTINEL: &str = "__NONE__";
const TMDB_LOGO_BASE: &str = "https://image.tmdb.org/t/p/w500";
const TMDB_POSTER_BASE: &str = "https://image.tmdb.org/t/p/w500";
const TMDB_BACKDROP_BASE: &str = "https://image.tmdb.org/t/p/original";
const VISITOR_DATA_TTL: Duration = Duration::from_secs(30 * 60);
const YT_VISIONOS_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
const YT_ANDROID_UA: &str = "com.google.android.youtube/20.10.38 (Linux; U; Android 11) gzip";
const YT_IOS_UA: &str =
    "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

/// Reliable plain-HTTP TCP trackers prepended on Android TV so P2P peer discovery still works
/// on NAT/emulator environments where UDP trackers or DHT packets are dropped.
/// NEVER include `https://` trackers here: `librqbit 9.1` uses `reqwest 0.13` with
/// `rustls-platform-verifier`, which panics with SIGABRT on Android without its Java verifier AAR.
const TV_HTTP_TRACKERS: &[&str] = &[
    "http://tracker.opentrackr.org:1337/announce",
    "http://tracker.renfei.net:8080/announce",
    "http://bt1.archive.org:6969/announce",
    "http://tracker.mywaifu.best:6969/announce",
];

macro_rules! jlog_info {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "android")]
        log::info!($($arg)*);
        #[cfg(not(target_os = "android"))]
        tracing::info!($($arg)*);
    }};
}

macro_rules! jlog_warn {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "android")]
        log::warn!($($arg)*);
        #[cfg(not(target_os = "android"))]
        tracing::warn!($($arg)*);
    }};
}

macro_rules! jlog_error {
    ($($arg:tt)*) => {{
        #[cfg(target_os = "android")]
        log::error!($($arg)*);
        #[cfg(not(target_os = "android"))]
        tracing::error!($($arg)*);
    }};
}

fn default_tv_harbor_settings() -> HarborSettings {
    HarborSettings {
        http_streams_enabled: true,
        use_cdn_first: true,
        http_auto_sort_by_latency: true,
        exclude_cam_ts: true,
        prefer_hdr: true,
        prefer_4k_debrid_over_http: false,
        http_backends: velvet_core::builtin_http_backends(),
        ..HarborSettings::default()
    }
}

struct TvState {
    engine: Arc<VelvetEngine>,
    cache_root: PathBuf,
    streams_dir: PathBuf,
    harbor: HarborSettings,
    preferred_audio_lang: Option<String>,
    debrid_cfg: Option<DebridConfig>,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static STATE: OnceLock<Mutex<Option<TvState>>> = OnceLock::new();
static YT_VISITOR_DATA: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
static LOGO_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
static LOGO_SEMAPHORE: OnceLock<tokio::sync::Semaphore> = OnceLock::new();

fn runtime() -> anyhow::Result<&'static Runtime> {
    if let Some(rt) = RUNTIME.get() {
        return Ok(rt);
    }
    let built = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_name("velvet-tv-rt")
        .build()?;
    let _ = RUNTIME.set(built);
    Ok(RUNTIME.get().expect("runtime initialized"))
}

fn state_slot() -> &'static Mutex<Option<TvState>> {
    STATE.get_or_init(|| Mutex::new(None))
}

fn visitor_data_slot() -> &'static Mutex<Option<(String, Instant)>> {
    YT_VISITOR_DATA.get_or_init(|| Mutex::new(None))
}

fn logo_cache_slot() -> &'static Mutex<HashMap<String, Option<String>>> {
    LOGO_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn logo_semaphore() -> &'static tokio::sync::Semaphore {
    LOGO_SEMAPHORE.get_or_init(|| tokio::sync::Semaphore::new(LOGO_CONCURRENCY_LIMIT))
}

fn normalize_app_lang(raw: &str) -> String {
    let base = raw
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("en")
        .to_ascii_lowercase();
    if base.len() == 2 && base.chars().all(|c| c.is_ascii_alphabetic()) {
        base
    } else {
        "en".to_string()
    }
}

fn get_state_with_tmdb_ctx() -> anyhow::Result<(Arc<VelvetEngine>, String, String)> {
    let guard = state_slot()
        .lock()
        .map_err(|_| anyhow::anyhow!("TV engine state mutex poisoned"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("VelvetEngine not initialized"))?;
    let lang = normalize_app_lang(&state.harbor.app_language);
    Ok((Arc::clone(&state.engine), state.harbor.tmdb_api_key.clone(), lang))
}

fn get_state() -> anyhow::Result<(Arc<VelvetEngine>, PathBuf)> {
    let guard = state_slot()
        .lock()
        .map_err(|_| anyhow::anyhow!("TV engine state mutex poisoned"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("VelvetEngine not initialized"))?;
    Ok((Arc::clone(&state.engine), state.streams_dir.clone()))
}

fn get_cache_root() -> anyhow::Result<PathBuf> {
    let guard = state_slot()
        .lock()
        .map_err(|_| anyhow::anyhow!("TV engine state mutex poisoned"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("VelvetEngine not initialized"))?;
    Ok(state.cache_root.clone())
}

struct ResolveContext {
    engine: Arc<VelvetEngine>,
    harbor: HarborSettings,
    preferred_audio_lang: Option<String>,
    debrid_cfg: Option<DebridConfig>,
}

fn get_resolve_context() -> anyhow::Result<ResolveContext> {
    let guard = state_slot()
        .lock()
        .map_err(|_| anyhow::anyhow!("TV engine state mutex poisoned"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("VelvetEngine not initialized"))?;
    Ok(ResolveContext {
        engine: Arc::clone(&state.engine),
        harbor: state.harbor.clone(),
        preferred_audio_lang: state.preferred_audio_lang.clone(),
        debrid_cfg: state.debrid_cfg.clone(),
    })
}

fn init_logging() {
    #[cfg(target_os = "android")]
    {
        android_logger::init_once(
            android_logger::Config::default()
                .with_tag("VelvetNativeJni")
                .with_max_level(log::LevelFilter::Info),
        );
    }
}

fn jstring_to_rust(env: &mut JNIEnv, input: &JString) -> anyhow::Result<String> {
    if input.is_null() {
        return Ok(String::new());
    }
    Ok(env.get_string(input)?.into())
}

fn to_jstring(env: &mut JNIEnv, value: &str) -> jstring {
    match env.new_string(value) {
        Ok(s) => s.into_raw(),
        Err(err) => {
            jlog_error!("JNI new_string failed: {err}");
            std::ptr::null_mut()
        }
    }
}

fn throw_io_exception(env: &mut JNIEnv, msg: &str) -> jstring {
    jlog_error!("VelvetTV JNI error: {msg}");
    let _ = env.throw_new("java/io/IOException", msg);
    std::ptr::null_mut()
}

fn run_json<T, F>(env: &mut JNIEnv, f: F) -> jstring
where
    T: serde::Serialize,
    F: std::future::Future<Output = anyhow::Result<T>>,
{
    let rt = match runtime() {
        Ok(rt) => rt,
        Err(err) => return throw_io_exception(env, &err.to_string()),
    };
    match rt.block_on(f) {
        Ok(val) => match serde_json::to_string(&val) {
            Ok(json) => to_jstring(env, &json),
            Err(err) => throw_io_exception(env, &format!("JSON serialize failed: {err}")),
        },
        Err(err) => throw_io_exception(env, &format!("{err:#}")),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartStreamRequestDto {
    info_hash: String,
    #[serde(default)]
    file_idx: Option<usize>,
    #[serde(default)]
    trackers: Vec<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    is_debrid_cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResolvedTrailerDto {
    url: String,
    user_agent: String,
    is_hls: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TvHttpBackendDto {
    id: String,
    name: String,
    url: String,
    kind: String,
    enabled: Option<bool>,
}

impl TvHttpBackendDto {
    fn into_config(self, idx: usize) -> Option<HttpBackendConfig> {
        let url = self.url.trim();
        if url.is_empty() {
            return None;
        }
        let id = if self.id.trim().is_empty() {
            let slug: String = self
                .name
                .trim()
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let slug = slug.trim_matches('-');
            if slug.is_empty() {
                format!("tv-backend-{idx}")
            } else {
                format!("tv-{slug}")
            }
        } else {
            self.id.trim().to_owned()
        };
        let name = if self.name.trim().is_empty() {
            id.clone()
        } else {
            self.name.trim().to_owned()
        };
        let kind = if self.kind.trim().is_empty() {
            if url.starts_with("native://") {
                "Native CDN".to_string()
            } else {
                "Stremio HTTP".to_string()
            }
        } else {
            self.kind.trim().to_owned()
        };
        Some(HttpBackendConfig {
            id,
            name,
            url: url.to_owned(),
            kind,
            enabled: self.enabled.unwrap_or(true),
        })
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TvHarborPatchDto {
    #[serde(alias = "useCdnFirst")]
    use_cdn_first: Option<bool>,
    #[serde(alias = "httpStreamsEnabled")]
    http_streams_enabled: Option<bool>,
    #[serde(alias = "excludeCamTs")]
    exclude_cam_ts: Option<bool>,
    #[serde(alias = "maxStreamGb")]
    max_stream_gb: Option<f32>,
    #[serde(alias = "preferHdr")]
    prefer_hdr: Option<bool>,
    #[serde(alias = "preferCodec")]
    prefer_codec: Option<String>,
    #[serde(alias = "prefer4kDebridOverHttp")]
    prefer_4k_debrid_over_http: Option<bool>,
    #[serde(alias = "httpAutoSortByLatency")]
    http_auto_sort_by_latency: Option<bool>,
    #[serde(alias = "httpBackends")]
    http_backends: Option<Vec<TvHttpBackendDto>>,
    #[serde(alias = "audioLang")]
    audio_lang: Option<String>,
    #[serde(alias = "appLanguage")]
    app_language: Option<String>,
    // Full PC settings parity fields
    #[serde(alias = "debridProvider")]
    debrid_provider: Option<String>,
    #[serde(alias = "debridApiKey")]
    debrid_api_key: Option<String>,
    #[serde(alias = "p2pPort")]
    p2p_port: Option<u16>,
    #[serde(alias = "p2pMaxConcurrent")]
    p2p_max_concurrent: Option<u32>,
    #[serde(alias = "p2pPeerLimit")]
    p2p_peer_limit: Option<u32>,
    #[serde(alias = "theintrodbApiKey")]
    theintrodb_api_key: Option<String>,
    #[serde(alias = "countryAutoDetect")]
    country_auto_detect: Option<bool>,
    #[serde(alias = "countryOverride")]
    country_override: Option<String>,
    #[serde(alias = "tmdbApiKey")]
    tmdb_api_key: Option<String>,
    #[serde(alias = "cacheTtlHours")]
    cache_ttl_hours: Option<u32>,
    #[serde(alias = "deleteAfterWatch")]
    delete_after_watch: Option<bool>,
    #[serde(alias = "subtitleSourcePriority")]
    subtitle_source_priority: Option<String>,
    #[serde(alias = "autoCapQualityToScreen")]
    auto_cap_quality_to_screen: Option<bool>,
    #[serde(alias = "playBehavior")]
    play_behavior: Option<String>,
    #[serde(alias = "lowStorageMode")]
    low_storage_mode: Option<bool>,
    #[serde(alias = "cacheLimitMb")]
    cache_limit_mb: Option<u32>,
}

fn parse_debrid_provider(raw: &str) -> Option<DebridProvider> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "realdebrid" | "real_debrid" | "real-debrid" | "rd" => Some(DebridProvider::RealDebrid),
        "torbox" | "tor_box" | "tb" => Some(DebridProvider::TorBox),
        "alldebrid" | "all_debrid" | "all-debrid" | "ad" => Some(DebridProvider::AllDebrid),
        _ => None,
    }
}

fn normalize_prefer_codec(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "any" || trimmed == "auto" {
        "auto".to_string()
    } else {
        trimmed
    }
}

fn merge_p2p_trackers(raw_trackers: &[String]) -> Vec<String> {
    let mut merged: Vec<String> = Vec::with_capacity(TV_HTTP_TRACKERS.len() + raw_trackers.len());
    let mut seen: HashSet<String> = HashSet::new();
    for tr in TV_HTTP_TRACKERS {
        let s = (*tr).to_owned();
        if seen.insert(s.clone()) {
            merged.push(s);
        }
    }
    for tr in raw_trackers {
        let cleaned = tr.trim().strip_prefix("tracker:").unwrap_or(tr.trim()).trim();
        // Android TV: allow only `http://` and `udp://` trackers; NEVER `https://`/`wss://`
        // because librqbit's reqwest 0.13 invokes uninitialized rustls-platform-verifier -> SIGABRT.
        let lower = cleaned.to_ascii_lowercase();
        if !cleaned.is_empty()
            && (lower.starts_with("http://") || lower.starts_with("udp://"))
            && seen.insert(cleaned.to_owned())
        {
            merged.push(cleaned.to_owned());
        }
    }
    merged
}

struct AppliedSideEffects {
    tmdb_key: Option<String>,
    app_language: Option<String>,
    sliding_window_bytes: Option<Option<u64>>,
    max_cache_bytes: Option<Option<u64>>,
    cache_ttl_hours: Option<u32>,
}

fn apply_harbor_patch(state: &mut TvState, patch: TvHarborPatchDto) -> AppliedSideEffects {
    let mut fx = AppliedSideEffects {
        tmdb_key: None,
        app_language: None,
        sliding_window_bytes: None,
        max_cache_bytes: None,
        cache_ttl_hours: None,
    };

    if let Some(v) = patch.use_cdn_first {
        state.harbor.use_cdn_first = v;
    }
    if let Some(v) = patch.http_streams_enabled {
        state.harbor.http_streams_enabled = v;
    }
    if let Some(v) = patch.exclude_cam_ts {
        state.harbor.exclude_cam_ts = v;
    }
    if let Some(v) = patch.max_stream_gb {
        state.harbor.max_stream_gb = if v.is_finite() && v >= 0.0 { v } else { 0.0 };
    }
    if let Some(v) = patch.prefer_hdr {
        state.harbor.prefer_hdr = v;
    }
    if let Some(v) = patch.prefer_codec {
        state.harbor.prefer_codec = normalize_prefer_codec(&v);
    }
    if let Some(v) = patch.prefer_4k_debrid_over_http {
        state.harbor.prefer_4k_debrid_over_http = v;
    }
    if let Some(v) = patch.http_auto_sort_by_latency {
        state.harbor.http_auto_sort_by_latency = v;
    }
    if let Some(backends) = patch.http_backends {
        let converted: Vec<HttpBackendConfig> = backends
            .into_iter()
            .enumerate()
            .filter_map(|(idx, b)| b.into_config(idx))
            .collect();
        if !converted.is_empty() {
            state.harbor.http_backends = converted;
        }
    }
    if let Some(lang) = patch.audio_lang {
        let trimmed = lang.trim();
        state.preferred_audio_lang =
            if trimmed.is_empty()
                || trimmed.eq_ignore_ascii_case("auto")
                || trimmed.eq_ignore_ascii_case("original")
            {
                None
            } else {
                Some(trimmed.to_ascii_lowercase())
            };
    }
    if let Some(app_lang) = patch.app_language {
        let norm = normalize_app_lang(&app_lang);
        if state.harbor.app_language != norm {
            state.harbor.app_language = norm.clone();
        }
        fx.app_language = Some(norm);
    }

    if patch.debrid_provider.is_some() || patch.debrid_api_key.is_some() {
        let provider_opt = patch
            .debrid_provider
            .as_deref()
            .and_then(parse_debrid_provider)
            .or_else(|| {
                if patch.debrid_provider.is_some() {
                    None
                } else {
                    state.debrid_cfg.as_ref().map(|c| c.provider)
                }
            });
        let api_key = patch
            .debrid_api_key
            .map(|s| s.trim().to_owned())
            .or_else(|| state.debrid_cfg.as_ref().map(|c| c.api_key.clone()))
            .unwrap_or_default();
        state.debrid_cfg = provider_opt.and_then(|provider| {
            let cfg = DebridConfig::new(provider, api_key);
            cfg.is_configured().then_some(cfg)
        });
    }

    if let Some(v) = patch.p2p_port {
        state.harbor.p2p_port = v;
    }
    if let Some(v) = patch.p2p_max_concurrent {
        state.harbor.p2p_max_concurrent = v.clamp(1, 8);
    }
    if let Some(v) = patch.p2p_peer_limit {
        state.harbor.p2p_peer_limit = v.clamp(16, 256);
    }
    if let Some(v) = patch.theintrodb_api_key {
        state.harbor.theintrodb_api_key = v.trim().to_owned();
    }
    if let Some(v) = patch.country_auto_detect {
        state.harbor.country_auto_detect = v;
    }
    if let Some(v) = patch.country_override {
        let trimmed = v.trim().to_ascii_uppercase();
        state.harbor.country_override = if trimmed.is_empty() || trimmed == "AUTO" {
            None
        } else {
            Some(trimmed)
        };
    }
    if let Some(v) = patch.tmdb_api_key {
        let trimmed = v.trim().to_owned();
        state.harbor.tmdb_api_key = trimmed.clone();
        if !trimmed.is_empty() {
            fx.tmdb_key = Some(trimmed);
        }
    }
    if let Some(v) = patch.cache_ttl_hours {
        state.harbor.cache_ttl_hours = v;
        fx.cache_ttl_hours = Some(v);
    }
    if let Some(v) = patch.delete_after_watch {
        state.harbor.delete_after_watch = v;
    }
    if let Some(v) = patch.subtitle_source_priority {
        let norm = v.trim().to_ascii_lowercase();
        if matches!(
            norm.as_str(),
            "opensubtitles_first" | "embedded_first" | "local_first" | "external_first"
        ) {
            state.harbor.subtitle_source_priority = if norm == "external_first" {
                "opensubtitles_first".to_string()
            } else {
                norm
            };
        }
    }
    if let Some(v) = patch.auto_cap_quality_to_screen {
        state.harbor.auto_cap_quality_to_screen = v;
    }
    if let Some(v) = patch.play_behavior {
        let norm = v.trim().to_ascii_lowercase();
        if matches!(norm.as_str(), "auto_best" | "ask_source") {
            state.harbor.play_behavior = norm;
        }
    }
    if let Some(low) = patch.low_storage_mode {
        fx.sliding_window_bytes = Some(low.then_some(LOW_STORAGE_SLIDING_BYTES));
    }
    if let Some(mb) = patch.cache_limit_mb {
        let cap_bytes = if mb > 0 {
            Some((mb as u64).saturating_mul(1024 * 1024))
        } else {
            None
        };
        fx.max_cache_bytes = Some(cap_bytes);
    }

    fx
}

fn yt_visionos_client_json() -> Value {
    serde_json::json!({
        "client": {
            "clientName": "VISIONOS",
            "clientVersion": "1.02",
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "userAgent": YT_VISIONOS_UA,
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "hl": "en",
            "timeZone": "UTC",
            "utcOffsetMinutes": 0
        }
    })
}

fn yt_android_client_json() -> Value {
    serde_json::json!({
        "client": {
            "clientName": "ANDROID",
            "clientVersion": "20.10.38",
            "androidSdkVersion": 30,
            "hl": "en",
            "gl": "US"
        }
    })
}

fn yt_ios_client_json() -> Value {
    serde_json::json!({
        "client": {
            "clientName": "IOS",
            "clientVersion": "20.10.4",
            "deviceMake": "Apple",
            "deviceModel": "iPhone16,2",
            "hl": "en",
            "gl": "US"
        }
    })
}

fn extract_visitor_data_from_sw_js(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 4 < bytes.len() {
        if bytes[i] == b'"' && bytes[i + 1] == b'C' && bytes[i + 2] == b'g' {
            let start = i + 1;
            let mut end = start + 2;
            while end < bytes.len() && bytes[end] != b'"' {
                let b = bytes[end];
                if !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'%') {
                    break;
                }
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b'"' && end - start >= 18 {
                return Some(text[start..end].to_owned());
            }
        }
        i += 1;
    }
    None
}

async fn get_yt_visitor_data(engine: &VelvetEngine, force_refresh: bool) -> Option<String> {
    if !force_refresh
        && let Ok(guard) = visitor_data_slot().lock()
        && let Some((ref vd, ts)) = *guard
        && ts.elapsed() < VISITOR_DATA_TTL
    {
        return Some(vd.clone());
    }

    let text = engine
        .torrentio
        .http_client()
        .get("https://www.youtube.com/sw.js_data")
        .header("User-Agent", YT_VISIONOS_UA)
        .header("Cookie", "PREF=hl=en&tz=UTC; SOCS=CAI")
        .timeout(TRAILER_HTTP_TIMEOUT)
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    let vd = extract_visitor_data_from_sw_js(&text)?;
    if let Ok(mut guard) = visitor_data_slot().lock() {
        *guard = Some((vd.clone(), Instant::now()));
    }
    Some(vd)
}

fn find_first_video_id(val: &Value) -> Option<String> {
    match val {
        Value::Object(map) => {
            if let Some(Value::String(id)) = map.get("videoId")
                && id.len() == 11
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            {
                return Some(id.clone());
            }
            for v in map.values() {
                if let Some(found) = find_first_video_id(v) {
                    return Some(found);
                }
            }
            None
        }
        Value::Array(arr) => {
            for v in arr {
                if let Some(found) = find_first_video_id(v) {
                    return Some(found);
                }
            }
            None
        }
        _ => None,
    }
}

fn extract_best_trailer_info(
    resp: &Value,
    video_id: &str,
    client_label: &str,
    user_agent: &str,
    allow_adaptive: bool,
) -> Option<ResolvedTrailerDto> {
    let status = resp
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("UNKNOWN");
    if status != "OK" {
        jlog_warn!(
            "InnerTube player not playable video_id={video_id} client={client_label} status={status}"
        );
        return None;
    }

    // 1. Prefer HLS manifest (single URL with avc1 video + AAC audio + adaptive quality up to 1080p,
    //    and zero 403 range restrictions on VISIONOS!).
    if let Some(hls) = resp
        .pointer("/streamingData/hlsManifestUrl")
        .and_then(Value::as_str)
        && (hls.starts_with("http://") || hls.starts_with("https://"))
    {
        jlog_info!("Resolved trailer HLS video_id={video_id} client={client_label}");
        return Some(ResolvedTrailerDto {
            url: hls.to_owned(),
            user_agent: user_agent.to_owned(),
            is_hls: true,
        });
    }

    // 2. Prefer muxed MP4 (single URL with video + audio, e.g. 720p itag 22 / 360p itag 18).
    if let Some(formats) = resp.pointer("/streamingData/formats").and_then(Value::as_array) {
        let mut best_muxed: Option<(u32, u64, String)> = None;
        for f in formats {
            let Some(url) = f.get("url").and_then(Value::as_str) else {
                continue;
            };
            if !url.starts_with("http://") && !url.starts_with("https://") {
                continue;
            }
            let mime = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
            if !mime.starts_with("video/mp4") {
                continue;
            }
            let h = f.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
            if h > 1080 {
                continue;
            }
            let br = f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
            let cand = (h, br, url.to_owned());
            if best_muxed
                .as_ref()
                .is_none_or(|b| (cand.0, cand.1) > (b.0, b.1))
            {
                best_muxed = Some(cand);
            }
        }
        if let Some((h, _, url)) = best_muxed {
            jlog_info!(
                "Resolved trailer muxed MP4 video_id={video_id} client={client_label} h={h}"
            );
            return Some(ResolvedTrailerDto {
                url,
                user_agent: user_agent.to_owned(),
                is_hls: false,
            });
        }
    }

    // 3. Optional fallback to adaptive video/mp4 only when explicitly permitted & verified.
    if allow_adaptive
        && let Some(formats) = resp
            .pointer("/streamingData/adaptiveFormats")
            .and_then(Value::as_array)
    {
        let mut best_avc: Option<(u32, u64, String)> = None;
        let mut best_mp4: Option<(u32, u64, String)> = None;
        for f in formats {
            let Some(url) = f.get("url").and_then(Value::as_str) else {
                continue;
            };
            if !url.starts_with("http://") && !url.starts_with("https://") {
                continue;
            }
            let mime = f.get("mimeType").and_then(Value::as_str).unwrap_or("");
            if !mime.starts_with("video/mp4") {
                continue;
            }
            let h = f.get("height").and_then(Value::as_u64).unwrap_or(0) as u32;
            if h == 0 || h > 1080 {
                continue;
            }
            let br = f.get("bitrate").and_then(Value::as_u64).unwrap_or(0);
            let cand = (h, br, url.to_owned());
            if mime.contains("avc1")
                && best_avc
                    .as_ref()
                    .is_none_or(|b| (cand.0, cand.1) > (b.0, b.1))
            {
                best_avc = Some(cand.clone());
            }
            if best_mp4
                .as_ref()
                .is_none_or(|b| (cand.0, cand.1) > (b.0, b.1))
            {
                best_mp4 = Some(cand);
            }
        }
        if let Some((h, _, url)) = best_avc.or(best_mp4) {
            jlog_info!(
                "Resolved trailer adaptive MP4 video_id={video_id} client={client_label} h={h}"
            );
            return Some(ResolvedTrailerDto {
                url,
                user_agent: user_agent.to_owned(),
                is_hls: false,
            });
        }
    }

    jlog_warn!(
        "InnerTube returned no playable trailer URL video_id={video_id} client={client_label}"
    );
    None
}

async fn verify_trailer_playable(engine: &VelvetEngine, dto: &ResolvedTrailerDto) -> bool {
    let client = engine.torrentio.http_client();
    let mut req = client
        .get(&dto.url)
        .header("User-Agent", &dto.user_agent)
        .timeout(TRAILER_HTTP_TIMEOUT);
    if !dto.is_hls {
        // Test open-ended Range (same as ExoPlayer) so 403-blocked adaptive URLs are rejected.
        req = req.header("Range", "bytes=0-");
    }
    match req.send().await {
        Ok(resp) => {
            let status = resp.status();
            let ok = status.is_success();
            if !ok {
                jlog_warn!(
                    "Trailer URL verification failed status={} is_hls={}",
                    status,
                    dto.is_hls
                );
            }
            ok
        }
        Err(err) => {
            jlog_warn!("Trailer URL verification network error: {err}");
            false
        }
    }
}

async fn innertube_search(engine: &VelvetEngine, query: &str) -> Option<String> {
    let body = serde_json::json!({
        "query": query,
        "context": yt_android_client_json(),
    });
    let resp: Value = engine
        .torrentio
        .http_client()
        .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
        .header("User-Agent", YT_ANDROID_UA)
        .header("X-YouTube-Client-Name", "3")
        .header("X-YouTube-Client-Version", "20.10.38")
        .timeout(TRAILER_HTTP_TIMEOUT)
        .json(&body)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    find_first_video_id(&resp)
}

async fn innertube_visionos_player(
    engine: &VelvetEngine,
    video_id: &str,
    force_refresh_vd: bool,
) -> Option<(Option<ResolvedTrailerDto>, bool)> {
    let vd = get_yt_visitor_data(engine, force_refresh_vd).await?;
    let body = serde_json::json!({
        "context": yt_visionos_client_json(),
        "videoId": video_id,
        "playbackContext": {
            "contentPlaybackContext": {
                "html5Preference": "HTML5_PREF_WANTS"
            }
        },
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    let json: Value = engine
        .torrentio
        .http_client()
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("User-Agent", YT_VISIONOS_UA)
        .header("X-YouTube-Client-Name", "101")
        .header("X-YouTube-Client-Version", "1.02")
        .header("X-Goog-Visitor-Id", &vd)
        .header("Origin", "https://www.youtube.com")
        .header("Cookie", "PREF=hl=en&tz=UTC; SOCS=CAI")
        .timeout(TRAILER_HTTP_TIMEOUT)
        .json(&body)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let login_required = json
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        == Some("LOGIN_REQUIRED");
    let dto = extract_best_trailer_info(&json, video_id, "VISIONOS", YT_VISIONOS_UA, false);
    Some((dto, login_required))
}

async fn innertube_player_info(
    engine: &VelvetEngine,
    video_id: &str,
) -> Option<ResolvedTrailerDto> {
    // 1. Primary: VISIONOS + visitorData returns full adaptive HLS (.m3u8) with avc1 + AAC audio
    //    and HTTP 200 across all segments (zero 403 PoToken blocks!).
    if let Some((dto_opt, login_required)) = innertube_visionos_player(engine, video_id, false).await
    {
        if let Some(dto) = dto_opt
            && verify_trailer_playable(engine, &dto).await
        {
            return Some(dto);
        }
        if login_required
            && let Some((Some(dto), _)) = innertube_visionos_player(engine, video_id, true).await
            && verify_trailer_playable(engine, &dto).await
        {
            return Some(dto);
        }
    }

    // 2. Fallback: IOS / ANDROID (accept only if HLS/muxed OR verified HTTP 200/206 on Range=0-).
    let client = engine.torrentio.http_client();
    let ios_body = serde_json::json!({
        "videoId": video_id,
        "context": yt_ios_client_json(),
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    if let Ok(resp) = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("User-Agent", YT_IOS_UA)
        .header("X-YouTube-Client-Name", "5")
        .header("X-YouTube-Client-Version", "20.10.4")
        .timeout(TRAILER_HTTP_TIMEOUT)
        .json(&ios_body)
        .send()
        .await
        && let Ok(json) = resp.json::<Value>().await
        && let Some(dto) = extract_best_trailer_info(&json, video_id, "IOS", YT_IOS_UA, true)
        && verify_trailer_playable(engine, &dto).await
    {
        return Some(dto);
    }

    let android_body = serde_json::json!({
        "videoId": video_id,
        "context": yt_android_client_json(),
        "contentCheckOk": true,
        "racyCheckOk": true,
    });
    let json: Value = client
        .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
        .header("User-Agent", YT_ANDROID_UA)
        .header("X-YouTube-Client-Name", "3")
        .header("X-YouTube-Client-Version", "20.10.38")
        .timeout(TRAILER_HTTP_TIMEOUT)
        .json(&android_body)
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let dto = extract_best_trailer_info(&json, video_id, "ANDROID", YT_ANDROID_UA, true)?;
    if verify_trailer_playable(engine, &dto).await {
        Some(dto)
    } else {
        None
    }
}

async fn resolve_trailer_info_inner(
    engine: &VelvetEngine,
    trailer_key: &str,
    title: &str,
    english_title: &str,
    year: &str,
    media_type: &str,
) -> Option<ResolvedTrailerDto> {
    let key = trailer_key.trim();
    if !key.is_empty()
        && let Some(dto) = innertube_player_info(engine, key).await
    {
        return Some(dto);
    }

    let kind_hint = if media_type.eq_ignore_ascii_case("tv") {
        "series "
    } else {
        ""
    };
    let clean_year = year.trim();
    let mut queries: Vec<String> = Vec::new();
    let primary = title.trim();
    if !primary.is_empty() {
        if !clean_year.is_empty() {
            queries.push(format!("{primary} {clean_year} {kind_hint}official trailer"));
        } else {
            queries.push(format!("{primary} {kind_hint}official trailer"));
        }
        queries.push(format!("{primary} trailer"));
    }
    let en = english_title.trim();
    if !en.is_empty() && !en.eq_ignore_ascii_case(primary) {
        if !clean_year.is_empty() {
            queries.push(format!("{en} {clean_year} {kind_hint}official trailer"));
        } else {
            queries.push(format!("{en} {kind_hint}official trailer"));
        }
    }

    for q in queries {
        if let Some(vid) = innertube_search(engine, &q).await
            && let Some(dto) = innertube_player_info(engine, &vid).await
        {
            return Some(dto);
        }
    }
    None
}

fn parse_anime_kind(raw: &str) -> AnimeKind {
    match raw.trim().to_ascii_lowercase().as_str() {
        "movie" | "movies" | "film" | "films" => AnimeKind::Movies,
        _ => AnimeKind::Seasons,
    }
}

fn parse_anime_season(raw: &str) -> AnimeSeason {
    match raw.trim().to_ascii_lowercase().as_str() {
        "winter" => AnimeSeason::Winter,
        "spring" => AnimeSeason::Spring,
        "summer" => AnimeSeason::Summer,
        "fall" | "autumn" => AnimeSeason::Fall,
        _ => AnimeSeason::All,
    }
}

fn parse_category_source(raw: &str) -> Option<RowSource> {
    let key = raw.trim().to_ascii_lowercase();
    if let Some(id_str) = key
        .strip_prefix("discover_movie:")
        .or_else(|| key.strip_prefix("movie:"))
    {
        return id_str
            .parse::<u32>()
            .ok()
            .map(|genre_id| RowSource::DiscoverMovie { genre_id });
    }
    if let Some(id_str) = key
        .strip_prefix("discover_tv:")
        .or_else(|| key.strip_prefix("tv:"))
    {
        return id_str
            .parse::<u32>()
            .ok()
            .map(|genre_id| RowSource::DiscoverTv { genre_id });
    }
    if let Some(id_str) = key.strip_prefix("anime_genre:") {
        return id_str.parse::<u32>().ok().map(|genre_id| RowSource::AnimeGenre {
            kind: AnimeKind::Seasons,
            genre_id,
            year: None,
            season: AnimeSeason::All,
        });
    }
    if let Some(id_str) = key.strip_prefix("anime_movie_genre:") {
        return id_str.parse::<u32>().ok().map(|genre_id| RowSource::AnimeGenre {
            kind: AnimeKind::Movies,
            genre_id,
            year: None,
            season: AnimeSeason::All,
        });
    }
    if let Some(id_str) = key.strip_prefix("anime_studio:") {
        return id_str
            .parse::<u32>()
            .ok()
            .map(|studio_id| RowSource::AnimeStudio { studio_id });
    }
    if let Some(cc) = key.strip_prefix("local_movies:") {
        let upper = cc.trim().to_ascii_uppercase();
        return (upper.len() == 2 && upper.chars().all(|c| c.is_ascii_alphabetic()))
            .then_some(RowSource::LocalCountryMovies { country_code: upper });
    }
    if let Some(cc) = key.strip_prefix("local_series:") {
        let upper = cc.trim().to_ascii_uppercase();
        return (upper.len() == 2 && upper.chars().all(|c| c.is_ascii_alphabetic()))
            .then_some(RowSource::LocalCountrySeries { country_code: upper });
    }
    if let Some(rest) = key.strip_prefix("rec:") {
        let (mt, id_str) = rest.split_once(':')?;
        let media_type = if mt == "tv" || mt == "series" { "tv" } else { "movie" };
        let id = id_str.parse::<u64>().ok()?;
        return Some(RowSource::DetailRecommendations {
            media_type: media_type.to_string(),
            id,
        });
    }
    if let Some(rest) = key.strip_prefix("similar:") {
        let (mt, id_str) = rest.split_once(':')?;
        let media_type = if mt == "tv" || mt == "series" { "tv" } else { "movie" };
        let id = id_str.parse::<u64>().ok()?;
        return Some(RowSource::DetailSimilar {
            media_type: media_type.to_string(),
            id,
        });
    }
    match key.as_str() {
        "trending" | "trending_all" => Some(RowSource::TrendingAll),
        "trending_movies" => Some(RowSource::TrendingMovies),
        "trending_tv" => Some(RowSource::TrendingTv),
        "movies" | "popular_movies" => Some(RowSource::PopularMovies),
        "top_rated_movies" => Some(RowSource::TopRatedMovies),
        "now_playing" | "now_playing_movies" => Some(RowSource::NowPlayingMovies),
        "upcoming" | "upcoming_movies" => Some(RowSource::UpcomingMovies),
        "tv" | "tv_shows" | "popular_tv" => Some(RowSource::PopularTv),
        "top_rated_tv" => Some(RowSource::TopRatedTv),
        "on_the_air" | "on_the_air_tv" => Some(RowSource::OnTheAirTv),
        "airing_today" | "airing_today_tv" => Some(RowSource::AiringTodayTv),
        "latest" | "latest_releases" | "new_popular" => Some(RowSource::LatestReleases),
        "korean_series" => Some(RowSource::KoreanSeries),
        "japanese_series" => Some(RowSource::JapaneseSeries),
        "asian_series" => Some(RowSource::AsianSeries),
        "korean_movies" => Some(RowSource::KoreanMovies),
        "japanese_movies" => Some(RowSource::JapaneseMovies),
        "asian_movies" => Some(RowSource::AsianMovies),
        "kdrama" | "kdrama_intl_tv" => Some(RowSource::KdramaIntlTv),
        "classics" | "classics_movies" => Some(RowSource::ClassicsMovies),
        "international" | "international_movies" => Some(RowSource::InternationalMovies),
        "medieval_fantasy_movies" => Some(RowSource::MedievalFantasyMovies),
        "medieval_fantasy_tv" => Some(RowSource::MedievalFantasyTv),
        "miniseries" | "miniseries_tv" => Some(RowSource::MiniseriesTv),
        "anime" | "airing_now_anime" => Some(RowSource::AiringNowAnime),
        "anime_popular" | "anime_popular_seasons" => Some(RowSource::AnimePopular {
            kind: AnimeKind::Seasons,
            year: None,
            season: AnimeSeason::All,
        }),
        "anime_popular_movies" => Some(RowSource::AnimePopular {
            kind: AnimeKind::Movies,
            year: None,
            season: AnimeSeason::All,
        }),
        "anime_top_rated" | "anime_top_rated_seasons" => Some(RowSource::AnimeTopRated {
            kind: AnimeKind::Seasons,
            year: None,
            season: AnimeSeason::All,
        }),
        "anime_top_rated_movies" => Some(RowSource::AnimeTopRated {
            kind: AnimeKind::Movies,
            year: None,
            season: AnimeSeason::All,
        }),
        "anime_latest" | "anime_latest_seasons" => Some(RowSource::AnimeLatest {
            kind: AnimeKind::Seasons,
            year: None,
            season: AnimeSeason::All,
        }),
        "anime_latest_movies" => Some(RowSource::AnimeLatest {
            kind: AnimeKind::Movies,
            year: None,
            season: AnimeSeason::All,
        }),
        "action_tv" => Some(RowSource::ActionTv),
        "adventure_tv" => Some(RowSource::AdventureTv),
        "scifi_tv" => Some(RowSource::SciFiTv),
        "fantasy_tv" => Some(RowSource::FantasyTv),
        "horror_tv" => Some(RowSource::HorrorTv),
        _ => None,
    }
}

fn dedup_items(items: Vec<MediaItem>) -> Vec<MediaItem> {
    let mut seen = HashSet::with_capacity(items.len());
    items
        .into_iter()
        .filter(|m| seen.insert((m.media_type.clone(), m.id)))
        .collect()
}

#[derive(Deserialize)]
struct TmdbImagesResponse {
    #[serde(default)]
    logos: Vec<TmdbLogoEntry>,
}

#[derive(Deserialize)]
struct TmdbLogoEntry {
    file_path: String,
    #[serde(default)]
    iso_639_1: Option<String>,
    #[serde(default)]
    vote_average: f64,
    #[serde(default)]
    vote_count: u64,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    aspect_ratio: f64,
}

fn pick_best_logo_url(logos: &[TmdbLogoEntry], user_lang: &str) -> Option<String> {
    let norm_user = normalize_app_lang(user_lang);
    logos
        .iter()
        .filter_map(|entry| {
            let path = entry.file_path.trim();
            if !path.starts_with('/') {
                return None;
            }
            let lower = path.to_ascii_lowercase();
            let ext_rank: u8 = if lower.ends_with(".png") {
                1
            } else if lower.ends_with(".webp") {
                0
            } else {
                // Reject .svg and unsupported raster types
                return None;
            };
            let iso = entry
                .iso_639_1
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("null"))
                .map(str::to_ascii_lowercase);
            let lang_rank: u8 = match iso.as_deref() {
                Some(l) if l == norm_user => 3,
                Some("en") => 2,
                None => 1,
                Some(_) => 0,
            };
            let is_wide: u8 = if entry.aspect_ratio >= 1.0 && entry.width >= 200 {
                1
            } else {
                0
            };
            let vote_score = (entry.vote_average.max(0.0) * 1000.0) as i64;
            let score = (
                lang_rank,
                ext_rank,
                is_wide,
                vote_score,
                entry.vote_count,
                entry.width,
            );
            Some((score, path))
        })
        .max_by_key(|(score, _)| *score)
        .map(|(_, path)| format!("{TMDB_LOGO_BASE}{path}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LogoFetchOutcome {
    Found(String),
    NoneConfirmed,
    TransientError,
}

async fn fetch_media_logo_url(
    engine: &VelvetEngine,
    api_key: &str,
    user_lang: &str,
    media_type: &str,
    id: u64,
) -> LogoFetchOutcome {
    if id == 0 {
        return LogoFetchOutcome::NoneConfirmed;
    }
    let mt = if media_type.trim().eq_ignore_ascii_case("tv")
        || media_type.trim().eq_ignore_ascii_case("series")
    {
        "tv"
    } else {
        "movie"
    };
    let lang = normalize_app_lang(user_lang);
    let cache_key = format!("{mt}:{id}:{lang}");
    if let Ok(cache) = logo_cache_slot().lock()
        && let Some(hit) = cache.get(&cache_key)
    {
        return match hit {
            Some(url) => LogoFetchOutcome::Found(url.clone()),
            None => LogoFetchOutcome::NoneConfirmed,
        };
    }
    let key = api_key.trim();
    if key.is_empty() {
        return LogoFetchOutcome::TransientError;
    }
    let _permit = match logo_semaphore().acquire().await {
        Ok(p) => p,
        Err(_) => return LogoFetchOutcome::TransientError,
    };
    // Double-check cache after acquiring semaphore (another waiter may have populated it)
    if let Ok(cache) = logo_cache_slot().lock()
        && let Some(hit) = cache.get(&cache_key)
    {
        return match hit {
            Some(url) => LogoFetchOutcome::Found(url.clone()),
            None => LogoFetchOutcome::NoneConfirmed,
        };
    }
    let url = format!("https://api.themoviedb.org/3/{mt}/{id}/images");
    // Omit include_image_language so anime `ja` and other fallback logos are preserved.
    let mut attempt = 0u8;
    let resp = loop {
        attempt += 1;
        let send_res = engine
            .torrentio
            .http_client()
            .get(&url)
            .timeout(LOGO_HTTP_TIMEOUT)
            .query(&[("api_key", key)])
            .send()
            .await;
        match send_res {
            Ok(r) if r.status().as_u16() == 429 && attempt == 1 => {
                jlog_warn!("logo fetch HTTP 429 for {mt}/{id}, retrying once after 500ms");
                tokio::time::sleep(LOGO_429_RETRY_DELAY).await;
                continue;
            }
            Ok(r) => break r,
            Err(err) => {
                jlog_warn!("logo fetch failed {mt}/{id}: {err}");
                return LogoFetchOutcome::TransientError;
            }
        }
    };
    let status = resp.status();
    if status.as_u16() == 404 {
        if let Ok(mut cache) = logo_cache_slot().lock() {
            cache.insert(cache_key, None);
        }
        return LogoFetchOutcome::NoneConfirmed;
    }
    if !status.is_success() {
        jlog_warn!("logo fetch HTTP {status} for {mt}/{id}");
        return LogoFetchOutcome::TransientError;
    }
    let parsed: TmdbImagesResponse = match resp.json().await {
        Ok(v) => v,
        Err(err) => {
            jlog_warn!("logo JSON decode failed {mt}/{id}: {err}");
            return LogoFetchOutcome::TransientError;
        }
    };
    let picked = pick_best_logo_url(&parsed.logos, &lang);
    if let Ok(mut cache) = logo_cache_slot().lock() {
        cache.insert(cache_key, picked.clone());
    }
    match picked {
        Some(url) => LogoFetchOutcome::Found(url),
        None => LogoFetchOutcome::NoneConfirmed,
    }
}

#[derive(Deserialize, Default)]
struct TmdbDetailCreditsExtras {
    #[serde(default)]
    original_language: Option<String>,
    #[serde(default)]
    credits: Option<TmdbCrewSection>,
    #[serde(default)]
    created_by: Vec<TmdbNamedEntity>,
    #[serde(default)]
    production_companies: Vec<TmdbNamedEntity>,
    #[serde(default)]
    networks: Vec<TmdbNamedEntity>,
}

#[derive(Deserialize, Default)]
struct TmdbCrewSection {
    #[serde(default)]
    crew: Vec<TmdbCrewMember>,
}

#[derive(Deserialize)]
struct TmdbCrewMember {
    name: String,
    #[serde(default)]
    job: String,
}

#[derive(Deserialize)]
struct TmdbNamedEntity {
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TvMediaDetailDto {
    #[serde(flatten)]
    base: velvet_core::models::MediaDetail,
    collection_items: Vec<MediaItem>,
    directors: Vec<String>,
    studios: Vec<String>,
}

fn push_unique_capped(out: &mut Vec<String>, raw: &str, cap: usize) {
    let trimmed = raw.trim();
    if trimmed.is_empty() || out.len() >= cap {
        return;
    }
    if !out.iter().any(|existing| existing.eq_ignore_ascii_case(trimmed)) {
        out.push(trimmed.to_owned());
    }
}

async fn fetch_detail_credits_and_studios(
    engine: &VelvetEngine,
    api_key: &str,
    user_lang: &str,
    media_type: &str,
    id: u64,
) -> (Vec<String>, Vec<String>, Option<String>) {
    let key = api_key.trim();
    if id == 0 || key.is_empty() {
        return (Vec::new(), Vec::new(), None);
    }
    let mt = if media_type.trim().eq_ignore_ascii_case("tv")
        || media_type.trim().eq_ignore_ascii_case("series")
    {
        "tv"
    } else {
        "movie"
    };
    let lang_tag = velvet_core::tmdb::tmdb_language_tag(user_lang);
    let url = format!("https://api.themoviedb.org/3/{mt}/{id}");
    let resp = engine
        .torrentio
        .http_client()
        .get(&url)
        .timeout(LOGO_HTTP_TIMEOUT)
        .query(&[
            ("api_key", key),
            ("language", lang_tag),
            ("append_to_response", "credits"),
        ])
        .send()
        .await;
    let Ok(resp) = resp else {
        return (Vec::new(), Vec::new(), None);
    };
    if !resp.status().is_success() {
        return (Vec::new(), Vec::new(), None);
    }
    let Ok(extras) = resp.json::<TmdbDetailCreditsExtras>().await else {
        return (Vec::new(), Vec::new(), None);
    };
    let original_language = extras
        .original_language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let mut directors = Vec::new();
    if mt == "tv" {
        for c in &extras.created_by {
            push_unique_capped(&mut directors, &c.name, 4);
        }
    }
    if directors.is_empty()
        && let Some(credits) = &extras.credits
    {
        for member in &credits.crew {
            if member.job.eq_ignore_ascii_case("Director") {
                push_unique_capped(&mut directors, &member.name, 4);
            }
        }
    }
    let mut studios = Vec::new();
    for co in &extras.production_companies {
        push_unique_capped(&mut studios, &co.name, 4);
    }
    if mt == "tv" {
        for net in &extras.networks {
            push_unique_capped(&mut studios, &net.name, 4);
        }
    }
    (directors, studios, original_language)
}

#[derive(Deserialize)]
struct TmdbDiscoverResponse {
    #[serde(default)]
    results: Vec<TmdbDiscoverItem>,
}

#[derive(Deserialize)]
struct TmdbDiscoverItem {
    id: u64,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    overview: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
    #[serde(default)]
    backdrop_path: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    first_air_date: Option<String>,
    #[serde(default)]
    vote_average: Option<f64>,
    #[serde(default)]
    vote_count: Option<u64>,
    #[serde(default)]
    genre_ids: Vec<u64>,
}

fn parse_discover_query(raw: &str) -> Option<(String, Vec<(String, String)>)> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix("discover:")?;
    let (kind_raw, qs) = rest.split_once('?').unwrap_or((rest, ""));
    let kind = match kind_raw.trim().to_ascii_lowercase().as_str() {
        "movie" | "movies" => "movie",
        "tv" | "series" => "tv",
        _ => return None,
    };
    const ALLOWED: &[&str] = &[
        "with_genres",
        "without_genres",
        "with_origin_country",
        "with_original_language",
        "without_original_language",
        "sort_by",
        "vote_count.gte",
        "vote_average.gte",
        "primary_release_date.gte",
        "primary_release_date.lte",
        "first_air_date.gte",
        "first_air_date.lte",
        "with_type",
        "with_keywords",
        "with_watch_monetization_types",
        "with_runtime.gte",
        "with_runtime.lte",
    ];
    let mut params = Vec::new();
    for pair in qs.split('&') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if !val.is_empty() && ALLOWED.contains(&key) {
            params.push((key.to_owned(), val.to_owned()));
        }
    }
    Some((kind.to_owned(), params))
}

async fn fetch_discover_query_page(
    engine: &VelvetEngine,
    api_key: &str,
    user_lang: &str,
    kind: &str,
    extra_params: &[(String, String)],
    page: u32,
) -> anyhow::Result<Vec<MediaItem>> {
    let key = api_key.trim();
    if key.is_empty() {
        anyhow::bail!("TMDB API key missing");
    }
    let url = format!("https://api.themoviedb.org/3/discover/{kind}");
    let lang_tag = velvet_core::tmdb::tmdb_language_tag(user_lang);
    let page_s = page.clamp(1, 25).to_string();
    let mut query: Vec<(&str, &str)> = vec![
        ("api_key", key),
        ("language", lang_tag),
        ("include_adult", "false"),
        ("page", page_s.as_str()),
    ];
    for (k, v) in extra_params {
        query.push((k.as_str(), v.as_str()));
    }
    let resp = engine
        .torrentio
        .http_client()
        .get(&url)
        .timeout(LOGO_HTTP_TIMEOUT)
        .query(&query)
        .send()
        .await?;
    if !resp.status().is_success() {
        anyhow::bail!("TMDB discover/{kind} HTTP {}", resp.status());
    }
    let parsed: TmdbDiscoverResponse = resp.json().await?;
    let items = parsed
        .results
        .into_iter()
        .filter_map(|raw| {
            let title = raw.title.or(raw.name)?;
            let date = raw.release_date.or(raw.first_air_date);
            let year = date
                .as_deref()
                .and_then(|d| d.split('-').next())
                .filter(|y| y.len() == 4)
                .map(str::to_owned);
            Some(MediaItem {
                id: raw.id,
                media_type: kind.to_owned(),
                title,
                overview: raw.overview.unwrap_or_default(),
                poster_url: raw.poster_path.map(|p| format!("{TMDB_POSTER_BASE}{p}")),
                backdrop_url: raw.backdrop_path.map(|p| format!("{TMDB_BACKDROP_BASE}{p}")),
                release_date: date,
                year,
                rating: raw.vote_average.unwrap_or(0.0),
                vote_count: raw.vote_count.unwrap_or(0),
                genre_ids: raw.genre_ids,
                certification: None,
                imdb_rating: None,
                imdb_votes: None,
            })
        })
        .collect();
    Ok(dedup_items(items))
}

fn fetch_category_feed_page_jni(mut env: JNIEnv, category: JString, page: jint) -> jstring {
    let cat_raw = match jstring_to_rust(&mut env, &category) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let clamped_page = page.clamp(1, 25) as u32;
    if let Some((kind, extra_params)) = parse_discover_query(&cat_raw) {
        return run_json(&mut env, async move {
            let (engine, api_key, lang) = get_state_with_tmdb_ctx()?;
            fetch_discover_query_page(&engine, &api_key, &lang, &kind, &extra_params, clamped_page)
                .await
        });
    }
    let Some(source) = parse_category_source(&cat_raw) else {
        return throw_io_exception(&mut env, &format!("Unknown category: {cat_raw}"));
    };
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        engine.tmdb.fetch_row_page(&source, clamped_page).await
    })
}

fn region_to_origin_country(raw: &str) -> Option<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "all" | "global" => None,
        "korean" | "korea" | "kr" => Some("KR".to_owned()),
        "japanese" | "japan" | "jp" => Some("JP".to_owned()),
        "asian" | "asia" => Some("KR|JP|CN|TW|TH".to_owned()),
        "us" | "usa" | "hollywood" => Some("US".to_owned()),
        "uk" | "gb" | "british" => Some("GB".to_owned()),
        "europe" | "european" | "eu" => Some("FR|DE|ES|IT|GB".to_owned()),
        "india" | "indian" | "in" => Some("IN".to_owned()),
        "latam" | "latin" => Some("MX|BR|AR|CO".to_owned()),
        other if other.len() == 2 && other.chars().all(|c| c.is_ascii_alphabetic()) => {
            Some(other.to_ascii_uppercase())
        }
        _ => None,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeInit(
    mut env: JNIEnv,
    _class: JClass,
    tmdb_api_key: JString,
    cache_dir: JString,
    stream_port: jint,
) -> jboolean {
    init_logging();

    let api_key = match jstring_to_rust(&mut env, &tmdb_api_key) {
        Ok(s) => s,
        Err(err) => {
            tracing::error!("nativeInit tmdbApiKey error: {err}");
            return JNI_FALSE;
        }
    };
    let dir_str = match jstring_to_rust(&mut env, &cache_dir) {
        Ok(s) => s,
        Err(err) => {
            tracing::error!("nativeInit cacheDir error: {err}");
            return JNI_FALSE;
        }
    };

    let cache_root = PathBuf::from(dir_str);
    let streams_dir = cache_root.join("streams");
    let _ = std::fs::create_dir_all(&streams_dir);
    let port = if (0..=65535).contains(&stream_port) {
        stream_port as u16
    } else {
        47910
    };

    // Fast path: already initialized — just update TMDB key if provided.
    if let Ok(mut guard) = state_slot().lock()
        && let Some(existing) = guard.as_mut()
    {
        if !api_key.is_empty() {
            existing.harbor.tmdb_api_key = api_key.clone();
            existing.engine.set_tmdb_api_key(api_key);
        }
        return JNI_TRUE;
    }

    let rt = match runtime() {
        Ok(rt) => rt,
        Err(err) => {
            tracing::error!("nativeInit runtime error: {err}");
            return JNI_FALSE;
        }
    };

    let init_api_key = api_key.clone();
    match rt.block_on(async {
        let engine = VelvetEngine::init(api_key, streams_dir.clone(), port).await?;
        let streamer = engine.current_streamer().await;
        streamer.set_max_streams_bytes(Some(DEFAULT_TV_CACHE_BYTES));
        let base_url = streamer.base_url().to_owned();
        Ok::<_, anyhow::Error>((engine, base_url))
    }) {
        Ok((engine, base_url)) => {
            let mut harbor = default_tv_harbor_settings();
            harbor.tmdb_api_key = init_api_key;
            jlog_info!(
                "nativeInit OK stream_server={base_url} cache_dir={} builtin_backends={} use_cdn_first={}",
                streams_dir.display(),
                harbor.http_backends.len(),
                harbor.use_cdn_first
            );
            if let Ok(mut guard) = state_slot().lock() {
                *guard = Some(TvState {
                    engine: Arc::new(engine),
                    cache_root,
                    streams_dir,
                    harbor,
                    preferred_audio_lang: None,
                    debrid_cfg: None,
                });
                JNI_TRUE
            } else {
                JNI_FALSE
            }
        }
        Err(err) => {
            jlog_error!("VelvetEngine::init failed: {err:#}");
            JNI_FALSE
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetHomeFeed(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    run_json(&mut env, async {
        let ctx = get_resolve_context()?;
        let country = if ctx.harbor.country_override.is_some() || !ctx.harbor.country_auto_detect {
            ctx.harbor.country_override.as_deref()
        } else {
            None
        };
        ctx.engine.get_home_feed_with_country(country).await
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeSearchMedia(
    mut env: JNIEnv,
    _class: JClass,
    query: JString,
    page: jint,
) -> jstring {
    let q = match jstring_to_rust(&mut env, &query) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let page_u32 = page.max(1) as u32;
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        engine.search_media(&q, page_u32).await
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetMediaDetail(
    mut env: JNIEnv,
    _class: JClass,
    media_type: JString,
    id: jlong,
) -> jstring {
    let mt = match jstring_to_rust(&mut env, &media_type) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let media_id = id.max(0) as u64;
    run_json(&mut env, async move {
        let (engine, api_key, lang) = get_state_with_tmdb_ctx()?;
        let (detail_res, credits_res, logo_res) = tokio::join!(
            tokio::time::timeout(DETAIL_FETCH_TIMEOUT, engine.get_media_detail(&mt, media_id)),
            tokio::time::timeout(
                DETAIL_OPTIONAL_TIMEOUT,
                fetch_detail_credits_and_studios(&engine, &api_key, &lang, &mt, media_id),
            ),
            tokio::time::timeout(
                DETAIL_OPTIONAL_TIMEOUT,
                fetch_media_logo_url(&engine, &api_key, &lang, &mt, media_id),
            ),
        );
        let mut detail = match detail_res {
            Ok(res) => res?,
            Err(_) => {
                return Err(anyhow::anyhow!(
                    "Timed out loading media details ({}s) for {mt}:{media_id}",
                    DETAIL_FETCH_TIMEOUT.as_secs()
                ));
            }
        };
        let (directors, studios, extra_orig_lang) =
            credits_res.unwrap_or_else(|_| (Vec::new(), Vec::new(), None));
        let logo_outcome = logo_res.unwrap_or(LogoFetchOutcome::TransientError);
        if detail
            .original_language
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
        {
            detail.original_language = extra_orig_lang;
        }
        if detail.franchise_items.is_empty()
            && detail.collection_id.is_some()
            && let Ok(Ok(items)) = tokio::time::timeout(
                DETAIL_OPTIONAL_TIMEOUT,
                engine
                    .tmdb
                    .fetch_franchise_items(&mt, media_id, detail.collection_id),
            )
            .await
        {
            detail.franchise_items = items;
        }
        if let LogoFetchOutcome::Found(url) = logo_outcome {
            detail.logo_url = Some(url);
        }
        let collection_items = detail.franchise_items.clone();
        Ok(TvMediaDetailDto {
            base: detail,
            collection_items,
            directors,
            studios,
        })
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetSeasonEpisodes(
    mut env: JNIEnv,
    _class: JClass,
    tv_id: jlong,
    season_number: jint,
) -> jstring {
    let id = tv_id.max(0) as u64;
    let season = season_number.max(0) as u32;
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        engine.get_season_episodes(id, season).await
    })
}

#[allow(clippy::too_many_arguments)]
fn run_resolve_streams(
    env: &mut JNIEnv,
    media_type: JString,
    imdb_id: JString,
    season: jint,
    episode: jint,
    hint: Option<(String, Option<String>, Option<u64>)>,
) -> jstring {
    let mt = match jstring_to_rust(env, &media_type) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(env, &err.to_string()),
    };
    let imdb = match jstring_to_rust(env, &imdb_id) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(env, &err.to_string()),
    };
    let season_opt = if season > 0 { Some(season as u32) } else { None };
    let episode_opt = if episode > 0 { Some(episode as u32) } else { None };
    run_json(env, async move {
        let ctx = get_resolve_context()?;
        let enabled_backends = ctx.harbor.http_backends.iter().filter(|b| b.enabled).count();
        let hint_title = hint.as_ref().map(|(t, _, _)| t.as_str());
        let hint_year = hint.as_ref().and_then(|(_, y, _)| y.as_deref());
        let hint_tmdb = hint.as_ref().and_then(|(_, _, id)| *id);
        jlog_info!(
            "nativeResolveStreams mt={mt} imdb={imdb} s={season_opt:?} e={episode_opt:?} title={hint_title:?} year={hint_year:?} tmdb={hint_tmdb:?} http={} cdn_first={} enabled_backends={enabled_backends} debrid={}",
            ctx.harbor.http_streams_enabled,
            ctx.harbor.use_cdn_first,
            ctx.debrid_cfg.is_some()
        );
        let media_hint = hint
            .as_ref()
            .filter(|(t, _, _)| !t.trim().is_empty())
            .map(|(t, y, id)| (t.as_str(), y.as_deref(), *id));
        let raw = ctx
            .engine
            .resolve_streams_with_http_and_context_hint(
                &ctx.harbor,
                &mt,
                &imdb,
                season_opt,
                episode_opt,
                ctx.preferred_audio_lang.as_deref(),
                &HashMap::new(),
                ctx.debrid_cfg.as_ref(),
                media_hint,
            )
            .await?;
        let codec_pref = normalize_prefer_codec(&ctx.harbor.prefer_codec);
        let streams = velvet_core::filter_streams_by_settings(
            raw,
            ctx.harbor.exclude_cam_ts,
            ctx.harbor.max_stream_gb,
            &codec_pref,
            ctx.harbor.prefer_hdr,
        );
        let cdn_count = streams.iter().filter(|s| s.is_http_cdn).count();
        let debrid_count = streams.iter().filter(|s| s.is_debrid_cached).count();
        let p2p_count = streams
            .len()
            .saturating_sub(cdn_count)
            .saturating_sub(debrid_count);
        let top = streams.first().map(|s| {
            format!(
                "{} [{}] cdn={} debrid={}",
                s.quality,
                s.http_backend_name.as_deref().unwrap_or(&s.provider),
                s.is_http_cdn,
                s.is_debrid_cached
            )
        });
        jlog_info!(
            "nativeResolveStreams done total={} cdn={cdn_count} debrid={debrid_count} p2p={p2p_count} top={top:?}",
            streams.len()
        );
        Ok(streams)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeResolveStreams(
    mut env: JNIEnv,
    _class: JClass,
    media_type: JString,
    imdb_id: JString,
    season: jint,
    episode: jint,
) -> jstring {
    run_resolve_streams(&mut env, media_type, imdb_id, season, episode, None)
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeResolveStreamsWithHint(
    mut env: JNIEnv,
    _class: JClass,
    media_type: JString,
    imdb_id: JString,
    season: jint,
    episode: jint,
    title: JString,
    year: JString,
    tmdb_id: jlong,
) -> jstring {
    let hint_title = match jstring_to_rust(&mut env, &title) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let hint_year = match jstring_to_rust(&mut env, &year) {
        Ok(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        }
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let hint_tmdb = if tmdb_id > 0 {
        Some(tmdb_id as u64)
    } else {
        None
    };
    let hint = if hint_title.trim().is_empty() {
        None
    } else {
        Some((hint_title, hint_year, hint_tmdb))
    };
    run_resolve_streams(&mut env, media_type, imdb_id, season, episode, hint)
}

async fn start_p2p_or_debrid_stream(
    engine: &VelvetEngine,
    debrid_cfg: Option<&DebridConfig>,
    req: StartStreamRequestDto,
) -> anyhow::Result<ActiveStreamInfo> {
    let hash = req.info_hash.trim().to_lowercase();
    if req.is_debrid_cached
        && let Some(cfg) = debrid_cfg
        && cfg.is_configured()
    {
        jlog_info!("nativeStartStream resolving Debrid cached hash={hash}");
        match engine
            .debrid
            .resolve_stream(cfg, &hash, req.file_idx, req.filename.as_deref())
            .await
        {
            Ok(resolved) => {
                jlog_info!(
                    "nativeStartStream DEBRID READY hash={hash} provider={:?}",
                    resolved.provider
                );
                return Ok(ActiveStreamInfo {
                    info_hash: hash,
                    file_idx: req.file_idx.unwrap_or(0),
                    file_name: resolved
                        .filename
                        .or(req.filename)
                        .unwrap_or_else(|| "debrid.mkv".to_string()),
                    file_size: resolved.file_size.unwrap_or(0),
                    stream_url: resolved.direct_url,
                    downloaded_bytes: 0,
                    download_speed_mbps: 0.0,
                    peers_live: 0,
                    progress_pct: 100.0,
                    state: "debrid".to_string(),
                });
            }
            Err(err) => {
                jlog_warn!(
                    "nativeStartStream Debrid resolve failed hash={hash}, falling back to P2P: {err:#}"
                );
            }
        }
    }

    let merged_trackers = merge_p2p_trackers(&req.trackers);
    let base_url = engine.current_streamer().await.base_url().to_owned();
    jlog_info!(
        "nativeStartStream P2P hash={hash} file_idx={:?} trackers_in={} trackers_merged={} server={base_url}",
        req.file_idx,
        req.trackers.len(),
        merged_trackers.len()
    );

    let info = match tokio::time::timeout(
        P2P_START_TIMEOUT,
        engine.start_stream(&hash, req.file_idx, &merged_trackers),
    )
    .await
    {
        Ok(Ok(info)) => info,
        Ok(Err(err)) => {
            jlog_error!("nativeStartStream FAILED hash={hash}: {err:#}");
            return Err(err);
        }
        Err(_) => {
            jlog_error!(
                "nativeStartStream TIMEOUT ({}s) hash={hash}",
                P2P_START_TIMEOUT.as_secs()
            );
            let _ = engine.stop_stream(&hash).await;
            return Err(anyhow::anyhow!(
                "Timed out waiting for torrent metadata ({}s)",
                P2P_START_TIMEOUT.as_secs()
            ));
        }
    };

    // Bounded initial header + EOF tail warm BEFORE ExoPlayer issues HTTP GET so Piece 0 and
    // MKV Cues / MP4 moov atoms are already downloading/cached. Always cancel_warming() before
    // returning so zero competing background reader remains during active playback.
    let warmed = tokio::time::timeout(
        P2P_HEADER_WARM_TIMEOUT,
        engine.warm_stream_range(
            &info.info_hash,
            Some(info.file_idx),
            P2P_HEADER_WARM_BYTES,
            P2P_TAIL_WARM_BYTES,
            0,
            0,
        ),
    )
    .await
    .unwrap_or(false);
    engine
        .current_streamer()
        .await
        .cancel_warming(&info.info_hash)
        .await;

    let refreshed = engine
        .get_stream_stats(&info.info_hash)
        .await
        .unwrap_or(info);
    jlog_info!(
        "nativeStartStream READY url={} file={} size={} warmed={warmed} bytes_dl={} peers={} speed={:.2}Mbps state={}",
        refreshed.stream_url,
        refreshed.file_name,
        refreshed.file_size,
        refreshed.downloaded_bytes,
        refreshed.peers_live,
        refreshed.download_speed_mbps,
        refreshed.state
    );
    Ok(refreshed)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeStartStream(
    mut env: JNIEnv,
    _class: JClass,
    request_json: JString,
) -> jstring {
    let raw = match jstring_to_rust(&mut env, &request_json) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let req: StartStreamRequestDto = match serde_json::from_str(&raw) {
        Ok(r) => r,
        Err(err) => return throw_io_exception(&mut env, &format!("Invalid start request: {err}")),
    };
    run_json(&mut env, async move {
        let ctx = get_resolve_context()?;
        start_p2p_or_debrid_stream(&ctx.engine, ctx.debrid_cfg.as_ref(), req).await
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeResolveTrailerUrl(
    mut env: JNIEnv,
    _class: JClass,
    trailer_key: JString,
    title: JString,
    english_title: JString,
    year: JString,
    media_type: JString,
) -> jstring {
    let key = jstring_to_rust(&mut env, &trailer_key).unwrap_or_default();
    let title_s = jstring_to_rust(&mut env, &title).unwrap_or_default();
    let en_s = jstring_to_rust(&mut env, &english_title).unwrap_or_default();
    let year_s = jstring_to_rust(&mut env, &year).unwrap_or_default();
    let mt_s = jstring_to_rust(&mut env, &media_type).unwrap_or_default();

    let Ok(rt) = runtime() else {
        return to_jstring(&mut env, "");
    };
    let resolved = rt.block_on(async move {
        let (engine, _) = get_state().ok()?;
        match tokio::time::timeout(
            TRAILER_RESOLVE_TIMEOUT,
            resolve_trailer_info_inner(&engine, &key, &title_s, &en_s, &year_s, &mt_s),
        )
        .await
        {
            Ok(Some(dto)) => Some(dto.url),
            Ok(None) => None,
            Err(_) => {
                jlog_warn!(
                    "nativeResolveTrailerUrl timeout ({}s) key={key} title={title_s}",
                    TRAILER_RESOLVE_TIMEOUT.as_secs()
                );
                None
            }
        }
    });
    to_jstring(&mut env, resolved.as_deref().unwrap_or(""))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeResolveTrailerInfo(
    mut env: JNIEnv,
    _class: JClass,
    trailer_key: JString,
    title: JString,
    english_title: JString,
    year: JString,
    media_type: JString,
) -> jstring {
    let key = jstring_to_rust(&mut env, &trailer_key).unwrap_or_default();
    let title_s = jstring_to_rust(&mut env, &title).unwrap_or_default();
    let en_s = jstring_to_rust(&mut env, &english_title).unwrap_or_default();
    let year_s = jstring_to_rust(&mut env, &year).unwrap_or_default();
    let mt_s = jstring_to_rust(&mut env, &media_type).unwrap_or_default();

    let Ok(rt) = runtime() else {
        return to_jstring(&mut env, "");
    };
    let resolved = rt.block_on(async move {
        let (engine, _) = get_state().ok()?;
        match tokio::time::timeout(
            TRAILER_RESOLVE_TIMEOUT,
            resolve_trailer_info_inner(&engine, &key, &title_s, &en_s, &year_s, &mt_s),
        )
        .await
        {
            Ok(dto) => dto,
            Err(_) => {
                jlog_warn!(
                    "nativeResolveTrailerInfo timeout ({}s) key={key} title={title_s}",
                    TRAILER_RESOLVE_TIMEOUT.as_secs()
                );
                None
            }
        }
    });
    match resolved.and_then(|dto| serde_json::to_string(&dto).ok()) {
        Some(json) => to_jstring(&mut env, &json),
        None => to_jstring(&mut env, ""),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeApplyHarborSettings(
    mut env: JNIEnv,
    _class: JClass,
    settings_json: JString,
) -> jboolean {
    let raw = match jstring_to_rust(&mut env, &settings_json) {
        Ok(s) => s,
        Err(err) => {
            jlog_error!("nativeApplyHarborSettings read error: {err}");
            return JNI_FALSE;
        }
    };
    let patch: TvHarborPatchDto = match serde_json::from_str(&raw) {
        Ok(p) => p,
        Err(err) => {
            jlog_error!("nativeApplyHarborSettings JSON error: {err}");
            return JNI_FALSE;
        }
    };
    let (engine, streams_dir, fx) = {
        let Ok(mut guard) = state_slot().lock() else {
            return JNI_FALSE;
        };
        let Some(state) = guard.as_mut() else {
            jlog_warn!("nativeApplyHarborSettings called before nativeInit");
            return JNI_FALSE;
        };
        let fx = apply_harbor_patch(state, patch);
        jlog_info!(
            "nativeApplyHarborSettings OK lang={} cdn_first={} http={} backends={} enabled={} debrid={} max_gb={} hdr={} codec={} ttl_h={}",
            state.harbor.app_language,
            state.harbor.use_cdn_first,
            state.harbor.http_streams_enabled,
            state.harbor.http_backends.len(),
            state.harbor.http_backends.iter().filter(|b| b.enabled).count(),
            state.debrid_cfg.is_some(),
            state.harbor.max_stream_gb,
            state.harbor.prefer_hdr,
            state.harbor.prefer_codec,
            state.harbor.cache_ttl_hours
        );
        (Arc::clone(&state.engine), state.streams_dir.clone(), fx)
    };

    if let Some(key) = fx.tmdb_key {
        engine.set_tmdb_api_key(key);
    }
    if let Some(lang) = fx.app_language {
        engine.tmdb.set_language(&lang);
    }
    if (fx.sliding_window_bytes.is_some()
        || fx.max_cache_bytes.is_some()
        || fx.cache_ttl_hours.is_some_and(|h| h > 0))
        && let Ok(rt) = runtime()
    {
        rt.block_on(async move {
            let streamer = engine.current_streamer().await;
            if let Some(win) = fx.sliding_window_bytes {
                streamer.set_sliding_window_bytes(win);
            }
            if let Some(cap) = fx.max_cache_bytes {
                streamer.set_max_streams_bytes(cap);
                let _ = streamer.enforce_cache_limit().await;
            }
            if let Some(ttl_h) = fx.cache_ttl_hours
                && ttl_h > 0
            {
                let _ = cache::evict_expired_entries(&streams_dir, ttl_h);
            }
        });
    }
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeVerifyDebridKey(
    mut env: JNIEnv,
    _class: JClass,
    provider: JString,
    api_key: JString,
) -> jstring {
    let provider_s = match jstring_to_rust(&mut env, &provider) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let key_s = match jstring_to_rust(&mut env, &api_key) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    run_json(&mut env, async move {
        let Some(prov) = parse_debrid_provider(&provider_s) else {
            return Ok(serde_json::json!({ "ok": false, "error": "Select a Debrid provider first" }));
        };
        let cfg = DebridConfig::new(prov, key_s.trim());
        if !cfg.is_configured() {
            return Ok(serde_json::json!({ "ok": false, "error": "API key is empty" }));
        }
        let (engine, _) = get_state()?;
        // Probe instant-availability with a harmless dummy hash to verify auth/connectivity.
        let probe = vec!["0000000000000000000000000000000000000000".to_string()];
        match engine.debrid.check_cached(&cfg, &probe).await {
            Ok(_) => Ok(serde_json::json!({ "ok": true, "error": "" })),
            Err(err) => Ok(serde_json::json!({ "ok": false, "error": format!("{err:#}") })),
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetStorageBreakdown(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let root = match get_cache_root() {
        Ok(p) => p,
        Err(_) => {
            return to_jstring(
                &mut env,
                r#"{"streamsBytes":0,"imagesBytes":0,"totalBytes":0}"#,
            );
        }
    };
    let bd = cache::cache_size_breakdown(&root);
    let payload = serde_json::json!({
        "streamsBytes": bd.streams_bytes,
        "imagesBytes": bd.images_bytes,
        "totalBytes": bd.total_bytes,
    });
    to_jstring(&mut env, &payload.to_string())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeTestHttpBackend(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
) -> jstring {
    let raw_url = match jstring_to_rust(&mut env, &url) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        let res = engine.test_http_backend(&raw_url).await;
        jlog_info!(
            "nativeTestHttpBackend url={raw_url} ok={} latency={}ms err={:?}",
            res.ok,
            res.latency_ms,
            res.error
        );
        Ok(res)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetBuiltinBackends(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let backends = velvet_core::builtin_http_backends();
    match serde_json::to_string(&backends) {
        Ok(json) => to_jstring(&mut env, &json),
        Err(err) => throw_io_exception(&mut env, &format!("JSON serialize failed: {err}")),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetStreamStats(
    mut env: JNIEnv,
    _class: JClass,
    info_hash: JString,
) -> jstring {
    let hash = match jstring_to_rust(&mut env, &info_hash) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let rt = match runtime() {
        Ok(rt) => rt,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let stats = rt.block_on(async move {
        let (engine, _) = get_state().ok()?;
        engine.get_stream_stats(&hash).await
    });
    match stats {
        Some(info) => match serde_json::to_string(&info) {
            Ok(json) => to_jstring(&mut env, &json),
            Err(err) => throw_io_exception(&mut env, &format!("JSON serialize failed: {err}")),
        },
        None => to_jstring(&mut env, ""),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeStopStream(
    mut env: JNIEnv,
    _class: JClass,
    info_hash: JString,
) -> jboolean {
    let hash = match jstring_to_rust(&mut env, &info_hash) {
        Ok(s) => s,
        Err(_) => return JNI_FALSE,
    };
    let Ok(rt) = runtime() else {
        return JNI_FALSE;
    };
    let ok = rt.block_on(async move {
        let (engine, _) = get_state()?;
        engine.stop_stream(&hash).await
    });
    if ok.is_ok() { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetDiscoverFeed(
    mut env: JNIEnv,
    _class: JClass,
    genre_id: jint,
    region: JString,
) -> jstring {
    let region_raw = match jstring_to_rust(&mut env, &region) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let genre_opt = if genre_id > 0 {
        Some(genre_id as u64)
    } else {
        None
    };
    let origin = region_to_origin_country(&region_raw);
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        let (movies, tv) = tokio::join!(
            engine.discover_browse_page(
                "movie",
                genre_opt,
                origin.as_deref(),
                None,
                1,
                None,
                MaturityLevel::Adults,
            ),
            engine.discover_browse_page(
                "tv",
                genre_opt,
                origin.as_deref(),
                None,
                1,
                None,
                MaturityLevel::Adults,
            ),
        );
        let mut combined = match (movies, tv) {
            (Ok(m), Ok(t)) => {
                let mut v = m;
                v.extend(t);
                v
            }
            (Ok(m), Err(_)) => m,
            (Err(_), Ok(t)) => t,
            (Err(e), Err(_)) => return Err(e),
        };
        combined = dedup_items(combined);
        Ok::<_, anyhow::Error>(combined)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetAnimeFeed(
    mut env: JNIEnv,
    _class: JClass,
    kind: JString,
    season: JString,
    year: jint,
) -> jstring {
    let kind_raw = match jstring_to_rust(&mut env, &kind) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let season_raw = match jstring_to_rust(&mut env, &season) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let anime_kind = parse_anime_kind(&kind_raw);
    let anime_season = parse_anime_season(&season_raw);
    let year_opt = if year > 1900 {
        Some(year as u16)
    } else {
        None
    };
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        engine
            .tmdb
            .fetch_anime_catalog(anime_kind, year_opt, anime_season, 1)
            .await
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetCategoryFeed(
    env: JNIEnv,
    _class: JClass,
    category: JString,
) -> jstring {
    fetch_category_feed_page_jni(env, category, 1)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetCategoryFeedPage(
    env: JNIEnv,
    _class: JClass,
    category: JString,
    page: jint,
) -> jstring {
    fetch_category_feed_page_jni(env, category, page)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeGetMediaLogoUrl(
    mut env: JNIEnv,
    _class: JClass,
    media_type: JString,
    id: jlong,
) -> jstring {
    let mt = jstring_to_rust(&mut env, &media_type).unwrap_or_default();
    let media_id = id.max(0) as u64;
    if media_id == 0 {
        return to_jstring(&mut env, "");
    }
    let Ok(rt) = runtime() else {
        return to_jstring(&mut env, "");
    };
    let resolved = rt.block_on(async move {
        let Ok((engine, api_key, lang)) = get_state_with_tmdb_ctx() else {
            return LogoFetchOutcome::TransientError;
        };
        fetch_media_logo_url(&engine, &api_key, &lang, &mt, media_id).await
    });
    let payload = match resolved {
        LogoFetchOutcome::Found(url) => url,
        LogoFetchOutcome::NoneConfirmed => LOGO_NONE_SENTINEL.to_string(),
        LogoFetchOutcome::TransientError => String::new(),
    };
    to_jstring(&mut env, &payload)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeClearStreamCache(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    let Ok(rt) = runtime() else {
        return JNI_FALSE;
    };
    let ok = rt.block_on(async {
        let (engine, streams_dir) = get_state().ok()?;
        let protected = engine.active_protected_substrings().await;
        let _removed = cache::clear_cache_root(&streams_dir, &protected);
        Some(())
    });
    if ok.is_some() { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeSetCacheLimitMb(
    _env: JNIEnv,
    _class: JClass,
    mb: jint,
) -> jboolean {
    let Ok(rt) = runtime() else {
        return JNI_FALSE;
    };
    let bytes = if mb > 0 {
        Some((mb as u64).saturating_mul(1024 * 1024))
    } else {
        None
    };
    let ok = rt.block_on(async move {
        let (engine, _) = get_state().ok()?;
        let streamer = engine.current_streamer().await;
        streamer.set_max_streams_bytes(bytes);
        let _ = streamer.enforce_cache_limit().await;
        Some(())
    });
    if ok.is_some() { JNI_TRUE } else { JNI_FALSE }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct TvExternalSubtitleDto {
    id: String,
    lang_code: String,
    lang_name: String,
    display_name: String,
    url: String,
    provider: String,
    is_sdh: bool,
    is_synced: bool,
    score: i32,
    release_name: Option<String>,
    format: String,
}

fn subtitle_format_from_url(url: &str) -> String {
    let base = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    if base.ends_with(".vtt") {
        "vtt".to_string()
    } else if base.ends_with(".ass") {
        "ass".to_string()
    } else if base.ends_with(".ssa") {
        "ssa".to_string()
    } else {
        "srt".to_string()
    }
}

fn to_external_subtitle_dto(sub: velvet_core::models::ExternalSubtitle) -> TvExternalSubtitleDto {
    let lang_name = velvet_core::subtitles::normalize_lang(&sub.lang_code)
        .map(|(_, name)| name.to_string())
        .unwrap_or_else(|| sub.display_name.clone());
    let format = subtitle_format_from_url(&sub.url);
    TvExternalSubtitleDto {
        id: sub.id,
        lang_code: sub.lang_code,
        lang_name,
        display_name: sub.display_name,
        url: sub.url,
        provider: sub.provider,
        is_sdh: sub.hearing_impaired,
        is_synced: sub.is_synced,
        score: sub.score,
        release_name: sub.release_name,
        format,
    }
}

fn sanitize_subtitle_cache_filename(cache_key: &str, content: &str) -> String {
    let mut safe = String::with_capacity(cache_key.len().min(80));
    let mut prev_underscore = false;
    for ch in cache_key.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            safe.push(ch);
            prev_underscore = false;
        } else if !prev_underscore && !safe.is_empty() {
            safe.push('_');
            prev_underscore = true;
        }
        if safe.len() >= 80 {
            break;
        }
    }
    while safe.ends_with('_') {
        safe.pop();
    }
    if safe.is_empty() {
        safe.push_str("sub");
    }
    let trimmed = content.trim_start_matches('\u{feff}').trim_start();
    let ext = if trimmed.starts_with("WEBVTT") {
        "vtt"
    } else {
        "srt"
    };
    format!("{safe}.{ext}")
}

fn write_subtitle_atomically(
    subs_dir: &Path,
    cache_key: &str,
    raw_content: &str,
) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(subs_dir)?;
    let cleaned = raw_content.trim_start_matches('\u{feff}');
    let filename = sanitize_subtitle_cache_filename(cache_key, cleaned);
    let target = subs_dir.join(&filename);
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = subs_dir.join(format!("{filename}.tmp.{}.{nonce}", std::process::id()));
    std::fs::write(&tmp, cleaned.as_bytes())?;
    if let Err(err) = std::fs::rename(&tmp, &target) {
        if cfg!(windows) && target.exists() {
            let _ = std::fs::remove_file(&target);
            std::fs::rename(&tmp, &target)?;
        } else {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
    }
    Ok(target)
}

#[allow(clippy::too_many_arguments)]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeFetchExternalSubtitles(
    mut env: JNIEnv,
    _class: JClass,
    media_type: JString,
    imdb_id: JString,
    tmdb_id: jlong,
    title: JString,
    season: jint,
    episode: jint,
    release_hint: JString,
) -> jstring {
    let mt = match jstring_to_rust(&mut env, &media_type) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let imdb = jstring_to_rust(&mut env, &imdb_id).unwrap_or_default();
    let title_s = jstring_to_rust(&mut env, &title).unwrap_or_default();
    let hint_s = jstring_to_rust(&mut env, &release_hint).unwrap_or_default();
    let tmdb_u64 = tmdb_id.max(0) as u64;
    let season_opt = if season > 0 { Some(season as u32) } else { None };
    let episode_opt = if episode > 0 { Some(episode as u32) } else { None };
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        let hint_opt = (!hint_s.trim().is_empty()).then_some(hint_s.as_str());
        let subs = engine
            .subtitles
            .fetch_subtitles(
                &mt,
                &imdb,
                tmdb_u64,
                &title_s,
                season_opt,
                episode_opt,
                hint_opt,
            )
            .await;
        Ok(subs
            .into_iter()
            .map(to_external_subtitle_dto)
            .collect::<Vec<_>>())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeDownloadSubtitleToCache(
    mut env: JNIEnv,
    _class: JClass,
    url: JString,
    cache_key: JString,
) -> jstring {
    let url_s = match jstring_to_rust(&mut env, &url) {
        Ok(s) => s.trim().to_string(),
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    if url_s.is_empty() {
        return throw_io_exception(&mut env, "Subtitle URL is empty");
    }
    let key_s = jstring_to_rust(&mut env, &cache_key).unwrap_or_default();
    let Ok(rt) = runtime() else {
        return throw_io_exception(&mut env, "Tokio runtime unavailable");
    };
    let result = rt.block_on(async move {
        let (engine, _) = get_state()?;
        let cache_root = get_cache_root()?;
        let content = engine.subtitles.download_subtitle(&url_s).await?;
        write_subtitle_atomically(&cache_root.join("subs"), &key_s, &content)
    });
    match result {
        Ok(path) => to_jstring(&mut env, &path.to_string_lossy()),
        Err(err) => throw_io_exception(&mut env, &format!("{err:#}")),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeShutdown(
    _env: JNIEnv,
    _class: JClass,
) {
    let taken = state_slot().lock().ok().and_then(|mut guard| guard.take());
    if let Some(state) = taken
        && let Ok(rt) = runtime()
    {
        rt.block_on(async move {
            state.engine.current_streamer().await.shutdown().await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_visitor_data_parses_sw_js_payload() {
        let sample = r#")]}'
[["foo","CgtKajZ1bncyZmtiMCjWjr_ZBjIKCgJJRBIEGgAg",123]]"#;
        let vd = extract_visitor_data_from_sw_js(sample).expect("visitorData extracted");
        assert!(vd.starts_with("Cg"));
        assert!(vd.len() >= 18);
    }

    #[test]
    fn merge_p2p_trackers_prepends_http_and_strips_https_and_prefix() {
        let merged = merge_p2p_trackers(&[
            "tracker:udp://example.com:80/announce".to_string(),
            "https://tracker.tamersunion.org:443/announce".to_string(),
            "http://tracker.opentrackr.org:1337/announce".to_string(),
            "not-a-tracker".to_string(),
        ]);
        assert!(merged.iter().any(|t| t.starts_with("http://")));
        assert!(merged.contains(&"udp://example.com:80/announce".to_string()));
        assert!(!merged.iter().any(|t| t.starts_with("https://")));
        assert!(!merged.iter().any(|t| t.starts_with("tracker:")));
        let unique: HashSet<&String> = merged.iter().collect();
        assert_eq!(unique.len(), merged.len());
    }

    #[test]
    fn parse_debrid_provider_maps_all_supported_names() {
        assert_eq!(parse_debrid_provider("realdebrid"), Some(DebridProvider::RealDebrid));
        assert_eq!(parse_debrid_provider("torbox"), Some(DebridProvider::TorBox));
        assert_eq!(parse_debrid_provider("alldebrid"), Some(DebridProvider::AllDebrid));
        assert_eq!(parse_debrid_provider("none"), None);
    }

    #[test]
    fn pick_best_logo_url_rejects_svg_and_prefers_user_then_en_then_null() {
        let logos = vec![
            TmdbLogoEntry {
                file_path: "/vector.svg".to_string(),
                iso_639_1: Some("en".to_string()),
                vote_average: 10.0,
                vote_count: 99,
                width: 1000,
                aspect_ratio: 2.5,
            },
            TmdbLogoEntry {
                file_path: "/null_logo.png".to_string(),
                iso_639_1: None,
                vote_average: 9.0,
                vote_count: 50,
                width: 800,
                aspect_ratio: 2.0,
            },
            TmdbLogoEntry {
                file_path: "/en_logo.png".to_string(),
                iso_639_1: Some("en".to_string()),
                vote_average: 6.0,
                vote_count: 10,
                width: 600,
                aspect_ratio: 2.2,
            },
            TmdbLogoEntry {
                file_path: "/fr_logo.png".to_string(),
                iso_639_1: Some("fr".to_string()),
                vote_average: 9.5,
                vote_count: 20,
                width: 700,
                aspect_ratio: 2.1,
            },
        ];
        assert_eq!(
            pick_best_logo_url(&logos, "en").as_deref(),
            Some("https://image.tmdb.org/t/p/w500/en_logo.png")
        );
        assert_eq!(
            pick_best_logo_url(&logos, "fr").as_deref(),
            Some("https://image.tmdb.org/t/p/w500/fr_logo.png")
        );
        assert_eq!(
            pick_best_logo_url(&logos[..2], "de").as_deref(),
            Some("https://image.tmdb.org/t/p/w500/null_logo.png")
        );
        assert_eq!(pick_best_logo_url(&logos[..1], "en"), None);

        // Anime fallback: accept non-en (ja) logo when no user_lang/en/null exists,
        // and prefer .png over .webp at the same language rank.
        let anime_logos = vec![
            TmdbLogoEntry {
                file_path: "/ja_logo.webp".to_string(),
                iso_639_1: Some("ja".to_string()),
                vote_average: 9.0,
                vote_count: 20,
                width: 700,
                aspect_ratio: 2.0,
            },
            TmdbLogoEntry {
                file_path: "/ja_logo.png".to_string(),
                iso_639_1: Some("ja".to_string()),
                vote_average: 6.0,
                vote_count: 5,
                width: 500,
                aspect_ratio: 2.0,
            },
        ];
        assert_eq!(
            pick_best_logo_url(&anime_logos, "en").as_deref(),
            Some("https://image.tmdb.org/t/p/w500/ja_logo.png")
        );
        assert_eq!(
            pick_best_logo_url(&anime_logos[..1], "en").as_deref(),
            Some("https://image.tmdb.org/t/p/w500/ja_logo.webp")
        );
    }

    #[test]
    fn parse_discover_query_filters_allowlisted_params_and_aliases() {
        assert_eq!(
            parse_category_source("discover_movie:878"),
            Some(RowSource::DiscoverMovie { genre_id: 878 })
        );
        assert_eq!(
            parse_category_source("discover_tv:18"),
            Some(RowSource::DiscoverTv { genre_id: 18 })
        );
        let parsed = parse_discover_query(
            "discover:movie?with_genres=28&with_origin_country=KR&api_key=evil&sort_by=vote_average.desc",
        )
        .expect("should parse discover query");
        assert_eq!(parsed.0, "movie");
        assert_eq!(
            parsed.1,
            vec![
                ("with_genres".to_string(), "28".to_string()),
                ("with_origin_country".to_string(), "KR".to_string()),
                ("sort_by".to_string(), "vote_average.desc".to_string()),
            ]
        );
        assert!(parse_discover_query("discover:person?with_genres=28").is_none());

        let anime_compound = parse_discover_query(
            "discover:tv?with_genres=16,10759&with_original_language=ja&sort_by=vote_average.desc&vote_count.gte=200",
        )
        .expect("should parse compound anime discover query");
        assert_eq!(anime_compound.0, "tv");
        assert_eq!(
            anime_compound.1,
            vec![
                ("with_genres".to_string(), "16,10759".to_string()),
                ("with_original_language".to_string(), "ja".to_string()),
                ("sort_by".to_string(), "vote_average.desc".to_string()),
                ("vote_count.gte".to_string(), "200".to_string()),
            ]
        );
    }

    #[test]
    fn subtitle_cache_filename_sanitizes_and_detects_vtt_vs_srt() {
        assert_eq!(
            sanitize_subtitle_cache_filename("../../evil/key:en?v=1", "1\n00:00:01,000 --> 00:00:02,000\nHi"),
            "evil_key_en_v_1.srt"
        );
        assert_eq!(
            sanitize_subtitle_cache_filename("tt1234567_S01E02_en", "\u{feff}WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi"),
            "tt1234567_S01E02_en.vtt"
        );
        assert_eq!(sanitize_subtitle_cache_filename("///..///", "1\nHi"), "sub.srt");
        let long_key = "a".repeat(120);
        let long_name = sanitize_subtitle_cache_filename(&long_key, "1\nHi");
        assert_eq!(long_name.len(), 84); // 80 chars + ".srt"
    }

    #[test]
    fn subtitle_dto_serializes_expected_camel_case_fields() {
        let dto = to_external_subtitle_dto(velvet_core::models::ExternalSubtitle {
            id: "osv3_42".to_string(),
            provider: "opensubtitles-v3".to_string(),
            lang_code: "en".to_string(),
            display_name: "English".to_string(),
            url: "https://example.com/sub.vtt?token=abc".to_string(),
            score: 640,
            release_name: Some("Show.S01E01.1080p.WEB-DL-FLUX".to_string()),
            fps_milli: Some(23976),
            is_synced: true,
            hearing_impaired: true,
        });
        let val = serde_json::to_value(&dto).expect("serialize subtitle dto");
        assert_eq!(val["id"], "osv3_42");
        assert_eq!(val["langCode"], "en");
        assert_eq!(val["langName"], "English");
        assert_eq!(val["displayName"], "English");
        assert_eq!(val["url"], "https://example.com/sub.vtt?token=abc");
        assert_eq!(val["provider"], "opensubtitles-v3");
        assert_eq!(val["isSdh"], true);
        assert_eq!(val["isSynced"], true);
        assert_eq!(val["score"], 640);
        assert_eq!(val["releaseName"], "Show.S01E01.1080p.WEB-DL-FLUX");
        assert_eq!(val["format"], "vtt");
    }

    #[test]
    fn write_subtitle_atomically_strips_utf8_bom() {
        let dir = std::env::temp_dir().join(format!("velvet_tv_subs_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = write_subtitle_atomically(&dir, "movie:123:en", "\u{feff}WEBVTT\n\nHi")
            .expect("write subtitle");
        assert!(path.ends_with("movie_123_en.vtt"));
        let saved = std::fs::read_to_string(&path).expect("read subtitle");
        assert!(!saved.starts_with('\u{feff}'));
        assert!(saved.starts_with("WEBVTT"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_category_source_supports_anime_regional_and_genre_keys() {
        assert_eq!(
            parse_category_source("anime_popular"),
            Some(RowSource::AnimePopular {
                kind: AnimeKind::Seasons,
                year: None,
                season: AnimeSeason::All,
            })
        );
        assert_eq!(
            parse_category_source("anime_movie_genre:28"),
            Some(RowSource::AnimeGenre {
                kind: AnimeKind::Movies,
                genre_id: 28,
                year: None,
                season: AnimeSeason::All,
            })
        );
        assert_eq!(
            parse_category_source("anime_studio:10342"),
            Some(RowSource::AnimeStudio { studio_id: 10342 })
        );
        assert_eq!(
            parse_category_source("local_movies:id"),
            Some(RowSource::LocalCountryMovies {
                country_code: "ID".to_string(),
            })
        );
        assert_eq!(
            parse_category_source("local_series:kr"),
            Some(RowSource::LocalCountrySeries {
                country_code: "KR".to_string(),
            })
        );
        assert_eq!(parse_category_source("local_movies:invalid"), None);
        assert_eq!(
            parse_category_source("rec:tv:95396"),
            Some(RowSource::DetailRecommendations {
                media_type: "tv".to_string(),
                id: 95396,
            })
        );
        assert_eq!(
            parse_category_source("similar:movie:157336"),
            Some(RowSource::DetailSimilar {
                media_type: "movie".to_string(),
                id: 157336,
            })
        );
    }

    #[tokio::test]
    #[ignore = "live network probe for YouTube VISIONOS HLS trailer playback"]
    async fn live_trailer_resolution_visionos_returns_200_hls() {
        let dir = std::env::temp_dir().join(format!("velvet_tv_trailer_test_{}", std::process::id()));
        let engine = VelvetEngine::init(String::new(), dir.join("streams"), 0)
            .await
            .expect("init engine");
        for key in ["YoHD9XEInc0", "d9MyW72ELq0"] {
            let dto = resolve_trailer_info_inner(&engine, key, "", "", "", "movie")
                .await
                .unwrap_or_else(|| panic!("expected trailer for {key}"));
            assert!(dto.is_hls, "expected HLS manifest for {key}, got {}", dto.url);
            assert_eq!(dto.user_agent, YT_VISIONOS_UA);
            let resp = engine
                .torrentio
                .http_client()
                .get(&dto.url)
                .header("User-Agent", &dto.user_agent)
                .send()
                .await
                .expect("fetch hls master");
            assert!(resp.status().is_success(), "HTTP {}", resp.status());
            let body = resp.text().await.expect("master body");
            assert!(body.contains("#EXTM3U"), "valid m3u8 manifest");
            assert!(body.contains("avc1"), "H.264 stream available for TV decoder");
        }
        engine.current_streamer().await.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    #[ignore = "live network probe for CDN + P2P stream resolution and HTTP 206 playback"]
    async fn live_cdn_and_p2p_stream_resolution_and_http_range() {
        let dir = std::env::temp_dir().join(format!("velvet_tv_p2p_test_{}", std::process::id()));
        let engine = VelvetEngine::init(String::new(), dir.join("streams"), 0)
            .await
            .expect("init engine");
        let harbor = default_tv_harbor_settings();
        let streams = engine
            .resolve_streams_with_http_and_context_hint(
                &harbor,
                "movie",
                "tt1375666",
                None,
                None,
                Some("en"),
                &HashMap::new(),
                None,
                Some(("Inception", Some("2010"), Some(27205))),
            )
            .await
            .expect("resolve streams");
        let cdn: Vec<_> = streams.iter().filter(|s| s.is_http_cdn).collect();
        let p2p: Vec<_> = streams
            .iter()
            .filter(|s| !s.is_http_cdn && s.info_hash.len() == 40)
            .collect();
        eprintln!(
            "Resolved Inception total={} cdn={} p2p={}",
            streams.len(),
            cdn.len(),
            p2p.len()
        );
        assert!(!p2p.is_empty(), "expected P2P streams for Inception");

        // Pick highest-seeded 1080p/720p P2P stream and verify start + HTTP 206 bytes on 127.0.0.1
        let best_p2p = p2p
            .iter()
            .max_by_key(|s| s.seeders)
            .copied()
            .expect("best p2p");
        let req = StartStreamRequestDto {
            info_hash: best_p2p.info_hash.clone(),
            file_idx: best_p2p.file_idx,
            trackers: best_p2p.trackers.clone(),
            filename: best_p2p.filename.clone(),
            is_debrid_cached: false,
        };
        let info = start_p2p_or_debrid_stream(&engine, None, req)
            .await
            .expect("start p2p stream");
        eprintln!(
            "P2P READY: url={} file={} size={} dl={} peers={}",
            info.stream_url, info.file_name, info.file_size, info.downloaded_bytes, info.peers_live
        );
        let resp = engine
            .torrentio
            .http_client()
            .get(&info.stream_url)
            .header("Range", "bytes=0-16383")
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .expect("HTTP GET range on local stream server");
        assert_eq!(resp.status().as_u16(), 206);
        assert_eq!(
            resp.headers()
                .get("accept-ranges")
                .and_then(|v| v.to_str().ok()),
            Some("bytes")
        );
        let bytes = resp.bytes().await.expect("read first 16KB of P2P video");
        assert_eq!(bytes.len(), 16384);
        eprintln!("P2P HTTP 206 verified: {} bytes read", bytes.len());
        let _ = engine.stop_stream(&info.info_hash).await;
        engine.current_streamer().await.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
