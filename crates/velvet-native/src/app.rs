use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use tracing::{info, warn};
use velvet_core::VelvetEngine;
use velvet_core::models::{
    ActiveStreamInfo, EpisodeItem, ExternalSubtitle, HomeFeed, MediaDetail, MediaItem,
    PersonalizedHomeFeed, SignalKind, StreamSource, UserRating,
};

use crate::icons::Icon;
use crate::images::ImageCache;
use crate::motion::{SharedElementMorph, Spring, os_prefers_reduced_motion, set_reduced_motion};
use crate::mpv_gl::{EmbeddedMpvPlayer, PlaybackSnapshot};
use crate::storage::{LocalStore, PreferredQuality, ReduceMotionMode, UserSettingsPathExt};
use crate::theme::{Palette, format_time, install_fonts_and_style};
use crate::ui;
use crate::ui::browse::{BrowseAction, BrowseMediaType, GenreBrowseState};
use crate::ui::palette::{CommandPaletteState, PaletteAction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Home,
    Movies,
    Tv,
    MyList,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamFilter {
    All,
    Uhd4k,
    Qhd1440p,
    Fhd1080p,
    Hd720p,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerDrawer {
    None,
    Quality,
    Tracks,
    Stats,
}

pub enum Screen {
    ProfilePicker,
    Onboarding,
    Home,
    Browse,
    Detail,
    Player,
}

pub enum EngineEvent {
    EngineReady(Arc<VelvetEngine>),
    EngineError(String),
    HomeLoaded(HomeFeed),
    HomeError(String),
    HomeCertificationsLoaded(HomeFeed),
    SearchLoaded(String, Vec<MediaItem>),
    SearchCertificationsLoaded(String, Vec<MediaItem>),
    DetailLoaded(MediaDetail),
    DetailError(u64, String),
    DetailRecommendationsLoaded(u64, Vec<MediaItem>),
    SeasonEpisodesLoaded(u64, u32, Vec<EpisodeItem>),
    StreamsLoaded(String, Vec<StreamSource>),
    StreamStarted(ActiveStreamInfo),
    StreamStats(ActiveStreamInfo),
    PreloadReady(ActiveStreamInfo),
    PreloadStats(ActiveStreamInfo),
    StreamError(String),
    BandwidthMeasured(Option<f32>),
    SubtitlesLoaded(Vec<ExternalSubtitle>),
    ExternalSubReady(String, PathBuf),
    TrailerResolved(u64, Option<(String, Option<String>)>),
    HoverTrailerResolved {
        key: (String, u64),
        urls: Option<(String, Option<String>)>,
    },
    BrowsePageLoaded {
        media_type: BrowseMediaType,
        genre_id: Option<u64>,
        page: u32,
        items: Vec<MediaItem>,
    },
    BrowseError {
        message: String,
    },
    PaletteSearchLoaded {
        query: String,
        items: Vec<MediaItem>,
    },
    CacheUsageComputed(velvet_core::cache::CacheUsage),
    CacheFolderPicked(Option<PathBuf>),
    CacheDirApplied {
        new_root: PathBuf,
        moved: bool,
        message: String,
        is_error: bool,
        usage: velvet_core::cache::CacheUsage,
    },
    CacheCleared {
        freed_bytes: u64,
        usage: velvet_core::cache::CacheUsage,
    },
    OnboardingCatalogLoaded {
        profile_id: i64,
        items: Vec<MediaItem>,
    },
    PersonalizedHomeLoaded {
        profile_id: i64,
        feed: PersonalizedHomeFeed,
    },
}

pub struct DetailState {
    pub stub: MediaItem,
    pub detail: Option<MediaDetail>,
    pub loading: bool,
    pub selected_season: u32,
    pub episodes: Vec<EpisodeItem>,
    pub loading_episodes: bool,
    pub selected_episode: Option<EpisodeItem>,
    pub streams: Vec<StreamSource>,
    pub loading_streams: bool,
    pub filter: StreamFilter,
    pub entered_at: Instant,
    pub autoplay_when_ready: bool,
    pub trailer_urls: Option<(String, Option<String>)>,
    pub trailer_resolving: bool,
    pub trailer_failed: bool,
    pub trailer_loaded: bool,
    pub trailer_playing: bool,
    pub trailer_user_paused: bool,
    pub trailer_muted: bool,
    pub trailer_dwell_started_at: Instant,
    pub trailer_ui_fade: f32,
    pub trailer_video_alpha: f32,
    pub trailer_ready_frames: bool,
    pub prewarmed_hash: Option<String>,
}

pub struct PlayerState {
    pub item: MediaItem,
    pub episode: Option<EpisodeItem>,
    pub active_source: StreamSource,
    pub selected_quality: PreferredQuality,
    pub available_sources: Vec<StreamSource>,
    pub stream_info: Option<ActiveStreamInfo>,
    pub stream_error: Option<String>,
    pub mpv_loaded_url: Option<String>,
    pub pending_seek_secs: Option<f64>,
    pub show_resume_flash: bool,
    pub auto_upgrade_target: Option<StreamSource>,
    pub preload_info: Option<ActiveStreamInfo>,
    pub preload_started: bool,
    pub preload_ready_at: Option<Instant>,
    pub first_frame_at: Option<Instant>,
    pub preferred_sub_lang: Option<String>,
    pub external_subs: Vec<ExternalSubtitle>,
    pub active_ext_sub_path: Option<(String, PathBuf)>,
    pub downloading_sub_lang: Option<String>,
    pub needs_sub_apply: bool,
    pub needs_audio_apply: bool,
    pub sub_delay_secs: f64,
    pub auto_4k_swapped_at: Option<Instant>,
    pub stall_started_at: Option<Instant>,
    pub auto_4k_blocked: bool,
    pub last_valid_time_pos: f64,
    pub last_time_progress_at: Instant,
    pub last_observed_time_pos: f64,
    pub was_frozen: bool,
    pub notice: Option<(String, Instant)>,
    pub snapshot: PlaybackSnapshot,
    pub last_poll: Instant,
    pub last_stats_poll: Instant,
    pub last_mouse_move: Instant,
    pub last_pointer_pos: Option<egui::Pos2>,
    pub osd_alpha: f32,
    pub buffer_alpha: f32,
    pub scrub_spring: Spring,
    pub drawer: PlayerDrawer,
    pub last_drawer: PlayerDrawer,
    pub drawer_spring: Spring,
    pub quality_btn_rect: Option<egui::Rect>,
    pub tracks_btn_rect: Option<egui::Rect>,
    pub stats_btn_rect: Option<egui::Rect>,
    pub center_flash: Option<(Icon, Option<String>, Instant)>,
    pub is_fullscreen: bool,
    pub last_history_save: Instant,
    pub opened_at: Instant,
    pub ttff_ms: Option<u64>,
    pub rebuffer_started_at: Option<Instant>,
}

pub fn quality_rank(q: &str) -> u8 {
    match q {
        "4K" => 4,
        "1440p" => 3,
        "1080p" => 2,
        "720p" => 1,
        _ => 0,
    }
}

/// Picks the highest-resolution healthy server (4K -> 1440p -> 1080p -> 720p).
pub fn highest_quality_source(streams: &[StreamSource]) -> Option<StreamSource> {
    for key in ["4K", "1440p", "1080p", "720p"] {
        if let Some(best) = streams.iter().find(|s| s.quality == key) {
            return Some(best.clone());
        }
    }
    streams.first().cloned()
}

/// Picks the fastest-connecting starter server (preferring fast, compact, high-seeder 1080p
/// encodes over slow 15GB+ 1080p Remuxes) for near-instant playback start.
pub fn fastest_starter_source(
    streams: &[StreamSource],
    bandwidth_mbps: Option<f32>,
) -> Option<StreamSource> {
    let order: [&str; 2] = match bandwidth_mbps {
        Some(mbps) if mbps < 15.0 => ["720p", "1080p"],
        _ => ["1080p", "720p"],
    };
    let startup_score = |s: &StreamSource| -> i64 {
        let seeder_pts = ((s.seeders as f64).ln_1p() * 95.0) as i64;
        let upper = s.title.to_uppercase();
        let remux_pen = if upper.contains("REMUX") { -110 } else { 0 };
        let size_pts = match s.size_bytes {
            Some(b) if b > 8 * 1024 * 1024 * 1024 => -85,
            Some(b) if b <= 4 * 1024 * 1024 * 1024 => 70,
            Some(b) if b <= 6 * 1024 * 1024 * 1024 => 40,
            _ => 10,
        };
        let zero_pen = if s.seeders == 0 { -500 } else { 0 };
        seeder_pts + remux_pen + size_pts + zero_pen
    };
    for tier in order {
        if let Some(fastest) = streams
            .iter()
            .filter(|s| s.quality == tier)
            .max_by_key(|s| (startup_score(s), s.seeders))
        {
            return Some(fastest.clone());
        }
    }
    highest_quality_source(streams)
}

/// Measures live download bandwidth in Mbps at app startup (non-blocking).
async fn probe_network_bandwidth() -> Option<f32> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .user_agent("Velvet/1.0")
        .build()
        .ok()?;

    let probe_urls = [
        "https://speed.cloudflare.com/__down?bytes=1500000",
        "https://image.tmdb.org/t/p/original/wwemzKWzjKYJFfCeiB57q3r4Bcm.png",
    ];

    for url in probe_urls {
        let start = Instant::now();
        if let Ok(resp) = client.get(url).send().await
            && resp.status().is_success()
                && let Ok(bytes) = resp.bytes().await {
                    let secs = start.elapsed().as_secs_f64().max(0.02);
                    if bytes.len() >= 100_000 {
                        let mbps = (bytes.len() as f64 * 8.0) / (secs * 1_000_000.0);
                        let clamped = (mbps as f32).clamp(1.0, 10000.0);
                        info!(
                            mbps = format_args!("{:.1}", clamped),
                            bytes = bytes.len(),
                            elapsed_ms = start.elapsed().as_millis() as u64,
                            probe_url = %url,
                            "Startup bandwidth probe succeeded"
                        );
                        return Some(clamped);
                    }
                }
    }
    warn!("Startup bandwidth probe failed on all endpoints");
    None
}

/// Picks the best server (highest score + seeders) matching `preferred`, falling back to overall best.
pub fn best_source_for_quality(
    streams: &[StreamSource],
    preferred: PreferredQuality,
) -> Option<StreamSource> {
    if let Some(key) = preferred.quality_key()
        && let Some(found) = streams.iter().find(|s| s.quality == key) {
            return Some(found.clone());
        }
    streams.first().cloned()
}

/// Returns the available quality tiers in order (`4K`, `1440p`, `1080p`, `720p`) with each tier's best server.
pub fn available_quality_tiers(streams: &[StreamSource]) -> Vec<(PreferredQuality, StreamSource)> {
    let mut out = Vec::new();
    for tier in [
        PreferredQuality::Uhd4k,
        PreferredQuality::Qhd1440p,
        PreferredQuality::Fhd1080p,
        PreferredQuality::Hd720p,
    ] {
        if let Some(key) = tier.quality_key()
            && let Some(best) = streams.iter().find(|s| s.quality == key) {
                out.push((tier, best.clone()));
            }
    }
    out
}

pub struct VelvetApp {
    pub runtime: tokio::runtime::Handle,
    pub engine: Option<Arc<VelvetEngine>>,
    pub engine_error: Option<String>,
    pub tx: Sender<EngineEvent>,
    pub rx: Receiver<EngineEvent>,

    pub images: ImageCache,
    pub store: LocalStore,
    pub mpv: Option<EmbeddedMpvPlayer>,
    pub mpv_error: Option<String>,

    pub screen: Screen,
    pub nav_tab: NavTab,
    pub nav_tab_changed_at: Instant,
    pub nav_indicator_x: Spring,
    pub nav_indicator_w: Spring,
    pub nav_indicator_init: bool,
    pub home_scroll_y: f32,
    pub detail_scroll_y: f32,
    pub raw_home_feed: Option<HomeFeed>,
    pub home_feed: Option<HomeFeed>,
    pub home_error: Option<String>,
    pub loading_home: bool,
    pub detail_error: Option<String>,
    pub genre_browse: GenreBrowseState,
    pub command_palette: CommandPaletteState,
    pub hover_preview: ui::home::HoverPreviewState,
    hover_trailer_active_key: Option<(String, u64)>,
    hover_trailer_loaded: bool,
    hover_trailer_cache: HashMap<(String, u64), (Option<String>, Instant)>,
    pub hero_idx: usize,
    pub hero_prev_idx: Option<usize>,
    pub hero_switched_at: Instant,
    pub hero_last_auto_at: Instant,

    pub search_query: String,
    pub raw_search_results: Vec<MediaItem>,
    pub search_results: Vec<MediaItem>,
    pub searching: bool,
    pub last_search_edit: Option<Instant>,
    pub last_sent_search: String,
    pub focus_search: bool,

    pub settings_open: bool,
    pub settings_spring: Spring,
    pub profile_ui: ui::profiles::ProfileUiState,
    pub bandwidth_mbps: Option<f32>,
    pub bandwidth_checking: bool,

    pub detail: Option<DetailState>,
    pub player: Option<PlayerState>,
    pub startup_at: Instant,
    pub cold_start_recorded: bool,
    pub perf_hud: ui::perf_hud::PerfHud,
    pub os_reduced_motion: bool,
    pub last_focused: bool,
    pub shared_morph: Option<SharedElementMorph>,
    pub cache_usage: Option<velvet_core::cache::CacheUsage>,
    pub cache_busy: bool,
    pub cache_status: Option<(String, bool)>,
    pub pending_cache_root: Option<PathBuf>,
    pub custom_cache_gb_input: String,
    egui_ctx: egui::Context,
    pub personalized_feed: Option<PersonalizedHomeFeed>,
    pub hidden_keys: HashSet<(String, u64)>,
    pub onboarding: Option<ui::onboarding::OnboardingState>,
    detail_entered_at: Option<Instant>,
    detail_dwell_recorded: bool,
    trailer_signal_recorded: bool,
    active_media_for_signals: Option<MediaItem>,
}

impl VelvetApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        runtime: tokio::runtime::Handle,
        tmdb_api_key: String,
        cache_dir: std::path::PathBuf,
    ) -> Self {
        install_fonts_and_style(&cc.egui_ctx);

        let _ = cache_dir;
        let store = LocalStore::load();
        let os_reduced = os_prefers_reduced_motion();
        set_reduced_motion(&cc.egui_ctx, store.settings.reduce_motion.is_reduced(os_reduced));

        let cache_root = store.settings.effective_cache_root();
        let streams_dir = cache_root.join("streams");
        let images_dir = cache_root.join("images");
        let max_cache_bytes = store.settings.effective_cache_max_bytes();
        let images_cap = velvet_core::cache::images_cache_cap_bytes(max_cache_bytes);
        let _ = std::fs::create_dir_all(&streams_dir);
        let _ = std::fs::create_dir_all(&images_dir);
        let custom_cache_gb_input = store
            .settings
            .cache_max_gb
            .map(|g| g.to_string())
            .unwrap_or_default();

        let (mpv, mpv_error) = match EmbeddedMpvPlayer::new(cc) {
            Ok(p) => {
                p.set_hwdec(store.settings.hwdec);
                info!("Embedded libmpv initialized successfully");
                (Some(p), None)
            }
            Err(e) => {
                warn!(error = %e, "Failed to initialize embedded libmpv");
                (None, Some(e.to_string()))
            }
        };

        let (tx, rx) = mpsc::channel();
        let tx_init = tx.clone();
        let ctx_init = cc.egui_ctx.clone();
        let tx_bw = tx.clone();
        let ctx_bw = cc.egui_ctx.clone();

        runtime.spawn(async move {
            let mbps = probe_network_bandwidth().await;
            let _ = tx_bw.send(EngineEvent::BandwidthMeasured(mbps));
            ctx_bw.request_repaint();
        });

        let imdb_store = store.store_clone();
        runtime.spawn(async move {
            match VelvetEngine::sync_imdb_ratings_if_due(imdb_store).await {
                Ok(Some(count)) => {
                    info!(rows = count, "Weekly IMDb ratings dataset synced into SQLite");
                }
                Ok(None) => {
                    info!("Weekly IMDb ratings dataset is up to date");
                }
                Err(e) => {
                    warn!(error = %e, "Background IMDb ratings sync failed");
                }
            }
        });

        let home_imdb_store = store.store_clone();
        runtime.spawn(async move {
            match VelvetEngine::init(tmdb_api_key, streams_dir, 47912).await {
                Ok(engine) => {
                    engine.set_max_cache_bytes(max_cache_bytes).await;
                    let engine = Arc::new(engine);
                    let _ = tx_init.send(EngineEvent::EngineReady(engine.clone()));
                    match engine.get_home_feed().await {
                        Ok(mut feed) => {
                            if let Some(hero_item) = feed.hero.as_mut() {
                                engine
                                    .enrich_hero_imdb(std::slice::from_mut(hero_item), &home_imdb_store)
                                    .await;
                            }
                            engine
                                .enrich_hero_imdb(&mut feed.featured, &home_imdb_store)
                                .await;
                            let _ = tx_init.send(EngineEvent::HomeLoaded(feed));
                        }
                        Err(e) => {
                            let _ = tx_init.send(EngineEvent::HomeError(e.to_string()));
                        }
                    }
                    ctx_init.request_repaint();
                }
                Err(e) => {
                    let _ = tx_init.send(EngineEvent::EngineError(e.to_string()));
                    ctx_init.request_repaint();
                }
            }
        });

        let initial_screen = if store.should_skip_picker_on_launch() {
            Screen::Home
        } else {
            Screen::ProfilePicker
        };
        let hidden_keys = store.list_hidden_keys();

        Self {
            runtime: runtime.clone(),
            engine: None,
            engine_error: None,
            tx,
            rx,
            images: ImageCache::new(runtime, images_dir, images_cap),
            store,
            mpv,
            mpv_error,
            screen: initial_screen,
            nav_tab: NavTab::Home,
            nav_tab_changed_at: Instant::now(),
            nav_indicator_x: Spring::new(0.0, 480.0, 43.8),
            nav_indicator_w: Spring::new(40.0, 480.0, 43.8),
            nav_indicator_init: false,
            home_scroll_y: 0.0,
            detail_scroll_y: 0.0,
            raw_home_feed: None,
            home_feed: None,
            home_error: None,
            loading_home: true,
            detail_error: None,
            genre_browse: GenreBrowseState::new(),
            command_palette: CommandPaletteState::new(),
            hover_preview: ui::home::HoverPreviewState::new(),
            hover_trailer_active_key: None,
            hover_trailer_loaded: false,
            hover_trailer_cache: HashMap::new(),
            hero_idx: 0,
            hero_prev_idx: None,
            hero_switched_at: Instant::now(),
            hero_last_auto_at: Instant::now(),
            search_query: String::new(),
            raw_search_results: Vec::new(),
            search_results: Vec::new(),
            searching: false,
            last_search_edit: None,
            last_sent_search: String::new(),
            focus_search: false,
            settings_open: false,
            settings_spring: Spring::new(0.0, 420.0, 41.0),
            profile_ui: ui::profiles::ProfileUiState::default(),
            bandwidth_mbps: None,
            bandwidth_checking: true,
            detail: None,
            player: None,
            startup_at: Instant::now(),
            cold_start_recorded: false,
            perf_hud: ui::perf_hud::PerfHud::default(),
            os_reduced_motion: os_reduced,
            last_focused: true,
            shared_morph: None,
            cache_usage: None,
            cache_busy: false,
            cache_status: None,
            pending_cache_root: None,
            custom_cache_gb_input,
            egui_ctx: cc.egui_ctx.clone(),
            personalized_feed: None,
            hidden_keys,
            onboarding: None,
            detail_entered_at: None,
            detail_dwell_recorded: false,
            trailer_signal_recorded: false,
            active_media_for_signals: None,
        }
    }

    pub fn get_media_rating(&self, media_type: &str, media_id: u64) -> Option<UserRating> {
        self.store.get_rating(media_type, media_id)
    }

    pub fn set_media_rating(&mut self, item: &MediaItem, rating: Option<UserRating>) {
        self.store.set_rating(item, rating);
        self.trigger_personalization_refresh();
    }

    pub fn mark_not_interested(&mut self, item: &MediaItem) {
        let key = (item.media_type.clone(), item.id);
        self.hidden_keys.insert(key.clone());
        self.store.hide_item(item);
        if let Some(pfeed) = self.personalized_feed.as_mut() {
            if pfeed
                .hero
                .as_ref()
                .is_some_and(|h| h.media_type == key.0 && h.id == key.1)
            {
                pfeed.hero = None;
            }
            pfeed
                .featured
                .retain(|m| !(m.media_type == key.0 && m.id == key.1));
            for row in &mut pfeed.rows {
                row.items
                    .retain(|m| !(m.media_type == key.0 && m.id == key.1));
            }
            pfeed.rows.retain(|r| !r.items.is_empty());
        }
        self.trigger_personalization_refresh();
    }

    pub fn trigger_personalization_refresh(&mut self) {
        let (Some(engine), Some(base_feed), Some(profile)) = (
            self.engine.clone(),
            self.home_feed.clone(),
            self.store.active_profile().cloned(),
        ) else {
            return;
        };
        let store = self.store.store_clone();
        let tx = self.tx.clone();
        let ctx = self.egui_ctx.clone();
        let profile_id = profile.id;
        let local_hour: u8 = 20;
        self.runtime.spawn(async move {
            match engine
                .build_personalized_home(Some(&store), &profile, &base_feed, local_hour)
                .await
            {
                Ok(feed) => {
                    let _ = tx.send(EngineEvent::PersonalizedHomeLoaded { profile_id, feed });
                    ctx.request_repaint();
                }
                Err(e) => {
                    warn!(profile_id, error = %e, "Failed to build personalized home feed");
                }
            }
        });
    }

    fn fetch_onboarding_catalog_for(
        &self,
        profile_id: i64,
        maturity: velvet_core::profiles::MaturityLevel,
        ctx: &egui::Context,
    ) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            match engine.fetch_onboarding_catalog(maturity).await {
                Ok(items) => {
                    let _ = tx.send(EngineEvent::OnboardingCatalogLoaded { profile_id, items });
                    ctx.request_repaint();
                }
                Err(e) => {
                    warn!(profile_id, error = %e, "Failed to fetch onboarding catalog");
                    let _ = tx.send(EngineEvent::OnboardingCatalogLoaded {
                        profile_id,
                        items: Vec::new(),
                    });
                    ctx.request_repaint();
                }
            }
        });
    }

    pub fn open_settings(&mut self) {
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        self.settings_open = true;
        self.cache_usage = None;
    }

    pub fn retry_home(&mut self) {
        self.loading_home = true;
        self.home_error = None;
        if let Some(engine) = self.engine.clone() {
            let store = self.store.store_clone();
            let tx = self.tx.clone();
            let ctx = self.egui_ctx.clone();
            self.runtime.spawn(async move {
                match engine.get_home_feed().await {
                    Ok(mut feed) => {
                        if let Some(hero_item) = feed.hero.as_mut() {
                            engine
                                .enrich_hero_imdb(std::slice::from_mut(hero_item), &store)
                                .await;
                        }
                        engine.enrich_hero_imdb(&mut feed.featured, &store).await;
                        let _ = tx.send(EngineEvent::HomeLoaded(feed));
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::HomeError(e.to_string()));
                    }
                }
                ctx.request_repaint();
            });
        } else {
            self.loading_home = false;
            self.home_error = Some(
                self.engine_error
                    .clone()
                    .unwrap_or_else(|| "Catalog engine is not ready yet.".to_owned()),
            );
        }
    }

    pub fn retry_detail(&mut self) {
        if let Some(stub) = self.detail.as_ref().map(|d| d.stub.clone()) {
            let ctx = self.egui_ctx.clone();
            self.open_detail(stub, false, &ctx);
        }
    }

    pub fn open_genre_browse(&mut self, media_type: BrowseMediaType, genre_id: Option<u64>) {
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        self.stop_detail_trailer();
        self.screen = Screen::Browse;
        self.genre_browse.reset_for(media_type, genre_id);
        self.fetch_browse_page(media_type, genre_id, 1);
    }

    fn fetch_browse_page(
        &mut self,
        media_type: BrowseMediaType,
        genre_id: Option<u64>,
        page: u32,
    ) {
        self.genre_browse.loading = true;
        self.genre_browse.error = None;
        if let Some(engine) = self.engine.clone() {
            let maturity = self.store.active_maturity();
            let tx = self.tx.clone();
            let ctx = self.egui_ctx.clone();
            self.runtime.spawn(async move {
                match engine
                    .discover_genre_page(media_type.as_tmdb_str(), genre_id, page, maturity)
                    .await
                {
                    Ok(items) => {
                        let _ = tx.send(EngineEvent::BrowsePageLoaded {
                            media_type,
                            genre_id,
                            page,
                            items,
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::BrowseError {
                            message: e.to_string(),
                        });
                    }
                }
                ctx.request_repaint();
            });
        } else {
            self.genre_browse.loading = false;
            self.genre_browse.error = Some("Catalog engine is not ready yet.".to_owned());
        }
    }

    pub fn start_hover_preview_trailer(&mut self, item: MediaItem) {
        if !matches!(self.screen, Screen::Home)
            || self.player.is_some()
            || self.command_palette.open
            || self.settings_open
        {
            return;
        }
        let key = (item.media_type.clone(), item.id);
        if self.hover_trailer_active_key.as_ref() == Some(&key) {
            return;
        }
        self.stop_hover_preview_trailer();
        self.hover_trailer_active_key = Some(key.clone());
        self.hover_trailer_loaded = false;

        if let Some((cached_url, cached_at)) = self.hover_trailer_cache.get(&key) {
            let ttl = if cached_url.is_some() {
                Duration::from_secs(20 * 60)
            } else {
                Duration::from_secs(5 * 60)
            };
            if cached_at.elapsed() < ttl {
                if let Some(video_url) = cached_url.clone()
                    && let Some(mpv) = self.mpv.as_mut()
                {
                    info!(
                        media_type = %key.0,
                        id = key.1,
                        title = %item.title,
                        "Loading cached hover preview trailer into pooled mpv"
                    );
                    mpv.reset_letterbox_scan();
                    mpv.load_trailer(&video_url, None, true);
                    self.hover_trailer_loaded = true;
                    self.egui_ctx.request_repaint();
                }
                return;
            }
        }

        info!(
            media_type = %item.media_type,
            id = item.id,
            title = %item.title,
            "Starting hover preview trailer lookup"
        );

        let engine = self.engine.clone();
        let title = item.title.clone();
        let year = item.year.clone();
        let media_type = item.media_type.clone();
        let media_id = item.id;
        let tx = self.tx.clone();
        let ctx = self.egui_ctx.clone();
        self.runtime.spawn(async move {
            let tmdb_key = if let Some(engine) = engine {
                match engine.get_media_detail(&media_type, media_id).await {
                    Ok(detail) => {
                        info!(
                            media_type = %media_type,
                            id = media_id,
                            title = %title,
                            tmdb_trailer_key = ?detail.trailer_key,
                            "Resolved TMDB detail for hover preview trailer"
                        );
                        detail.trailer_key
                    }
                    Err(e) => {
                        warn!(
                            media_type = %media_type,
                            id = media_id,
                            title = %title,
                            error = %e,
                            "TMDB detail lookup failed for hover preview; falling back to yt-dlp search"
                        );
                        None
                    }
                }
            } else {
                None
            };

            let urls = tokio::task::spawn_blocking(move || {
                resolve_hover_preview_urls(
                    tmdb_key.as_deref(),
                    &title,
                    year.as_deref(),
                    &media_type,
                )
            })
            .await
            .ok()
            .flatten();
            let _ = tx.send(EngineEvent::HoverTrailerResolved { key, urls });
            ctx.request_repaint();
        });
    }

    pub fn stop_hover_preview_trailer(&mut self) {
        if self.hover_trailer_loaded
            && self.player.is_none()
            && !self.detail.as_ref().is_some_and(|d| d.trailer_loaded)
            && let Some(mpv) = &self.mpv
        {
            mpv.stop();
        }
        self.hover_trailer_active_key = None;
        self.hover_trailer_loaded = false;
    }

    pub fn hover_preview_texture(&self) -> Option<egui::TextureId> {
        if !matches!(self.screen, Screen::Home)
            || self.player.is_some()
            || !self.hover_trailer_loaded
        {
            return None;
        }
        let active = self.hover_preview.active_item.as_ref()?;
        let active_key = self.hover_trailer_active_key.as_ref()?;
        if active_key.0 != active.media_type || active_key.1 != active.id {
            return None;
        }
        let mpv = self.mpv.as_ref()?;
        if mpv.texture_id != egui::TextureId::User(0) && mpv.is_video_ready() {
            Some(mpv.texture_id)
        } else {
            None
        }
    }

    fn local_search_matches(&self, query: &str, limit: usize) -> Vec<MediaItem> {
        let history_items: Vec<MediaItem> =
            self.store.history.iter().map(|h| h.item.clone()).collect();
        let corpus = velvet_core::search::collect_searchable_corpus(
            self.home_feed.as_ref(),
            &history_items,
            &self.store.watchlist,
        );
        let raw: Vec<MediaItem> = velvet_core::search::search_local(query, &corpus, limit)
            .into_iter()
            .map(|m| m.item)
            .collect();
        velvet_core::profiles::filter_items_by_maturity(raw, self.store.active_maturity())
    }

    fn handle_palette_action(&mut self, action: PaletteAction, ctx: &egui::Context) {
        match action {
            PaletteAction::None | PaletteAction::Close => {}
            PaletteAction::OpenMedia(item) => {
                self.open_detail(item, false, ctx);
            }
            PaletteAction::NavigateHome => {
                self.stop_detail_trailer();
                self.hover_preview.clear();
                self.stop_hover_preview_trailer();
                self.search_query.clear();
                self.raw_search_results.clear();
                self.search_results.clear();
                self.searching = false;
                self.last_search_edit = None;
                self.last_sent_search.clear();
                self.nav_tab = NavTab::Home;
                self.nav_tab_changed_at = Instant::now();
                self.screen = Screen::Home;
            }
            PaletteAction::NavigateMovies => {
                self.stop_detail_trailer();
                self.hover_preview.clear();
                self.stop_hover_preview_trailer();
                self.search_query.clear();
                self.raw_search_results.clear();
                self.search_results.clear();
                self.searching = false;
                self.last_search_edit = None;
                self.last_sent_search.clear();
                self.nav_tab = NavTab::Movies;
                self.nav_tab_changed_at = Instant::now();
                self.screen = Screen::Home;
            }
            PaletteAction::NavigateTv => {
                self.stop_detail_trailer();
                self.hover_preview.clear();
                self.stop_hover_preview_trailer();
                self.search_query.clear();
                self.raw_search_results.clear();
                self.search_results.clear();
                self.searching = false;
                self.last_search_edit = None;
                self.last_sent_search.clear();
                self.nav_tab = NavTab::Tv;
                self.nav_tab_changed_at = Instant::now();
                self.screen = Screen::Home;
            }
            PaletteAction::NavigateMyList => {
                self.stop_detail_trailer();
                self.hover_preview.clear();
                self.stop_hover_preview_trailer();
                self.search_query.clear();
                self.raw_search_results.clear();
                self.search_results.clear();
                self.searching = false;
                self.last_search_edit = None;
                self.last_sent_search.clear();
                self.nav_tab = NavTab::MyList;
                self.nav_tab_changed_at = Instant::now();
                self.screen = Screen::Home;
            }
            PaletteAction::OpenGenreBrowse => {
                self.open_genre_browse(BrowseMediaType::Movie, None);
            }
            PaletteAction::SwitchProfile => {
                self.handle_profile_action(ui::profiles::ProfileAction::SignedOut, ctx);
            }
            PaletteAction::OpenSettings => {
                self.open_settings();
            }
            PaletteAction::ToggleReduceMotion => {
                let next = if self
                    .store
                    .settings
                    .reduce_motion
                    .is_reduced(self.os_reduced_motion)
                {
                    ReduceMotionMode::Off
                } else {
                    ReduceMotionMode::On
                };
                self.store.settings.reduce_motion = next;
                self.store.save_settings();
                self.sync_reduced_motion(ctx, false);
            }
            PaletteAction::TogglePerfHud => {
                self.perf_hud.toggle();
            }
        }
    }

    fn reapply_maturity_filters(&mut self) {
        let maturity = self.store.active_maturity();
        if let Some(raw) = self.raw_home_feed.as_ref() {
            self.home_feed = Some(velvet_core::profiles::filter_home_feed_by_maturity(
                raw.clone(),
                maturity,
            ));
        }
        if !self.raw_search_results.is_empty() {
            self.search_results = velvet_core::profiles::filter_items_by_maturity(
                self.raw_search_results.clone(),
                maturity,
            );
        }
    }

    pub fn handle_profile_action(
        &mut self,
        action: ui::profiles::ProfileAction,
        ctx: &egui::Context,
    ) {
        match action {
            ui::profiles::ProfileAction::None => {}
            ui::profiles::ProfileAction::Activated(id) => {
                if let Err(e) = self.store.select_profile(id) {
                    warn!(profile_id = id, error = %e, "Failed to activate profile");
                }
                self.sync_reduced_motion(ctx, false);
                if let Some(mpv) = &self.mpv {
                    mpv.set_hwdec(self.store.settings.hwdec);
                }
                self.custom_cache_gb_input = self
                    .store
                    .settings
                    .cache_max_gb
                    .map(|g| g.to_string())
                    .unwrap_or_default();
                self.reapply_maturity_filters();
                self.hidden_keys = self.store.list_hidden_keys();
                self.personalized_feed = None;
                self.home_scroll_y = 0.0;
                self.hero_idx = 0;
                self.hero_prev_idx = None;
                self.hero_switched_at = Instant::now();
                self.hero_last_auto_at = Instant::now();
                self.nav_tab = NavTab::Home;
                self.nav_tab_changed_at = Instant::now();

                let onboarding_completed = self.store.is_onboarding_completed(id);
                let has_existing_activity = !self.store.history.is_empty()
                    || !self.store.watchlist.is_empty()
                    || !self.hidden_keys.is_empty()
                    || !self
                        .store
                        .store_clone()
                        .list_signals(id, 1)
                        .unwrap_or_default()
                        .is_empty();

                if !onboarding_completed
                    && !has_existing_activity
                    && let Some(profile) = self.store.active_profile().cloned()
                {
                    self.onboarding = Some(ui::onboarding::OnboardingState::new(
                        profile.id,
                        profile.name.clone(),
                        Vec::new(),
                    ));
                    self.screen = Screen::Onboarding;
                    self.fetch_onboarding_catalog_for(profile.id, profile.maturity_level, ctx);
                } else {
                    if !onboarding_completed && has_existing_activity {
                        self.store.set_onboarding_completed(id, true);
                    }
                    self.onboarding = None;
                    self.screen = Screen::Home;
                    self.trigger_personalization_refresh();
                }
            }
            ui::profiles::ProfileAction::SignedOut => {
                if self.player.is_some() {
                    self.close_player(ctx);
                }
                self.hover_preview.clear();
                self.stop_hover_preview_trailer();
                self.stop_detail_trailer();
                self.command_palette.close();
                self.detail = None;
                self.onboarding = None;
                self.personalized_feed = None;
                self.hidden_keys.clear();
                self.settings_open = false;
                self.screen = Screen::ProfilePicker;
                self.profile_ui.picker_entered_at = Instant::now();
                self.profile_ui.manage_mode = false;
                self.profile_ui.nav_menu_open = false;
            }
            ui::profiles::ProfileAction::ProfileMutated => {
                self.reapply_maturity_filters();
                self.trigger_personalization_refresh();
            }
        }
    }

    pub fn sync_reduced_motion(&mut self, ctx: &egui::Context, refresh_os: bool) {
        if refresh_os {
            self.os_reduced_motion = os_prefers_reduced_motion();
        }
        let active = self.store.settings.reduce_motion.is_reduced(self.os_reduced_motion);
        set_reduced_motion(ctx, active);
    }

    pub fn refresh_cache_usage(&mut self, ctx: &egui::Context) {
        let root = self.store.settings.effective_cache_root();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.runtime.spawn_blocking(move || {
            let usage = velvet_core::cache::compute_cache_usage(&root);
            let _ = tx.send(EngineEvent::CacheUsageComputed(usage));
            ctx.request_repaint();
        });
    }

    pub fn pick_cache_folder(&mut self, ctx: &egui::Context) {
        if self.cache_busy {
            return;
        }
        self.cache_busy = true;
        let current = self.store.settings.effective_cache_root();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new().set_title("Choose Velvet Cache Folder");
            if current.exists() {
                dlg = dlg.set_directory(&current);
            }
            let picked = dlg.pick_folder();
            let _ = tx.send(EngineEvent::CacheFolderPicked(picked));
            ctx.request_repaint();
        });
    }

    pub fn apply_cache_root(&mut self, new_root: PathBuf, ctx: &egui::Context) {
        let old_root = self.store.settings.effective_cache_root();
        if old_root == new_root {
            self.cache_busy = false;
            self.cache_status = Some(("Cache folder unchanged.".to_owned(), false));
            return;
        }

        // Validate write & free space synchronously? No — do it off-thread so UI never blocks!
        let playing_now = self.player.is_some();
        let max_bytes = self.store.settings.effective_cache_max_bytes();
        let engine_opt = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.cache_busy = true;

        self.runtime.spawn(async move {
            let validate_target = new_root.clone();
            let validation = tokio::task::spawn_blocking(move || {
                velvet_core::cache::validate_cache_dir(&validate_target)
            })
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!("Validation task failed: {e}")));

            let free_bytes = match validation {
                Ok(free) => free,
                Err(e) => {
                    let usage = tokio::task::spawn_blocking(move || {
                        velvet_core::cache::compute_cache_usage(&old_root)
                    })
                    .await
                    .unwrap_or_default();
                    let _ = tx.send(EngineEvent::CacheDirApplied {
                        new_root: PathBuf::new(),
                        moved: false,
                        message: format!("{e:#}"),
                        is_error: true,
                        usage,
                    });
                    ctx.request_repaint();
                    return;
                }
            };

            if playing_now {
                let usage = tokio::task::spawn_blocking(move || {
                    velvet_core::cache::compute_cache_usage(&old_root)
                })
                .await
                .unwrap_or_default();
                let _ = tx.send(EngineEvent::CacheDirApplied {
                    new_root,
                    moved: false,
                    message: format!(
                        "Validated ({} free). Will move & switch after playback ends.",
                        velvet_core::cache::format_bytes(free_bytes)
                    ),
                    is_error: false,
                    usage,
                });
                ctx.request_repaint();
                return;
            }

            // Idle: move streams/ + images/ cleanly and re-initialize StreamEngine
            let src_move = old_root.clone();
            let dst_move = new_root.clone();
            let move_res = tokio::task::spawn_blocking(move || {
                velvet_core::cache::move_cache_subdirs(&src_move, &dst_move)
            })
            .await
            .unwrap_or_else(|e| Err(anyhow::anyhow!("Move task failed: {e}")));

            if let Err(e) = move_res {
                let usage = tokio::task::spawn_blocking(move || {
                    velvet_core::cache::compute_cache_usage(&old_root)
                })
                .await
                .unwrap_or_default();
                let _ = tx.send(EngineEvent::CacheDirApplied {
                    new_root: PathBuf::new(),
                    moved: false,
                    message: format!("Could not move cache: {e:#}"),
                    is_error: true,
                    usage,
                });
                ctx.request_repaint();
                return;
            }

            if let Some(engine) = engine_opt
                && let Err(e) = engine
                    .reinit_streamer(new_root.join("streams"), max_bytes)
                    .await
            {
                let usage_root = new_root.clone();
                let usage = tokio::task::spawn_blocking(move || {
                    velvet_core::cache::compute_cache_usage(&usage_root)
                })
                .await
                .unwrap_or_default();
                let _ = tx.send(EngineEvent::CacheDirApplied {
                    new_root,
                    moved: true,
                    message: format!("Moved cache; restart Velvet to rebind streamer ({e:#})"),
                    is_error: true,
                    usage,
                });
                ctx.request_repaint();
                return;
            }

            let usage_root = new_root.clone();
            let usage = tokio::task::spawn_blocking(move || {
                velvet_core::cache::compute_cache_usage(&usage_root)
            })
            .await
            .unwrap_or_default();
            let _ = tx.send(EngineEvent::CacheDirApplied {
                new_root,
                moved: true,
                message: format!(
                    "Cache moved ({} free).",
                    velvet_core::cache::format_bytes(free_bytes)
                ),
                is_error: false,
                usage,
            });
            ctx.request_repaint();
        });
    }

    pub fn apply_cache_max_gb(&mut self, max_gb: Option<u64>, ctx: &egui::Context) {
        self.store.settings.cache_max_gb = max_gb;
        self.custom_cache_gb_input = max_gb.map(|g| g.to_string()).unwrap_or_default();
        self.store.save_settings();

        let root = self.store.settings.effective_cache_root();
        let max_bytes = self.store.settings.effective_cache_max_bytes();
        let img_cap = velvet_core::cache::images_cache_cap_bytes(max_bytes);
        self.images.set_cache_config(root.join("images"), img_cap);

        let engine_opt = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            if let Some(engine) = engine_opt {
                engine.set_max_cache_bytes(max_bytes).await;
            }
            let usage = tokio::task::spawn_blocking(move || {
                velvet_core::cache::compute_cache_usage(&root)
            })
            .await
            .unwrap_or_default();
            let _ = tx.send(EngineEvent::CacheUsageComputed(usage));
            ctx.request_repaint();
        });
    }

    pub fn clear_cache_now(&mut self, ctx: &egui::Context) {
        if self.cache_busy {
            return;
        }
        self.cache_busy = true;
        self.images.clear_failures();
        let root = self.store.settings.effective_cache_root();
        let engine_opt = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let protected = match engine_opt {
                Some(engine) => engine.active_protected_substrings().await,
                None => Vec::new(),
            };
            let (freed_bytes, usage) = tokio::task::spawn_blocking(move || {
                let freed = velvet_core::cache::clear_cache_root(&root, &protected);
                let usage = velvet_core::cache::compute_cache_usage(&root);
                (freed, usage)
            })
            .await
            .unwrap_or((0, velvet_core::cache::CacheUsage::default()));
            let _ = tx.send(EngineEvent::CacheCleared { freed_bytes, usage });
            ctx.request_repaint();
        });
    }

    pub fn open_detail_from_rect(
        &mut self,
        item: MediaItem,
        autoplay: bool,
        from_rect: Option<egui::Rect>,
        ctx: &egui::Context,
    ) {
        self.shared_morph = from_rect.map(|r| {
            let img = item.backdrop_url.clone().or_else(|| item.poster_url.clone());
            SharedElementMorph::new(r, img, crate::theme::Radius::CARD as f32)
        });
        self.open_detail(item, autoplay, ctx);
    }

    pub fn retest_bandwidth(&mut self, ctx: &egui::Context) {
        if self.bandwidth_checking {
            return;
        }
        self.bandwidth_checking = true;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.runtime.spawn(async move {
            let mbps = probe_network_bandwidth().await;
            let _ = tx.send(EngineEvent::BandwidthMeasured(mbps));
            ctx.request_repaint();
        });
    }

    /// Adaptive Auto playback: connects to the fastest starter server (720p or 1080p based on
    /// detected network bandwidth) for instant start, then preloads and seamlessly swaps to 4K.
    pub fn start_auto_playback(
        &mut self,
        item: MediaItem,
        episode: Option<EpisodeItem>,
        all_sources: Vec<StreamSource>,
        resume_secs: Option<f64>,
        ctx: &egui::Context,
    ) {
        let Some(starter) = fastest_starter_source(&all_sources, self.bandwidth_mbps) else {
            return;
        };
        let highest = highest_quality_source(&all_sources);
        let upgrade_target = highest.filter(|hi| {
            quality_rank(&hi.quality) > quality_rank(&starter.quality)
                && hi.info_hash != starter.info_hash
        });
        self.start_playback_inner(
            item,
            episode,
            starter,
            PreferredQuality::Auto,
            all_sources,
            resume_secs,
            upgrade_target,
            ctx,
        );
    }

    pub fn stop_detail_trailer(&mut self) {
        let mut drop_prewarm: Option<String> = None;
        if let Some(d) = self.detail.as_mut() {
            if d.trailer_loaded
                && let Some(mpv) = &self.mpv {
                    mpv.stop();
                }
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
            drop_prewarm = d.prewarmed_hash.take();
        }
        if let Some(h) = drop_prewarm {
            let active_match = self
                .player
                .as_ref()
                .map(|p| p.active_source.info_hash == h)
                .unwrap_or(false);
            if !active_match {
                self.stop_torrent_bg(h);
            }
        }
    }

    pub fn open_detail(&mut self, item: MediaItem, autoplay: bool, ctx: &egui::Context) {
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        self.stop_detail_trailer();
        self.detail_error = None;
        let media_type = item.media_type.clone();
        let id = item.id;
        self.detail_scroll_y = 0.0;
        let now = Instant::now();
        self.detail_entered_at = Some(now);
        self.detail_dwell_recorded = false;
        self.trailer_signal_recorded = false;
        self.detail = Some(DetailState {
            stub: item,
            detail: None,
            loading: true,
            selected_season: 1,
            episodes: Vec::new(),
            loading_episodes: false,
            selected_episode: None,
            streams: Vec::new(),
            loading_streams: true,
            filter: StreamFilter::All,
            entered_at: now,
            autoplay_when_ready: autoplay,
            trailer_urls: None,
            trailer_resolving: false,
            trailer_failed: false,
            trailer_loaded: false,
            trailer_playing: false,
            trailer_user_paused: false,
            trailer_muted: false,
            trailer_dwell_started_at: now,
            trailer_ui_fade: 0.0,
            trailer_video_alpha: 0.0,
            trailer_ready_frames: false,
            prewarmed_hash: None,
        });
        self.screen = Screen::Detail;
        if let Some(pending_root) = self.pending_cache_root.take() {
            self.apply_cache_root(pending_root, ctx);
        }

        if let Some(engine) = self.engine.clone() {
            let store = self.store.store_clone();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                match engine
                    .get_media_detail_with_store(&media_type, id, Some(&store))
                    .await
                {
                    Ok(detail) => {
                        let imdb_id = detail.imdb_id.clone();
                        let first_season = detail
                            .seasons
                            .iter()
                            .find(|s| s.season_number >= 1)
                            .map(|s| s.season_number);
                        let _ = tx.send(EngineEvent::DetailLoaded(detail));
                        ctx.request_repaint();

                        if media_type == "tv" {
                            if let Some(snum) = first_season
                                && let Ok(eps) = engine.get_season_episodes(id, snum).await {
                                    let first_ep = eps.first().map(|e| e.episode_number);
                                    let _ = tx.send(EngineEvent::SeasonEpisodesLoaded(id, snum, eps));
                                    ctx.request_repaint();
                                    if let (Some(imdb), Some(ep_num)) = (imdb_id, first_ep)
                                        && let Ok(streams) = engine
                                            .resolve_streams("tv", &imdb, Some(snum), Some(ep_num))
                                            .await
                                        {
                                            let key = format!("tv:{imdb}:{snum}:{ep_num}");
                                            let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                                            ctx.request_repaint();
                                        }
                                }
                        } else if let Some(imdb) = imdb_id
                            && let Ok(streams) =
                                engine.resolve_streams("movie", &imdb, None, None).await
                            {
                                let key = format!("movie:{imdb}");
                                let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                                ctx.request_repaint();
                            }
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::DetailError(id, e.to_string()));
                        ctx.request_repaint();
                    }
                }
            });
        }
    }

    pub fn load_season(&mut self, tv_id: u64, season_number: u32, ctx: &egui::Context) {
        if let Some(d) = self.detail.as_mut() {
            d.selected_season = season_number;
            d.loading_episodes = true;
            d.episodes.clear();
        }
        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                if let Ok(eps) = engine.get_season_episodes(tv_id, season_number).await {
                    let _ = tx.send(EngineEvent::SeasonEpisodesLoaded(tv_id, season_number, eps));
                    ctx.request_repaint();
                }
            });
        }
    }

    pub fn select_episode_and_resolve(&mut self, ep: EpisodeItem, autoplay: bool, ctx: &egui::Context) {
        let imdb = self
            .detail
            .as_ref()
            .and_then(|d| d.detail.as_ref())
            .and_then(|d| d.imdb_id.clone());
        if let Some(d) = self.detail.as_mut() {
            d.selected_episode = Some(ep.clone());
            d.loading_streams = true;
            d.streams.clear();
            d.autoplay_when_ready = autoplay;
        }
        if let (Some(engine), Some(imdb)) = (self.engine.clone(), imdb) {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                match engine
                    .resolve_streams("tv", &imdb, Some(ep.season_number), Some(ep.episode_number))
                    .await
                {
                    Ok(streams) => {
                        let key = format!("tv:{imdb}:{}:{}", ep.season_number, ep.episode_number);
                        let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                    }
                }
                ctx.request_repaint();
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_playback(
        &mut self,
        item: MediaItem,
        episode: Option<EpisodeItem>,
        source: StreamSource,
        selected_quality: PreferredQuality,
        all_sources: Vec<StreamSource>,
        resume_secs: Option<f64>,
        ctx: &egui::Context,
    ) {
        self.start_playback_inner(
            item,
            episode,
            source,
            selected_quality,
            all_sources,
            resume_secs,
            None,
            ctx,
        );
    }

    fn stop_torrent_bg(&self, hash: String) {
        if let Some(engine) = self.engine.clone() {
            self.runtime.spawn(async move {
                let _ = engine.stop_stream(&hash).await;
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_playback_inner(
        &mut self,
        item: MediaItem,
        episode: Option<EpisodeItem>,
        source: StreamSource,
        selected_quality: PreferredQuality,
        all_sources: Vec<StreamSource>,
        resume_secs: Option<f64>,
        auto_upgrade_target: Option<StreamSource>,
        ctx: &egui::Context,
    ) {
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        if let Some(d) = self.detail.as_mut() {
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
            d.trailer_ui_fade = 0.0;
            d.trailer_video_alpha = 0.0;
        }
        if let Some(mpv) = &self.mpv {
            mpv.stop();
        }

        // Carry over subtitle state ONLY when switching quality for the same item/episode
        let same_content = self
            .player
            .as_ref()
            .map(|prev| {
                prev.item.id == item.id
                    && prev.item.media_type == item.media_type
                    && prev.episode.as_ref().map(|e| (e.season_number, e.episode_number))
                        == episode.as_ref().map(|e| (e.season_number, e.episode_number))
            })
            .unwrap_or(false);

        let (carried_sub_lang, carried_ext_subs, carried_ext_sub_path) = if same_content {
            self.player
                .as_ref()
                .map(|p| {
                    (
                        p.preferred_sub_lang.clone(),
                        p.external_subs.clone(),
                        p.active_ext_sub_path.clone(),
                    )
                })
                .unwrap_or((None, Vec::new(), None))
        } else {
            (self.store.settings.last_subtitle_lang.clone(), Vec::new(), None)
        };

        // Keep matching pre-warmed detail torrent alive; stop any mismatched pre-warmed torrent
        if let Some(d) = self.detail.as_mut()
            && let Some(pre_h) = d.prewarmed_hash.take()
                && pre_h != source.info_hash {
                    self.stop_torrent_bg(pre_h);
                }

        // Stop previous active stream & any in-progress preload torrent so zero torrents leak
        let mut to_stop: Vec<String> = Vec::new();
        if let Some(prev_p) = self.player.as_ref() {
            if let Some(prev) = prev_p.stream_info.as_ref()
                && prev.info_hash != source.info_hash {
                    to_stop.push(prev.info_hash.clone());
                }
            if let Some(pre) = prev_p.preload_info.as_ref() {
                if pre.info_hash != source.info_hash && !to_stop.contains(&pre.info_hash) {
                    to_stop.push(pre.info_hash.clone());
                }
            } else if prev_p.preload_started
                && let Some(t) = prev_p.auto_upgrade_target.as_ref()
                    && t.info_hash != source.info_hash && !to_stop.contains(&t.info_hash) {
                        to_stop.push(t.info_hash.clone());
                    }
        }
        for hash in to_stop {
            self.stop_torrent_bg(hash);
        }

        let season = episode.as_ref().map(|e| e.season_number);
        let ep_num = episode.as_ref().map(|e| e.episode_number);

        // Resolve saved resume position BEFORE record_watch so we never lose it!
        let effective_resume = resume_secs
            .or_else(|| self.store.resume_position(&item.media_type, item.id, season, ep_num));

        info!(
            title = %item.title,
            media_type = %item.media_type,
            tmdb_id = item.id,
            season = ?season,
            episode = ?ep_num,
            quality = %source.quality,
            info_hash = %source.info_hash,
            resume_secs = ?effective_resume,
            same_content,
            "Starting stream playback"
        );

        self.store.record_watch(
            item.clone(),
            season,
            ep_num,
            effective_resume.unwrap_or(0.0),
            0.0,
        );
        self.active_media_for_signals = Some(item.clone());

        let info_hash = source.info_hash.clone();
        let file_idx = source.file_idx;
        let trackers = source.trackers.clone();
        let was_fullscreen = self.player.as_ref().map(|p| p.is_fullscreen).unwrap_or(false);
        let need_sub_fetch = !same_content || carried_ext_subs.is_empty();
        let detail_imdb = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id && d.stub.media_type == item.media_type)
            .and_then(|d| d.detail.as_ref())
            .and_then(|d| d.imdb_id.clone());

        let sub_media_type = item.media_type.clone();
        let sub_tmdb_id = item.id;
        let sub_title = item.title.clone();
        let sub_release_hint = source
            .filename
            .clone()
            .filter(|f| !f.trim().is_empty())
            .or_else(|| Some(source.title.clone()));
        let init_pos = effective_resume.unwrap_or(0.0);

        self.player = Some(PlayerState {
            item,
            episode,
            active_source: source,
            selected_quality,
            available_sources: all_sources,
            stream_info: None,
            stream_error: None,
            mpv_loaded_url: None,
            pending_seek_secs: effective_resume.filter(|s| *s > 2.0),
            show_resume_flash: !same_content && effective_resume.filter(|s| *s > 2.0).is_some(),
            auto_upgrade_target,
            preload_info: None,
            preload_started: false,
            preload_ready_at: None,
            first_frame_at: None,
            preferred_sub_lang: carried_sub_lang,
            external_subs: carried_ext_subs,
            active_ext_sub_path: carried_ext_sub_path,
            downloading_sub_lang: None,
            needs_sub_apply: true,
            needs_audio_apply: true,
            sub_delay_secs: 0.0,
            auto_4k_swapped_at: None,
            stall_started_at: None,
            auto_4k_blocked: false,
            last_valid_time_pos: init_pos,
            last_time_progress_at: Instant::now(),
            last_observed_time_pos: init_pos,
            was_frozen: true,
            notice: None,
            snapshot: PlaybackSnapshot {
                volume: 100.0,
                buffering: true,
                idle: true,
                ..Default::default()
            },
            last_poll: Instant::now(),
            last_stats_poll: Instant::now(),
            last_mouse_move: Instant::now(),
            last_pointer_pos: None,
            osd_alpha: 1.0,
            buffer_alpha: 1.0,
            scrub_spring: Spring::new(0.0, 320.0, 28.0),
            drawer: PlayerDrawer::None,
            last_drawer: PlayerDrawer::None,
            drawer_spring: Spring::new(0.0, 520.0, 45.6),
            quality_btn_rect: None,
            tracks_btn_rect: None,
            stats_btn_rect: None,
            center_flash: None,
            is_fullscreen: was_fullscreen,
            last_history_save: Instant::now(),
            opened_at: Instant::now(),
            ttff_ms: None,
            rebuffer_started_at: None,
        });
        self.screen = Screen::Player;

        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx_s = ctx.clone();
            let eng_s = engine.clone();
            self.runtime.spawn(async move {
                match eng_s.start_stream(&info_hash, file_idx, &trackers).await {
                    Ok(info) => {
                        let _ = tx.send(EngineEvent::StreamStarted(info));
                    }
                    Err(e) => {
                        warn!(error = %e, info_hash = %info_hash, "Stream start failed");
                        let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                    }
                }
                ctx_s.request_repaint();
            });

            if need_sub_fetch {
                let tx_sub = self.tx.clone();
                let ctx_sub = ctx.clone();
                self.runtime.spawn(async move {
                    let imdb = match detail_imdb {
                        Some(id) => Some(id),
                        None => engine
                            .get_media_detail(&sub_media_type, sub_tmdb_id)
                            .await
                            .ok()
                            .and_then(|d| d.imdb_id),
                    };
                    if let Some(imdb_id) = imdb {
                        let subs = engine
                            .fetch_subtitles(
                                &sub_media_type,
                                &imdb_id,
                                sub_tmdb_id,
                                &sub_title,
                                season,
                                ep_num,
                                sub_release_hint.as_deref(),
                            )
                            .await;
                        let _ = tx_sub.send(EngineEvent::SubtitlesLoaded(subs));
                        ctx_sub.request_repaint();
                    }
                });
            }
        }
    }

    /// Downloads an external open-source subtitle asynchronously and attaches it via mpv sub-add
    /// without ever switching or restarting the torrent stream.
    pub fn select_external_subtitle(&mut self, sub: ExternalSubtitle, ctx: &egui::Context) {
        let lang_code = sub.lang_code.clone();
        if let Some(p) = self.player.as_mut() {
            // If already downloaded & cached for this language, attach instantly!
            if let Some((cached_lang, cached_path)) = p.active_ext_sub_path.as_ref()
                && cached_lang == &lang_code && cached_path.exists() {
                    if let Some(mpv) = &self.mpv {
                        mpv.add_external_sub(&cached_path.to_string_lossy());
                    }
                    p.preferred_sub_lang = Some(lang_code);
                    p.needs_sub_apply = false;
                    return;
                }
            p.preferred_sub_lang = Some(lang_code.clone());
            p.downloading_sub_lang = Some(lang_code.clone());
            p.needs_sub_apply = false;
        }

        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                match engine.download_subtitle(&sub.url).await {
                    Ok(content) => {
                        let dir = std::env::temp_dir().join("velvet_subs");
                        let _ = std::fs::create_dir_all(&dir);
                        let safe_id: String = sub
                            .id
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                            .collect();
                        let path = dir.join(format!("{safe_id}.srt"));
                        if let Err(e) = std::fs::write(&path, content.as_bytes()) {
                            warn!(error = %e, path = %path.display(), "Failed writing external subtitle");
                        } else {
                            let _ = tx.send(EngineEvent::ExternalSubReady(lang_code, path));
                            ctx.request_repaint();
                        }
                    }
                    Err(e) => {
                        warn!(error = %e, url = %sub.url, "Failed downloading external subtitle");
                    }
                }
            });
        }
    }

    /// Seamlessly swaps from the fast-start starter stream to the already-buffered 4K stream
    /// directly at `current_time`, then stops the starter torrent in the background.
    pub fn swap_to_preloaded_stream(
        &mut self,
        target: StreamSource,
        preload: ActiveStreamInfo,
        current_time: f64,
    ) {
        let old_hash = self
            .player
            .as_ref()
            .and_then(|p| p.stream_info.as_ref().map(|i| i.info_hash.clone()))
            .or_else(|| self.player.as_ref().map(|p| p.active_source.info_hash.clone()));

        let start_at = if current_time > 1.0 {
            Some(current_time)
        } else {
            None
        };

        info!(
            target_quality = %target.quality,
            info_hash = %preload.info_hash,
            at_secs = format_args!("{:.2}", current_time),
            downloaded_mb = format_args!("{:.1}", preload.downloaded_bytes as f64 / (1024.0 * 1024.0)),
            speed_mbps = format_args!("{:.1}", preload.download_speed_mbps),
            peers = preload.peers_live,
            "Swapping to preloaded stream"
        );

        if let Some(mpv) = &self.mpv {
            mpv.load_url_at(&preload.stream_url, start_at);
        }

        if let Some(p) = self.player.as_mut() {
            let is_4k = target.quality == "4K";
            p.mpv_loaded_url = Some(preload.stream_url.clone());
            p.pending_seek_secs = start_at;
            p.show_resume_flash = false;
            p.active_source = target;
            p.stream_info = Some(preload.clone());
            p.auto_upgrade_target = None;
            p.preload_info = None;
            p.preload_started = false;
            p.preload_ready_at = None;
            p.snapshot.buffering = true;
            p.snapshot.duration = 0.0;
            p.snapshot.time_pos = current_time;
            p.snapshot.audio_tracks.clear();
            p.snapshot.sub_tracks.clear();
            p.needs_sub_apply = true;
            p.needs_audio_apply = true;
            p.auto_4k_swapped_at = is_4k.then(Instant::now);
            p.stall_started_at = None;
            p.last_valid_time_pos = current_time;
            p.last_time_progress_at = Instant::now();
            p.last_observed_time_pos = current_time;
            p.was_frozen = true;
        }

        if let Some(old) = old_hash
            && old != preload.info_hash {
                self.stop_torrent_bg(old);
            }
    }

    /// Instant fallback when Auto-4K stalls: drops to best 1080p (or 720p) at `resume_at`,
    /// stops the stalled 4K torrent, blocks future Auto-4K re-upgrades (zero ping-pong),
    /// carries over `preferred_sub_lang` + cached external sub, and flashes a subtle notice.
    pub fn fallback_auto_4k_to_1080p(&mut self, resume_at: f64, ctx: &egui::Context) {
        let Some((item, episode, available_sources, sub_lang)) = self.player.as_ref().map(|p| {
            (
                p.item.clone(),
                p.episode.clone(),
                p.available_sources.clone(),
                p.preferred_sub_lang.clone(),
            )
        }) else {
            return;
        };

        let Some(fallback_src) = available_sources
            .iter()
            .find(|s| s.quality == "1080p")
            .or_else(|| available_sources.iter().find(|s| s.quality == "720p"))
            .cloned()
        else {
            if let Some(p) = self.player.as_mut() {
                p.auto_4k_blocked = true;
                p.stall_started_at = None;
            }
            return;
        };

        warn!(
            fallback_quality = %fallback_src.quality,
            resume_at = format_args!("{:.2}", resume_at),
            "Executing Auto-4K -> 1080p fallback"
        );

        let notice_text = format!("Switched to {}", fallback_src.quality);
        let resume_opt = if resume_at > 1.0 { Some(resume_at) } else { None };
        self.start_playback_inner(
            item,
            episode,
            fallback_src,
            PreferredQuality::Auto,
            available_sources,
            resume_opt,
            None,
            ctx,
        );

        if let Some(p) = self.player.as_mut() {
            p.auto_4k_blocked = true;
            p.preferred_sub_lang = sub_lang;
            p.notice = Some((notice_text, Instant::now()));
        }
    }

    pub fn close_player(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.detail.as_mut() {
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
            d.trailer_ui_fade = 0.0;
            d.trailer_video_alpha = 0.0;
        }
        if let Some(mpv) = &self.mpv {
            mpv.stop();
        }
        if let Some(p) = self.player.take() {
            if p.is_fullscreen {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            let save_pos = p.snapshot.time_pos.max(p.last_valid_time_pos);
            let duration = p.snapshot.duration;
            if let Some(sig_item) = self.active_media_for_signals.take() {
                self.store
                    .record_playback_signal(&sig_item, save_pos, duration);
                self.trigger_personalization_refresh();
            }
            if save_pos > 1.0 {
                info!(
                    title = %p.item.title,
                    position_secs = format_args!("{:.1}", save_pos),
                    duration_secs = format_args!("{:.1}", duration),
                    "Saved watch progress on player close"
                );
                self.store.record_watch(
                    p.item,
                    p.episode.as_ref().map(|e| e.season_number),
                    p.episode.as_ref().map(|e| e.episode_number),
                    save_pos,
                    duration,
                );
            }
            let mut hashes: Vec<String> = Vec::new();
            if let Some(info) = p.stream_info {
                hashes.push(info.info_hash);
            }
            if let Some(pre) = p.preload_info {
                if !hashes.contains(&pre.info_hash) {
                    hashes.push(pre.info_hash);
                }
            } else if p.preload_started
                && let Some(t) = p.auto_upgrade_target
                    && !hashes.contains(&t.info_hash) {
                        hashes.push(t.info_hash);
                    }
            for h in hashes {
                self.stop_torrent_bg(h);
            }
        }
        if let Some(d) = self.detail.as_mut() {
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
            d.trailer_ui_fade = 0.0;
            d.trailer_video_alpha = 0.0;
            d.trailer_dwell_started_at = Instant::now();
        }
        self.screen = if self.detail.is_some() {
            Screen::Detail
        } else {
            Screen::Home
        };
    }

    fn poll_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                EngineEvent::EngineReady(e) => {
                    self.engine = Some(e);
                    if matches!(self.screen, Screen::Onboarding)
                        && let Some(state) = self.onboarding.as_ref()
                        && state.loading
                        && state.catalog.is_empty()
                    {
                        let profile_id = state.profile_id;
                        let maturity = self.store.active_maturity();
                        self.fetch_onboarding_catalog_for(profile_id, maturity, ctx);
                    }
                    if self.home_feed.is_some() && self.personalized_feed.is_none() {
                        self.trigger_personalization_refresh();
                    }
                }
                EngineEvent::EngineError(err) => {
                    self.loading_home = false;
                    if self.home_feed.is_none() {
                        self.home_error = Some(err.clone());
                    }
                    self.engine_error = Some(err);
                }
                EngineEvent::HomeError(err) => {
                    self.loading_home = false;
                    self.home_error = Some(err);
                }
                EngineEvent::HomeLoaded(feed) => {
                    self.home_error = None;
                    self.raw_home_feed = Some(feed.clone());
                    self.home_feed = Some(velvet_core::profiles::filter_home_feed_by_maturity(
                        feed.clone(),
                        self.store.active_maturity(),
                    ));
                    self.loading_home = false;
                    self.hero_idx = 0;
                    self.hero_prev_idx = None;
                    self.hero_switched_at = Instant::now();
                    self.hero_last_auto_at = Instant::now();
                    self.trigger_personalization_refresh();
                    if let Some(engine) = self.engine.clone() {
                        let mut feed_to_enrich = feed;
                        let store_clone = self.store.store.clone();
                        let tx = self.tx.clone();
                        let ctx_c = ctx.clone();
                        self.runtime.spawn(async move {
                            engine
                                .enrich_home_feed_certifications(
                                    &mut feed_to_enrich,
                                    Some(&store_clone),
                                )
                                .await;
                            let _ = tx.send(EngineEvent::HomeCertificationsLoaded(feed_to_enrich));
                            ctx_c.request_repaint();
                        });
                    }
                }
                EngineEvent::HomeCertificationsLoaded(feed) => {
                    self.raw_home_feed = Some(feed.clone());
                    self.home_feed = Some(velvet_core::profiles::filter_home_feed_by_maturity(
                        feed,
                        self.store.active_maturity(),
                    ));
                    self.trigger_personalization_refresh();
                }
                EngineEvent::SearchLoaded(query, items) => {
                    if query == self.search_query.trim() {
                        self.raw_search_results = items.clone();
                        let remote_filtered = velvet_core::profiles::filter_items_by_maturity(
                            items.clone(),
                            self.store.active_maturity(),
                        );
                        let local_matches = self.local_search_matches(&query, 40);
                        self.search_results = velvet_core::search::merge_search_results(
                            &local_matches,
                            &remote_filtered,
                            &query,
                            40,
                        );
                        self.searching = false;
                        if let Some(engine) = self.engine.clone() {
                            let mut items_to_enrich = items;
                            let store_clone = self.store.store.clone();
                            let tx = self.tx.clone();
                            let ctx_c = ctx.clone();
                            self.runtime.spawn(async move {
                                engine
                                    .enrich_items_certifications(
                                        &mut items_to_enrich,
                                        Some(&store_clone),
                                    )
                                    .await;
                                let _ = tx.send(EngineEvent::SearchCertificationsLoaded(
                                    query,
                                    items_to_enrich,
                                ));
                                ctx_c.request_repaint();
                            });
                        }
                    }
                }
                EngineEvent::SearchCertificationsLoaded(query, items) => {
                    if query == self.search_query.trim() {
                        self.raw_search_results = items.clone();
                        let remote_filtered = velvet_core::profiles::filter_items_by_maturity(
                            items,
                            self.store.active_maturity(),
                        );
                        let local_matches = self.local_search_matches(&query, 40);
                        self.search_results = velvet_core::search::merge_search_results(
                            &local_matches,
                            &remote_filtered,
                            &query,
                            40,
                        );
                    }
                }
                EngineEvent::DetailError(detail_id, err) => {
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == detail_id
                    {
                        d.loading = false;
                        self.detail_error = Some(err);
                    }
                }
                EngineEvent::DetailLoaded(mut detail) => {
                    self.detail_error = None;
                    let maturity = self.store.active_maturity();
                    detail.recommendations = velvet_core::profiles::filter_items_by_maturity(
                        detail.recommendations,
                        maturity,
                    );
                    if maturity != velvet_core::profiles::MaturityLevel::Adults
                        && !detail.recommendations.is_empty()
                        && let Some(engine) = self.engine.clone()
                    {
                        let mut recs = detail.recommendations.clone();
                        let detail_id = detail.id;
                        let store_clone = self.store.store.clone();
                        let tx = self.tx.clone();
                        let ctx_c = ctx.clone();
                        self.runtime.spawn(async move {
                            engine
                                .enrich_items_certifications(&mut recs, Some(&store_clone))
                                .await;
                            let _ = tx.send(EngineEvent::DetailRecommendationsLoaded(
                                detail_id, recs,
                            ));
                            ctx_c.request_repaint();
                        });
                    }
                    type TrailerTarget = (u64, Option<String>, String, Option<String>, String);
                    let mut spawn_trailer: Option<TrailerTarget> = None;
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == detail.id {
                            if let Some(first) = detail.seasons.iter().find(|s| s.season_number >= 1) {
                                d.selected_season = first.season_number;
                                d.loading_episodes = true;
                            }
                            if !d.autoplay_when_ready && !d.trailer_resolving && d.trailer_urls.is_none() {
                                d.trailer_resolving = true;
                                spawn_trailer = Some((
                                    detail.id,
                                    detail.trailer_key.clone(),
                                    detail.title.clone(),
                                    detail.year.clone(),
                                    detail.media_type.clone(),
                                ));
                            }
                            d.detail = Some(detail);
                            d.loading = false;
                        }
                    if let Some((media_id, key, title, year, media_type)) = spawn_trailer {
                        let tx = self.tx.clone();
                        let ctx_tr = ctx.clone();
                        self.runtime.spawn(async move {
                            let res = tokio::task::spawn_blocking(move || {
                                resolve_trailer_urls(
                                    key.as_deref(),
                                    &title,
                                    year.as_deref(),
                                    &media_type,
                                )
                            })
                            .await
                            .ok()
                            .flatten();
                            let _ = tx.send(EngineEvent::TrailerResolved(media_id, res));
                            ctx_tr.request_repaint();
                        });
                    }
                }
                EngineEvent::DetailRecommendationsLoaded(detail_id, recs) => {
                    let maturity = self.store.active_maturity();
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == detail_id
                        && let Some(det) = d.detail.as_mut()
                    {
                        det.recommendations =
                            velvet_core::profiles::filter_items_by_maturity(recs, maturity);
                    }
                }
                EngineEvent::SeasonEpisodesLoaded(tv_id, season, eps) => {
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == tv_id && d.selected_season == season {
                            if d.selected_episode.is_none() {
                                d.selected_episode = eps.first().cloned();
                            }
                            d.episodes = eps;
                            d.loading_episodes = false;
                        }
                }
                EngineEvent::StreamsLoaded(_key, streams) => {
                    let mut autoplay_payload = None;
                    let mut prewarm_source: Option<StreamSource> = None;
                    let mut old_prewarm: Option<String> = None;
                    let pref = self.store.settings.preferred_quality;
                    let bw = self.bandwidth_mbps;
                    if let Some(d) = self.detail.as_mut() {
                        d.streams = streams.clone();
                        d.loading_streams = false;
                        if d.autoplay_when_ready {
                            d.autoplay_when_ready = false;
                            if !streams.is_empty() {
                                autoplay_payload = Some((
                                    d.stub.clone(),
                                    d.selected_episode.clone(),
                                    pref,
                                    streams,
                                ));
                            }
                        } else if !streams.is_empty() && matches!(self.screen, Screen::Detail) {
                            // Quietly pre-warm the starter 1080p stream while user views the Detail page
                            // so clicking Play connects in < 1s with peers & header already cached.
                            let cand = if pref == PreferredQuality::Auto {
                                fastest_starter_source(&streams, bw)
                            } else {
                                best_source_for_quality(&streams, pref)
                            };
                            if let Some(src) = cand
                                && d.prewarmed_hash.as_deref() != Some(src.info_hash.as_str()) {
                                    old_prewarm = d.prewarmed_hash.replace(src.info_hash.clone());
                                    prewarm_source = Some(src);
                                }
                        }
                    }
                    if let Some(old_h) = old_prewarm {
                        self.stop_torrent_bg(old_h);
                    }
                    if let Some(src) = prewarm_source {
                        let resume_frac = self.detail.as_ref().and_then(|d| {
                            let season = d.selected_episode.as_ref().map(|e| e.season_number);
                            let ep_num = d.selected_episode.as_ref().map(|e| e.episode_number);
                            let pos = self.store.resume_position(&d.stub.media_type, d.stub.id, season, ep_num)?;
                            let dur_secs = d
                                .detail
                                .as_ref()
                                .and_then(|dt| dt.runtime)
                                .map(|m| (m as f64) * 60.0)
                                .filter(|&s| s > 60.0)
                                .unwrap_or(5400.0);
                            Some((pos / dur_secs).clamp(0.0, 0.96))
                        });
                        if let Some(engine) = self.engine.clone() {
                            let hash = src.info_hash;
                            let file_idx = src.file_idx;
                            let trackers = src.trackers;
                            self.runtime.spawn(async move {
                                if let Ok(info) = engine.start_stream(&hash, file_idx, &trackers).await {
                                    let offset = resume_frac
                                        .map(|f| (f * info.file_size as f64) as u64)
                                        .unwrap_or(0);
                                    engine
                                        .warm_stream(&info.info_hash, Some(info.file_idx), offset, 4 * 1024 * 1024)
                                        .await;
                                }
                            });
                        }
                    }
                    if let Some((item, ep, q, all)) = autoplay_payload {
                        if q == PreferredQuality::Auto {
                            self.start_auto_playback(item, ep, all, None, ctx);
                        } else if let Some(best) = best_source_for_quality(&all, q) {
                            self.start_playback(item, ep, best, q, all, None, ctx);
                        }
                    }
                }
                EngineEvent::StreamStarted(info) => {
                    if let Some(p) = self.player.as_mut()
                        && p.active_source.info_hash == info.info_hash {
                            let url = info.stream_url.clone();
                            p.stream_info = Some(info);
                            if p.mpv_loaded_url.as_deref() != Some(&url) {
                                if let Some(mpv) = &self.mpv {
                                    mpv.load_url_at(&url, p.pending_seek_secs);
                                }
                                p.mpv_loaded_url = Some(url);
                                if p.show_resume_flash {
                                    if let Some(secs) = p.pending_seek_secs {
                                        let label = format!("Resuming {}", format_time(secs));
                                        p.center_flash = Some((
                                            Icon::Play,
                                            Some(label.clone()),
                                            Instant::now(),
                                        ));
                                        p.notice = Some((label, Instant::now()));
                                    }
                                    p.show_resume_flash = false;
                                }
                            }
                        }
                }
                EngineEvent::StreamStats(info) => {
                    if let Some(p) = self.player.as_mut()
                        && p.active_source.info_hash == info.info_hash {
                            p.stream_info = Some(info);
                        }
                }
                EngineEvent::PreloadReady(info) => {
                    info!(
                        info_hash = %info.info_hash,
                        file = %info.file_name,
                        "Background 4K preload ready"
                    );
                    let mut warm_req: Option<(String, usize, u64)> = None;
                    if let Some(p) = self.player.as_mut()
                        && p.auto_upgrade_target
                            .as_ref()
                            .map(|t| t.info_hash == info.info_hash)
                            .unwrap_or(false)
                        {
                            let est_offset = if p.snapshot.duration > 10.0
                                && info.file_size > 4 * 1024 * 1024
                            {
                                let target_secs = (p.snapshot.time_pos + 30.0)
                                    .min(p.snapshot.duration * 0.96);
                                ((target_secs / p.snapshot.duration) * info.file_size as f64) as u64
                            } else {
                                0
                            };
                            warm_req = Some((info.info_hash.clone(), info.file_idx, est_offset));
                            p.preload_ready_at = Some(Instant::now());
                            p.preload_info = Some(info);
                        }
                    if let Some((hash, file_idx, est_offset)) = warm_req
                        && let Some(engine) = self.engine.clone() {
                            self.runtime.spawn(async move {
                                engine
                                    .warm_stream(&hash, Some(file_idx), est_offset, 24 * 1024 * 1024)
                                    .await;
                            });
                        }
                }
                EngineEvent::PreloadStats(info) => {
                    if let Some(p) = self.player.as_mut()
                        && p.auto_upgrade_target
                            .as_ref()
                            .map(|t| t.info_hash == info.info_hash)
                            .unwrap_or(false)
                        {
                            p.preload_info = Some(info);
                        }
                }
                EngineEvent::StreamError(err) => {
                    if let Some(p) = self.player.as_mut() {
                        p.stream_error = Some(err);
                    }
                }
                EngineEvent::BandwidthMeasured(mbps) => {
                    self.bandwidth_mbps = mbps;
                    self.bandwidth_checking = false;
                }
                EngineEvent::SubtitlesLoaded(subs) => {
                    let mut auto_select_ext = None;
                    if let Some(p) = self.player.as_mut() {
                        p.external_subs = subs;
                        if p.needs_sub_apply && p.downloading_sub_lang.is_none()
                            && let Some(want_code) = p.preferred_sub_lang.as_deref() {
                                // Only auto-download external if playback didn't already match a clean embedded track
                                let has_clean_emb = crate::mpv_gl::dedup_sub_tracks(&p.snapshot.sub_tracks)
                                    .iter()
                                    .any(|o| o.canonical_code == want_code && o.best_score >= 400);
                                if !has_clean_emb
                                    && let Some(ext) =
                                        p.external_subs.iter().find(|s| s.lang_code == want_code)
                                    {
                                        auto_select_ext = Some(ext.clone());
                                    }
                            }
                    }
                    if let Some(ext) = auto_select_ext {
                        self.select_external_subtitle(ext, ctx);
                    }
                }
                EngineEvent::ExternalSubReady(lang_code, path) => {
                    if let Some(p) = self.player.as_mut() {
                        p.active_ext_sub_path = Some((lang_code.clone(), path.clone()));
                        p.preferred_sub_lang = Some(lang_code);
                        p.downloading_sub_lang = None;
                        p.needs_sub_apply = false;
                        if let Some(mpv) = &self.mpv {
                            mpv.add_external_sub(&path.to_string_lossy());
                        }
                    }
                }
                EngineEvent::TrailerResolved(media_id, urls) => {
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == media_id {
                            d.trailer_resolving = false;
                            d.trailer_failed = urls.is_none();
                            d.trailer_urls = urls;
                        }
                }
                EngineEvent::HoverTrailerResolved { key, urls } => {
                    self.hover_trailer_cache.insert(
                        key.clone(),
                        (urls.as_ref().map(|(v, _)| v.clone()), Instant::now()),
                    );
                    let still_active = matches!(self.screen, Screen::Home)
                        && self.player.is_none()
                        && !self.command_palette.open
                        && !self.settings_open
                        && self.hover_trailer_active_key.as_ref() == Some(&key)
                        && self
                            .hover_preview
                            .active_item
                            .as_ref()
                            .is_some_and(|i| i.media_type == key.0 && i.id == key.1);
                    if still_active {
                        if let Some((video_url, _)) = urls {
                            if let Some(mpv) = self.mpv.as_mut() {
                                info!(
                                    media_type = %key.0,
                                    id = key.1,
                                    "Loading hover preview trailer into pooled mpv"
                                );
                                mpv.reset_letterbox_scan();
                                mpv.load_trailer(&video_url, None, true);
                                self.hover_trailer_loaded = true;
                                ctx.request_repaint();
                            } else {
                                warn!(
                                    media_type = %key.0,
                                    id = key.1,
                                    "Pooled mpv player unavailable for hover preview trailer"
                                );
                            }
                        } else {
                            warn!(
                                media_type = %key.0,
                                id = key.1,
                                "Hover preview trailer resolved to no playable URL"
                            );
                        }
                    } else {
                        info!(
                            media_type = %key.0,
                            id = key.1,
                            resolved = urls.is_some(),
                            "Hover preview trailer resolved after hover ended; cached for reuse"
                        );
                    }
                }
                EngineEvent::BrowsePageLoaded {
                    media_type,
                    genre_id,
                    page,
                    items,
                } => {
                    if self.genre_browse.media_type == media_type
                        && self.genre_browse.selected_genre == genre_id
                    {
                        self.genre_browse.loading = false;
                        self.genre_browse.error = None;
                        self.genre_browse.page = page;
                        if items.is_empty() {
                            self.genre_browse.has_more = false;
                        } else if page <= 1 {
                            self.genre_browse.items = items;
                        } else {
                            let mut seen: HashSet<(String, u64)> = self
                                .genre_browse
                                .items
                                .iter()
                                .map(|i| (i.media_type.clone(), i.id))
                                .collect();
                            let mut added = 0usize;
                            for item in items {
                                if seen.insert((item.media_type.clone(), item.id)) {
                                    self.genre_browse.items.push(item);
                                    added += 1;
                                }
                            }
                            if added == 0 {
                                self.genre_browse.has_more = false;
                            }
                        }
                    }
                }
                EngineEvent::BrowseError { message } => {
                    self.genre_browse.loading = false;
                    self.genre_browse.error = Some(message);
                }
                EngineEvent::PaletteSearchLoaded { query, items } => {
                    if query == self.command_palette.query.trim() {
                        self.command_palette.remote_results =
                            velvet_core::profiles::filter_items_by_maturity(
                                items,
                                self.store.active_maturity(),
                            );
                        self.command_palette.remote_loading = false;
                    }
                }
                EngineEvent::CacheUsageComputed(usage) => {
                    self.cache_usage = Some(usage);
                }
                EngineEvent::CacheFolderPicked(picked) => {
                    self.cache_busy = false;
                    if let Some(path) = picked {
                        self.apply_cache_root(path, ctx);
                    }
                }
                EngineEvent::CacheDirApplied {
                    new_root,
                    moved,
                    message,
                    is_error,
                    usage,
                } => {
                    self.cache_busy = false;
                    self.cache_usage = Some(usage);
                    self.cache_status = Some((message, is_error));
                    if !new_root.as_os_str().is_empty() {
                        if !moved && self.player.is_some() {
                            self.pending_cache_root = Some(new_root);
                        } else if moved {
                            let default_root = crate::storage::default_cache_root();
                            self.store.settings.cache_dir = if new_root == default_root {
                                None
                            } else {
                                Some(new_root.to_string_lossy().into_owned())
                            };
                            self.store.save_settings();
                            let img_cap = velvet_core::cache::images_cache_cap_bytes(
                                self.store.settings.effective_cache_max_bytes(),
                            );
                            self.images.set_cache_config(new_root.join("images"), img_cap);
                        }
                    }
                }
                EngineEvent::CacheCleared { freed_bytes, usage } => {
                    self.cache_busy = false;
                    self.cache_usage = Some(usage);
                    self.cache_status = Some((
                        format!(
                            "Cleared {} of cached data.",
                            velvet_core::cache::format_bytes(freed_bytes)
                        ),
                        false,
                    ));
                }
                EngineEvent::OnboardingCatalogLoaded { profile_id, items } => {
                    if let Some(state) = self.onboarding.as_mut()
                        && state.profile_id == profile_id
                    {
                        state.catalog = items;
                        state.loading = false;
                    }
                }
                EngineEvent::PersonalizedHomeLoaded { profile_id, feed } => {
                    if self.store.active_profile_id == Some(profile_id) {
                        self.personalized_feed = Some(feed);
                    }
                }
            }
        }
    }

    fn poll_search_debounce(&mut self, ctx: &egui::Context) {
        if let Some(edited_at) = self.last_search_edit {
            let trimmed = self.search_query.trim().to_owned();
            if trimmed.is_empty() {
                self.raw_search_results.clear();
                self.search_results.clear();
                self.searching = false;
                self.last_search_edit = None;
                self.last_sent_search.clear();
            } else {
                // Instant (< 5 ms) local fuzzy matches while waiting for TMDB remote results
                let local_matches = self.local_search_matches(&trimmed, 40);
                if trimmed != self.last_sent_search {
                    self.search_results = local_matches;
                }
                if edited_at.elapsed().as_millis() >= 280 && trimmed != self.last_sent_search {
                    self.last_search_edit = None;
                    self.last_sent_search = trimmed.clone();
                    self.searching = true;
                    if let Some(engine) = self.engine.clone() {
                        let tx = self.tx.clone();
                        let ctx = ctx.clone();
                        self.runtime.spawn(async move {
                            if let Ok(items) = engine.search_media(&trimmed, 1).await {
                                let _ = tx.send(EngineEvent::SearchLoaded(trimmed, items));
                                ctx.request_repaint();
                            }
                        });
                    }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(60));
                }
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.modifiers.ctrl && i.modifiers.shift && i.key_pressed(egui::Key::P)) {
            self.perf_hud.toggle();
            ctx.request_repaint();
            return;
        }

        if self.command_palette.open {
            return;
        }

        let text_focused = ctx.wants_keyboard_input();

        if self.profile_ui.pin_modal.is_some() || self.profile_ui.editor_modal.is_some() {
            return;
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.settings_open {
                self.settings_open = false;
                return;
            }
            match self.screen {
                Screen::ProfilePicker | Screen::Onboarding => {}
                Screen::Player => {
                    if let Some(p) = self.player.as_mut() {
                        if p.drawer != PlayerDrawer::None {
                            p.drawer = PlayerDrawer::None;
                        } else {
                            self.close_player(ctx);
                        }
                    }
                }
                Screen::Detail => {
                    self.stop_detail_trailer();
                    self.screen = Screen::Home;
                }
                Screen::Browse => {
                    self.screen = Screen::Home;
                }
                Screen::Home => {
                    if !self.search_query.is_empty() {
                        self.search_query.clear();
                        self.raw_search_results.clear();
                        self.search_results.clear();
                    }
                }
            }
            return;
        }

        if text_focused || self.settings_open {
            return;
        }

        match self.screen {
            Screen::ProfilePicker | Screen::Onboarding => {}
            Screen::Home => {
                if ctx.input(|i| i.key_pressed(egui::Key::Slash)) {
                    self.focus_search = true;
                }
            }
            Screen::Player => {
                let mut wake_osd = false;
                if ctx.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::K)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.toggle_pause();
                    }
                    if let Some(p) = self.player.as_mut() {
                        let next_paused = !p.snapshot.paused;
                        p.snapshot.paused = next_paused;
                        p.center_flash = Some((
                            if next_paused { Icon::Pause } else { Icon::Play },
                            None,
                            Instant::now(),
                        ));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::J)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.seek_relative(-10.0);
                    }
                    if let Some(p) = self.player.as_mut() {
                        p.center_flash = Some((
                            Icon::Rewind10,
                            Some("-10s".to_owned()),
                            Instant::now(),
                        ));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::L)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.seek_relative(10.0);
                    }
                    if let Some(p) = self.player.as_mut() {
                        p.center_flash = Some((
                            Icon::Forward10,
                            Some("+10s".to_owned()),
                            Instant::now(),
                        ));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::M)) {
                    if let Some(mpv) = &self.mpv {
                        mpv.toggle_mute();
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::ArrowDown)) {
                    let delta = if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) { 10.0 } else { -10.0 };
                    if let Some(p) = self.player.as_mut() {
                        let next_vol = ((p.snapshot.volume + delta) / 5.0).round() * 5.0;
                        let clamped = next_vol.clamp(0.0, 200.0);
                        p.snapshot.volume = clamped;
                        if clamped > 0.5 {
                            p.snapshot.muted = false;
                        }
                        if let Some(mpv) = &self.mpv {
                            mpv.set_volume(clamped);
                        }
                        p.notice = Some((format!("Volume: {:.0}%", clamped), Instant::now()));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::F11)) {
                    if let Some(p) = self.player.as_mut() {
                        p.is_fullscreen = !p.is_fullscreen;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(p.is_fullscreen));
                    }
                    wake_osd = true;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Z) || i.key_pressed(egui::Key::X)) {
                    let delta = if ctx.input(|i| i.key_pressed(egui::Key::Z)) { -0.5 } else { 0.5 };
                    if let Some(p) = self.player.as_mut()
                        && p.preferred_sub_lang.is_some() {
                            p.sub_delay_secs = ((p.sub_delay_secs + delta) * 10.0).round() / 10.0;
                            if let Some(mpv) = &self.mpv {
                                mpv.set_sub_delay(p.sub_delay_secs);
                            }
                            p.notice = Some((
                                format!("Subtitle Sync: {:+.1}s", p.sub_delay_secs),
                                Instant::now(),
                            ));
                        }
                }
                if wake_osd
                    && let Some(p) = self.player.as_mut() {
                        p.last_mouse_move = Instant::now();
                    }
            }
            Screen::Detail | Screen::Browse => {}
        }
    }
}

impl eframe::App for VelvetApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let frame_start = Instant::now();
        let focused = ctx.input(|i| i.focused);
        if focused && !self.last_focused {
            self.sync_reduced_motion(ctx, true);
        }
        self.last_focused = focused;

        if let Some(mpv) = self.mpv.as_mut() {
            mpv.ensure_registered(frame);
        }

        self.images.poll(ctx);
        self.poll_events(ctx);
        self.poll_search_debounce(ctx);

        // Global Ctrl+K / Cmd+K command palette toggle (0 ms delay)
        let allow_palette_shortcut = !matches!(self.screen, Screen::Player)
            && self.profile_ui.pin_modal.is_none()
            && self.profile_ui.editor_modal.is_none();
        if allow_palette_shortcut
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K))
        {
            if self.command_palette.open {
                self.command_palette.close();
            } else {
                self.hover_preview.clear();
                self.stop_hover_preview_trailer();
                self.command_palette.open();
            }
            ctx.request_repaint();
        }

        self.handle_shortcuts(ctx);

        if !self.cold_start_recorded && !self.loading_home && matches!(self.screen, Screen::Home) {
            self.cold_start_recorded = true;
            crate::telemetry::record_metric(&crate::telemetry::MetricEvent::ColdStart {
                ts_ms: crate::telemetry::now_unix_ms(),
                duration_ms: self.startup_at.elapsed().as_millis() as u64,
            });
        }

        // Auto-suspend pooled hover preview whenever Home hover is no longer active
        if (self.hover_trailer_loaded || self.hover_trailer_active_key.is_some())
            && (!matches!(self.screen, Screen::Home)
                || self.player.is_some()
                || self.command_palette.open
                || self.settings_open
                || self.hover_preview.active_item.is_none())
        {
            self.stop_hover_preview_trailer();
        }

        // Render embedded libmpv video frame directly into OpenGL FBO for Player, Detail hero, or Home hover preview
        if matches!(self.screen, Screen::Player) {
            let screen_rect = ctx.screen_rect();
            let ppp = ctx.pixels_per_point();
            let px_w = (screen_rect.width() * ppp).round() as i32;
            let px_h = (screen_rect.height() * ppp).round() as i32;
            if let Some(mpv) = self.mpv.as_mut() {
                mpv.render_if_needed(px_w, px_h);
            }
        } else if matches!(self.screen, Screen::Detail)
            && self.detail.as_ref().map(|d| d.trailer_loaded).unwrap_or(false)
        {
            let screen_rect = ctx.screen_rect();
            let ppp = ctx.pixels_per_point();
            let (media_w, hero_h) =
                ui::detail::detail_hero_media_size(screen_rect.width(), screen_rect.height());
            let px_w = (media_w * ppp).round() as i32;
            let px_h = (hero_h * ppp).round() as i32;
            let ready = self.detail.as_ref().map(|d| d.trailer_ready_frames).unwrap_or(false);
            if let Some(mpv) = self.mpv.as_mut() {
                mpv.render_if_needed(px_w, px_h);
                if ready {
                    mpv.scan_trailer_letterbox();
                }
            }
        } else if matches!(self.screen, Screen::Home)
            && self.hover_trailer_loaded
            && self.player.is_none()
        {
            let ppp = ctx.pixels_per_point();
            let px_w = ((280.0 * ppp).round() as i32).clamp(320, 1280);
            let px_h = ((158.0 * ppp).round() as i32).clamp(180, 720);
            if let Some(mpv) = self.mpv.as_mut() {
                mpv.render_if_needed(px_w, px_h);
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        // Implicit M3 signals while on Detail screen (dwell > 20s and trailer > 50%)
        if matches!(self.screen, Screen::Detail) {
            if !self.detail_dwell_recorded
                && let Some(entered_at) = self.detail_entered_at
                && entered_at.elapsed() >= Duration::from_secs(20)
                && let Some(item) = self.detail.as_ref().map(|d| d.stub.clone())
            {
                self.store.record_signal(
                    &item.media_type,
                    item.id,
                    SignalKind::DetailDwell,
                    Some(&item),
                );
                self.detail_dwell_recorded = true;
            }
            if !self.trailer_signal_recorded
                && self
                    .detail
                    .as_ref()
                    .is_some_and(|d| d.trailer_loaded && d.trailer_playing)
                && let Some(mpv) = &self.mpv
            {
                let snap = mpv.snapshot(false);
                if snap.duration > 0.0
                    && (snap.time_pos / snap.duration) >= 0.50
                    && let Some(item) = self.detail.as_ref().map(|d| d.stub.clone())
                {
                    self.store.record_signal(
                        &item.media_type,
                        item.id,
                        SignalKind::TrailerWatch,
                        Some(&item),
                    );
                    self.trailer_signal_recorded = true;
                }
            }
        }

        let mut picker_action = ui::profiles::ProfileAction::None;
        let mut onboarding_action = ui::onboarding::OnboardingAction::None;
        let mut browse_action = BrowseAction::None;
        let frame_dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(if matches!(self.screen, Screen::Player) {
                egui::Color32::BLACK
            } else {
                Palette::CANVAS
            }))
            .show(ctx, |ui| match self.screen {
                Screen::ProfilePicker => {
                    picker_action = ui::profiles::render_profile_picker(
                        &mut self.store,
                        &mut self.profile_ui,
                        ui,
                    );
                }
                Screen::Onboarding => {
                    if let Some(state) = self.onboarding.as_mut() {
                        onboarding_action =
                            ui::onboarding::render_onboarding(state, &mut self.images, ui);
                    } else {
                        self.screen = Screen::Home;
                    }
                }
                Screen::Home => ui::home::render_home(self, ui),
                Screen::Browse => {
                    browse_action = ui::browse::render_genre_browse(
                        &mut self.genre_browse,
                        &mut self.images,
                        &self.hidden_keys,
                        ui,
                        frame_dt,
                    );
                }
                Screen::Detail => ui::detail::render_detail(self, ui),
                Screen::Player => ui::player::render_player(self, ui),
            });
        match browse_action {
            BrowseAction::None => {}
            BrowseAction::Back => {
                self.screen = Screen::Home;
            }
            BrowseAction::OpenMedia(item, rect) => {
                self.open_detail_from_rect(item, false, Some(rect), ctx);
            }
            BrowseAction::FetchPage {
                media_type,
                genre_id,
                page,
            } => {
                self.fetch_browse_page(media_type, genre_id, page);
            }
            BrowseAction::Retry => {
                let mt = self.genre_browse.media_type;
                let gid = self.genre_browse.selected_genre;
                let page = if self.genre_browse.items.is_empty() {
                    1
                } else {
                    self.genre_browse.page + 1
                };
                self.fetch_browse_page(mt, gid, page);
            }
        }
        if picker_action != ui::profiles::ProfileAction::None {
            self.handle_profile_action(picker_action, ctx);
        }
        match onboarding_action {
            ui::onboarding::OnboardingAction::None => {}
            ui::onboarding::OnboardingAction::Completed(items) => {
                let profile_id = self
                    .onboarding
                    .as_ref()
                    .map(|s| s.profile_id)
                    .or(self.store.active_profile_id);
                for item in &items {
                    self.store.set_rating(item, Some(UserRating::Love));
                }
                if let Some(pid) = profile_id {
                    self.store.set_onboarding_completed(pid, true);
                }
                self.onboarding = None;
                self.screen = Screen::Home;
                self.trigger_personalization_refresh();
            }
            ui::onboarding::OnboardingAction::Skipped => {
                let profile_id = self
                    .onboarding
                    .as_ref()
                    .map(|s| s.profile_id)
                    .or(self.store.active_profile_id);
                if let Some(pid) = profile_id {
                    self.store.set_onboarding_completed(pid, true);
                }
                self.onboarding = None;
                self.screen = Screen::Home;
                self.trigger_personalization_refresh();
            }
        }

        ui::settings::render_settings_modal(self, ctx);
        let modal_act =
            ui::profiles::render_profile_modals(&mut self.store, &mut self.profile_ui, ctx);
        if modal_act != ui::profiles::ProfileAction::None {
            self.handle_profile_action(modal_act, ctx);
        }

        if self.command_palette.open {
            let trimmed_q = self.command_palette.query.trim().to_owned();
            if trimmed_q.len() < 2 {
                self.command_palette.remote_results.clear();
                self.command_palette.remote_loading = false;
                self.command_palette.last_query_sent.clear();
            } else if trimmed_q != self.command_palette.last_query_sent
                && let Some(typed_at) = self.command_palette.last_typed_at
            {
                if typed_at.elapsed() >= Duration::from_millis(220) {
                    self.command_palette.last_query_sent = trimmed_q.clone();
                    self.command_palette.remote_loading = true;
                    self.command_palette.last_typed_at = None;
                    if let Some(engine) = self.engine.clone() {
                        let tx = self.tx.clone();
                        let ctx_p = ctx.clone();
                        self.runtime.spawn(async move {
                            let items = engine.search_media(&trimmed_q, 1).await.unwrap_or_default();
                            let _ = tx.send(EngineEvent::PaletteSearchLoaded {
                                query: trimmed_q,
                                items,
                            });
                            ctx_p.request_repaint();
                        });
                    } else {
                        self.command_palette.remote_loading = false;
                    }
                } else {
                    ctx.request_repaint_after(Duration::from_millis(50));
                }
            }

            let local_hits = self.local_search_matches(&self.command_palette.query, 10);
            let merged_hits = velvet_core::search::merge_search_results(
                &local_hits,
                &self.command_palette.remote_results,
                &self.command_palette.query,
                10,
            );
            let recent_items: Vec<MediaItem> = self
                .store
                .history
                .iter()
                .map(|h| h.item.clone())
                .collect();
            let active_profile_name = self
                .store
                .active_profile()
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let palette_act = ui::palette::render_command_palette(
                ctx,
                &mut self.command_palette,
                &merged_hits,
                &recent_items,
                &active_profile_name,
            );
            if !matches!(palette_act, PaletteAction::None) {
                self.handle_palette_action(palette_act, ctx);
            }
        }

        ui::perf_hud::render_perf_hud(self, ctx);
        self.perf_hud
            .end_frame(frame_start.elapsed().as_secs_f32() * 1000.0);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(p) = self.player.as_ref() {
            let save_pos = p.snapshot.time_pos.max(p.last_valid_time_pos);
            let duration = p.snapshot.duration;
            if let Some(sig_item) = self.active_media_for_signals.take() {
                self.store
                    .record_playback_signal(&sig_item, save_pos, duration);
            }
            if save_pos > 1.0 {
                info!(
                    title = %p.item.title,
                    position_secs = format_args!("{:.1}", save_pos),
                    duration_secs = format_args!("{:.1}", duration),
                    "Saved watch progress on app exit"
                );
                self.store.record_watch(
                    p.item.clone(),
                    p.episode.as_ref().map(|e| e.season_number),
                    p.episode.as_ref().map(|e| e.episode_number),
                    save_pos,
                    duration,
                );
            }
        }
        if let Some(d) = self.detail.as_mut() {
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
            d.trailer_ui_fade = 0.0;
            d.trailer_video_alpha = 0.0;
        }
        self.hover_preview.clear();
        self.hover_trailer_active_key = None;
        self.hover_trailer_loaded = false;
        if let Some(mpv) = &self.mpv {
            mpv.stop();
        }
    }
}
fn find_yt_dlp_bin() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("yt-dlp.exe"));
        candidates.push(dir.join("yt-dlp"));
        for ancestor in dir.ancestors().take(5) {
            candidates.push(ancestor.join("dist").join("yt-dlp.exe"));
            candidates.push(ancestor.join("dist").join("yt-dlp"));
        }
    }
    candidates.push(PathBuf::from("dist/yt-dlp.exe"));
    candidates.push(PathBuf::from(r"D:\AI\velvet\dist\yt-dlp.exe"));
    candidates.push(PathBuf::from("yt-dlp.exe"));
    candidates.push(PathBuf::from("yt-dlp"));

    candidates
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("yt-dlp"))
}

fn run_yt_dlp_resolve(bin: &std::path::Path, target: &str) -> Option<(String, Option<String>)> {
    let mut cmd = std::process::Command::new(bin);
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "10",
        "-f",
        "best[height<=1080][ext=mp4]/bv*[height<=1080]+ba/best[height<=1080]/best",
        "-g",
        target,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    match cmd.output() {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let urls: Vec<String> = stdout
                .lines()
                .map(|l| l.trim())
                .filter(|l| l.starts_with("http://") || l.starts_with("https://"))
                .map(String::from)
                .collect();
            if let Some(video) = urls.first().cloned() {
                let audio = urls.get(1).cloned();
                info!(target = %target, has_audio = audio.is_some(), "Resolved YouTube trailer via yt-dlp");
                Some((video, audio))
            } else {
                warn!(target = %target, "yt-dlp returned no playable URLs for trailer");
                None
            }
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            warn!(target = %target, stderr = %stderr.trim(), "yt-dlp failed resolving trailer");
            None
        }
        Err(e) => {
            warn!(target = %target, bin = %bin.display(), error = %e, "Could not spawn yt-dlp for trailer");
            None
        }
    }
}

/// Resolves direct playable video (and optional separate audio) URLs for a movie or TV show trailer.
/// Tries TMDB's YouTube key first; if missing, private, deleted, or geo-blocked, falls back to a
/// live YouTube search (`ytsearch1:`) via the bundled `yt-dlp.exe`.
pub fn resolve_trailer_urls(
    tmdb_key: Option<&str>,
    title: &str,
    year: Option<&str>,
    media_type: &str,
) -> Option<(String, Option<String>)> {
    let bin = find_yt_dlp_bin();
    if let Some(key) = tmdb_key.map(str::trim).filter(|k| !k.is_empty()) {
        let url = format!("https://www.youtube.com/watch?v={key}");
        if let Some(res) = run_yt_dlp_resolve(&bin, &url) {
            return Some(res);
        }
    }

    let clean_title = title.trim();
    if clean_title.is_empty() {
        return None;
    }

    let kind_hint = if media_type == "tv" { "series " } else { "" };
    let primary_query = match year.map(str::trim).filter(|y| !y.is_empty()) {
        Some(y) => format!("ytsearch1:{clean_title} {y} {kind_hint}official trailer"),
        None => format!("ytsearch1:{clean_title} {kind_hint}official trailer"),
    };
    if let Some(res) = run_yt_dlp_resolve(&bin, &primary_query) {
        return Some(res);
    }

    let fallback_query = format!("ytsearch1:{clean_title} trailer");
    run_yt_dlp_resolve(&bin, &fallback_query)
}

fn run_yt_dlp_hover_resolve(
    bin: &std::path::Path,
    target: &str,
) -> Option<(String, Option<String>)> {
    let mut cmd = std::process::Command::new(bin);
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "10",
        "-f",
        "best[height<=720][protocol^=http]/bestvideo[height<=720]+bestaudio/best[height<=720]/best",
        "-g",
        target,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.output() {
        Ok(out) if out.status.success() => {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let urls: Vec<String> = stdout
                .lines()
                .map(|l| l.trim())
                .filter(|l| l.starts_with("http://") || l.starts_with("https://"))
                .map(String::from)
                .collect();
            if let Some(video) = urls.first().cloned() {
                let audio = urls.get(1).cloned();
                info!(
                    target = %target,
                    bin = %bin.display(),
                    has_audio = audio.is_some(),
                    "Resolved hover preview trailer via yt-dlp"
                );
                Some((video, audio))
            } else {
                warn!(
                    target = %target,
                    bin = %bin.display(),
                    "yt-dlp returned no playable URLs for hover preview"
                );
                None
            }
        }
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            warn!(
                target = %target,
                bin = %bin.display(),
                stderr = %stderr.trim(),
                "yt-dlp failed resolving hover preview trailer"
            );
            None
        }
        Err(e) => {
            warn!(
                target = %target,
                bin = %bin.display(),
                error = %e,
                "Could not spawn yt-dlp for hover preview trailer"
            );
            None
        }
    }
}

/// Resolves a muted `<= 720p` playable stream URL for the hover-expand preview card.
/// Prefers the official TMDB YouTube trailer/teaser key first, then falls back to `ytsearch1:`.
fn resolve_hover_preview_urls(
    tmdb_key: Option<&str>,
    title: &str,
    year: Option<&str>,
    media_type: &str,
) -> Option<(String, Option<String>)> {
    let bin = find_yt_dlp_bin();
    if let Some(key) = tmdb_key.map(str::trim).filter(|k| !k.is_empty()) {
        let url = format!("https://www.youtube.com/watch?v={key}");
        if let Some(res) = run_yt_dlp_hover_resolve(&bin, &url) {
            return Some(res);
        }
    }

    let clean_title = title.trim();
    if clean_title.is_empty() {
        return None;
    }
    let kind_hint = if media_type == "tv" { "series " } else { "" };
    let primary_query = match year.map(str::trim).filter(|y| !y.is_empty()) {
        Some(y) => format!("ytsearch1:{clean_title} {y} {kind_hint}official trailer"),
        None => format!("ytsearch1:{clean_title} {kind_hint}official trailer"),
    };
    if let Some(res) = run_yt_dlp_hover_resolve(&bin, &primary_query) {
        return Some(res);
    }

    let fallback_query = format!("ytsearch1:{clean_title} trailer");
    run_yt_dlp_hover_resolve(&bin, &fallback_query)
}