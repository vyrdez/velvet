pub mod models;
pub mod streamer;
pub mod subtitles;
pub mod tmdb;
pub mod torrentio;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use models::{
    ActiveStreamInfo, EpisodeItem, ExternalSubtitle, HomeFeed, MediaDetail, MediaItem, StreamSource,
};
use streamer::StreamEngine;
use subtitles::SubtitleClient;
use tmdb::TmdbClient;
use torrentio::TorrentioClient;

#[derive(Clone)]
pub struct VelvetEngine {
    pub tmdb: TmdbClient,
    pub torrentio: TorrentioClient,
    pub subtitles: SubtitleClient,
    pub streamer: Arc<StreamEngine>,
}

impl VelvetEngine {
    pub async fn init(tmdb_api_key: String, cache_dir: PathBuf, stream_port: u16) -> Result<Self> {
        let tmdb = TmdbClient::new(tmdb_api_key)?;
        let torrentio = TorrentioClient::new()?;
        let subtitles = SubtitleClient::new()?;
        let streamer = StreamEngine::start(cache_dir, stream_port).await?;
        Ok(Self {
            tmdb,
            torrentio,
            subtitles,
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

    #[allow(clippy::too_many_arguments)]
    pub async fn fetch_subtitles(
        &self,
        media_type: &str,
        imdb_id: &str,
        tmdb_id: u64,
        title: &str,
        season: Option<u32>,
        episode: Option<u32>,
        release_hint: Option<&str>,
    ) -> Vec<ExternalSubtitle> {
        self.subtitles
            .fetch_subtitles(media_type, imdb_id, tmdb_id, title, season, episode, release_hint)
            .await
    }

    pub async fn download_subtitle(&self, url: &str) -> anyhow::Result<String> {
        self.subtitles.download_subtitle(url).await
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

    pub async fn warm_stream(
        &self,
        info_hash: &str,
        file_idx: Option<usize>,
        byte_offset: u64,
        ahead_bytes: u64,
    ) {
        self.streamer
            .warm_stream(info_hash, file_idx, byte_offset, ahead_bytes)
            .await
    }

    pub async fn stop_stream(&self, info_hash: &str) -> Result<()> {
        self.streamer.stop_stream(info_hash).await
    }
}