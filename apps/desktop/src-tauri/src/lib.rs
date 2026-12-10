mod mpv;

use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mpv::MpvStatus;
use tauri::{Manager, State};
use tracing::{error, info};
use velvet_core::VelvetEngine;
use velvet_core::models::{
    ActiveStreamInfo, EpisodeItem, HomeFeed, MediaDetail, MediaItem, StreamSource,
};

struct AppState {
    engine: Result<Arc<VelvetEngine>, String>,
}

impl AppState {
    fn engine(&self) -> Result<&Arc<VelvetEngine>, String> {
        self.engine.as_ref().map_err(Clone::clone)
    }
}

fn load_env_files() {
    // 1. Standard dotenvy upward search from current working directory (finds workspace root .env)
    if let Ok(path) = dotenvy::dotenv() {
        info!(path = %path.display(), "Loaded environment from .env");
        return;
    }

    // 2. Executable directory (and ancestors for dev target/debug layouts)
    if let Ok(exe) = env::current_exe() {
        for ancestor in exe.ancestors().skip(1).take(6) {
            let candidate = ancestor.join(".env");
            if candidate.is_file() && dotenvy::from_path(&candidate).is_ok() {
                info!(path = %candidate.display(), "Loaded environment from executable ancestor .env");
                return;
            }
        }
    }

    // 3. Compile-time workspace root fallback (apps/desktop/src-tauri/../../../.env)
    let workspace_env = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join(".env");
    if workspace_env.is_file() && dotenvy::from_path(&workspace_env).is_ok() {
        info!(path = %workspace_env.display(), "Loaded environment from workspace root .env");
    }
}

async fn init_engine() -> Result<Arc<VelvetEngine>, String> {
    let api_key = env::var("TMDB_API_KEY")
        .map_err(|_| "TMDB_API_KEY must be set in .env or environment".to_string())?;

    let cache_dir = env::var("VELVET_CACHE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| env::temp_dir().join("velvet-cache"));

    let stream_port: u16 = env::var("VELVET_STREAM_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(47910);

    let engine = VelvetEngine::init(api_key, cache_dir, stream_port)
        .await
        .map_err(|e| format!("Failed to initialize VelvetEngine: {e}"))?;

    Ok(Arc::new(engine))
}

#[tauri::command]
async fn get_home_feed(state: State<'_, AppState>) -> Result<HomeFeed, String> {
    state
        .engine()?
        .get_home_feed()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn search_media(
    state: State<'_, AppState>,
    query: String,
    page: u32,
) -> Result<Vec<MediaItem>, String> {
    state
        .engine()?
        .search_media(&query, page)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_media_detail(
    state: State<'_, AppState>,
    media_type: String,
    id: u64,
) -> Result<MediaDetail, String> {
    state
        .engine()?
        .get_media_detail(&media_type, id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_season_episodes(
    state: State<'_, AppState>,
    tv_id: u64,
    season: u32,
) -> Result<Vec<EpisodeItem>, String> {
    state
        .engine()?
        .get_season_episodes(tv_id, season)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn resolve_streams(
    state: State<'_, AppState>,
    media_type: String,
    imdb_id: String,
    season: Option<u32>,
    episode: Option<u32>,
) -> Result<Vec<StreamSource>, String> {
    state
        .engine()?
        .resolve_streams(&media_type, &imdb_id, season, episode)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_stream(
    state: State<'_, AppState>,
    info_hash: String,
    file_idx: Option<usize>,
    trackers: Vec<String>,
) -> Result<ActiveStreamInfo, String> {
    state
        .engine()?
        .start_stream(&info_hash, file_idx, &trackers)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_stream_stats(
    state: State<'_, AppState>,
    info_hash: String,
) -> Result<Option<ActiveStreamInfo>, String> {
    Ok(state.engine()?.get_stream_stats(&info_hash).await)
}

#[tauri::command]
async fn stop_stream(state: State<'_, AppState>, info_hash: String) -> Result<(), String> {
    state
        .engine()?
        .stop_stream(&info_hash)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_mpv_status() -> MpvStatus {
    mpv::get_status()
}

#[tauri::command]
fn launch_mpv(stream_url: String, title: String) -> Result<(), String> {
    mpv::launch(&stream_url, &title)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(env::var("RUST_LOG").unwrap_or_else(|_| "info,librqbit=warn".into()))
        .try_init();

    load_env_files();

    tauri::Builder::default()
        .setup(|app| {
            let engine = tauri::async_runtime::block_on(init_engine());
            if let Err(ref err) = engine {
                error!(error = %err, "VelvetEngine initialization failed");
            } else {
                info!("VelvetEngine initialized successfully");
            }
            app.manage(AppState { engine });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_home_feed,
            search_media,
            get_media_detail,
            get_season_episodes,
            resolve_streams,
            start_stream,
            get_stream_stats,
            stop_stream,
            get_mpv_status,
            launch_mpv,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Velvet desktop application");
}
