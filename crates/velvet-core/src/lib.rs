pub mod models;
pub mod streamer;
pub mod tmdb;
pub mod torrentio;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use models::{ActiveStreamInfo, EpisodeItem, HomeFeed, MediaDetail, MediaItem, StreamSource};
use streamer::StreamEngine;
use tmdb::TmdbClient;
use torrentio::TorrentioClient;

#[derive(Clone)]
pub struct VelvetEngine {
    pub tmdb: TmdbClient,
    pub torrentio: TorrentioClient,
    pub streamer: Arc<StreamEngine>,
}

impl VelvetEngine {
    pub async fn init(tmdb_api_key: String, cache_dir: PathBuf, stream_port: u16) -> Result<Self> {
        let tmdb = TmdbClient::new(tmdb_api_key)?;
        let torrentio = TorrentioClient::new()?;
        let streamer = StreamEngine::start(cache_dir, stream_port).await?;
        Ok(Self {
            tmdb,
            torrentio,
            streamer,
        })
    }

    pub async fn get_home_feed(&self) -> Result<HomeFeed> {
        self.tmdb.get_home_feed().await
    }

    pub async fn search_media(&self, query: &str, page: u32) -> Result<Vec<MediaItem>> {
        self.tmdb.search(query, page).await
    }

    pub async fn get_media_detail(&self, media_type: &str, id: u64) -> Result<MediaDetail> {
        self.tmdb.get_detail(media_type, id).await
    }

    pub async fn get_season_episodes(&self, tv_id: u64, season: u32) -> Result<Vec<EpisodeItem>> {
        self.tmdb.get_season_episodes(tv_id, season).await
    }

    pub async fn resolve_streams(
        &self,
        media_type: &str,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Result<Vec<StreamSource>> {
        self.torrentio
            .resolve_streams(media_type, imdb_id, season, episode)
            .await
    }

    pub async fn start_stream(
        &self,
        info_hash: &str,
        file_idx: Option<usize>,
        trackers: &[String],
    ) -> Result<ActiveStreamInfo> {
        self.streamer
            .prepare_stream(info_hash, file_idx, trackers)
            .await
    }

    pub async fn get_stream_stats(&self, info_hash: &str) -> Option<ActiveStreamInfo> {
        self.streamer.get_stats(info_hash).await
    }

    pub async fn stop_stream(&self, info_hash: &str) -> Result<()> {
        self.streamer.stop_stream(info_hash).await
    }
}
