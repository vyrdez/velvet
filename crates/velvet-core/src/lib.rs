pub mod cache;
pub mod country;
pub mod debrid;
pub mod downloads;
pub mod http_addon;
pub mod imdb;
pub mod intro;
pub mod models;
pub mod native_cdn;
pub mod profiles;
pub mod reco;
pub mod search;
pub mod store;
pub mod streamer;
pub mod subtitles;
pub mod tmdb;
pub mod torrentio;
pub mod updater;

pub use cache::{CacheBreakdown, cache_size_breakdown, evict_expired_entries};
pub use downloads::{
    DownloadEvent, DownloadId, DownloadKind, DownloadManager, DownloadProgress, DownloadRecord,
    DownloadRequest, DownloadStatus, MIN_FREE_SPACE_BYTES, SubtitleSidecar, default_download_root,
    dir_size_bytes, is_hls_content_type, is_hls_url, make_download_id, media_library_rel_path,
    min_free_space_guard, move_file_cross_device, prune_empty_parents, sanitize_path_segment,
    subtitle_sidecar_rel_path,
};
pub use http_addon::{
    BackendProbeResult, builtin_http_backends, merge_and_sort_streams_with_prefs,
    merge_builtin_http_backends, normalize_addon_base_url,
};
pub use models::{
    AnimeKind, AnimeSeason, CatalogRow, CatalogScope, HarborSettings, HttpBackendConfig, RowSource,
};
pub use store::{BackupRatingEntry, ProfileBackupData, VELVET_BACKUP_VERSION, VelvetBackup};
pub use torrentio::filter_streams_by_settings;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;
use futures::stream::{self, StreamExt};
use debrid::{DebridClient, DebridConfig, DebridResolvedStream};
use intro::{IntroClient, MediaSegment, TheIntroDbQuery};
use models::{
    ActiveStreamInfo, EpisodeItem, ExternalSubtitle, HomeFeed, MediaDetail, MediaItem,
    PersonalizedHomeFeed, StreamSource,
};
use profiles::{MaturityLevel, Profile};
use store::VelvetStore;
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
    pub debrid: DebridClient,
    pub intro: IntroClient,
    streamer: Arc<RwLock<Arc<StreamEngine>>>,
    stream_port: u16,
}

impl VelvetEngine {
    pub async fn init(tmdb_api_key: String, cache_dir: PathBuf, stream_port: u16) -> Result<Self> {
        let tmdb = TmdbClient::new(tmdb_api_key)?;
        let torrentio = TorrentioClient::new()?;
        let subtitles = SubtitleClient::new()?;
        let debrid = DebridClient::new()?;
        let intro = IntroClient::new()?;
        let streamer = StreamEngine::start(cache_dir, stream_port).await?;
        Ok(Self {
            tmdb,
            torrentio,
            subtitles,
            debrid,
            intro,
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
        let prev_window = {
            let old = self.current_streamer().await;
            let w = old.sliding_window_bytes();
            old.shutdown().await;
            w
        };
        // Allow OS sockets (DHT UDP / BitTorrent TCP / Axum loopback) to release cleanly
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let fresh = StreamEngine::start(new_streams_dir, self.stream_port).await?;
        fresh.set_max_streams_bytes(cache::streams_cache_cap_bytes(max_total_bytes));
        fresh.set_sliding_window_bytes(prev_window);
        *self.streamer.write().await = fresh;
        Ok(())
    }

    pub fn set_tmdb_api_key(&self, api_key: String) {
        self.tmdb.set_api_key(api_key);
    }

    pub async fn get_home_feed(&self) -> Result<HomeFeed> {
        self.tmdb.get_home_feed().await
    }

    pub async fn resolve_effective_country_code(
        &self,
        settings: &HarborSettings,
    ) -> Option<String> {
        if let Some(code) = settings
            .country_override
            .as_deref()
            .map(str::trim)
            .filter(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_alphabetic()))
        {
            return Some(code.to_ascii_uppercase());
        }
        if settings.country_auto_detect {
            return country::detect_country_code(self.torrentio.http_client()).await;
        }
        None
    }

    pub async fn get_home_feed_with_country(
        &self,
        country_code: Option<&str>,
    ) -> Result<HomeFeed> {
        let mut feed = self.tmdb.get_home_feed().await?;
        if let Some(code) = country_code
            && !country::is_standalone_region(code)
        {
            let (series_res, movies_res) = tokio::join!(
                self.tmdb.fetch_local_country_series(code, 1),
                self.tmdb.fetch_local_country_movies(code, 1),
            );
            if let Ok(local_series) = series_res {
                feed.local_country_series = local_series;
            }
            if let Ok(local_movies) = movies_res {
                feed.local_country_movies = local_movies;
            }
        }
        Ok(feed)
    }

    pub async fn enrich_home_feed_certifications(
        &self,
        feed: &mut HomeFeed,
        store: Option<&store::VelvetStore>,
    ) {
        self.tmdb.enrich_home_feed_certifications(feed, store).await;
    }

    pub async fn enrich_items_certifications(
        &self,
        items: &mut [MediaItem],
        store: Option<&store::VelvetStore>,
    ) {
        self.tmdb.enrich_items_certifications(items, store).await;
    }

    async fn filter_items_for_maturity(
        &self,
        mut items: Vec<MediaItem>,
        maturity: MaturityLevel,
        store: Option<&VelvetStore>,
    ) -> Vec<MediaItem> {
        if maturity == MaturityLevel::Adults {
            return items;
        }
        self.tmdb.enrich_items_certifications(&mut items, store).await;
        profiles::filter_items_by_maturity(items, maturity)
    }

    pub async fn fetch_onboarding_catalog(&self, maturity: MaturityLevel) -> Result<Vec<MediaItem>> {
        let items = self.tmdb.fetch_onboarding_catalog().await?;
        if maturity == MaturityLevel::Adults {
            return Ok(items);
        }
        Ok(self.filter_items_for_maturity(items, maturity, None).await)
    }

    pub async fn build_personalized_home(
        &self,
        store: Option<&VelvetStore>,
        profile: &Profile,
        base_feed: &HomeFeed,
        local_hour: u8,
    ) -> Result<PersonalizedHomeFeed> {
        let now_unix_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut signals = Vec::new();
        let mut hidden_keys = HashSet::new();
        let mut watched_keys = HashSet::new();
        let mut continue_watching_keys = HashSet::new();

        if let Some(s) = store {
            signals = s.list_signals(profile.id, 600).unwrap_or_default();
            hidden_keys = s.list_hidden_keys(profile.id).unwrap_or_default();
            let history = s.get_history(profile.id).unwrap_or_default();
            for entry in history {
                if entry.duration_secs > 0.0 {
                    let pct = entry.position_secs / entry.duration_secs;
                    let key = (entry.item.media_type.clone(), entry.item.id);
                    if pct >= 0.90 {
                        watched_keys.insert(key);
                    } else if (0.05..0.90).contains(&pct) {
                        continue_watching_keys.insert(key);
                    }
                }
            }
        }

        let top_seeds = reco::top_seed_keys(&signals, now_unix_secs, 3);
        type SeedResult = ((String, u64), Vec<(MediaItem, f64)>);
        let seed_results: Vec<SeedResult> =
            stream::iter(top_seeds.into_iter().map(|(mt, id, _)| (mt, id)))
                .map(|(mt, id)| async move {
                    let items = self
                        .tmdb
                        .fetch_recommendations_and_similar(&mt, id)
                        .await
                        .unwrap_or_default();
                    ((mt, id), items)
                })
                .buffer_unordered(3)
                .collect()
                .await;
        let seed_candidates: HashMap<(String, u64), Vec<(MediaItem, f64)>> =
            seed_results.into_iter().collect();

        let mut keys: Vec<(String, u64)> = Vec::new();
        let mut seen_keys: HashSet<(String, u64)> = HashSet::new();

        for ev in signals.iter().take(30) {
            let key = (ev.media_type.clone(), ev.media_id);
            if seen_keys.insert(key.clone()) {
                keys.push(key);
            }
        }

        let mut seed_added = 0usize;
        'seed_keys: for items in seed_candidates.values() {
            for (item, _) in items {
                if seed_added >= 40 {
                    break 'seed_keys;
                }
                let key = (item.media_type.clone(), item.id);
                if seen_keys.insert(key.clone()) {
                    keys.push(key);
                    seed_added += 1;
                }
            }
        }

        let mut base_added = 0usize;
        let base_slices: [&[MediaItem]; 55] = [
            &base_feed.trending_all,
            &base_feed.trending_movies,
            &base_feed.trending_tv,
            &base_feed.top_rated_movies,
            &base_feed.top_rated_tv,
            &base_feed.latest_releases,
            &base_feed.popular_movies,
            &base_feed.popular_tv,
            &base_feed.action_movies,
            &base_feed.adventure_movies,
            &base_feed.scifi_movies,
            &base_feed.fantasy_movies,
            &base_feed.comedy_movies,
            &base_feed.drama_movies,
            &base_feed.crime_movies,
            &base_feed.horror_movies,
            &base_feed.mystery_movies,
            &base_feed.drama_crime_movies,
            &base_feed.horror_mystery_movies,
            &base_feed.thriller_movies,
            &base_feed.fantasy_adventure_movies,
            &base_feed.medieval_fantasy_movies,
            &base_feed.medieval_fantasy_tv,
            &base_feed.romance_movies,
            &base_feed.classics_movies,
            &base_feed.international_movies,
            &base_feed.documentary_movies,
            &base_feed.crime_drama_tv,
            &base_feed.scifi_fantasy_tv,
            &base_feed.comedy_tv,
            &base_feed.action_adventure_tv,
            &base_feed.action_tv,
            &base_feed.adventure_tv,
            &base_feed.scifi_tv,
            &base_feed.fantasy_tv,
            &base_feed.drama_tv,
            &base_feed.crime_tv,
            &base_feed.horror_tv,
            &base_feed.mystery_tv,
            &base_feed.kdrama_intl_tv,
            &base_feed.korean_series,
            &base_feed.japanese_series,
            &base_feed.asian_series,
            &base_feed.local_country_series,
            &base_feed.korean_movies,
            &base_feed.japanese_movies,
            &base_feed.asian_movies,
            &base_feed.local_country_movies,
            &base_feed.thriller_tv,
            &base_feed.docuseries_tv,
            &base_feed.miniseries_tv,
            &base_feed.anime_movies,
            &base_feed.anime_tv,
            &base_feed.airing_now_anime,
            &base_feed.anime_studio_ghibli,
        ];
        'base_keys: for slice in base_slices {
            for item in slice {
                if base_added >= 80 {
                    break 'base_keys;
                }
                let key = (item.media_type.clone(), item.id);
                if seen_keys.insert(key.clone()) {
                    keys.push(key);
                    base_added += 1;
                }
            }
        }

        let features_by_key = self.tmdb.enrich_item_features_batch(&keys, store).await;

        let top_genres = reco::top_genre_ids(&signals, &features_by_key, now_unix_secs, 3);
        let mut discover_candidates = Vec::new();
        if !top_genres.is_empty() {
            let (movie_res, tv_res) = tokio::join!(
                self.tmdb.discover_by_genres("movie", &top_genres, 1),
                self.tmdb.discover_by_genres("tv", &top_genres, 1),
            );
            if let Ok(items) = movie_res {
                discover_candidates.extend(items);
            }
            if let Ok(items) = tv_res {
                discover_candidates.extend(items);
            }
        }

        let mut feed = reco::build_personalized_home(&reco::RecoInput {
            profile_name: profile.name.clone(),
            now_unix_secs,
            local_hour,
            signals,
            hidden_keys,
            watched_keys,
            continue_watching_keys,
            features_by_key,
            seed_candidates,
            discover_candidates,
            base_feed: base_feed.clone(),
        });

        if profile.maturity_level != MaturityLevel::Adults {
            feed.featured = self
                .filter_items_for_maturity(feed.featured, profile.maturity_level, store)
                .await;
            for row in &mut feed.rows {
                let items = std::mem::take(&mut row.items);
                row.items = self
                    .filter_items_for_maturity(items, profile.maturity_level, store)
                    .await;
            }
            feed.rows.retain(|r| !r.items.is_empty());
            feed.hero = feed
                .featured
                .first()
                .cloned()
                .or_else(|| feed.rows.first().and_then(|r| r.items.first().cloned()));
        }

        Ok(feed)
    }

    pub async fn sync_imdb_ratings_if_due(store: VelvetStore) -> Result<Option<usize>> {
        imdb::sync_imdb_ratings_if_due(store).await
    }

    pub async fn enrich_hero_imdb(&self, hero: &mut [MediaItem], store: &VelvetStore) {
        let targets: Vec<(usize, String, u64)> = hero
            .iter()
            .enumerate()
            .take(5)
            .filter(|(_, item)| item.imdb_rating.is_none())
            .map(|(idx, item)| (idx, item.media_type.clone(), item.id))
            .collect();

        if targets.is_empty() {
            return;
        }

        let resolved_ids: Vec<(usize, String, Option<String>)> = stream::iter(targets)
            .map(|(idx, mt, id)| async move {
                let imdb_id = self.tmdb.fetch_external_imdb_id(&mt, id).await;
                (idx, mt, imdb_id)
            })
            .buffer_unordered(5)
            .collect()
            .await;

        let mut cinemeta_fallback: Vec<(usize, String, String)> = Vec::new();
        for (idx, mt, imdb_id) in resolved_ids {
            let Some(imdb_id) = imdb_id else {
                continue;
            };
            if let Ok(Some((rating, votes))) = store.get_imdb_rating(&imdb_id) {
                hero[idx].imdb_rating = Some(rating);
                hero[idx].imdb_votes = Some(votes);
            } else {
                cinemeta_fallback.push((idx, mt, imdb_id));
            }
        }

        if !cinemeta_fallback.is_empty() {
            let fetched: Vec<(usize, Option<f64>)> = stream::iter(cinemeta_fallback)
                .map(|(idx, mt, imdb_id)| async move {
                    let rating = self.tmdb.fetch_imdb_rating(&mt, &imdb_id).await;
                    (idx, rating)
                })
                .buffer_unordered(5)
                .collect()
                .await;

            for (idx, rating) in fetched {
                if let Some(r) = rating {
                    hero[idx].imdb_rating = Some(r);
                }
            }
        }
    }

    pub async fn discover_genre_page(
        &self,
        media_type: &str,
        genre_id: Option<u64>,
        page: u32,
        sort_by: Option<&str>,
        maturity: MaturityLevel,
    ) -> Result<Vec<MediaItem>> {
        self.discover_browse_page(media_type, genre_id, None, None, page, sort_by, maturity)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn discover_browse_page(
        &self,
        media_type: &str,
        genre_id: Option<u64>,
        origin_country: Option<&str>,
        without_genres: Option<&str>,
        page: u32,
        sort_by: Option<&str>,
        maturity: MaturityLevel,
    ) -> Result<Vec<MediaItem>> {
        let items = self
            .tmdb
            .discover_browse_page(
                media_type,
                genre_id,
                origin_country,
                without_genres,
                page,
                sort_by,
            )
            .await?;
        if maturity == MaturityLevel::Adults {
            return Ok(items);
        }
        Ok(self.filter_items_for_maturity(items, maturity, None).await)
    }

    pub async fn search_media(&self, query: &str, page: u32) -> Result<Vec<MediaItem>> {
        self.tmdb.search(query, page).await
    }

    pub async fn get_media_detail_with_store(
        &self,
        media_type: &str,
        id: u64,
        store: Option<&VelvetStore>,
    ) -> Result<MediaDetail> {
        let mut detail = self.tmdb.get_detail_raw(media_type, id).await?;
        if let Some(ref imdb_id) = detail.imdb_id {
            if let Some((rating, votes)) =
                store.and_then(|s| s.get_imdb_rating(imdb_id).ok().flatten())
            {
                detail.imdb_rating = Some(rating);
                detail.imdb_votes = Some(votes);
            }
            if detail.imdb_rating.is_none() {
                detail.imdb_rating = self
                    .tmdb
                    .fetch_imdb_rating(&detail.media_type, imdb_id)
                    .await;
            }
        }
        Ok(detail)
    }

    pub async fn get_media_detail(&self, media_type: &str, id: u64) -> Result<MediaDetail> {
        self.get_media_detail_with_store(media_type, id, None).await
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

    pub async fn test_http_backend(&self, raw_url: &str) -> BackendProbeResult {
        http_addon::test_http_backend(self.torrentio.http_client(), raw_url).await
    }

    pub async fn probe_http_stream(&self, source: &StreamSource) -> bool {
        let Some(url) = source.direct_url.as_deref() else {
            return false;
        };
        http_addon::verify_http_stream_url(
            self.torrentio.http_client(),
            url,
            &source.http_headers,
        )
        .await
    }

    pub async fn resolve_streams_with_http(
        &self,
        settings: &HarborSettings,
        media_type: &str,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Result<Vec<StreamSource>> {
        if !settings.http_streams_enabled || settings.http_backends.is_empty() {
            return self
                .torrentio
                .resolve_streams(media_type, imdb_id, season, episode)
                .await;
        }

        let (torrentio_res, http_streams) = tokio::join!(
            self.torrentio
                .resolve_streams(media_type, imdb_id, season, episode),
            http_addon::resolve_http_streams(
                self.torrentio.http_client(),
                &settings.http_backends,
                media_type,
                imdb_id,
                season,
                episode,
            ),
        );

        let merged = match torrentio_res {
            Ok(existing) => http_addon::merge_and_sort_streams_with_prefs(
                http_streams,
                existing,
                settings.use_cdn_first,
                settings.prefer_4k_debrid_over_http,
            ),
            Err(err) if !http_streams.is_empty() => {
                tracing::warn!(
                    "Torrentio resolution failed while HTTP backends returned {} streams: {err}",
                    http_streams.len()
                );
                http_addon::merge_and_sort_streams_with_prefs(
                    http_streams,
                    Vec::new(),
                    settings.use_cdn_first,
                    settings.prefer_4k_debrid_over_http,
                )
            }
            Err(err) => return Err(err),
        };
        Ok(merged)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn resolve_streams_with_http_and_context(
        &self,
        settings: &HarborSettings,
        media_type: &str,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
        preferred_audio_lang: Option<&str>,
        source_health: &HashMap<String, f64>,
        debrid_cfg: Option<&DebridConfig>,
    ) -> Result<Vec<StreamSource>> {
        self.resolve_streams_with_http_and_context_hint(
            settings,
            media_type,
            imdb_id,
            season,
            episode,
            preferred_audio_lang,
            source_health,
            debrid_cfg,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn resolve_streams_with_http_and_context_hint(
        &self,
        settings: &HarborSettings,
        media_type: &str,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
        preferred_audio_lang: Option<&str>,
        source_health: &HashMap<String, f64>,
        debrid_cfg: Option<&DebridConfig>,
        media_hint: Option<(&str, Option<&str>, Option<u64>)>,
    ) -> Result<Vec<StreamSource>> {
        let merged_key = merged_stream_cache_key(
            settings,
            media_type,
            imdb_id,
            season,
            episode,
            debrid_cfg,
        );
        if !settings.http_streams_enabled {
            let out = self
                .resolve_streams_with_context(
                    media_type,
                    imdb_id,
                    season,
                    episode,
                    preferred_audio_lang,
                    source_health,
                    debrid_cfg,
                )
                .await?;
            http_addon::store_cached_merged_streams(&merged_key, &out).await;
            return Ok(out);
        }

        let enabled_native: Vec<(usize, String, String)> = settings
            .http_backends
            .iter()
            .enumerate()
            .filter(|(_, b)| b.enabled)
            .filter_map(|(idx, b)| {
                http_addon::native_backend_slug(&b.url)
                    .map(|slug| (idx, slug.to_owned(), b.name.clone()))
            })
            .collect();

        let native_query = if enabled_native.is_empty() {
            None
        } else if let Some((title, year, tmdb_id)) = media_hint
            && !title.trim().is_empty()
        {
            Some(native_cdn::NativeMediaQuery {
                media_type: media_type.to_owned(),
                title: title.trim().to_owned(),
                year: year.map(|y| y.trim().to_owned()).filter(|y| !y.is_empty()),
                tmdb_id,
                imdb_id: imdb_id.to_owned(),
                season,
                episode,
            })
        } else if imdb_id.starts_with("tt") {
            self.tmdb
                .find_by_imdb_id_for_type(imdb_id, media_type)
                .await
                .ok()
                .flatten()
                .map(|m| native_cdn::NativeMediaQuery {
                    media_type: media_type.to_owned(),
                    title: m.title,
                    year: m.year,
                    tmdb_id: Some(m.id),
                    imdb_id: imdb_id.to_owned(),
                    season,
                    episode,
                })
        } else {
            None
        };

        let client = self.torrentio.http_client();
        let (torrentio_res, addon_streams, native_streams) = tokio::join!(
            self.resolve_streams_with_context(
                media_type,
                imdb_id,
                season,
                episode,
                preferred_audio_lang,
                source_health,
                debrid_cfg,
            ),
            async {
                if settings.http_backends.is_empty() {
                    Vec::new()
                } else {
                    http_addon::resolve_http_streams_unfiltered(
                        client,
                        &settings.http_backends,
                        media_type,
                        imdb_id,
                        season,
                        episode,
                    )
                    .await
                }
            },
            async {
                if let Some(ref nq) = native_query {
                    native_cdn::resolve_native_cdn_streams(client, nq, &enabled_native).await
                } else {
                    Vec::new()
                }
            }
        );

        let mut http_streams = addon_streams;
        http_streams.extend(native_streams);

        let cache_key = format!(
            "{media_type}:{imdb_id}:{}:{}",
            season.unwrap_or(0),
            episode.unwrap_or(0)
        );
        let mut seen_urls: std::collections::HashSet<String> = http_streams
            .iter()
            .filter_map(|s| s.direct_url.as_ref().map(|u| u.trim().to_owned()))
            .collect();
        for cached in http_addon::cached_http_streams_for_key(&cache_key).await {
            if let Some(u) = cached.direct_url.as_deref()
                && seen_urls.insert(u.trim().to_owned())
            {
                http_streams.push(cached);
            }
        }

        http_streams.sort_by(|a, b| {
            a.http_backend_priority
                .unwrap_or(usize::MAX)
                .cmp(&b.http_backend_priority.unwrap_or(usize::MAX))
                .then_with(|| b.score.cmp(&a.score))
        });
        http_streams = http_addon::preflight_http_streams(client, http_streams).await;
        http_addon::store_cached_http_streams(&cache_key, &http_streams).await;

        let merged = match torrentio_res {
            Ok(existing) => http_addon::merge_and_sort_streams_with_prefs(
                http_streams,
                existing,
                settings.use_cdn_first,
                settings.prefer_4k_debrid_over_http,
            ),
            Err(err) if !http_streams.is_empty() => {
                tracing::warn!(
                    "Torrentio resolution failed while HTTP backends returned {} streams: {err}",
                    http_streams.len()
                );
                http_addon::merge_and_sort_streams_with_prefs(
                    http_streams,
                    Vec::new(),
                    settings.use_cdn_first,
                    settings.prefer_4k_debrid_over_http,
                )
            }
            Err(err) => return Err(err),
        };
        http_addon::store_cached_merged_streams(&merged_key, &merged).await;
        Ok(merged)
    }

    /// Low-latency stream resolver for the Download Modal:
    /// 1. Returns immediately (`0ms`) on a 5-minute merged-stream cache hit (populated by Detail,
    ///    Player, or a previous modal open).
    /// 2. Otherwise runs Torrentio + HTTP addons + native CDN extractors concurrently behind a
    ///    tight `5.5s` per-branch timeout and a fast preflight budget (`1.4s`, max `16` URLs,
    ///    no retry) so a single slow upstream never blocks the modal for 15-20s.
    #[allow(clippy::too_many_arguments)]
    pub async fn resolve_streams_fast_for_modal(
        &self,
        settings: &HarborSettings,
        media_type: &str,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
        preferred_audio_lang: Option<&str>,
        source_health: &HashMap<String, f64>,
        debrid_cfg: Option<&DebridConfig>,
        media_hint: Option<(&str, Option<&str>, Option<u64>)>,
    ) -> Result<Vec<StreamSource>> {
        const MODAL_FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(5_500);
        const MODAL_PREFLIGHT_TIMEOUT_MS: u64 = 1_400;
        const MODAL_PREFLIGHT_MAX_URLS: usize = 16;

        let merged_key = merged_stream_cache_key(
            settings,
            media_type,
            imdb_id,
            season,
            episode,
            debrid_cfg,
        );
        if let Some(cached) = http_addon::cached_merged_streams_for_key(&merged_key).await {
            return Ok(cached);
        }

        if !settings.http_streams_enabled {
            let out = self
                .resolve_streams_with_context(
                    media_type,
                    imdb_id,
                    season,
                    episode,
                    preferred_audio_lang,
                    source_health,
                    debrid_cfg,
                )
                .await?;
            http_addon::store_cached_merged_streams(&merged_key, &out).await;
            return Ok(out);
        }

        let enabled_native: Vec<(usize, String, String)> = settings
            .http_backends
            .iter()
            .enumerate()
            .filter(|(_, b)| b.enabled)
            .filter_map(|(idx, b)| {
                http_addon::native_backend_slug(&b.url)
                    .map(|slug| (idx, slug.to_owned(), b.name.clone()))
            })
            .collect();

        let native_query = if enabled_native.is_empty() {
            None
        } else if let Some((title, year, tmdb_id)) = media_hint
            && !title.trim().is_empty()
        {
            Some(native_cdn::NativeMediaQuery {
                media_type: media_type.to_owned(),
                title: title.trim().to_owned(),
                year: year.map(|y| y.trim().to_owned()).filter(|y| !y.is_empty()),
                tmdb_id,
                imdb_id: imdb_id.to_owned(),
                season,
                episode,
            })
        } else {
            None
        };

        let client = self.torrentio.http_client();
        let (torrentio_opt, addon_streams, native_streams) = tokio::join!(
            tokio::time::timeout(
                MODAL_FETCH_TIMEOUT,
                self.resolve_streams_with_context(
                    media_type,
                    imdb_id,
                    season,
                    episode,
                    preferred_audio_lang,
                    source_health,
                    debrid_cfg,
                ),
            ),
            tokio::time::timeout(MODAL_FETCH_TIMEOUT, async {
                if settings.http_backends.is_empty() {
                    Vec::new()
                } else {
                    http_addon::resolve_http_streams_unfiltered(
                        client,
                        &settings.http_backends,
                        media_type,
                        imdb_id,
                        season,
                        episode,
                    )
                    .await
                }
            }),
            tokio::time::timeout(MODAL_FETCH_TIMEOUT, async {
                if let Some(ref nq) = native_query {
                    native_cdn::resolve_native_cdn_streams(client, nq, &enabled_native).await
                } else {
                    Vec::new()
                }
            }),
        );

        let mut http_streams = addon_streams.unwrap_or_default();
        http_streams.extend(native_streams.unwrap_or_default());

        let http_cache_key = format!(
            "{media_type}:{imdb_id}:{}:{}",
            season.unwrap_or(0),
            episode.unwrap_or(0)
        );
        let had_fresh_http = !http_streams.is_empty();
        let mut seen_urls: HashSet<String> = http_streams
            .iter()
            .filter_map(|s| s.direct_url.as_ref().map(|u| u.trim().to_owned()))
            .collect();
        for cached in http_addon::cached_http_streams_for_key(&http_cache_key).await {
            if let Some(u) = cached.direct_url.as_deref()
                && seen_urls.insert(u.trim().to_owned())
            {
                http_streams.push(cached);
            }
        }

        http_streams.sort_by(|a, b| {
            a.http_backend_priority
                .unwrap_or(usize::MAX)
                .cmp(&b.http_backend_priority.unwrap_or(usize::MAX))
                .then_with(|| b.score.cmp(&a.score))
        });

        if had_fresh_http {
            http_streams = http_addon::preflight_http_streams_with_budget(
                client,
                http_streams,
                MODAL_PREFLIGHT_TIMEOUT_MS,
                MODAL_PREFLIGHT_MAX_URLS,
                false,
            )
            .await;
            http_addon::store_cached_http_streams(&http_cache_key, &http_streams).await;
        }

        let p2p_streams = match torrentio_opt {
            Ok(Ok(list)) => list,
            Ok(Err(err)) if !http_streams.is_empty() => {
                tracing::warn!("Modal fast resolve: Torrentio error ({err}); using HTTP streams");
                Vec::new()
            }
            Ok(Err(err)) => return Err(err),
            Err(_) if !http_streams.is_empty() => {
                tracing::info!("Modal fast resolve: Torrentio timed out after {}ms; returning {} HTTP streams", MODAL_FETCH_TIMEOUT.as_millis(), http_streams.len());
                Vec::new()
            }
            Err(_) => {
                return Err(anyhow::anyhow!(
                    "Timed out resolving sources after {}s",
                    MODAL_FETCH_TIMEOUT.as_secs()
                ));
            }
        };

        let merged = http_addon::merge_and_sort_streams_with_prefs(
            http_streams,
            p2p_streams,
            settings.use_cdn_first,
            settings.prefer_4k_debrid_over_http,
        );
        http_addon::store_cached_merged_streams(&merged_key, &merged).await;
        Ok(merged)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn resolve_streams_with_context(
        &self,
        media_type: &str,
        imdb_id: &str,
        season: Option<u32>,
        episode: Option<u32>,
        preferred_audio_lang: Option<&str>,
        source_health: &HashMap<String, f64>,
        debrid_cfg: Option<&DebridConfig>,
    ) -> Result<Vec<StreamSource>> {
        let mut sources = self
            .torrentio
            .resolve_streams(media_type, imdb_id, season, episode)
            .await?;
        let mut debrid_cached = HashSet::new();
        if let Some(cfg) = debrid_cfg.filter(|c| c.is_configured())
            && let Ok(cached) = self.debrid.enrich_cached_sources(cfg, &mut sources).await
        {
            debrid_cached = cached;
        }
        torrentio::rank_sources_with_context(
            &mut sources,
            preferred_audio_lang,
            source_health,
            &debrid_cached,
        );
        Ok(sources)
    }

    pub async fn resolve_debrid_stream(
        &self,
        cfg: &DebridConfig,
        source: &StreamSource,
    ) -> Result<DebridResolvedStream> {
        self.debrid
            .resolve_stream(
                cfg,
                &source.info_hash,
                source.file_idx,
                source.filename.as_deref(),
            )
            .await
    }

    pub async fn fetch_intro_segments(&self, query: &TheIntroDbQuery) -> Result<Vec<MediaSegment>> {
        self.intro.fetch_theintrodb(query).await
    }

    pub async fn set_sliding_window_bytes(&self, bytes: Option<u64>) {
        self.current_streamer().await.set_sliding_window_bytes(bytes);
    }

    pub async fn warm_stream_range(
        &self,
        info_hash: &str,
        file_idx: Option<usize>,
        header_bytes: u64,
        tail_bytes: u64,
        byte_offset: u64,
        ahead_bytes: u64,
    ) -> bool {
        self.current_streamer()
            .await
            .warm_stream_range(
                info_hash,
                file_idx,
                header_bytes,
                tail_bytes,
                byte_offset,
                ahead_bytes,
            )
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

fn merged_stream_cache_key(
    settings: &HarborSettings,
    media_type: &str,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
    debrid_cfg: Option<&DebridConfig>,
) -> String {
    let enabled_backends: usize = settings.http_backends.iter().filter(|b| b.enabled).count();
    let has_debrid = debrid_cfg.is_some_and(|c| c.is_configured());
    format!(
        "{}:{}:{}:{}:h{}:c{}:d{}:p{}:b{}",
        media_type,
        imdb_id,
        season.unwrap_or(0),
        episode.unwrap_or(0),
        u8::from(settings.http_streams_enabled),
        u8::from(settings.use_cdn_first),
        u8::from(has_debrid),
        u8::from(settings.prefer_4k_debrid_over_http),
        enabled_backends,
    )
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

    #[tokio::test]
    async fn merged_stream_cache_key_and_fast_modal_cache_hit() {
        let mut settings = HarborSettings::default();
        let key_a = merged_stream_cache_key(&settings, "movie", "tt1375666", None, None, None);
        settings.http_streams_enabled = true;
        let key_b = merged_stream_cache_key(&settings, "movie", "tt1375666", None, None, None);
        assert_ne!(key_a, key_b);

        let dummy = StreamSource {
            id: "mock-1".to_string(),
            info_hash: String::new(),
            file_idx: None,
            title: "Inception.2010.1080p".to_string(),
            provider: "MockCDN".to_string(),
            quality: "1080p".to_string(),
            hdr: None,
            codec: Some("H264".to_string()),
            audio: Some("AAC".to_string()),
            size_label: Some("2.0 GB".to_string()),
            size_bytes: Some(2_000_000_000),
            seeders: 0,
            filename: None,
            score: 100,
            is_browser_friendly: true,
            trackers: Vec::new(),
            direct_url: Some("https://example.com/movie.mkv".to_string()),
            is_debrid_cached: false,
            debrid_provider: None,
            dub_langs: Vec::new(),
            is_multi_audio: false,
            release_group: None,
            http_headers: Vec::new(),
            is_http_cdn: true,
            http_backend_name: Some("MockCDN".to_string()),
            http_backend_priority: Some(0),
        };
        http_addon::store_cached_merged_streams(&key_b, std::slice::from_ref(&dummy)).await;
        let hit = http_addon::cached_merged_streams_for_key(&key_b)
            .await
            .expect("merged stream cache hit");
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].direct_url, dummy.direct_url);
    }
}