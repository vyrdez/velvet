use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jlong, jstring};
use serde::Deserialize;
use serde_json::Value;
use tokio::runtime::Runtime;
use velvet_core::models::{AnimeKind, AnimeSeason, MediaItem, RowSource};
use velvet_core::profiles::MaturityLevel;
use velvet_core::{HarborSettings, HttpBackendConfig, VelvetEngine, cache};

/// Default rolling stream cache cap on Android TV (1 GiB).
const DEFAULT_TV_CACHE_BYTES: u64 = 1024 * 1024 * 1024;
const P2P_START_TIMEOUT: Duration = Duration::from_secs(25);
const TRAILER_RESOLVE_TIMEOUT: Duration = Duration::from_secs(6);
const TRAILER_HTTP_TIMEOUT: Duration = Duration::from_secs(3);
const YT_ANDROID_UA: &str = "com.google.android.youtube/20.10.38 (Linux; U; Android 11) gzip";
const YT_IOS_UA: &str =
    "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";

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
    streams_dir: PathBuf,
    harbor: HarborSettings,
    preferred_audio_lang: Option<String>,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static STATE: OnceLock<Mutex<Option<TvState>>> = OnceLock::new();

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

fn get_state() -> anyhow::Result<(Arc<VelvetEngine>, PathBuf)> {
    let guard = state_slot()
        .lock()
        .map_err(|_| anyhow::anyhow!("TV engine state mutex poisoned"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("VelvetEngine not initialized"))?;
    Ok((Arc::clone(&state.engine), state.streams_dir.clone()))
}

fn get_resolve_context() -> anyhow::Result<(Arc<VelvetEngine>, HarborSettings, Option<String>)> {
    let guard = state_slot()
        .lock()
        .map_err(|_| anyhow::anyhow!("TV engine state mutex poisoned"))?;
    let state = guard
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("VelvetEngine not initialized"))?;
    Ok((
        Arc::clone(&state.engine),
        state.harbor.clone(),
        state.preferred_audio_lang.clone(),
    ))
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
}

fn normalize_prefer_codec(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "any" || trimmed == "auto" {
        "auto".to_string()
    } else {
        trimmed
    }
}

fn apply_harbor_patch(state: &mut TvState, patch: TvHarborPatchDto) {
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
        state.preferred_audio_lang = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("auto") {
            None
        } else {
            Some(trimmed.to_ascii_lowercase())
        };
    }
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

fn extract_best_trailer_url(resp: &Value, video_id: &str, client_label: &str) -> Option<String> {
    let status = resp
        .pointer("/playabilityStatus/status")
        .and_then(Value::as_str)
        .unwrap_or("UNKNOWN");
    if status != "OK" {
        jlog_warn!("InnerTube player not playable video_id={video_id} client={client_label} status={status}");
        return None;
    }

    // 1. Prefer HLS manifest (single URL with video + audio + adaptive quality up to 1080p).
    if let Some(hls) = resp
        .pointer("/streamingData/hlsManifestUrl")
        .and_then(Value::as_str)
        && (hls.starts_with("http://") || hls.starts_with("https://"))
    {
        jlog_info!("Resolved trailer HLS video_id={video_id} client={client_label}");
        return Some(hls.to_owned());
    }

    // 2. Prefer muxed MP4 (single URL with video + audio, e.g. 720p itag 22).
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
            jlog_info!("Resolved trailer muxed MP4 video_id={video_id} client={client_label} h={h}");
            return Some(url);
        }
    }

    // 3. Fallback to adaptive video/mp4 (H.264 preferred for hardware decode on TV emulators).
    if let Some(formats) = resp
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
            jlog_info!("Resolved trailer adaptive MP4 video_id={video_id} client={client_label} h={h}");
            return Some(url);
        }
    }

    jlog_warn!("InnerTube returned no playable trailer URL video_id={video_id} client={client_label}");
    None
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

async fn innertube_player_url(engine: &VelvetEngine, video_id: &str) -> Option<String> {
    let client = engine.torrentio.http_client();
    // Try IOS first because it often returns hlsManifestUrl (video+audio adaptive).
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
        && let Some(url) = extract_best_trailer_url(&json, video_id, "IOS")
    {
        return Some(url);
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
    extract_best_trailer_url(&json, video_id, "ANDROID")
}

async fn resolve_trailer_url_inner(
    engine: &VelvetEngine,
    trailer_key: &str,
    title: &str,
    english_title: &str,
    year: &str,
    media_type: &str,
) -> Option<String> {
    let key = trailer_key.trim();
    if !key.is_empty()
        && let Some(url) = innertube_player_url(engine, key).await
    {
        return Some(url);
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
            && let Some(url) = innertube_player_url(engine, &vid).await
        {
            return Some(url);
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
    if let Some(id_str) = key.strip_prefix("movie:") {
        return id_str
            .parse::<u32>()
            .ok()
            .map(|genre_id| RowSource::DiscoverMovie { genre_id });
    }
    if let Some(id_str) = key.strip_prefix("tv:") {
        return id_str
            .parse::<u32>()
            .ok()
            .map(|genre_id| RowSource::DiscoverTv { genre_id });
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

fn region_to_origin_country(raw: &str) -> Option<&str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "all" | "global" => None,
        "korean" | "korea" | "kr" => Some("KR"),
        "japanese" | "japan" | "jp" => Some("JP"),
        "asian" | "asia" => Some("KR|JP|CN|TW|TH"),
        other => {
            let trimmed = other.trim();
            if trimmed.len() == 2 && trimmed.chars().all(|c| c.is_ascii_alphabetic()) {
                Some(raw.trim())
            } else {
                None
            }
        }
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

    let streams_dir = PathBuf::from(dir_str).join("streams");
    let _ = std::fs::create_dir_all(&streams_dir);
    let port = if (0..=65535).contains(&stream_port) {
        stream_port as u16
    } else {
        47910
    };

    // Fast path: already initialized — just update TMDB key if provided.
    if let Ok(guard) = state_slot().lock()
        && let Some(existing) = guard.as_ref()
    {
        if !api_key.is_empty() {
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

    match rt.block_on(async {
        let engine = VelvetEngine::init(api_key, streams_dir.clone(), port).await?;
        let streamer = engine.current_streamer().await;
        streamer.set_max_streams_bytes(Some(DEFAULT_TV_CACHE_BYTES));
        let base_url = streamer.base_url().to_owned();
        Ok::<_, anyhow::Error>((engine, base_url))
    }) {
        Ok((engine, base_url)) => {
            let harbor = default_tv_harbor_settings();
            jlog_info!(
                "nativeInit OK stream_server={base_url} cache_dir={} builtin_backends={} use_cdn_first={}",
                streams_dir.display(),
                harbor.http_backends.len(),
                harbor.use_cdn_first
            );
            if let Ok(mut guard) = state_slot().lock() {
                *guard = Some(TvState {
                    engine: Arc::new(engine),
                    streams_dir,
                    harbor,
                    preferred_audio_lang: None,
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
        let (engine, _) = get_state()?;
        engine.get_home_feed().await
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
        let (engine, _) = get_state()?;
        engine.get_media_detail(&mt, media_id).await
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

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_velvet_tv_data_VelvetNativeJni_nativeResolveStreams(
    mut env: JNIEnv,
    _class: JClass,
    media_type: JString,
    imdb_id: JString,
    season: jint,
    episode: jint,
) -> jstring {
    let mt = match jstring_to_rust(&mut env, &media_type) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let imdb = match jstring_to_rust(&mut env, &imdb_id) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let season_opt = if season > 0 { Some(season as u32) } else { None };
    let episode_opt = if episode > 0 { Some(episode as u32) } else { None };
    run_json(&mut env, async move {
        let (engine, harbor, preferred_audio_lang) = get_resolve_context()?;
        let enabled_backends = harbor.http_backends.iter().filter(|b| b.enabled).count();
        jlog_info!(
            "nativeResolveStreams mt={mt} imdb={imdb} s={season_opt:?} e={episode_opt:?} http={} cdn_first={} enabled_backends={enabled_backends}",
            harbor.http_streams_enabled,
            harbor.use_cdn_first
        );
        let raw = engine
            .resolve_streams_with_http_and_context_hint(
                &harbor,
                &mt,
                &imdb,
                season_opt,
                episode_opt,
                preferred_audio_lang.as_deref(),
                &HashMap::new(),
                None,
                None,
            )
            .await?;
        let codec_pref = normalize_prefer_codec(&harbor.prefer_codec);
        let streams = velvet_core::filter_streams_by_settings(
            raw,
            harbor.exclude_cam_ts,
            harbor.max_stream_gb,
            &codec_pref,
            harbor.prefer_hdr,
        );
        let cdn_count = streams.iter().filter(|s| s.is_http_cdn).count();
        let p2p_count = streams.len().saturating_sub(cdn_count);
        let top = streams.first().map(|s| {
            format!(
                "{} [{}] cdn={}",
                s.quality,
                s.http_backend_name.as_deref().unwrap_or(&s.provider),
                s.is_http_cdn
            )
        });
        jlog_info!(
            "nativeResolveStreams done total={} cdn={cdn_count} p2p={p2p_count} top={top:?}",
            streams.len()
        );
        Ok(streams)
    })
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
        let (engine, _) = get_state()?;
        let base_url = engine.current_streamer().await.base_url().to_owned();
        jlog_info!(
            "nativeStartStream hash={} file_idx={:?} trackers={} server={base_url}",
            req.info_hash,
            req.file_idx,
            req.trackers.len()
        );
        match tokio::time::timeout(
            P2P_START_TIMEOUT,
            engine.start_stream(&req.info_hash, req.file_idx, &req.trackers),
        )
        .await
        {
            Ok(Ok(info)) => {
                jlog_info!(
                    "nativeStartStream READY url={} file={} size={} bytes_dl={} peers={} state={}",
                    info.stream_url,
                    info.file_name,
                    info.file_size,
                    info.downloaded_bytes,
                    info.peers_live,
                    info.state
                );
                Ok(info)
            }
            Ok(Err(err)) => {
                jlog_error!("nativeStartStream FAILED hash={}: {err:#}", req.info_hash);
                Err(err)
            }
            Err(_) => {
                jlog_error!(
                    "nativeStartStream TIMEOUT ({}s) hash={}",
                    P2P_START_TIMEOUT.as_secs(),
                    req.info_hash
                );
                let _ = engine.stop_stream(&req.info_hash).await;
                Err(anyhow::anyhow!(
                    "Timed out waiting for torrent metadata ({}s)",
                    P2P_START_TIMEOUT.as_secs()
                ))
            }
        }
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
            resolve_trailer_url_inner(&engine, &key, &title_s, &en_s, &year_s, &mt_s),
        )
        .await
        {
            Ok(url) => url,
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
    let Ok(mut guard) = state_slot().lock() else {
        return JNI_FALSE;
    };
    let Some(state) = guard.as_mut() else {
        jlog_warn!("nativeApplyHarborSettings called before nativeInit");
        return JNI_FALSE;
    };
    apply_harbor_patch(state, patch);
    jlog_info!(
        "nativeApplyHarborSettings OK cdn_first={} http={} backends={} enabled={} max_gb={} hdr={} codec={}",
        state.harbor.use_cdn_first,
        state.harbor.http_streams_enabled,
        state.harbor.http_backends.len(),
        state.harbor.http_backends.iter().filter(|b| b.enabled).count(),
        state.harbor.max_stream_gb,
        state.harbor.prefer_hdr,
        state.harbor.prefer_codec
    );
    JNI_TRUE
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
    let origin = region_to_origin_country(&region_raw).map(str::to_ascii_uppercase);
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
    mut env: JNIEnv,
    _class: JClass,
    category: JString,
) -> jstring {
    let cat_raw = match jstring_to_rust(&mut env, &category) {
        Ok(s) => s,
        Err(err) => return throw_io_exception(&mut env, &err.to_string()),
    };
    let Some(source) = parse_category_source(&cat_raw) else {
        return throw_io_exception(&mut env, &format!("Unknown category: {cat_raw}"));
    };
    run_json(&mut env, async move {
        let (engine, _) = get_state()?;
        engine.tmdb.fetch_row_page(&source, 1).await
    })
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
