pub mod cache;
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
use tokio::sync::RwLock;
use torrentio::TorrentioClient;

#[derive(Clone)]
pub struct VelvetEngine {
    pub tmdb: TmdbClient,
    pub torrentio: TorrentioClient,
    pub subtitles: SubtitleClient,
    streamer: Arc<RwLock<Arc<StreamEngine>>>,
    stream_port: u16,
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
            streamer: Arc::new(RwLock::new(streamer)),
            stream_port,
        })
    }

    pub async fn current_streamer(&self) -> Arc<StreamEngine> {
        Arc::clone(&*self.streamer.read().await)
    }

    pub async fn set_max_cache_bytes(&self, max_total_bytes: Option<u64>) {
        let streams_cap = cache::streams_cache_cap_bytes(max_total_bytes);
        let streamer = self.current_streamer().await;
        streamer.set_max_streams_bytes(streams_cap);
        let _ = streamer.enforce_cache_limit().await;
    }

    pub async fn has_active_streams(&self) -> bool {
        self.current_streamer().await.has_active_streams().await
    }

    pub async fn active_protected_substrings(&self) -> Vec<String> {
        self.current_streamer().await.active_protected_substrings().await
    }

    /// Re-initializes the underlying `StreamEngine` to point at `new_streams_dir`.
    /// Call when playback is idle so active streams are never disrupted.
    pub async fn reinit_streamer(
        &self,
        new_streams_dir: PathBuf,
        max_total_bytes: Option<u64>,
    ) -> Result<()> {
        {
            let old = self.current_streamer().await;
            old.shutdown().await;
        }
        // Allow OS sockets (DHT UDP / BitTorrent TCP / Axum loopback) to release cleanly
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let fresh = StreamEngine::start(new_streams_dir, self.stream_port).await?;
        fresh.set_max_streams_bytes(cache::streams_cache_cap_bytes(max_total_bytes));
        *self.streamer.write().await = fresh;
        Ok(())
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
        self.current_streamer()
            .await
            .prepare_stream(info_hash, file_idx, trackers)
            .await
    }

    pub async fn get_stream_stats(&self, info_hash: &str) -> Option<ActiveStreamInfo> {
        self.current_streamer().await.get_stats(info_hash).await
    }

    pub async fn warm_stream(
        &self,
        info_hash: &str,
        file_idx: Option<usize>,
        byte_offset: u64,
        ahead_bytes: u64,
    ) {
        self.current_streamer()
            .await
            .warm_stream(info_hash, file_idx, byte_offset, ahead_bytes)
            .await
    }

    pub async fn stop_stream(&self, info_hash: &str) -> Result<()> {
        self.current_streamer().await.stop_stream(info_hash).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn reinit_streamer_switches_cache_dir_live_twice() {
        let pid = std::process::id();
        let base = std::env::temp_dir().join(format!("velvet_reinit_test_{pid}"));
        let dir_a = base.join("a").join("streams");
        let dir_b = base.join("b").join("streams");
        let dir_c = base.join("c").join("streams");
        let _ = std::fs::remove_dir_all(&base);

        let engine = VelvetEngine::init("test_key".to_owned(), dir_a.clone(), 0)
            .await
            .expect("initial VelvetEngine::init");
        assert_eq!(engine.current_streamer().await.cache_dir(), dir_a.as_path());

        // Switch live to folder B
        engine
            .reinit_streamer(dir_b.clone(), Some(5 * 1024 * 1024 * 1024))
            .await
            .expect("reinit_streamer to dir_b must succeed without socket conflict");
        assert_eq!(engine.current_streamer().await.cache_dir(), dir_b.as_path());

        // Switch live again to folder C
        engine
            .reinit_streamer(dir_c.clone(), Some(10 * 1024 * 1024 * 1024))
            .await
            .expect("second reinit_streamer to dir_c must also succeed");
        assert_eq!(engine.current_streamer().await.cache_dir(), dir_c.as_path());

        engine.current_streamer().await.shutdown().await;
        let _ = std::fs::remove_dir_all(&base);
    }
}