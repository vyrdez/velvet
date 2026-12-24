use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jlong, jstring};
use serde::Deserialize;
use tokio::runtime::Runtime;
use velvet_core::models::{AnimeKind, AnimeSeason, MediaItem, RowSource};
use velvet_core::profiles::MaturityLevel;
use velvet_core::{VelvetEngine, cache};

/// Default rolling stream cache cap on Android TV (1 GiB).
const DEFAULT_TV_CACHE_BYTES: u64 = 1024 * 1024 * 1024;

struct TvState {
    engine: Arc<VelvetEngine>,
    streams_dir: PathBuf,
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
            tracing::error!("JNI new_string failed: {err}");
            std::ptr::null_mut()
        }
    }
}

fn throw_io_exception(env: &mut JNIEnv, msg: &str) -> jstring {
    tracing::error!("VelvetTV JNI error: {msg}");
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
        engine
            .current_streamer()
            .await
            .set_max_streams_bytes(Some(DEFAULT_TV_CACHE_BYTES));
        Ok::<_, anyhow::Error>(engine)
    }) {
        Ok(engine) => {
            if let Ok(mut guard) = state_slot().lock() {
                *guard = Some(TvState {
                    engine: Arc::new(engine),
                    streams_dir,
                });
                JNI_TRUE
            } else {
                JNI_FALSE
            }
        }
        Err(err) => {
            tracing::error!("VelvetEngine::init failed: {err:#}");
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
        let (engine, _) = get_state()?;
        engine
            .resolve_streams(&mt, &imdb, season_opt, episode_opt)
            .await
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
        engine
            .start_stream(&req.info_hash, req.file_idx, &req.trackers)
            .await
    })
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
