use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use tower_http::cors::CorsLayer;
use tracing::info;
use velvet_core::VelvetEngine;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info,librqbit=warn".into()))
        .init();

    let api_key = std::env::var("TMDB_API_KEY")
        .expect("TMDB_API_KEY must be set in .env or environment");
    let cache_dir = std::env::temp_dir().join("velvet-cache");
    let engine = Arc::new(VelvetEngine::init(api_key, cache_dir, 47910).await?);

    let app = Router::new()
        .route("/api/home", get(api_home))
        .route("/api/search", get(api_search))
        .route("/api/detail/{media_type}/{id}", get(api_detail))
        .route("/api/tv/{id}/season/{season}", get(api_season))
        .route("/api/streams", get(api_streams))
        .route("/api/stream/start", post(api_stream_start))
        .route("/api/stream/stats/{info_hash}", get(api_stream_stats))
        .route("/api/stream/stop/{info_hash}", post(api_stream_stop))
        .layer(CorsLayer::permissive())
        .with_state(engine);

    let port: u16 = std::env::var("VELVET_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(47900);
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    info!("Velvet API server listening on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

type ApiResult<T> = Result<Json<T>, (StatusCode, String)>;

fn map_err(e: anyhow::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn api_home(State(engine): State<Arc<VelvetEngine>>) -> ApiResult<velvet_core::models::HomeFeed> {
    engine.get_home_feed().await.map(Json).map_err(map_err)
}

#[derive(Deserialize)]
struct SearchParams {
    q: String,
    page: Option<u32>,
}

async fn api_search(
    State(engine): State<Arc<VelvetEngine>>,
    Query(p): Query<SearchParams>,
) -> ApiResult<Vec<velvet_core::models::MediaItem>> {
    engine.search_media(&p.q, p.page.unwrap_or(1)).await.map(Json).map_err(map_err)
}

async fn api_detail(
    State(engine): State<Arc<VelvetEngine>>,
    Path((media_type, id)): Path<(String, u64)>,
) -> ApiResult<velvet_core::models::MediaDetail> {
    engine.get_media_detail(&media_type, id).await.map(Json).map_err(map_err)
}

async fn api_season(
    State(engine): State<Arc<VelvetEngine>>,
    Path((id, season)): Path<(u64, u32)>,
) -> ApiResult<Vec<velvet_core::models::EpisodeItem>> {
    engine.get_season_episodes(id, season).await.map(Json).map_err(map_err)
}

#[derive(Deserialize)]
struct StreamsParams {
    media_type: String,
    imdb_id: String,
    season: Option<u32>,
    episode: Option<u32>,
}

async fn api_streams(
    State(engine): State<Arc<VelvetEngine>>,
    Query(p): Query<StreamsParams>,
) -> ApiResult<Vec<velvet_core::models::StreamSource>> {
    engine
        .resolve_streams(&p.media_type, &p.imdb_id, p.season, p.episode)
        .await
        .map(Json)
        .map_err(map_err)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartStreamBody {
    info_hash: String,
    file_idx: Option<usize>,
    #[serde(default)]
    trackers: Vec<String>,
}

async fn api_stream_start(
    State(engine): State<Arc<VelvetEngine>>,
    Json(body): Json<StartStreamBody>,
) -> ApiResult<velvet_core::models::ActiveStreamInfo> {
    engine
        .start_stream(&body.info_hash, body.file_idx, &body.trackers)
        .await
        .map(Json)
        .map_err(map_err)
}

async fn api_stream_stats(
    State(engine): State<Arc<VelvetEngine>>,
    Path(info_hash): Path<String>,
) -> ApiResult<velvet_core::models::ActiveStreamInfo> {
    engine
        .get_stream_stats(&info_hash)
        .await
        .map(Json)
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Stream not found".into()))
}

async fn api_stream_stop(
    State(engine): State<Arc<VelvetEngine>>,
    Path(info_hash): Path<String>,
) -> ApiResult<serde_json::Value> {
    engine.stop_stream(&info_hash).await.map_err(map_err)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}
