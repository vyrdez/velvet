use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use eframe::egui;
use tracing::{info, warn};
use velvet_core::{BackendProbeResult, VelvetEngine};
use velvet_core::debrid::DebridResolvedStream;
use velvet_core::intro::{
    MediaSegment, SegmentKind, TheIntroDbQuery, detect_segments_from_chapters,
    fallback_skip_target_secs, merge_layered_segments,
};
use velvet_core::models::{
    ActiveStreamInfo, AnimeKind, AnimeSeason, CatalogRow, EpisodeItem,
    ExternalSubtitle, HomeFeed, HomeRow, MediaDetail, MediaItem, PersonalizedHomeFeed, RowSource,
    SignalKind, StreamSource, UserRating,
};
use velvet_core::downloads::{
    DownloadEvent, DownloadKind, DownloadManager, DownloadRecord, DownloadRequest, DownloadStatus,
    normalize_media_type as normalize_download_media_type,
};
use velvet_core::subtitles::{SubtitleCue, parse_subtitle_cues};

use crate::icons::Icon;
use crate::images::ImageCache;
use crate::ladder::{QualityLadderState, QualityTier, is_slow_bandwidth};
use crate::motion::{SharedElementMorph, Spring, os_prefers_reduced_motion, set_reduced_motion};
use crate::mpv_gl::{EmbeddedMpvPlayer, PlaybackSnapshot, dedup_sub_tracks};
use crate::storage::{LocalStore, PreferredQuality, ReduceMotionMode, UserSettingsPathExt};
use crate::theme::{format_time, install_fonts_and_style};
use crate::ui;
use crate::ui::browse::{BrowseAction, BrowseMediaType, BrowseRegionTab, GenreBrowseState};
use crate::ui::mini_player::{MiniPlayerAction, MiniPlayerState};
use crate::ui::palette::{CommandPaletteState, PaletteAction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTab {
    Home,
    Movies,
    Tv,
    Anime,
    MyList,
    Downloads,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownloadsView {
    #[default]
    Library,
    Queue,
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
    Speed,
    Stats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)]
pub enum ServerSourceFilter {
    #[default]
    All,
    Cdn,
    Debrid,
    P2p,
}

impl ServerSourceFilter {
    #[allow(dead_code)]
    pub fn matches(self, src: &StreamSource) -> bool {
        match self {
            Self::All => true,
            Self::Cdn => src.is_http_cdn,
            Self::Debrid => src.is_debrid_cached && !src.is_http_cdn,
            Self::P2p => !src.is_http_cdn && !src.is_debrid_cached,
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Cdn => "CDN",
            Self::Debrid => "Debrid",
            Self::P2p => "P2P",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    ProfilePicker,
    Onboarding,
    Home,
    Browse,
    Detail,
    Player,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HttpBackendStatus {
    #[allow(dead_code)]
    Untested,
    Testing,
    Ready {
        latency_ms: u64,
        detected_name: Option<String>,
        detected_kind: Option<String>,
    },
    Offline {
        error: String,
    },
}

pub enum EngineEvent {
    EngineReady(Arc<VelvetEngine>),
    EngineError(String),
    HomeCoreLoaded(HomeFeed),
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
    DebridStreamReady {
        info_hash: String,
        resolved: DebridResolvedStream,
    },
    DebridPreloadReady {
        target: StreamSource,
        resolved: DebridResolvedStream,
    },
    HttpCdnPreloadReady {
        target: StreamSource,
    },
    HttpCdnPreloadFailed {
        target_tier: crate::ladder::QualityTier,
        failed_keys: Vec<String>,
    },
    StreamStats(ActiveStreamInfo),
    PreloadReady(ActiveStreamInfo),
    PreloadStats(ActiveStreamInfo),
    DetailPreloadReady {
        media_id: u64,
        media_type: String,
        season: Option<u32>,
        episode: Option<u32>,
        info_hash: String,
        active_stream: ActiveStreamInfo,
    },
    DetailPreloadDebridReady {
        media_id: u64,
        media_type: String,
        season: Option<u32>,
        episode: Option<u32>,
        info_hash: String,
        resolved: DebridResolvedStream,
    },
    DetailPreloadFailed {
        media_id: u64,
        info_hash: String,
    },
    HomePrewarmed {
        key: (String, u64),
        info_hash: String,
    },
    IntroSegmentsLoaded {
        tmdb_id: u64,
        season: u32,
        episode: u32,
        segments: Vec<MediaSegment>,
    },
    NextEpisodeLoaded {
        tmdb_id: u64,
        season: u32,
        episode: u32,
        next_episode: Option<EpisodeItem>,
    },
    NextEpPrewarmed {
        tmdb_id: u64,
        season: u32,
        episode: u32,
        info_hash: String,
        streams: Vec<StreamSource>,
    },
    NextEpStreamsReady {
        item: MediaItem,
        episode: EpisodeItem,
        streams: Vec<StreamSource>,
    },
    StreamError(String),
    BandwidthMeasured(Option<f32>),
    SubtitlesLoaded(Vec<ExternalSubtitle>),
    ExternalSubReady(String, String, PathBuf, Vec<SubtitleCue>),
    ExternalSubFailed(String),
    CountryResolved {
        code: Option<String>,
        local_series: Vec<MediaItem>,
    },
    UpdateCheckFinished(Result<velvet_core::updater::UpdateCheckOutcome, String>),
    UpdateDownloadProgress(velvet_core::updater::UpdateDownloadProgress),
    UpdateDownloadFinished(Result<velvet_core::updater::StagedUpdate, String>),
    TrailerResolved(u64, Option<(String, Option<String>)>),
    HoverTrailerResolved {
        key: (String, u64),
        urls: Option<(String, Option<String>)>,
    },
    BrowsePageLoaded {
        media_type: BrowseMediaType,
        genre_id: Option<u64>,
        region: Option<BrowseRegionTab>,
        page: u32,
        sort_by: &'static str,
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
    #[cfg_attr(target_os = "android", allow(dead_code))]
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
    OnboardingDiscoverLoaded {
        profile_id: i64,
        media_type: BrowseMediaType,
        genre_id: Option<u64>,
        region: Option<ui::browse::BrowseRegionTab>,
        sort_by: &'static str,
        page: u32,
        items: Vec<MediaItem>,
    },
    OnboardingDiscoverError {
        profile_id: i64,
    },
    PersonalizedHomeLoaded {
        profile_id: i64,
        feed: PersonalizedHomeFeed,
    },
    #[cfg_attr(target_os = "android", allow(dead_code))]
    ExternalAudioPicked(Option<PathBuf>),
    #[cfg_attr(target_os = "android", allow(dead_code))]
    CustomShaderPicked(Option<PathBuf>),
    DebridTestResult {
        ok: bool,
        message: String,
    },
    HttpBackendProbed {
        backend_id: String,
        result: BackendProbeResult,
    },
    BackupStatus {
        message: String,
        is_error: bool,
    },
    BackupImportLoaded(Result<String, String>),
    AnimeRowsLoaded {
        seq: u64,
        key: AnimeCacheKey,
        is_prefetch: bool,
        rows: Vec<CatalogRow>,
    },
    AnimeGridPageLoaded {
        seq: u64,
        key: AnimeCacheKey,
        is_prefetch: bool,
        page: u32,
        items: Vec<MediaItem>,
    },
    AnimeLoadFailed {
        seq: u64,
        key: AnimeCacheKey,
        is_prefetch: bool,
    },
    RowPageLoaded {
        row_id: String,
        next_page: u32,
        items: Vec<MediaItem>,
    },
    RowPageFailed {
        row_id: String,
    },
    Download(DownloadEvent),
    DownloadsSynced(Vec<DownloadRecord>),
    #[cfg_attr(target_os = "android", allow(dead_code))]
    DownloadFolderPicked(Option<PathBuf>),
    DownloadNotice {
        message: String,
        is_error: bool,
    },
    DownloadModalSourcesLoaded {
        tmdb_id: u64,
        season: Option<u32>,
        episode: Option<u32>,
        streams: Vec<StreamSource>,
    },
    #[allow(dead_code)]
    DownloadModalChecklistLoaded {
        tmdb_id: u64,
        episodes: Vec<ui::downloads::DownloadChecklistEpisode>,
    },
}

pub type AnimeCacheKey = (AnimeKind, Option<u16>, AnimeSeason);
type ModalStreamCacheKey = (String, u64, Option<u32>, Option<u32>);
type ModalStreamCacheValue = (Instant, Vec<StreamSource>);

#[derive(Debug, Clone)]
pub struct AnimeCacheEntry {
    pub rows: Vec<CatalogRow>,
    pub grid_items: Vec<MediaItem>,
    pub next_page: u32,
    pub grid_exhausted: bool,
}

impl Default for AnimeCacheEntry {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            grid_items: Vec::new(),
            next_page: 1,
            grid_exhausted: false,
        }
    }
}

impl AnimeCacheEntry {
    pub fn has_content(&self, fetch_grid: bool) -> bool {
        if fetch_grid {
            !self.rows.is_empty() || !self.grid_items.is_empty()
        } else {
            !self.rows.is_empty()
        }
    }
}

#[derive(Debug, Clone)]
pub struct DetailPreloadState {
    pub media_id: u64,
    pub media_type: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub stream_infohash_or_url: String,
    pub resume_secs: f64,
    pub active_stream: Option<ActiveStreamInfo>,
    pub resolved_direct_url: Option<String>,
    pub resolved_debrid_provider: Option<velvet_core::models::DebridProvider>,
    pub http_headers: Vec<(String, String)>,
    pub in_flight: bool,
}

pub struct DetailState {
    pub stub: MediaItem,
    pub detail: Option<MediaDetail>,
    pub loading: bool,
    pub selected_season: u32,
    pub resume_target_ep: Option<(u32, u32)>,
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
    pub force_show_sources: bool,
    pub scroll_to_sources: bool,
    pub failed_preload_keys: HashSet<String>,
}

pub struct DetailBackEntry {
    pub detail: DetailState,
    pub scroll_y: f32,
}

pub struct PlayerState {
    pub item: MediaItem,
    pub original_language: Option<String>,
    pub episode: Option<EpisodeItem>,
    pub active_source: StreamSource,
    pub selected_quality: PreferredQuality,
    pub available_sources: Vec<StreamSource>,
    pub resolving_streams: bool,
    pub resolving_resume_pos: Option<f64>,
    pub stream_info: Option<ActiveStreamInfo>,
    pub stream_error: Option<String>,
    pub mpv_loaded_url: Option<String>,
    pub pending_seek_secs: Option<f64>,
    pub resume_verify_secs: Option<f64>,
    pub resume_verify_not_before: Option<Instant>,
    pub show_resume_flash: bool,
    pub auto_upgrade_target: Option<StreamSource>,
    pub preload_info: Option<ActiveStreamInfo>,
    pub preload_started: bool,
    pub preload_ready_at: Option<Instant>,
    pub first_frame_at: Option<Instant>,
    pub mpv_idle_detected_at: Option<Instant>,
    pub mpv_idle_retry_count: u8,
    pub preferred_sub_lang: Option<String>,
    pub external_subs: Vec<ExternalSubtitle>,
    pub active_ext_sub_path: Option<(String, String, PathBuf)>,
    pub downloading_sub_lang: Option<String>,
    pub searching_community_subs: bool,
    pub sub_apply_attempts: u8,
    pub needs_sub_apply: bool,
    pub needs_audio_apply: bool,
    pub sub_delay_secs: f64,
    pub audio_delay_secs: f64,
    pub last_toggled_sub_lang: Option<String>,
    pub native_sub_cues: Vec<SubtitleCue>,
    pub native_sub_active: bool,
    pub sub_tried_ext_ids: HashSet<String>,
    pub sub_tried_emb_ids: HashSet<i64>,
    pub sub_smart_applied_at_pos: Option<f64>,
    pub sub_smart_seen_cue: bool,
    pub sub_smart_auto_switches: u8,
    pub sub_smart_last_mpv_check: Instant,
    #[allow(dead_code)]
    pub server_chooser_open: bool,
    #[allow(dead_code)]
    pub server_chooser_filter: ServerSourceFilter,
    pub ladder: QualityLadderState,
    pub stall_started_at: Option<Instant>,
    pub intro_segments: Vec<MediaSegment>,
    pub theintrodb_segments: Vec<MediaSegment>,
    pub fingerprint_intro_window: Option<(u64, u64)>,
    pub merged_chapters_count: usize,
    pub next_episode: Option<EpisodeItem>,
    pub next_ep_countdown: Option<f32>,
    pub next_ep_cancelled: bool,
    pub post_credits_rating_shown: bool,
    pub next_ep_prewarmed_hash: Option<String>,
    pub next_ep_prewarm_started: bool,
    pub next_ep_streams: Vec<StreamSource>,
    pub show_shortcuts: bool,
    pub applied_cache_bytes: Option<u64>,
    pub ttff_health_recorded: bool,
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
    pub tracks_advanced_open: bool,
    pub sub_variants_open: bool,
    pub quality_btn_rect: Option<egui::Rect>,
    pub tracks_btn_rect: Option<egui::Rect>,
    pub speed_btn_rect: Option<egui::Rect>,
    pub stats_btn_rect: Option<egui::Rect>,
    pub center_flash: Option<(Icon, Option<String>, Instant)>,
    pub is_fullscreen: bool,
    pub last_history_save: Instant,
    pub opened_at: Instant,
    pub ttff_ms: Option<u64>,
    pub rebuffer_started_at: Option<Instant>,
    pub auto_skipped_segments: HashSet<(u8, u64)>,
    pub skip_pill_shown_at: Option<(u64, Instant)>,
    pub watched_cache_cleaned: bool,
    pub is_offline: bool,
    pub offline_download_id: Option<String>,
    pub offline_watched_done: bool,
    pub tried_stream_keys: HashSet<String>,
    pub failover_stall_started_at: Option<Instant>,
    pub auto_failover_count: u8,
    pub last_stream_started_at: Instant,
}

#[allow(dead_code)]
pub fn quality_rank(q: &str) -> u8 {
    match q {
        "4K" => 4,
        "1440p" => 3,
        "1080p" => 2,
        "720p" => 1,
        _ => 0,
    }
}

fn stream_source_key(s: &StreamSource) -> String {
    if !s.info_hash.trim().is_empty() {
        s.info_hash.trim().to_ascii_lowercase()
    } else if let Some(u) = s
        .direct_url
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
    {
        u.to_owned()
    } else {
        s.id.clone()
    }
}

fn is_stream_tried(s: &StreamSource, tried: &HashSet<String>) -> bool {
    let canonical = stream_source_key(s);
    if tried.contains(&canonical) {
        return true;
    }
    if !s.info_hash.is_empty() && tried.contains(&s.info_hash) {
        return true;
    }
    if let Some(url) = s.direct_url.as_deref()
        && tried.contains(url)
    {
        return true;
    }
    false
}

fn same_http_backend(a: &StreamSource, b: &StreamSource) -> bool {
    if !a.is_http_cdn || !b.is_http_cdn {
        return false;
    }
    match (a.http_backend_priority, b.http_backend_priority) {
        (Some(pa), Some(pb)) => pa == pb,
        _ => match (a.http_backend_name.as_deref(), b.http_backend_name.as_deref()) {
            (Some(na), Some(nb)) if !na.is_empty() && !nb.is_empty() => {
                na.eq_ignore_ascii_case(nb)
            }
            _ => false,
        },
    }
}

/// Walks the unified priority ladder (`#1 → #2 → #3 → Debrid → Torrentio P2P`) when an
/// HTTP/CDN stream fails or stalls. Keeps within verified `>= 720p` HTTP/CDN tiers first
/// (preferring same-tier alternate hosts before stepping down `4K -> 1440p -> 1080p -> 720p`),
/// then falls back to Debrid / P2P, and uses `< 720p` SD only as last resort.
pub fn select_next_http_failover_stream<'a>(
    streams: &'a [StreamSource],
    tried: &HashSet<String>,
    failed: &StreamSource,
    auto_failover_count: u8,
) -> Option<&'a StreamSource> {
    if auto_failover_count >= 5 {
        return None;
    }
    let cur_q = quality_rank(&failed.quality);
    streams
        .iter()
        .filter(|s| !is_stream_tried(s, tried))
        .max_by_key(|s| {
            let q_rank = quality_rank(&s.quality);
            let at_least_hd = q_rank >= 1;
            let not_above_cur = cur_q == 0 || q_rank <= cur_q;
            let same_tier = cur_q > 0 && q_rank == cur_q;
            let diff_backend = !same_http_backend(s, failed);
            let backend_order = std::cmp::Reverse(s.http_backend_priority.unwrap_or(usize::MAX));
            (
                at_least_hd,
                s.is_http_cdn,
                not_above_cur,
                same_tier,
                diff_backend,
                q_rank,
                backend_order,
                tier_pick_key(s, true),
            )
        })
}

/// Selects the next untried failover server when the active stream stalls or runs too slowly.
/// Never jumps up to a higher quality tier than `current_quality`, and stops automatically after
/// 3 failovers in a single playback session (`auto_failover_count >= 3`).
pub fn select_next_failover_stream<'a>(
    streams: &'a [StreamSource],
    tried: &HashSet<String>,
    current_quality: &str,
    auto_failover_count: u8,
) -> Option<&'a StreamSource> {
    if auto_failover_count >= 3 {
        return None;
    }
    let cur_q = quality_rank(current_quality);
    streams
        .iter()
        .filter(|s| !is_stream_tried(s, tried) && (cur_q == 0 || quality_rank(&s.quality) <= cur_q))
        .max_by_key(|s| {
            let is_cached = s.is_debrid_cached || s.direct_url.is_some();
            let is_healthy = is_cached || s.seeders >= 10;
            let q_rank = quality_rank(&s.quality);
            let same_tier = cur_q > 0 && q_rank == cur_q;
            let not_remux = !s.title.to_ascii_uppercase().contains("REMUX");
            let size_mb = s
                .size_bytes
                .map(|b| (b / (1024 * 1024)).max(1))
                .unwrap_or(u64::MAX);
            let size_gb = s
                .size_bytes
                .map(|b| (b as f64) / (1024.0 * 1024.0 * 1024.0))
                .unwrap_or(6.0);
            let speed_light_score =
                (((s.seeders.min(500) as f64).ln_1p() * 45.0) - (size_gb * 12.0)) as i64;
            (
                is_healthy,
                same_tier,
                q_rank,
                is_cached,
                not_remux,
                speed_light_score,
                std::cmp::Reverse(size_mb),
                s.seeders,
                s.score,
            )
        })
}

fn tier_pick_key(s: &StreamSource, starter_mode: bool) -> (bool, bool, bool, i64, i64, u32) {
    let enh = velvet_core::torrentio::enhancement_score(s);
    let is_instant = s.is_debrid_cached || s.is_http_cdn;
    let is_slow_proxy = s.is_http_cdn
        && s.direct_url.as_deref().is_some_and(|u| {
            let low = u.to_ascii_lowercase();
            low.contains(".workers.dev") || low.contains("hubcloud.")
        });
    let is_native_fast = velvet_core::native_cdn::is_native_cdn_source(s) && !is_slow_proxy;
    let effective_score = if s.score == 0 {
        let swarm = if s.seeders == 0 && !is_instant {
            -500
        } else if !is_instant && s.seeders < 5 {
            -150 + ((s.seeders as f64).ln_1p() * 42.0) as i64
        } else {
            ((s.seeders.min(200) as f64).ln_1p() * 42.0) as i64
        };
        enh + swarm
    } else {
        s.score
    };
    let is_healthy_multi = (s.is_multi_audio || s.dub_langs.len() >= 2)
        && (is_instant || (s.seeders >= 5 && enh > -200));
    let starter_adj = {
        let upper = s.title.to_ascii_uppercase();
        let remux = if upper.contains("REMUX") {
            if starter_mode { -45 } else { -25 }
        } else {
            0
        };
        let huge = match s.size_bytes {
            Some(b) if b > 45 * 1024 * 1024 * 1024 => -150,
            Some(b) if b > 24 * 1024 * 1024 * 1024 && (starter_mode || s.is_http_cdn) => -75,
            _ => 0,
        };
        let slow_proxy = if is_slow_proxy { -400 } else { 0 };
        remux + huge + slow_proxy
    };
    let priority_adj = if s.is_http_cdn {
        -(s.http_backend_priority.unwrap_or(0) as i64) * 20
    } else {
        0
    };
    (
        is_instant,
        is_native_fast,
        is_healthy_multi,
        effective_score + starter_adj + priority_adj,
        enh,
        s.seeders,
    )
}

fn lang_code_matches_name(code: &str, name: &str) -> bool {
    let c = code.trim().to_ascii_lowercase();
    let n = name.trim().to_ascii_lowercase();
    if c.is_empty() || n.is_empty() {
        return false;
    }
    if n == c || n.starts_with(&c) {
        return true;
    }
    matches!(
        (c.as_str(), n.as_str()),
        ("en", "english")
            | ("ja", "japanese")
            | ("ko", "korean")
            | ("hi", "hindi")
            | ("es", "spanish")
            | ("fr", "french")
            | ("de", "german")
            | ("zh", "chinese")
            | ("id", "indonesian")
            | ("ta", "tamil")
            | ("te", "telugu")
            | ("ml", "malayalam")
    )
}

pub(crate) fn source_matches_original_lang(
    s: &StreamSource,
    original_language: Option<&str>,
) -> bool {
    let Some(orig) = original_language.map(str::trim).filter(|o| !o.is_empty()) else {
        return true;
    };
    if s.is_multi_audio || s.dub_langs.len() >= 2 || s.dub_langs.is_empty() {
        return true;
    }
    s.dub_langs.iter().any(|l| lang_code_matches_name(orig, l))
}

fn find_best_embedded_sub(
    sub_tracks: &[crate::mpv_gl::MediaTrack],
    want_code: &str,
) -> Option<crate::mpv_gl::CleanSubOption> {
    let mut matches: Vec<crate::mpv_gl::CleanSubOption> = dedup_sub_tracks(sub_tracks)
        .into_iter()
        .filter(|o| o.canonical_code == want_code)
        .collect();
    matches.sort_by_key(|o| (o.is_bitmap, std::cmp::Reverse(o.best_score)));
    matches.into_iter().next()
}

fn best_in_quality_key(
    streams: &[StreamSource],
    quality_key: &str,
    starter_mode: bool,
) -> Option<StreamSource> {
    streams
        .iter()
        .filter(|s| s.quality == quality_key)
        .max_by_key(|s| tier_pick_key(s, starter_mode))
        .cloned()
}

/// Picks the highest-resolution enhanced server (`4K` -> `1440p` -> `1080p` -> `720p`).
pub fn highest_quality_source(streams: &[StreamSource]) -> Option<StreamSource> {
    for key in ["4K", "1440p", "1080p", "720p"] {
        if let Some(best) = best_in_quality_key(streams, key, false) {
            return Some(best);
        }
    }
    streams
        .iter()
        .max_by_key(|s| tier_pick_key(s, false))
        .cloned()
}

#[derive(Debug, Clone, Copy)]
struct SlowFailoverInput {
    is_http: bool,
    is_http_cdn: bool,
    startup_unready: bool,
    mpv_waiting: bool,
    frames_advancing: bool,
    fatal_mpv_error: bool,
    since_stream_load_secs: f64,
    mid_stall_secs: f64,
    speed_mbps: f64,
    peers_live: usize,
    downloaded_bytes: u64,
    cache_ahead_secs: f64,
    mpv_duration_secs: f64,
    mpv_idle: bool,
}

/// Evaluates whether a stream should auto-failover (`(case_a_startup, case_b_mid)`).
/// Never switches away from a healthy download (`downloaded_bytes >= 4 MiB` or `cache_ahead >= 2s`)
/// during normal startup/probing — only triggers `Case A` when genuinely starved or hard-locked (`>= 45s`).
/// For direct HTTP/CDN addon streams (`is_http_cdn`), gives `15s` startup (`25s` if buffered)
/// and suppresses mid-stream failover whenever playback frames are advancing and `cache_ahead_secs > 1.5`
/// OR `speed_mbps > 0.0`, restricting mid-stream failover to fatal mpv EOF/errors or sustained
/// 0-byte stalls `>= 25.0s`.
fn evaluate_slow_failover(input: SlowFailoverInput) -> (bool, bool) {
    let buffer_healthy = input.downloaded_bytes >= 4 * 1024 * 1024 || input.cache_ahead_secs >= 2.0;

    let case_a = if input.startup_unready && input.mpv_waiting {
        if input.is_http_cdn {
            if input.mpv_idle && input.mpv_duration_secs <= 1.0 && input.since_stream_load_secs >= 3.0
            {
                true
            } else if buffer_healthy {
                input.since_stream_load_secs >= 25.0
                    && (input.mpv_idle || input.mpv_duration_secs <= 1.0)
            } else {
                input.since_stream_load_secs >= 15.0
            }
        } else if buffer_healthy {
            // Buffer already holds playable data: give mpv probing / idle recovery ample headroom
            // instead of abandoning a fast download mid-startup.
            input.since_stream_load_secs >= 45.0
                && (input.mpv_idle || input.mpv_duration_secs <= 1.0)
        } else if input.is_http {
            input.since_stream_load_secs >= 20.0
        } else {
            input.since_stream_load_secs >= 20.0
                && (input.speed_mbps < 1.5 || input.peers_live == 0)
        }
    } else {
        false
    };

    let case_b = if input.startup_unready {
        false
    } else if input.fatal_mpv_error {
        true
    } else if input.frames_advancing || input.cache_ahead_secs > 1.5 || input.speed_mbps > 0.0 {
        false
    } else {
        input.mid_stall_secs >= 25.0
    };

    (case_a, case_b)
}

/// Selects the next untried Detail preload candidate, preferring the next server in the same
/// quality tier and stepping down `4K -> 1440p -> 1080p -> 720p` when exhausted.
pub fn select_next_detail_preload_candidate(
    streams: &[StreamSource],
    failed_keys: &HashSet<String>,
    preferred_quality: PreferredQuality,
    bandwidth_mbps: Option<f32>,
    last_failed_quality: Option<&str>,
) -> Option<StreamSource> {
    let remaining: Vec<StreamSource> = streams
        .iter()
        .filter(|s| {
            let k = stream_source_key(s);
            let url_match = s
                .direct_url
                .as_deref()
                .is_some_and(|u| failed_keys.contains(u));
            !failed_keys.contains(&k)
                && !failed_keys.contains(&s.info_hash.to_ascii_lowercase())
                && !url_match
        })
        .cloned()
        .collect();
    if remaining.is_empty() {
        return None;
    }

    let start_tier = last_failed_quality.and_then(|q| match q {
        "4K" | "2160p" => Some("4K"),
        "1440p" | "2K" => Some("1440p"),
        "1080p" => Some("1080p"),
        "720p" => Some("720p"),
        _ => None,
    });

    if let Some(tier) = start_tier {
        let tiers: &[&str] = match tier {
            "4K" => &["4K", "1440p", "1080p", "720p"],
            "1440p" => &["1440p", "1080p", "720p"],
            "1080p" => &["1080p", "720p"],
            _ => &["720p"],
        };
        for &t in tiers {
            if let Some(best) = best_in_quality_key(&remaining, t, true) {
                return Some(best);
            }
        }
        return remaining.into_iter().max_by_key(|s| tier_pick_key(s, true));
    }

    if preferred_quality == PreferredQuality::Auto {
        pick_auto_starter_source(&remaining, bandwidth_mbps)
    } else {
        best_source_for_quality(&remaining, preferred_quality)
    }
}

pub fn detected_screen_resolution_px(ctx: &egui::Context) -> Option<(u32, u32)> {
    let monitor_pts = ctx.input(|i| i.viewport().monitor_size)?;
    let ppp = ctx.pixels_per_point().max(1.0);
    let w = (monitor_pts.x * ppp).round() as u32;
    let h = (monitor_pts.y * ppp).round() as u32;
    (w > 0 && h > 0).then_some((w, h))
}

/// Picks the best healthy enhanced starter server (`1080p` or `720p` below 15 Mbps),
/// preferring HDR / Dolby Vision / HEVC / AV1 / Atmos / 10-bit encodes while avoiding huge 24GB+ Remux stalls.
pub fn fastest_starter_source(
    streams: &[StreamSource],
    bandwidth_mbps: Option<f32>,
) -> Option<StreamSource> {
    let order: [&str; 2] = match bandwidth_mbps {
        Some(mbps) if mbps < 15.0 => ["720p", "1080p"],
        _ => ["1080p", "720p"],
    };
    for tier in order {
        if let Some(best) = best_in_quality_key(streams, tier, true) {
            return Some(best);
        }
    }
    highest_quality_source(streams)
}

/// Picks the optimal Auto-mode starter stream:
/// - When HTTP/CDN backends lead the unified ladder, starts inside CDN at `1080p`
///   (`720p` when `bandwidth_mbps < 15.0`) so startup is fast and stepped Auto Quality
///   can upgrade smoothly to `2K`/`4K` over time.
/// - Otherwise starts directly at cached 4K Debrid (`>= 15 Mbps`) or best enhanced 1080p/720p.
pub fn pick_auto_starter_source(
    streams: &[StreamSource],
    bandwidth_mbps: Option<f32>,
) -> Option<StreamSource> {
    pick_auto_starter_source_for_lang(streams, bandwidth_mbps, None)
}

pub fn pick_auto_starter_source_for_lang(
    streams: &[StreamSource],
    bandwidth_mbps: Option<f32>,
    original_language: Option<&str>,
) -> Option<StreamSource> {
    let orig_filtered: Vec<StreamSource> = streams
        .iter()
        .filter(|s| source_matches_original_lang(s, original_language))
        .cloned()
        .collect();
    let pool: &[StreamSource] = if !orig_filtered.is_empty() {
        &orig_filtered
    } else {
        streams
    };
    if let Some(first) = pool.first()
        && first.is_http_cdn
        && first.direct_url.is_some()
    {
        let cdn: Vec<StreamSource> = pool
            .iter()
            .filter(|s| s.is_http_cdn && s.direct_url.is_some())
            .cloned()
            .collect();
        let order: [&str; 4] = if is_slow_bandwidth(bandwidth_mbps) {
            ["720p", "1080p", "1440p", "4K"]
        } else {
            ["1080p", "720p", "1440p", "4K"]
        };
        for tier in order {
            if let Some(best) = best_in_quality_key(&cdn, tier, true) {
                return Some(best);
            }
        }
        return highest_quality_source(&cdn).or_else(|| Some(first.clone()));
    }
    if !is_slow_bandwidth(bandwidth_mbps) && pool.iter().any(|s| s.is_debrid_cached) {
        for tier in QualityTier::ALL_DESC {
            let key = tier.as_quality_str();
            if let Some(cached) = pool
                .iter()
                .filter(|s| s.is_debrid_cached && s.quality == key)
                .max_by_key(|s| tier_pick_key(s, false))
            {
                return Some(cached.clone());
            }
        }
        if let Some(cached) = pool
            .iter()
            .filter(|s| s.is_debrid_cached)
            .max_by_key(|s| tier_pick_key(s, false))
        {
            return Some(cached.clone());
        }
    }
    fastest_starter_source(pool, bandwidth_mbps)
}

fn sort_http_backends_by_status(
    backends: &mut [velvet_core::models::HttpBackendConfig],
    status_map: &HashMap<String, HttpBackendStatus>,
) -> bool {
    let prev_order: Vec<String> = backends.iter().map(|b| b.id.clone()).collect();
    backends.sort_by_key(|b| {
        if !b.enabled {
            (3u8, 0u64)
        } else {
            match status_map.get(&b.id) {
                Some(HttpBackendStatus::Ready { latency_ms, .. }) => (0u8, *latency_ms),
                Some(HttpBackendStatus::Offline { .. }) => (2u8, 0u64),
                _ => (1u8, 0u64),
            }
        }
    });
    backends
        .iter()
        .zip(prev_order.iter())
        .any(|(b, prev_id)| &b.id != prev_id)
}

fn match_http_backend_id_for_source(
    backends: &[velvet_core::models::HttpBackendConfig],
    src: &StreamSource,
) -> Option<String> {
    if !src.is_http_cdn {
        return None;
    }
    src.http_backend_priority
        .and_then(|idx| backends.get(idx))
        .filter(|b| {
            src.http_backend_name
                .as_deref()
                .is_some_and(|n| !n.is_empty() && b.name.eq_ignore_ascii_case(n))
        })
        .map(|b| b.id.clone())
        .or_else(|| {
            src.http_backend_name.as_deref().and_then(|name| {
                if name.trim().is_empty() {
                    return None;
                }
                backends
                    .iter()
                    .find(|b| b.name.eq_ignore_ascii_case(name))
                    .map(|b| b.id.clone())
            })
        })
}

#[allow(clippy::too_many_arguments)]
async fn resolve_streams_for_app(
    engine: &VelvetEngine,
    harbor_settings: &velvet_core::models::HarborSettings,
    media_type: &str,
    imdb_id: &str,
    season: Option<u32>,
    episode: Option<u32>,
    preferred_audio_lang: Option<&str>,
    source_health: &HashMap<String, f64>,
    debrid_cfg: Option<&velvet_core::debrid::DebridConfig>,
    media_hint: Option<(&str, Option<&str>, Option<u64>)>,
) -> anyhow::Result<Vec<StreamSource>> {
    engine
        .resolve_streams_with_http_and_context_hint(
            harbor_settings,
            media_type,
            imdb_id,
            season,
            episode,
            preferred_audio_lang,
            source_health,
            debrid_cfg,
            media_hint,
        )
        .await
}

pub fn best_source_for_tier(streams: &[StreamSource], tier: QualityTier) -> Option<StreamSource> {
    best_in_quality_key(streams, tier.as_quality_str(), false)
}

pub fn adaptive_mpv_cache_bytes(
    bandwidth_mbps: Option<f32>,
    stream_speed_mbps: Option<f64>,
    is_debrid: bool,
    tiny_storage: bool,
) -> u64 {
    const MIB: u64 = 1024 * 1024;
    if tiny_storage {
        return if is_debrid { 96 * MIB } else { 64 * MIB };
    }
    let eff = stream_speed_mbps
        .filter(|v| v.is_finite() && *v > 0.5)
        .unwrap_or_else(|| f64::from(bandwidth_mbps.unwrap_or(20.0)));
    if is_debrid {
        if eff >= 40.0 {
            256 * MIB
        } else if eff >= 15.0 {
            192 * MIB
        } else {
            128 * MIB
        }
    } else if eff >= 50.0 {
        192 * MIB
    } else if eff >= 15.0 {
        128 * MIB
    } else {
        64 * MIB
    }
}

pub fn resolve_skip_target_secs(
    segments: &[MediaSegment],
    time_pos_secs: f64,
    duration_secs: f64,
) -> (f64, &'static str) {
    let pos_ms = (time_pos_secs.max(0.0) * 1000.0).round() as u64;
    let dur_ms = (duration_secs > 0.0).then_some((duration_secs * 1000.0).round() as u64);
    for seg in segments {
        if seg.is_active_at(pos_ms, dur_ms)
            && let Some(end_ms) = seg.skip_target_ms(dur_ms)
            && end_ms > pos_ms
        {
            return (end_ms as f64 / 1000.0, seg.kind.skip_label());
        }
    }
    let dur_opt = (duration_secs > 0.0).then_some(duration_secs);
    (fallback_skip_target_secs(time_pos_secs, dur_opt), "+10s")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerShortcutAction {
    TogglePause,
    SeekRelative(f64),
    SeekPercent(f64),
    ToggleMute,
    VolumeDelta(f64),
    ToggleFullscreen,
    SubDelayDelta(f64),
    ToggleSubtitles,
    CycleAudio,
    SkipIntro,
    NextEpisode,
    SpeedStep(f64),
    SpeedReset,
    FrameBack,
    FrameForward,
    ToggleMiniPlayer,
    ToggleStreamStats,
    ToggleShortcutsOverlay,
}

const SPEED_PRESETS: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

pub fn step_playback_speed(current: f64, delta: f64) -> f64 {
    let cur = if current.is_finite() { current } else { 1.0 };
    if delta < 0.0 {
        SPEED_PRESETS
            .iter()
            .rev()
            .copied()
            .find(|&s| s < cur - 0.01)
            .unwrap_or(0.5)
    } else if delta > 0.0 {
        SPEED_PRESETS
            .iter()
            .copied()
            .find(|&s| s > cur + 0.01)
            .unwrap_or(2.0)
    } else {
        1.0
    }
}

pub fn map_player_shortcut(
    key: egui::Key,
    modifiers: egui::Modifiers,
    seek_step_secs: u32,
) -> Option<PlayerShortcutAction> {
    let no_cmd = !modifiers.ctrl && !modifiers.alt && !modifiers.command;
    if !no_cmd {
        return None;
    }
    let step = f64::from(velvet_core::store::sanitize_seek_step_secs(seek_step_secs));
    match key {
        egui::Key::Space | egui::Key::K if !modifiers.shift => {
            Some(PlayerShortcutAction::TogglePause)
        }
        egui::Key::ArrowLeft => {
            let delta = if modifiers.shift { -30.0 } else { -step };
            Some(PlayerShortcutAction::SeekRelative(delta))
        }
        egui::Key::ArrowRight => {
            let delta = if modifiers.shift { 30.0 } else { step };
            Some(PlayerShortcutAction::SeekRelative(delta))
        }
        egui::Key::J if !modifiers.shift => Some(PlayerShortcutAction::SeekRelative(-step)),
        egui::Key::L if !modifiers.shift => Some(PlayerShortcutAction::SeekRelative(step)),
        egui::Key::Num0 => Some(PlayerShortcutAction::SeekPercent(0.0)),
        egui::Key::Num1 => Some(PlayerShortcutAction::SeekPercent(0.1)),
        egui::Key::Num2 => Some(PlayerShortcutAction::SeekPercent(0.2)),
        egui::Key::Num3 => Some(PlayerShortcutAction::SeekPercent(0.3)),
        egui::Key::Num4 => Some(PlayerShortcutAction::SeekPercent(0.4)),
        egui::Key::Num5 => Some(PlayerShortcutAction::SeekPercent(0.5)),
        egui::Key::Num6 => Some(PlayerShortcutAction::SeekPercent(0.6)),
        egui::Key::Num7 => Some(PlayerShortcutAction::SeekPercent(0.7)),
        egui::Key::Num8 => Some(PlayerShortcutAction::SeekPercent(0.8)),
        egui::Key::Num9 => Some(PlayerShortcutAction::SeekPercent(0.9)),
        egui::Key::M if !modifiers.shift => Some(PlayerShortcutAction::ToggleMute),
        egui::Key::ArrowUp => Some(PlayerShortcutAction::VolumeDelta(10.0)),
        egui::Key::ArrowDown => Some(PlayerShortcutAction::VolumeDelta(-10.0)),
        egui::Key::F | egui::Key::F11 => Some(PlayerShortcutAction::ToggleFullscreen),
        egui::Key::Z if !modifiers.shift => Some(PlayerShortcutAction::SubDelayDelta(-0.5)),
        egui::Key::X if !modifiers.shift => Some(PlayerShortcutAction::SubDelayDelta(0.5)),
        egui::Key::C if !modifiers.shift => Some(PlayerShortcutAction::ToggleSubtitles),
        egui::Key::A if !modifiers.shift => Some(PlayerShortcutAction::CycleAudio),
        egui::Key::S if !modifiers.shift => Some(PlayerShortcutAction::SkipIntro),
        egui::Key::N if !modifiers.shift => Some(PlayerShortcutAction::NextEpisode),
        egui::Key::OpenBracket => Some(PlayerShortcutAction::SpeedStep(-0.25)),
        egui::Key::CloseBracket => Some(PlayerShortcutAction::SpeedStep(0.25)),
        egui::Key::Backspace => Some(PlayerShortcutAction::SpeedReset),
        egui::Key::Comma => Some(PlayerShortcutAction::FrameBack),
        egui::Key::Period => Some(PlayerShortcutAction::FrameForward),
        egui::Key::P if !modifiers.shift => Some(PlayerShortcutAction::ToggleMiniPlayer),
        egui::Key::I if !modifiers.shift => Some(PlayerShortcutAction::ToggleStreamStats),
        egui::Key::Questionmark => Some(PlayerShortcutAction::ToggleShortcutsOverlay),
        egui::Key::Slash if modifiers.shift => Some(PlayerShortcutAction::ToggleShortcutsOverlay),
        _ => None,
    }
}

fn allows_key_repeat(act: PlayerShortcutAction) -> bool {
    matches!(
        act,
        PlayerShortcutAction::SeekRelative(_)
            | PlayerShortcutAction::VolumeDelta(_)
            | PlayerShortcutAction::SubDelayDelta(_)
            | PlayerShortcutAction::SpeedStep(_)
            | PlayerShortcutAction::FrameBack
            | PlayerShortcutAction::FrameForward
    )
}

#[allow(dead_code)]
pub fn collect_player_shortcuts(
    input: &egui::InputState,
    seek_step_secs: u32,
) -> Vec<PlayerShortcutAction> {
    collect_player_shortcuts_with_overrides(
        input,
        seek_step_secs,
        &std::collections::BTreeMap::new(),
    )
}

fn parse_egui_key_name(name: &str) -> Option<egui::Key> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "left" | "arrowleft" => return Some(egui::Key::ArrowLeft),
        "right" | "arrowright" => return Some(egui::Key::ArrowRight),
        "up" | "arrowup" => return Some(egui::Key::ArrowUp),
        "down" | "arrowdown" => return Some(egui::Key::ArrowDown),
        "space" | " " => return Some(egui::Key::Space),
        "?" | "questionmark" => return Some(egui::Key::Questionmark),
        "/" | "slash" => return Some(egui::Key::Slash),
        "[" | "openbracket" => return Some(egui::Key::OpenBracket),
        "]" | "closebracket" => return Some(egui::Key::CloseBracket),
        "," | "comma" => return Some(egui::Key::Comma),
        "." | "period" => return Some(egui::Key::Period),
        "esc" | "escape" => return Some(egui::Key::Escape),
        "enter" | "return" => return Some(egui::Key::Enter),
        "backspace" => return Some(egui::Key::Backspace),
        "tab" => return Some(egui::Key::Tab),
        _ => {}
    }
    egui::Key::from_name(trimmed)
        .or_else(|| egui::Key::from_name(&trimmed.to_ascii_uppercase()))
}

pub fn parse_shortcut_binding(binding: &str) -> Option<(egui::Modifiers, egui::Key)> {
    let trimmed = binding.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut mods = egui::Modifiers::NONE;
    let mut key_token: Option<&str> = None;
    for part in trimmed.split('+') {
        let p = part.trim();
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "command" => {
                mods.ctrl = true;
                mods.command = true;
            }
            "alt" | "option" => {
                mods.alt = true;
            }
            "shift" => {
                mods.shift = true;
            }
            _ => {
                key_token = Some(p);
            }
        }
    }
    let key = parse_egui_key_name(key_token?)?;
    Some((mods, key))
}

pub fn matches_shortcut_binding(
    binding: &str,
    key: egui::Key,
    modifiers: egui::Modifiers,
) -> bool {
    let Some((req_mods, req_key)) = parse_shortcut_binding(binding) else {
        return false;
    };
    let key_match = key == req_key
        || (req_key == egui::Key::Questionmark && key == egui::Key::Slash && modifiers.shift);
    if !key_match {
        return false;
    }
    let req_ctrl = req_mods.ctrl || req_mods.command;
    let has_ctrl = modifiers.ctrl || modifiers.command;
    let shift_ok = if req_key == egui::Key::Questionmark {
        true
    } else {
        modifiers.shift == req_mods.shift
    };
    has_ctrl == req_ctrl && modifiers.alt == req_mods.alt && shift_ok
}

fn override_action_for_id(id: &str, step: f64) -> Option<PlayerShortcutAction> {
    match id {
        "play_pause" => Some(PlayerShortcutAction::TogglePause),
        "seek_back" => Some(PlayerShortcutAction::SeekRelative(-step)),
        "seek_forward" => Some(PlayerShortcutAction::SeekRelative(step)),
        "fullscreen" => Some(PlayerShortcutAction::ToggleFullscreen),
        "subtitles" => Some(PlayerShortcutAction::ToggleSubtitles),
        "mute" => Some(PlayerShortcutAction::ToggleMute),
        "shortcuts_help" => Some(PlayerShortcutAction::ToggleShortcutsOverlay),
        _ => None,
    }
}

fn default_override_id_for_action(act: PlayerShortcutAction) -> Option<&'static str> {
    match act {
        PlayerShortcutAction::TogglePause => Some("play_pause"),
        PlayerShortcutAction::SeekRelative(d) if d < 0.0 => Some("seek_back"),
        PlayerShortcutAction::SeekRelative(d) if d > 0.0 => Some("seek_forward"),
        PlayerShortcutAction::ToggleFullscreen => Some("fullscreen"),
        PlayerShortcutAction::ToggleSubtitles => Some("subtitles"),
        PlayerShortcutAction::ToggleMute => Some("mute"),
        PlayerShortcutAction::ToggleShortcutsOverlay => Some("shortcuts_help"),
        _ => None,
    }
}

pub fn collect_player_shortcuts_with_overrides(
    input: &egui::InputState,
    seek_step_secs: u32,
    overrides: &std::collections::BTreeMap<String, String>,
) -> Vec<PlayerShortcutAction> {
    let step = f64::from(velvet_core::store::sanitize_seek_step_secs(seek_step_secs));
    let mut actions = Vec::new();
    let mut saw_shortcuts_overlay = false;
    let has_help_override = overrides.contains_key("shortcuts_help");
    for ev in &input.events {
        match ev {
            egui::Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } => {
                let mut matched_override = None;
                for (action_id, binding) in overrides {
                    if let Some(act) = override_action_for_id(action_id, step)
                        && matches_shortcut_binding(binding, *key, *modifiers)
                    {
                        matched_override = Some(act);
                        break;
                    }
                }
                let resolved = if let Some(act) = matched_override {
                    Some(act)
                } else if let Some(def_act) = map_player_shortcut(*key, *modifiers, seek_step_secs) {
                    // If this action was remapped to another key, suppress the old default key.
                    let is_remapped = default_override_id_for_action(def_act)
                        .is_some_and(|id| overrides.contains_key(id));
                    (!is_remapped).then_some(def_act)
                } else {
                    None
                };
                if let Some(act) = resolved {
                    if *repeat && !allows_key_repeat(act) {
                        continue;
                    }
                    if act == PlayerShortcutAction::ToggleShortcutsOverlay {
                        if saw_shortcuts_overlay {
                            continue;
                        }
                        saw_shortcuts_overlay = true;
                    }
                    actions.push(act);
                }
            }
            egui::Event::Text(txt)
                if !has_help_override
                    && txt == "?"
                    && !input.modifiers.ctrl
                    && !input.modifiers.alt
                    && !input.modifiers.command
                    && !saw_shortcuts_overlay =>
            {
                saw_shortcuts_overlay = true;
                actions.push(PlayerShortcutAction::ToggleShortcutsOverlay);
            }
            _ => {}
        }
    }
    actions
}

fn resolve_bundled_shader_path(filename: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("assets").join("shaders").join(filename));
        for ancestor in dir.ancestors().skip(1).take(4) {
            candidates.push(ancestor.join("assets").join("shaders").join(filename));
        }
    }
    candidates.push(PathBuf::from("assets").join("shaders").join(filename));
    #[cfg(target_os = "linux")]
    {
        if let Some(appdir) = std::env::var_os("APPDIR") {
            candidates.push(
                PathBuf::from(appdir)
                    .join("usr/share/velvet/shaders")
                    .join(filename),
            );
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push(dir.join("../share/velvet/shaders").join(filename));
        }
    }
    #[cfg(target_os = "android")]
    {
        candidates.push(crate::storage::velvet_data_dir().join("shaders").join(filename));
    }
    candidates.push(PathBuf::from(r"D:\AI\velvet\assets\shaders").join(filename));
    candidates.into_iter().find(|p| p.is_file())
}

fn infer_is_anime(item: &MediaItem, detail: Option<&DetailState>) -> bool {
    if item.is_animation() {
        return true;
    }
    if let Some(d) = detail
        && d.stub.id == item.id
        && d.stub.media_type == item.media_type
    {
        if d.stub.is_animation() {
            return true;
        }
        if let Some(md) = d.detail.as_ref()
            && md
                .genres
                .iter()
                .any(|g| g.eq_ignore_ascii_case("animation") || g.eq_ignore_ascii_case("anime"))
        {
            return true;
        }
    }
    false
}

fn stream_quality_height_px(quality: &str) -> u32 {
    let q = quality.trim().to_ascii_lowercase();
    if q.contains("2160") || q.contains("4k") || q.contains("uhd") {
        2160
    } else if q.contains("1440") || q.contains("2k") {
        1440
    } else if q.contains("1080") {
        1080
    } else if q.contains("720") {
        720
    } else if q.contains("480") || q.contains("sd") {
        480
    } else {
        1080
    }
}

fn resolve_harbor_shader_paths(
    harbor: &crate::storage::HarborSettings,
    is_anime: bool,
    height_px: u32,
) -> Vec<PathBuf> {
    let effective_preset = if harbor.shader_preset == "auto" {
        if cfg!(target_os = "android") {
            "off"
        } else {
            velvet_core::models::resolve_auto_shader_preset(is_anime, height_px)
        }
    } else {
        harbor.shader_preset.as_str()
    };
    match effective_preset {
        "anime4k_fast" => resolve_bundled_shader_path("anime4k-fast.glsl")
            .into_iter()
            .collect(),
        "anime4k_high" => resolve_bundled_shader_path("anime4k-high.glsl")
            .into_iter()
            .collect(),
        "cinema_upscale" => resolve_bundled_shader_path("cinema-upscale.glsl")
            .into_iter()
            .collect(),
        "custom" => {
            let trimmed = harbor.custom_shader_path.trim();
            if trimmed.is_empty() {
                Vec::new()
            } else {
                vec![PathBuf::from(trimmed)]
            }
        }
        _ => Vec::new(),
    }
}

fn apply_harbor_to_mpv(
    mpv: &EmbeddedMpvPlayer,
    harbor: &crate::storage::HarborSettings,
    is_anime: bool,
    height_px: u32,
) {
    let shader_paths = resolve_harbor_shader_paths(harbor, is_anime, height_px);
    mpv.apply_glsl_shaders(&shader_paths);
    mpv.apply_picture_adjustments(
        harbor.pic_brightness,
        harbor.pic_contrast,
        harbor.pic_saturation,
        harbor.pic_gamma,
    );
    mpv.apply_subtitle_style_full(
        harbor.sub_font_size,
        &harbor.sub_color,
        harbor.sub_bg_opacity,
        harbor.sub_outline_size,
        harbor.sub_vertical_margin,
        &harbor.sub_font_style,
        &harbor.sub_alignment,
        &harbor.sub_edge_style,
    );
    mpv.apply_audio_options(harbor.audio_passthrough, harbor.audio_night_mode);
    if !harbor.custom_mpv_flags.trim().is_empty() {
        mpv.apply_custom_mpv_flags(&harbor.custom_mpv_flags);
    }
}

fn apply_theme_to_visuals(ctx: &egui::Context, accent: egui::Color32, surface_theme: &str) {
    let canvas = crate::theme::surface_canvas_color(surface_theme);
    let elevated = crate::theme::surface_elevated_color(surface_theme);
    let sel_bg = egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 90);
    let already_applied = {
        let style = ctx.style();
        style.visuals.selection.bg_fill == sel_bg
            && style.visuals.hyperlink_color == accent
            && style.visuals.widgets.active.bg_fill == accent
            && style.visuals.selection.stroke.color == accent
            && style.visuals.panel_fill == canvas
            && style.visuals.extreme_bg_color == canvas
            && style.visuals.window_fill == elevated
            && style.visuals.faint_bg_color == elevated
            && style.visuals.widgets.noninteractive.bg_fill == elevated
    };
    if !already_applied {
        ctx.style_mut(|s| {
            s.visuals.panel_fill = canvas;
            s.visuals.extreme_bg_color = canvas;
            s.visuals.window_fill = elevated;
            s.visuals.faint_bg_color = elevated;
            s.visuals.widgets.noninteractive.bg_fill = elevated;
            s.visuals.selection.bg_fill = sel_bg;
            s.visuals.selection.stroke = egui::Stroke::new(1.0_f32, accent);
            s.visuals.widgets.active.bg_fill = accent;
            s.visuals.hyperlink_color = accent;
        });
    }
}

#[derive(Default)]
struct PlaybackCarryOver {
    ladder: Option<QualityLadderState>,
    intro_segments: Vec<MediaSegment>,
    theintrodb_segments: Vec<MediaSegment>,
    fingerprint_intro_window: Option<(u64, u64)>,
    merged_chapters_count: usize,
    next_episode: Option<EpisodeItem>,
    next_ep_streams: Vec<StreamSource>,
    next_ep_prewarmed_hash: Option<String>,
    next_ep_prewarm_started: bool,
    sub_delay_secs: f64,
    audio_delay_secs: f64,
    last_toggled_sub_lang: Option<String>,
    native_sub_cues: Vec<SubtitleCue>,
    native_sub_active: bool,
    show_shortcuts: bool,
    tried_stream_keys: HashSet<String>,
    auto_failover_count: u8,
}

fn record_source_health_sample(
    store: &LocalStore,
    src: &StreamSource,
    success: bool,
    ttff_ms: Option<f64>,
) {
    if let Some(grp) = src.release_group.as_deref() {
        let key = format!("group:{}", grp.trim().to_ascii_lowercase());
        store.record_source_health(&key, success, ttff_ms);
    }
    let prov = format!("provider:{}", src.provider.trim().to_ascii_lowercase());
    store.record_source_health(&prov, success, ttff_ms);
}

fn find_next_episode_in_list(
    episodes: &[EpisodeItem],
    current: &EpisodeItem,
) -> Option<EpisodeItem> {
    episodes
        .iter()
        .filter(|e| {
            e.season_number == current.season_number && e.episode_number > current.episode_number
        })
        .min_by_key(|e| e.episode_number)
        .cloned()
}

/// Measures live download bandwidth in Mbps at app startup (non-blocking).
async fn probe_network_bandwidth() -> Option<f32> {
    if let Ok(raw) = std::env::var("VELVET_TEST_BANDWIDTH_MBPS")
        && let Ok(v) = raw.trim().parse::<f32>()
    {
        info!(mbps = format_args!("{:.1}", v), "Using VELVET_TEST_BANDWIDTH_MBPS override");
        return Some(v.clamp(1.0, 10000.0));
    }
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

/// Returns the sub-slice pool matching the current playback transport (`CDN` vs `P2P/Debrid`)
/// so the player's Video Quality menu stays strictly within CDN servers when connected to CDN,
/// or strictly within P2P/Debrid servers when connected to P2P/Debrid.
pub fn scoped_sources_for_active(streams: &[StreamSource], active_is_cdn: bool) -> Vec<StreamSource> {
    let filtered: Vec<StreamSource> = streams
        .iter()
        .filter(|s| s.is_http_cdn == active_is_cdn)
        .cloned()
        .collect();
    if filtered.is_empty() {
        streams.to_vec()
    } else {
        filtered
    }
}

/// Picks the best server (highest enhancement score + seeders) matching `preferred`, falling back to overall best.
/// When HTTP/CDN leads the unified ladder (`streams.first().is_some_and(|s| s.is_http_cdn)`), prefers
/// CDN servers at the requested quality before falling back to P2P.
pub fn best_source_for_quality(
    streams: &[StreamSource],
    preferred: PreferredQuality,
) -> Option<StreamSource> {
    let cdn_leads = streams.first().is_some_and(|s| s.is_http_cdn);
    if let Some(key) = preferred.quality_key() {
        if cdn_leads {
            let cdn_only: Vec<StreamSource> =
                streams.iter().filter(|s| s.is_http_cdn).cloned().collect();
            if let Some(found) = best_in_quality_key(&cdn_only, key, false) {
                return Some(found);
            }
        }
        if let Some(found) = best_in_quality_key(streams, key, false) {
            return Some(found);
        }
    }
    highest_quality_source(streams)
}

/// Returns the available quality tiers in order (`4K`, `1440p`, `1080p`, `720p`) with each tier's best enhanced server.
pub fn available_quality_tiers(streams: &[StreamSource]) -> Vec<(PreferredQuality, StreamSource)> {
    let mut out = Vec::new();
    for tier in [
        PreferredQuality::Uhd4k,
        PreferredQuality::Qhd1440p,
        PreferredQuality::Fhd1080p,
        PreferredQuality::Hd720p,
    ] {
        if let Some(key) = tier.quality_key()
            && let Some(best) = best_in_quality_key(streams, key, false)
        {
            out.push((tier, best));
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
    pub last_tmdb_lang: String,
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

    pub settings_page: crate::ui::settings::SettingsPageState,
    pub(crate) http_backend_status: HashMap<String, HttpBackendStatus>,
    last_home_backend_ping: Option<Instant>,
    pub(crate) update_notice_dismissed_tag: Option<String>,
    last_auto_update_check: Option<Instant>,
    home_ping_auto_sort_pending: bool,
    session_volume: Option<f64>,
    settings_return_screen: Screen,
    pub profile_ui: ui::profiles::ProfileUiState,
    pub bandwidth_mbps: Option<f32>,
    pub bandwidth_checking: bool,

    pub detail: Option<DetailState>,
    pub nav_history: Vec<Screen>,
    detail_back_stack: Vec<DetailBackEntry>,
    pub detail_preload: Option<DetailPreloadState>,
    pub preload_mpv: Option<EmbeddedMpvPlayer>,
    preload_mpv_loaded: Option<(String, String, f64)>,
    preload_mpv_loaded_at: Option<Instant>,
    gl_ctx: Option<Arc<eframe::glow::Context>>,
    pub player: Option<PlayerState>,
    pub mini_player: MiniPlayerState,
    home_prewarm_target_key: Option<(String, u64)>,
    home_prewarmed_hash: Option<String>,
    qa_dir: Option<PathBuf>,
    qa_capture_file: Option<PathBuf>,
    pub startup_at: Instant,
    pub cold_start_recorded: bool,
    pub perf_hud: ui::perf_hud::PerfHud,
    #[cfg(target_os = "android")]
    pub android_fling: AndroidTouchFling,
    pub os_reduced_motion: bool,
    pub last_focused: bool,
    pub shared_morph: Option<SharedElementMorph>,
    pub cache_usage: Option<velvet_core::cache::CacheUsage>,
    pub cache_busy: bool,
    pub cache_status: Option<(String, bool)>,
    pub pending_cache_root: Option<PathBuf>,
    pub custom_cache_gb_input: String,
    pub debrid_api_key_input: String,
    bundled_tmdb_key: String,
    egui_ctx: egui::Context,
    pub personalized_feed: Option<PersonalizedHomeFeed>,
    pub hidden_keys: HashSet<(String, u64)>,
    pub feed_rev: u64,
    pub hidden_rev: u64,
    pub history_rev: u64,
    #[allow(dead_code)]
    home_rail_cache_key: (u64, u64, u64),
    #[allow(dead_code)]
    home_rail_cache: HashMap<String, Arc<Vec<MediaItem>>>,
    last_history_sig: (usize, Option<(u64, u64)>),
    pub detected_country_code: Option<String>,
    last_country_settings: (bool, Option<String>),
    launch_refresh_sem: Arc<tokio::sync::Semaphore>,
    pub anime_kind: AnimeKind,
    pub anime_year: Option<u16>,
    pub anime_season: AnimeSeason,
    pub anime_rows: Vec<CatalogRow>,
    pub anime_grid_items: Vec<MediaItem>,
    pub anime_loading: bool,
    pub anime_next_page: u32,
    pub anime_grid_exhausted: bool,
    pub anime_request_seq: u64,
    pub anime_cache: HashMap<AnimeCacheKey, AnimeCacheEntry>,
    pub anime_prefetching: HashSet<AnimeCacheKey>,
    pub row_extra_items: HashMap<String, Vec<MediaItem>>,
    pub row_next_page: HashMap<String, u32>,
    pub row_loading: HashSet<String>,
    pub row_exhausted: HashSet<String>,
    pub onboarding: Option<ui::onboarding::OnboardingState>,
    detail_entered_at: Option<Instant>,
    detail_dwell_recorded: bool,
    trailer_signal_recorded: bool,
    active_media_for_signals: Option<MediaItem>,
    pub download_manager: Option<Arc<DownloadManager>>,
    pub downloads: Vec<DownloadRecord>,
    pub download_modal: Option<ui::downloads::DownloadModalState>,
    #[allow(dead_code)]
    pub downloads_filter: ui::downloads::DownloadsFilter,
    pub downloads_view: DownloadsView,
    #[allow(dead_code)]
    pub downloads_expanded_series: HashSet<String>,
    pub detail_offline_mode: bool,
    modal_stream_cache: HashMap<ModalStreamCacheKey, ModalStreamCacheValue>,
    pub download_status: Option<(String, bool)>,
    download_dir_picking: bool,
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
        let mut harbor = store.load_harbor_settings().unwrap_or_default();
        if let Err(e) = store.ensure_builtin_http_backends(&mut harbor) {
            warn!(error = %e, "Failed seeding built-in HTTP/CDN backends");
        }
        apply_theme_to_visuals(
            &cc.egui_ctx,
            crate::theme::accent_color_or_default(&harbor.accent_color_hex),
            &harbor.surface_theme,
        );
        let init_country_code = harbor
            .country_override
            .as_deref()
            .map(str::trim)
            .filter(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_alphabetic()))
            .map(|c| c.to_ascii_uppercase());
        let init_country_settings = (harbor.country_auto_detect, harbor.country_override.clone());
        let mut settings_page = crate::ui::settings::SettingsPageState::new();
        settings_page.sync_from_harbor(harbor.clone());
        let init_zoom = (harbor.ui_scale_pct.clamp(50, 150) as f32) / 100.0;
        if (init_zoom - 1.0).abs() > 0.005 {
            cc.egui_ctx.set_zoom_factor(init_zoom);
        }

        let os_reduced = os_prefers_reduced_motion();
        set_reduced_motion(&cc.egui_ctx, store.settings.reduce_motion.is_reduced(os_reduced));

        let init_app_lang = harbor.app_language.clone();
        crate::theme::sync_cjk_font_order(&cc.egui_ctx, &init_app_lang);

        // Instant Home snapshot from disk (< 5 ms) so posters & Hero paint on frame 1
        // without grey skeleton boxes while background TMDB refreshes silently.
        let cached_home_feed = store.load_cached_home_feed(&init_app_lang);
        let has_cached_home = cached_home_feed.is_some();
        let active_maturity = store.active_maturity();
        let init_raw_home = cached_home_feed.clone();
        let init_home = cached_home_feed
            .map(|f| velvet_core::profiles::filter_home_feed_by_maturity(f, active_maturity));

        let bundled_tmdb_key = tmdb_api_key.trim().to_owned();
        let effective_tmdb_key = if !harbor.tmdb_api_key.trim().is_empty() {
            harbor.tmdb_api_key.trim().to_owned()
        } else {
            bundled_tmdb_key.clone()
        };

        let cache_root = store.settings.effective_cache_root();
        let streams_dir = cache_root.join("streams");
        let images_dir = cache_root.join("images");
        let max_cache_bytes = store.settings.effective_cache_max_bytes();
        let images_cap = velvet_core::cache::images_cache_cap_bytes(max_cache_bytes);
        let _ = std::fs::create_dir_all(&streams_dir);
        let _ = std::fs::create_dir_all(&images_dir);
        if harbor.cache_ttl_hours > 0 {
            let evict_dir = streams_dir.clone();
            let ttl_hours = harbor.cache_ttl_hours;
            runtime.spawn_blocking(move || {
                match velvet_core::cache::evict_expired_entries(&evict_dir, ttl_hours) {
                    Ok(removed) if removed > 0 => {
                        info!(removed, ttl_hours, "Evicted expired stream cache entries on startup");
                    }
                    Ok(_) => {}
                    Err(e) => {
                        warn!(error = %e, "Failed evicting expired stream cache entries on startup");
                    }
                }
            });
        }
        let custom_cache_gb_input = store
            .settings
            .cache_max_gb
            .map(|g| g.to_string())
            .unwrap_or_default();
        let debrid_api_key_input = store.settings.debrid_api_key.clone().unwrap_or_default();

        let gl_ctx = cc.gl.clone();
        let init_volume = f64::from(harbor.default_volume.clamp(0, 200));
        let (mpv, mpv_error) = match EmbeddedMpvPlayer::new(cc) {
            Ok(p) => {
                p.set_hwdec(store.settings.hwdec);
                apply_harbor_to_mpv(&p, &harbor, false, 1080);
                p.set_volume(init_volume);
                info!("Embedded libmpv initialized successfully");
                (Some(p), None)
            }
            Err(e) => {
                warn!(error = %e, "Failed to initialize embedded libmpv");
                (None, Some(e.to_string()))
            }
        };

        let (tx, rx) = mpsc::channel();
        let launch_refresh_sem = Arc::new(tokio::sync::Semaphore::new(4));
        let tx_home = tx.clone();
        let ctx_home = cc.egui_ctx.clone();
        let tx_init = tx.clone();
        let ctx_init = cc.egui_ctx.clone();
        let tx_bw = tx.clone();
        let ctx_bw = cc.egui_ctx.clone();

        // Delay startup bandwidth probe slightly and gate secondary startup refreshes under a
        // bounded semaphore so cached SQLite Home paint + image decode have zero contention.
        let sem_bw = launch_refresh_sem.clone();
        runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(550)).await;
            let _permit = sem_bw.acquire().await.ok();
            let mbps = probe_network_bandwidth().await;
            let _ = tx_bw.send(EngineEvent::BandwidthMeasured(mbps));
            ctx_bw.request_repaint();
        });

        let imdb_store = store.store_clone();
        let sem_imdb = launch_refresh_sem.clone();
        runtime.spawn(async move {
            tokio::time::sleep(Duration::from_millis(650)).await;
            let _permit = sem_imdb.acquire().await.ok();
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

        // Task A: On cached launches, SQLite Home paints on frame 1 while background refresh
        // staggers slightly under the bounded semaphore; on cold launches, Stage 1 core runs at t=0ms.
        let home_tmdb_key = effective_tmdb_key.clone();
        let home_tmdb_lang = init_app_lang.clone();
        let sem_home = launch_refresh_sem.clone();
        runtime.spawn(async move {
            if has_cached_home {
                tokio::time::sleep(Duration::from_millis(320)).await;
            }
            let _permit = sem_home.acquire().await.ok();
            match velvet_core::tmdb::TmdbClient::new(home_tmdb_key) {
                Ok(tmdb) => {
                    tmdb.set_language(&home_tmdb_lang);
                    let core_tx = tx_home.clone();
                    let core_ctx = ctx_home.clone();
                    match tmdb
                        .get_home_feed_progressive(|core_feed| {
                            if !has_cached_home {
                                let _ = core_tx.send(EngineEvent::HomeCoreLoaded(core_feed));
                                core_ctx.request_repaint();
                            }
                        })
                        .await
                    {
                        Ok(feed) => {
                            let _ = tx_home.send(EngineEvent::HomeLoaded(feed));
                        }
                        Err(e) => {
                            if !has_cached_home {
                                let _ = tx_home.send(EngineEvent::HomeError(e.to_string()));
                            } else {
                                warn!(error = %e, "Background Home refresh failed; keeping cached snapshot");
                            }
                        }
                    }
                    ctx_home.request_repaint();
                }
                Err(e) => {
                    if !has_cached_home {
                        let _ = tx_home.send(EngineEvent::HomeError(e.to_string()));
                        ctx_home.request_repaint();
                    }
                }
            }
        });

        // Task B: Initialize P2P/HTTP StreamEngine concurrently in background.
        let engine_tmdb_lang = init_app_lang.clone();
        runtime.spawn(async move {
            match VelvetEngine::init(effective_tmdb_key, streams_dir, 47912).await {
                Ok(engine) => {
                    engine.tmdb.set_language(&engine_tmdb_lang);
                    engine.set_max_cache_bytes(max_cache_bytes).await;
                    let engine = Arc::new(engine);
                    let _ = tx_init.send(EngineEvent::EngineReady(engine));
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
        let qa_dir = std::env::var_os("VELVET_QA_DIR")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty());
        let qa_capture_file = qa_dir.as_ref().and_then(|_| {
            std::env::var_os("VELVET_QA_CAPTURE_FILE")
                .map(PathBuf::from)
                .filter(|p| !p.as_os_str().is_empty())
        });

        let last_history_sig = (
            store.history.len(),
            store
                .history
                .first()
                .map(|h| (h.item.id, h.position_secs.to_bits())),
        );
        let init_downloads_root = crate::storage::effective_download_root(&harbor);
        let init_dl_max_concurrent = harbor.download_max_concurrent.clamp(1, 4);
        let (dl_ev_tx, mut dl_ev_rx) = tokio::sync::mpsc::unbounded_channel::<DownloadEvent>();
        let dl_tx = tx.clone();
        let dl_ctx = cc.egui_ctx.clone();
        runtime.spawn(async move {
            while let Some(ev) = dl_ev_rx.recv().await {
                let _ = dl_tx.send(EngineEvent::Download(ev));
                dl_ctx.request_repaint();
            }
        });
        let init_dl_store = Arc::new(store.store.clone());
        let download_manager = {
            let _guard = runtime.enter();
            Some(DownloadManager::start(
                init_dl_store,
                init_downloads_root,
                init_dl_max_concurrent,
                dl_ev_tx,
            ))
        };
        let init_downloads: Vec<DownloadRecord> = store.store.list_downloads().unwrap_or_default();
        let mut app = Self {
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
            raw_home_feed: init_raw_home,
            home_feed: init_home,
            last_tmdb_lang: init_app_lang,
            home_error: None,
            loading_home: !has_cached_home,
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
            settings_page,
            http_backend_status: HashMap::new(),
            last_home_backend_ping: None,
            update_notice_dismissed_tag: None,
            last_auto_update_check: None,
            home_ping_auto_sort_pending: false,
            session_volume: Some(init_volume),
            settings_return_screen: Screen::Home,
            profile_ui: ui::profiles::ProfileUiState::default(),
            bandwidth_mbps: None,
            bandwidth_checking: true,
            detail: None,
            nav_history: Vec::new(),
            detail_back_stack: Vec::new(),
            detail_preload: None,
            preload_mpv: None,
            preload_mpv_loaded: None,
            preload_mpv_loaded_at: None,
            gl_ctx,
            player: None,
            mini_player: MiniPlayerState::default(),
            home_prewarm_target_key: None,
            home_prewarmed_hash: None,
            qa_dir,
            qa_capture_file,
            startup_at: Instant::now(),
            cold_start_recorded: false,
            perf_hud: ui::perf_hud::PerfHud::default(),
            #[cfg(target_os = "android")]
            android_fling: AndroidTouchFling::new(),
            os_reduced_motion: os_reduced,
            last_focused: true,
            shared_morph: None,
            cache_usage: None,
            cache_busy: false,
            cache_status: None,
            pending_cache_root: None,
            custom_cache_gb_input,
            debrid_api_key_input,
            bundled_tmdb_key,
            egui_ctx: cc.egui_ctx.clone(),
            personalized_feed: None,
            hidden_keys,
            feed_rev: u64::from(has_cached_home),
            hidden_rev: 0,
            history_rev: 0,
            home_rail_cache_key: (u64::MAX, u64::MAX, u64::MAX),
            home_rail_cache: HashMap::new(),
            last_history_sig,
            detected_country_code: init_country_code,
            last_country_settings: init_country_settings,
            launch_refresh_sem,
            anime_kind: AnimeKind::Seasons,
            anime_year: None,
            anime_season: AnimeSeason::All,
            anime_rows: Vec::new(),
            anime_grid_items: Vec::new(),
            anime_loading: false,
            anime_next_page: 1,
            anime_grid_exhausted: false,
            anime_request_seq: 0,
            anime_cache: HashMap::new(),
            anime_prefetching: HashSet::new(),
            row_extra_items: HashMap::new(),
            row_next_page: HashMap::new(),
            row_loading: HashSet::new(),
            row_exhausted: HashSet::new(),
            onboarding: None,
            detail_entered_at: None,
            detail_dwell_recorded: false,
            trailer_signal_recorded: false,
            active_media_for_signals: None,
            download_manager,
            downloads: init_downloads,
            download_modal: None,
            downloads_filter: ui::downloads::DownloadsFilter::All,
            downloads_view: DownloadsView::Library,
            downloads_expanded_series: HashSet::new(),
            detail_offline_mode: false,
            modal_stream_cache: HashMap::new(),
            download_status: None,
            download_dir_picking: false,
        };
        if has_cached_home {
            app.trigger_personalization_refresh();
        }
        app
    }

    fn effective_playback_volume(&self) -> f64 {
        self.player
            .as_ref()
            .map(|p| p.snapshot.volume)
            .or(self.session_volume)
            .unwrap_or_else(|| f64::from(self.settings_page.harbor.default_volume.clamp(0, 200)))
            .clamp(0.0, 200.0)
    }

    pub(crate) fn ping_http_backends_on_home(&mut self) {
        if self.engine.is_none() || !self.settings_page.harbor.http_streams_enabled {
            return;
        }
        let to_probe: Vec<(String, String)> = self
            .settings_page
            .harbor
            .http_backends
            .iter()
            .filter(|b| b.enabled && !b.url.trim().is_empty())
            .map(|b| (b.id.clone(), b.url.clone()))
            .collect();
        if to_probe.is_empty() {
            return;
        }
        self.last_home_backend_ping = Some(Instant::now());
        self.home_ping_auto_sort_pending = self.settings_page.harbor.http_auto_sort_by_latency;
        let ctx = self.egui_ctx.clone();
        for (id, url) in to_probe {
            self.test_http_backend_async(id, url, &ctx);
        }
    }

    pub(crate) fn sort_http_backends_by_latency(&mut self) -> bool {
        sort_http_backends_by_status(
            &mut self.settings_page.harbor.http_backends,
            &self.http_backend_status,
        )
    }

    pub(crate) fn on_http_auto_sort_enabled(&mut self) {
        if !self.settings_page.harbor.http_auto_sort_by_latency {
            return;
        }
        let needs_probe = self.settings_page.harbor.http_backends.iter().any(|b| {
            b.enabled
                && matches!(
                    self.http_backend_status.get(&b.id),
                    None | Some(HttpBackendStatus::Untested) | Some(HttpBackendStatus::Testing)
                )
        });
        if needs_probe {
            self.ping_http_backends_on_home();
        } else if self.sort_http_backends_by_latency() {
            let _ = self
                .store
                .save_harbor_settings(&self.settings_page.harbor);
        }
    }

    pub(crate) fn test_http_backend_async(
        &mut self,
        backend_id: String,
        url: String,
        ctx: &egui::Context,
    ) {
        self.http_backend_status
            .insert(backend_id.clone(), HttpBackendStatus::Testing);
        let Some(engine) = self.engine.clone() else {
            self.http_backend_status.insert(
                backend_id,
                HttpBackendStatus::Offline {
                    error: "Engine initializing".to_string(),
                },
            );
            ctx.request_repaint();
            return;
        };
        let tx = self.tx.clone();
        let ctx_p = ctx.clone();
        self.runtime.spawn(async move {
            let result = engine.test_http_backend(&url).await;
            let _ = tx.send(EngineEvent::HttpBackendProbed { backend_id, result });
            ctx_p.request_repaint();
        });
    }

    fn mark_http_backend_offline_for_source(&mut self, src: &StreamSource) {
        if let Some(backend_id) =
            match_http_backend_id_for_source(&self.settings_page.harbor.http_backends, src)
        {
            self.http_backend_status.insert(
                backend_id,
                HttpBackendStatus::Offline {
                    error: "Stream failed — failed over".to_string(),
                },
            );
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
        self.hidden_rev = self.hidden_rev.wrapping_add(1);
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
            self.feed_rev = self.feed_rev.wrapping_add(1);
        }
        self.trigger_personalization_refresh();
    }

    /// Returns the normalized active surface theme key (`"pure_black"`, `"cinema_obsidian"`,
    /// or `"graphite_slate"`).
    #[allow(dead_code)]
    pub fn surface_theme_key(&self) -> &str {
        crate::theme::normalize_surface_theme(&self.settings_page.harbor.surface_theme)
    }

    /// Returns the localized/human-readable local regional series rail title (e.g. `"Indonesian Series"`)
    /// when a non-standalone (`KR`/`JP`) country code is active for the session.
    #[allow(dead_code)]
    pub fn local_series_label(&self) -> Option<String> {
        let code = self.detected_country_code.as_deref()?;
        if velvet_core::country::is_standalone_region(code) {
            return None;
        }
        velvet_core::country::country_code_to_series_label(code)
    }

    /// Returns the current revision tuple `(feed_rev, hidden_rev, history_rev)` backing the Home rail cache.
    #[allow(dead_code)]
    pub fn home_rail_cache_key(&self) -> (u64, u64, u64) {
        (self.feed_rev, self.hidden_rev, self.history_rev)
    }

    #[allow(dead_code)]
    pub fn invalidate_home_rail_cache(&mut self) {
        self.feed_rev = self.feed_rev.wrapping_add(1);
        self.home_rail_cache.clear();
    }

    /// Memoizes a Home rail's filtered/personalized `Vec<MediaItem>` under `(feed_rev, hidden_rev, history_rev)`
    /// so `ui/home.rs` avoids re-cloning and re-filtering every frame.
    #[allow(dead_code)]
    pub fn cached_home_rail<F>(&mut self, rail_id: &str, build: F) -> Arc<Vec<MediaItem>>
    where
        F: FnOnce(&Self) -> Vec<MediaItem>,
    {
        let key = self.home_rail_cache_key();
        if self.home_rail_cache_key != key {
            self.home_rail_cache.clear();
            self.home_rail_cache_key = key;
        }
        if let Some(hit) = self.home_rail_cache.get(rail_id) {
            return Arc::clone(hit);
        }
        let built = Arc::new(build(self));
        self.home_rail_cache
            .insert(rail_id.to_owned(), Arc::clone(&built));
        built
    }

    fn spawn_country_resolution(&self, engine: Arc<VelvetEngine>, harbor: velvet_core::models::HarborSettings, ctx: &egui::Context) {
        let tx = self.tx.clone();
        let ctx_c = ctx.clone();
        let sem = self.launch_refresh_sem.clone();
        self.runtime.spawn(async move {
            let _permit = sem.acquire().await.ok();
            let code = engine.resolve_effective_country_code(&harbor).await;
            let local_series = if let Some(ref c) = code
                && !velvet_core::country::is_standalone_region(c)
            {
                engine
                    .tmdb
                    .fetch_local_country_series(c, 1)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let _ = tx.send(EngineEvent::CountryResolved { code, local_series });
            ctx_c.request_repaint();
        });
    }

    fn build_taste_and_history_for_rows(
        store: &velvet_core::store::VelvetStore,
        profile_id: i64,
        extra_items: &[&MediaItem],
        now_unix_secs: u64,
    ) -> (
        velvet_core::reco::ProfileTaste,
        HashMap<u64, f64>,
        HashMap<velvet_core::reco::MediaKey, velvet_core::models::ItemFeatures>,
        HashSet<velvet_core::reco::MediaKey>,
    ) {
        let signals = store.list_signals(profile_id, 600).unwrap_or_default();
        let history = store.get_history(profile_id).unwrap_or_default();
        let history_refs: Vec<&MediaItem> = history.iter().map(|h| &h.item).collect();
        let history_genres = velvet_core::reco::watch_history_genre_weights(&history_refs);
        let mut watch_history_keys: HashSet<velvet_core::reco::MediaKey> = HashSet::new();

        let mut features_by_key: HashMap<velvet_core::reco::MediaKey, velvet_core::models::ItemFeatures> =
            HashMap::new();
        let mut doc_keys: Vec<velvet_core::reco::MediaKey> = Vec::new();
        let mut docs: Vec<Vec<String>> = Vec::new();

        for h in &history {
            let key = (h.item.media_type.clone(), h.item.id);
            watch_history_keys.insert(key.clone());
            if let Ok(Some(f)) = store.get_cached_item_features(&h.item.media_type, h.item.id) {
                features_by_key.insert(key.clone(), f);
            }
            let toks = velvet_core::reco::extract_item_tokens(&h.item, features_by_key.get(&key));
            doc_keys.push(key);
            docs.push(toks);
        }
        for item in extra_items {
            let key = (item.media_type.clone(), item.id);
            if let Ok(Some(f)) = store.get_cached_item_features(&item.media_type, item.id) {
                features_by_key.insert(key.clone(), f);
            }
            let toks = velvet_core::reco::extract_item_tokens(item, features_by_key.get(&key));
            doc_keys.push(key);
            docs.push(toks);
        }
        for ev in signals.iter().take(60) {
            let key = (ev.media_type.clone(), ev.media_id);
            if !features_by_key.contains_key(&key)
                && let Ok(Some(f)) = store.get_cached_item_features(&ev.media_type, ev.media_id)
            {
                let stub = MediaItem {
                    id: ev.media_id,
                    media_type: ev.media_type.clone(),
                    title: String::new(),
                    overview: String::new(),
                    poster_url: None,
                    backdrop_url: None,
                    rating: 0.0,
                    vote_count: 0,
                    imdb_rating: None,
                    imdb_votes: None,
                    certification: None,
                    year: None,
                    release_date: None,
                    genre_ids: f.genre_ids.clone(),
                };
                features_by_key.insert(key.clone(), f);
                let toks = velvet_core::reco::extract_item_tokens(&stub, features_by_key.get(&key));
                doc_keys.push(key);
                docs.push(toks);
            }
        }

        let idf = velvet_core::reco::compute_idf(&docs);
        let mut vectors_by_key = HashMap::new();
        for (key, toks) in doc_keys.into_iter().zip(docs) {
            vectors_by_key.insert(key, velvet_core::reco::build_item_vector(&toks, &idf));
        }

        let mut taste = velvet_core::reco::build_profile_taste(
            &signals,
            &vectors_by_key,
            &features_by_key,
            now_unix_secs,
        );
        if taste.genre_affinities.is_empty() {
            taste.genre_affinities = history_genres.clone();
        }
        (taste, history_genres, features_by_key, watch_history_keys)
    }

    #[allow(dead_code)]
    pub fn order_home_discovery_rails_for_profile(&self, rails: Vec<HomeRow>) -> Vec<HomeRow> {
        let Some(pid) = self.store.active_profile_id else {
            return rails;
        };
        let now_unix_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let local_hour = ((now_unix_secs / 3600) % 24) as u8;
        let pool: Vec<&MediaItem> = rails.iter().flat_map(|r| r.items.iter()).collect();
        let (taste, history_genres, _, _) =
            Self::build_taste_and_history_for_rows(&self.store.store, pid, &pool, now_unix_secs);
        velvet_core::reco::order_home_discovery_rails(rails, &taste, &history_genres, local_hour)
    }

    #[allow(dead_code)]
    pub fn rank_because_you_watched_items(
        &self,
        seed_item: &MediaItem,
        candidates: &[MediaItem],
        limit: usize,
    ) -> Vec<MediaItem> {
        let Some(pid) = self.store.active_profile_id else {
            return candidates.iter().take(limit).cloned().collect();
        };
        let now_unix_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut pool: Vec<&MediaItem> = Vec::with_capacity(candidates.len() + 1);
        pool.push(seed_item);
        pool.extend(candidates.iter());
        let (taste, _, features_by_key, watch_history_keys) =
            Self::build_taste_and_history_for_rows(&self.store.store, pid, &pool, now_unix_secs);
        let seed_key = (seed_item.media_type.clone(), seed_item.id);
        velvet_core::reco::rank_because_you_watched_candidates(
            seed_item,
            features_by_key.get(&seed_key),
            candidates,
            &features_by_key,
            &taste,
            &watch_history_keys,
            &self.hidden_keys,
            limit,
        )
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
        let hidden_keys = self.hidden_keys.clone();
        let sem = self.launch_refresh_sem.clone();
        let now_unix_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let local_hour: u8 = ((now_unix_secs / 3600) % 24) as u8;
        self.runtime.spawn(async move {
            let _permit = sem.acquire().await.ok();
            match engine
                .build_personalized_home(Some(&store), &profile, &base_feed, local_hour)
                .await
            {
                Ok(mut feed) => {
                    let history = store.get_history(profile_id).unwrap_or_default();
                    let row_pool: Vec<&MediaItem> =
                        feed.rows.iter().flat_map(|r| r.items.iter()).collect();
                    let (taste, history_genres, features_by_key, watch_history_keys) =
                        Self::build_taste_and_history_for_rows(
                            &store,
                            profile_id,
                            &row_pool,
                            now_unix_secs,
                        );
                    for row in &mut feed.rows {
                        if row.kind == velvet_core::models::HomeRowKind::BecauseYouWatched {
                            let seed_title = row
                                .title
                                .strip_prefix("Because you watched ")
                                .or_else(|| row.title.strip_prefix("Because You Watched "));
                            if let Some(seed) = seed_title
                                .and_then(|t| {
                                    history.iter().map(|h| &h.item).find(|m| m.title == t)
                                })
                                .or_else(|| history.first().map(|h| &h.item))
                            {
                                let seed_key = (seed.media_type.clone(), seed.id);
                                let ranked = velvet_core::reco::rank_because_you_watched_candidates(
                                    seed,
                                    features_by_key.get(&seed_key),
                                    &row.items,
                                    &features_by_key,
                                    &taste,
                                    &watch_history_keys,
                                    &hidden_keys,
                                    row.items.len().max(12),
                                );
                                if !ranked.is_empty() {
                                    row.items = ranked;
                                }
                            }
                        }
                    }
                    feed.rows = velvet_core::reco::order_home_discovery_rails(
                        feed.rows,
                        &taste,
                        &history_genres,
                        local_hour,
                    );
                    let _ = tx.send(EngineEvent::PersonalizedHomeLoaded { profile_id, feed });
                    ctx.request_repaint();
                }
                Err(e) => {
                    warn!(profile_id, error = %e, "Failed to build personalized home feed");
                }
            }
        });
    }

    fn seed_onboarding_catalog(&self) -> Vec<MediaItem> {
        let mut out = Vec::with_capacity(64);
        let mut seen: HashSet<(String, u64)> = HashSet::new();
        let Some(feed) = self.home_feed.as_ref() else {
            return out;
        };
        let pools: &[&[MediaItem]] = &[
            &feed.trending_all,
            &feed.popular_movies,
            &feed.popular_tv,
            &feed.trending_movies,
            &feed.trending_tv,
            &feed.top_rated_movies,
            &feed.top_rated_tv,
            &feed.action_movies,
            &feed.scifi_movies,
            &feed.comedy_movies,
            &feed.drama_crime_movies,
            &feed.horror_mystery_movies,
            &feed.anime_movies,
        ];
        for pool in pools {
            for item in *pool {
                if item.poster_url.is_none() {
                    continue;
                }
                if seen.insert((item.media_type.clone(), item.id)) {
                    out.push(item.clone());
                }
            }
        }
        out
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

    fn fetch_onboarding_discover_page(
        &self,
        profile_id: i64,
        req: ui::onboarding::OnboardingFetchRequest,
        ctx: &egui::Context,
    ) {
        let Some(engine) = self.engine.clone() else {
            let _ = self
                .tx
                .send(EngineEvent::OnboardingDiscoverError { profile_id });
            return;
        };
        let maturity = self.store.active_maturity();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let (origin_country, without_genres) =
            ui::browse::region_discover_params(req.region.as_ref());
        self.runtime.spawn(async move {
            match engine
                .discover_browse_page(
                    req.media_type.as_tmdb_str(),
                    req.genre_id,
                    origin_country.as_deref(),
                    without_genres.as_deref(),
                    req.page,
                    Some(req.sort_by),
                    maturity,
                )
                .await
            {
                Ok(items) => {
                    let _ = tx.send(EngineEvent::OnboardingDiscoverLoaded {
                        profile_id,
                        media_type: req.media_type,
                        genre_id: req.genre_id,
                        region: req.region,
                        sort_by: req.sort_by,
                        page: req.page,
                        items,
                    });
                }
                Err(e) => {
                    warn!(profile_id, error = %e, "Failed to fetch onboarding discover page");
                    let _ = tx.send(EngineEvent::OnboardingDiscoverError { profile_id });
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn open_settings(&mut self) {
        self.stop_hover_preview_trailer();
        self.hover_preview.clear();
        if self.screen != Screen::Settings {
            self.settings_return_screen = self.screen;
        }
        self.screen = Screen::Settings;
        self.cache_usage = None;
        let ctx = self.egui_ctx.clone();
        self.refresh_cache_usage(&ctx);
    }

    pub fn close_settings(&mut self) {
        let target = if self.settings_return_screen == Screen::Settings {
            Screen::Home
        } else {
            self.settings_return_screen
        };
        self.screen = target;
        if target == Screen::Detail {
            if let Some(d) = self.detail.as_mut() {
                d.trailer_dwell_started_at = Instant::now();
            }
            self.egui_ctx.request_repaint();
        }
    }

    pub fn accent_color(&self) -> egui::Color32 {
        crate::theme::accent_color_or_default(&self.settings_page.harbor.accent_color_hex)
    }

    fn active_shader_context(&self) -> (bool, u32) {
        if let Some(p) = self.player.as_ref() {
            let is_anime = infer_is_anime(&p.item, self.detail.as_ref());
            let height_px = stream_quality_height_px(&p.active_source.quality);
            (is_anime, height_px)
        } else {
            (false, 1080)
        }
    }

    pub fn app_language(&self) -> &str {
        &self.settings_page.harbor.app_language
    }

    fn cleanup_watched_stream_cache(&self, info_hash: &str) {
        let needle = info_hash.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return;
        }
        let streams_dir = self.store.settings.effective_cache_root().join("streams");
        self.runtime.spawn_blocking(move || {
            // Give the torrent engine a brief window to release file handles after stop_stream.
            std::thread::sleep(Duration::from_millis(450));
            let Ok(entries) = std::fs::read_dir(&streams_dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if name.contains(&needle) {
                    let res = if path.is_dir() {
                        std::fs::remove_dir_all(&path)
                    } else {
                        std::fs::remove_file(&path)
                    };
                    if let Err(e) = res {
                        warn!(path = %path.display(), error = %e, "delete_after_watch cleanup failed");
                    } else {
                        info!(path = %path.display(), "delete_after_watch removed finished stream cache");
                    }
                }
            }
        });
    }

    pub fn downloads_active_count(&self) -> usize {
        self.downloads
            .iter()
            .filter(|d| d.status.is_active())
            .count()
    }

    pub fn download_for_movie(&self, tmdb_id: u64) -> Option<&DownloadRecord> {
        self.downloads.iter().find(|d| {
            d.tmdb_id == tmdb_id
                && d.season.is_none()
                && d.episode.is_none()
                && d.media_type == "movie"
        })
    }

    pub fn download_for_episode(
        &self,
        tmdb_id: u64,
        season: u32,
        episode: u32,
    ) -> Option<&DownloadRecord> {
        self.downloads.iter().find(|d| {
            d.tmdb_id == tmdb_id
                && d.media_type != "movie"
                && d.season == Some(season)
                && d.episode == Some(episode)
        })
    }

    pub fn open_downloads_tab(&mut self) {
        self.screen = Screen::Home;
        if self.nav_tab != NavTab::Downloads {
            self.downloads_view = DownloadsView::Library;
        }
        self.nav_tab = NavTab::Downloads;
        self.nav_tab_changed_at = Instant::now();
        self.download_modal = None;
    }

    pub fn is_season_fully_downloaded(
        &self,
        tmdb_id: u64,
        season: u32,
        total_episodes: usize,
    ) -> bool {
        if total_episodes == 0 {
            return false;
        }
        let downloaded: HashSet<u32> = self
            .downloads
            .iter()
            .filter(|d| {
                d.tmdb_id == tmdb_id
                    && d.media_type != "movie"
                    && d.season == Some(season)
                    && d.status == DownloadStatus::Completed
                    && !d.file_missing
            })
            .filter_map(|d| d.episode)
            .collect();
        downloaded.len() >= total_episodes
    }

    pub fn delete_season_downloads(&mut self, tmdb_id: u64, season: u32) {
        let ids: Vec<String> = self
            .downloads
            .iter()
            .filter(|d| d.tmdb_id == tmdb_id && d.media_type != "movie" && d.season == Some(season))
            .map(|d| d.id.clone())
            .collect();
        if ids.is_empty() {
            return;
        }
        if let Some(mgr) = self.download_manager.clone() {
            self.runtime.spawn(async move {
                for id in ids {
                    let _ = mgr.remove_download(&id, true).await;
                }
            });
        }
    }

    pub fn reveal_first_season_download(&self, tmdb_id: u64, season: u32) {
        if let Some(path) = self
            .downloads
            .iter()
            .filter(|d| {
                d.tmdb_id == tmdb_id
                    && d.media_type != "movie"
                    && d.season == Some(season)
                    && d.status == DownloadStatus::Completed
                    && !d.file_missing
            })
            .min_by_key(|d| d.episode.unwrap_or(u32::MAX))
            .and_then(|d| d.final_path.as_deref())
        {
            self.reveal_download_file(std::path::Path::new(path));
        } else {
            self.open_download_folder();
        }
    }

    fn is_http_art_url(raw: &str) -> bool {
        raw.starts_with("http://") || raw.starts_with("https://")
    }

    pub(crate) fn resolve_media_artwork_for_id(
        &self,
        media_type: &str,
        tmdb_id: u64,
        fallback_poster: Option<&str>,
        fallback_backdrop: Option<&str>,
    ) -> (Option<String>, Option<String>) {
        let mut poster: Option<String> = fallback_poster
            .filter(|s| Self::is_http_art_url(s))
            .map(str::to_owned);
        let mut backdrop: Option<String> = fallback_backdrop
            .filter(|s| Self::is_http_art_url(s))
            .map(str::to_owned);

        let api_mt = if media_type == "movie" { "movie" } else { "tv" };
        let merge_from = |poster: &mut Option<String>,
                          backdrop: &mut Option<String>,
                          m: &MediaItem| {
            if poster.is_none() {
                *poster = m
                    .poster_url
                    .as_deref()
                    .filter(|s| Self::is_http_art_url(s))
                    .map(str::to_owned);
            }
            if backdrop.is_none() {
                *backdrop = m
                    .backdrop_url
                    .as_deref()
                    .filter(|s| Self::is_http_art_url(s))
                    .map(str::to_owned);
            }
        };

        if let Some(h) = self
            .store
            .history
            .iter()
            .find(|h| h.item.id == tmdb_id && h.item.media_type == api_mt)
        {
            merge_from(&mut poster, &mut backdrop, &h.item);
        }
        if (poster.is_none() || backdrop.is_none())
            && let Some(w) = self
                .store
                .watchlist
                .iter()
                .find(|w| w.id == tmdb_id && w.media_type == api_mt)
        {
            merge_from(&mut poster, &mut backdrop, w);
        }
        if (poster.is_none() || backdrop.is_none())
            && let Some(d) = self.detail.as_ref().filter(|d| d.stub.id == tmdb_id)
        {
            merge_from(&mut poster, &mut backdrop, &d.stub);
            if let Some(det) = d.detail.as_ref() {
                if poster.is_none() {
                    poster = det
                        .poster_url
                        .as_deref()
                        .filter(|s| Self::is_http_art_url(s))
                        .map(str::to_owned);
                }
                if backdrop.is_none() {
                    backdrop = det
                        .backdrop_url
                        .as_deref()
                        .filter(|s| Self::is_http_art_url(s))
                        .map(str::to_owned);
                }
            }
        }
        if (poster.is_none() || backdrop.is_none())
            && let Some(it) = self
                .anime_grid_items
                .iter()
                .find(|m| m.id == tmdb_id && m.media_type == api_mt)
        {
            merge_from(&mut poster, &mut backdrop, it);
        }
        if (poster.is_none() || backdrop.is_none())
            && let Some(feed) = self.home_feed.as_ref().or(self.raw_home_feed.as_ref())
        {
            let all_iters = feed
                .hero
                .iter()
                .chain(feed.featured.iter())
                .chain(feed.trending_all.iter())
                .chain(feed.trending_movies.iter())
                .chain(feed.trending_tv.iter())
                .chain(feed.popular_movies.iter())
                .chain(feed.popular_tv.iter())
                .chain(feed.top_rated_movies.iter())
                .chain(feed.top_rated_tv.iter());
            if let Some(it) = all_iters
                .into_iter()
                .find(|m| m.id == tmdb_id && m.media_type == api_mt)
            {
                merge_from(&mut poster, &mut backdrop, it);
            }
        }
        (poster, backdrop)
    }

    pub fn download_record_to_media_item(&self, record: &DownloadRecord) -> MediaItem {
        let (poster_url, backdrop_url) = self.resolve_media_artwork_for_id(
            &record.media_type,
            record.tmdb_id,
            record.poster_path.as_deref(),
            record.still_path.as_deref(),
        );
        MediaItem {
            id: record.tmdb_id,
            media_type: if record.media_type == "movie" {
                "movie".to_owned()
            } else {
                "tv".to_owned()
            },
            title: record.title.clone(),
            overview: String::new(),
            poster_url,
            backdrop_url,
            release_date: record.year.map(|y| y.to_string()),
            year: record.year.map(|y| y.to_string()),
            rating: 0.0,
            imdb_rating: None,
            imdb_votes: None,
            vote_count: 0,
            genre_ids: Vec::new(),
            certification: None,
        }
    }

    pub fn offline_library_items(&self) -> Vec<MediaItem> {
        let mut seen: HashSet<(String, u64)> = HashSet::new();
        let mut items = Vec::new();
        for rec in &self.downloads {
            if rec.status != DownloadStatus::Completed {
                continue;
            }
            let api_mt = if rec.media_type == "movie" {
                "movie".to_owned()
            } else {
                "tv".to_owned()
            };
            if seen.insert((api_mt, rec.tmdb_id)) {
                items.push(self.download_record_to_media_item(rec));
            }
        }
        items
    }

    fn modal_stream_cache_get(
        &self,
        media_type: &str,
        tmdb_id: u64,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Option<Vec<StreamSource>> {
        let key = (media_type.to_owned(), tmdb_id, season, episode);
        let (cached_at, streams) = self.modal_stream_cache.get(&key)?;
        if cached_at.elapsed() <= Duration::from_secs(300) && !streams.is_empty() {
            Some(streams.clone())
        } else {
            None
        }
    }

    fn modal_stream_cache_put(
        &mut self,
        media_type: &str,
        tmdb_id: u64,
        season: Option<u32>,
        episode: Option<u32>,
        streams: Vec<StreamSource>,
    ) {
        if streams.is_empty() {
            return;
        }
        let key = (media_type.to_owned(), tmdb_id, season, episode);
        self.modal_stream_cache.insert(key, (Instant::now(), streams));
    }

    pub fn open_download_folder(&self) {
        let root = crate::storage::effective_download_root(&self.settings_page.harbor);
        crate::storage::open_folder_in_os(&root);
    }

    pub fn reveal_download_file(&self, path: &std::path::Path) {
        crate::storage::reveal_file_in_os(path);
    }

    fn apply_download_event(&mut self, ev: DownloadEvent) {
        match ev {
            DownloadEvent::Added(rec) => {
                if let Some(existing) = self.downloads.iter_mut().find(|d| d.id == rec.id) {
                    *existing = rec;
                } else {
                    self.downloads.insert(0, rec);
                }
            }
            DownloadEvent::Progress(prog) => {
                if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == prog.id) {
                    rec.downloaded_bytes = prog.downloaded_bytes;
                    if prog.total_bytes.is_some() {
                        rec.total_bytes = prog.total_bytes;
                    }
                    rec.speed_bps = prog.speed_bps;
                    rec.eta_secs = prog.eta_secs;
                }
            }
            DownloadEvent::Completed(rec) => {
                if let Some(existing) = self.downloads.iter_mut().find(|d| d.id == rec.id) {
                    *existing = rec;
                } else {
                    self.downloads.insert(0, rec);
                }
            }
            DownloadEvent::Failed { id, error } => {
                if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == id) {
                    rec.status = DownloadStatus::Failed;
                    rec.error_message = Some(error);
                    rec.speed_bps = 0;
                    rec.eta_secs = None;
                }
            }
            DownloadEvent::StateChanged { id, status, error } => {
                if let Some(rec) = self.downloads.iter_mut().find(|d| d.id == id) {
                    rec.status = status;
                    rec.error_message = error;
                    if status != DownloadStatus::Downloading {
                        rec.speed_bps = 0;
                        rec.eta_secs = None;
                    }
                }
            }
            DownloadEvent::Removed { id } => {
                self.downloads.retain(|d| d.id != id);
            }
        }
    }

    pub fn pick_download_folder(&mut self, ctx: &egui::Context) {
        if self.download_dir_picking {
            return;
        }
        self.download_dir_picking = true;
        let current = crate::storage::effective_download_root(&self.settings_page.harbor);
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        #[cfg(not(target_os = "android"))]
        std::thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new().set_title("Choose Velvet Downloads Folder");
            if current.exists() {
                dlg = dlg.set_directory(&current);
            }
            let picked = dlg.pick_folder();
            let _ = tx.send(EngineEvent::DownloadFolderPicked(picked));
            ctx.request_repaint();
        });
        #[cfg(target_os = "android")]
        {
            let _ = (current, tx, ctx);
            self.download_dir_picking = false;
        }
    }

    pub fn apply_download_root(&mut self, new_root: PathBuf, ctx: &egui::Context) {
        let default_root = velvet_core::downloads::default_download_root();
        let stored_val = if new_root == default_root {
            None
        } else {
            Some(new_root.to_string_lossy().into_owned())
        };
        let mut harbor = self.settings_page.harbor.clone();
        harbor.download_dir = stored_val.clone();
        let sanitized = harbor.sanitized();
        if let Err(e) = self.store.save_harbor_settings(&sanitized) {
            warn!(error = %e, "Failed saving download_dir in HarborSettings");
        }
        self.settings_page.harbor.download_dir = stored_val;
        self.settings_page.sync_from_harbor(sanitized);
        if let Some(mgr) = self.download_manager.clone() {
            let tx = self.tx.clone();
            let ctx_dl = ctx.clone();
            self.runtime.spawn(async move {
                let paused = mgr.pause_all().await.unwrap_or(0);
                let _ = std::fs::create_dir_all(&new_root);
                mgr.set_root(new_root.clone());
                let records = mgr.verify_completed_files().await;
                let _ = tx.send(EngineEvent::DownloadsSynced(records));
                let msg = if paused > 0 {
                    format!(
                        "Paused {paused} active download(s) and switched folder to {}",
                        new_root.display()
                    )
                } else {
                    format!("Downloads folder set to {}", new_root.display())
                };
                let _ = tx.send(EngineEvent::DownloadNotice {
                    message: msg,
                    is_error: false,
                });
                ctx_dl.request_repaint();
            });
        }
    }

    fn effective_download_media_type(&self, item: &MediaItem) -> &'static str {
        if infer_is_anime(item, self.detail.as_ref().filter(|d| d.stub.id == item.id)) {
            "anime"
        } else {
            normalize_download_media_type(&item.media_type)
        }
    }

    fn preferred_download_sub_langs(&self) -> Vec<String> {
        let mut langs = Vec::new();
        if let Some(l) = self.store.settings.last_subtitle_lang.as_deref()
            && !l.trim().is_empty()
        {
            langs.push(l.trim().to_ascii_lowercase());
        }
        let app_lang = self.app_language().trim().to_ascii_lowercase();
        if !app_lang.is_empty() && !langs.iter().any(|l| l == &app_lang) {
            langs.push(app_lang);
        }
        if !langs.iter().any(|l| l == "en") {
            langs.push("en".to_owned());
        }
        langs
    }

    fn spawn_modal_sources_fetch(
        &self,
        item: MediaItem,
        imdb_id: Option<String>,
        media_type_api: &'static str,
        season: Option<u32>,
        episode: Option<u32>,
        ctx: &egui::Context,
    ) {
        let Some(engine) = self.engine.clone() else {
            let _ = self.tx.send(EngineEvent::DownloadModalSourcesLoaded {
                tmdb_id: item.id,
                season,
                episode,
                streams: Vec::new(),
            });
            return;
        };
        let pref_audio = self.store.effective_audio_lang(media_type_api, item.id);
        let source_health = self.store.list_source_health_scores();
        let debrid_cfg = self.store.debrid_config();
        let harbor_settings = self.settings_page.harbor.clone();
        let tx = self.tx.clone();
        let ctx_dl = ctx.clone();
        self.runtime.spawn(async move {
            let resolved_imdb = match imdb_id {
                Some(id) if !id.trim().is_empty() => Some(id),
                _ => engine
                    .get_media_detail(media_type_api, item.id)
                    .await
                    .ok()
                    .and_then(|dt| dt.imdb_id),
            };
            let streams = if let Some(imdb) = resolved_imdb {
                engine
                    .resolve_streams_fast_for_modal(
                        &harbor_settings,
                        media_type_api,
                        &imdb,
                        season,
                        episode,
                        pref_audio.as_deref(),
                        &source_health,
                        debrid_cfg.as_ref(),
                        Some((&item.title, item.year.as_deref(), Some(item.id))),
                    )
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            let _ = tx.send(EngineEvent::DownloadModalSourcesLoaded {
                tmdb_id: item.id,
                season,
                episode,
                streams,
            });
            ctx_dl.request_repaint();
        });
    }

    pub fn open_download_modal_movie(
        &mut self,
        item: &MediaItem,
        existing_streams: &[StreamSource],
        ctx: &egui::Context,
    ) {
        let root = crate::storage::effective_download_root(&self.settings_page.harbor);
        let free_bytes = velvet_core::cache::available_disk_space_bytes(&root).ok();
        let imdb_id = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id)
            .and_then(|d| d.detail.as_ref())
            .and_then(|dt| dt.imdb_id.clone());
        let preloaded = if !existing_streams.is_empty() {
            existing_streams.to_vec()
        } else if let Some(ds) = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id && !d.streams.is_empty())
            .map(|d| d.streams.clone())
        {
            ds
        } else if let Some(ps) = self
            .player
            .as_ref()
            .filter(|p| {
                p.item.id == item.id
                    && !p.is_offline
                    && p.episode.is_none()
                    && !p.available_sources.is_empty()
            })
            .map(|p| p.available_sources.clone())
        {
            ps
        } else {
            self.modal_stream_cache_get("movie", item.id, None, None)
                .unwrap_or_default()
        };
        let modal = ui::downloads::DownloadModalState::for_movie(
            item,
            "movie",
            imdb_id.clone(),
            preloaded,
            self.store.settings.preferred_quality,
            free_bytes,
        );
        let need_fetch = modal.loading_sources;
        self.download_modal = Some(modal);
        if need_fetch {
            self.spawn_modal_sources_fetch(item.clone(), imdb_id, "movie", None, None, ctx);
        }
    }

    pub fn open_download_modal_episode(
        &mut self,
        item: &MediaItem,
        season: u32,
        ep: &EpisodeItem,
        existing_streams: &[StreamSource],
        ctx: &egui::Context,
    ) {
        let root = crate::storage::effective_download_root(&self.settings_page.harbor);
        let free_bytes = velvet_core::cache::available_disk_space_bytes(&root).ok();
        let media_type = self.effective_download_media_type(item);
        let imdb_id = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id)
            .and_then(|d| d.detail.as_ref())
            .and_then(|dt| dt.imdb_id.clone());
        let preloaded = if !existing_streams.is_empty() {
            existing_streams.to_vec()
        } else if let Some(ds) = self
            .detail
            .as_ref()
            .filter(|d| {
                d.stub.id == item.id
                    && !d.streams.is_empty()
                    && d.selected_episode
                        .as_ref()
                        .is_some_and(|se| {
                            se.season_number == season && se.episode_number == ep.episode_number
                        })
            })
            .map(|d| d.streams.clone())
        {
            ds
        } else if let Some(ps) = self
            .player
            .as_ref()
            .filter(|p| {
                p.item.id == item.id
                    && !p.is_offline
                    && !p.available_sources.is_empty()
                    && p.episode.as_ref().is_some_and(|pe| {
                        pe.season_number == season && pe.episode_number == ep.episode_number
                    })
            })
            .map(|p| p.available_sources.clone())
        {
            ps
        } else {
            self.modal_stream_cache_get("tv", item.id, Some(season), Some(ep.episode_number))
                .unwrap_or_default()
        };
        let modal = ui::downloads::DownloadModalState::for_episode(
            item,
            media_type,
            imdb_id.clone(),
            season,
            ep,
            preloaded,
            self.store.settings.preferred_quality,
            free_bytes,
        );
        let need_fetch = modal.loading_sources;
        self.download_modal = Some(modal);
        if need_fetch {
            self.spawn_modal_sources_fetch(
                item.clone(),
                imdb_id,
                "tv",
                Some(season),
                Some(ep.episode_number),
                ctx,
            );
        }
    }

    pub fn open_download_modal_season(
        &mut self,
        item: &MediaItem,
        season: u32,
        episodes: &[EpisodeItem],
        ctx: &egui::Context,
    ) {
        let root = crate::storage::effective_download_root(&self.settings_page.harbor);
        let free_bytes = velvet_core::cache::available_disk_space_bytes(&root).ok();
        let media_type = self.effective_download_media_type(item);
        let (imdb_id, season_list): (Option<String>, Vec<(u32, String, usize)>) = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id)
            .and_then(|d| d.detail.as_ref())
            .map(|dt| {
                let list = dt
                    .seasons
                    .iter()
                    .filter(|s| s.season_number > 0)
                    .map(|s| {
                        let name = if s.name.trim().is_empty() {
                            format!("Season {}", s.season_number)
                        } else {
                            s.name.clone()
                        };
                        (s.season_number, name, s.episode_count as usize)
                    })
                    .collect();
                (dt.imdb_id.clone(), list)
            })
            .unwrap_or((None, Vec::new()));
        let rows: Vec<ui::downloads::DownloadChecklistEpisode> = episodes
            .iter()
            .map(|ep| {
                let already = self
                    .download_for_episode(item.id, season, ep.episode_number)
                    .is_some_and(|d| d.status == DownloadStatus::Completed && !d.file_missing);
                ui::downloads::DownloadChecklistEpisode {
                    season,
                    episode: ep.episode_number,
                    title: ep.name.clone(),
                    runtime_mins: ep.runtime,
                    still_url: ep.still_url.clone(),
                    already_downloaded: already,
                    selected: !already,
                }
            })
            .collect();
        let other_seasons: Vec<u32> = season_list
            .iter()
            .map(|(n, _, _)| *n)
            .filter(|&n| n != season)
            .collect();
        let mut modal = ui::downloads::DownloadModalState::for_season(
            item,
            media_type,
            imdb_id,
            season,
            rows,
            self.store.settings.preferred_quality,
            free_bytes,
        );
        modal.active_season = season;
        modal.season_list = season_list;
        modal.loading_checklist = false;
        self.download_modal = Some(modal);

        if !other_seasons.is_empty()
            && let Some(engine) = self.engine.clone()
        {
            let completed_keys: HashSet<(u32, u32)> = self
                .downloads
                .iter()
                .filter(|d| {
                    d.tmdb_id == item.id
                        && d.media_type != "movie"
                        && d.status == DownloadStatus::Completed
                        && !d.file_missing
                })
                .filter_map(|d| Some((d.season?, d.episode?)))
                .collect();
            let tv_id = item.id;
            let tx = self.tx.clone();
            let ctx_dl = ctx.clone();
            self.runtime.spawn(async move {
                let mut set = tokio::task::JoinSet::new();
                for snum in other_seasons {
                    let eng = engine.clone();
                    set.spawn(async move {
                        let eps = eng.get_season_episodes(tv_id, snum).await.unwrap_or_default();
                        (snum, eps)
                    });
                }
                while let Some(res) = set.join_next().await {
                    if let Ok((snum, eps)) = res
                        && !eps.is_empty()
                    {
                        let batch: Vec<ui::downloads::DownloadChecklistEpisode> = eps
                            .into_iter()
                            .map(|ep| {
                                let already = completed_keys.contains(&(snum, ep.episode_number));
                                ui::downloads::DownloadChecklistEpisode {
                                    season: snum,
                                    episode: ep.episode_number,
                                    title: ep.name,
                                    runtime_mins: ep.runtime,
                                    still_url: ep.still_url,
                                    already_downloaded: already,
                                    selected: false,
                                }
                            })
                            .collect();
                        let _ = tx.send(EngineEvent::DownloadModalChecklistLoaded {
                            tmdb_id: tv_id,
                            episodes: batch,
                        });
                        ctx_dl.request_repaint();
                    }
                }
            });
        }
    }

    #[allow(dead_code)]
    pub fn open_download_modal_all_seasons(
        &mut self,
        item: &MediaItem,
        detail: &MediaDetail,
        ctx: &egui::Context,
    ) {
        let root = crate::storage::effective_download_root(&self.settings_page.harbor);
        let free_bytes = velvet_core::cache::available_disk_space_bytes(&root).ok();
        let media_type = self.effective_download_media_type(item);
        let imdb_id = detail.imdb_id.clone();
        let season_nums: Vec<u32> = detail
            .seasons
            .iter()
            .map(|s| s.season_number)
            .filter(|&n| n > 0)
            .collect();
        let completed_keys: HashSet<(u32, u32)> = self
            .downloads
            .iter()
            .filter(|d| {
                d.tmdb_id == item.id
                    && d.media_type != "movie"
                    && d.status == DownloadStatus::Completed
                    && !d.file_missing
            })
            .filter_map(|d| Some((d.season?, d.episode?)))
            .collect();
        self.download_modal = Some(ui::downloads::DownloadModalState::for_all_seasons(
            item,
            media_type,
            imdb_id,
            Vec::new(),
            self.store.settings.preferred_quality,
            free_bytes,
        ));
        if let Some(engine) = self.engine.clone() {
            let tv_id = item.id;
            let tx = self.tx.clone();
            let ctx_dl = ctx.clone();
            self.runtime.spawn(async move {
                let mut rows = Vec::new();
                for snum in season_nums {
                    if let Ok(eps) = engine.get_season_episodes(tv_id, snum).await {
                        for ep in eps {
                            let already = completed_keys.contains(&(snum, ep.episode_number));
                            rows.push(ui::downloads::DownloadChecklistEpisode {
                                season: snum,
                                episode: ep.episode_number,
                                title: ep.name,
                                runtime_mins: ep.runtime,
                                still_url: ep.still_url,
                                already_downloaded: already,
                                selected: !already,
                            });
                        }
                    }
                }
                let _ = tx.send(EngineEvent::DownloadModalChecklistLoaded {
                    tmdb_id: tv_id,
                    episodes: rows,
                });
                ctx_dl.request_repaint();
            });
        }
    }

    pub fn pause_download(&mut self, id: &str) {
        if let Some(mgr) = self.download_manager.clone() {
            let id = id.to_owned();
            self.runtime.spawn(async move {
                let _ = mgr.pause(&id).await;
            });
        }
    }

    pub fn resume_download(&mut self, id: &str) {
        if let Some(mgr) = self.download_manager.clone() {
            let id = id.to_owned();
            self.runtime.spawn(async move {
                let _ = mgr.resume(&id).await;
            });
        }
    }

    pub fn pause_all_downloads(&mut self) {
        if let Some(mgr) = self.download_manager.clone() {
            self.runtime.spawn(async move {
                let _ = mgr.pause_all().await;
            });
        }
    }

    pub fn resume_all_downloads(&mut self) {
        if let Some(mgr) = self.download_manager.clone() {
            self.runtime.spawn(async move {
                let _ = mgr.resume_all().await;
            });
        }
    }

    pub fn retry_download(&mut self, id: &str) {
        if let Some(mgr) = self.download_manager.clone() {
            let id = id.to_owned();
            self.runtime.spawn(async move {
                let _ = mgr.retry(&id).await;
            });
        }
    }

    pub fn delete_download(&mut self, id: &str, delete_files: bool) {
        if let Some(mgr) = self.download_manager.clone() {
            let id = id.to_owned();
            self.runtime.spawn(async move {
                let _ = mgr.remove_download(&id, delete_files).await;
            });
        }
    }

    #[allow(dead_code)]
    pub fn redownload_record(&mut self, record: &DownloadRecord, ctx: &egui::Context) {
        let item = self.download_record_to_media_item(record);
        if let (Some(s), Some(e)) = (record.season, record.episode) {
            let ep = EpisodeItem {
                episode_number: e,
                season_number: s,
                name: record
                    .episode_title
                    .clone()
                    .unwrap_or_else(|| format!("Episode {e}")),
                overview: String::new(),
                still_url: record.still_path.clone(),
                air_date: None,
                runtime: None,
                rating: 0.0,
            };
            self.open_download_modal_episode(&item, s, &ep, &[], ctx);
        } else {
            self.open_download_modal_movie(&item, &[], ctx);
        }
    }

    fn guess_container_ext(url: Option<&str>, filename: Option<&str>) -> Option<String> {
        let candidate = filename
            .filter(|s| !s.trim().is_empty())
            .or_else(|| url.and_then(|u| u.split('?').next()));
        let ext = candidate?.rsplit('.').next()?.trim().to_ascii_lowercase();
        match ext.as_str() {
            "mkv" | "mp4" | "webm" | "avi" | "mov" | "ts" => Some(ext),
            _ => None,
        }
    }

    pub fn enqueue_download_from_modal(
        &mut self,
        modal: ui::downloads::DownloadModalState,
        ctx: &egui::Context,
    ) {
        let Some(mgr) = self.download_manager.clone() else {
            return;
        };
        // Persist the currently loaded MediaDetail & season episodes for offline viewing.
        if let Some(d) = self.detail.as_ref()
            && d.stub.id == modal.tmdb_id
        {
            if let Some(ref det) = d.detail {
                save_offline_detail_cache(det);
            }
            if !d.episodes.is_empty() {
                save_offline_season_cache(modal.tmdb_id, d.selected_season, &d.episodes);
            }
        }
        let auto_subtitles = self.settings_page.harbor.download_auto_subtitles;
        let preferred_sub_langs = self.preferred_download_sub_langs();
        let tx = self.tx.clone();
        let ctx_dl = ctx.clone();

        if !modal.is_batch_mode() {
            let Some(src) = modal.selected_source().cloned() else {
                return;
            };
            let engine = self.engine.clone();
            let debrid_cfg = self.store.debrid_config();
            let media_type = modal.media_type.clone();
            let tmdb_id = modal.tmdb_id;
            let imdb_id = modal.imdb_id.clone();
            let title = modal.title.clone();
            let year = modal.year;
            let season = modal.season;
            let episode = modal.episode;
            let episode_title = modal.episode_title.clone();
            let poster_url = modal.poster_url.clone();
            let still_url = modal.still_url.clone();
            self.runtime.spawn(async move {
                let kind = ui::downloads::source_download_kind(&src);
                let mut source_url = src.direct_url.clone();
                let http_headers = src.http_headers.clone();
                if kind == DownloadKind::Debrid
                    && source_url.is_none()
                    && let (Some(eng), Some(cfg)) = (engine.as_ref(), debrid_cfg.as_ref())
                    && let Ok(resolved) = eng.resolve_debrid_stream(cfg, &src).await
                {
                    source_url = Some(resolved.direct_url);
                }
                let container_ext = Self::guess_container_ext(
                    source_url.as_deref(),
                    src.filename.as_deref(),
                );
                let req = DownloadRequest {
                    tmdb_id,
                    imdb_id,
                    media_type,
                    title,
                    year,
                    season,
                    episode,
                    episode_title,
                    source_kind: kind,
                    quality: src.quality.clone(),
                    codec: src.codec.clone(),
                    hdr: src.hdr.clone(),
                    audio: src.audio.clone(),
                    provider: src.provider.clone(),
                    release_label: src.filename.clone().or_else(|| Some(src.title.clone())),
                    source_url,
                    http_headers,
                    info_hash: (!src.info_hash.trim().is_empty()).then(|| src.info_hash.clone()),
                    file_idx: src.file_idx,
                    trackers: src.trackers.clone(),
                    expected_bytes: src.size_bytes,
                    container_ext,
                    poster_url,
                    still_url,
                    preferred_sub_langs,
                    auto_subtitles,
                };
                if let Err(e) = mgr.enqueue(req).await {
                    let _ = tx.send(EngineEvent::DownloadNotice {
                        message: e.to_string(),
                        is_error: true,
                    });
                }
                ctx_dl.request_repaint();
            });
            return;
        }

        // Batch mode (Season / All Seasons): resolve each checked episode and enqueue best match.
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let Some(imdb_id) = modal.imdb_id.clone() else {
            return;
        };
        let selected_eps: Vec<ui::downloads::DownloadChecklistEpisode> = modal
            .checklist
            .iter()
            .filter(|e| e.selected && !e.already_downloaded)
            .cloned()
            .collect();
        if selected_eps.is_empty() {
            return;
        }
        let target_q = match modal.resolved_batch_quality() {
            "4K" | "2160p" => PreferredQuality::Uhd4k,
            "1440p" | "2K" => PreferredQuality::Qhd1440p,
            "1080p" => PreferredQuality::Fhd1080p,
            "720p" => PreferredQuality::Hd720p,
            _ => PreferredQuality::Auto,
        };
        let source_mode = modal.batch_source_mode;
        let media_type = modal.media_type.clone();
        let tmdb_id = modal.tmdb_id;
        let title = modal.title.clone();
        let year = modal.year;
        let poster_url = modal.poster_url.clone();
        let pref_audio = self.store.effective_audio_lang("tv", tmdb_id);
        let source_health = self.store.list_source_health_scores();
        let debrid_cfg = self.store.debrid_config();
        let harbor_settings = self.settings_page.harbor.clone();
        let year_str = year.map(|y| y.to_string());
        self.runtime.spawn(async move {
            let mut queued = 0usize;
            for ep in selected_eps {
                let streams = engine
                    .resolve_streams_fast_for_modal(
                        &harbor_settings,
                        "tv",
                        &imdb_id,
                        Some(ep.season),
                        Some(ep.episode),
                        pref_audio.as_deref(),
                        &source_health,
                        debrid_cfg.as_ref(),
                        Some((&title, year_str.as_deref(), Some(tmdb_id))),
                    )
                    .await
                    .unwrap_or_default();
                let filtered: Vec<StreamSource> = streams
                    .into_iter()
                    .filter(|s| {
                        if ui::downloads::is_source_hls(s) {
                            return false;
                        }
                        match source_mode {
                            ui::downloads::BatchSourceMode::BestAvailable => true,
                            ui::downloads::BatchSourceMode::DirectOnly => {
                                s.is_http_cdn || s.is_debrid_cached
                            }
                            ui::downloads::BatchSourceMode::P2pOnly => {
                                !s.is_http_cdn && !s.is_debrid_cached
                            }
                        }
                    })
                    .collect();
                let Some(idx) = ui::downloads::pick_best_downloadable_source(&filtered, target_q)
                else {
                    continue;
                };
                let src = &filtered[idx];
                let kind = ui::downloads::source_download_kind(src);
                let mut source_url = src.direct_url.clone();
                let http_headers = src.http_headers.clone();
                if kind == DownloadKind::Debrid
                    && source_url.is_none()
                    && let Some(cfg) = debrid_cfg.as_ref()
                    && let Ok(resolved) = engine.resolve_debrid_stream(cfg, src).await
                {
                    source_url = Some(resolved.direct_url);
                }
                let container_ext = Self::guess_container_ext(
                    source_url.as_deref(),
                    src.filename.as_deref(),
                );
                let req = DownloadRequest {
                    tmdb_id,
                    imdb_id: Some(imdb_id.clone()),
                    media_type: media_type.clone(),
                    title: title.clone(),
                    year,
                    season: Some(ep.season),
                    episode: Some(ep.episode),
                    episode_title: Some(ep.title),
                    source_kind: kind,
                    quality: src.quality.clone(),
                    codec: src.codec.clone(),
                    hdr: src.hdr.clone(),
                    audio: src.audio.clone(),
                    provider: src.provider.clone(),
                    release_label: src.filename.clone().or_else(|| Some(src.title.clone())),
                    source_url,
                    http_headers,
                    info_hash: (!src.info_hash.trim().is_empty()).then(|| src.info_hash.clone()),
                    file_idx: src.file_idx,
                    trackers: src.trackers.clone(),
                    expected_bytes: src.size_bytes,
                    container_ext,
                    poster_url: poster_url.clone(),
                    still_url: ep.still_url,
                    preferred_sub_langs: preferred_sub_langs.clone(),
                    auto_subtitles,
                };
                if mgr.enqueue(req).await.is_ok() {
                    queued += 1;
                }
                ctx_dl.request_repaint();
            }
            let _ = tx.send(EngineEvent::DownloadNotice {
                message: format!("Queued {queued} episode(s) for offline viewing."),
                is_error: queued == 0,
            });
            ctx_dl.request_repaint();
        });
    }

    #[allow(dead_code)]
    pub fn play_offline_download(&mut self, record: &DownloadRecord, ctx: &egui::Context) {
        self.play_offline_download_with_resume(record, None, ctx);
    }

    fn play_offline_download_with_resume(
        &mut self,
        record: &DownloadRecord,
        resume_override: Option<f64>,
        ctx: &egui::Context,
    ) {
        let Some(final_path) = record.final_path.as_deref() else {
            return;
        };
        if !std::path::Path::new(final_path).exists() {
            return;
        }
        if self.player.as_ref().is_some_and(|p| !p.resolving_streams) {
            self.flush_playback_progress();
        }
        if let Some(d) = self.detail.as_mut() {
            d.autoplay_when_ready = false;
            d.loading_streams = false;
        }
        self.mini_player.close();
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        self.stop_preload_mpv();

        let was_fullscreen = self.player.as_ref().map(|p| p.is_fullscreen).unwrap_or(false);
        let item = self.download_record_to_media_item(record);
        let episode = match (record.season, record.episode) {
            (Some(s), Some(e)) => Some(EpisodeItem {
                episode_number: e,
                season_number: s,
                name: record
                    .episode_title
                    .clone()
                    .unwrap_or_else(|| format!("Episode {e}")),
                overview: String::new(),
                still_url: record.still_path.clone(),
                air_date: None,
                runtime: None,
                rating: 0.0,
            }),
            _ => None,
        };
        let resume_pos = resume_override.or_else(|| {
            self.store
                .resume_position(&item.media_type, item.id, record.season, record.episode)
        });
        let seek_secs = resume_pos.filter(|s| *s > 5.0);
        let init_pos = seek_secs.unwrap_or(0.0);
        let default_vol = self.effective_playback_volume();
        self.session_volume = Some(default_vol);
        let init_sub_delay = f64::from(self.settings_page.harbor.default_sub_offset_ms) / 1000.0;
        let selected_quality = self.store.settings.preferred_quality;

        // Build ExternalSubtitle entries from local sidecar files.
        let external_subs: Vec<ExternalSubtitle> = record
            .subtitle_paths
            .iter()
            .enumerate()
            .filter(|(_, s)| std::path::Path::new(&s.path).exists())
            .map(|(i, s)| ExternalSubtitle {
                id: format!("offline:{i}:{}", s.lang),
                provider: "Offline".to_owned(),
                lang_code: s.lang.clone(),
                display_name: s.label.clone(),
                url: s.path.clone(),
                score: 100,
                release_name: None,
                fps_milli: None,
                is_synced: true,
                hearing_impaired: false,
            })
            .collect();

        // Pre-load preferred sidecar subtitle into Zero-Buffer Native Subtitle Overlay.
        let pref_lang = self
            .store
            .settings
            .last_subtitle_lang
            .as_deref()
            .map(|s| s.to_ascii_lowercase());
        let picked_sidecar = record
            .subtitle_paths
            .iter()
            .find(|s| {
                std::path::Path::new(&s.path).exists()
                    && pref_lang
                        .as_deref()
                        .is_some_and(|p| s.lang.to_ascii_lowercase().starts_with(p))
            })
            .or_else(|| {
                record
                    .subtitle_paths
                    .iter()
                    .find(|s| std::path::Path::new(&s.path).exists())
            });
        let (native_sub_cues, native_sub_active, active_ext_sub_path) =
            if let Some(sc) = picked_sidecar
                && let Ok(text) = std::fs::read_to_string(&sc.path)
            {
                let cues = parse_subtitle_cues(&text);
                if !cues.is_empty() {
                    (
                        cues,
                        true,
                        Some((
                            sc.lang.clone(),
                            sc.label.clone(),
                            PathBuf::from(&sc.path),
                        )),
                    )
                } else {
                    (Vec::new(), false, None)
                }
            } else {
                (Vec::new(), false, None)
            };

        let offline_source = StreamSource {
            id: format!("offline:{}", record.id),
            info_hash: String::new(),
            file_idx: None,
            title: record.title.clone(),
            provider: "Offline".to_owned(),
            quality: record.quality.clone(),
            hdr: record.hdr.clone(),
            codec: record.codec.clone(),
            audio: record.audio.clone(),
            size_label: record
                .total_bytes
                .map(velvet_core::cache::format_bytes),
            size_bytes: record.total_bytes,
            seeders: 0,
            filename: Some(final_path.to_owned()),
            score: 0,
            is_browser_friendly: true,
            trackers: Vec::new(),
            direct_url: Some(final_path.to_owned()),
            is_debrid_cached: false,
            debrid_provider: None,
            dub_langs: Vec::new(),
            is_multi_audio: false,
            release_group: None,
            http_headers: Vec::new(),
            is_http_cdn: false,
            http_backend_name: None,
            http_backend_priority: None,
        };
        let ladder = QualityLadderState::from_sources(
            selected_quality,
            self.bandwidth_mbps,
            std::slice::from_ref(&offline_source),
            &offline_source,
        );
        let now = Instant::now();
        let is_anime = record.media_type == "anime";
        let height_px = match record.quality.as_str() {
            "4K" | "2160p" => 2160,
            "1440p" | "2K" => 1440,
            "720p" => 720,
            _ => 1080,
        };

        if let Some(mpv) = &self.mpv {
            apply_harbor_to_mpv(mpv, &self.settings_page.harbor, is_anime, height_px);
            mpv.set_volume(default_vol);
            mpv.set_sub_delay(init_sub_delay);
            mpv.load_file_at(final_path, seek_secs);
            if native_sub_active {
                mpv.set_sub_track(None);
            } else if let Some(sc) = picked_sidecar {
                mpv.add_external_sub(&sc.path);
            }
        }

        if let Some(mgr) = self.download_manager.clone() {
            let dl_id = record.id.clone();
            self.runtime.spawn(async move {
                let _ = mgr.mark_played(&dl_id).await;
            });
        }

        info!(
            id = %record.id,
            path = %final_path,
            seek_secs = ?seek_secs,
            sidecars = external_subs.len(),
            "entered Screen::Player (offline 0-buffer fast path)"
        );

        self.player = Some(PlayerState {
            item,
            original_language: None,
            episode,
            active_source: offline_source.clone(),
            selected_quality,
            available_sources: vec![offline_source],
            resolving_streams: false,
            resolving_resume_pos: None,
            stream_info: None,
            stream_error: None,
            mpv_loaded_url: Some(final_path.to_owned()),
            pending_seek_secs: None,
            resume_verify_secs: None,
            resume_verify_not_before: None,
            show_resume_flash: seek_secs.is_some(),
            auto_upgrade_target: None,
            preload_info: None,
            preload_started: false,
            preload_ready_at: None,
            first_frame_at: Some(now),
            mpv_idle_detected_at: None,
            mpv_idle_retry_count: 0,
            preferred_sub_lang: self.store.settings.last_subtitle_lang.clone(),
            external_subs,
            active_ext_sub_path,
            downloading_sub_lang: None,
            searching_community_subs: false,
            sub_apply_attempts: 0,
            needs_sub_apply: !native_sub_active,
            needs_audio_apply: true,
            sub_delay_secs: init_sub_delay,
            audio_delay_secs: 0.0,
            last_toggled_sub_lang: None,
            native_sub_cues,
            native_sub_active,
            sub_tried_ext_ids: HashSet::new(),
            sub_tried_emb_ids: HashSet::new(),
            sub_smart_applied_at_pos: None,
            sub_smart_seen_cue: false,
            sub_smart_auto_switches: 0,
            sub_smart_last_mpv_check: now,
            server_chooser_open: false,
            server_chooser_filter: ServerSourceFilter::All,
            ladder,
            stall_started_at: None,
            intro_segments: Vec::new(),
            theintrodb_segments: Vec::new(),
            fingerprint_intro_window: None,
            merged_chapters_count: 0,
            next_episode: None,
            next_ep_countdown: None,
            next_ep_cancelled: false,
            post_credits_rating_shown: false,
            next_ep_prewarmed_hash: None,
            next_ep_prewarm_started: false,
            next_ep_streams: Vec::new(),
            show_shortcuts: false,
            applied_cache_bytes: None,
            ttff_health_recorded: true,
            last_valid_time_pos: init_pos,
            last_time_progress_at: now,
            last_observed_time_pos: init_pos,
            was_frozen: false,
            notice: Some((
                crate::i18n::tr(self.app_language(), "player.offline_badge").to_owned(),
                now,
            )),
            snapshot: PlaybackSnapshot {
                volume: default_vol,
                time_pos: init_pos,
                buffering: false,
                idle: false,
                ..Default::default()
            },
            last_poll: now,
            last_stats_poll: now,
            last_mouse_move: now,
            last_pointer_pos: None,
            osd_alpha: 1.0,
            buffer_alpha: 0.0,
            scrub_spring: Spring::new(0.0, 320.0, 28.0),
            drawer: PlayerDrawer::None,
            last_drawer: PlayerDrawer::None,
            drawer_spring: Spring::new(0.0, 520.0, 45.6),
            tracks_advanced_open: false,
            sub_variants_open: false,
            quality_btn_rect: None,
            tracks_btn_rect: None,
            speed_btn_rect: None,
            stats_btn_rect: None,
            center_flash: None,
            is_fullscreen: was_fullscreen,
            last_history_save: now,
            opened_at: now,
            ttff_ms: Some(0),
            rebuffer_started_at: None,
            auto_skipped_segments: HashSet::new(),
            skip_pill_shown_at: None,
            watched_cache_cleaned: false,
            is_offline: true,
            offline_download_id: Some(record.id.clone()),
            offline_watched_done: false,
            tried_stream_keys: HashSet::new(),
            failover_stall_started_at: None,
            auto_failover_count: 0,
            last_stream_started_at: now,
        });
        self.screen = Screen::Player;
        ctx.request_repaint();
    }

    pub fn switch_offline_to_online(&mut self, ctx: &egui::Context) {
        let Some((item, season, episode, ep_title, pos)) = self.player.as_ref().map(|p| {
            let pos = p.snapshot.time_pos.max(p.last_valid_time_pos);
            (
                p.item.clone(),
                p.episode.as_ref().map(|e| e.season_number),
                p.episode.as_ref().map(|e| e.episode_number),
                p.episode.as_ref().map(|e| e.name.clone()),
                (pos > 2.0).then_some(pos),
            )
        }) else {
            return;
        };
        let is_movie = item.media_type == "movie";
        let imdb_id = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id)
            .and_then(|d| d.detail.as_ref())
            .and_then(|dt| dt.imdb_id.clone());
        let item_for_fetch = item.clone();
        self.enter_player_resolving_inner(item, season, episode, ep_title, pos, true, ctx);
        if let Some(engine) = self.engine.clone() {
            let pref_audio = self.store.effective_audio_lang(
                if is_movie { "movie" } else { "tv" },
                item_for_fetch.id,
            );
            let source_health = self.store.list_source_health_scores();
            let debrid_cfg = self.store.debrid_config();
            let harbor_settings = self.settings_page.harbor.clone();
            let tx = self.tx.clone();
            let ctx_dl = ctx.clone();
            self.runtime.spawn(async move {
                let resolved_imdb = match imdb_id {
                    Some(id) => Some(id),
                    None => engine
                        .get_media_detail(if is_movie { "movie" } else { "tv" }, item_for_fetch.id)
                        .await
                        .ok()
                        .and_then(|dt| dt.imdb_id),
                };
                if let Some(imdb) = resolved_imdb {
                    let api_type = if is_movie { "movie" } else { "tv" };
                    let key = match (season, episode) {
                        (Some(s), Some(e)) => format!("tv:{imdb}:{s}:{e}"),
                        _ => format!("movie:{imdb}"),
                    };
                    match resolve_streams_for_app(
                        &engine,
                        &harbor_settings,
                        api_type,
                        &imdb,
                        season,
                        episode,
                        pref_audio.as_deref(),
                        &source_health,
                        debrid_cfg.as_ref(),
                        Some((
                            &item_for_fetch.title,
                            item_for_fetch.year.as_deref(),
                            Some(item_for_fetch.id),
                        )),
                    )
                    .await
                    {
                        Ok(streams) => {
                            let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                        }
                        Err(e) => {
                            let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                        }
                    }
                } else {
                    let _ = tx.send(EngineEvent::StreamError(
                        "Unable to resolve online streams for this title.".to_owned(),
                    ));
                }
                ctx_dl.request_repaint();
            });
        }
    }

    fn handle_settings_actions(&mut self, ctx: &egui::Context) {
        let actions = self.settings_page.drain_actions();
        if actions.is_empty() {
            return;
        }
        for action in actions {
            match action {
                crate::ui::settings::SettingsAction::SaveHarborSettings(harbor) => {
                    self.home_ping_auto_sort_pending = false;
                    let sanitized = harbor.sanitized();
                    if let Err(e) = self.store.save_harbor_settings(&sanitized) {
                        warn!(error = %e, "Failed saving HarborSettings");
                    }
                    apply_theme_to_visuals(
                        ctx,
                        crate::theme::accent_color_or_default(&sanitized.accent_color_hex),
                        &sanitized.surface_theme,
                    );
                    let country_cfg = (
                        sanitized.country_auto_detect,
                        sanitized.country_override.clone(),
                    );
                    if self.last_country_settings != country_cfg {
                        self.last_country_settings = country_cfg;
                        if let Some(override_code) = sanitized
                            .country_override
                            .as_deref()
                            .map(str::trim)
                            .filter(|c| c.len() == 2 && c.chars().all(|ch| ch.is_ascii_alphabetic()))
                        {
                            self.detected_country_code = Some(override_code.to_ascii_uppercase());
                            self.feed_rev = self.feed_rev.wrapping_add(1);
                        } else if !sanitized.country_auto_detect {
                            self.detected_country_code = None;
                            self.feed_rev = self.feed_rev.wrapping_add(1);
                        }
                        if let Some(engine) = self.engine.clone() {
                            self.spawn_country_resolution(engine, sanitized.clone(), ctx);
                        }
                    }
                    let (is_anime, height_px) = self.active_shader_context();
                    if let Some(mpv) = &self.mpv {
                        apply_harbor_to_mpv(mpv, &sanitized, is_anime, height_px);
                        let sub_delay = f64::from(sanitized.default_sub_offset_ms) / 1000.0;
                        mpv.set_sub_delay(sub_delay);
                        if let Some(p) = self.player.as_mut() {
                            p.sub_delay_secs = sub_delay;
                        }
                    }
                    let target_zoom = (sanitized.ui_scale_pct as f32 / 100.0).clamp(0.50, 1.35);
                    if (ctx.zoom_factor() - target_zoom).abs() > 0.005 {
                        ctx.set_zoom_factor(target_zoom);
                    }
                    if !sanitized.show_anime_tab && self.nav_tab == NavTab::Anime {
                        self.nav_tab = NavTab::Home;
                        self.nav_tab_changed_at = Instant::now();
                        self.hero_idx = 0;
                        self.hero_prev_idx = None;
                    }
                    if let Some(mgr) = self.download_manager.as_ref() {
                        mgr.set_max_concurrent(sanitized.download_max_concurrent.clamp(1, 4));
                    }
                    self.sync_reduced_motion(ctx, false);
                }
                crate::ui::settings::SettingsAction::OpenProfileManager => {
                    self.profile_ui.manage_mode = true;
                    self.profile_ui.picker_entered_at = Instant::now();
                    self.screen = Screen::ProfilePicker;
                }
                crate::ui::settings::SettingsAction::EditActiveProfile => {
                    if let Some(profile) = self.store.active_profile().cloned() {
                        self.profile_ui.request_edit_profile_from_settings(&profile);
                    }
                }
                crate::ui::settings::SettingsAction::SwitchUser => {
                    self.handle_profile_action(ui::profiles::ProfileAction::SignedOut, ctx);
                }
                crate::ui::settings::SettingsAction::OpenParentalPin => {
                    if let Some(profile) = self.store.active_profile().cloned() {
                        self.profile_ui.open_editor_from_settings(&profile);
                        self.profile_ui.toggle_security_drilldown();
                    }
                }
                crate::ui::settings::SettingsAction::RerunOnboarding => {
                    if let Some(profile) = self.store.active_profile().cloned() {
                        self.store.set_onboarding_completed(profile.id, false);
                        let seed = self.seed_onboarding_catalog();
                        let mut ob = ui::onboarding::OnboardingState::new(
                            profile.id,
                            profile.name.clone(),
                            seed,
                        );
                        ob.queue_fetch(1);
                        self.onboarding = Some(ob);
                        self.screen = Screen::Onboarding;
                        self.fetch_onboarding_catalog_for(profile.id, profile.maturity_level, ctx);
                    }
                }
                crate::ui::settings::SettingsAction::ApplyTmdbKey(key) => {
                    let trimmed = key.trim().to_owned();
                    self.settings_page.harbor.tmdb_api_key = trimmed.clone();
                    let _ = self.store.save_harbor_settings(&self.settings_page.harbor);
                    let eff = if !trimmed.is_empty() {
                        trimmed.clone()
                    } else {
                        self.bundled_tmdb_key.clone()
                    };
                    if let Some(engine) = &self.engine {
                        engine.set_tmdb_api_key(eff);
                    }
                    self.settings_page.tmdb_status = if trimmed.is_empty() {
                        Some((
                            if self.bundled_tmdb_key.is_empty() {
                                "Custom TMDB key cleared (no built-in key found in this build)."
                                    .to_owned()
                            } else {
                                "Custom TMDB key cleared; reverted to built-in catalog key."
                                    .to_owned()
                            },
                            false,
                        ))
                    } else {
                        Some((
                            "TMDB API key saved — reloading catalog...".to_owned(),
                            false,
                        ))
                    };
                    self.settings_page.mark_saved_toast(ctx);
                    self.retry_home();
                }
                crate::ui::settings::SettingsAction::TestTheIntroDbKey(key) => {
                    let trimmed = key.trim().to_owned();
                    self.settings_page.harbor.theintrodb_api_key = trimmed.clone();
                    let _ = self.store.save_harbor_settings(&self.settings_page.harbor);
                    self.settings_page.theintrodb_status = if trimmed.is_empty() {
                        Some((
                            "API key cleared. Using public community endpoint.".to_owned(),
                            false,
                        ))
                    } else {
                        Some((
                            "TheIntroDB API key saved and active for intro/recap lookups."
                                .to_owned(),
                            false,
                        ))
                    };
                    self.settings_page.mark_saved_toast(ctx);
                }
                crate::ui::settings::SettingsAction::BrowseCustomShader => {
                    #[cfg(not(target_os = "android"))]
                    {
                        let tx = self.tx.clone();
                        let ctx_b = ctx.clone();
                        std::thread::spawn(move || {
                            let picked = rfd::FileDialog::new()
                                .set_title("Select Custom GLSL Shader")
                                .add_filter("GLSL Shaders", &["glsl", "hook"])
                                .pick_file();
                            let _ = tx.send(EngineEvent::CustomShaderPicked(picked));
                            ctx_b.request_repaint();
                        });
                    }
                    #[cfg(target_os = "android")]
                    {
                        self.settings_page.backup_status = Some((
                            "Use the built-in Anime4K / Cinema Upscale shaders on Android.".to_owned(),
                            false,
                        ));
                    }
                }
                crate::ui::settings::SettingsAction::ApplyCustomMpvFlags(flags) => {
                    self.settings_page.harbor.custom_mpv_flags = flags.clone();
                    let _ = self.store.save_harbor_settings(&self.settings_page.harbor);
                    if let Some(mpv) = &self.mpv {
                        mpv.apply_custom_mpv_flags(&flags);
                    }
                    self.settings_page.mark_saved_toast(ctx);
                }
                crate::ui::settings::SettingsAction::TestAndSaveDebrid { provider, api_key } => {
                    let trimmed = api_key.trim().to_owned();
                    self.store.settings.debrid_provider = provider.clone();
                    self.store.settings.debrid_api_key = (!trimmed.is_empty()).then_some(trimmed.clone());
                    self.store.save_settings();

                    let parsed_prov = provider
                        .as_deref()
                        .and_then(velvet_core::models::DebridProvider::parse);
                    if let (Some(prov), false) = (parsed_prov, trimmed.is_empty()) {
                        self.settings_page.debrid_test_status =
                            Some(("Verifying Debrid API key...".to_owned(), false));
                        let cfg = velvet_core::debrid::DebridConfig::new(prov, trimmed);
                        let tx = self.tx.clone();
                        let ctx_d = ctx.clone();
                        self.runtime.spawn(async move {
                            let res = match velvet_core::debrid::DebridClient::new() {
                                Ok(client) => {
                                    let probe = vec![
                                        "0000000000000000000000000000000000000000".to_owned(),
                                    ];
                                    match client.check_cached(&cfg, &probe).await {
                                        Ok(_) => (
                                            true,
                                            format!(
                                                "{} connected and verified.",
                                                prov.display_name()
                                            ),
                                        ),
                                        Err(e) => (
                                            false,
                                            format!(
                                                "{} verification failed: {e}",
                                                prov.display_name()
                                            ),
                                        ),
                                    }
                                }
                                Err(e) => (false, format!("Debrid client init failed: {e}")),
                            };
                            let _ = tx.send(EngineEvent::DebridTestResult {
                                ok: res.0,
                                message: res.1,
                            });
                            ctx_d.request_repaint();
                        });
                    } else {
                        self.settings_page.debrid_test_status = Some((
                            "Debrid disabled — using direct P2P streaming.".to_owned(),
                            false,
                        ));
                    }
                }
                crate::ui::settings::SettingsAction::OpenLogsFolder => {
                    let dir = crate::storage::velvet_data_dir();
                    crate::storage::open_folder_in_os(&dir);
                }
                crate::ui::settings::SettingsAction::PickDownloadDir => {
                    self.pick_download_folder(ctx);
                }
                crate::ui::settings::SettingsAction::ResetDownloadDir => {
                    let default_root = velvet_core::downloads::default_download_root();
                    self.apply_download_root(default_root, ctx);
                }
                crate::ui::settings::SettingsAction::OpenDownloadDir => {
                    self.open_download_folder();
                }
                crate::ui::settings::SettingsAction::ClearMetadataCache => {
                    self.images.clear_failures();
                    self.hover_trailer_cache.clear();
                    self.detail = None;
                    self.personalized_feed = None;
                    self.cache_status = Some((
                        "Cleared in-memory metadata & artwork cache.".to_owned(),
                        false,
                    ));
                    self.settings_page.mark_saved_toast(ctx);
                    self.trigger_personalization_refresh();
                }
                crate::ui::settings::SettingsAction::ExportBackup => {
                    match self.store.export_backup_json() {
                        Ok(json) => {
                            let tx = self.tx.clone();
                            let ctx_b = ctx.clone();
                            std::thread::spawn(move || {
                                #[cfg(not(target_os = "android"))]
                                let Some(dest) = rfd::FileDialog::new()
                                    .set_title("Export Velvet Backup")
                                    .set_file_name("velvet-backup.velvet-backup")
                                    .add_filter("Velvet Backup", &["velvet-backup", "json"])
                                    .save_file()
                                else {
                                    return;
                                };
                                #[cfg(target_os = "android")]
                                let dest = {
                                    let bdir = crate::storage::velvet_data_dir().join("backups");
                                    let _ = std::fs::create_dir_all(&bdir);
                                    bdir.join("velvet-backup.velvet-backup")
                                };
                                let ev = match std::fs::write(&dest, json) {
                                    Ok(()) => EngineEvent::BackupStatus {
                                        message: format!(
                                            "Backup exported to {}",
                                            dest.file_name()
                                                .map(|n| n.to_string_lossy().into_owned())
                                                .unwrap_or_else(|| dest.display().to_string())
                                        ),
                                        is_error: false,
                                    },
                                    Err(e) => EngineEvent::BackupStatus {
                                        message: format!("Backup export failed: {e}"),
                                        is_error: true,
                                    },
                                };
                                let _ = tx.send(ev);
                                ctx_b.request_repaint();
                            });
                        }
                        Err(e) => {
                            self.settings_page.backup_status =
                                Some((format!("Backup export failed: {e}"), true));
                        }
                    }
                }
                crate::ui::settings::SettingsAction::ImportBackup => {
                    let tx = self.tx.clone();
                    let ctx_b = ctx.clone();
                    std::thread::spawn(move || {
                        #[cfg(not(target_os = "android"))]
                        let Some(src) = rfd::FileDialog::new()
                            .set_title("Import Velvet Backup")
                            .add_filter("Velvet Backup", &["velvet-backup", "json"])
                            .pick_file()
                        else {
                            return;
                        };
                        #[cfg(target_os = "android")]
                        let src = crate::storage::velvet_data_dir()
                            .join("backups")
                            .join("velvet-backup.velvet-backup");
                        let res = std::fs::read_to_string(&src)
                            .map_err(|e| format!("Failed reading backup file: {e}"));
                        let _ = tx.send(EngineEvent::BackupImportLoaded(res));
                        ctx_b.request_repaint();
                    });
                }
                crate::ui::settings::SettingsAction::CheckForUpdatesNow => {
                    let opt_in = self.settings_page.harbor.check_updates_opt_in;
                    if !opt_in {
                        self.settings_page.update_checking = false;
                        self.settings_page.update_release_url = None;
                        self.settings_page.update_status = Some((
                            "Enable 'Check for Updates' above to allow GitHub Releases checks."
                                .to_owned(),
                            false,
                        ));
                    } else {
                        self.settings_page.update_checking = true;
                        self.settings_page.update_latest_tag = None;
                        self.settings_page.update_ready_to_restart = false;
                        self.settings_page.update_status =
                            Some(("Checking GitHub Releases...".to_owned(), false));
                        let tx = self.tx.clone();
                        let ctx_u = ctx.clone();
                        self.runtime.spawn(async move {
                            let res = velvet_core::updater::check_latest_release(
                                velvet_core::updater::DEFAULT_GITHUB_REPO,
                                env!("CARGO_PKG_VERSION"),
                                true,
                            )
                            .await
                            .map_err(|e| e.to_string());
                            let _ = tx.send(EngineEvent::UpdateCheckFinished(res));
                            ctx_u.request_repaint();
                        });
                    }
                }
                crate::ui::settings::SettingsAction::DownloadUpdateNow => {
                    if let Some(tag) = self.settings_page.update_latest_tag.clone()
                        && !self.settings_page.update_downloading
                    {
                        self.settings_page.update_downloading = true;
                        self.settings_page.update_progress = None;
                        self.settings_page.update_ready_to_restart = false;
                        self.settings_page.update_status =
                            Some((format!("Downloading update {tag}..."), false));
                        #[cfg(not(target_os = "android"))]
                        let install_dir = std::env::current_exe()
                            .ok()
                            .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
                            .unwrap_or_else(|| std::path::PathBuf::from("."));
                        #[cfg(target_os = "android")]
                        let install_dir = crate::storage::default_cache_root().join("updates");
                        let tx = self.tx.clone();
                        let ctx_u = ctx.clone();
                        self.runtime.spawn(async move {
                            let res = velvet_core::updater::download_and_stage_update(
                                velvet_core::updater::DEFAULT_GITHUB_REPO,
                                &tag,
                                &install_dir,
                                |prog| {
                                    let _ = tx.send(EngineEvent::UpdateDownloadProgress(prog));
                                    ctx_u.request_repaint();
                                },
                            )
                            .await
                            .map_err(|e| e.to_string());
                            let _ = tx.send(EngineEvent::UpdateDownloadFinished(res));
                            ctx_u.request_repaint();
                        });
                    }
                }
                crate::ui::settings::SettingsAction::ApplyUpdateAndRestart => {
                    #[cfg(not(target_os = "android"))]
                    let install_dir = std::env::current_exe()
                        .ok()
                        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
                        .unwrap_or_else(|| std::path::PathBuf::from("."));
                    #[cfg(target_os = "android")]
                    let install_dir = crate::storage::default_cache_root().join("updates");
                    match velvet_core::updater::apply_staged_update_and_restart(&install_dir) {
                        Ok(()) => {
                            #[cfg(not(target_os = "android"))]
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            #[cfg(target_os = "android")]
                            {
                                self.settings_page.update_status = Some((
                                    "Android package installer launched.".to_owned(),
                                    false,
                                ));
                            }
                        }
                        Err(e) => {
                            self.settings_page.update_status =
                                Some((format!("Failed to apply update: {e}"), true));
                        }
                    }
                }
            }
        }
    }

    pub fn retry_home(&mut self) {
        self.loading_home = true;
        self.home_error = None;
        let eff_key = if !self.settings_page.harbor.tmdb_api_key.trim().is_empty() {
            self.settings_page.harbor.tmdb_api_key.trim().to_owned()
        } else {
            self.bundled_tmdb_key.clone()
        };
        if let Some(engine) = self.engine.clone() {
            engine.set_tmdb_api_key(eff_key);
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
            let tx = self.tx.clone();
            let ctx = self.egui_ctx.clone();
            self.runtime.spawn(async move {
                match velvet_core::tmdb::TmdbClient::new(eff_key) {
                    Ok(tmdb) => match tmdb.get_home_feed().await {
                        Ok(feed) => {
                            let _ = tx.send(EngineEvent::HomeLoaded(feed));
                        }
                        Err(e) => {
                            let _ = tx.send(EngineEvent::HomeError(e.to_string()));
                        }
                    },
                    Err(e) => {
                        let _ = tx.send(EngineEvent::HomeError(e.to_string()));
                    }
                }
                ctx.request_repaint();
            });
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
        let sort_by = self.genre_browse.tmdb_sort_by();
        self.fetch_browse_page(media_type, genre_id, None, 1, sort_by);
    }

    pub(crate) fn fetch_browse_page(
        &mut self,
        media_type: BrowseMediaType,
        genre_id: Option<u64>,
        region: Option<BrowseRegionTab>,
        page: u32,
        sort_by: &'static str,
    ) {
        self.genre_browse.loading = true;
        self.genre_browse.error = None;
        if let Some(engine) = self.engine.clone() {
            let maturity = self.store.active_maturity();
            let tx = self.tx.clone();
            let ctx = self.egui_ctx.clone();
            let (origin_country, without_genres): (Option<String>, Option<String>) =
                match &region {
                    Some(BrowseRegionTab::Korean) => (Some("KR".to_string()), None),
                    Some(BrowseRegionTab::Japanese) => {
                        (Some("JP".to_string()), Some("16".to_string()))
                    }
                    Some(BrowseRegionTab::Asian) => (
                        Some(
                            velvet_core::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP
                                .to_string(),
                        ),
                        Some("16".to_string()),
                    ),
                    Some(BrowseRegionTab::Local(code)) => (Some(code.clone()), None),
                    None => (None, None),
                };
            self.runtime.spawn(async move {
                match engine
                    .discover_browse_page(
                        media_type.as_tmdb_str(),
                        genre_id,
                        origin_country.as_deref(),
                        without_genres.as_deref(),
                        page,
                        Some(sort_by),
                        maturity,
                    )
                    .await
                {
                    Ok(items) => {
                        let _ = tx.send(EngineEvent::BrowsePageLoaded {
                            media_type,
                            genre_id,
                            region,
                            page,
                            sort_by,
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
            mpv.stop_async();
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
            self.feed_rev = self.feed_rev.wrapping_add(1);
        }
        if !self.raw_search_results.is_empty() {
            self.search_results = velvet_core::profiles::filter_items_by_maturity(
                self.raw_search_results.clone(),
                maturity,
            );
        }
        self.anime_cache.clear();
        self.anime_prefetching.clear();
        self.clear_row_pagination();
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
                self.debrid_api_key_input = self
                    .store
                    .settings
                    .debrid_api_key
                    .clone()
                    .unwrap_or_default();
                self.reapply_maturity_filters();
                self.hidden_keys = self.store.list_hidden_keys();
                self.hidden_rev = self.hidden_rev.wrapping_add(1);
                self.history_rev = self.history_rev.wrapping_add(1);
                self.personalized_feed = None;
                self.feed_rev = self.feed_rev.wrapping_add(1);
                self.nav_history.clear();
                self.detail_back_stack.clear();
                self.home_scroll_y = 0.0;
                self.hero_idx = 0;
                self.hero_prev_idx = None;
                self.hero_switched_at = Instant::now();
                self.hero_last_auto_at = Instant::now();
                self.nav_tab = NavTab::Home;
                self.nav_tab_changed_at = Instant::now();
                self.anime_rows.clear();
                self.anime_grid_items.clear();
                self.anime_loading = false;
                self.anime_next_page = 1;
                self.anime_grid_exhausted = false;
                self.anime_request_seq = self.anime_request_seq.wrapping_add(1);
                self.anime_cache.clear();
                self.anime_prefetching.clear();
                self.clear_row_pagination();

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
                    let seed = self.seed_onboarding_catalog();
                    let mut ob = ui::onboarding::OnboardingState::new(
                        profile.id,
                        profile.name.clone(),
                        seed,
                    );
                    ob.queue_fetch(1);
                    self.onboarding = Some(ob);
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
                self.nav_history.clear();
                self.detail_back_stack.clear();
                self.onboarding = None;
                self.personalized_feed = None;
                self.hidden_keys.clear();
                self.hidden_rev = self.hidden_rev.wrapping_add(1);
                self.history_rev = self.history_rev.wrapping_add(1);
                self.feed_rev = self.feed_rev.wrapping_add(1);
                self.screen = Screen::ProfilePicker;
                self.profile_ui.picker_entered_at = Instant::now();
                self.profile_ui.manage_mode = false;
                self.profile_ui.nav_menu_open = false;
            }
            ui::profiles::ProfileAction::ProfileMutated => {
                self.reapply_maturity_filters();
                self.trigger_personalization_refresh();
                ctx.request_repaint();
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
        #[cfg(not(target_os = "android"))]
        std::thread::spawn(move || {
            let mut dlg = rfd::FileDialog::new().set_title("Choose Velvet Cache Folder");
            if current.exists() {
                dlg = dlg.set_directory(&current);
            }
            let picked = dlg.pick_folder();
            let _ = tx.send(EngineEvent::CacheFolderPicked(picked));
            ctx.request_repaint();
        });
        #[cfg(target_os = "android")]
        {
            let _ = (current, tx, ctx);
            self.cache_busy = false;
            self.cache_status = Some((
                "Android uses managed app cache storage automatically.".to_owned(),
                false,
            ));
        }
    }

    pub fn pick_external_audio_file(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_os = "android"))]
        {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let picked = rfd::FileDialog::new()
                    .set_title("Load External Audio Track")
                    .add_filter(
                        "Audio Tracks",
                        &["mka", "ac3", "eac3", "aac", "dts", "flac", "mp3", "ogg", "opus", "wav", "m4a"],
                    )
                    .pick_file();
                let _ = tx.send(EngineEvent::ExternalAudioPicked(picked));
                ctx.request_repaint();
            });
        }
        #[cfg(target_os = "android")]
        {
            let _ = ctx;
        }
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

            if let Some(engine) = engine_opt {
                if let Err(e) = engine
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
                let sliding = if max_bytes.is_some_and(|b| b <= 1024 * 1024 * 1024) {
                    Some(crate::storage::TINY_STORAGE_SLIDING_WINDOW_BYTES)
                } else {
                    None
                };
                if sliding.is_some() {
                    engine.set_sliding_window_bytes(sliding).await;
                }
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

    pub fn sync_streamer_storage_mode(&self) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let sliding_bytes = self.store.tiny_storage_sliding_window_bytes();
        self.runtime.spawn(async move {
            engine.set_sliding_window_bytes(sliding_bytes).await;
        });
    }

    pub fn maybe_prewarm_home_candidate(&mut self) {
        if self.store.tiny_storage_mode()
            || self.bandwidth_checking
            || self.bandwidth_mbps.is_none_or(|b| b < 15.0)
            || self.player.is_some()
            || !matches!(self.screen, Screen::Home)
        {
            return;
        }
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let cw_item = self
            .store
            .history
            .iter()
            .find(|h| {
                h.position_secs > 1.0
                    && (h.duration_secs <= 0.0 || (h.position_secs / h.duration_secs) < 0.93)
            })
            .or_else(|| self.store.history.first())
            .map(|h| h.item.clone());
        let hero_item = self
            .home_feed
            .as_ref()
            .and_then(|f| f.hero.as_ref().or_else(|| f.featured.first()))
            .cloned();
        let Some(cand) = cw_item.or(hero_item) else {
            return;
        };

        let key = (cand.media_type.clone(), cand.id);
        if self.home_prewarm_target_key.as_ref() == Some(&key) {
            return;
        }
        if let Some(old_hash) = self.home_prewarmed_hash.take()
            && !self.is_hash_in_active_use(&old_hash)
        {
            self.stop_torrent_bg(old_hash, "home_prewarm_replaced");
        }
        self.home_prewarm_target_key = Some(key.clone());

        let pref_audio = self.store.effective_audio_lang(&cand.media_type, cand.id);
        let source_health = self.store.list_source_health_scores();
        let debrid_cfg = self.store.debrid_config();
        let bw = self.bandwidth_mbps;
        let hist = self
            .store
            .history
            .iter()
            .find(|h| h.item.id == cand.id && h.item.media_type == cand.media_type)
            .cloned();
        let tx = self.tx.clone();
        let orig_lang = self
            .store
            .store
            .get_cached_item_features(&cand.media_type, cand.id)
            .ok()
            .flatten()
            .and_then(|f| f.original_language);
        let harbor_settings = self.settings_page.harbor.clone();

        self.runtime.spawn(async move {
            let Ok(detail) = engine.get_media_detail(&cand.media_type, cand.id).await else {
                return;
            };
            let Some(imdb) = detail.imdb_id else {
                return;
            };
            let (season, episode) = if cand.media_type == "tv" {
                let s = hist.as_ref().and_then(|h| h.season).unwrap_or_else(|| {
                    detail
                        .seasons
                        .iter()
                        .find(|se| se.season_number >= 1)
                        .map(|se| se.season_number)
                        .unwrap_or(1)
                });
                let e = hist.as_ref().and_then(|h| h.episode).unwrap_or(1);
                (Some(s), Some(e))
            } else {
                (None, None)
            };
            let native_title = detail
                .english_title
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&detail.title);
            let Ok(streams) = resolve_streams_for_app(
                &engine,
                &harbor_settings,
                &cand.media_type,
                &imdb,
                season,
                episode,
                pref_audio.as_deref(),
                &source_health,
                debrid_cfg.as_ref(),
                Some((native_title, detail.year.as_deref(), Some(cand.id))),
            )
            .await
            else {
                return;
            };
            let Some(src) = pick_auto_starter_source_for_lang(
                &streams,
                bw,
                orig_lang.as_deref(),
            ) else {
                return;
            };
            if src.is_debrid_cached || src.direct_url.is_some() {
                return;
            }
            if let Ok(info) = engine
                .start_stream(&src.info_hash, src.file_idx, &src.trackers)
                .await
            {
                let offset = hist
                    .filter(|h| h.position_secs > 10.0 && h.duration_secs > 60.0)
                    .map(|h| {
                        let frac = (h.position_secs / h.duration_secs).clamp(0.0, 0.96);
                        (frac * info.file_size as f64) as u64
                    })
                    .unwrap_or(0);
                engine
                    .warm_stream_range(
                        &info.info_hash,
                        Some(info.file_idx),
                        4 * 1024 * 1024,
                        1024 * 1024,
                        offset,
                        2 * 1024 * 1024,
                    )
                    .await;
                let _ = tx.send(EngineEvent::HomePrewarmed {
                    key,
                    info_hash: info.info_hash,
                });
            }
        });
    }

    /// Adaptive Auto playback: starts at 720p (<15 Mbps), 1080p (>=15 Mbps), or 4K directly
    /// for cached Debrid (>=15 Mbps), then steps up through the quality ladder cleanly.
    pub fn start_auto_playback(
        &mut self,
        item: MediaItem,
        episode: Option<EpisodeItem>,
        all_sources: Vec<StreamSource>,
        resume_secs: Option<f64>,
        ctx: &egui::Context,
    ) {
        self.start_auto_playback_scoped(
            item,
            episode,
            all_sources.clone(),
            &all_sources,
            resume_secs,
            ctx,
        );
    }

    pub fn start_auto_playback_scoped(
        &mut self,
        item: MediaItem,
        episode: Option<EpisodeItem>,
        all_sources: Vec<StreamSource>,
        selection_pool: &[StreamSource],
        resume_secs: Option<f64>,
        ctx: &egui::Context,
    ) {
        let orig_lang = self
            .store
            .store
            .get_cached_item_features(&item.media_type, item.id)
            .ok()
            .flatten()
            .and_then(|f| f.original_language);
        let Some(starter) = pick_auto_starter_source_for_lang(
            selection_pool,
            self.bandwidth_mbps,
            orig_lang.as_deref(),
        ) else {
            return;
        };
        let mut ladder = QualityLadderState::from_sources(
            PreferredQuality::Auto,
            self.bandwidth_mbps,
            selection_pool,
            &starter,
        );
        if self.settings_page.harbor.auto_cap_quality_to_screen
            && let Some((w, h)) = detected_screen_resolution_px(ctx)
        {
            let cap = crate::ladder::max_tier_for_screen_pixels(w, h);
            ladder.max_auto_tier = Some(ladder.max_auto_tier.map_or(cap, |prev| prev.min(cap)));
        }
        let upgrade_target = ladder
            .next_upgrade_tier()
            .and_then(|t| best_source_for_tier(selection_pool, t))
            .filter(|hi| stream_source_key(hi) != stream_source_key(&starter));
        let mut carry = PlaybackCarryOver::default();
        if let Some(prev) = self.player.as_ref() {
            let same = !prev.resolving_streams
                && prev.item.id == item.id
                && prev.item.media_type == item.media_type
                && prev.episode.as_ref().map(|e| (e.season_number, e.episode_number))
                    == episode.as_ref().map(|e| (e.season_number, e.episode_number));
            if same {
                carry = PlaybackCarryOver {
                    ladder: Some(ladder),
                    intro_segments: prev.intro_segments.clone(),
                    theintrodb_segments: prev.theintrodb_segments.clone(),
                    fingerprint_intro_window: prev.fingerprint_intro_window,
                    merged_chapters_count: prev.merged_chapters_count,
                    next_episode: prev.next_episode.clone(),
                    next_ep_streams: prev.next_ep_streams.clone(),
                    next_ep_prewarmed_hash: prev.next_ep_prewarmed_hash.clone(),
                    next_ep_prewarm_started: prev.next_ep_prewarm_started,
                    sub_delay_secs: prev.sub_delay_secs,
                    audio_delay_secs: prev.audio_delay_secs,
                    last_toggled_sub_lang: prev.last_toggled_sub_lang.clone(),
                    native_sub_cues: prev.native_sub_cues.clone(),
                    native_sub_active: prev.native_sub_active,
                    show_shortcuts: prev.show_shortcuts,
                    tried_stream_keys: prev.tried_stream_keys.clone(),
                    auto_failover_count: prev.auto_failover_count,
                };
            } else {
                carry.ladder = Some(ladder);
            }
        } else {
            carry.ladder = Some(ladder);
        }
        self.start_playback_inner(
            item,
            episode,
            starter,
            PreferredQuality::Auto,
            all_sources,
            resume_secs,
            upgrade_target,
            carry,
            ctx,
        );
    }

    /// Switches an active playback session between HTTP/CDN (`to_cdn == true`) and
    /// Debrid/P2P (`to_cdn == false`) server pools while preserving playback timestamp
    /// and user quality preference.
    pub fn switch_source_mode(
        &mut self,
        to_cdn: bool,
        resume_secs: Option<f64>,
        ctx: &egui::Context,
    ) {
        let Some((item, episode, all_sources, selected_quality, cur_pos)) =
            self.player.as_ref().map(|p| {
                (
                    p.item.clone(),
                    p.episode.clone(),
                    p.available_sources.clone(),
                    p.selected_quality,
                    p.snapshot.time_pos.max(p.last_valid_time_pos),
                )
            })
        else {
            return;
        };
        let live_pos = self
            .mpv
            .as_ref()
            .map(|mpv| mpv.snapshot(false).time_pos)
            .unwrap_or(0.0);
        let cur_pos = cur_pos.max(live_pos);

        let target_pool: Vec<StreamSource> = all_sources
            .iter()
            .filter(|s| s.is_http_cdn == to_cdn)
            .cloned()
            .collect();
        if target_pool.is_empty() {
            if let Some(p) = self.player.as_mut() {
                p.notice = Some((
                    if to_cdn {
                        "No CDN servers available".to_string()
                    } else {
                        "No P2P servers available".to_string()
                    },
                    Instant::now(),
                ));
            }
            return;
        }

        let effective_resume = match resume_secs {
            Some(r) => Some(r.max(cur_pos)),
            None => (cur_pos > 2.0).then_some(cur_pos),
        };
        if selected_quality == PreferredQuality::Auto {
            self.start_auto_playback_scoped(
                item,
                episode,
                all_sources,
                &target_pool,
                effective_resume,
                ctx,
            );
        } else if let Some(chosen) = best_source_for_quality(&target_pool, selected_quality)
            .or_else(|| highest_quality_source(&target_pool))
        {
            self.start_playback(
                item,
                episode,
                chosen,
                selected_quality,
                all_sources,
                effective_resume,
                ctx,
            );
        }

        if let Some(p) = self.player.as_mut() {
            let label = if to_cdn {
                format!("Switched to CDN server · {}", p.active_source.quality)
            } else {
                format!("Switched to P2P server · {}", p.active_source.quality)
            };
            p.notice = Some((label, Instant::now()));
        }
    }

    /// Synchronously reads the live `mpv` playback position (falling back to cached
    /// `PlayerState` values if mpv is idle/zero) and persists it to SQLite + in-memory
    /// `store.history` / `store.resume_map` so Continue Watching and Detail pages reflect
    /// the exact timestamp on the very next frame.
    pub fn flush_playback_progress(&mut self) {
        let Some(p) = self.player.as_mut() else {
            return;
        };
        let mut position_secs = p.snapshot.time_pos.max(p.last_valid_time_pos);
        let mut duration_secs = p.snapshot.duration;

        if let Some(mpv) = &self.mpv {
            let live = mpv.snapshot(false);
            if !live.idle && live.time_pos > 0.0 {
                position_secs = live.time_pos;
                p.snapshot.time_pos = live.time_pos;
                p.last_valid_time_pos = live.time_pos;
            }
            if live.duration > 0.0 {
                duration_secs = live.duration;
                p.snapshot.duration = live.duration;
            }
        }

        if (position_secs >= 2.0 && duration_secs > 10.0) || position_secs >= 5.0 {
            let season = p.episode.as_ref().map(|e| e.season_number);
            let episode = p.episode.as_ref().map(|e| e.episode_number);
            let mut item = p.item.clone();
            p.last_history_save = Instant::now();
            // Never overwrite valid TMDB HTTP artwork with None or a local disk path.
            let prev_art = self
                .store
                .history
                .iter()
                .find(|h| h.item.id == item.id && h.item.media_type == item.media_type)
                .map(|h| (h.item.poster_url.clone(), h.item.backdrop_url.clone()));
            if let Some((prev_poster, prev_backdrop)) = prev_art {
                if item
                    .poster_url
                    .as_deref()
                    .is_none_or(|s| !Self::is_http_art_url(s))
                {
                    item.poster_url = prev_poster;
                }
                if item
                    .backdrop_url
                    .as_deref()
                    .is_none_or(|s| !Self::is_http_art_url(s))
                {
                    item.backdrop_url = prev_backdrop;
                }
            }
            info!(
                title = %item.title,
                season = ?season,
                episode = ?episode,
                position_secs = format_args!("{:.1}", position_secs),
                duration_secs = format_args!("{:.1}", duration_secs),
                "Flushed playback progress"
            );
            self.store
                .record_watch(item, season, episode, position_secs, duration_secs);
            self.history_rev = self.history_rev.wrapping_add(1);
        }
    }

    fn stop_preload_mpv(&mut self) {
        self.preload_mpv_loaded_at = None;
        if self.preload_mpv_loaded.take().is_some()
            && let Some(pmpv) = &self.preload_mpv
        {
            pmpv.stop_async();
        }
    }

    fn tick_detail_mpv_preload(&mut self, ctx: &egui::Context) {
        if !matches!(self.screen, Screen::Detail) || self.player.is_some() {
            return;
        }
        let Some(d) = self.detail.as_ref() else {
            return;
        };
        if d.autoplay_when_ready {
            return;
        }
        let elapsed = d.entered_at.elapsed();
        let dwell = Duration::from_millis(500);
        if elapsed < dwell {
            ctx.request_repaint_after((dwell - elapsed).max(Duration::from_millis(40)));
            return;
        }
        let Some(pre) = self.detail_preload.as_ref() else {
            return;
        };
        if pre.media_id != d.stub.id
            || pre.media_type != d.stub.media_type
            || (d.stub.media_type == "tv" && pre.season != Some(d.selected_season))
        {
            return;
        }
        let Some(ready_url) = pre
            .resolved_direct_url
            .as_deref()
            .or_else(|| pre.active_stream.as_ref().map(|a| a.stream_url.as_str()))
        else {
            return;
        };
        let resume_pos = if pre.resume_secs > 5.0 {
            pre.resume_secs
        } else {
            0.0
        };
        let already_loaded = self.preload_mpv_loaded.as_ref().is_some_and(|(k, u, pos)| {
            k == &pre.stream_infohash_or_url && u == ready_url && (*pos - resume_pos).abs() <= 1.0
        });
        if already_loaded {
            let mut preload_failed_reason: Option<&'static str> = None;
            if let Some(pmpv) = self.preload_mpv.as_mut() {
                if !pmpv.is_preloaded_ready() {
                    pmpv.render_if_needed(320, 180);
                }
                let since_load = self
                    .preload_mpv_loaded_at
                    .map(|t| t.elapsed())
                    .unwrap_or_default();
                if pmpv.has_error_ended() {
                    preload_failed_reason = Some("preload_mpv_error_ended");
                } else if since_load >= Duration::from_millis(1800) && !pmpv.is_preloaded_alive() {
                    preload_failed_reason = Some("preload_mpv_idle_drop");
                } else if since_load >= Duration::from_secs(10) && !pmpv.is_preloaded_ready() {
                    preload_failed_reason = Some("preload_mpv_timeout");
                }
            }
            if let Some(reason) = preload_failed_reason {
                let failed_key = pre.stream_infohash_or_url.clone();
                let media_id = pre.media_id;
                tracing::warn!(media_id, key = %failed_key, reason, "Detail preload mpv failed; cascading to next server");
                self.cascade_detail_preload(media_id, &failed_key, ctx);
            }
            return;
        }
        if self.preload_mpv.is_none()
            && let Some(gl) = self.gl_ctx.clone()
        {
            match EmbeddedMpvPlayer::from_gl(gl, ctx.clone()) {
                Ok(pmpv) => {
                    pmpv.set_hwdec(self.store.settings.hwdec);
                    self.preload_mpv = Some(pmpv);
                }
                Err(e) => {
                    warn!(error = %e, "Failed to initialize background preload mpv");
                    return;
                }
            }
        }
        let Some(pmpv) = self.preload_mpv.as_ref() else {
            return;
        };
        let harbor = self.settings_page.harbor.clone();
        let is_anime = infer_is_anime(&d.stub, Some(d));
        let tiny_storage = self.store.tiny_storage_mode();
        let is_debrid = pre.resolved_direct_url.is_some();
        let cache_bytes = adaptive_mpv_cache_bytes(
            self.bandwidth_mbps,
            pre.active_stream.as_ref().map(|s| s.download_speed_mbps),
            is_debrid,
            tiny_storage,
        )
        .min(64 * 1024 * 1024);
        pmpv.set_hwdec(self.store.settings.hwdec);
        apply_harbor_to_mpv(pmpv, &harbor, is_anime, 1080);
        pmpv.set_cache_bytes(cache_bytes);
        let start_opt = (resume_pos > 5.0).then_some(resume_pos);
        info!(
            media_id = pre.media_id,
            key = %pre.stream_infohash_or_url,
            start_secs = ?start_opt,
            "Loading Detail stream silently into paused background mpv"
        );
        if pre.http_headers.is_empty() {
            pmpv.load_file_paused(ready_url, start_opt);
        } else {
            pmpv.load_file_paused_with_headers(ready_url, start_opt, &pre.http_headers);
        }
        self.preload_mpv_loaded = Some((
            pre.stream_infohash_or_url.clone(),
            ready_url.to_owned(),
            resume_pos,
        ));
        self.preload_mpv_loaded_at = Some(Instant::now());
    }

    fn start_detail_preload_for_source(
        &mut self,
        media_id: u64,
        media_type: String,
        season: Option<u32>,
        ep_num: Option<u32>,
        src: StreamSource,
        ctx: &egui::Context,
    ) {
        let stream_key = src
            .direct_url
            .clone()
            .unwrap_or_else(|| src.info_hash.clone());
        let already_preloading = self.detail_preload.as_ref().is_some_and(|pre| {
            pre.media_id == media_id
                && pre.media_type == media_type
                && pre.season == season
                && pre.episode == ep_num
                && pre.stream_infohash_or_url == stream_key
        });
        if already_preloading {
            return;
        }
        self.cancel_detail_preload();
        let (resume_secs, duration_secs) =
            self.saved_resume_progress(&media_type, media_id, season, ep_num);
        let debrid_cfg = self.store.debrid_config();
        if let Some(direct) = src.direct_url.clone() {
            self.detail_preload = Some(DetailPreloadState {
                media_id,
                media_type,
                season,
                episode: ep_num,
                stream_infohash_or_url: stream_key,
                resume_secs,
                active_stream: None,
                resolved_direct_url: Some(direct),
                resolved_debrid_provider: src.debrid_provider,
                http_headers: src.http_headers.clone(),
                in_flight: false,
            });
        } else if src.is_debrid_cached
            && let Some(cfg) = debrid_cfg
            && let Some(engine) = self.engine.clone()
        {
            self.detail_preload = Some(DetailPreloadState {
                media_id,
                media_type: media_type.clone(),
                season,
                episode: ep_num,
                stream_infohash_or_url: stream_key,
                resume_secs,
                active_stream: None,
                resolved_direct_url: None,
                resolved_debrid_provider: None,
                http_headers: Vec::new(),
                in_flight: true,
            });
            let tx = self.tx.clone();
            let ctx_p = ctx.clone();
            let info_hash = src.info_hash.clone();
            self.runtime.spawn(async move {
                match engine.resolve_debrid_stream(&cfg, &src).await {
                    Ok(resolved) => {
                        let _ = tx.send(EngineEvent::DetailPreloadDebridReady {
                            media_id,
                            media_type,
                            season,
                            episode: ep_num,
                            info_hash,
                            resolved,
                        });
                    }
                    Err(_) => {
                        let _ = tx.send(EngineEvent::DetailPreloadFailed {
                            media_id,
                            info_hash,
                        });
                    }
                }
                ctx_p.request_repaint();
            });
        } else if let Some(engine) = self.engine.clone() {
            let hash = src.info_hash.clone();
            let file_idx = src.file_idx;
            let trackers = src.trackers.clone();
            if let Some(d) = self.detail.as_mut() {
                d.prewarmed_hash = Some(hash.clone());
            }
            self.detail_preload = Some(DetailPreloadState {
                media_id,
                media_type: media_type.clone(),
                season,
                episode: ep_num,
                stream_infohash_or_url: hash.clone(),
                resume_secs,
                active_stream: None,
                resolved_direct_url: None,
                resolved_debrid_provider: None,
                http_headers: Vec::new(),
                in_flight: true,
            });
            let tx = self.tx.clone();
            let ctx_p = ctx.clone();
            self.runtime.spawn(async move {
                match engine.start_stream(&hash, file_idx, &trackers).await {
                    Ok(info) => {
                        let _ = tx.send(EngineEvent::DetailPreloadReady {
                            media_id,
                            media_type,
                            season,
                            episode: ep_num,
                            info_hash: hash.clone(),
                            active_stream: info.clone(),
                        });
                        ctx_p.request_repaint();
                        let est_resume_offset = if resume_secs > 5.0
                            && duration_secs > 30.0
                            && info.file_size > 0
                        {
                            ((resume_secs / duration_secs).clamp(0.0, 0.98) * info.file_size as f64)
                                as u64
                        } else {
                            0
                        };
                        engine
                            .warm_stream_range(
                                &info.info_hash,
                                Some(info.file_idx),
                                4 * 1024 * 1024,
                                2 * 1024 * 1024,
                                est_resume_offset,
                                12 * 1024 * 1024,
                            )
                            .await;
                    }
                    Err(_) => {
                        let _ = tx.send(EngineEvent::DetailPreloadFailed {
                            media_id,
                            info_hash: hash,
                        });
                        ctx_p.request_repaint();
                    }
                }
            });
        }
    }

    fn cascade_detail_preload(&mut self, media_id: u64, failed_key: &str, ctx: &egui::Context) {
        self.cancel_detail_preload();
        if !matches!(self.screen, Screen::Detail) || self.player.is_some() {
            return;
        }
        let pref = self.store.settings.preferred_quality;
        let bw = self.bandwidth_mbps;
        let next_candidate = self.detail.as_mut().and_then(|d| {
            if d.stub.id != media_id {
                return None;
            }
            d.failed_preload_keys.insert(failed_key.to_owned());
            d.failed_preload_keys.insert(failed_key.to_ascii_lowercase());
            let mut failed_quality: Option<String> = None;
            for s in &d.streams {
                if s.info_hash.eq_ignore_ascii_case(failed_key)
                    || s.direct_url.as_deref() == Some(failed_key)
                    || stream_source_key(s) == failed_key
                {
                    d.failed_preload_keys.insert(stream_source_key(s));
                    if failed_quality.is_none() {
                        failed_quality = Some(s.quality.clone());
                    }
                }
            }
            if d.failed_preload_keys.len() >= 10 {
                return None;
            }
            let cand = select_next_detail_preload_candidate(
                &d.streams,
                &d.failed_preload_keys,
                pref,
                bw,
                failed_quality.as_deref(),
            )?;
            let season = d.selected_episode.as_ref().map(|e| e.season_number);
            let ep_num = d.selected_episode.as_ref().map(|e| e.episode_number);
            Some((d.stub.media_type.clone(), season, ep_num, cand))
        });

        if let Some((media_type, season, ep_num, cand)) = next_candidate {
            self.start_detail_preload_for_source(media_id, media_type, season, ep_num, cand, ctx);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn start_or_handoff_mpv_url(
        &mut self,
        expected_key: &str,
        url: &str,
        http_headers: &[(String, String)],
        is_http_cdn: bool,
        resume_target: Option<f64>,
        init_cache_bytes: u64,
        harbor: &velvet_core::models::HarborSettings,
        is_anime: bool,
        height_px: u32,
        same_content: bool,
        default_vol: f64,
        init_sub_delay: f64,
    ) {
        let preloaded_match = self
            .preload_mpv
            .as_ref()
            .is_some_and(|m| m.is_preloaded_alive())
            && self.preload_mpv_loaded.as_ref().is_some_and(|(k, u, pre_pos)| {
                k == expected_key
                    && u == url
                    && (*pre_pos - resume_target.unwrap_or(0.0)).abs() <= 2.0
            });
        if preloaded_match {
            if let Some(m) = &self.mpv {
                m.stop_async();
            }
            std::mem::swap(&mut self.mpv, &mut self.preload_mpv);
            self.preload_mpv_loaded = None;
            self.preload_mpv_loaded_at = None;
            if let Some(mpv) = &self.mpv {
                mpv.set_cache_bytes(init_cache_bytes);
                apply_harbor_to_mpv(mpv, harbor, is_anime, height_px);
                if !same_content {
                    mpv.set_volume(default_vol);
                    mpv.set_sub_delay(init_sub_delay);
                }
                mpv.resume_preloaded();
            }
            info!(key = %expected_key, "Instant handoff from paused Detail pre-load mpv");
        } else {
            self.stop_preload_mpv();
            if let Some(mpv) = &self.mpv {
                if same_content || resume_target.is_some() {
                    mpv.stop_async();
                }
                mpv.set_cache_bytes(init_cache_bytes);
                if is_http_cdn || !http_headers.is_empty() {
                    mpv.load_url_with_headers_async(url, http_headers, resume_target);
                } else {
                    mpv.load_file_at_async(url, resume_target);
                }
            }
        }
    }

    pub fn cancel_detail_preload(&mut self) {
        self.stop_preload_mpv();
        if let Some(pre) = self.detail_preload.take() {
            let hash = pre
                .active_stream
                .as_ref()
                .map(|s| s.info_hash.clone())
                .unwrap_or(pre.stream_infohash_or_url);
            if hash.len() == 40 && !hash.starts_with("http") && !self.is_hash_in_active_use(&hash) {
                self.stop_torrent_bg(hash, "cancel_detail_preload");
            }
        }
        if let Some(d) = self.detail.as_mut()
            && let Some(pre_h) = d.prewarmed_hash.take()
            && !self.is_hash_in_active_use(&pre_h)
        {
            self.stop_torrent_bg(pre_h, "cancel_detail_prewarm");
        }
    }

    fn saved_resume_progress(
        &self,
        media_type: &str,
        media_id: u64,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> (f64, f64) {
        let pos = self
            .store
            .resume_position(media_type, media_id, season, episode)
            .unwrap_or(0.0);
        let hist_dur = self
            .store
            .history
            .iter()
            .find(|h| {
                h.item.id == media_id
                    && h.item.media_type == media_type
                    && h.season == season
                    && h.episode == episode
            })
            .map(|h| h.duration_secs)
            .filter(|&d| d > 30.0);
        let detail_dur = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == media_id && d.stub.media_type == media_type)
            .and_then(|d| {
                if media_type == "tv" {
                    d.selected_episode
                        .as_ref()
                        .and_then(|ep| ep.runtime)
                        .or_else(|| d.detail.as_ref().and_then(|dt| dt.runtime))
                } else {
                    d.detail.as_ref().and_then(|dt| dt.runtime)
                }
            })
            .map(|m| (m as f64) * 60.0)
            .filter(|&s| s > 30.0);
        let dur = hist_dur
            .or(detail_dur)
            .unwrap_or(if media_type == "tv" { 2700.0 } else { 5400.0 });
        (pos, dur)
    }

    fn resolve_tv_resume_target(&self, tv_id: u64) -> Option<(u32, u32, bool)> {
        let entry = self
            .store
            .active_profile_id
            .and_then(|pid| self.store.store.latest_show_progress(pid, tv_id).ok().flatten())
            .or_else(|| {
                self.store
                    .history
                    .iter()
                    .find(|h| h.item.media_type == "tv" && h.item.id == tv_id)
                    .cloned()
            })?;
        let (s, e) = (entry.season?, entry.episode?);
        let completed = entry.duration_secs > 0.0 && (entry.position_secs / entry.duration_secs) >= 0.90;
        Some((s, e, completed))
    }

    pub fn stop_detail_trailer(&mut self) {
        if let Some(d) = self.detail.as_mut() {
            if d.trailer_loaded
                && let Some(mpv) = &self.mpv {
                    mpv.stop_async();
                }
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
        }
        self.cancel_detail_preload();
    }

    pub fn open_detail(&mut self, item: MediaItem, autoplay: bool, ctx: &egui::Context) {
        self.detail_offline_mode = false;
        self.begin_detail_load(item, autoplay, true, ctx);
    }

    pub fn open_downloaded_detail(&mut self, item: MediaItem, ctx: &egui::Context) {
        self.detail_offline_mode = true;
        self.begin_detail_load(item, false, true, ctx);
    }

    /// Pops the Detail back stack (`Origin -> Show A -> Show B -> Back -> Show A -> Back -> Origin`),
    /// restoring the previous show snapshot or returning to the originating screen.
    pub fn navigate_back_from_detail(&mut self, ctx: &egui::Context) {
        self.stop_detail_trailer();
        self.detail_error = None;
        match self.nav_history.pop() {
            Some(Screen::Detail) => {
                if let Some(mut entry) = self.detail_back_stack.pop() {
                    entry.detail.trailer_loaded = false;
                    entry.detail.trailer_playing = false;
                    entry.detail.trailer_ready_frames = false;
                    entry.detail.trailer_video_alpha = 0.0;
                    let needs_reload = entry.detail.detail.is_none();
                    let stub = entry.detail.stub.clone();
                    self.detail = Some(entry.detail);
                    self.detail_scroll_y = entry.scroll_y;
                    self.detail_entered_at = Some(Instant::now());
                    self.screen = Screen::Detail;
                    if needs_reload {
                        self.begin_detail_load(stub, false, false, ctx);
                    }
                } else {
                    self.detail = None;
                    self.screen = Screen::Home;
                }
            }
            Some(origin) => {
                self.detail = None;
                self.detail_offline_mode = false;
                self.detail_back_stack.clear();
                self.screen = if origin == Screen::Detail {
                    Screen::Home
                } else {
                    origin
                };
            }
            None => {
                self.detail = None;
                self.detail_offline_mode = false;
                self.detail_back_stack.clear();
                self.screen = Screen::Home;
            }
        }
        ctx.request_repaint();
    }

    fn begin_detail_load(
        &mut self,
        item: MediaItem,
        autoplay: bool,
        switch_screen: bool,
        ctx: &egui::Context,
    ) {
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        self.stop_detail_trailer();
        self.detail_error = None;
        let media_type = item.media_type.clone();
        let id = item.id;
        let now = Instant::now();
        if switch_screen {
            if self.screen == Screen::Detail {
                let same_show = self
                    .detail
                    .as_ref()
                    .is_some_and(|d| d.stub.id == id && d.stub.media_type == media_type);
                if !same_show && let Some(mut prev_detail) = self.detail.take() {
                    prev_detail.trailer_loaded = false;
                    prev_detail.trailer_playing = false;
                    prev_detail.trailer_ready_frames = false;
                    prev_detail.trailer_video_alpha = 0.0;
                    self.nav_history.push(Screen::Detail);
                    self.detail_back_stack.push(DetailBackEntry {
                        detail: prev_detail,
                        scroll_y: self.detail_scroll_y,
                    });
                }
            } else {
                self.detail_back_stack.clear();
                self.nav_history.push(self.screen);
            }
            self.detail_scroll_y = 0.0;
            self.detail_entered_at = Some(now);
            self.detail_dwell_recorded = false;
            self.trailer_signal_recorded = false;
        }
        let ask_source = self
            .settings_page
            .harbor
            .play_behavior
            .eq_ignore_ascii_case("ask_source");
        let effective_autoplay = autoplay && !ask_source;
        let force_show_sources = autoplay && ask_source;
        let scroll_to_sources = autoplay && ask_source;
        let saved_tv_progress = if media_type == "tv" {
            self.resolve_tv_resume_target(id)
        } else {
            None
        };
        let initial_season = saved_tv_progress.map(|(s, _, _)| s).unwrap_or(1);
        let initial_target_ep = saved_tv_progress.map(|(s, e, _)| (s, e));
        let stub_for_player = item.clone();
        self.detail = Some(DetailState {
            stub: item,
            detail: None,
            loading: true,
            selected_season: initial_season,
            resume_target_ep: initial_target_ep,
            episodes: Vec::new(),
            loading_episodes: false,
            selected_episode: None,
            streams: Vec::new(),
            loading_streams: true,
            filter: StreamFilter::All,
            entered_at: now,
            autoplay_when_ready: effective_autoplay,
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
            force_show_sources,
            scroll_to_sources,
            failed_preload_keys: HashSet::new(),
        });
        if switch_screen {
            if let Some(pending_root) = self.pending_cache_root.take() {
                self.apply_cache_root(pending_root, ctx);
            }
            if effective_autoplay {
                let (init_s, init_e, init_resume) = if media_type == "tv" {
                    let (s, e) = initial_target_ep.unwrap_or((initial_season, 1));
                    let resume = saved_tv_progress.and_then(|(ps, pe, completed)| {
                        if completed {
                            Some(0.0)
                        } else {
                            self.store.resume_position("tv", id, Some(ps), Some(pe))
                        }
                    });
                    (Some(s), Some(e), resume)
                } else {
                    (
                        None,
                        None,
                        self.store.resume_position(&media_type, id, None, None),
                    )
                };
                self.enter_player_resolving(
                    stub_for_player,
                    init_s,
                    init_e,
                    None,
                    init_resume,
                    ctx,
                );
            } else {
                self.screen = Screen::Detail;
            }
        }

        if let Some(engine) = self.engine.clone() {
            let store = self.store.store_clone();
            let pref_audio = self.store.effective_audio_lang(&media_type, id);
            let source_health = self.store.list_source_health_scores();
            let debrid_cfg = self.store.debrid_config();
            let harbor_settings = self.settings_page.harbor.clone();
            let offline_mode = self.detail_offline_mode;
            let matching_downloads: Vec<DownloadRecord> = self
                .downloads
                .iter()
                .filter(|r| r.tmdb_id == id)
                .cloned()
                .collect();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                let offline_cached_detail = if offline_mode {
                    load_offline_detail_cache(&media_type, id)
                } else {
                    None
                };
                let fetched = if let Some(cached) = offline_cached_detail {
                    Ok(cached)
                } else {
                    match engine
                        .get_media_detail_with_store(&media_type, id, Some(&store))
                        .await
                    {
                        Ok(detail) => {
                            if !matching_downloads.is_empty() {
                                save_offline_detail_cache(&detail);
                            }
                            Ok(detail)
                        }
                        Err(e) => {
                            if let Some(fallback) = load_offline_detail_cache(&media_type, id)
                                .or_else(|| {
                                    synthesize_offline_detail_from_downloads(
                                        &media_type,
                                        id,
                                        &matching_downloads,
                                    )
                                })
                            {
                                Ok(fallback)
                            } else {
                                Err(e)
                            }
                        }
                    }
                };
                match fetched {
                    Ok(detail) => {
                        let imdb_id = detail.imdb_id.clone();
                        let native_title = detail
                            .english_title
                            .clone()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| detail.title.clone());
                        let native_year = detail.year.clone();
                        let first_season = detail
                            .seasons
                            .iter()
                            .find(|s| s.season_number >= 1)
                            .map(|s| s.season_number);
                        let (target_season, target_ep_num) = if media_type == "tv" {
                            if let Some((s, e, completed)) = saved_tv_progress {
                                if completed {
                                    if detail
                                        .seasons
                                        .iter()
                                        .any(|ss| ss.season_number == s && ss.episode_count > e)
                                    {
                                        (Some(s), Some(e + 1))
                                    } else if detail
                                        .seasons
                                        .iter()
                                        .any(|ss| ss.season_number == s + 1)
                                    {
                                        (Some(s + 1), Some(1))
                                    } else {
                                        (Some(s), Some(e))
                                    }
                                } else {
                                    (Some(s), Some(e))
                                }
                            } else {
                                (first_season, None)
                            }
                        } else {
                            (first_season, None)
                        };
                        let _ = tx.send(EngineEvent::DetailLoaded(detail));
                        ctx.request_repaint();

                        if media_type == "tv" {
                            let loaded_eps = if let Some(snum) = target_season {
                                if offline_mode {
                                    if let Some(cached_eps) = load_offline_season_cache(id, snum) {
                                        Some((snum, cached_eps))
                                    } else if let Ok(eps) = engine.get_season_episodes(id, snum).await {
                                        if !matching_downloads.is_empty() {
                                            save_offline_season_cache(id, snum, &eps);
                                        }
                                        Some((snum, eps))
                                    } else {
                                        let synth = synthesize_offline_episodes_from_downloads(
                                            id,
                                            snum,
                                            &matching_downloads,
                                        );
                                        if synth.is_empty() {
                                            None
                                        } else {
                                            Some((snum, synth))
                                        }
                                    }
                                } else if let Ok(eps) = engine.get_season_episodes(id, snum).await {
                                    if !matching_downloads.is_empty() {
                                        save_offline_season_cache(id, snum, &eps);
                                    }
                                    Some((snum, eps))
                                } else if let Some(cached_eps) = load_offline_season_cache(id, snum) {
                                    Some((snum, cached_eps))
                                } else {
                                    let synth = synthesize_offline_episodes_from_downloads(
                                        id,
                                        snum,
                                        &matching_downloads,
                                    );
                                    if synth.is_empty() {
                                        None
                                    } else {
                                        Some((snum, synth))
                                    }
                                }
                            } else {
                                None
                            };
                            if let Some((snum, eps)) = loaded_eps {
                                let chosen_ep = target_ep_num
                                    .filter(|te| eps.iter().any(|ep| ep.episode_number == *te))
                                    .or_else(|| eps.first().map(|e| e.episode_number));
                                let _ = tx.send(EngineEvent::SeasonEpisodesLoaded(id, snum, eps));
                                ctx.request_repaint();
                                if !offline_mode && let (Some(imdb), Some(ep_num)) = (imdb_id, chosen_ep) {
                                    let key = format!("tv:{imdb}:{snum}:{ep_num}");
                                    match resolve_streams_for_app(
                                        &engine,
                                        &harbor_settings,
                                        "tv",
                                        &imdb,
                                        Some(snum),
                                        Some(ep_num),
                                        pref_audio.as_deref(),
                                        &source_health,
                                        debrid_cfg.as_ref(),
                                        Some((&native_title, native_year.as_deref(), Some(id))),
                                    )
                                    .await
                                    {
                                        Ok(streams) => {
                                            info!(
                                                media_type = "tv",
                                                imdb = %imdb,
                                                season = snum,
                                                episode = ep_num,
                                                count = streams.len(),
                                                "Resolved Detail streams"
                                            );
                                            let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                                            ctx.request_repaint();
                                        }
                                        Err(e) => {
                                            warn!(
                                                media_type = "tv",
                                                imdb = %imdb,
                                                season = snum,
                                                episode = ep_num,
                                                error = %e,
                                                "Detail stream resolution failed"
                                            );
                                            let _ = tx.send(EngineEvent::StreamsLoaded(key, Vec::new()));
                                            ctx.request_repaint();
                                        }
                                    }
                                } else {
                                    warn!(
                                        media_type = "tv",
                                        tmdb_id = id,
                                        season = snum,
                                        "Detail missing imdb_id or episode; skipping stream resolution"
                                    );
                                    let _ = tx.send(EngineEvent::StreamsLoaded(String::new(), Vec::new()));
                                    ctx.request_repaint();
                                }
                            } else {
                                warn!(
                                    media_type = "tv",
                                    tmdb_id = id,
                                    season = ?target_season,
                                    "Detail missing season or failed to load episodes; skipping stream resolution"
                                );
                                let _ = tx.send(EngineEvent::StreamsLoaded(String::new(), Vec::new()));
                                ctx.request_repaint();
                            }
                        } else if !offline_mode && let Some(imdb) = imdb_id {
                            let key = format!("movie:{imdb}");
                            match resolve_streams_for_app(
                                &engine,
                                &harbor_settings,
                                "movie",
                                &imdb,
                                None,
                                None,
                                pref_audio.as_deref(),
                                &source_health,
                                debrid_cfg.as_ref(),
                                Some((&native_title, native_year.as_deref(), Some(id))),
                            )
                            .await
                            {
                                Ok(streams) => {
                                    info!(
                                        media_type = "movie",
                                        imdb = %imdb,
                                        count = streams.len(),
                                        "Resolved Detail streams"
                                    );
                                    let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                                    ctx.request_repaint();
                                }
                                Err(e) => {
                                    warn!(
                                        media_type = "movie",
                                        imdb = %imdb,
                                        error = %e,
                                        "Detail stream resolution failed"
                                    );
                                    let _ = tx.send(EngineEvent::StreamsLoaded(key, Vec::new()));
                                    ctx.request_repaint();
                                }
                            }
                        } else {
                            warn!(
                                media_type = %media_type,
                                tmdb_id = id,
                                "Detail missing imdb_id; skipping stream resolution"
                            );
                            let _ = tx.send(EngineEvent::StreamsLoaded(String::new(), Vec::new()));
                            ctx.request_repaint();
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::DetailError(id, e.to_string()));
                        ctx.request_repaint();
                    }
                }
            });
        } else if effective_autoplay
            && let Some(p) = self.player.as_mut()
            && p.resolving_streams
        {
            p.resolving_streams = false;
            p.snapshot.buffering = false;
            p.buffer_alpha = 0.0;
            p.stream_error =
                Some("Streaming engine is still starting. Press Back and try again.".to_owned());
        }
    }

    pub fn load_season(&mut self, tv_id: u64, season_number: u32, ctx: &egui::Context) {
        if let Some(d) = self.detail.as_mut() {
            d.selected_season = season_number;
            d.loading_episodes = true;
            d.episodes.clear();
        }
        let offline_mode = self.detail_offline_mode;
        let matching_downloads: Vec<DownloadRecord> = self
            .downloads
            .iter()
            .filter(|r| r.tmdb_id == tv_id)
            .cloned()
            .collect();
        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                let eps = if offline_mode {
                    if let Some(cached) = load_offline_season_cache(tv_id, season_number) {
                        Some(cached)
                    } else if let Ok(live) = engine.get_season_episodes(tv_id, season_number).await {
                        if !matching_downloads.is_empty() {
                            save_offline_season_cache(tv_id, season_number, &live);
                        }
                        Some(live)
                    } else {
                        let synth = synthesize_offline_episodes_from_downloads(
                            tv_id,
                            season_number,
                            &matching_downloads,
                        );
                        (!synth.is_empty()).then_some(synth)
                    }
                } else if let Ok(live) = engine.get_season_episodes(tv_id, season_number).await {
                    if !matching_downloads.is_empty() {
                        save_offline_season_cache(tv_id, season_number, &live);
                    }
                    Some(live)
                } else if let Some(cached) = load_offline_season_cache(tv_id, season_number) {
                    Some(cached)
                } else {
                    let synth = synthesize_offline_episodes_from_downloads(
                        tv_id,
                        season_number,
                        &matching_downloads,
                    );
                    (!synth.is_empty()).then_some(synth)
                };
                if let Some(eps) = eps {
                    let _ = tx.send(EngineEvent::SeasonEpisodesLoaded(tv_id, season_number, eps));
                    ctx.request_repaint();
                }
            });
        }
    }

    /// Immediately switches to `Screen::Player` on frame 0 in a clean resolving/buffering
    /// state while stream resolution runs in the background — or plays instantaneously from
    /// disk with zero network buffering when a completed offline download exists.
    pub fn enter_player_resolving(
        &mut self,
        item: MediaItem,
        season: Option<u32>,
        episode: Option<u32>,
        episode_title: Option<String>,
        resume_pos: Option<f64>,
        ctx: &egui::Context,
    ) {
        self.enter_player_resolving_inner(
            item,
            season,
            episode,
            episode_title,
            resume_pos,
            false,
            ctx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn enter_player_resolving_inner(
        &mut self,
        item: MediaItem,
        season: Option<u32>,
        episode: Option<u32>,
        episode_title: Option<String>,
        resume_pos: Option<f64>,
        bypass_offline: bool,
        ctx: &egui::Context,
    ) {
        if !bypass_offline {
            let offline_match = match (season, episode) {
                (Some(s), Some(e)) => self.download_for_episode(item.id, s, e).cloned(),
                _ => self.download_for_movie(item.id).cloned(),
            };
            if let Some(rec) = offline_match
                && rec.has_playable_file()
            {
                self.play_offline_download_with_resume(&rec, resume_pos, ctx);
                return;
            }
        }
        if self.player.as_ref().is_some_and(|p| !p.resolving_streams) {
            self.flush_playback_progress();
        }
        self.mini_player.close();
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
            mpv.stop_async();
        }
        self.stop_preload_mpv();

        let was_fullscreen = self.player.as_ref().map(|p| p.is_fullscreen).unwrap_or(false);
        let resolved_episode = match (season, episode) {
            (Some(s), Some(e)) => self
                .detail
                .as_ref()
                .filter(|d| d.stub.id == item.id && d.stub.media_type == item.media_type)
                .and_then(|d| {
                    d.episodes
                        .iter()
                        .find(|ep| ep.season_number == s && ep.episode_number == e)
                        .cloned()
                        .or_else(|| {
                            d.selected_episode
                                .as_ref()
                                .filter(|ep| ep.season_number == s && ep.episode_number == e)
                                .cloned()
                        })
                })
                .or_else(|| {
                    Some(EpisodeItem {
                        episode_number: e,
                        season_number: s,
                        name: episode_title.unwrap_or_else(|| format!("Episode {e}")),
                        overview: String::new(),
                        still_url: None,
                        air_date: None,
                        runtime: None,
                        rating: 0.0,
                    })
                }),
            _ => None,
        };

        let effective_resume = resume_pos
            .or_else(|| self.store.resume_position(&item.media_type, item.id, season, episode));
        let init_pos = effective_resume.unwrap_or(0.0);
        let default_vol = self.effective_playback_volume();
        self.session_volume = Some(default_vol);
        let init_sub_delay = f64::from(self.settings_page.harbor.default_sub_offset_ms) / 1000.0;
        let selected_quality = self.store.settings.preferred_quality;
        let placeholder_source = StreamSource::default();
        let ladder = QualityLadderState::from_sources(
            selected_quality,
            self.bandwidth_mbps,
            &[],
            &placeholder_source,
        );
        let original_language = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id && d.stub.media_type == item.media_type)
            .and_then(|d| d.detail.as_ref())
            .and_then(|dt| dt.original_language.clone())
            .or_else(|| {
                self.store
                    .store
                    .get_cached_item_features(&item.media_type, item.id)
                    .ok()
                    .flatten()
                    .and_then(|f| f.original_language)
            });
        let now = Instant::now();

        info!(
            title = %item.title,
            media_type = %item.media_type,
            tmdb_id = item.id,
            season = ?season,
            episode = ?episode,
            resume_pos = ?resume_pos,
            "entered Screen::Player (resolving)"
        );

        self.player = Some(PlayerState {
            item,
            original_language,
            episode: resolved_episode,
            active_source: placeholder_source,
            selected_quality,
            available_sources: Vec::new(),
            resolving_streams: true,
            resolving_resume_pos: resume_pos,
            stream_info: None,
            stream_error: None,
            mpv_loaded_url: None,
            pending_seek_secs: effective_resume.filter(|s| *s > 5.0),
            resume_verify_secs: None,
            resume_verify_not_before: None,
            show_resume_flash: false,
            auto_upgrade_target: None,
            preload_info: None,
            preload_started: false,
            preload_ready_at: None,
            first_frame_at: None,
            mpv_idle_detected_at: None,
            mpv_idle_retry_count: 0,
            preferred_sub_lang: self.store.settings.last_subtitle_lang.clone(),
            external_subs: Vec::new(),
            active_ext_sub_path: None,
            downloading_sub_lang: None,
            searching_community_subs: false,
            sub_apply_attempts: 0,
            needs_sub_apply: true,
            needs_audio_apply: true,
            sub_delay_secs: init_sub_delay,
            audio_delay_secs: 0.0,
            last_toggled_sub_lang: None,
            native_sub_cues: Vec::new(),
            native_sub_active: false,
            sub_tried_ext_ids: HashSet::new(),
            sub_tried_emb_ids: HashSet::new(),
            sub_smart_applied_at_pos: None,
            sub_smart_seen_cue: false,
            sub_smart_auto_switches: 0,
            sub_smart_last_mpv_check: now,
            server_chooser_open: false,
            server_chooser_filter: ServerSourceFilter::All,
            ladder,
            stall_started_at: None,
            intro_segments: Vec::new(),
            theintrodb_segments: Vec::new(),
            fingerprint_intro_window: None,
            merged_chapters_count: 0,
            next_episode: None,
            next_ep_countdown: None,
            next_ep_cancelled: false,
            post_credits_rating_shown: false,
            next_ep_prewarmed_hash: None,
            next_ep_prewarm_started: false,
            next_ep_streams: Vec::new(),
            show_shortcuts: false,
            applied_cache_bytes: None,
            ttff_health_recorded: false,
            last_valid_time_pos: init_pos,
            last_time_progress_at: now,
            last_observed_time_pos: init_pos,
            was_frozen: true,
            notice: None,
            snapshot: PlaybackSnapshot {
                volume: default_vol,
                buffering: true,
                idle: true,
                ..Default::default()
            },
            last_poll: now,
            last_stats_poll: now,
            last_mouse_move: now,
            last_pointer_pos: None,
            osd_alpha: 1.0,
            buffer_alpha: 1.0,
            scrub_spring: Spring::new(0.0, 320.0, 28.0),
            drawer: PlayerDrawer::None,
            last_drawer: PlayerDrawer::None,
            drawer_spring: Spring::new(0.0, 520.0, 45.6),
            tracks_advanced_open: false,
            sub_variants_open: false,
            quality_btn_rect: None,
            tracks_btn_rect: None,
            speed_btn_rect: None,
            stats_btn_rect: None,
            center_flash: None,
            is_fullscreen: was_fullscreen,
            last_history_save: now,
            opened_at: now,
            ttff_ms: None,
            rebuffer_started_at: None,
            auto_skipped_segments: HashSet::new(),
            skip_pill_shown_at: None,
            watched_cache_cleaned: false,
            is_offline: false,
            offline_download_id: None,
            offline_watched_done: false,
            tried_stream_keys: HashSet::new(),
            failover_stall_started_at: None,
            auto_failover_count: 0,
            last_stream_started_at: now,
        });
        self.screen = Screen::Player;
        ctx.request_repaint();
    }

    pub fn resolve_current_detail_movie_streams(&mut self, ctx: &egui::Context) {
        let (imdb, media_id, hint_title, hint_year) = self
            .detail
            .as_ref()
            .map(|d| {
                let title = d
                    .detail
                    .as_ref()
                    .and_then(|dt| dt.english_title.clone())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| d.stub.title.clone());
                let year = d
                    .detail
                    .as_ref()
                    .and_then(|dt| dt.year.clone())
                    .or_else(|| d.stub.year.clone());
                (
                    d.detail.as_ref().and_then(|dt| dt.imdb_id.clone()),
                    d.stub.id,
                    title,
                    year,
                )
            })
            .unwrap_or((None, 0, String::new(), None));
        if let Some(d) = self.detail.as_mut() {
            d.loading_streams = true;
            d.streams.clear();
        }
        if let (Some(engine), Some(imdb)) = (self.engine.clone(), imdb) {
            let pref_audio = self.store.effective_audio_lang("movie", media_id);
            let source_health = self.store.list_source_health_scores();
            let debrid_cfg = self.store.debrid_config();
            let harbor_settings = self.settings_page.harbor.clone();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                let key = format!("movie:{imdb}");
                match resolve_streams_for_app(
                    &engine,
                    &harbor_settings,
                    "movie",
                    &imdb,
                    None,
                    None,
                    pref_audio.as_deref(),
                    &source_health,
                    debrid_cfg.as_ref(),
                    Some((&hint_title, hint_year.as_deref(), Some(media_id))),
                )
                .await
                {
                    Ok(streams) => {
                        let _ = tx.send(EngineEvent::StreamsLoaded(key, streams));
                    }
                    Err(e) => {
                        let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                    }
                }
                ctx.request_repaint();
            });
        } else if let Some(p) = self.player.as_mut()
            && p.resolving_streams
        {
            p.resolving_streams = false;
            p.snapshot.buffering = false;
            p.buffer_alpha = 0.0;
            p.stream_error = Some("No stream sources available for this title.".to_owned());
        }
    }

    pub fn select_episode_and_resolve(&mut self, ep: EpisodeItem, autoplay: bool, ctx: &egui::Context) {
        self.select_episode_and_resolve_with_resume(ep, autoplay, None, ctx);
    }

    pub fn select_episode_and_resolve_with_resume(
        &mut self,
        ep: EpisodeItem,
        autoplay: bool,
        resume_pos: Option<f64>,
        ctx: &egui::Context,
    ) {
        self.cancel_detail_preload();
        let ask_source = self
            .settings_page
            .harbor
            .play_behavior
            .eq_ignore_ascii_case("ask_source");
        let effective_autoplay = autoplay && !ask_source;
        let (imdb, media_id, stub_opt, detail_loading) = self
            .detail
            .as_ref()
            .map(|d| {
                (
                    d.detail.as_ref().and_then(|dt| dt.imdb_id.clone()),
                    d.stub.id,
                    Some(d.stub.clone()),
                    d.loading,
                )
            })
            .unwrap_or((None, 0, None, false));
        if let Some(d) = self.detail.as_mut() {
            d.resume_target_ep = Some((ep.season_number, ep.episode_number));
            d.selected_episode = Some(ep.clone());
            d.loading_streams = true;
            d.streams.clear();
            d.autoplay_when_ready = effective_autoplay;
        }
        if effective_autoplay
            && let Some(stub) = stub_opt
        {
            self.enter_player_resolving(
                stub,
                Some(ep.season_number),
                Some(ep.episode_number),
                Some(ep.name.clone()),
                resume_pos,
                ctx,
            );
            if self.player.as_ref().is_some_and(|p| p.is_offline) {
                if let Some(d) = self.detail.as_mut() {
                    d.autoplay_when_ready = false;
                    d.loading_streams = false;
                }
                return;
            }
        }
        if let (Some(engine), Some(imdb)) = (self.engine.clone(), imdb) {
            let (hint_title, hint_year) = self
                .detail
                .as_ref()
                .map(|d| {
                    let title = d
                        .detail
                        .as_ref()
                        .and_then(|dt| dt.english_title.clone())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| d.stub.title.clone());
                    let year = d
                        .detail
                        .as_ref()
                        .and_then(|dt| dt.year.clone())
                        .or_else(|| d.stub.year.clone());
                    (title, year)
                })
                .unwrap_or_default();
            let pref_audio = self.store.effective_audio_lang("tv", media_id);
            let source_health = self.store.list_source_health_scores();
            let debrid_cfg = self.store.debrid_config();
            let harbor_settings = self.settings_page.harbor.clone();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            self.runtime.spawn(async move {
                match resolve_streams_for_app(
                    &engine,
                    &harbor_settings,
                    "tv",
                    &imdb,
                    Some(ep.season_number),
                    Some(ep.episode_number),
                    pref_audio.as_deref(),
                    &source_health,
                    debrid_cfg.as_ref(),
                    Some((&hint_title, hint_year.as_deref(), Some(media_id))),
                )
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
        } else if !detail_loading
            && effective_autoplay
            && let Some(p) = self.player.as_mut()
            && p.resolving_streams
        {
            p.resolving_streams = false;
            p.snapshot.buffering = false;
            p.buffer_alpha = 0.0;
            p.stream_error = Some("No stream sources available for this episode.".to_owned());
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
        let mut ladder = QualityLadderState::from_sources(
            selected_quality,
            self.bandwidth_mbps,
            &all_sources,
            &source,
        );
        if selected_quality != PreferredQuality::Auto
            && let Some(tier) = QualityTier::from_quality_str(&source.quality)
                .or_else(|| QualityTier::from_preferred(selected_quality))
        {
            ladder.select_manual_tier(tier, Instant::now());
        } else if self.settings_page.harbor.auto_cap_quality_to_screen
            && let Some((w, h)) = detected_screen_resolution_px(ctx)
        {
            let cap = crate::ladder::max_tier_for_screen_pixels(w, h);
            ladder.max_auto_tier = Some(ladder.max_auto_tier.map_or(cap, |prev| prev.min(cap)));
        }
        let mut carry = PlaybackCarryOver {
            ladder: Some(ladder),
            ..Default::default()
        };
        if let Some(prev) = self.player.as_ref() {
            let same = !prev.resolving_streams
                && prev.item.id == item.id
                && prev.item.media_type == item.media_type
                && prev.episode.as_ref().map(|e| (e.season_number, e.episode_number))
                    == episode.as_ref().map(|e| (e.season_number, e.episode_number));
            if same {
                carry.intro_segments = prev.intro_segments.clone();
                carry.theintrodb_segments = prev.theintrodb_segments.clone();
                carry.fingerprint_intro_window = prev.fingerprint_intro_window;
                carry.merged_chapters_count = prev.merged_chapters_count;
                carry.next_episode = prev.next_episode.clone();
                carry.next_ep_streams = prev.next_ep_streams.clone();
                carry.next_ep_prewarmed_hash = prev.next_ep_prewarmed_hash.clone();
                carry.next_ep_prewarm_started = prev.next_ep_prewarm_started;
                carry.sub_delay_secs = prev.sub_delay_secs;
                carry.audio_delay_secs = prev.audio_delay_secs;
                carry.last_toggled_sub_lang = prev.last_toggled_sub_lang.clone();
                carry.native_sub_cues = prev.native_sub_cues.clone();
                carry.native_sub_active = prev.native_sub_active;
                carry.show_shortcuts = prev.show_shortcuts;
                carry.tried_stream_keys = prev.tried_stream_keys.clone();
                carry.auto_failover_count = prev.auto_failover_count;
            }
        }
        self.start_playback_inner(
            item,
            episode,
            source,
            selected_quality,
            all_sources,
            resume_secs,
            None,
            carry,
            ctx,
        );
    }

    fn is_hash_in_active_use(&self, hash: &str) -> bool {
        if hash.is_empty() {
            return false;
        }
        let player_match = self.player.as_ref().is_some_and(|p| {
            p.active_source.info_hash.eq_ignore_ascii_case(hash)
                || p.stream_info
                    .as_ref()
                    .is_some_and(|s| s.info_hash.eq_ignore_ascii_case(hash))
                || p.preload_info
                    .as_ref()
                    .is_some_and(|s| s.info_hash.eq_ignore_ascii_case(hash))
                || (p.preload_started
                    && p.auto_upgrade_target
                        .as_ref()
                        .is_some_and(|t| t.info_hash.eq_ignore_ascii_case(hash)))
                || p.next_ep_prewarmed_hash
                    .as_deref()
                    .is_some_and(|h| h.eq_ignore_ascii_case(hash))
        });
        let detail_preload_match = self.detail_preload.as_ref().is_some_and(|pre| {
            pre.stream_infohash_or_url.eq_ignore_ascii_case(hash)
                || pre
                    .active_stream
                    .as_ref()
                    .is_some_and(|s| s.info_hash.eq_ignore_ascii_case(hash))
        });
        let detail_prewarm_match = self
            .detail
            .as_ref()
            .and_then(|d| d.prewarmed_hash.as_deref())
            .is_some_and(|h| h.eq_ignore_ascii_case(hash));
        let home_match = self
            .home_prewarmed_hash
            .as_deref()
            .is_some_and(|h| h.eq_ignore_ascii_case(hash));
        player_match || detail_preload_match || detail_prewarm_match || home_match
    }

    fn stop_torrent_bg(&self, hash: String, reason: &'static str) {
        tracing::info!(info_hash = %hash, reason, "Stopping torrent in background");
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
        mut source: StreamSource,
        selected_quality: PreferredQuality,
        all_sources: Vec<StreamSource>,
        resume_secs: Option<f64>,
        auto_upgrade_target: Option<StreamSource>,
        carry: PlaybackCarryOver,
        ctx: &egui::Context,
    ) {
        // Carry over subtitle state ONLY when switching quality/dub for the same item/episode
        let prev_resolving = self.player.as_ref().is_some_and(|p| p.resolving_streams);
        let same_content = self
            .player
            .as_ref()
            .map(|prev| {
                !prev.resolving_streams
                    && prev.item.id == item.id
                    && prev.item.media_type == item.media_type
                    && prev.episode.as_ref().map(|e| (e.season_number, e.episode_number))
                        == episode.as_ref().map(|e| (e.season_number, e.episode_number))
            })
            .unwrap_or(false);

        // Flush previous playback progress BEFORE stopping mpv when switching episodes or movies.
        if self.player.is_some() && !same_content && !prev_resolving {
            self.flush_playback_progress();
        }

        self.mini_player.close();
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        if let Some(d) = self.detail.as_mut() {
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
            d.trailer_ui_fade = 0.0;
            d.trailer_video_alpha = 0.0;
        }

        let (
            carried_sub_lang,
            carried_ext_subs,
            carried_ext_sub_path,
            carried_native_cues,
            carried_native_active,
        ) = if same_content {
            self.player
                .as_ref()
                .map(|p| {
                    let same_stream =
                        stream_source_key(&p.active_source) == stream_source_key(&source);
                    (
                        p.preferred_sub_lang.clone(),
                        p.external_subs.clone(),
                        if same_stream {
                            p.active_ext_sub_path.clone()
                        } else {
                            None
                        },
                        p.native_sub_cues.clone(),
                        p.native_sub_active,
                    )
                })
                .unwrap_or((None, Vec::new(), None, Vec::new(), false))
        } else {
            (
                self.store.settings.last_subtitle_lang.clone(),
                Vec::new(),
                None,
                Vec::new(),
                false,
            )
        };
        let stream_changed_on_swap = same_content
            && self
                .player
                .as_ref()
                .is_some_and(|p| stream_source_key(&p.active_source) != stream_source_key(&source));

        let season = episode.as_ref().map(|e| e.season_number);
        let ep_num = episode.as_ref().map(|e| e.episode_number);

        // Check if Detail page pre-buffering already warmed or is warming this exact stream
        let mut preloaded_active_stream: Option<ActiveStreamInfo> = None;
        let mut preload_in_flight_match = false;
        let preload_matches = self.detail_preload.as_ref().is_some_and(|pre| {
            pre.media_id == item.id
                && pre.media_type == item.media_type
                && pre.season == season
                && pre.episode == ep_num
                && (pre.stream_infohash_or_url == source.info_hash
                    || source
                        .direct_url
                        .as_deref()
                        .is_some_and(|u| u == pre.stream_infohash_or_url))
        });
        if preload_matches {
            if let Some(pre) = self.detail_preload.take() {
                if let Some(url) = pre.resolved_direct_url {
                    source.direct_url = Some(url);
                    if source.http_headers.is_empty() && !pre.http_headers.is_empty() {
                        source.http_headers = pre.http_headers;
                    }
                    if let Some(prov) = pre.resolved_debrid_provider {
                        source.debrid_provider = Some(prov);
                        source.is_debrid_cached = true;
                    }
                    info!(
                        info_hash = %source.info_hash,
                        is_http_cdn = source.is_http_cdn,
                        preloaded_resume_secs = format_args!("{:.1}", pre.resume_secs),
                        "Instant zero-wait direct URL handoff from detail pre-buffer"
                    );
                } else if let Some(info) = pre.active_stream {
                    info!(
                        info_hash = %info.info_hash,
                        downloaded_bytes = info.downloaded_bytes,
                        preloaded_resume_secs = format_args!("{:.1}", pre.resume_secs),
                        "Instant zero-wait P2P handoff from detail pre-buffer"
                    );
                    preloaded_active_stream = Some(info);
                } else if pre.in_flight {
                    preload_in_flight_match = true;
                    self.detail_preload = Some(pre);
                    info!(
                        info_hash = %source.info_hash,
                        "Attaching playback to in-flight detail pre-buffer without duplicate start"
                    );
                }
            }
            if let Some(d) = self.detail.as_mut()
                && d.prewarmed_hash.as_deref() == Some(source.info_hash.as_str())
            {
                d.prewarmed_hash = None;
            }
        } else {
            self.cancel_detail_preload();
        }

        // Keep matching pre-warmed detail/home torrent alive; stop mismatched pre-warmed torrents
        if let Some(d) = self.detail.as_mut()
            && let Some(pre_h) = d.prewarmed_hash.take()
            && !pre_h.eq_ignore_ascii_case(&source.info_hash)
            && !self.is_hash_in_active_use(&pre_h)
        {
            self.stop_torrent_bg(pre_h, "playback_replace_detail_prewarm");
        }
        if let Some(home_h) = self.home_prewarmed_hash.take()
            && !home_h.eq_ignore_ascii_case(&source.info_hash)
            && !self.is_hash_in_active_use(&home_h)
        {
            self.stop_torrent_bg(home_h, "playback_replace_home_prewarm");
        }

        // Stop previous active stream, preload torrent & unused next-ep prewarm so zero torrents leak
        let mut to_stop: Vec<String> = Vec::new();
        if let Some(prev_p) = self.player.as_ref() {
            if let Some(prev) = prev_p.stream_info.as_ref()
                && prev.info_hash != source.info_hash
            {
                to_stop.push(prev.info_hash.clone());
            } else if !prev_p.active_source.is_http_cdn
                && !prev_p.active_source.info_hash.is_empty()
                && prev_p.active_source.info_hash != source.info_hash
            {
                to_stop.push(prev_p.active_source.info_hash.clone());
            }
            if let Some(pre) = prev_p.preload_info.as_ref() {
                if pre.info_hash != source.info_hash && !to_stop.contains(&pre.info_hash) {
                    to_stop.push(pre.info_hash.clone());
                }
            } else if prev_p.preload_started
                && let Some(t) = prev_p.auto_upgrade_target.as_ref()
                && t.info_hash != source.info_hash
                && !to_stop.contains(&t.info_hash)
            {
                to_stop.push(t.info_hash.clone());
            }
            if let Some(next_h) = prev_p.next_ep_prewarmed_hash.as_deref()
                && !next_h.is_empty()
                && next_h != source.info_hash
                && !same_content
                && !to_stop.contains(&next_h.to_owned())
            {
                to_stop.push(next_h.to_owned());
            }
        }
        for hash in to_stop {
            self.stop_torrent_bg(hash, "playback_replace_prev_player");
        }

        // Resolve saved resume position BEFORE record_watch so we never lose it!
        let same_content_pos = if same_content {
            let prev_pos = self
                .player
                .as_ref()
                .map(|p| p.snapshot.time_pos.max(p.last_valid_time_pos))
                .unwrap_or(0.0);
            let live_pos = self
                .mpv
                .as_ref()
                .map(|mpv| mpv.snapshot(false).time_pos)
                .unwrap_or(0.0);
            let best = prev_pos.max(live_pos);
            (best > 1.0).then_some(best)
        } else {
            None
        };
        let effective_resume = match (resume_secs, same_content_pos) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => self
                .store
                .resume_position(&item.media_type, item.id, season, ep_num),
        };

        info!(
            title = %item.title,
            media_type = %item.media_type,
            tmdb_id = item.id,
            season = ?season,
            episode = ?ep_num,
            quality = %source.quality,
            info_hash = %source.info_hash,
            debrid_cached = source.is_debrid_cached,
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
        self.history_rev = self.history_rev.wrapping_add(1);
        self.active_media_for_signals = Some(item.clone());

        let info_hash = source.info_hash.clone();
        let file_idx = source.file_idx;
        let trackers = source.trackers.clone();
        let direct_url = source.direct_url.clone();
        let is_debrid_cached = source.is_debrid_cached;
        let was_fullscreen = self.player.as_ref().map(|p| p.is_fullscreen).unwrap_or(false);
        let need_sub_fetch =
            !same_content || stream_changed_on_swap || carried_ext_subs.is_empty();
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

        let ladder = carry.ladder.unwrap_or_else(|| {
            let mut l = QualityLadderState::from_sources(
                selected_quality,
                self.bandwidth_mbps,
                &all_sources,
                &source,
            );
            if selected_quality == PreferredQuality::Auto
                && self.settings_page.harbor.auto_cap_quality_to_screen
                && let Some((w, h)) = detected_screen_resolution_px(ctx)
            {
                let cap = crate::ladder::max_tier_for_screen_pixels(w, h);
                l.max_auto_tier = Some(l.max_auto_tier.map_or(cap, |prev| prev.min(cap)));
            }
            l
        });
        let (intro_segments, theintrodb_segments, fp_window) = if same_content {
            (
                carry.intro_segments,
                carry.theintrodb_segments,
                carry.fingerprint_intro_window,
            )
        } else {
            let cached = self
                .store
                .get_show_intros(item.id, season.unwrap_or(0), ep_num.unwrap_or(0));
            (cached.clone(), cached, None)
        };
        let next_episode = if same_content {
            carry.next_episode
        } else if item.media_type == "tv" {
            episode.as_ref().and_then(|ep| {
                self.detail
                    .as_ref()
                    .filter(|d| d.stub.id == item.id)
                    .and_then(|d| find_next_episode_in_list(&d.episodes, ep))
            })
        } else {
            None
        };

        let tiny_storage = self.store.tiny_storage_mode();
        let init_cache_bytes = adaptive_mpv_cache_bytes(
            self.bandwidth_mbps,
            None,
            is_debrid_cached || direct_url.is_some(),
            tiny_storage,
        );
        let harbor = self.settings_page.harbor.clone();
        let default_vol = self.effective_playback_volume();
        self.session_volume = Some(default_vol);
        let init_sub_delay = if same_content {
            carry.sub_delay_secs
        } else {
            f64::from(harbor.default_sub_offset_ms) / 1000.0
        };
        let resume_threshold = if same_content { 1.0 } else { 5.0 };
        let resume_target = effective_resume.filter(|s| *s > resume_threshold);
        let is_anime = infer_is_anime(&item, self.detail.as_ref());
        let height_px = stream_quality_height_px(&source.quality);
        let mut loaded_url: Option<String> = None;
        let mut initial_center_flash: Option<(Icon, Option<String>, Instant)> = None;
        let mut initial_notice: Option<(String, Instant)> = None;
        let mut show_resume_flash = !same_content && resume_target.is_some();
        let ready_target: Option<(String, String)> = direct_url
            .as_ref()
            .map(|url| (stream_source_key(&source), url.clone()))
            .or_else(|| {
                preloaded_active_stream
                    .as_ref()
                    .map(|info| (info_hash.clone(), info.stream_url.clone()))
            });
        let (pending_seek_secs, resume_verify_secs) = if let Some((_, ref url)) = ready_target {
            loaded_url = Some(url.clone());
            if show_resume_flash {
                if let Some(secs) = resume_target {
                    let label = format!("Resuming {}", format_time(secs));
                    initial_center_flash =
                        Some((Icon::Play, Some(label.clone()), Instant::now()));
                    initial_notice = Some((label, Instant::now()));
                }
                show_resume_flash = false;
            }
            (None, resume_target)
        } else {
            (resume_target, None)
        };

        let need_intro_fetch = !same_content;
        let need_next_ep_fetch =
            !same_content && item.media_type == "tv" && next_episode.is_none();
        let cur_episode_for_next = episode.clone();

        let original_language = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id && d.stub.media_type == item.media_type)
            .and_then(|d| d.detail.as_ref())
            .and_then(|dt| dt.original_language.clone())
            .or_else(|| {
                self.store
                    .store
                    .get_cached_item_features(&item.media_type, item.id)
                    .ok()
                    .flatten()
                    .and_then(|f| f.original_language)
            });
        let mut tried_stream_keys = if same_content {
            carry.tried_stream_keys
        } else {
            HashSet::new()
        };
        tried_stream_keys.insert(stream_source_key(&source));
        let auto_failover_count = if same_content {
            carry.auto_failover_count
        } else {
            0
        };
        let now_started = Instant::now();
        // Transition Screen::Player & populate PlayerState immediately on frame 0 (<16ms)
        // before dispatching non-blocking mpv / preload_mpv commands and background tasks.
        self.player = Some(PlayerState {
            item,
            original_language,
            episode,
            active_source: source.clone(),
            selected_quality,
            available_sources: all_sources,
            resolving_streams: false,
            resolving_resume_pos: None,
            stream_info: preloaded_active_stream.clone(),
            stream_error: None,
            mpv_loaded_url: loaded_url,
            pending_seek_secs,
            resume_verify_secs,
            resume_verify_not_before: resume_verify_secs
                .map(|_| now_started + Duration::from_millis(500)),
            show_resume_flash,
            auto_upgrade_target,
            preload_info: None,
            preload_started: false,
            preload_ready_at: None,
            first_frame_at: None,
            mpv_idle_detected_at: None,
            mpv_idle_retry_count: 0,
            preferred_sub_lang: carried_sub_lang,
            external_subs: carried_ext_subs,
            active_ext_sub_path: carried_ext_sub_path,
            downloading_sub_lang: None,
            searching_community_subs: need_sub_fetch && self.engine.is_some(),
            sub_apply_attempts: 0,
            needs_sub_apply: !carried_native_active,
            needs_audio_apply: true,
            sub_delay_secs: init_sub_delay,
            audio_delay_secs: if same_content { carry.audio_delay_secs } else { 0.0 },
            last_toggled_sub_lang: carry.last_toggled_sub_lang,
            native_sub_cues: carried_native_cues,
            native_sub_active: carried_native_active,
            sub_tried_ext_ids: HashSet::new(),
            sub_tried_emb_ids: HashSet::new(),
            sub_smart_applied_at_pos: None,
            sub_smart_seen_cue: false,
            sub_smart_auto_switches: 0,
            sub_smart_last_mpv_check: Instant::now(),
            server_chooser_open: false,
            server_chooser_filter: ServerSourceFilter::All,
            ladder,
            stall_started_at: None,
            intro_segments,
            theintrodb_segments,
            fingerprint_intro_window: fp_window,
            merged_chapters_count: if same_content { carry.merged_chapters_count } else { 0 },
            next_episode,
            next_ep_countdown: None,
            next_ep_cancelled: false,
            post_credits_rating_shown: false,
            next_ep_prewarmed_hash: if same_content {
                carry.next_ep_prewarmed_hash
            } else {
                None
            },
            next_ep_prewarm_started: if same_content {
                carry.next_ep_prewarm_started
            } else {
                false
            },
            next_ep_streams: if same_content { carry.next_ep_streams } else { Vec::new() },
            show_shortcuts: carry.show_shortcuts,
            applied_cache_bytes: Some(init_cache_bytes),
            ttff_health_recorded: false,
            last_valid_time_pos: init_pos,
            last_time_progress_at: Instant::now(),
            last_observed_time_pos: init_pos,
            was_frozen: true,
            notice: initial_notice,
            snapshot: PlaybackSnapshot {
                volume: default_vol,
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
            tracks_advanced_open: false,
            sub_variants_open: false,
            quality_btn_rect: None,
            tracks_btn_rect: None,
            speed_btn_rect: None,
            stats_btn_rect: None,
            center_flash: initial_center_flash,
            is_fullscreen: was_fullscreen,
            last_history_save: Instant::now(),
            opened_at: Instant::now(),
            ttff_ms: None,
            rebuffer_started_at: None,
            auto_skipped_segments: HashSet::new(),
            skip_pill_shown_at: None,
            watched_cache_cleaned: false,
            is_offline: false,
            offline_download_id: None,
            offline_watched_done: false,
            tried_stream_keys,
            failover_stall_started_at: None,
            auto_failover_count,
            last_stream_started_at: now_started,
        });
        self.screen = Screen::Player;
        self.sync_streamer_storage_mode();
        ctx.request_repaint();

        if let Some((handoff_key, url)) = ready_target {
            if let Some(mpv) = &self.mpv {
                apply_harbor_to_mpv(mpv, &harbor, is_anime, height_px);
                if !same_content {
                    mpv.set_volume(default_vol);
                    mpv.set_sub_delay(init_sub_delay);
                }
            }
            self.start_or_handoff_mpv_url(
                &handoff_key,
                &url,
                &source.http_headers,
                source.is_http_cdn,
                resume_target,
                init_cache_bytes,
                &harbor,
                is_anime,
                height_px,
                same_content,
                default_vol,
                init_sub_delay,
            );
        } else {
            self.stop_preload_mpv();
            if let Some(mpv) = &self.mpv {
                mpv.stop_async();
                apply_harbor_to_mpv(mpv, &harbor, is_anime, height_px);
                mpv.set_cache_bytes(init_cache_bytes);
                if !same_content {
                    mpv.set_volume(default_vol);
                    mpv.set_sub_delay(init_sub_delay);
                }
            }
        }

        // Immediately cancel any speculative background warming for this hash so it NEVER steals
        // P2P peer bandwidth from mpv's real HTTP Range request on playback start / handoff.
        if !source.is_http_cdn
            && !info_hash.is_empty()
            && let Some(engine) = self.engine.clone()
        {
            let cancel_hash = info_hash.clone();
            self.runtime.spawn(async move {
                engine.current_streamer().await.cancel_warming(&cancel_hash).await;
            });
        }

        let debrid_cfg = self.store.debrid_config();
        if let Some(engine) = self.engine.clone() {
            if direct_url.is_none()
                && preloaded_active_stream.is_none()
                && !preload_in_flight_match
            {
                let tx = self.tx.clone();
                let ctx_s = ctx.clone();
                let eng_s = engine.clone();
                let src_for_debrid = source;
                self.runtime.spawn(async move {
                    if is_debrid_cached
                        && let Some(cfg) = debrid_cfg.as_ref()
                    {
                        match eng_s.resolve_debrid_stream(cfg, &src_for_debrid).await {
                            Ok(resolved) => {
                                let _ = tx.send(EngineEvent::DebridStreamReady {
                                    info_hash,
                                    resolved,
                                });
                                ctx_s.request_repaint();
                                return;
                            }
                            Err(e) => {
                                warn!(
                                    error = %e,
                                    info_hash = %info_hash,
                                    "Debrid resolve failed; falling back to P2P stream"
                                );
                            }
                        }
                    }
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
            }

            if need_sub_fetch || need_intro_fetch {
                let tx_sub = self.tx.clone();
                let ctx_sub = ctx.clone();
                let eng_sub = engine.clone();
                let store_clone = self.store.store_clone();
                let imdb_hint = detail_imdb.clone();
                let title_sub = sub_title.clone();
                let mt_sub = sub_media_type.clone();
                self.runtime.spawn(async move {
                    let imdb = match imdb_hint {
                        Some(id) => Some(id),
                        None => eng_sub
                            .get_media_detail(&mt_sub, sub_tmdb_id)
                            .await
                            .ok()
                            .and_then(|d| d.imdb_id),
                    };
                    if need_sub_fetch
                        && let Some(imdb_id) = imdb.as_deref()
                    {
                        let subs = eng_sub
                            .fetch_subtitles(
                                &mt_sub,
                                imdb_id,
                                sub_tmdb_id,
                                &title_sub,
                                season,
                                ep_num,
                                sub_release_hint.as_deref(),
                            )
                            .await;
                        let _ = tx_sub.send(EngineEvent::SubtitlesLoaded(subs));
                        ctx_sub.request_repaint();
                    }
                    if need_intro_fetch {
                        let s_val = season.unwrap_or(0);
                        let e_val = ep_num.unwrap_or(0);
                        let mut query = if mt_sub == "tv" && s_val > 0 && e_val > 0 {
                            TheIntroDbQuery::episode(sub_tmdb_id, s_val, e_val)
                        } else {
                            TheIntroDbQuery::movie(sub_tmdb_id)
                        };
                        if let Some(imdb_id) = imdb {
                            query = query.with_imdb_id(imdb_id);
                        }
                        if let Ok(segments) = eng_sub.fetch_intro_segments(&query).await
                            && !segments.is_empty()
                        {
                            let _ = store_clone.put_show_intros(
                                sub_tmdb_id,
                                s_val,
                                e_val,
                                &segments,
                            );
                            let _ = tx_sub.send(EngineEvent::IntroSegmentsLoaded {
                                tmdb_id: sub_tmdb_id,
                                season: s_val,
                                episode: e_val,
                                segments,
                            });
                            ctx_sub.request_repaint();
                        }
                    }
                });
            }

            if need_next_ep_fetch
                && let Some(cur_ep) = cur_episode_for_next
            {
                let tx_ep = self.tx.clone();
                let ctx_ep = ctx.clone();
                let eng_ep = engine;
                self.runtime.spawn(async move {
                    let mut next_ep = None;
                    if let Ok(eps) = eng_ep
                        .get_season_episodes(sub_tmdb_id, cur_ep.season_number)
                        .await
                    {
                        next_ep = find_next_episode_in_list(&eps, &cur_ep);
                    }
                    if next_ep.is_none()
                        && let Ok(next_season_eps) = eng_ep
                            .get_season_episodes(sub_tmdb_id, cur_ep.season_number + 1)
                            .await
                    {
                        next_ep = next_season_eps.into_iter().min_by_key(|e| e.episode_number);
                    }
                    let _ = tx_ep.send(EngineEvent::NextEpisodeLoaded {
                        tmdb_id: sub_tmdb_id,
                        season: cur_ep.season_number,
                        episode: cur_ep.episode_number,
                        next_episode: next_ep,
                    });
                    ctx_ep.request_repaint();
                });
            }
        }
    }

    pub fn spawn_subtitle_fetch(
        &self,
        item: &MediaItem,
        episode: Option<&EpisodeItem>,
        release_hint: Option<String>,
        ctx: &egui::Context,
    ) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let detail_imdb = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id && d.stub.media_type == item.media_type)
            .and_then(|d| d.detail.as_ref())
            .and_then(|d| d.imdb_id.clone());
        let tx_sub = self.tx.clone();
        let ctx_sub = ctx.clone();
        let mt_sub = item.media_type.clone();
        let tmdb_id = item.id;
        let title_sub = item.title.clone();
        let season = episode.map(|e| e.season_number);
        let ep_num = episode.map(|e| e.episode_number);
        self.runtime.spawn(async move {
            let imdb = match detail_imdb {
                Some(id) => Some(id),
                None => engine
                    .get_media_detail(&mt_sub, tmdb_id)
                    .await
                    .ok()
                    .and_then(|d| d.imdb_id),
            };
            let subs = if let Some(imdb_id) = imdb.as_deref() {
                engine
                    .fetch_subtitles(
                        &mt_sub,
                        imdb_id,
                        tmdb_id,
                        &title_sub,
                        season,
                        ep_num,
                        release_hint.as_deref(),
                    )
                    .await
            } else {
                Vec::new()
            };
            let _ = tx_sub.send(EngineEvent::SubtitlesLoaded(subs));
            ctx_sub.request_repaint();
        });
    }

    /// Downloads an external open-source subtitle asynchronously, parses text cues via
    /// `velvet_core::subtitles::parse_subtitle_cues`, and stores them in `p.native_sub_cues`
    /// while keeping mpv `sid=no` for zero-buffering subtitle switching.
    pub fn select_external_subtitle(&mut self, sub: ExternalSubtitle, ctx: &egui::Context) {
        let lang_code = sub.lang_code.clone();
        let sub_id = sub.id.clone();
        if let Some(p) = self.player.as_mut() {
            if p.preferred_sub_lang.as_deref() != Some(lang_code.as_str()) {
                p.sub_tried_ext_ids.clear();
                p.sub_tried_emb_ids.clear();
                p.sub_smart_auto_switches = 0;
            }
            p.sub_tried_ext_ids.insert(sub_id.clone());
            p.sub_smart_applied_at_pos = None;
            p.sub_smart_seen_cue = false;
            // If already downloaded & cached for this exact community candidate ID, parse & apply instantly!
            if let Some((cached_id, _, cached_path)) = p.active_ext_sub_path.as_ref()
                && cached_id == &sub_id
                && cached_path.exists()
            {
                if let Ok(raw) = std::fs::read_to_string(cached_path) {
                    let cues = parse_subtitle_cues(&raw);
                    if !cues.is_empty() {
                        p.native_sub_cues = cues;
                        p.native_sub_active = true;
                        p.preferred_sub_lang = Some(lang_code);
                        p.sub_apply_attempts = 0;
                        p.needs_sub_apply = false;
                        if let Some(mpv) = &self.mpv {
                            mpv.clear_subtitles();
                        }
                        return;
                    }
                }
                let mpv_ready = !p.snapshot.idle
                    && !p.snapshot.buffering
                    && p.snapshot.duration > 1.0
                    && !p.snapshot.audio_tracks.is_empty();
                p.native_sub_active = false;
                p.native_sub_cues.clear();
                if mpv_ready && let Some(mpv) = &self.mpv {
                    mpv.add_external_sub(&cached_path.to_string_lossy());
                    mpv.set_sub_delay(p.sub_delay_secs);
                }
                p.preferred_sub_lang = Some(lang_code);
                p.sub_apply_attempts = 0;
                p.needs_sub_apply = !mpv_ready;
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
                        let cues = parse_subtitle_cues(&content);
                        let dir = std::env::temp_dir().join("velvet_subs");
                        let _ = std::fs::create_dir_all(&dir);
                        let safe_id: String = sub_id
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                            .collect();
                        let ext = if content.trim_start().starts_with("WEBVTT") {
                            "vtt"
                        } else if content.contains("[Script Info]") || content.contains("Dialogue:") {
                            "ass"
                        } else {
                            "srt"
                        };
                        let path = dir.join(format!("{safe_id}.{ext}"));
                        if let Err(e) = std::fs::write(&path, content.as_bytes()) {
                            warn!(error = %e, path = %path.display(), "Failed writing external subtitle");
                            let _ = tx.send(EngineEvent::ExternalSubFailed(lang_code));
                        } else {
                            let _ = tx.send(EngineEvent::ExternalSubReady(
                                sub_id, lang_code, path, cues,
                            ));
                        }
                        ctx.request_repaint();
                    }
                    Err(e) => {
                        warn!(error = %e, url = %sub.url, "Failed downloading external subtitle");
                        let _ = tx.send(EngineEvent::ExternalSubFailed(lang_code));
                        ctx.request_repaint();
                    }
                }
            });
        }
    }

    /// Disables both native egui text subtitles and mpv `sid` subtitles cleanly.
    #[allow(dead_code)]
    pub fn disable_subtitles(&mut self) {
        if let Some(mpv) = &self.mpv {
            mpv.clear_subtitles();
        }
        if let Some(p) = self.player.as_mut() {
            if let Some(prev) = p.preferred_sub_lang.take() {
                p.last_toggled_sub_lang = Some(prev);
            }
            p.native_sub_active = false;
            p.downloading_sub_lang = None;
            p.needs_sub_apply = false;
            p.sub_tried_ext_ids.clear();
            p.sub_tried_emb_ids.clear();
            p.sub_smart_applied_at_pos = None;
            p.sub_smart_seen_cue = false;
            p.sub_smart_auto_switches = 0;
            p.notice = Some(("Subtitles: Off".to_owned(), Instant::now()));
        }
        self.store.settings.last_subtitle_lang = None;
        self.store.save_settings();
    }

    /// Activates an embedded track via mpv `sid` (for bitmap PGS/VOBSUB tracks or fallback
    /// when no native text cues are available).
    #[allow(dead_code)]
    pub fn select_embedded_subtitle(&mut self, track_id: i64, lang_code: String) {
        if let Some(mpv) = &self.mpv {
            mpv.set_sub_track(Some(track_id));
        }
        if let Some(p) = self.player.as_mut() {
            if p.preferred_sub_lang.as_deref() != Some(lang_code.as_str()) {
                p.sub_tried_ext_ids.clear();
                p.sub_tried_emb_ids.clear();
                p.sub_smart_auto_switches = 0;
            }
            p.sub_tried_emb_ids.insert(track_id);
            p.sub_smart_applied_at_pos = None;
            p.sub_smart_seen_cue = false;
            p.native_sub_active = false;
            p.native_sub_cues.clear();
            p.preferred_sub_lang = Some(lang_code.clone());
            p.active_ext_sub_path = None;
            p.downloading_sub_lang = None;
            p.needs_sub_apply = false;
        }
        self.store.settings.last_subtitle_lang = Some(lang_code);
        self.store.save_settings();
    }

    /// Parses raw `.srt`/`.vtt`/`.ass` subtitle text into `native_sub_cues`, enables native
    /// subtitle rendering, and keeps mpv `sid=no` so switching never triggers demuxer buffering.
    #[allow(dead_code)]
    pub fn activate_native_subtitle_cues(
        &mut self,
        sub_id: String,
        lang_code: String,
        path: PathBuf,
        raw_content: &str,
    ) {
        let cues = parse_subtitle_cues(raw_content);
        if let Some(mpv) = &self.mpv {
            mpv.clear_subtitles();
        }
        if let Some(p) = self.player.as_mut() {
            if p.preferred_sub_lang.as_deref() != Some(lang_code.as_str()) {
                p.sub_tried_ext_ids.clear();
                p.sub_tried_emb_ids.clear();
                p.sub_smart_auto_switches = 0;
            }
            p.sub_tried_ext_ids.insert(sub_id.clone());
            p.sub_smart_applied_at_pos = None;
            p.sub_smart_seen_cue = false;
            p.active_ext_sub_path = Some((sub_id, lang_code.clone(), path));
            p.preferred_sub_lang = Some(lang_code.clone());
            p.native_sub_cues = cues;
            p.native_sub_active = !p.native_sub_cues.is_empty();
            p.downloading_sub_lang = None;
            p.needs_sub_apply = false;
        }
        self.store.settings.last_subtitle_lang = Some(lang_code);
        self.store.save_settings();
    }

    /// Attempts to switch to the next untried subtitle variant (external or embedded) for
    /// the currently active subtitle language. Returns `true` if a variant switch was initiated.
    pub fn try_switch_next_subtitle_variant(&mut self, ctx: &egui::Context) -> bool {
        const MAX_AUTO_SWITCHES: u8 = 4;

        enum NextVariant {
            External(ExternalSubtitle),
            Embedded(i64, String),
        }

        let next = {
            let Some(p) = self.player.as_mut() else {
                return false;
            };
            if p.sub_smart_auto_switches >= MAX_AUTO_SWITCHES {
                return false;
            }
            let Some(lang) = p.preferred_sub_lang.clone() else {
                return false;
            };

            let mut ext_candidates: Vec<ExternalSubtitle> = p
                .external_subs
                .iter()
                .filter(|s| s.lang_code == lang && !p.sub_tried_ext_ids.contains(&s.id))
                .cloned()
                .collect();
            ext_candidates.sort_by(|a, b| {
                b.is_synced
                    .cmp(&a.is_synced)
                    .then_with(|| b.score.cmp(&a.score))
                    .then_with(|| a.hearing_impaired.cmp(&b.hearing_impaired))
                    .then_with(|| a.id.cmp(&b.id))
            });

            if let Some(ext) = ext_candidates.into_iter().next() {
                p.sub_smart_auto_switches = p.sub_smart_auto_switches.saturating_add(1);
                p.sub_tried_ext_ids.insert(ext.id.clone());
                p.sub_smart_applied_at_pos = None;
                p.sub_smart_seen_cue = false;
                p.notice = Some((
                    format!("Switched {} subtitle variant", lang.to_uppercase()),
                    Instant::now(),
                ));
                Some(NextVariant::External(ext))
            } else {
                let emb_tid = p
                    .snapshot
                    .sub_tracks
                    .iter()
                    .find(|t| {
                        crate::mpv_gl::normalize_sub_lang(t.lang.as_deref(), t.title.as_deref()).0
                            == lang
                            && !p.sub_tried_emb_ids.contains(&t.id)
                    })
                    .map(|t| t.id);
                if let Some(tid) = emb_tid {
                    p.sub_smart_auto_switches = p.sub_smart_auto_switches.saturating_add(1);
                    p.sub_tried_emb_ids.insert(tid);
                    p.sub_smart_applied_at_pos = None;
                    p.sub_smart_seen_cue = false;
                    p.notice = Some((
                        format!("Switched {} subtitle variant", lang.to_uppercase()),
                        Instant::now(),
                    ));
                    Some(NextVariant::Embedded(tid, lang))
                } else {
                    None
                }
            }
        };

        match next {
            Some(NextVariant::External(ext)) => {
                self.select_external_subtitle(ext, ctx);
                true
            }
            Some(NextVariant::Embedded(tid, lang)) => {
                self.select_embedded_subtitle(tid, lang);
                true
            }
            None => false,
        }
    }

    /// Smart subtitle monitor: when a subtitle is active during playback but no cues are
    /// displayed, automatically switches to the next variant for that language.
    pub fn poll_smart_subtitle_fallback(&mut self, ctx: &egui::Context) {
        const MAX_AUTO_SWITCHES: u8 = 4;
        const NO_CUE_WINDOW_SECS: f64 = 25.0;
        const FAST_DEAD_WINDOW_ELAPSED_SECS: f64 = 6.0;
        const FAST_LOOKAHEAD_SECS: f64 = 120.0;

        let should_switch = {
            let Some(p) = self.player.as_mut() else {
                return;
            };
            if p.preferred_sub_lang.is_none()
                || p.downloading_sub_lang.is_some()
                || p.sub_smart_seen_cue
                || p.sub_smart_auto_switches >= MAX_AUTO_SWITCHES
            {
                return;
            }
            let snap = &p.snapshot;
            if snap.idle || snap.paused || snap.buffering || snap.duration <= 30.0 {
                return;
            }

            let t = snap.time_pos;
            if p.native_sub_active {
                if !crate::subtitle_renderer::active_cues_at(&p.native_sub_cues, t, p.sub_delay_secs)
                    .is_empty()
                {
                    p.sub_smart_seen_cue = true;
                    return;
                }
            } else if p.sub_smart_last_mpv_check.elapsed() >= Duration::from_millis(500) {
                p.sub_smart_last_mpv_check = Instant::now();
                if let Some(mpv) = &self.mpv
                    && let Some(text) = mpv.current_sub_text()
                    && !text.trim().is_empty()
                {
                    p.sub_smart_seen_cue = true;
                    return;
                }
            }

            let applied_pos = match p.sub_smart_applied_at_pos {
                Some(prev) if t >= prev && (t - prev) <= 15.0 => prev,
                _ => {
                    p.sub_smart_applied_at_pos = Some(t);
                    return;
                }
            };
            let played_secs = t - applied_pos;

            if p.native_sub_active {
                let win_start = (t - 5.0).max(0.0);
                let win_end = (t + FAST_LOOKAHEAD_SECS).min(snap.duration);
                let has_nearby_cue = p.native_sub_cues.iter().any(|c| {
                    let s = c.start_secs + p.sub_delay_secs;
                    let e = c.end_secs + p.sub_delay_secs;
                    e >= win_start && s <= win_end
                });
                let fast_dead = !has_nearby_cue
                    && (snap.duration - t) > 90.0
                    && played_secs >= FAST_DEAD_WINDOW_ELAPSED_SECS;
                fast_dead || played_secs >= NO_CUE_WINDOW_SECS
            } else {
                played_secs >= NO_CUE_WINDOW_SECS
            }
        };

        if should_switch {
            let _ = self.try_switch_next_subtitle_variant(ctx);
        }
    }

    /// Builds `SubtitleRenderStyle` from `HarborSettings` for `subtitle_renderer::render_subtitle_overlay`.
    #[allow(dead_code)]
    pub fn subtitle_render_style(&self) -> crate::subtitle_renderer::SubtitleRenderStyle {
        let h = &self.settings_page.harbor;
        crate::subtitle_renderer::SubtitleRenderStyle {
            font_size: (h.sub_font_size as f32).clamp(16.0, 72.0),
            font_scale: 1.0,
            text_color: crate::theme::parse_hex_color(&h.sub_color).unwrap_or(egui::Color32::WHITE),
            bg_opacity: (f32::from(h.sub_bg_opacity.min(100)) / 100.0).clamp(0.0, 1.0),
            outline_width: f32::from(h.sub_outline_size),
            bottom_margin: if cfg!(target_os = "android") {
                (h.sub_vertical_margin as f32).clamp(4.0, 220.0)
            } else {
                (60.0 + h.sub_vertical_margin as f32).clamp(48.0, 260.0)
            },
            font_style: h.sub_font_style.clone(),
            alignment: h.sub_alignment.clone(),
            edge_style: h.sub_edge_style.clone(),
            ..Default::default()
        }
    }

    /// Switches the active player stream from the server chooser while preserving playback position.
    #[allow(dead_code)]
    pub fn switch_server_source(&mut self, source: StreamSource, ctx: &egui::Context) {
        let Some((item, episode, selected_quality, all_sources, pos)) =
            self.player.as_mut().map(|p| {
                p.server_chooser_open = false;
                let pos = p
                    .snapshot
                    .time_pos
                    .max(p.last_valid_time_pos);
                (
                    p.item.clone(),
                    p.episode.clone(),
                    p.selected_quality,
                    p.available_sources.clone(),
                    pos,
                )
            })
        else {
            return;
        };
        let live_pos = self
            .mpv
            .as_ref()
            .map(|mpv| mpv.snapshot(false).time_pos)
            .unwrap_or(0.0);
        let best_pos = pos.max(live_pos);
        let resume_pos = (best_pos > 2.0).then_some(best_pos);
        self.start_playback(
            item,
            episode,
            source,
            selected_quality,
            all_sources,
            resume_pos,
            ctx,
        );
    }

    /// Starts preloading the next stepped tier in the quality ladder (`720p -> 1080p -> 2K -> 4K`).
    pub fn start_ladder_upgrade(&mut self, target_tier: QualityTier, ctx: &egui::Context) {
        let Some((target, cdn_candidates, debrid_cfg)) = self.player.as_mut().and_then(|p| {
            if p.preload_started {
                return None;
            }
            let pool = scoped_sources_for_active(&p.available_sources, p.active_source.is_http_cdn);
            if p.active_source.is_http_cdn {
                let tier_key = target_tier.as_quality_str();
                let mut candidates: Vec<StreamSource> = pool
                    .iter()
                    .filter(|s| s.quality == tier_key && !is_stream_tried(s, &p.tried_stream_keys))
                    .cloned()
                    .collect();
                candidates.sort_by_key(|s| std::cmp::Reverse(tier_pick_key(s, false)));
                candidates.truncate(3);
                let Some(first) = candidates.first().cloned() else {
                    p.ladder.blocked_tiers.insert(target_tier);
                    p.auto_upgrade_target = p
                        .ladder
                        .next_upgrade_tier()
                        .and_then(|t| best_source_for_tier(&pool, t));
                    return None;
                };
                p.auto_upgrade_target = Some(first.clone());
                p.preload_started = true;
                p.preload_info = None;
                p.preload_ready_at = None;
                return Some((first, candidates, None));
            }
            let target = best_source_for_tier(&pool, target_tier)?;
            if stream_source_key(&target) == stream_source_key(&p.active_source) {
                p.ladder.mark_tier_switched(target_tier, Instant::now());
                p.auto_upgrade_target = p
                    .ladder
                    .next_upgrade_tier()
                    .and_then(|t| best_source_for_tier(&pool, t));
                return None;
            }
            p.auto_upgrade_target = Some(target.clone());
            p.preload_started = true;
            p.preload_info = None;
            p.preload_ready_at = None;
            Some((target, Vec::new(), self.store.debrid_config()))
        }) else {
            return;
        };

        if let Some(engine) = self.engine.clone() {
            let tx = self.tx.clone();
            let ctx_c = ctx.clone();
            self.runtime.spawn(async move {
                if !cdn_candidates.is_empty() {
                    let mut failed_keys = Vec::new();
                    for cand in cdn_candidates {
                        if engine.probe_http_stream(&cand).await {
                            let _ = tx.send(EngineEvent::HttpCdnPreloadReady { target: cand });
                            ctx_c.request_repaint();
                            return;
                        }
                        failed_keys.push(stream_source_key(&cand));
                    }
                    let _ = tx.send(EngineEvent::HttpCdnPreloadFailed {
                        target_tier,
                        failed_keys,
                    });
                    ctx_c.request_repaint();
                    return;
                }
                if target.is_debrid_cached
                    && let Some(cfg) = debrid_cfg.as_ref()
                    && let Ok(resolved) = engine.resolve_debrid_stream(cfg, &target).await
                {
                    let _ = tx.send(EngineEvent::DebridPreloadReady { target, resolved });
                    ctx_c.request_repaint();
                    return;
                }
                if let Ok(info) = engine
                    .start_stream(&target.info_hash, target.file_idx, &target.trackers)
                    .await
                {
                    let _ = tx.send(EngineEvent::PreloadReady(info));
                    ctx_c.request_repaint();
                }
            });
        }
    }

    fn apply_direct_http_swap(
        &mut self,
        target: StreamSource,
        url: String,
        current_time: f64,
        notice_label: String,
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
        let cache_bytes = adaptive_mpv_cache_bytes(
            self.bandwidth_mbps,
            None,
            true,
            self.store.tiny_storage_mode(),
        );
        let is_anime = self
            .player
            .as_ref()
            .map(|p| infer_is_anime(&p.item, self.detail.as_ref()))
            .unwrap_or(false);
        let new_height_px = stream_quality_height_px(&target.quality);
        if let Some(mpv) = &self.mpv {
            if self.settings_page.harbor.shader_preset == "auto" {
                let paths =
                    resolve_harbor_shader_paths(&self.settings_page.harbor, is_anime, new_height_px);
                mpv.apply_glsl_shaders(&paths);
            }
            mpv.set_cache_bytes(cache_bytes);
            mpv.load_file_at_with_headers(&url, start_at, &target.http_headers);
        }

        let target_key = stream_source_key(&target);
        if let Some(p) = self.player.as_mut() {
            let new_tier = QualityTier::from_quality_str(&target.quality)
                .unwrap_or(p.ladder.current_tier);
            p.ladder.is_debrid_direct = true;
            p.ladder.mark_tier_switched(new_tier, Instant::now());
            p.applied_cache_bytes = Some(cache_bytes);
            p.mpv_loaded_url = Some(url);
            p.pending_seek_secs = None;
            p.resume_verify_secs = start_at;
            p.resume_verify_not_before =
                start_at.map(|_| Instant::now() + Duration::from_millis(500));
            p.show_resume_flash = false;
            p.active_source = target.clone();
            p.stream_info = None;
            let pool = scoped_sources_for_active(&p.available_sources, target.is_http_cdn);
            p.auto_upgrade_target = p
                .ladder
                .next_upgrade_tier()
                .and_then(|t| best_source_for_tier(&pool, t))
                .filter(|s| stream_source_key(s) != target_key);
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
            p.stall_started_at = None;
            p.failover_stall_started_at = None;
            p.stream_error = None;
            p.last_stream_started_at = Instant::now();
            p.last_valid_time_pos = current_time;
            p.last_time_progress_at = Instant::now();
            p.last_observed_time_pos = current_time;
            p.was_frozen = true;
            p.notice = Some((notice_label, Instant::now()));
        }

        if let Some(old) = old_hash
            && !old.is_empty()
            && !old.eq_ignore_ascii_case(&target.info_hash)
            && !self.is_hash_in_active_use(&old)
        {
            self.stop_torrent_bg(old, "auto_upgrade_debrid_swap");
        }
    }

    /// Seamlessly swaps from the active stream to an already-resolved Debrid HTTPS upgrade target.
    pub fn swap_to_debrid_stream(
        &mut self,
        mut target: StreamSource,
        resolved: DebridResolvedStream,
        current_time: f64,
    ) {
        let url = resolved.direct_url.clone();
        target.direct_url = Some(url.clone());
        target.is_debrid_cached = true;
        let label = QualityTier::from_quality_str(&target.quality)
            .map(|t| format!("Upgraded to {} (Debrid)", t.display_label()))
            .unwrap_or_else(|| "Upgraded quality (Debrid)".to_string());
        self.apply_direct_http_swap(target, url, current_time, label);
    }

    /// Seamlessly swaps from the active CDN starter stream to a verified higher CDN tier.
    pub fn swap_to_http_cdn_stream(&mut self, target: StreamSource, current_time: f64) {
        let Some(url) = target.direct_url.clone() else {
            return;
        };
        let label = QualityTier::from_quality_str(&target.quality)
            .map(|t| format!("Upgraded to {}", t.display_label()))
            .unwrap_or_else(|| format!("Upgraded to {}", target.quality));
        self.apply_direct_http_swap(target, url, current_time, label);
    }

    /// Seamlessly swaps from the current starter/intermediate stream to the already-buffered
    /// next tier at `current_time`, advancing the quality ladder and stopping the old torrent.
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

        let cache_bytes = adaptive_mpv_cache_bytes(
            self.bandwidth_mbps,
            Some(preload.download_speed_mbps),
            false,
            self.store.tiny_storage_mode(),
        );
        let is_anime = self
            .player
            .as_ref()
            .map(|p| infer_is_anime(&p.item, self.detail.as_ref()))
            .unwrap_or(false);
        let new_height_px = stream_quality_height_px(&target.quality);
        if let Some(mpv) = &self.mpv {
            if self.settings_page.harbor.shader_preset == "auto" {
                let paths =
                    resolve_harbor_shader_paths(&self.settings_page.harbor, is_anime, new_height_px);
                mpv.apply_glsl_shaders(&paths);
            }
            mpv.set_cache_bytes(cache_bytes);
            mpv.load_file_at(&preload.stream_url, start_at);
        }

        if let Some(p) = self.player.as_mut() {
            let new_tier = QualityTier::from_quality_str(&target.quality)
                .unwrap_or(p.ladder.current_tier);
            p.ladder.mark_tier_switched(new_tier, Instant::now());
            p.applied_cache_bytes = Some(cache_bytes);
            p.mpv_loaded_url = Some(preload.stream_url.clone());
            p.pending_seek_secs = None;
            p.resume_verify_secs = start_at;
            p.resume_verify_not_before =
                start_at.map(|_| Instant::now() + Duration::from_millis(500));
            p.show_resume_flash = false;
            p.active_source = target.clone();
            p.stream_info = Some(preload.clone());
            p.auto_upgrade_target = p
                .ladder
                .next_upgrade_tier()
                .and_then(|t| best_source_for_tier(&p.available_sources, t))
                .filter(|s| s.info_hash != target.info_hash);
            p.preload_info = None;
            p.preload_started = false;
            p.preload_ready_at = None;
            p.snapshot.buffering = true;
            p.snapshot.duration = 0.0;
            p.snapshot.time_pos = current_time;
            p.snapshot.audio_tracks.clear();
            p.snapshot.sub_tracks.clear();
            p.active_ext_sub_path = None;
            p.downloading_sub_lang = None;
            p.sub_apply_attempts = 0;
            p.needs_sub_apply = true;
            p.needs_audio_apply = true;
            p.searching_community_subs = self.engine.is_some();
            p.stall_started_at = None;
            p.last_valid_time_pos = current_time;
            p.last_time_progress_at = Instant::now();
            p.last_observed_time_pos = current_time;
            p.was_frozen = true;
        }

        if let Some((item_clone, ep_clone, release_hint)) = self.player.as_ref().map(|p| {
            let hint = target
                .filename
                .clone()
                .filter(|f| !f.trim().is_empty())
                .or_else(|| Some(target.title.clone()));
            (p.item.clone(), p.episode.clone(), hint)
        }) {
            let ctx_sub = self.egui_ctx.clone();
            self.spawn_subtitle_fetch(&item_clone, ep_clone.as_ref(), release_hint, &ctx_sub);
        }

        if let Some(old) = old_hash
            && !old.eq_ignore_ascii_case(&preload.info_hash)
            && !self.is_hash_in_active_use(&old)
        {
            self.stop_torrent_bg(old, "auto_upgrade_p2p_swap");
        }
    }

    /// Per-tier stall fallback (`4K -> 2K -> 1080p -> 720p`): blocks the stalled tier for the
    /// session (anti-ping-pong), records negative source health, and drops one available tier.
    pub fn fallback_ladder_tier(&mut self, resume_at: f64, ctx: &egui::Context) {
        let Some((
            item,
            episode,
            available_sources,
            sub_lang,
            stalled_src,
            lower_tier_opt,
            carried_ladder,
            carry,
        )) = self.player.as_mut().map(|p| {
            let stalled_src = p.active_source.clone();
            let lower_tier_opt = p.ladder.fallback_on_stall(Instant::now());
            p.stall_started_at = None;
            let carried_ladder = p.ladder.clone();
            let carry = PlaybackCarryOver {
                ladder: Some(carried_ladder.clone()),
                intro_segments: p.intro_segments.clone(),
                theintrodb_segments: p.theintrodb_segments.clone(),
                fingerprint_intro_window: p.fingerprint_intro_window,
                merged_chapters_count: p.merged_chapters_count,
                next_episode: p.next_episode.clone(),
                next_ep_streams: p.next_ep_streams.clone(),
                next_ep_prewarmed_hash: p.next_ep_prewarmed_hash.clone(),
                next_ep_prewarm_started: p.next_ep_prewarm_started,
                sub_delay_secs: p.sub_delay_secs,
                audio_delay_secs: p.audio_delay_secs,
                last_toggled_sub_lang: p.last_toggled_sub_lang.clone(),
                native_sub_cues: p.native_sub_cues.clone(),
                native_sub_active: p.native_sub_active,
                show_shortcuts: p.show_shortcuts,
                tried_stream_keys: p.tried_stream_keys.clone(),
                auto_failover_count: p.auto_failover_count,
            };
            (
                p.item.clone(),
                p.episode.clone(),
                p.available_sources.clone(),
                p.preferred_sub_lang.clone(),
                stalled_src,
                lower_tier_opt,
                carried_ladder,
                carry,
            )
        }) else {
            return;
        };

        record_source_health_sample(&self.store, &stalled_src, false, None);

        let fallback_pool = scoped_sources_for_active(&available_sources, stalled_src.is_http_cdn);
        let fallback_src = lower_tier_opt.and_then(|tier| {
            best_source_for_tier(&fallback_pool, tier).or_else(|| {
                fallback_pool
                    .iter()
                    .find(|s| QualityTier::from_quality_str(&s.quality).is_some_and(|t| t <= tier))
                    .cloned()
            })
        });

        let Some(fallback_src) = fallback_src else {
            if let Some(p) = self.player.as_mut() {
                p.ladder = carried_ladder;
                p.auto_upgrade_target = None;
                p.stall_started_at = None;
            }
            return;
        };

        warn!(
            stalled_quality = %stalled_src.quality,
            fallback_quality = %fallback_src.quality,
            ladder_status = %carried_ladder.status_label(),
            resume_at = format_args!("{:.2}", resume_at),
            "Executing stepped ladder stall fallback"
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
            carry,
            ctx,
        );

        if let Some(p) = self.player.as_mut() {
            p.preferred_sub_lang = sub_lang;
            p.notice = Some((notice_text, Instant::now()));
        }
    }

    /// Hot-swaps to an alternate release (e.g. a MULTI/dubbed source) at the exact timestamp.
    #[allow(dead_code)]
    pub fn hot_swap_source(
        &mut self,
        source: StreamSource,
        resume_at: f64,
        ctx: &egui::Context,
    ) {
        let Some((item, episode, available_sources, selected_quality, mut carry)) =
            self.player.as_ref().map(|p| {
                let mut ladder = p.ladder.clone();
                if let Some(tier) = QualityTier::from_quality_str(&source.quality) {
                    if p.selected_quality == PreferredQuality::Auto {
                        ladder.mark_tier_switched(tier, Instant::now());
                    } else {
                        ladder.select_manual_tier(tier, Instant::now());
                    }
                }
                let carry = PlaybackCarryOver {
                    ladder: Some(ladder),
                    intro_segments: p.intro_segments.clone(),
                    theintrodb_segments: p.theintrodb_segments.clone(),
                    fingerprint_intro_window: p.fingerprint_intro_window,
                    merged_chapters_count: p.merged_chapters_count,
                    next_episode: p.next_episode.clone(),
                    next_ep_streams: p.next_ep_streams.clone(),
                    next_ep_prewarmed_hash: p.next_ep_prewarmed_hash.clone(),
                    next_ep_prewarm_started: p.next_ep_prewarm_started,
                    sub_delay_secs: p.sub_delay_secs,
                    audio_delay_secs: 0.0,
                    last_toggled_sub_lang: p.last_toggled_sub_lang.clone(),
                    native_sub_cues: p.native_sub_cues.clone(),
                    native_sub_active: p.native_sub_active,
                    show_shortcuts: p.show_shortcuts,
                    tried_stream_keys: p.tried_stream_keys.clone(),
                    auto_failover_count: p.auto_failover_count,
                };
                (
                    p.item.clone(),
                    p.episode.clone(),
                    p.available_sources.clone(),
                    p.selected_quality,
                    carry,
                )
            })
        else {
            return;
        };

        let upgrade_target = if selected_quality == PreferredQuality::Auto {
            let pool = scoped_sources_for_active(&available_sources, source.is_http_cdn);
            carry
                .ladder
                .as_ref()
                .and_then(QualityLadderState::next_upgrade_tier)
                .and_then(|t| best_source_for_tier(&pool, t))
                .filter(|s| stream_source_key(s) != stream_source_key(&source))
        } else {
            None
        };
        let label = format!("Switched release · {}", source.quality);
        let resume_opt = if resume_at > 1.0 { Some(resume_at) } else { None };
        let _ = &mut carry;
        self.start_playback_inner(
            item,
            episode,
            source,
            selected_quality,
            available_sources,
            resume_opt,
            upgrade_target,
            carry,
            ctx,
        );
        if let Some(p) = self.player.as_mut() {
            p.notice = Some((label, Instant::now()));
        }
    }

    fn execute_slow_source_failover(
        &mut self,
        next_stream: StreamSource,
        resume_pos: f64,
        speed_mbps: f64,
        slow_key: String,
        ctx: &egui::Context,
    ) {
        let Some((
            item,
            episode,
            available_sources,
            selected_quality,
            stalled_src,
            carry,
        )) = self.player.as_ref().map(|p| {
            let mut ladder = p.ladder.clone();
            if let Some(tier) = QualityTier::from_quality_str(&next_stream.quality) {
                if p.selected_quality == PreferredQuality::Auto {
                    ladder.mark_tier_switched(tier, Instant::now());
                    ladder.cap_auto_tier(tier);
                } else {
                    ladder.select_manual_tier(tier, Instant::now());
                }
            }
            let mut tried = p.tried_stream_keys.clone();
            tried.insert(slow_key.clone());
            tried.insert(stream_source_key(&next_stream));
            let carry = PlaybackCarryOver {
                ladder: Some(ladder),
                intro_segments: p.intro_segments.clone(),
                theintrodb_segments: p.theintrodb_segments.clone(),
                fingerprint_intro_window: p.fingerprint_intro_window,
                merged_chapters_count: p.merged_chapters_count,
                next_episode: p.next_episode.clone(),
                next_ep_streams: p.next_ep_streams.clone(),
                next_ep_prewarmed_hash: p.next_ep_prewarmed_hash.clone(),
                next_ep_prewarm_started: p.next_ep_prewarm_started,
                sub_delay_secs: p.sub_delay_secs,
                audio_delay_secs: p.audio_delay_secs,
                last_toggled_sub_lang: p.last_toggled_sub_lang.clone(),
                native_sub_cues: p.native_sub_cues.clone(),
                native_sub_active: p.native_sub_active,
                show_shortcuts: p.show_shortcuts,
                tried_stream_keys: tried,
                auto_failover_count: p.auto_failover_count.saturating_add(1),
            };
            (
                p.item.clone(),
                p.episode.clone(),
                p.available_sources.clone(),
                p.selected_quality,
                p.active_source.clone(),
                carry,
            )
        }) else {
            return;
        };

        record_source_health_sample(&self.store, &stalled_src, false, None);
        if stalled_src.is_http_cdn {
            self.mark_http_backend_offline_for_source(&stalled_src);
        }
        if !stalled_src.is_http_cdn
            && !stalled_src.info_hash.is_empty()
            && !stalled_src.info_hash.eq_ignore_ascii_case(&next_stream.info_hash)
        {
            self.stop_torrent_bg(stalled_src.info_hash.clone(), "slow_source_failover");
        }

        let next_quality = next_stream.quality.clone();
        let next_label = if next_stream.is_http_cdn {
            next_stream
                .http_backend_name
                .clone()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "CDN".to_string())
        } else if next_stream.is_debrid_cached {
            "Debrid".to_string()
        } else {
            "P2P".to_string()
        };
        let was_http_cdn = stalled_src.is_http_cdn;
        warn!(
            slow_hash = %stalled_src.info_hash,
            was_http_cdn,
            slow_speed_mbps = format_args!("{:.2}", speed_mbps),
            next_hash = %next_stream.info_hash,
            next_quality = %next_quality,
            failover_count = carry.auto_failover_count,
            resume_pos = format_args!("{:.2}", resume_pos),
            "Auto failover switching to next server in ladder"
        );

        let resume_opt = if resume_pos > 1.0 {
            Some(resume_pos)
        } else {
            None
        };
        self.start_playback_inner(
            item,
            episode,
            next_stream,
            selected_quality,
            available_sources,
            resume_opt,
            None,
            carry,
            ctx,
        );
        if let Some(p) = self.player.as_mut() {
            let toast = if was_http_cdn {
                format!(
                    "CDN source failed — switching to {} ({})...",
                    next_label, next_quality
                )
            } else {
                format!(
                    "Slow source ({:.1} MB/s) — switching to faster server ({})...",
                    speed_mbps, next_quality
                )
            };
            p.notice = Some((toast, Instant::now()));
        }
    }

    pub fn skip_active_intro_or_fallback(&mut self) {
        let Some(p) = self.player.as_mut() else {
            return;
        };
        let (target_secs, label) = resolve_skip_target_secs(
            &p.intro_segments,
            p.snapshot.time_pos,
            p.snapshot.duration,
        );
        if let Some(mpv) = &self.mpv {
            mpv.seek_absolute(target_secs);
        }
        p.snapshot.time_pos = target_secs;
        p.last_valid_time_pos = target_secs;
        p.last_observed_time_pos = target_secs;
        p.notice = Some((label.to_owned(), Instant::now()));
    }

    pub fn advance_next_episode(&mut self, ctx: &egui::Context) {
        let Some((
            cur_item,
            cur_ep,
            save_pos,
            duration,
            next_ep,
            prewarm_streams,
            pref_q,
        )) = self.player.as_mut().and_then(|p| {
            let next_ep = p.next_episode.clone()?;
            p.next_ep_countdown = None;
            let save_pos = p.snapshot.time_pos.max(p.last_valid_time_pos);
            let duration = p.snapshot.duration;
            Some((
                p.item.clone(),
                p.episode.clone(),
                save_pos,
                duration,
                next_ep,
                p.next_ep_streams.clone(),
                self.store.settings.preferred_quality,
            ))
        }) else {
            return;
        };

        if duration > 10.0 && save_pos > 1.0 {
            self.store.record_watch(
                cur_item.clone(),
                cur_ep.as_ref().map(|e| e.season_number),
                cur_ep.as_ref().map(|e| e.episode_number),
                duration,
                duration,
            );
        }
        if let Some(sig_item) = self.active_media_for_signals.take() {
            self.store
                .record_playback_signal(&sig_item, save_pos.max(duration), duration);
            self.trigger_personalization_refresh();
        }
        let item = cur_item;

        if let Some(d) = self.detail.as_mut()
            && d.stub.id == item.id
        {
            d.selected_episode = Some(next_ep.clone());
        }

        if !prewarm_streams.is_empty() {
            if pref_q == PreferredQuality::Auto {
                self.start_auto_playback(item, Some(next_ep), prewarm_streams, Some(0.0), ctx);
            } else if let Some(best) = best_source_for_quality(&prewarm_streams, pref_q) {
                self.start_playback(
                    item,
                    Some(next_ep),
                    best,
                    pref_q,
                    prewarm_streams,
                    Some(0.0),
                    ctx,
                );
            }
            return;
        }

        let Some(engine) = self.engine.clone() else {
            return;
        };
        let detail_imdb = self
            .detail
            .as_ref()
            .filter(|d| d.stub.id == item.id && d.stub.media_type == item.media_type)
            .and_then(|d| d.detail.as_ref())
            .and_then(|d| d.imdb_id.clone());
        let pref_audio = self.store.effective_audio_lang(&item.media_type, item.id);
        let source_health = self.store.list_source_health_scores();
        let debrid_cfg = self.store.debrid_config();
        let harbor_settings = self.settings_page.harbor.clone();
        let tx = self.tx.clone();
        let ctx_n = ctx.clone();

        self.runtime.spawn(async move {
            let imdb = match detail_imdb {
                Some(id) => Some(id),
                None => engine
                    .get_media_detail(&item.media_type, item.id)
                    .await
                    .ok()
                    .and_then(|d| d.imdb_id),
            };
            let Some(imdb_id) = imdb else {
                let _ = tx.send(EngineEvent::StreamError(
                    "Could not resolve IMDb ID for next episode".to_owned(),
                ));
                ctx_n.request_repaint();
                return;
            };
            match resolve_streams_for_app(
                &engine,
                &harbor_settings,
                "tv",
                &imdb_id,
                Some(next_ep.season_number),
                Some(next_ep.episode_number),
                pref_audio.as_deref(),
                &source_health,
                debrid_cfg.as_ref(),
                Some((item.title.as_str(), item.year.as_deref(), Some(item.id))),
            )
            .await
            {
                Ok(streams) if !streams.is_empty() => {
                    let _ = tx.send(EngineEvent::NextEpStreamsReady {
                        item,
                        episode: next_ep,
                        streams,
                    });
                }
                Ok(_) => {
                    let _ = tx.send(EngineEvent::StreamError(
                        "No streams found for next episode".to_owned(),
                    ));
                }
                Err(e) => {
                    let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                }
            }
            ctx_n.request_repaint();
        });
    }

    pub fn cycle_audio_track(&mut self) {
        let Some(p) = self.player.as_mut() else {
            return;
        };
        if p.snapshot.audio_tracks.is_empty() {
            p.notice = Some(("No alternate audio tracks".to_owned(), Instant::now()));
            return;
        }
        let cur_idx = p
            .snapshot
            .audio_tracks
            .iter()
            .position(|t| t.selected)
            .unwrap_or(0);
        let next_idx = (cur_idx + 1) % p.snapshot.audio_tracks.len();
        let next_track = p.snapshot.audio_tracks[next_idx].clone();
        for (idx, t) in p.snapshot.audio_tracks.iter_mut().enumerate() {
            t.selected = idx == next_idx;
        }
        if let Some(mpv) = &self.mpv {
            mpv.set_audio_track(next_track.id);
        }
        p.needs_audio_apply = false;
        let pref_label = next_track
            .lang
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                next_track
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .map(str::to_owned)
            .unwrap_or_else(|| next_track.display_label());
        self.store
            .set_remembered_audio_lang(&p.item.media_type, p.item.id, &pref_label);
        p.notice = Some((
            format!("Audio: {}", next_track.display_label()),
            Instant::now(),
        ));
    }

    #[allow(dead_code)]
    pub fn attach_external_audio(&mut self, path: &std::path::Path) {
        let path_str = path.to_string_lossy();
        if let Some(mpv) = &self.mpv {
            mpv.add_external_audio(&path_str);
        }
        if let Some(p) = self.player.as_mut() {
            p.needs_audio_apply = false;
            p.notice = Some(("External audio attached".to_owned(), Instant::now()));
        }
    }

    #[allow(dead_code)]
    pub fn set_audio_delay(&mut self, secs: f64) {
        let clamped = (secs.clamp(-60.0, 60.0) * 10.0).round() / 10.0;
        if let Some(mpv) = &self.mpv {
            mpv.set_audio_delay(clamped);
        }
        if let Some(p) = self.player.as_mut() {
            p.audio_delay_secs = clamped;
            p.notice = Some((format!("Audio Sync: {clamped:+.1}s"), Instant::now()));
        }
    }

    pub fn toggle_subtitles(&mut self) {
        let mut ext_to_load: Option<ExternalSubtitle> = None;
        if let Some(p) = self.player.as_mut() {
            if let Some(prev) = p.preferred_sub_lang.take() {
                p.last_toggled_sub_lang = Some(prev);
                p.native_sub_active = false;
                p.needs_sub_apply = false;
                if let Some(mpv) = &self.mpv {
                    mpv.clear_subtitles();
                }
                p.notice = Some(("Subtitles: Off".to_owned(), Instant::now()));
            } else {
                let target = p
                    .last_toggled_sub_lang
                    .clone()
                    .or_else(|| self.store.settings.last_subtitle_lang.clone())
                    .or_else(|| {
                        self.store
                            .active_profile()
                            .and_then(|prof| prof.preferred_sub_lang.clone())
                            .filter(|s| !s.trim().is_empty())
                    })
                    .or_else(|| {
                        dedup_sub_tracks(&p.snapshot.sub_tracks)
                            .first()
                            .map(|t| t.canonical_code.to_owned())
                    })
                    .or_else(|| p.external_subs.first().map(|s| s.lang_code.clone()));
                if let Some(code) = target {
                    p.preferred_sub_lang = Some(code.clone());
                    p.needs_sub_apply = true;
                    let cached_ext_matches = p
                        .active_ext_sub_path
                        .as_ref()
                        .is_some_and(|(_, ext_code, _)| ext_code == &code);
                    if cached_ext_matches && !p.native_sub_cues.is_empty() {
                        p.native_sub_active = true;
                        p.needs_sub_apply = false;
                        if let Some(mpv) = &self.mpv {
                            mpv.clear_subtitles();
                        }
                    } else if let Some((_, ext_code, ext_path)) = p.active_ext_sub_path.as_ref()
                        && ext_code == &code
                        && ext_path.exists()
                    {
                        if let Ok(raw) = std::fs::read_to_string(ext_path) {
                            let cues = parse_subtitle_cues(&raw);
                            if !cues.is_empty() {
                                p.native_sub_cues = cues;
                                p.native_sub_active = true;
                                p.needs_sub_apply = false;
                                if let Some(mpv) = &self.mpv {
                                    mpv.clear_subtitles();
                                }
                            }
                        }
                        if !p.native_sub_active {
                            if let Some(mpv) = &self.mpv {
                                mpv.add_external_sub(&ext_path.to_string_lossy());
                                mpv.set_sub_delay(p.sub_delay_secs);
                            }
                            p.needs_sub_apply = false;
                        }
                    } else if let Some(emb) = {
                        let embedded_first = self
                            .settings_page
                            .harbor
                            .subtitle_source_priority
                            .eq_ignore_ascii_case("embedded_first");
                        if embedded_first {
                            find_best_embedded_sub(&p.snapshot.sub_tracks, &code)
                        } else {
                            dedup_sub_tracks(&p.snapshot.sub_tracks)
                                .into_iter()
                                .find(|o| {
                                    o.canonical_code == code
                                        && (o.is_bitmap || o.best_score >= 400)
                                })
                        }
                    } {
                        let embedded_first = self
                            .settings_page
                            .harbor
                            .subtitle_source_priority
                            .eq_ignore_ascii_case("embedded_first");
                        if !emb.is_bitmap
                            && !embedded_first
                            && let Some(ext) = p
                                .external_subs
                                .iter()
                                .filter(|s| s.lang_code == code)
                                .max_by_key(|s| (s.is_synced, s.score))
                        {
                            ext_to_load = Some(ext.clone());
                            p.needs_sub_apply = false;
                        } else {
                            p.native_sub_active = false;
                            if let Some(mpv) = &self.mpv {
                                mpv.set_sub_track(Some(emb.best_track_id));
                                mpv.set_sub_delay(p.sub_delay_secs);
                            }
                            p.needs_sub_apply = false;
                        }
                    } else if let Some(ext) = p
                        .external_subs
                        .iter()
                        .filter(|s| s.lang_code == code)
                        .max_by_key(|s| (s.is_synced, s.score))
                    {
                        ext_to_load = Some(ext.clone());
                        p.needs_sub_apply = false;
                    }
                    p.notice = Some((format!("Subtitles: {}", code.to_uppercase()), Instant::now()));
                } else {
                    p.notice = Some(("No subtitles available".to_owned(), Instant::now()));
                }
            }
        }
        if let Some(ext) = ext_to_load {
            let ctx = self.egui_ctx.clone();
            self.select_external_subtitle(ext, &ctx);
        }
    }

    pub fn enter_mini_player(&mut self, ctx: &egui::Context) {
        if self.player.is_none() {
            return;
        }
        #[cfg(target_os = "android")]
        crate::reset_android_screen_brightness();
        if let Some(p) = self.player.as_mut() {
            if p.is_fullscreen {
                p.is_fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
            p.drawer = PlayerDrawer::None;
            p.show_shortcuts = false;
        }
        self.mini_player.open(ctx.screen_rect());
        self.screen = if self.detail.is_some() {
            Screen::Detail
        } else {
            Screen::Home
        };
        ctx.request_repaint();
    }

    pub fn expand_mini_player(&mut self, ctx: &egui::Context) {
        if self.player.is_none() {
            self.mini_player.close();
            return;
        }
        self.mini_player.close();
        self.hover_preview.clear();
        self.stop_hover_preview_trailer();
        self.screen = Screen::Player;
        ctx.request_repaint();
    }

    #[allow(dead_code)]
    pub fn toggle_mini_player(&mut self, ctx: &egui::Context) {
        if self.mini_player.active {
            self.expand_mini_player(ctx);
        } else {
            self.enter_mini_player(ctx);
        }
    }

    #[allow(dead_code)]
    pub fn match_or_store_show_fingerprint(
        &self,
        tmdb_id: u64,
        pcm_samples: &[i16],
        sample_rate: u32,
        channels: u16,
    ) -> Option<(u64, u64)> {
        let fp = velvet_core::intro::compute_pcm_fingerprint(pcm_samples, sample_rate, channels)
            .ok()?;
        let frame_secs = velvet_core::intro::default_fingerprint_frame_secs();
        if let Some(prev) = self.store.get_show_fingerprint(tmdb_id) {
            let win = velvet_core::intro::find_matching_intro_window(
                &prev.fingerprint,
                &fp,
                frame_secs,
            );
            if win.is_some() {
                return win;
            }
        }
        self.store.put_show_fingerprint(tmdb_id, &fp, sample_rate);
        None
    }

    pub fn stop_and_clear_player(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        crate::reset_android_screen_brightness();
        if self.player.as_ref().is_some_and(|p| !p.resolving_streams) {
            self.flush_playback_progress();
        }
        self.mini_player.close();
        if let Some(d) = self.detail.as_mut() {
            d.autoplay_when_ready = false;
            d.trailer_loaded = false;
            d.trailer_playing = false;
            d.trailer_ready_frames = false;
            d.trailer_ui_fade = 0.0;
            d.trailer_video_alpha = 0.0;
        }
        if let Some(mpv) = &self.mpv {
            mpv.stop_async();
        }
        self.stop_preload_mpv();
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
            let completed_watch = p.watched_cache_cleaned
                || (duration > 60.0 && (save_pos / duration) >= 0.92);
            let finished_hash = p
                .stream_info
                .as_ref()
                .map(|i| i.info_hash.clone())
                .unwrap_or_else(|| p.active_source.info_hash.clone());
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
                && !hashes.contains(&t.info_hash)
            {
                hashes.push(t.info_hash);
            }
            if let Some(next_h) = p.next_ep_prewarmed_hash
                && !next_h.is_empty()
                && !hashes.contains(&next_h)
            {
                hashes.push(next_h);
            }
            for h in hashes {
                self.stop_torrent_bg(h, "stop_and_clear_player");
            }
            if self.settings_page.harbor.delete_after_watch && completed_watch {
                self.cleanup_watched_stream_cache(&finished_hash);
            }
            let offline_completed = p.offline_watched_done
                || (duration > 60.0 && (save_pos / duration) >= 0.90);
            if self.settings_page.harbor.download_delete_after_watch
                && offline_completed
                && let Some(dl_id) = p.offline_download_id
                && let Some(mgr) = self.download_manager.clone()
            {
                let tx = self.tx.clone();
                let ctx_dl = ctx.clone();
                self.runtime.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(450)).await;
                    if let Err(e) = mgr.remove_download(&dl_id, true).await {
                        warn!(id = %dl_id, error = %e, "download_delete_after_watch cleanup failed");
                    } else {
                        info!(id = %dl_id, "download_delete_after_watch removed finished download");
                        let _ = tx.send(EngineEvent::Download(DownloadEvent::Removed { id: dl_id }));
                        ctx_dl.request_repaint();
                    }
                });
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
    }

    pub fn close_player(&mut self, ctx: &egui::Context) {
        self.stop_and_clear_player(ctx);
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
                    self.engine = Some(e.clone());
                    self.sync_streamer_storage_mode();
                    self.spawn_country_resolution(e, self.settings_page.harbor.clone(), ctx);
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
                    if self.nav_tab == NavTab::Anime {
                        self.ensure_anime_loaded(ctx);
                    }
                    self.maybe_prewarm_home_candidate();
                    if matches!(self.screen, Screen::Home) {
                        self.ping_http_backends_on_home();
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
                EngineEvent::HomeCoreLoaded(feed) => {
                    if self.raw_home_feed.is_none() {
                        self.home_error = None;
                        self.raw_home_feed = Some(feed.clone());
                        self.home_feed = Some(velvet_core::profiles::filter_home_feed_by_maturity(
                            feed,
                            self.store.active_maturity(),
                        ));
                        self.feed_rev = self.feed_rev.wrapping_add(1);
                        self.loading_home = false;
                        self.hero_idx = 0;
                        self.hero_prev_idx = None;
                        self.hero_switched_at = Instant::now();
                        self.hero_last_auto_at = Instant::now();
                        self.trigger_personalization_refresh();
                        self.maybe_prewarm_home_candidate();
                    }
                }
                EngineEvent::HomeLoaded(mut feed) => {
                    let had_home_already = self.home_feed.is_some();
                    if feed.local_country_series.is_empty()
                        && let Some(prev) = self.raw_home_feed.as_ref()
                        && !prev.local_country_series.is_empty()
                    {
                        feed.local_country_series = prev.local_country_series.clone();
                    }
                    self.home_error = None;
                    self.raw_home_feed = Some(feed.clone());
                    let filtered = velvet_core::profiles::filter_home_feed_by_maturity(
                        feed.clone(),
                        self.store.active_maturity(),
                    );
                    let featured_len = filtered.featured.len();
                    self.home_feed = Some(filtered);
                    self.feed_rev = self.feed_rev.wrapping_add(1);
                    self.loading_home = false;
                    if !had_home_already || self.hero_idx >= featured_len {
                        self.hero_idx = 0;
                        self.hero_prev_idx = None;
                        self.hero_switched_at = Instant::now();
                        self.hero_last_auto_at = Instant::now();
                    }
                    let cache_lang = self.app_language().to_owned();
                    self.store
                        .save_home_feed_cache_async(&self.runtime, feed.clone(), &cache_lang);
                    self.trigger_personalization_refresh();
                    self.maybe_prewarm_home_candidate();
                    if let Some(engine) = self.engine.clone() {
                        let mut feed_to_enrich = feed;
                        let store_clone = self.store.store.clone();
                        let tx = self.tx.clone();
                        let ctx_c = ctx.clone();
                        let sem = self.launch_refresh_sem.clone();
                        self.runtime.spawn(async move {
                            let _permit = sem.acquire().await.ok();
                            if let Some(hero_item) = feed_to_enrich.hero.as_mut() {
                                engine
                                    .enrich_hero_imdb(
                                        std::slice::from_mut(hero_item),
                                        &store_clone,
                                    )
                                    .await;
                            }
                            engine
                                .enrich_hero_imdb(&mut feed_to_enrich.featured, &store_clone)
                                .await;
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
                EngineEvent::HomeCertificationsLoaded(mut feed) => {
                    if feed.local_country_series.is_empty()
                        && let Some(prev) = self.raw_home_feed.as_ref()
                        && !prev.local_country_series.is_empty()
                    {
                        feed.local_country_series = prev.local_country_series.clone();
                    }
                    let cache_lang = self.app_language().to_owned();
                    self.store
                        .save_home_feed_cache_async(&self.runtime, feed.clone(), &cache_lang);
                    self.raw_home_feed = Some(feed.clone());
                    self.home_feed = Some(velvet_core::profiles::filter_home_feed_by_maturity(
                        feed,
                        self.store.active_maturity(),
                    ));
                    self.feed_rev = self.feed_rev.wrapping_add(1);
                    self.trigger_personalization_refresh();
                }
                EngineEvent::CountryResolved { code, local_series } => {
                    self.detected_country_code = code;
                    if let Some(raw) = self.raw_home_feed.as_mut() {
                        raw.local_country_series = local_series.clone();
                        let updated = raw.clone();
                        self.home_feed = Some(velvet_core::profiles::filter_home_feed_by_maturity(
                            updated.clone(),
                            self.store.active_maturity(),
                        ));
                        let cache_lang = self.app_language().to_owned();
                        self.store
                            .save_home_feed_cache_async(&self.runtime, updated, &cache_lang);
                    }
                    self.feed_rev = self.feed_rev.wrapping_add(1);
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
                        d.loading_streams = false;
                        d.autoplay_when_ready = false;
                        self.detail_error = Some(err.clone());
                    }
                    if matches!(self.screen, Screen::Player)
                        && let Some(p) = self.player.as_mut()
                        && p.resolving_streams
                        && p.item.id == detail_id
                    {
                        p.resolving_streams = false;
                        p.snapshot.buffering = false;
                        p.buffer_alpha = 0.0;
                        p.stream_error = Some(format!("Failed to load title details: {err}"));
                    }
                }
                EngineEvent::DetailLoaded(mut detail) => {
                    if let Some(p) = self.player.as_mut()
                        && p.item.id == detail.id
                        && p.item.media_type == detail.media_type
                        && p.original_language.is_none()
                        && let Some(orig) = detail.original_language.clone()
                    {
                        p.original_language = Some(orig);
                        p.needs_audio_apply = true;
                    }
                    self.detail_error = None;
                    if self.downloads.iter().any(|r| r.tmdb_id == detail.id) {
                        save_offline_detail_cache(&detail);
                    }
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
                    type TrailerTarget = (
                        u64,
                        Option<String>,
                        String,
                        Option<String>,
                        Option<String>,
                        String,
                    );
                    let mut spawn_trailer: Option<TrailerTarget> = None;
                    let tv_resume_target = if detail.media_type == "tv" {
                        self.resolve_tv_resume_target(detail.id).map(|(s, e, completed)| {
                            if completed {
                                if detail
                                    .seasons
                                    .iter()
                                    .any(|ss| ss.season_number == s && ss.episode_count > e)
                                {
                                    (s, e + 1)
                                } else if detail.seasons.iter().any(|ss| ss.season_number == s + 1)
                                {
                                    (s + 1, 1)
                                } else {
                                    (s, e)
                                }
                            } else {
                                (s, e)
                            }
                        })
                    } else {
                        None
                    };
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == detail.id {
                            if let Some((target_s, target_e)) = tv_resume_target {
                                d.selected_season = target_s;
                                d.resume_target_ep = Some((target_s, target_e));
                                d.loading_episodes = true;
                            } else if let Some(first) = detail.seasons.iter().find(|s| s.season_number >= 1) {
                                d.selected_season = first.season_number;
                                d.loading_episodes = true;
                            }
                            if !self.detail_offline_mode
                                && !d.autoplay_when_ready
                                && !d.trailer_resolving
                                && d.trailer_urls.is_none()
                            {
                                d.trailer_resolving = true;
                                spawn_trailer = Some((
                                    detail.id,
                                    detail.trailer_key.clone(),
                                    detail.title.clone(),
                                    detail.english_title.clone(),
                                    detail.year.clone(),
                                    detail.media_type.clone(),
                                ));
                            }
                            d.stub.title = detail.title.clone();
                            d.stub.overview = detail.overview.clone();
                            d.detail = Some(detail);
                            d.loading = false;
                        }
                    if let Some((media_id, key, title, english_title, year, media_type)) =
                        spawn_trailer
                    {
                        let tx = self.tx.clone();
                        let ctx_tr = ctx.clone();
                        self.runtime.spawn(async move {
                            let res = tokio::task::spawn_blocking(move || {
                                resolve_trailer_urls(
                                    key.as_deref(),
                                    &title,
                                    english_title.as_deref(),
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
                    if self.downloads.iter().any(|r| r.tmdb_id == tv_id) && !eps.is_empty() {
                        save_offline_season_cache(tv_id, season, &eps);
                    }
                    let mut synced_ep: Option<EpisodeItem> = None;
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == tv_id && d.selected_season == season {
                            if let Some((ts, te)) = d.resume_target_ep
                                && ts == season
                            {
                                d.selected_episode = eps
                                    .iter()
                                    .find(|e| e.episode_number == te)
                                    .cloned()
                                    .or_else(|| eps.first().cloned());
                            } else if d.selected_episode.is_none() {
                                d.selected_episode = eps.first().cloned();
                            }
                            synced_ep = d.selected_episode.clone();
                            d.episodes = eps;
                            d.loading_episodes = false;
                        }
                    if matches!(self.screen, Screen::Player)
                        && let Some(ep) = synced_ep
                        && let Some(p) = self.player.as_mut()
                        && p.resolving_streams
                        && p.item.id == tv_id
                        && p.item.media_type == "tv"
                    {
                        p.episode = Some(ep);
                    }
                }
                EngineEvent::StreamsLoaded(key, raw_streams) => {
                    let harbor = &self.settings_page.harbor;
                    let streams = velvet_core::filter_streams_by_settings(
                        raw_streams,
                        harbor.exclude_cam_ts,
                        harbor.max_stream_gb,
                        &harbor.prefer_codec,
                        harbor.prefer_hdr,
                    );
                    type AutoplayPayload = (
                        MediaItem,
                        Option<EpisodeItem>,
                        PreferredQuality,
                        Vec<StreamSource>,
                        Option<f64>,
                    );
                    let mut autoplay_payload: Option<AutoplayPayload> = None;
                    type PreloadCandidate = (u64, String, Option<u32>, Option<u32>, StreamSource);
                    let mut preload_candidate: Option<PreloadCandidate> = None;
                    let pref = self.store.settings.preferred_quality;
                    let bw = self.bandwidth_mbps;

                    // If we are currently in Screen::Player (resolving state), attach resolved
                    // streams directly into the active player if the key matches — or show a clean
                    // error state if resolution yielded no playable streams.
                    let mut handled_by_resolving_player = false;
                    if matches!(self.screen, Screen::Player)
                        && let Some(p) = self.player.as_mut()
                        && p.resolving_streams
                    {
                        let detail_matches = self
                            .detail
                            .as_ref()
                            .is_some_and(|d| d.stub.id == p.item.id && d.stub.media_type == p.item.media_type);
                        let detail_imdb = self
                            .detail
                            .as_ref()
                            .filter(|d| d.stub.id == p.item.id && d.stub.media_type == p.item.media_type)
                            .and_then(|d| d.detail.as_ref())
                            .and_then(|dt| dt.imdb_id.clone());
                        let key_matches_player = if key.is_empty() {
                            detail_matches
                        } else if p.item.media_type == "tv" {
                            let parts: Vec<&str> = key.split(':').collect();
                            parts.len() == 4
                                && parts[0] == "tv"
                                && detail_imdb.as_deref().is_none_or(|id| id == parts[1])
                                && p.episode.as_ref().is_none_or(|ep| {
                                    parts[2].parse::<u32>().ok() == Some(ep.season_number)
                                        && parts[3].parse::<u32>().ok() == Some(ep.episode_number)
                                })
                        } else {
                            key.starts_with("movie:")
                                && detail_imdb
                                    .as_deref()
                                    .is_none_or(|id| key == format!("movie:{id}"))
                        };

                        if key_matches_player {
                            handled_by_resolving_player = true;
                            let resolve_elapsed_ms = p.opened_at.elapsed().as_millis() as u64;
                            if streams.is_empty() {
                                warn!(
                                    title = %p.item.title,
                                    media_type = %p.item.media_type,
                                    key = %key,
                                    resolve_elapsed_ms,
                                    "StreamsLoaded (empty) while resolving in Screen::Player"
                                );
                                p.resolving_streams = false;
                                p.snapshot.buffering = false;
                                p.buffer_alpha = 0.0;
                                p.stream_error = Some(
                                    "No playable streams found. Press Back to return or try again."
                                        .to_owned(),
                                );
                            } else {
                                info!(
                                    title = %p.item.title,
                                    media_type = %p.item.media_type,
                                    key = %key,
                                    streams = streams.len(),
                                    resolve_elapsed_ms,
                                    "StreamsLoaded -> playback started"
                                );
                                autoplay_payload = Some((
                                    p.item.clone(),
                                    p.episode.clone(),
                                    pref,
                                    streams.clone(),
                                    p.resolving_resume_pos,
                                ));
                            }
                        }
                    }

                    let player_idle = self.player.is_none();
                    let cache_entry = self.detail.as_ref().map(|d| {
                        let is_tv = d.stub.media_type != "movie";
                        let (s, e) = if is_tv {
                            let parts: Vec<&str> = key.split(':').collect();
                            if parts.len() == 4 {
                                (parts[2].parse::<u32>().ok(), parts[3].parse::<u32>().ok())
                            } else {
                                (
                                    d.selected_episode.as_ref().map(|ep| ep.season_number),
                                    d.selected_episode.as_ref().map(|ep| ep.episode_number),
                                )
                            }
                        } else {
                            (None, None)
                        };
                        (if is_tv { "tv" } else { "movie" }, d.stub.id, s, e)
                    });
                    if let Some((cmt, cid, cs, ce)) = cache_entry {
                        self.modal_stream_cache_put(cmt, cid, cs, ce, streams.clone());
                    }
                    if let Some(d) = self.detail.as_mut() {
                        d.streams = streams.clone();
                        d.loading_streams = false;
                        if handled_by_resolving_player {
                            d.autoplay_when_ready = false;
                        } else if d.autoplay_when_ready {
                            d.autoplay_when_ready = false;
                            // Only autoplay if the user did not leave Screen::Player via Back
                            // and is not already playing an offline local download.
                            if !streams.is_empty()
                                && matches!(self.screen, Screen::Player)
                                && self.player.as_ref().is_none_or(|p| !p.is_offline)
                            {
                                autoplay_payload = Some((
                                    d.stub.clone(),
                                    d.selected_episode.clone(),
                                    pref,
                                    streams,
                                    None,
                                ));
                            }
                        } else if !streams.is_empty()
                            && matches!(self.screen, Screen::Detail)
                            && player_idle
                        {
                            // Proactively pre-buffer the top ranked stream at the user's saved
                            // resume timestamp while they view the Movie/TV Detail page.
                            let cand = if pref == PreferredQuality::Auto {
                                let orig_lang = self
                                    .store
                                    .store
                                    .get_cached_item_features(&d.stub.media_type, d.stub.id)
                                    .ok()
                                    .flatten()
                                    .and_then(|f| f.original_language);
                                pick_auto_starter_source_for_lang(
                                    &streams,
                                    bw,
                                    orig_lang.as_deref(),
                                )
                            } else {
                                best_source_for_quality(&streams, pref)
                            };
                            if let Some(src) = cand {
                                let season = d.selected_episode.as_ref().map(|e| e.season_number);
                                let ep_num = d.selected_episode.as_ref().map(|e| e.episode_number);
                                preload_candidate = Some((
                                    d.stub.id,
                                    d.stub.media_type.clone(),
                                    season,
                                    ep_num,
                                    src,
                                ));
                            }
                        }
                    }
                    if let Some((media_id, media_type, season, ep_num, src)) = preload_candidate {
                        self.start_detail_preload_for_source(
                            media_id,
                            media_type,
                            season,
                            ep_num,
                            src,
                            ctx,
                        );
                    }
                    if let Some((item, ep, q, all, resume_pos)) = autoplay_payload {
                        if q == PreferredQuality::Auto {
                            self.start_auto_playback(item, ep, all, resume_pos, ctx);
                        } else if let Some(best) = best_source_for_quality(&all, q)
                            .or_else(|| all.first().cloned())
                        {
                            self.start_playback(item, ep, best, q, all, resume_pos, ctx);
                        }
                    }
                }
                EngineEvent::DetailPreloadReady {
                    media_id,
                    media_type,
                    season,
                    episode,
                    info_hash,
                    active_stream,
                } => {
                    let tiny_storage = self.store.tiny_storage_mode();
                    let bw = self.bandwidth_mbps;
                    let mut handed_to_player = false;
                    if let Some(p) = self.player.as_mut()
                        && !p.is_offline
                        && p.active_source.info_hash == info_hash
                    {
                        handed_to_player = true;
                        let url = active_stream.stream_url.clone();
                        let cache_bytes = adaptive_mpv_cache_bytes(
                            bw,
                            Some(active_stream.download_speed_mbps),
                            false,
                            tiny_storage,
                        );
                        p.stream_info = Some(active_stream.clone());
                        if p.mpv_loaded_url.as_deref() != Some(&url) {
                            if let Some(engine) = self.engine.clone() {
                                let cancel_hash = info_hash.clone();
                                self.runtime.spawn(async move {
                                    engine
                                        .current_streamer()
                                        .await
                                        .cancel_warming(&cancel_hash)
                                        .await;
                                });
                            }
                            let resume_at = p.pending_seek_secs.take();
                            if let Some(mpv) = &self.mpv {
                                mpv.set_cache_bytes(cache_bytes);
                                mpv.load_file_at(&url, resume_at);
                            }
                            p.applied_cache_bytes = Some(cache_bytes);
                            p.mpv_loaded_url = Some(url);
                            p.resume_verify_secs = resume_at;
                            p.resume_verify_not_before =
                                resume_at.map(|_| Instant::now() + Duration::from_millis(500));
                            p.last_stream_started_at = Instant::now();
                            if p.show_resume_flash {
                                if let Some(secs) = resume_at {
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
                        self.detail_preload = None;
                    }
                    if !handed_to_player {
                        let matches_detail = matches!(self.screen, Screen::Detail)
                            && self.detail_preload.as_ref().is_some_and(|pre| {
                                pre.media_id == media_id
                                    && pre.media_type == media_type
                                    && pre.season == season
                                    && pre.episode == episode
                                    && pre.stream_infohash_or_url == info_hash
                            });
                        if matches_detail {
                            if let Some(pre) = self.detail_preload.as_mut() {
                                pre.active_stream = Some(active_stream);
                                pre.in_flight = false;
                            }
                        } else if !self.is_hash_in_active_use(&active_stream.info_hash) {
                            self.stop_torrent_bg(
                                active_stream.info_hash,
                                "stale_detail_preload_ready",
                            );
                        }
                    }
                }
                EngineEvent::DetailPreloadDebridReady {
                    media_id,
                    media_type,
                    season,
                    episode,
                    info_hash,
                    resolved,
                } => {
                    let tiny_storage = self.store.tiny_storage_mode();
                    let bw = self.bandwidth_mbps;
                    let mut handed_to_player = false;
                    if let Some(p) = self.player.as_mut()
                        && !p.is_offline
                        && p.active_source.info_hash == info_hash
                    {
                        handed_to_player = true;
                        let url = resolved.direct_url.clone();
                        let cache_bytes =
                            adaptive_mpv_cache_bytes(bw, None, true, tiny_storage);
                        p.active_source.direct_url = Some(url.clone());
                        p.active_source.is_debrid_cached = true;
                        p.active_source.debrid_provider = Some(resolved.provider);
                        p.ladder.is_debrid_direct = true;
                        if p.mpv_loaded_url.as_deref() != Some(&url) {
                            let resume_at = p.pending_seek_secs.take();
                            if let Some(mpv) = &self.mpv {
                                mpv.set_cache_bytes(cache_bytes);
                                mpv.load_file_at(&url, resume_at);
                            }
                            p.applied_cache_bytes = Some(cache_bytes);
                            p.mpv_loaded_url = Some(url);
                            p.resume_verify_secs = resume_at;
                            p.resume_verify_not_before =
                                resume_at.map(|_| Instant::now() + Duration::from_millis(500));
                            p.last_stream_started_at = Instant::now();
                            if p.show_resume_flash {
                                if let Some(secs) = resume_at {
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
                        self.detail_preload = None;
                    }
                    if !handed_to_player
                        && matches!(self.screen, Screen::Detail)
                        && let Some(pre) = self.detail_preload.as_mut()
                        && pre.media_id == media_id
                        && pre.media_type == media_type
                        && pre.season == season
                        && pre.episode == episode
                        && pre.stream_infohash_or_url == info_hash
                    {
                        pre.resolved_direct_url = Some(resolved.direct_url);
                        pre.resolved_debrid_provider = Some(resolved.provider);
                        pre.in_flight = false;
                    }
                }
                EngineEvent::DetailPreloadFailed {
                    media_id,
                    info_hash,
                } => {
                    if self.detail_preload.as_ref().is_some_and(|pre| {
                        pre.media_id == media_id && pre.stream_infohash_or_url == info_hash
                    }) {
                        self.detail_preload = None;
                    }
                    if matches!(self.screen, Screen::Detail) && self.player.is_none() {
                        self.cascade_detail_preload(media_id, &info_hash, ctx);
                    }
                    // If the user already clicked Play while detail preload was in flight,
                    // fall back to starting the stream directly so playback never hangs.
                    let fallback_req = self.player.as_ref().and_then(|p| {
                        if p.active_source.info_hash == info_hash && p.mpv_loaded_url.is_none() {
                            Some((
                                p.active_source.info_hash.clone(),
                                p.active_source.file_idx,
                                p.active_source.trackers.clone(),
                            ))
                        } else {
                            None
                        }
                    });
                    if let (Some((hash, file_idx, trackers)), Some(engine)) =
                        (fallback_req, self.engine.clone())
                    {
                        let tx = self.tx.clone();
                        let ctx_s = ctx.clone();
                        self.runtime.spawn(async move {
                            match engine.start_stream(&hash, file_idx, &trackers).await {
                                Ok(info) => {
                                    let _ = tx.send(EngineEvent::StreamStarted(info));
                                }
                                Err(e) => {
                                    let _ = tx.send(EngineEvent::StreamError(e.to_string()));
                                }
                            }
                            ctx_s.request_repaint();
                        });
                    }
                }
                EngineEvent::StreamStarted(info) => {
                    let tiny_storage = self.store.tiny_storage_mode();
                    let bw = self.bandwidth_mbps;
                    if let Some(p) = self.player.as_mut()
                        && !p.is_offline
                        && p.active_source.info_hash == info.info_hash
                    {
                        let url = info.stream_url.clone();
                        let cache_bytes = adaptive_mpv_cache_bytes(
                            bw,
                            Some(info.download_speed_mbps),
                            false,
                            tiny_storage,
                        );
                        p.stream_info = Some(info);
                        if p.mpv_loaded_url.as_deref() != Some(&url) {
                            let resume_at = p.pending_seek_secs.take();
                            if let Some(mpv) = &self.mpv {
                                mpv.set_cache_bytes(cache_bytes);
                                mpv.load_file_at(&url, resume_at);
                            }
                            p.applied_cache_bytes = Some(cache_bytes);
                            p.mpv_loaded_url = Some(url);
                            p.resume_verify_secs = resume_at;
                            p.resume_verify_not_before =
                                resume_at.map(|_| Instant::now() + Duration::from_millis(500));
                            p.last_stream_started_at = Instant::now();
                            if p.show_resume_flash {
                                if let Some(secs) = resume_at {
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
                EngineEvent::DebridStreamReady {
                    info_hash,
                    resolved,
                } => {
                    let tiny_storage = self.store.tiny_storage_mode();
                    let bw = self.bandwidth_mbps;
                    if let Some(p) = self.player.as_mut()
                        && !p.is_offline
                        && p.active_source.info_hash == info_hash
                    {
                        let url = resolved.direct_url.clone();
                        let cache_bytes =
                            adaptive_mpv_cache_bytes(bw, None, true, tiny_storage);
                        p.active_source.direct_url = Some(url.clone());
                        p.active_source.is_debrid_cached = true;
                        p.active_source.debrid_provider = Some(resolved.provider);
                        p.ladder.is_debrid_direct = true;
                        if p.mpv_loaded_url.as_deref() != Some(&url) {
                            let resume_at = p.pending_seek_secs.take();
                            if let Some(mpv) = &self.mpv {
                                mpv.set_cache_bytes(cache_bytes);
                                mpv.load_file_at(&url, resume_at);
                            }
                            p.applied_cache_bytes = Some(cache_bytes);
                            p.mpv_loaded_url = Some(url);
                            p.resume_verify_secs = resume_at;
                            p.resume_verify_not_before =
                                resume_at.map(|_| Instant::now() + Duration::from_millis(500));
                            p.last_stream_started_at = Instant::now();
                            if p.show_resume_flash {
                                if let Some(secs) = resume_at {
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
                EngineEvent::DebridPreloadReady { target, resolved } => {
                    let cur_t = self
                        .player
                        .as_ref()
                        .map(|p| p.snapshot.time_pos)
                        .unwrap_or(0.0);
                    let matches_target = self
                        .player
                        .as_ref()
                        .and_then(|p| p.auto_upgrade_target.as_ref())
                        .is_some_and(|t| t.info_hash == target.info_hash);
                    if matches_target {
                        self.swap_to_debrid_stream(target, resolved, cur_t);
                    }
                }
                EngineEvent::HttpCdnPreloadReady { target } => {
                    let cur_t = self
                        .player
                        .as_ref()
                        .map(|p| p.snapshot.time_pos)
                        .unwrap_or(0.0);
                    let should_swap = self.player.as_ref().is_some_and(|p| {
                        p.active_source.is_http_cdn
                            && p.ladder.is_auto
                            && !p.ladder.manual_override
                            && !p.snapshot.paused
                            && p.auto_upgrade_target.as_ref().is_some_and(|t| {
                                QualityTier::from_quality_str(&t.quality)
                                    == QualityTier::from_quality_str(&target.quality)
                            })
                    });
                    if should_swap {
                        self.swap_to_http_cdn_stream(target, cur_t);
                    }
                }
                EngineEvent::HttpCdnPreloadFailed {
                    target_tier,
                    failed_keys,
                } => {
                    if let Some(p) = self.player.as_mut() {
                        for k in failed_keys {
                            p.tried_stream_keys.insert(k);
                        }
                        p.ladder.blocked_tiers.insert(target_tier);
                        p.preload_started = false;
                        let pool = scoped_sources_for_active(
                            &p.available_sources,
                            p.active_source.is_http_cdn,
                        );
                        p.auto_upgrade_target = p
                            .ladder
                            .next_upgrade_tier()
                            .and_then(|t| best_source_for_tier(&pool, t))
                            .filter(|s| {
                                stream_source_key(s) != stream_source_key(&p.active_source)
                            });
                    }
                }
                EngineEvent::StreamStats(info) => {
                    let tiny_storage = self.store.tiny_storage_mode();
                    let bw = self.bandwidth_mbps;
                    if let Some(p) = self.player.as_mut()
                        && !p.is_offline
                        && p.active_source.info_hash == info.info_hash
                    {
                        let cache_bytes = adaptive_mpv_cache_bytes(
                            bw,
                            Some(info.download_speed_mbps),
                            false,
                            tiny_storage,
                        );
                        if p.applied_cache_bytes.is_none_or(|prev| cache_bytes > prev) {
                            if let Some(mpv) = &self.mpv {
                                mpv.set_cache_bytes(cache_bytes);
                            }
                            p.applied_cache_bytes = Some(cache_bytes);
                        }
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
                EngineEvent::HomePrewarmed { key, info_hash } => {
                    if self.home_prewarm_target_key.as_ref() == Some(&key)
                        && self.player.is_none()
                        && matches!(self.screen, Screen::Home)
                    {
                        self.home_prewarmed_hash = Some(info_hash);
                    } else if !self.is_hash_in_active_use(&info_hash) {
                        self.stop_torrent_bg(info_hash, "stale_home_prewarmed");
                    }
                }
                EngineEvent::IntroSegmentsLoaded {
                    tmdb_id,
                    season,
                    episode,
                    segments,
                } => {
                    if let Some(p) = self.player.as_mut() {
                        let p_s = p.episode.as_ref().map(|e| e.season_number).unwrap_or(0);
                        let p_e = p.episode.as_ref().map(|e| e.episode_number).unwrap_or(0);
                        if p.item.id == tmdb_id && p_s == season && p_e == episode {
                            p.theintrodb_segments = segments;
                            let chap_pairs: Vec<(String, f64)> = p
                                .snapshot
                                .chapters
                                .iter()
                                .map(|c| (c.title.clone(), c.time_secs))
                                .collect();
                            let chap_segs =
                                detect_segments_from_chapters(&chap_pairs, p.snapshot.duration);
                            p.intro_segments = merge_layered_segments(
                                p.theintrodb_segments.clone(),
                                chap_segs,
                                p.fingerprint_intro_window,
                            );
                        }
                    }
                }
                EngineEvent::NextEpisodeLoaded {
                    tmdb_id,
                    season,
                    episode,
                    next_episode,
                } => {
                    if let Some(p) = self.player.as_mut()
                        && p.item.id == tmdb_id
                        && p.episode
                            .as_ref()
                            .is_some_and(|e| e.season_number == season && e.episode_number == episode)
                    {
                        p.next_episode = next_episode;
                    }
                }
                EngineEvent::NextEpPrewarmed {
                    tmdb_id,
                    season,
                    episode,
                    info_hash,
                    streams: raw_streams,
                } => {
                    let harbor = &self.settings_page.harbor;
                    let streams = velvet_core::filter_streams_by_settings(
                        raw_streams,
                        harbor.exclude_cam_ts,
                        harbor.max_stream_gb,
                        &harbor.prefer_codec,
                        harbor.prefer_hdr,
                    );
                    let matched = self.player.as_mut().is_some_and(|p| {
                        if p.item.id == tmdb_id
                            && p.next_episode.as_ref().is_some_and(|e| {
                                e.season_number == season && e.episode_number == episode
                            })
                        {
                            p.next_ep_prewarmed_hash = Some(info_hash.clone());
                            p.next_ep_streams = streams.clone();
                            true
                        } else {
                            false
                        }
                    });
                    if !matched
                        && !info_hash.is_empty()
                        && !self.is_hash_in_active_use(&info_hash)
                    {
                        self.stop_torrent_bg(info_hash, "stale_next_ep_prewarmed");
                    }
                }
                EngineEvent::NextEpStreamsReady {
                    item,
                    episode,
                    streams: raw_streams,
                } => {
                    let harbor = &self.settings_page.harbor;
                    let streams = velvet_core::filter_streams_by_settings(
                        raw_streams,
                        harbor.exclude_cam_ts,
                        harbor.max_stream_gb,
                        &harbor.prefer_codec,
                        harbor.prefer_hdr,
                    );
                    let pref = self.store.settings.preferred_quality;
                    if pref == PreferredQuality::Auto {
                        self.start_auto_playback(item, Some(episode), streams, Some(0.0), ctx);
                    } else if let Some(best) = best_source_for_quality(&streams, pref) {
                        self.start_playback(
                            item,
                            Some(episode),
                            best,
                            pref,
                            streams,
                            Some(0.0),
                            ctx,
                        );
                    }
                }
                EngineEvent::StreamError(err) => {
                    if let Some(p) = self.player.as_mut()
                        && !p.is_offline
                    {
                        p.resolving_streams = false;
                        p.snapshot.buffering = false;
                        p.buffer_alpha = 0.0;
                        p.stream_error = Some(err);
                    }
                    if let Some(d) = self.detail.as_mut() {
                        d.loading_streams = false;
                        d.autoplay_when_ready = false;
                    }
                }
                EngineEvent::BandwidthMeasured(mbps) => {
                    self.bandwidth_mbps = mbps;
                    self.bandwidth_checking = false;
                    self.maybe_prewarm_home_candidate();
                }
                EngineEvent::SubtitlesLoaded(subs) => {
                    let embedded_first = self
                        .settings_page
                        .harbor
                        .subtitle_source_priority
                        .eq_ignore_ascii_case("embedded_first");
                    let mut auto_select_ext = None;
                    if let Some(p) = self.player.as_mut() {
                        p.searching_community_subs = false;
                        p.external_subs = subs;
                        if p.downloading_sub_lang.is_none()
                            && let Some(want_code) = p.preferred_sub_lang.as_deref()
                        {
                            let ready_for_tracks = !p.snapshot.idle
                                && !p.snapshot.buffering
                                && p.snapshot.duration > 1.0
                                && !p.snapshot.audio_tracks.is_empty();
                            let has_ext_for_lang = p
                                .active_ext_sub_path
                                .as_ref()
                                .is_some_and(|(_, c, path)| c == want_code && path.exists());
                            if embedded_first {
                                if ready_for_tracks && !has_ext_for_lang {
                                    if let Some(emb) =
                                        find_best_embedded_sub(&p.snapshot.sub_tracks, want_code)
                                    {
                                        p.native_sub_active = false;
                                        p.needs_sub_apply = false;
                                        if let Some(mpv) = &self.mpv {
                                            mpv.set_sub_track(Some(emb.best_track_id));
                                            mpv.set_sub_delay(p.sub_delay_secs);
                                        }
                                    } else if let Some(ext) = p
                                        .external_subs
                                        .iter()
                                        .filter(|s| s.lang_code == want_code)
                                        .max_by_key(|s| (s.is_synced, s.score))
                                    {
                                        auto_select_ext = Some(ext.clone());
                                    }
                                }
                            } else {
                                let has_bitmap_emb =
                                    crate::mpv_gl::dedup_sub_tracks(&p.snapshot.sub_tracks)
                                        .iter()
                                        .any(|o| o.canonical_code == want_code && o.is_bitmap);
                                if (p.needs_sub_apply
                                    || (ready_for_tracks && !has_bitmap_emb && !has_ext_for_lang))
                                    && !has_bitmap_emb
                                    && !has_ext_for_lang
                                    && let Some(ext) = p
                                        .external_subs
                                        .iter()
                                        .filter(|s| s.lang_code == want_code)
                                        .max_by_key(|s| (s.is_synced, s.score))
                                {
                                    auto_select_ext = Some(ext.clone());
                                }
                            }
                        }
                    }
                    if let Some(ext) = auto_select_ext {
                        self.select_external_subtitle(ext, ctx);
                    }
                }
                EngineEvent::ExternalSubReady(sub_id, lang_code, path, cues) => {
                    let mut try_fallback = false;
                    if let Some(p) = self.player.as_mut() {
                        p.sub_tried_ext_ids.insert(sub_id.clone());
                        p.active_ext_sub_path = Some((sub_id, lang_code.clone(), path.clone()));
                        p.preferred_sub_lang = Some(lang_code);
                        p.downloading_sub_lang = None;
                        p.sub_apply_attempts = 0;
                        p.sub_smart_applied_at_pos = None;
                        p.sub_smart_seen_cue = false;
                        if !cues.is_empty() {
                            p.native_sub_cues = cues;
                            p.native_sub_active = true;
                            p.needs_sub_apply = false;
                            if let Some(mpv) = &self.mpv {
                                mpv.clear_subtitles();
                            }
                        } else {
                            try_fallback = true;
                            p.native_sub_active = false;
                            p.native_sub_cues.clear();
                            let ready = !p.snapshot.idle
                                && !p.snapshot.buffering
                                && p.snapshot.duration > 1.0
                                && !p.snapshot.audio_tracks.is_empty();
                            if ready && let Some(mpv) = &self.mpv {
                                mpv.add_external_sub(&path.to_string_lossy());
                                mpv.set_sub_delay(p.sub_delay_secs);
                                p.sub_apply_attempts = 1;
                            }
                            p.needs_sub_apply = true;
                        }
                    }
                    if try_fallback {
                        let _ = self.try_switch_next_subtitle_variant(ctx);
                    }
                }
                EngineEvent::ExternalSubFailed(lang_code) => {
                    let matched = if let Some(p) = self.player.as_mut()
                        && p.downloading_sub_lang.as_deref() == Some(lang_code.as_str())
                    {
                        p.downloading_sub_lang = None;
                        true
                    } else {
                        false
                    };
                    if matched
                        && !self.try_switch_next_subtitle_variant(ctx)
                        && let Some(p) = self.player.as_mut()
                    {
                        p.notice = Some((
                            format!("Failed loading {} subtitle", lang_code.to_uppercase()),
                            Instant::now(),
                        ));
                    }
                }
                EngineEvent::UpdateCheckFinished(res) => {
                    self.settings_page.update_checking = false;
                    match res {
                        Ok(velvet_core::updater::UpdateCheckOutcome::Disabled) => {
                            self.settings_page.update_release_url = None;
                            self.settings_page.update_latest_tag = None;
                            self.settings_page.update_notes = None;
                            self.settings_page.update_status = Some((
                                "Update checks are disabled.".to_owned(),
                                false,
                            ));
                        }
                        Ok(velvet_core::updater::UpdateCheckOutcome::UpToDate { current }) => {
                            self.settings_page.update_release_url = None;
                            self.settings_page.update_latest_tag = None;
                            self.settings_page.update_notes = None;
                            self.settings_page.update_status = Some((
                                format!("You're up to date (v{current})."),
                                false,
                            ));
                        }
                        Ok(velvet_core::updater::UpdateCheckOutcome::UpdateAvailable {
                            latest_tag,
                            release_url,
                            notes_summary,
                            ..
                        }) => {
                            self.settings_page.update_release_url = Some(release_url);
                            self.settings_page.update_latest_tag = Some(latest_tag.clone());
                            self.settings_page.update_notes =
                                (!notes_summary.trim().is_empty()).then_some(notes_summary);
                            self.settings_page.update_status = None;
                        }
                        Err(e) => {
                            self.settings_page.update_release_url = None;
                            self.settings_page.update_latest_tag = None;
                            self.settings_page.update_notes = None;
                            self.settings_page.update_status =
                                Some((format!("Update check failed: {e}"), true));
                        }
                    }
                }
                EngineEvent::UpdateDownloadProgress(prog) => {
                    self.settings_page.update_progress = Some(prog);
                }
                EngineEvent::UpdateDownloadFinished(res) => {
                    self.settings_page.update_downloading = false;
                    match res {
                        Ok(staged) => {
                            self.settings_page.update_ready_to_restart = true;
                            self.settings_page.update_status = Some((
                                format!(
                                    "{} ready — click Restart to Update ({} changed file(s)).",
                                    staged.tag, staged.files_updated
                                ),
                                false,
                            ));
                        }
                        Err(e) => {
                            self.settings_page.update_status =
                                Some((format!("Update download failed: {e}"), true));
                        }
                    }
                }
                EngineEvent::TrailerResolved(media_id, urls) => {
                    if let Some(d) = self.detail.as_mut()
                        && d.stub.id == media_id
                    {
                        d.trailer_resolving = false;
                        d.trailer_failed = urls.is_none();
                        let has_urls = urls.is_some();
                        d.trailer_urls = urls;
                        if has_urls && !d.trailer_loaded {
                            if !matches!(self.screen, Screen::Detail) {
                                d.trailer_dwell_started_at = Instant::now();
                            }
                            ctx.request_repaint();
                        }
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
                    region,
                    page,
                    sort_by,
                    items,
                } => {
                    if self.genre_browse.media_type == media_type
                        && self.genre_browse.selected_genre == genre_id
                        && self.genre_browse.selected_region == region
                        && self.genre_browse.tmdb_sort_by() == sort_by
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
                EngineEvent::Download(dl_ev) => {
                    self.apply_download_event(dl_ev);
                }
                EngineEvent::DownloadsSynced(records) => {
                    self.downloads = records;
                }
                EngineEvent::DownloadFolderPicked(picked) => {
                    self.download_dir_picking = false;
                    if let Some(path) = picked {
                        self.apply_download_root(path, ctx);
                    }
                }
                EngineEvent::DownloadNotice { message, is_error } => {
                    self.download_status = Some((message, is_error));
                }
                EngineEvent::DownloadModalSourcesLoaded {
                    tmdb_id,
                    season,
                    episode,
                    streams,
                } => {
                    let cache_mt = if season.is_some() { "tv" } else { "movie" };
                    self.modal_stream_cache_put(
                        cache_mt,
                        tmdb_id,
                        season,
                        episode,
                        streams.clone(),
                    );
                    let default_q = self.store.settings.preferred_quality;
                    if let Some(modal) = self.download_modal.as_mut()
                        && modal.tmdb_id == tmdb_id
                        && modal.season == season
                        && modal.episode == episode
                    {
                        modal.set_sources(streams, default_q);
                    }
                }
                EngineEvent::DownloadModalChecklistLoaded { tmdb_id, episodes } => {
                    if let Some(modal) = self.download_modal.as_mut()
                        && modal.tmdb_id == tmdb_id
                        && modal.is_batch_mode()
                    {
                        modal.merge_checklist_episodes(episodes);
                    }
                }
                EngineEvent::OnboardingCatalogLoaded { profile_id, items } => {
                    if let Some(state) = self.onboarding.as_mut()
                        && state.profile_id == profile_id
                    {
                        let page = state.page;
                        let has_more = state.has_more;
                        state.merge_catalog(items, page, has_more);
                    }
                }
                EngineEvent::OnboardingDiscoverLoaded {
                    profile_id,
                    media_type,
                    genre_id,
                    region,
                    sort_by,
                    page,
                    items,
                } => {
                    if let Some(state) = self.onboarding.as_mut()
                        && state.profile_id == profile_id
                        && state.media_type == media_type
                        && state.selected_genre == genre_id
                        && state.selected_region == region
                        && state.tmdb_sort_by() == sort_by
                    {
                        let has_more = !items.is_empty();
                        state.merge_catalog(items, page, has_more);
                    }
                }
                EngineEvent::OnboardingDiscoverError { profile_id } => {
                    if let Some(state) = self.onboarding.as_mut()
                        && state.profile_id == profile_id
                    {
                        state.fetching_catalog = false;
                        state.loading = false;
                    }
                }
                EngineEvent::PersonalizedHomeLoaded { profile_id, feed } => {
                    if self.store.active_profile_id == Some(profile_id) {
                        self.personalized_feed = Some(feed);
                        self.feed_rev = self.feed_rev.wrapping_add(1);
                        self.maybe_prewarm_home_candidate();
                    }
                }
                EngineEvent::ExternalAudioPicked(picked) => {
                    if let Some(path) = picked {
                        self.attach_external_audio(&path);
                    }
                }
                EngineEvent::CustomShaderPicked(picked) => {
                    if let Some(path) = picked {
                        self.settings_page.harbor.custom_shader_path =
                            path.to_string_lossy().into_owned();
                        self.settings_page.harbor.shader_preset = "custom".to_owned();
                        let _ = self.store.save_harbor_settings(&self.settings_page.harbor);
                        let (is_anime, height_px) = self.active_shader_context();
                        if let Some(mpv) = &self.mpv {
                            apply_harbor_to_mpv(
                                mpv,
                                &self.settings_page.harbor,
                                is_anime,
                                height_px,
                            );
                        }
                        self.settings_page.mark_saved_toast(ctx);
                    }
                }
                EngineEvent::DebridTestResult { ok, message } => {
                    self.settings_page.debrid_test_status = Some((message, !ok));
                }
                EngineEvent::HttpBackendProbed { backend_id, result } => {
                    let mut settings_changed = false;
                    if result.ok {
                        let detected_name =
                            (!result.name.is_empty()).then_some(result.name.clone());
                        let detected_kind =
                            (!result.kind.is_empty()).then_some(result.kind.clone());
                        self.http_backend_status.insert(
                            backend_id.clone(),
                            HttpBackendStatus::Ready {
                                latency_ms: result.latency_ms,
                                detected_name: detected_name.clone(),
                                detected_kind: detected_kind.clone(),
                            },
                        );
                        if let Some(backend) = self
                            .settings_page
                            .harbor
                            .http_backends
                            .iter_mut()
                            .find(|b| b.id == backend_id)
                        {
                            let name_trimmed = backend.name.trim();
                            let is_placeholder_name = name_trimmed.is_empty()
                                || name_trimmed.eq_ignore_ascii_case("Custom")
                                || name_trimmed.eq_ignore_ascii_case("New Backend")
                                || name_trimmed.eq_ignore_ascii_case("HTTP Backend")
                                || name_trimmed.starts_with("http://")
                                || name_trimmed.starts_with("https://");
                            if is_placeholder_name
                                && let Some(name) = detected_name
                            {
                                backend.name = name;
                                settings_changed = true;
                            }
                            let kind_trimmed = backend.kind.trim();
                            if (kind_trimmed.is_empty()
                                || kind_trimmed.eq_ignore_ascii_case("Custom"))
                                && let Some(kind) = detected_kind
                            {
                                backend.kind = kind;
                                settings_changed = true;
                            }
                        }
                    } else {
                        self.http_backend_status.insert(
                            backend_id,
                            HttpBackendStatus::Offline {
                                error: result
                                    .error
                                    .unwrap_or_else(|| "Unreachable".to_string()),
                            },
                        );
                    }
                    if self.home_ping_auto_sort_pending
                        && self.settings_page.harbor.http_auto_sort_by_latency
                    {
                        if self.sort_http_backends_by_latency() {
                            settings_changed = true;
                        }
                        let any_testing = self
                            .settings_page
                            .harbor
                            .http_backends
                            .iter()
                            .any(|b| {
                                b.enabled
                                    && matches!(
                                        self.http_backend_status.get(&b.id),
                                        Some(HttpBackendStatus::Testing)
                                    )
                            });
                        if !any_testing {
                            self.home_ping_auto_sort_pending = false;
                            let summary: Vec<String> = self
                                .settings_page
                                .harbor
                                .http_backends
                                .iter()
                                .enumerate()
                                .filter(|(_, b)| b.enabled)
                                .map(|(i, b)| match self.http_backend_status.get(&b.id) {
                                    Some(HttpBackendStatus::Ready { latency_ms, .. }) => {
                                        format!("{:02}:{}({}ms)", i + 1, b.name, latency_ms)
                                    }
                                    Some(HttpBackendStatus::Offline { .. }) => {
                                        format!("{:02}:{}(offline)", i + 1, b.name)
                                    }
                                    _ => format!("{:02}:{}(untested)", i + 1, b.name),
                                })
                                .collect();
                            info!(order = %summary.join(", "), "Home auto-ping sorted backends");
                        }
                    } else if self.home_ping_auto_sort_pending {
                        self.home_ping_auto_sort_pending = false;
                    }
                    if settings_changed {
                        let _ = self
                            .store
                            .save_harbor_settings(&self.settings_page.harbor);
                    }
                }
                EngineEvent::BackupStatus { message, is_error } => {
                    self.settings_page.backup_status = Some((message, is_error));
                }
                EngineEvent::BackupImportLoaded(res) => match res {
                    Ok(json) => match self.store.import_backup_json(&json) {
                        Ok(count) => {
                            let loaded = self.store.load_harbor_settings().unwrap_or_default();
                            self.settings_page.sync_from_harbor(loaded.clone());
                            apply_theme_to_visuals(
                                ctx,
                                crate::theme::accent_color_or_default(&loaded.accent_color_hex),
                                &loaded.surface_theme,
                            );
                            let (is_anime, height_px) = self.active_shader_context();
                            if let Some(mpv) = &self.mpv {
                                apply_harbor_to_mpv(mpv, &loaded, is_anime, height_px);
                            }
                            let zoom = (loaded.ui_scale_pct.clamp(50, 150) as f32) / 100.0;
                            ctx.set_zoom_factor(zoom);
                            if !loaded.show_anime_tab && self.nav_tab == NavTab::Anime {
                                self.nav_tab = NavTab::Home;
                                self.nav_tab_changed_at = Instant::now();
                            }
                            if let Some(mgr) = self.download_manager.as_ref() {
                                mgr.set_max_concurrent(loaded.download_max_concurrent.clamp(1, 4));
                            }
                            self.sync_reduced_motion(ctx, false);
                            self.reapply_maturity_filters();
                            self.hidden_keys = self.store.list_hidden_keys();
                            self.hidden_rev = self.hidden_rev.wrapping_add(1);
                            self.history_rev = self.history_rev.wrapping_add(1);
                            self.trigger_personalization_refresh();
                            self.settings_page.backup_status = Some((
                                format!("Restored backup ({count} items)."),
                                false,
                            ));
                        }
                        Err(e) => {
                            self.settings_page.backup_status =
                                Some((format!("Backup import failed: {e}"), true));
                        }
                    },
                    Err(e) => {
                        self.settings_page.backup_status = Some((e, true));
                    }
                },
                EngineEvent::AnimeRowsLoaded {
                    seq,
                    key,
                    is_prefetch,
                    rows,
                } => {
                    if is_prefetch {
                        self.anime_prefetching.remove(&key);
                    }
                    let maturity = self.store.active_maturity();
                    let filtered_rows: Vec<CatalogRow> = rows
                        .into_iter()
                        .map(|mut row| {
                            row.items = velvet_core::profiles::filter_items_by_maturity(
                                row.items, maturity,
                            );
                            row
                        })
                        .filter(|r| !r.items.is_empty())
                        .collect();
                    if !filtered_rows.is_empty() {
                        let entry = self.anime_cache.entry(key).or_default();
                        entry.rows = filtered_rows.clone();
                    }
                    let matches_active = key == self.current_anime_cache_key();
                    if (!is_prefetch && seq == self.anime_request_seq && matches_active)
                        || (is_prefetch
                            && matches_active
                            && self.anime_rows.is_empty()
                            && !filtered_rows.is_empty())
                    {
                        self.anime_rows = filtered_rows;
                        self.anime_loading = false;
                    }
                }
                EngineEvent::AnimeGridPageLoaded {
                    seq,
                    key,
                    is_prefetch,
                    page,
                    items,
                } => {
                    if is_prefetch {
                        self.anime_prefetching.remove(&key);
                    }
                    let maturity = self.store.active_maturity();
                    let filtered =
                        velvet_core::profiles::filter_items_by_maturity(items, maturity);
                    let entry = self.anime_cache.entry(key).or_default();
                    if page == 1 {
                        entry.grid_items.clear();
                        entry.grid_exhausted = false;
                        entry.next_page = 1;
                    }
                    let mut existing: HashSet<(String, u64)> = entry
                        .grid_items
                        .iter()
                        .map(|m| (m.media_type.clone(), m.id))
                        .collect();
                    let mut added = 0usize;
                    for item in filtered {
                        let item_key = (item.media_type.clone(), item.id);
                        if existing.insert(item_key) {
                            entry.grid_items.push(item);
                            added += 1;
                        }
                    }
                    if added == 0 {
                        entry.grid_exhausted = true;
                    } else {
                        entry.next_page = page + 1;
                    }
                    let updated_items = entry.grid_items.clone();
                    let updated_next_page = entry.next_page;
                    let updated_exhausted = entry.grid_exhausted;
                    let matches_active = key == self.current_anime_cache_key();
                    if (!is_prefetch && seq == self.anime_request_seq && matches_active)
                        || (is_prefetch && matches_active && self.anime_grid_items.is_empty())
                    {
                        self.anime_grid_items = updated_items;
                        self.anime_next_page = updated_next_page;
                        self.anime_grid_exhausted = updated_exhausted;
                        self.anime_loading = false;
                    }
                }
                EngineEvent::AnimeLoadFailed {
                    seq,
                    key,
                    is_prefetch,
                } => {
                    if is_prefetch {
                        self.anime_prefetching.remove(&key);
                    } else if seq == self.anime_request_seq
                        && key == self.current_anime_cache_key()
                    {
                        self.anime_loading = false;
                    }
                }
                EngineEvent::RowPageLoaded {
                    row_id,
                    next_page,
                    items,
                } => {
                    self.row_loading.remove(&row_id);
                    let raw_empty = items.is_empty();
                    let maturity = self.store.active_maturity();
                    let filtered =
                        velvet_core::profiles::filter_items_by_maturity(items, maturity);
                    let entry = self.row_extra_items.entry(row_id.clone()).or_default();
                    let mut existing: HashSet<(String, u64)> = entry
                        .iter()
                        .map(|m| (m.media_type.clone(), m.id))
                        .collect();
                    if let Some(anime_id) = row_id.strip_prefix("anime_row_")
                        && let Some(base_row) = self.anime_rows.iter().find(|r| r.id == anime_id)
                    {
                        for m in &base_row.items {
                            existing.insert((m.media_type.clone(), m.id));
                        }
                    }
                    for item in filtered {
                        let key = (item.media_type.clone(), item.id);
                        if existing.insert(key) {
                            entry.push(item);
                        }
                    }
                    self.row_next_page.insert(row_id.clone(), next_page);
                    if raw_empty || next_page > 25 {
                        self.row_exhausted.insert(row_id);
                    }
                    self.feed_rev = self.feed_rev.wrapping_add(1);
                }
                EngineEvent::RowPageFailed { row_id } => {
                    self.row_loading.remove(&row_id);
                }
            }
        }
    }

    pub fn canonical_anime_key(
        kind: AnimeKind,
        year: Option<u16>,
        season: AnimeSeason,
    ) -> AnimeCacheKey {
        let effective_season = if kind == AnimeKind::Movies {
            AnimeSeason::All
        } else {
            season
        };
        (kind, year, effective_season)
    }

    pub fn current_anime_cache_key(&self) -> AnimeCacheKey {
        Self::canonical_anime_key(self.anime_kind, self.anime_year, self.anime_season)
    }

    pub fn sibling_anime_cache_key(&self) -> AnimeCacheKey {
        match self.anime_kind {
            AnimeKind::Seasons => (AnimeKind::Movies, self.anime_year, AnimeSeason::All),
            AnimeKind::Movies => (AnimeKind::Seasons, self.anime_year, self.anime_season),
        }
    }

    pub fn is_anime_filtered(&self) -> bool {
        self.anime_year.is_some()
            || (self.anime_kind == AnimeKind::Seasons && self.anime_season != AnimeSeason::All)
    }

    pub fn ensure_anime_loaded(&mut self, ctx: &egui::Context) {
        if self.anime_rows.is_empty()
            && self.anime_grid_items.is_empty()
            && !self.anime_loading
            && self.engine.is_some()
        {
            self.refresh_anime_tab(ctx);
        }
    }

    fn prefetch_sibling_anime_kind(&mut self, ctx: &egui::Context) {
        let sibling_key = self.sibling_anime_cache_key();
        let (kind, year, effective_season) = sibling_key;
        let fetch_grid = year.is_some() || effective_season != AnimeSeason::All;
        if self
            .anime_cache
            .get(&sibling_key)
            .is_some_and(|e| e.has_content(fetch_grid))
            || self.anime_prefetching.contains(&sibling_key)
        {
            return;
        }
        let Some(engine) = self.engine.clone() else {
            return;
        };
        self.anime_prefetching.insert(sibling_key);
        let tx = self.tx.clone();
        let ctx_c = ctx.clone();
        self.runtime.spawn(async move {
            if fetch_grid {
                let (rows_res, grid_res) = tokio::join!(
                    engine.tmdb.fetch_anime_rows(kind, year, effective_season),
                    engine
                        .tmdb
                        .fetch_anime_catalog(kind, year, effective_season, 1),
                );
                let mut any_ok = false;
                if let Ok(rows) = rows_res {
                    any_ok = true;
                    let _ = tx.send(EngineEvent::AnimeRowsLoaded {
                        seq: 0,
                        key: sibling_key,
                        is_prefetch: true,
                        rows,
                    });
                }
                if let Ok(items) = grid_res {
                    any_ok = true;
                    let _ = tx.send(EngineEvent::AnimeGridPageLoaded {
                        seq: 0,
                        key: sibling_key,
                        is_prefetch: true,
                        page: 1,
                        items,
                    });
                }
                if !any_ok {
                    let _ = tx.send(EngineEvent::AnimeLoadFailed {
                        seq: 0,
                        key: sibling_key,
                        is_prefetch: true,
                    });
                }
            } else {
                match engine
                    .tmdb
                    .fetch_anime_rows(kind, year, effective_season)
                    .await
                {
                    Ok(rows) => {
                        let _ = tx.send(EngineEvent::AnimeRowsLoaded {
                            seq: 0,
                            key: sibling_key,
                            is_prefetch: true,
                            rows,
                        });
                    }
                    Err(e) => {
                        warn!(error = %e, "Failed prefetching sibling anime rows");
                        let _ = tx.send(EngineEvent::AnimeLoadFailed {
                            seq: 0,
                            key: sibling_key,
                            is_prefetch: true,
                        });
                    }
                }
            }
            ctx_c.request_repaint();
        });
    }

    pub fn refresh_anime_tab(&mut self, ctx: &egui::Context) {
        let key = self.current_anime_cache_key();
        let (kind, year, effective_season) = key;
        let fetch_grid = year.is_some() || effective_season != AnimeSeason::All;

        self.anime_request_seq = self.anime_request_seq.wrapping_add(1);
        let seq = self.anime_request_seq;

        if let Some(cached) = self
            .anime_cache
            .get(&key)
            .filter(|e| e.has_content(fetch_grid))
            .cloned()
        {
            self.anime_rows = cached.rows;
            self.anime_grid_items = cached.grid_items;
            self.anime_next_page = cached.next_page.max(1);
            self.anime_grid_exhausted = cached.grid_exhausted;
            self.anime_loading = false;
            self.prefetch_sibling_anime_kind(ctx);
            return;
        }

        let Some(engine) = self.engine.clone() else {
            return;
        };

        self.anime_loading = true;
        self.anime_rows.clear();
        self.anime_grid_items.clear();
        self.anime_next_page = 1;
        self.anime_grid_exhausted = false;

        let tx = self.tx.clone();
        let ctx_c = ctx.clone();
        self.runtime.spawn(async move {
            if fetch_grid {
                let (rows_res, grid_res) = tokio::join!(
                    engine.tmdb.fetch_anime_rows(kind, year, effective_season),
                    engine
                        .tmdb
                        .fetch_anime_catalog(kind, year, effective_season, 1),
                );
                let mut any_ok = false;
                if let Ok(rows) = rows_res {
                    any_ok = true;
                    let _ = tx.send(EngineEvent::AnimeRowsLoaded {
                        seq,
                        key,
                        is_prefetch: false,
                        rows,
                    });
                }
                if let Ok(items) = grid_res {
                    any_ok = true;
                    let _ = tx.send(EngineEvent::AnimeGridPageLoaded {
                        seq,
                        key,
                        is_prefetch: false,
                        page: 1,
                        items,
                    });
                }
                if !any_ok {
                    let _ = tx.send(EngineEvent::AnimeLoadFailed {
                        seq,
                        key,
                        is_prefetch: false,
                    });
                }
            } else {
                match engine
                    .tmdb
                    .fetch_anime_rows(kind, year, effective_season)
                    .await
                {
                    Ok(rows) => {
                        let _ = tx.send(EngineEvent::AnimeRowsLoaded {
                            seq,
                            key,
                            is_prefetch: false,
                            rows,
                        });
                    }
                    Err(e) => {
                        warn!(error = %e, "Failed fetching anime rows");
                        let _ = tx.send(EngineEvent::AnimeLoadFailed {
                            seq,
                            key,
                            is_prefetch: false,
                        });
                    }
                }
            }
            ctx_c.request_repaint();
        });

        self.prefetch_sibling_anime_kind(ctx);
    }

    pub fn load_more_anime_page(&mut self, ctx: &egui::Context) {
        if self.anime_loading || self.anime_grid_exhausted {
            return;
        }
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let seq = self.anime_request_seq;
        let key = self.current_anime_cache_key();
        let (kind, year, effective_season) = key;
        let page = self.anime_next_page.max(1);
        self.anime_loading = true;
        let tx = self.tx.clone();
        let ctx_c = ctx.clone();
        self.runtime.spawn(async move {
            match engine
                .tmdb
                .fetch_anime_catalog(kind, year, effective_season, page)
                .await
            {
                Ok(items) => {
                    let _ = tx.send(EngineEvent::AnimeGridPageLoaded {
                        seq,
                        key,
                        is_prefetch: false,
                        page,
                        items,
                    });
                }
                Err(e) => {
                    warn!(error = %e, page, "Failed loading more anime catalog page");
                    let _ = tx.send(EngineEvent::AnimeLoadFailed {
                        seq,
                        key,
                        is_prefetch: false,
                    });
                }
            }
            ctx_c.request_repaint();
        });
    }

    pub fn clear_row_pagination(&mut self) {
        self.row_extra_items.clear();
        self.row_next_page.clear();
        self.row_loading.clear();
        self.row_exhausted.clear();
    }

    pub fn initial_next_page_for_source(source: &RowSource) -> u32 {
        match source {
            RowSource::TrendingAll
            | RowSource::TrendingMovies
            | RowSource::TrendingTv
            | RowSource::NowPlayingMovies
            | RowSource::PopularMovies
            | RowSource::PopularTv
            | RowSource::TopRatedMovies
            | RowSource::TopRatedTv
            | RowSource::DiscoverMovie { .. }
            | RowSource::DiscoverTv { .. } => 3,
            RowSource::DetailRecommendations { .. } | RowSource::DetailSimilar { .. } => 2,
            _ => 2,
        }
    }

    pub fn load_more_row_items(
        &mut self,
        row_id: &str,
        source: RowSource,
        ctx: &egui::Context,
    ) {
        if source == RowSource::Static
            || self.row_loading.contains(row_id)
            || self.row_exhausted.contains(row_id)
        {
            return;
        }
        let default_page = Self::initial_next_page_for_source(&source);
        let page = self
            .row_next_page
            .get(row_id)
            .copied()
            .unwrap_or(default_page);
        if page > 25 {
            self.row_exhausted.insert(row_id.to_owned());
            return;
        }
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let row_id_owned = row_id.to_owned();
        self.row_loading.insert(row_id_owned.clone());
        let tx = self.tx.clone();
        let ctx_c = ctx.clone();
        self.runtime.spawn(async move {
            match engine.tmdb.fetch_row_page(&source, page).await {
                Ok(items) => {
                    let _ = tx.send(EngineEvent::RowPageLoaded {
                        row_id: row_id_owned,
                        next_page: page.saturating_add(1),
                        items,
                    });
                }
                Err(e) => {
                    warn!(error = %e, row_id = %row_id_owned, page, "Failed loading horizontal row page");
                    let _ = tx.send(EngineEvent::RowPageFailed {
                        row_id: row_id_owned,
                    });
                }
            }
            ctx_c.request_repaint();
        });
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

    fn tick_player_m5(&mut self, ctx: &egui::Context, dt: f32) {
        if self.player.as_ref().is_none_or(|p| p.resolving_streams) {
            return;
        }
        let in_player_screen = matches!(self.screen, Screen::Player);
        let mut need_next_ep_prewarm: Option<(MediaItem, EpisodeItem, Option<String>)> = None;
        let mut should_advance_next = false;
        let mut failover_trigger: Option<(StreamSource, f64, f64, String)> = None;
        let mut deferred_ext_sub: Option<velvet_core::models::ExternalSubtitle> = None;

        if let Some(p) = self.player.as_mut() {
            if !in_player_screen && p.last_poll.elapsed() >= Duration::from_millis(100) {
                p.last_poll = Instant::now();
                if let Some(mpv) = &self.mpv {
                    let include_tracks =
                        p.needs_audio_apply || p.needs_sub_apply || p.snapshot.audio_tracks.is_empty();
                    let mut snap = mpv.snapshot(include_tracks);
                    if !include_tracks {
                        snap.audio_tracks = p.snapshot.audio_tracks.clone();
                        snap.sub_tracks = p.snapshot.sub_tracks.clone();
                    }
                    if !snap.idle && snap.time_pos > 0.5 {
                        p.last_valid_time_pos = snap.time_pos;
                    }
                    if p.first_frame_at.is_none()
                        && !snap.idle
                        && !snap.buffering
                        && !snap.paused
                        && snap.duration > 2.0
                        && snap.time_pos > 0.2
                    {
                        let now = Instant::now();
                        p.first_frame_at = Some(now);
                        p.mpv_idle_detected_at = None;
                        p.ladder.on_first_frame(now);
                        p.ttff_ms = Some(p.opened_at.elapsed().as_millis() as u64);
                    }
                    if p.needs_audio_apply && !snap.idle && !snap.audio_tracks.is_empty() {
                        let remembered = self.store.remembered_audio_lang(&p.item.media_type, p.item.id);
                        let tid = crate::mpv_gl::pick_initial_audio_track(
                            &snap.audio_tracks,
                            remembered.as_deref(),
                            p.original_language.as_deref(),
                        )
                        .or_else(|| {
                            if remembered.is_some() {
                                return None;
                            }
                            let has_orig = p.original_language.as_deref().is_some_and(|orig| {
                                crate::mpv_gl::dedup_audio_tracks(&snap.audio_tracks, Some(orig))
                                    .iter()
                                    .any(|o| {
                                        o.variant == crate::mpv_gl::AudioTrackVariant::Main
                                            && o.is_original
                                    })
                            });
                            if has_orig {
                                return None;
                            }
                            let prof_pref = self
                                .store
                                .active_profile()
                                .map(|prof| prof.preferred_audio_lang.clone())
                                .filter(|l| {
                                    let t = l.trim();
                                    !t.is_empty() && !t.eq_ignore_ascii_case("Original")
                                });
                            prof_pref.as_deref().and_then(|pref| {
                                crate::mpv_gl::pick_initial_audio_track(
                                    &snap.audio_tracks,
                                    Some(pref),
                                    None,
                                )
                            })
                        });
                        if let Some(tid) = tid {
                            mpv.set_audio_track(tid);
                        }
                        p.needs_audio_apply = false;
                    }
                    let embedded_first = self
                        .settings_page
                        .harbor
                        .subtitle_source_priority
                        .eq_ignore_ascii_case("embedded_first");
                    if embedded_first
                        && p.needs_sub_apply
                        && !snap.idle
                        && !snap.audio_tracks.is_empty()
                        && p.downloading_sub_lang.is_none()
                        && let Some(want_code) = p.preferred_sub_lang.as_deref()
                        && !p.active_ext_sub_path.as_ref().is_some_and(|(_, c, path)| c == want_code && path.exists())
                    {
                        if let Some(emb) = find_best_embedded_sub(&snap.sub_tracks, want_code) {
                            p.native_sub_active = false;
                            p.needs_sub_apply = false;
                            mpv.set_sub_track(Some(emb.best_track_id));
                            mpv.set_sub_delay(p.sub_delay_secs);
                        } else if let Some(ext) = p
                            .external_subs
                            .iter()
                            .filter(|s| s.lang_code == want_code)
                            .max_by_key(|s| (s.is_synced, s.score))
                        {
                            p.needs_sub_apply = false;
                            deferred_ext_sub = Some(ext.clone());
                        }
                    }
                    p.snapshot = snap;
                    if p.snapshot.volume.is_finite() {
                        self.session_volume = Some(p.snapshot.volume.clamp(0.0, 200.0));
                    }
                }
                if p.last_history_save.elapsed() >= Duration::from_secs(5)
                    && p.snapshot.time_pos > 1.0
                    && p.snapshot.duration > 10.0
                {
                    p.last_history_save = Instant::now();
                    self.store.record_watch(
                        p.item.clone(),
                        p.episode.as_ref().map(|e| e.season_number),
                        p.episode.as_ref().map(|e| e.episode_number),
                        p.snapshot.time_pos,
                        p.snapshot.duration,
                    );
                }
            }

            // Guard against mpv sitting idle at 0:00 (both Screen::Player and Mini-Player) after an
            // initial probe timeout or seek stall even when local buffer / debrid has already loaded.
            let buf_loaded = p.ladder.is_debrid_direct
                || p.stream_info
                    .as_ref()
                    .is_some_and(|s| s.downloaded_bytes >= 256 * 1024);
            if !p.is_offline
                && !p.active_source.is_http_cdn
                && p.first_frame_at.is_none()
                && p.mpv_loaded_url.is_some()
                && p.snapshot.idle
                && !p.snapshot.paused
                && p.stream_error.is_none()
                && buf_loaded
            {
                let idle_since = *p.mpv_idle_detected_at.get_or_insert_with(Instant::now);
                if idle_since.elapsed() >= Duration::from_millis(1200) && p.mpv_idle_retry_count < 3
                {
                    p.mpv_idle_retry_count = p.mpv_idle_retry_count.saturating_add(1);
                    p.mpv_idle_detected_at = None;
                    if p.pending_seek_secs.is_some() && p.resume_verify_secs.is_none() {
                        p.resume_verify_secs = p.pending_seek_secs.take();
                    }
                    let retry_pos = p
                        .resume_verify_secs
                        .or(p.pending_seek_secs)
                        .filter(|s| *s > 5.0);
                    let downloaded_bytes = p
                        .stream_info
                        .as_ref()
                        .map(|s| s.downloaded_bytes)
                        .unwrap_or(0);
                    info!(
                        retry = p.mpv_idle_retry_count,
                        in_player_screen,
                        downloaded_bytes,
                        retry_pos = ?retry_pos,
                        "Recovering idle mpv with loaded buffer -> reloading stream"
                    );
                    p.last_stream_started_at = Instant::now();
                    p.resume_verify_not_before =
                        p.resume_verify_secs.map(|_| Instant::now() + Duration::from_millis(500));
                    if let Some(url) = p.mpv_loaded_url.clone()
                        && let Some(mpv) = &self.mpv
                    {
                        mpv.load_file_at(&url, retry_pos);
                    }
                }
            } else if !p.snapshot.idle {
                p.mpv_idle_detected_at = None;
            }

            // Fallback fast-resume seek ONLY if the container ignored `start=+<secs>` on load
            // and started playing near 0:00 instead of the target resume timestamp.
            let verify_ready = p
                .resume_verify_not_before
                .is_none_or(|not_before| Instant::now() >= not_before);
            if verify_ready
                && let Some(target_secs) = p.resume_verify_secs
                && !p.snapshot.idle
                && !p.snapshot.buffering
                && p.snapshot.duration > 5.0
            {
                p.resume_verify_secs = None;
                p.resume_verify_not_before = None;
                if target_secs > 2.0
                    && (p.snapshot.time_pos - target_secs).abs() > 5.0
                    && p.snapshot.time_pos < 10.0
                {
                    tracing::info!(
                        title = %p.item.title,
                        quality = %p.active_source.quality,
                        observed_secs = p.snapshot.time_pos,
                        target_secs,
                        "resume_verify_secs issuing corrective seek after stream started near 0:00"
                    );
                    if let Some(mpv) = &self.mpv {
                        mpv.seek_fast_resume(target_secs);
                    }
                    p.snapshot.time_pos = target_secs;
                    p.last_valid_time_pos = target_secs;
                    p.last_observed_time_pos = target_secs;
                }
            }

            // Record positive source health once after first video frame renders
            if p.first_frame_at.is_some() && !p.ttff_health_recorded {
                p.ttff_health_recorded = true;
                record_source_health_sample(
                    &self.store,
                    &p.active_source,
                    true,
                    p.ttff_ms.map(|v| v as f64),
                );
            }

            // Merge mpv chapter markers whenever chapters populate/change
            if !p.snapshot.chapters.is_empty()
                && p.snapshot.chapters.len() != p.merged_chapters_count
            {
                p.merged_chapters_count = p.snapshot.chapters.len();
                let chap_pairs: Vec<(String, f64)> = p
                    .snapshot
                    .chapters
                    .iter()
                    .map(|c| (c.title.clone(), c.time_secs))
                    .collect();
                let chap_segs = detect_segments_from_chapters(&chap_pairs, p.snapshot.duration);
                p.intro_segments = merge_layered_segments(
                    p.theintrodb_segments.clone(),
                    chap_segs,
                    p.fingerprint_intro_window,
                );
            }

            // Predictive next-episode pre-warm at >= 80% progress
            if !p.is_offline
                && let Some(next_ep) = p.next_episode.clone()
                && !p.next_ep_prewarm_started
                && p.snapshot.duration > 30.0
                && (p.snapshot.time_pos / p.snapshot.duration) >= 0.80
                && !self.store.tiny_storage_mode()
                && self.bandwidth_mbps.is_some_and(|b| b >= 15.0)
            {
                p.next_ep_prewarm_started = true;
                let detail_imdb = self
                    .detail
                    .as_ref()
                    .filter(|d| d.stub.id == p.item.id && d.stub.media_type == p.item.media_type)
                    .and_then(|d| d.detail.as_ref())
                    .and_then(|d| d.imdb_id.clone());
                need_next_ep_prewarm = Some((p.item.clone(), next_ep, detail_imdb));
            }

            // Auto-skip intros, recaps, and credits when enabled in HarborSettings
            let harbor_auto_intro = self.settings_page.harbor.auto_skip_intros;
            let harbor_auto_recap = self.settings_page.harbor.auto_skip_recaps;
            let harbor_auto_credits = self.settings_page.harbor.auto_skip_credits;
            let harbor_countdown_secs = self.settings_page.harbor.next_ep_countdown_secs as f32;
            let harbor_delete_after_watch = self.settings_page.harbor.delete_after_watch;
            let harbor_download_delete_after_watch =
                self.settings_page.harbor.download_delete_after_watch;

            if p.snapshot.duration > 30.0 && !p.snapshot.idle && !p.snapshot.paused {
                let pos_ms = (p.snapshot.time_pos.max(0.0) * 1000.0).round() as u64;
                let dur_ms = Some((p.snapshot.duration * 1000.0).round() as u64);
                let auto_target = p.intro_segments.iter().find_map(|s| {
                    if !s.is_active_at(pos_ms, dur_ms) {
                        return None;
                    }
                    let (enabled, kind_id, label) = match s.kind {
                        SegmentKind::Intro => (harbor_auto_intro, 1u8, "Auto-skipped Intro"),
                        SegmentKind::Recap => (harbor_auto_recap, 2u8, "Auto-skipped Recap"),
                        SegmentKind::Credits => (harbor_auto_credits, 3u8, "Auto-skipped Credits"),
                        SegmentKind::Preview => (false, 4u8, ""),
                    };
                    if !enabled {
                        return None;
                    }
                    let key = (kind_id, s.start_ms);
                    if p.auto_skipped_segments.contains(&key) {
                        return None;
                    }
                    Some((key, s.kind, s.end_ms, label))
                });
                if let Some((key, kind, end_ms, label)) = auto_target {
                    p.auto_skipped_segments.insert(key);
                    if kind == SegmentKind::Credits && p.next_episode.is_some() {
                        should_advance_next = true;
                    } else if end_ms > 0 {
                        let target_secs = (end_ms as f64 / 1000.0)
                            .clamp(0.0, (p.snapshot.duration - 0.5).max(0.0));
                        if let Some(mpv) = &self.mpv {
                            mpv.seek_absolute(target_secs);
                        }
                        p.snapshot.time_pos = target_secs;
                        p.last_valid_time_pos = target_secs;
                        p.last_observed_time_pos = target_secs;
                        p.notice = Some((label.to_owned(), Instant::now()));
                    }
                }
            }

            // Mark finished playback for delete_after_watch at >= 92% or EOF
            if harbor_delete_after_watch
                && !p.watched_cache_cleaned
                && p.snapshot.duration > 60.0
                && ((p.snapshot.time_pos / p.snapshot.duration) >= 0.92
                    || (p.first_frame_at.is_some()
                        && p.snapshot.idle
                        && p.last_valid_time_pos >= p.snapshot.duration * 0.90))
            {
                p.watched_cache_cleaned = true;
            }
            // Mark offline download watched (>= 90%); deletion happens only after player closes.
            if harbor_download_delete_after_watch
                && p.offline_download_id.is_some()
                && !p.offline_watched_done
                && p.snapshot.duration > 60.0
                && ((p.snapshot.time_pos / p.snapshot.duration) >= 0.90
                    || (p.first_frame_at.is_some()
                        && p.snapshot.idle
                        && p.last_valid_time_pos >= p.snapshot.duration * 0.90))
            {
                p.offline_watched_done = true;
            }

            // Credits detection -> configurable Next Episode countdown & post-credits rating prompt
            if p.snapshot.duration > 60.0 && !p.snapshot.idle {
                let pos_ms = (p.snapshot.time_pos.max(0.0) * 1000.0).round() as u64;
                let dur_ms = Some((p.snapshot.duration * 1000.0).round() as u64);
                let has_credits_seg = p
                    .intro_segments
                    .iter()
                    .any(|s| s.kind == SegmentKind::Credits);
                let in_credits = p
                    .intro_segments
                    .iter()
                    .any(|s| s.kind == SegmentKind::Credits && s.is_active_at(pos_ms, dur_ms))
                    || (!has_credits_seg && (p.snapshot.duration - p.snapshot.time_pos) <= 15.0);

                if in_credits {
                    if !p.post_credits_rating_shown
                        && self
                            .store
                            .get_rating(&p.item.media_type, p.item.id)
                            .is_none()
                    {
                        p.post_credits_rating_shown = true;
                    }
                    if p.next_episode.is_some()
                        && self.store.settings.auto_play_next
                        && !p.next_ep_cancelled
                    {
                        if harbor_countdown_secs <= 0.0 {
                            should_advance_next = true;
                        } else {
                            let rem = p.next_ep_countdown.get_or_insert(harbor_countdown_secs);
                            if !p.snapshot.paused {
                                *rem -= dt;
                                if *rem <= 0.0 {
                                    p.next_ep_countdown = None;
                                    should_advance_next = true;
                                }
                            }
                        }
                    }
                } else {
                    p.next_ep_countdown = None;
                }
            }

            // Automatic Slow-Server / Poor-Peer / HTTP-CDN Failover
            let failover_eligible = !p.is_offline
                && !p.snapshot.paused
                && !p.available_sources.is_empty()
                && ((p.active_source.is_http_cdn && p.auto_failover_count < 5)
                    || (p.stream_error.is_none() && p.auto_failover_count < 3));
            if failover_eligible {
                let is_http_cdn = p.active_source.is_http_cdn;
                let is_http = is_http_cdn
                    || p.active_source.is_debrid_cached
                    || p.active_source.direct_url.is_some();
                let speed_mbps = p
                    .stream_info
                    .as_ref()
                    .map(|i| i.download_speed_mbps)
                    .unwrap_or(0.0);
                let peers_live = p.stream_info.as_ref().map(|i| i.peers_live).unwrap_or(0);
                let downloaded_bytes = p
                    .stream_info
                    .as_ref()
                    .map(|i| i.downloaded_bytes)
                    .unwrap_or(0);
                let cache_ahead_secs = (p.snapshot.cache_end - p.snapshot.time_pos).max(0.0);

                // Case B stall timer only advances on genuine 0-byte stalls with empty cache (< 1.5s)
                let frames_advancing = p.first_frame_at.is_some()
                    && !p.snapshot.idle
                    && !p.snapshot.paused
                    && !p.snapshot.buffering
                    && !p.was_frozen;
                let mpv_error_ended = self.mpv.as_ref().is_some_and(|m| m.has_error_ended());
                let unexpected_mid_eof = p.first_frame_at.is_some()
                    && !p.snapshot.paused
                    && p.snapshot.idle
                    && p.snapshot.duration > 10.0
                    && p.last_valid_time_pos < (p.snapshot.duration - 15.0).max(0.0);
                let fatal_mpv_error = mpv_error_ended
                    || (p.stream_error.is_some() && p.first_frame_at.is_some())
                    || unexpected_mid_eof;

                if p.first_frame_at.is_some()
                    && !frames_advancing
                    && p.snapshot.buffering
                    && !p.snapshot.paused
                    && cache_ahead_secs <= 1.5
                    && speed_mbps <= 0.0
                {
                    p.failover_stall_started_at.get_or_insert_with(Instant::now);
                } else {
                    p.failover_stall_started_at = None;
                }
                let mid_stall_secs = p
                    .failover_stall_started_at
                    .map(|t| t.elapsed().as_secs_f64())
                    .unwrap_or(0.0);

                let (case_a_triggered, case_b_triggered) =
                    evaluate_slow_failover(SlowFailoverInput {
                        is_http,
                        is_http_cdn,
                        startup_unready: p.first_frame_at.is_none() || p.snapshot.duration <= 1.0,
                        mpv_waiting: p.snapshot.buffering
                            || p.snapshot.idle
                            || p.first_frame_at.is_none(),
                        frames_advancing,
                        fatal_mpv_error,
                        since_stream_load_secs: p.last_stream_started_at.elapsed().as_secs_f64(),
                        mid_stall_secs,
                        speed_mbps,
                        peers_live,
                        downloaded_bytes,
                        cache_ahead_secs,
                        mpv_duration_secs: p.snapshot.duration,
                        mpv_idle: p.snapshot.idle,
                    });
                let http_error_triggered = is_http_cdn && p.stream_error.is_some();

                if case_a_triggered || case_b_triggered || http_error_triggered {
                    let slow_key = stream_source_key(&p.active_source);
                    p.tried_stream_keys.insert(slow_key.clone());
                    let next_candidate = if is_http_cdn {
                        select_next_http_failover_stream(
                            &p.available_sources,
                            &p.tried_stream_keys,
                            &p.active_source,
                            p.auto_failover_count,
                        )
                    } else {
                        select_next_failover_stream(
                            &p.available_sources,
                            &p.tried_stream_keys,
                            &p.active_source.quality,
                            p.auto_failover_count,
                        )
                    };
                    if let Some(next_stream) = next_candidate {
                        let resume_target = p
                            .pending_seek_secs
                            .or(p.resume_verify_secs)
                            .unwrap_or(0.0);
                        let resume_pos = p
                            .snapshot
                            .time_pos
                            .max(p.last_valid_time_pos)
                            .max(resume_target);
                        failover_trigger =
                            Some((next_stream.clone(), resume_pos, speed_mbps, slow_key));
                    }
                }
            } else {
                p.failover_stall_started_at = None;
            }
        }

        if let Some(ext) = deferred_ext_sub {
            self.select_external_subtitle(ext, ctx);
        }

        if let Some((next_stream, resume_pos, speed_mbps, slow_key)) = failover_trigger {
            self.execute_slow_source_failover(next_stream, resume_pos, speed_mbps, slow_key, ctx);
            return;
        }

        if let Some((item, next_ep, detail_imdb)) = need_next_ep_prewarm
            && let Some(engine) = self.engine.clone()
        {
            let pref_audio = self.store.effective_audio_lang(&item.media_type, item.id);
            let source_health = self.store.list_source_health_scores();
            let debrid_cfg = self.store.debrid_config();
            let harbor_settings = self.settings_page.harbor.clone();
            let bw = self.bandwidth_mbps;
            let orig_lang = self
                .store
                .store
                .get_cached_item_features(&item.media_type, item.id)
                .ok()
                .flatten()
                .and_then(|f| f.original_language);
            let tx = self.tx.clone();
            self.runtime.spawn(async move {
                let imdb = match detail_imdb {
                    Some(id) => Some(id),
                    None => engine
                        .get_media_detail(&item.media_type, item.id)
                        .await
                        .ok()
                        .and_then(|d| d.imdb_id),
                };
                let Some(imdb_id) = imdb else {
                    return;
                };
                let Ok(streams) = resolve_streams_for_app(
                    &engine,
                    &harbor_settings,
                    "tv",
                    &imdb_id,
                    Some(next_ep.season_number),
                    Some(next_ep.episode_number),
                    pref_audio.as_deref(),
                    &source_health,
                    debrid_cfg.as_ref(),
                    Some((item.title.as_str(), item.year.as_deref(), Some(item.id))),
                )
                .await
                else {
                    return;
                };
                let Some(src) = pick_auto_starter_source_for_lang(
                    &streams,
                    bw,
                    orig_lang.as_deref(),
                ) else {
                    return;
                };
                let mut hash_out = String::new();
                if !src.is_debrid_cached
                    && src.direct_url.is_none()
                    && let Ok(info) = engine
                        .start_stream(&src.info_hash, src.file_idx, &src.trackers)
                        .await
                {
                    engine
                        .warm_stream_range(
                            &info.info_hash,
                            Some(info.file_idx),
                            4 * 1024 * 1024,
                            1024 * 1024,
                            0,
                            2 * 1024 * 1024,
                        )
                        .await;
                    hash_out = info.info_hash;
                }
                let _ = tx.send(EngineEvent::NextEpPrewarmed {
                    tmdb_id: item.id,
                    season: next_ep.season_number,
                    episode: next_ep.episode_number,
                    info_hash: hash_out,
                    streams,
                });
            });
        }

        if should_advance_next {
            self.advance_next_episode(ctx);
        }
    }

    fn poll_qa_screenshot(&mut self, ctx: &egui::Context) {
        let Some(qa_dir) = self.qa_dir.clone() else {
            return;
        };
        let images: Vec<Arc<egui::ColorImage>> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(Arc::clone(image)),
                    _ => None,
                })
                .collect()
        });
        if !images.is_empty() {
            let scenario_raw = std::env::var("VELVET_QA_SCENARIO").unwrap_or_default();
            let clean_name: String = scenario_raw
                .trim()
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                        c
                    } else {
                        '-'
                    }
                })
                .collect();
            let stem = if clean_name.is_empty() {
                "qa_frame"
            } else {
                clean_name.as_str()
            };
            let _ = std::fs::create_dir_all(&qa_dir);
            for img in images {
                let [w, h] = img.size;
                if w == 0 || h == 0 {
                    continue;
                }
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, rgba) {
                    let path = qa_dir.join(format!("{stem}.png"));
                    if let Err(e) = buf.save_with_format(&path, image::ImageFormat::Png) {
                        warn!(error = %e, path = %path.display(), "Failed saving QA screenshot");
                    }
                }
            }
        }

        let trigger_f12 = ctx.input(|i| i.key_pressed(egui::Key::F12));
        let trigger_file = self
            .qa_capture_file
            .as_ref()
            .is_some_and(|p| p.exists());
        if trigger_file
            && let Some(p) = self.qa_capture_file.as_ref()
        {
            let _ = std::fs::remove_file(p);
        }
        if trigger_f12 || trigger_file {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            ctx.request_repaint();
        }

        let cmd_path = qa_dir.join(".qa_cmd");
        if let Ok(raw) = std::fs::read_to_string(&cmd_path) {
            let _ = std::fs::remove_file(&cmd_path);
            for line in raw.lines().map(str::trim).filter(|l| !l.is_empty()) {
                self.run_qa_command(line, ctx);
            }
            ctx.request_repaint();
        }
        ctx.request_repaint_after(Duration::from_millis(120));

        if std::env::var_os("VELVET_QA_SIMULATE_4K_STALL").is_some()
            && let Some(p) = self.player.as_mut()
            && (p
                .first_frame_at
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(2))
                || p.opened_at.elapsed() >= Duration::from_secs(4))
            && p.active_source.quality == "4K"
            && !p.ladder.blocked_tiers.contains(&QualityTier::Uhd4k)
        {
            p.ladder.is_auto = true;
            p.ladder.manual_override = false;
            p.ladder.current_tier = QualityTier::Uhd4k;
            let resume_at = p.snapshot.time_pos.max(5.0);
            self.fallback_ladder_tier(resume_at, ctx);
            if let Some(p2) = self.player.as_mut() {
                p2.drawer = PlayerDrawer::Stats;
            }
        }

        if std::env::var_os("VELVET_QA_DEMO_CHAPTERS").is_some()
            && let Some(p) = self.player.as_mut()
            && p.first_frame_at.is_some()
            && p.intro_segments.is_empty()
        {
            let dur_ms = (p.snapshot.duration.max(120.0) * 1000.0) as u64;
            p.intro_segments = vec![
                velvet_core::intro::MediaSegment {
                    kind: velvet_core::intro::SegmentKind::Intro,
                    start_ms: 0,
                    end_ms: 90_000,
                    source: velvet_core::intro::SegmentSource::Chapters,
                },
                velvet_core::intro::MediaSegment {
                    kind: velvet_core::intro::SegmentKind::Credits,
                    start_ms: dur_ms.saturating_sub(35_000),
                    end_ms: dur_ms,
                    source: velvet_core::intro::SegmentSource::Chapters,
                },
            ];
            if p.next_episode.is_none() {
                p.next_episode = Some(EpisodeItem {
                    name: "Next Episode".to_owned(),
                    overview: String::new(),
                    episode_number: p.episode.as_ref().map_or(2, |e| e.episode_number + 1),
                    season_number: p.episode.as_ref().map_or(1, |e| e.season_number),
                    still_url: None,
                    air_date: None,
                    runtime: Some(45),
                    rating: 8.5,
                });
            }
            if std::env::var_os("VELVET_QA_SHOW_NEXT_RING").is_some() {
                p.next_ep_countdown = Some(3.8);
                p.next_ep_cancelled = false;
                p.post_credits_rating_shown = true;
            }
        }
    }

    fn run_qa_command(&mut self, cmd: &str, ctx: &egui::Context) {
        let (op, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        match op.trim() {
            "hud" => self.perf_hud.toggle(),
            "open_settings" => self.open_settings(),
            "settings_updates" => {
                self.open_settings();
                self.settings_page.section = ui::settings::SettingsSection::UpdatesBackup;
                self.settings_page.active_sub_item = Some("updates");
                self.settings_page
                    .collapsed_categories
                    .remove(&ui::settings::SettingsSection::UpdatesBackup);
            }
            "settings_http_backends" => {
                self.open_settings();
                self.settings_page.section = ui::settings::SettingsSection::SourcesLibrary;
                self.settings_page.active_sub_item = Some("http_backends");
                self.settings_page
                    .collapsed_categories
                    .remove(&ui::settings::SettingsSection::SourcesLibrary);
            }
            "close_settings" => self.close_settings(),
            "select_sub_lang" => {
                if let Some(p) = self.player.as_mut() {
                    let lang = arg.trim().to_owned();
                    if !lang.is_empty() {
                        p.preferred_sub_lang = Some(lang);
                        p.tracks_advanced_open = true;
                        p.needs_sub_apply = true;
                    }
                }
            }
            "set_seek_step" => {
                if let Ok(n) = arg.trim().parse::<u32>() {
                    self.store.settings.seek_step_secs =
                        velvet_core::store::sanitize_seek_step_secs(n);
                    self.store.save_settings();
                }
            }
            "play_first_movie" => {
                if let Some(item) = self
                    .home_feed
                    .as_ref()
                    .and_then(|f| {
                        f.trending_movies
                            .first()
                            .or_else(|| f.now_playing.first())
                            .or_else(|| f.trending_all.first())
                            .cloned()
                    })
                {
                    self.store.record_watch(item.clone(), None, None, 0.0, 0.0);
                    self.open_detail(item, true, ctx);
                }
            }
            "open_first_tv" => {
                if let Some(item) = self
                    .home_feed
                    .as_ref()
                    .and_then(|f| {
                        f.trending_tv
                            .first()
                            .or_else(|| f.popular_tv.first())
                            .cloned()
                    })
                {
                    self.open_detail(item, false, ctx);
                }
            }
            "play_detail" => {
                if let Some((item, ep, streams)) = self.detail.as_ref().and_then(|d| {
                    if d.streams.is_empty() {
                        return None;
                    }
                    let ep = if d.stub.media_type == "tv" {
                        d.selected_episode.clone().or_else(|| d.episodes.first().cloned())
                    } else {
                        None
                    };
                    Some((d.stub.clone(), ep, d.streams.clone()))
                }) {
                    let pref_q = self.store.settings.preferred_quality;
                    if pref_q == PreferredQuality::Auto {
                        self.start_auto_playback(item, ep, streams, None, ctx);
                    } else if let Some(best) = best_source_for_quality(&streams, pref_q) {
                        self.start_playback(item, ep, best, pref_q, streams, None, ctx);
                    }
                }
            }
            "play_4k_source" => {
                let target = self.player.as_ref().and_then(|p| {
                    p.available_sources
                        .iter()
                        .find(|s| s.quality == "4K")
                        .cloned()
                });
                if let Some(src) = target {
                    let pos = self.player.as_ref().map_or(0.0, |p| p.snapshot.time_pos);
                    self.hot_swap_source(src, pos, ctx);
                }
            }
            "toggle_source_mode" => {
                if let Some((is_cdn, pos)) = self
                    .player
                    .as_ref()
                    .map(|p| (p.active_source.is_http_cdn, p.snapshot.time_pos))
                {
                    let resume_at = (pos > 2.0).then_some(pos);
                    self.switch_source_mode(!is_cdn, resume_at, ctx);
                }
            }
            "hot_swap_dub" => {
                let target = self.player.as_ref().and_then(|p| {
                    p.available_sources
                        .iter()
                        .find(|s| {
                            s.info_hash != p.active_source.info_hash
                                && (s.is_multi_audio || !s.dub_langs.is_empty())
                        })
                        .or_else(|| {
                            p.available_sources
                                .iter()
                                .find(|s| s.info_hash != p.active_source.info_hash)
                        })
                        .cloned()
                });
                if let Some(src) = target {
                    let pos = self.player.as_ref().map_or(0.0, |p| p.snapshot.time_pos);
                    self.hot_swap_source(src, pos, ctx);
                }
            }
            "osd_wake" => {
                if let Some(p) = self.player.as_mut() {
                    p.last_mouse_move = Instant::now();
                    p.osd_alpha = 1.0;
                }
            }
            "osd_hide" => {
                if let Some(p) = self.player.as_mut() {
                    p.osd_alpha = 0.0;
                    p.last_mouse_move = Instant::now() - Duration::from_secs(10);
                    p.notice = None;
                    p.center_flash = None;
                    p.drawer = PlayerDrawer::None;
                    p.show_shortcuts = false;
                }
            }
            "drawer" => {
                if let Some(p) = self.player.as_mut() {
                    p.last_mouse_move = Instant::now();
                    p.osd_alpha = 1.0;
                    let target = match arg.trim() {
                        "Stats" => PlayerDrawer::Stats,
                        "Tracks" => PlayerDrawer::Tracks,
                        "Quality" => PlayerDrawer::Quality,
                        "Speed" => PlayerDrawer::Speed,
                        _ => PlayerDrawer::None,
                    };
                    p.drawer = target;
                    if target != PlayerDrawer::None {
                        p.last_drawer = target;
                    }
                    let v = if target != PlayerDrawer::None { 1.0 } else { 0.0 };
                    p.drawer_spring.value = v;
                    p.drawer_spring.target = v;
                    p.drawer_spring.velocity = 0.0;
                }
            }
            "tracks_advanced" => {
                if let Some(p) = self.player.as_mut() {
                    p.tracks_advanced_open = !matches!(arg.trim(), "off" | "0" | "false");
                }
            }
            "sub_variants" => {
                if let Some(p) = self.player.as_mut() {
                    p.sub_variants_open = !matches!(arg.trim(), "off" | "0" | "false");
                }
            }
            "seek" => {
                if let Ok(target) = arg.trim().parse::<f64>() {
                    let t = target.max(0.0);
                    if let Some(mpv) = &self.mpv {
                        mpv.seek_absolute(t);
                    }
                    if let Some(p) = self.player.as_mut() {
                        p.snapshot.time_pos = t;
                        p.snapshot.buffering = false;
                        p.last_mouse_move = Instant::now() - Duration::from_secs(10);
                    }
                }
            }
            "inject_demo_chapters" => {
                if let Some(p) = self.player.as_mut() {
                    let pos_ms = (p.snapshot.time_pos.max(0.0) * 1000.0) as u64;
                    let start_ms = pos_ms.saturating_sub(5_000);
                    let dur_ms = ((p.snapshot.time_pos + 120.0)
                        .max(p.snapshot.duration.max(120.0))
                        * 1000.0) as u64;
                    p.intro_segments = vec![
                        velvet_core::intro::MediaSegment {
                            kind: velvet_core::intro::SegmentKind::Intro,
                            start_ms,
                            end_ms: start_ms + 90_000,
                            source: velvet_core::intro::SegmentSource::Chapters,
                        },
                        velvet_core::intro::MediaSegment {
                            kind: velvet_core::intro::SegmentKind::Credits,
                            start_ms: pos_ms.saturating_sub(2_000),
                            end_ms: dur_ms,
                            source: velvet_core::intro::SegmentSource::Chapters,
                        },
                    ];
                    if p.next_episode.is_none() {
                        p.next_episode = Some(EpisodeItem {
                            name: "Next Episode".to_owned(),
                            overview: String::new(),
                            episode_number: p.episode.as_ref().map_or(2, |e| e.episode_number + 1),
                            season_number: p.episode.as_ref().map_or(1, |e| e.season_number),
                            still_url: None,
                            air_date: None,
                            runtime: Some(45),
                            rating: 8.5,
                        });
                    }
                    p.next_ep_countdown = Some(3.8);
                    p.next_ep_cancelled = false;
                    p.post_credits_rating_shown = true;
                    p.last_mouse_move = Instant::now();
                }
            }
            "clear_next_ep" => {
                if let Some(p) = self.player.as_mut() {
                    p.next_ep_countdown = None;
                    p.next_ep_cancelled = true;
                    p.post_credits_rating_shown = false;
                }
            }
            "mini_snap" => {
                let corner = match arg.trim() {
                    "TopLeft" => ui::mini_player::MiniCorner::TopLeft,
                    "TopRight" => ui::mini_player::MiniCorner::TopRight,
                    "BottomLeft" => ui::mini_player::MiniCorner::BottomLeft,
                    _ => ui::mini_player::MiniCorner::BottomRight,
                };
                self.mini_player
                    .snap_to_corner(corner, ctx.screen_rect(), false);
            }
            "shortcut" => {
                let step = f64::from(self.store.seek_step_secs());
                let act = match arg.trim() {
                    "SeekRight" => Some(PlayerShortcutAction::SeekRelative(step)),
                    "SeekLeft" => Some(PlayerShortcutAction::SeekRelative(-step)),
                    "ShiftRight" => Some(PlayerShortcutAction::SeekRelative(30.0)),
                    "ShiftLeft" => Some(PlayerShortcutAction::SeekRelative(-30.0)),
                    "ToggleSubs" => Some(PlayerShortcutAction::ToggleSubtitles),
                    "CycleAudio" => Some(PlayerShortcutAction::CycleAudio),
                    "SkipIntro" => Some(PlayerShortcutAction::SkipIntro),
                    "NextEp" => Some(PlayerShortcutAction::NextEpisode),
                    "SpeedUp" => Some(PlayerShortcutAction::SpeedStep(0.25)),
                    "SpeedReset" => Some(PlayerShortcutAction::SpeedReset),
                    "TogglePause" => Some(PlayerShortcutAction::TogglePause),
                    "FrameBack" => Some(PlayerShortcutAction::FrameBack),
                    "FrameForward" => Some(PlayerShortcutAction::FrameForward),
                    "ToggleMini" => Some(PlayerShortcutAction::ToggleMiniPlayer),
                    "ToggleStats" => Some(PlayerShortcutAction::ToggleStreamStats),
                    "ToggleShortcuts" => Some(PlayerShortcutAction::ToggleShortcutsOverlay),
                    _ => None,
                };
                if let Some(a) = act {
                    let wake = self.apply_player_shortcut(a, ctx);
                    if wake && let Some(p) = self.player.as_mut() {
                        p.last_mouse_move = Instant::now();
                        p.osd_alpha = 1.0;
                    }
                }
            }
            "capture" => {
                if !arg.trim().is_empty() {
                    unsafe {
                        std::env::set_var("VELVET_QA_SCENARIO", arg.trim());
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            "open_profile_picker" => {
                self.screen = Screen::ProfilePicker;
                self.profile_ui.manage_mode = arg.trim() == "manage";
                self.profile_ui.picker_entered_at = Instant::now();
            }
            "open_create_profile" => {
                self.screen = Screen::ProfilePicker;
                self.profile_ui.open_create_modal();
            }
            "open_avatar_studio" => {
                self.screen = Screen::ProfilePicker;
                self.profile_ui.open_create_modal();
                self.profile_ui.open_avatar_studio();
            }
            "settings_sub" => {
                self.open_settings();
                let mut parts = arg.trim().splitn(2, ':');
                let sec_name = parts.next().unwrap_or("");
                let sub_name = parts.next().unwrap_or("");
                let sec = match sec_name {
                    "account" => ui::settings::SettingsSection::AccountSetup,
                    "languages" => ui::settings::SettingsSection::Languages,
                    "sources" => ui::settings::SettingsSection::SourcesLibrary,
                    "appearance" => ui::settings::SettingsSection::Appearance,
                    "controls" => ui::settings::SettingsSection::ControlsDevices,
                    "system" => ui::settings::SettingsSection::System,
                    "updates" => ui::settings::SettingsSection::UpdatesBackup,
                    _ => ui::settings::SettingsSection::Playback,
                };
                self.settings_page.section = sec;
                self.settings_page.collapsed_categories.remove(&sec);
                self.settings_page.active_sub_item = match (sec, sub_name) {
                    (_, "") => Some(sec.default_sub_item()),
                    _ => sec
                        .sub_items_pub()
                        .iter()
                        .find(|(k, _)| *k == sub_name)
                        .map(|(k, _)| *k)
                        .or_else(|| Some(sec.default_sub_item())),
                };
            }
            _ => {}
        }
    }

    fn apply_player_shortcut(&mut self, act: PlayerShortcutAction, ctx: &egui::Context) -> bool {
        let mut wake_osd = false;
        match act {
            PlayerShortcutAction::TogglePause => {
                if let Some(mpv) = &self.mpv {
                    mpv.toggle_pause();
                }
                if let Some(p) = self.player.as_mut() {
                    let next_paused = !p.snapshot.paused;
                    p.snapshot.paused = next_paused;
                    p.notice = Some((
                        if next_paused {
                            "Paused".to_owned()
                        } else {
                            "Playing".to_owned()
                        },
                        Instant::now(),
                    ));
                }
                wake_osd = true;
            }
            PlayerShortcutAction::SeekRelative(delta) => {
                if let Some(mpv) = &self.mpv {
                    mpv.seek_relative(delta);
                }
                if let Some(p) = self.player.as_mut() {
                    let next_pos = if p.snapshot.duration > 0.0 {
                        (p.snapshot.time_pos + delta).clamp(0.0, p.snapshot.duration)
                    } else {
                        (p.snapshot.time_pos + delta).max(0.0)
                    };
                    p.snapshot.time_pos = next_pos;
                    p.notice = Some((format!("{delta:+.0}s"), Instant::now()));
                }
                wake_osd = true;
            }
            PlayerShortcutAction::SeekPercent(frac) => {
                if let Some(p) = self.player.as_mut()
                    && p.snapshot.duration > 1.0
                {
                    let target = (frac * p.snapshot.duration).clamp(0.0, p.snapshot.duration);
                    if let Some(mpv) = &self.mpv {
                        mpv.seek_absolute(target);
                    }
                    p.snapshot.time_pos = target;
                    p.notice = Some((
                        format!("{:.0}% · {}", frac * 100.0, format_time(target)),
                        Instant::now(),
                    ));
                }
                wake_osd = true;
            }
            PlayerShortcutAction::ToggleMute => {
                if let Some(mpv) = &self.mpv {
                    mpv.toggle_mute();
                }
                if let Some(p) = self.player.as_mut() {
                    p.snapshot.muted = !p.snapshot.muted;
                }
                wake_osd = true;
            }
            PlayerShortcutAction::VolumeDelta(delta) => {
                if let Some(p) = self.player.as_mut() {
                    let next_vol = ((p.snapshot.volume + delta) / 5.0).round() * 5.0;
                    let clamped = next_vol.clamp(0.0, 200.0);
                    p.snapshot.volume = clamped;
                    self.session_volume = Some(clamped);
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
            PlayerShortcutAction::ToggleFullscreen => {
                if let Some(p) = self.player.as_mut() {
                    p.is_fullscreen = !p.is_fullscreen;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(p.is_fullscreen));
                }
                wake_osd = true;
            }
            PlayerShortcutAction::SubDelayDelta(delta) => {
                if let Some(p) = self.player.as_mut()
                    && p.preferred_sub_lang.is_some()
                {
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
            PlayerShortcutAction::ToggleSubtitles => {
                self.toggle_subtitles();
                wake_osd = true;
            }
            PlayerShortcutAction::CycleAudio => {
                self.cycle_audio_track();
                wake_osd = true;
            }
            PlayerShortcutAction::SkipIntro => {
                self.skip_active_intro_or_fallback();
                wake_osd = true;
            }
            PlayerShortcutAction::NextEpisode => {
                self.advance_next_episode(ctx);
                return false;
            }
            PlayerShortcutAction::SpeedStep(delta) => {
                if let Some(p) = self.player.as_mut() {
                    let next = step_playback_speed(p.snapshot.speed, delta);
                    if let Some(mpv) = &self.mpv {
                        mpv.set_speed(next);
                    }
                    p.snapshot.speed = next;
                    p.notice = Some((format!("Speed: {next:.2}x"), Instant::now()));
                }
            }
            PlayerShortcutAction::SpeedReset => {
                if let Some(p) = self.player.as_mut() {
                    if let Some(mpv) = &self.mpv {
                        mpv.set_speed(1.0);
                    }
                    p.snapshot.speed = 1.0;
                    p.notice = Some(("Speed: 1.0x".to_owned(), Instant::now()));
                }
            }
            PlayerShortcutAction::FrameBack => {
                if let Some(p) = self.player.as_mut()
                    && p.snapshot.paused
                {
                    if let Some(mpv) = &self.mpv {
                        mpv.frame_back_step();
                    }
                    p.notice = Some(("Frame -1".to_owned(), Instant::now()));
                }
            }
            PlayerShortcutAction::FrameForward => {
                if let Some(p) = self.player.as_mut()
                    && p.snapshot.paused
                {
                    if let Some(mpv) = &self.mpv {
                        mpv.frame_step();
                    }
                    p.notice = Some(("Frame +1".to_owned(), Instant::now()));
                }
            }
            PlayerShortcutAction::ToggleMiniPlayer => {
                if self.mini_player.active {
                    self.expand_mini_player(ctx);
                } else {
                    self.enter_mini_player(ctx);
                }
                return false;
            }
            PlayerShortcutAction::ToggleStreamStats => {
                if let Some(p) = self.player.as_mut() {
                    let open = p.drawer != PlayerDrawer::Stats;
                    p.drawer = if open {
                        PlayerDrawer::Stats
                    } else {
                        PlayerDrawer::None
                    };
                    if open {
                        p.last_drawer = PlayerDrawer::Stats;
                    }
                    let v = if open { 1.0 } else { 0.0 };
                    p.drawer_spring.value = v;
                    p.drawer_spring.target = v;
                    p.drawer_spring.velocity = 0.0;
                }
            }
            PlayerShortcutAction::ToggleShortcutsOverlay => {
                if let Some(p) = self.player.as_mut() {
                    p.show_shortcuts = !p.show_shortcuts;
                }
            }
        }
        wake_osd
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
            match self.screen {
                Screen::ProfilePicker | Screen::Onboarding => {}
                Screen::Settings => {
                    if !self.settings_page.search_query.is_empty() {
                        self.settings_page.search_query.clear();
                    } else {
                        self.close_settings();
                    }
                }
                Screen::Player => {
                    if let Some(p) = self.player.as_mut() {
                        if p.show_shortcuts {
                            p.show_shortcuts = false;
                        } else if p.drawer != PlayerDrawer::None {
                            p.drawer = PlayerDrawer::None;
                            p.drawer_spring = Spring::new(0.0, 520.0, 45.6);
                        } else {
                            self.close_player(ctx);
                        }
                    }
                }
                Screen::Detail => {
                    self.navigate_back_from_detail(ctx);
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

        if text_focused || matches!(self.screen, Screen::Settings) {
            return;
        }

        if !matches!(self.screen, Screen::Player)
            && self.mini_player.active
            && self.player.is_some()
            && ctx.input(|i| {
                !i.modifiers.ctrl
                    && !i.modifiers.alt
                    && !i.modifiers.command
                    && !i.modifiers.shift
                    && i.key_pressed(egui::Key::P)
            })
        {
            self.expand_mini_player(ctx);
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
                let seek_step = self.store.seek_step_secs();
                let overrides = &self.settings_page.harbor.shortcut_overrides;
                let actions = ctx
                    .input(|i| collect_player_shortcuts_with_overrides(i, seek_step, overrides));
                let mut wake_osd = false;
                for act in actions {
                    let early_exit = matches!(
                        act,
                        PlayerShortcutAction::NextEpisode
                            | PlayerShortcutAction::ToggleMiniPlayer
                    );
                    if self.apply_player_shortcut(act, ctx) {
                        wake_osd = true;
                    }
                    if early_exit {
                        return;
                    }
                }
                if wake_osd
                    && let Some(p) = self.player.as_mut()
                {
                    p.last_mouse_move = Instant::now();
                }
            }
            Screen::Detail | Screen::Browse | Screen::Settings => {}
        }
    }
}

#[cfg(target_os = "android")]
pub struct AndroidTouchFling {
    touch_id: Option<egui::TouchId>,
    start_pos: egui::Pos2,
    last_pos: egui::Pos2,
    samples: Vec<(Instant, egui::Pos2)>,
    dragging: bool,
    fling_vel: egui::Vec2,
    last_frame: Instant,
    fling_pointer_active: bool,
    deferred_events: Vec<egui::Event>,
}

#[cfg(target_os = "android")]
impl AndroidTouchFling {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            touch_id: None,
            start_pos: egui::Pos2::ZERO,
            last_pos: egui::Pos2::ZERO,
            samples: Vec::with_capacity(16),
            dragging: false,
            fling_vel: egui::Vec2::ZERO,
            last_frame: now,
            fling_pointer_active: false,
            deferred_events: Vec::new(),
        }
    }

    pub fn process_raw_input(
        &mut self,
        ctx: &egui::Context,
        raw_input: &mut egui::RawInput,
        allow_fling: bool,
    ) {
        let now = Instant::now();
        if !allow_fling {
            self.touch_id = None;
            self.dragging = false;
            self.samples.clear();
            self.fling_vel = egui::Vec2::ZERO;
            self.fling_pointer_active = false;
            self.deferred_events.clear();
            self.last_frame = now;
            return;
        }

        // Flush any events deferred 1 frame so egui's `old_pos` is guaranteed None.
        if !self.deferred_events.is_empty() {
            let mut merged = std::mem::take(&mut self.deferred_events);
            merged.append(&mut raw_input.events);
            raw_input.events = merged;
        }

        // If a new touch starts while a fling left a synthetic PointerMoved(last_pos)
        // active in egui, emitting PointerGone in the SAME frame still lets egui-0.31
        // compute `delta = new_pos - old_pos` (snapback!). Flush PointerGone alone for
        // one frame and replay the touch events on the very next frame with old_pos=None.
        let interrupting_fling = self.fling_pointer_active
            && raw_input.events.iter().any(|ev| {
                matches!(
                    ev,
                    egui::Event::Touch {
                        phase: egui::TouchPhase::Start,
                        ..
                    }
                )
            });
        if interrupting_fling {
            self.deferred_events = std::mem::take(&mut raw_input.events);
            raw_input.events.push(egui::Event::PointerGone);
            self.fling_vel = egui::Vec2::ZERO;
            self.fling_pointer_active = false;
            self.last_frame = now;
            ctx.request_repaint();
            return;
        }

        let mut saw_pointer_pos = false;
        let mut saw_touch_start = false;
        let mut frame_move_pos: Option<egui::Pos2> = None;
        for ev in &raw_input.events {
            match *ev {
                egui::Event::PointerMoved(_) => {
                    saw_pointer_pos = true;
                }
                egui::Event::Touch {
                    id, phase, pos, ..
                } => match phase {
                    egui::TouchPhase::Start => {
                        // Immediate stop on finger down (native Android feel).
                        self.fling_vel = egui::Vec2::ZERO;
                        self.touch_id = Some(id);
                        self.start_pos = pos;
                        self.last_pos = pos;
                        self.samples.clear();
                        self.samples.push((now, pos));
                        self.dragging = false;
                        frame_move_pos = None;
                        saw_touch_start = true;
                    }
                    egui::TouchPhase::Move if self.touch_id == Some(id) => {
                        if (pos - self.start_pos).length() > 14.0 {
                            self.dragging = true;
                        }
                        frame_move_pos = Some(pos);
                    }
                    egui::TouchPhase::End if self.touch_id == Some(id) => {
                        if let Some(mpos) = frame_move_pos.take() {
                            self.push_sample(now, mpos);
                        }
                        if self.dragging {
                            self.launch_fling(now);
                        }
                        self.touch_id = None;
                        self.dragging = false;
                        self.samples.clear();
                    }
                    egui::TouchPhase::Cancel if self.touch_id == Some(id) => {
                        self.touch_id = None;
                        self.dragging = false;
                        self.samples.clear();
                        self.fling_vel = egui::Vec2::ZERO;
                        frame_move_pos = None;
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        // Reset egui's previous pointer position on a fresh touch-down so
        // (new_tap_pos - old_lift_pos) never produces a fake jump delta that
        // snaps the ScrollArea back when tapping after a fling.
        if saw_touch_start {
            raw_input.events.insert(0, egui::Event::PointerGone);
            // Only synthesize PointerMoved at the start of the frame so we
            // never overwrite a subsequent TouchPhase::Move in the same frame.
            if !saw_pointer_pos {
                raw_input
                    .events
                    .insert(1, egui::Event::PointerMoved(self.start_pos));
            }
        }

        // Coalesce multiple Move events inside the same frame into one sample
        // so dt never collapses to 0 and spikes velocity.
        if let Some(mpos) = frame_move_pos {
            self.push_sample(now, mpos);
        }

        if self.touch_id.is_none() && self.fling_vel.length() > 12.0 {
            let frame_dt = now
                .saturating_duration_since(self.last_frame)
                .as_secs_f32()
                .clamp(0.004, 0.05);
            if !saw_pointer_pos {
                raw_input
                    .events
                    .push(egui::Event::PointerMoved(self.last_pos));
                self.fling_pointer_active = true;
            }
            raw_input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: self.fling_vel * frame_dt,
                modifiers: egui::Modifiers::NONE,
            });
            // Smooth exponential coast (~1.5s glide matching desktop smooth scroll).
            self.fling_vel *= (-frame_dt * 2.15).exp();
            if self.fling_vel.length() <= 12.0 {
                self.fling_vel = egui::Vec2::ZERO;
                self.fling_pointer_active = false;
                // Clear pointer state when fling finishes so the next tap starts fresh.
                raw_input.events.push(egui::Event::PointerGone);
            } else {
                ctx.request_repaint();
            }
        }

        self.last_frame = now;
    }

    fn push_sample(&mut self, now: Instant, pos: egui::Pos2) {
        self.last_pos = pos;
        if let Some((last_t, last_p)) = self.samples.last_mut()
            && now.saturating_duration_since(*last_t).as_secs_f32() < 0.004
        {
            *last_t = now;
            *last_p = pos;
            return;
        }
        self.samples.push((now, pos));
        // Keep only the last 120ms of touch motion for fling velocity estimation.
        while self.samples.len() > 2 {
            let age = now
                .saturating_duration_since(self.samples[0].0)
                .as_secs_f32();
            if age > 0.12 {
                self.samples.remove(0);
            } else {
                break;
            }
        }
    }

    fn launch_fling(&mut self, now: Instant) {
        let Some(&(newest_t, newest_p)) = self.samples.last() else {
            return;
        };
        if now.saturating_duration_since(newest_t).as_secs_f32() > 0.10 {
            return;
        }
        let Some(&(oldest_t, oldest_p)) = self.samples.first() else {
            return;
        };
        let dt = newest_t.saturating_duration_since(oldest_t).as_secs_f32();
        if dt < 0.016 {
            return;
        }
        let total_drag = self.last_pos - self.start_pos;
        if total_drag.length() < 18.0 {
            return;
        }
        let mut v = (newest_p - oldest_p) / dt;
        // Horizontal rails handle their own drag + single-step snap directly.
        // Never inject horizontal MouseWheel fling or it will trigger multiple
        // page jumps on a single swipe.
        if v.x.abs() > v.y.abs() * 1.15 {
            return;
        }
        v.x = 0.0;
        // Anti-lagback guard: ignore lift-off jitter opposing overall drag direction.
        if v.y != 0.0 && v.y.signum() != total_drag.y.signum() && total_drag.y.abs() > 12.0 {
            return;
        }
        let len = v.y.abs();
        if len < 95.0 {
            return;
        }
        let max_speed = 3800.0_f32;
        if len > max_speed {
            v.y *= max_speed / len;
        }
        // Carry 85% of release momentum for a smooth desktop-like vertical glide.
        self.fling_vel = egui::Vec2::new(0.0, v.y * 0.85);
    }
}

impl eframe::App for VelvetApp {
    #[cfg(target_os = "android")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let injected = crate::take_android_input_events();
        if !injected.is_empty() {
            raw_input.events.extend(injected);
        }
        let allow_fling = match self.screen {
            Screen::Player => self
                .player
                .as_ref()
                .map(|p| p.server_chooser_open || p.drawer != PlayerDrawer::None)
                .unwrap_or(false),
            _ => true,
        };
        self.android_fling
            .process_raw_input(ctx, raw_input, allow_fling);
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_live_accent"), self.accent_color()));
        let frame_start = Instant::now();
        if ctx.input(|i| i.viewport().close_requested()) {
            self.flush_playback_progress();
        }
        let target_zoom = (self.settings_page.harbor.ui_scale_pct as f32 / 100.0).clamp(0.50, 1.35);
        if (ctx.zoom_factor() - target_zoom).abs() > 0.005 {
            ctx.set_zoom_factor(target_zoom);
        }
        let focused = ctx.input(|i| i.focused);
        if focused && !self.last_focused {
            self.sync_reduced_motion(ctx, true);
        }
        self.last_focused = focused;

        if let Some(mpv) = self.mpv.as_mut() {
            mpv.ensure_registered(frame);
        }
        if let Some(pmpv) = self.preload_mpv.as_mut() {
            pmpv.ensure_registered(frame);
        }

        self.images.poll(ctx);
        self.poll_events(ctx);
        self.poll_search_debounce(ctx);

        #[cfg(target_os = "android")]
        if crate::take_android_back_pressed() {
            if self.download_modal.is_some() {
                self.download_modal = None;
            } else if self.command_palette.open {
                self.command_palette.close();
            } else if self.profile_ui.pin_modal.is_some() {
                self.profile_ui.pin_modal = None;
            } else if self.profile_ui.editor_modal.is_some() {
                self.profile_ui.editor_modal = None;
            } else {
                match self.screen {
                    Screen::ProfilePicker | Screen::Onboarding => {}
                    Screen::Settings => {
                        if !self.settings_page.search_query.is_empty() {
                            self.settings_page.search_query.clear();
                        } else {
                            self.close_settings();
                        }
                    }
                    Screen::Player => {
                        if let Some(p) = self.player.as_mut() {
                            if p.show_shortcuts {
                                p.show_shortcuts = false;
                            } else if p.server_chooser_open {
                                p.server_chooser_open = false;
                            } else if p.drawer != PlayerDrawer::None {
                                p.drawer = PlayerDrawer::None;
                                p.drawer_spring = Spring::new(0.0, 520.0, 45.6);
                            } else {
                                self.close_player(ctx);
                            }
                        }
                    }
                    Screen::Detail => {
                        self.navigate_back_from_detail(ctx);
                    }
                    Screen::Browse => {
                        let more_id = egui::Id::new("android_more_overlay_open");
                        if ctx.data(|d| d.get_temp::<bool>(more_id).unwrap_or(false)) {
                            ctx.data_mut(|d| d.insert_temp(more_id, false));
                        } else {
                            self.screen = Screen::Home;
                        }
                    }
                    Screen::Home => {
                        let more_id = egui::Id::new("android_more_overlay_open");
                        let portrait_search_id = egui::Id::new("android_portrait_search_open");
                        let more_open = ctx.data(|d| d.get_temp::<bool>(more_id).unwrap_or(false));
                        let portrait_search_open = ctx
                            .data(|d| d.get_temp::<bool>(portrait_search_id).unwrap_or(false));
                        if more_open {
                            ctx.data_mut(|d| d.insert_temp(more_id, false));
                        } else if portrait_search_open {
                            ctx.data_mut(|d| d.insert_temp(portrait_search_id, false));
                            self.search_query.clear();
                            self.raw_search_results.clear();
                            self.search_results.clear();
                            self.searching = false;
                            self.last_search_edit = None;
                            self.last_sent_search.clear();
                        } else if !self.search_query.is_empty() {
                            self.search_query.clear();
                            self.raw_search_results.clear();
                            self.search_results.clear();
                        } else if self.nav_tab != NavTab::Home {
                            self.nav_tab = NavTab::Home;
                            self.nav_tab_changed_at = Instant::now();
                            self.hero_idx = 0;
                            self.hero_prev_idx = None;
                        }
                    }
                }
            }
        }

        // Global Command Palette toggle (default Ctrl+K / Cmd+K, respects Harbor shortcut override)
        let allow_palette_shortcut = !matches!(self.screen, Screen::Player)
            && self.profile_ui.pin_modal.is_none()
            && self.profile_ui.editor_modal.is_none()
            && self.settings_page.capturing_shortcut_action.is_none();
        let palette_triggered = if allow_palette_shortcut {
            if let Some(binding) = self
                .settings_page
                .harbor
                .shortcut_overrides
                .get("command_palette")
                .cloned()
            {
                ctx.input(|i| {
                    i.events.iter().any(|ev| {
                        matches!(
                            ev,
                            egui::Event::Key {
                                key,
                                pressed: true,
                                repeat: false,
                                modifiers,
                                ..
                            } if matches_shortcut_binding(&binding, *key, *modifiers)
                        )
                    })
                })
            } else {
                ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::K))
            }
        } else {
            false
        };
        if palette_triggered {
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
        let frame_dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
        self.tick_player_m5(ctx, frame_dt);

        if !self.cold_start_recorded && !self.loading_home && matches!(self.screen, Screen::Home) {
            self.cold_start_recorded = true;
            crate::telemetry::record_metric(&crate::telemetry::MetricEvent::ColdStart {
                ts_ms: crate::telemetry::now_unix_ms(),
                duration_ms: self.startup_at.elapsed().as_millis() as u64,
            });
        }

        // Silent background update check: ~10s after launch, then every 6 hours. Only runs when
        // the user opted in; a newer release surfaces through the notification card.
        if self.settings_page.harbor.check_updates_opt_in
            && matches!(self.screen, Screen::Home | Screen::Detail | Screen::Browse)
            && self.startup_at.elapsed() >= Duration::from_secs(10)
            && !self.settings_page.update_checking
            && !self.settings_page.update_downloading
            && !self.settings_page.update_ready_to_restart
            && self
                .last_auto_update_check
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(6 * 3600))
        {
            self.last_auto_update_check = Some(Instant::now());
            let tx = self.tx.clone();
            let ctx_u = ctx.clone();
            self.runtime.spawn(async move {
                let res = velvet_core::updater::check_latest_release(
                    velvet_core::updater::DEFAULT_GITHUB_REPO,
                    env!("CARGO_PKG_VERSION"),
                    true,
                )
                .await
                .map_err(|e| e.to_string());
                let _ = tx.send(EngineEvent::UpdateCheckFinished(res));
                ctx_u.request_repaint();
            });
        }

        if matches!(self.screen, Screen::Home)
            && self.engine.is_some()
            && self.settings_page.harbor.http_streams_enabled
            && self
                .last_home_backend_ping
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(60))
        {
            self.ping_http_backends_on_home();
        }

        // Prevent Detail auto-trailer from overwriting mpv while Mini-Player is active
        if self.player.is_some()
            && let Some(d) = self.detail.as_mut()
        {
            d.trailer_dwell_started_at = Instant::now();
            d.trailer_loaded = false;
            d.trailer_playing = false;
        }

        // Auto-suspend pooled hover preview whenever Home hover is no longer active
        if (self.hover_trailer_loaded || self.hover_trailer_active_key.is_some())
            && (!matches!(self.screen, Screen::Home)
                || self.player.is_some()
                || self.command_palette.open
                || self.hover_preview.active_item.is_none())
        {
            self.stop_hover_preview_trailer();
        }

        // Render embedded libmpv video frame directly into OpenGL FBO for Player, Mini-Player, Detail hero, or Home hover preview
        if matches!(self.screen, Screen::Player) {
            let screen_rect = ctx.screen_rect();
            let ppp = ctx.pixels_per_point();
            let px_w = (screen_rect.width() * ppp).round() as i32;
            let px_h = (screen_rect.height() * ppp).round() as i32;
            if let Some(mpv) = self.mpv.as_mut() {
                mpv.render_if_needed(px_w, px_h);
            }
        } else if self.mini_player.active && self.player.is_some() {
            let ppp = ctx.pixels_per_point();
            let px_w = ((ui::mini_player::MINI_PLAYER_WIDTH * ppp).round() as i32).max(320);
            let px_h = ((ui::mini_player::MINI_PLAYER_HEIGHT * ppp).round() as i32).max(180);
            if let Some(mpv) = self.mpv.as_mut() {
                mpv.render_if_needed(px_w, px_h);
            }
            if self.player.as_ref().is_some_and(|p| !p.snapshot.paused) {
                ctx.request_repaint_after(Duration::from_millis(100));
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
                #[cfg(not(target_os = "android"))]
                if ready {
                    mpv.scan_trailer_letterbox();
                }
                #[cfg(target_os = "android")]
                let _ = ready;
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
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // Implicit M3 signals & background paused mpv pre-loading while on Detail screen
        if matches!(self.screen, Screen::Detail) {
            self.tick_detail_mpv_preload(ctx);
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
        let mut pending_onboarding_fetch: Option<(i64, ui::onboarding::OnboardingFetchRequest)> =
            None;
        let mut browse_action = BrowseAction::None;
        let hist_sig = (
            self.store.history.len(),
            self.store
                .history
                .first()
                .map(|h| (h.item.id, h.position_secs.to_bits())),
        );
        if hist_sig != self.last_history_sig {
            self.last_history_sig = hist_sig;
            self.history_rev = self.history_rev.wrapping_add(1);
        }
        let canvas_bg =
            crate::theme::surface_canvas_color(&self.settings_page.harbor.surface_theme);
        let accent_color = self.accent_color();
        apply_theme_to_visuals(
            ctx,
            accent_color,
            &self.settings_page.harbor.surface_theme,
        );
        let app_lang = self.app_language().to_owned();
        crate::theme::sync_cjk_font_order(ctx, &app_lang);
        if self.last_tmdb_lang != app_lang {
            self.last_tmdb_lang = app_lang.clone();
            self.stop_detail_trailer();
            self.stop_hover_preview_trailer();
            self.hover_preview.clear();
            self.hover_trailer_cache.clear();
            self.anime_cache.clear();
            self.anime_rows.clear();
            self.anime_grid_items.clear();
            self.row_extra_items.clear();
            self.row_next_page.clear();
            self.row_exhausted.clear();
            self.feed_rev = self.feed_rev.wrapping_add(1);
            let reload_detail_stub = self.detail.take().and_then(|old_detail| {
                if self.settings_return_screen == Screen::Detail {
                    Some(old_detail.stub)
                } else {
                    None
                }
            });
            if let Some(cached) = self.store.load_cached_home_feed(&app_lang) {
                let maturity = self.store.active_maturity();
                self.raw_home_feed = Some(cached.clone());
                self.home_feed = Some(velvet_core::profiles::filter_home_feed_by_maturity(
                    cached, maturity,
                ));
                self.feed_rev = self.feed_rev.wrapping_add(1);
                self.trigger_personalization_refresh();
            }
            if let Some(engine) = self.engine.clone() {
                engine.tmdb.set_language(&app_lang);
                let tx_lang = self.tx.clone();
                let ctx_lang = ctx.clone();
                let core_tx = self.tx.clone();
                let core_ctx = ctx.clone();
                self.runtime.spawn(async move {
                    match engine
                        .tmdb
                        .get_home_feed_progressive(|core_feed| {
                            let _ = core_tx.send(EngineEvent::HomeCoreLoaded(core_feed));
                            core_ctx.request_repaint();
                        })
                        .await
                    {
                        Ok(feed) => {
                            let _ = tx_lang.send(EngineEvent::HomeLoaded(feed));
                        }
                        Err(e) => {
                            warn!(error = %e, "TMDB language refresh failed");
                        }
                    }
                    ctx_lang.request_repaint();
                });
            }
            if let Some(stub) = reload_detail_stub {
                self.begin_detail_load(stub, false, false, ctx);
            }
        }
        self.profile_ui.lang = app_lang.clone();
        self.profile_ui.canvas_bg = canvas_bg;
        self.genre_browse.lang = app_lang.clone();
        self.genre_browse.accent = accent_color;
        self.genre_browse.canvas_bg = canvas_bg;
        self.genre_browse.show_imdb_badge = self.settings_page.harbor.show_imdb_badge;
        self.genre_browse.show_tmdb_badge = self.settings_page.harbor.show_tmdb_badge;
        self.genre_browse.detected_country_code = self.detected_country_code.clone();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(if matches!(self.screen, Screen::Player) {
                egui::Color32::BLACK
            } else {
                canvas_bg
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
                    let detected_cc = self.detected_country_code.clone();
                    if let Some(state) = self.onboarding.as_mut() {
                        state.lang = app_lang.clone();
                        state.accent = accent_color;
                        state.canvas_bg = canvas_bg;
                        state.detected_country_code = detected_cc;
                        onboarding_action =
                            ui::onboarding::render_onboarding(state, &mut self.images, ui);
                        if let Some(req) = state.take_pending_fetch() {
                            state.fetching_catalog = true;
                            pending_onboarding_fetch = Some((state.profile_id, req));
                        }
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
                Screen::Settings => ui::settings::render_settings_page(self, ctx, ui),
            });
        if let Some((profile_id, req)) = pending_onboarding_fetch {
            self.fetch_onboarding_discover_page(profile_id, req, ctx);
        }
        self.handle_settings_actions(ctx);
        match browse_action {
            BrowseAction::None => {}
            BrowseAction::Back => {
                self.screen = Screen::Home;
            }
            BrowseAction::OpenSearch => {
                self.screen = Screen::Home;
                self.focus_search = true;
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::new("android_portrait_search_open"), true);
                    d.insert_temp(egui::Id::new("android_more_overlay_open"), false);
                });
            }
            BrowseAction::OpenMedia(item, rect) => {
                self.open_detail_from_rect(item, false, Some(rect), ctx);
            }
            BrowseAction::FetchPage {
                media_type,
                genre_id,
                region,
                page,
                sort_by,
            } => {
                self.fetch_browse_page(media_type, genre_id, region, page, sort_by);
            }
            BrowseAction::Retry => {
                let mt = self.genre_browse.media_type;
                let gid = self.genre_browse.selected_genre;
                let region = self.genre_browse.selected_region.clone();
                let sort_by = self.genre_browse.tmdb_sort_by();
                let page = if self.genre_browse.items.is_empty() {
                    1
                } else {
                    self.genre_browse.page + 1
                };
                self.fetch_browse_page(mt, gid, region, page, sort_by);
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

        if self.profile_ui.is_modal_open() {
            let modal_act =
                ui::profiles::render_profile_modals(&mut self.store, &mut self.profile_ui, ctx);
            if modal_act != ui::profiles::ProfileAction::None {
                self.handle_profile_action(modal_act, ctx);
            }
        }

        if self.download_modal.is_some() {
            ui::downloads::render_download_modal(self, ctx);
        }

        if matches!(
            self.screen,
            Screen::Home | Screen::Detail | Screen::Browse
        ) && self.settings_page.harbor.check_updates_opt_in
            && !self.command_palette.open
            && !self.profile_ui.is_modal_open()
        {
            let _ = ui::update_notice::render_update_notice(self, ctx);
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
                &app_lang,
            );
            if !matches!(palette_act, PaletteAction::None) {
                self.handle_palette_action(palette_act, ctx);
            }
        }

        if !matches!(self.screen, Screen::Player) && self.mini_player.active {
            if let Some(p) = self.player.as_ref() {
                let fbo = self.mpv.as_ref().and_then(EmbeddedMpvPlayer::fbo_texture_id);
                let title = match &p.episode {
                    Some(ep) => format!(
                        "{} · S{:02}E{:02}",
                        p.item.title, ep.season_number, ep.episode_number
                    ),
                    None => p.item.title.clone(),
                };
                let paused = p.snapshot.paused;
                let buffering = p.snapshot.buffering;
                let progress = if p.snapshot.duration > 0.0 {
                    (p.snapshot.time_pos / p.snapshot.duration).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                if let Some(action) = ui::mini_player::render_mini_player(
                    ctx,
                    &mut self.mini_player,
                    fbo,
                    &title,
                    paused,
                    buffering,
                    progress,
                ) {
                    match action {
                        MiniPlayerAction::Expand => self.expand_mini_player(ctx),
                        MiniPlayerAction::TogglePause => {
                            if let Some(mpv) = &self.mpv {
                                mpv.toggle_pause();
                            }
                            if let Some(p_mut) = self.player.as_mut() {
                                p_mut.snapshot.paused = !p_mut.snapshot.paused;
                            }
                        }
                        MiniPlayerAction::Close => self.stop_and_clear_player(ctx),
                    }
                }
            } else {
                self.mini_player.close();
            }
        }

        if (self.detail_preload.is_some() || self.preload_mpv_loaded.is_some())
            && !matches!(self.screen, Screen::Detail | Screen::Player)
        {
            self.cancel_detail_preload();
        }

        if matches!(self.screen, Screen::Home | Screen::Browse)
            && crate::theme::is_android_portrait(ctx)
        {
            ui::home::render_android_portrait_bottom_nav(self, ctx, frame_dt);
            ui::home::render_android_more_overlay(self, ctx, frame_dt);
        }

        ui::perf_hud::render_perf_hud(self, ctx);
        if self.qa_dir.is_some() {
            self.poll_qa_screenshot(ctx);
        }
        #[cfg(target_os = "android")]
        {
            let more_open = ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("android_more_overlay_open")).unwrap_or(false));
            let portrait_search_open = ctx
                .data(|d| d.get_temp::<bool>(egui::Id::new("android_portrait_search_open")).unwrap_or(false));
            let at_root = matches!(
                self.screen,
                Screen::Home | Screen::ProfilePicker | Screen::Onboarding
            ) && !self.command_palette.open
                && !more_open
                && !portrait_search_open
                && self.profile_ui.pin_modal.is_none()
                && self.profile_ui.editor_modal.is_none()
                && (self.screen != Screen::Home
                    || (self.search_query.is_empty() && self.nav_tab == NavTab::Home));
            crate::set_android_at_root_home(at_root);
            crate::set_android_soft_keyboard_visible_if_changed(ctx.wants_keyboard_input());
        }

        self.perf_hud
            .end_frame(frame_start.elapsed().as_secs_f32() * 1000.0);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_playback_progress();
        if let Some(p) = self.player.as_ref() {
            let save_pos = p.snapshot.time_pos.max(p.last_valid_time_pos);
            let duration = p.snapshot.duration;
            if let Some(sig_item) = self.active_media_for_signals.take() {
                self.store
                    .record_playback_signal(&sig_item, save_pos, duration);
            }
        }
        self.cancel_detail_preload();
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
#[cfg(not(target_os = "android"))]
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

    #[cfg(target_os = "linux")]
    if let Some(appdir) = std::env::var_os("APPDIR") {
        candidates.push(PathBuf::from(appdir).join("usr/bin/yt-dlp"));
    }

    candidates
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| PathBuf::from("yt-dlp"))
}

#[cfg(not(target_os = "android"))]
fn run_yt_dlp_resolve(bin: &std::path::Path, target: &str) -> Option<(String, Option<String>)> {
    let mut cmd = std::process::Command::new(bin);
    cmd.args([
        "--no-playlist",
        "--no-warnings",
        "--socket-timeout",
        "10",
        "-f",
        "bv*[height<=1080][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=1080]+ba/best[height<=1080]/best",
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
/// live YouTube search (`ytsearch1:`) via the bundled `yt-dlp.exe`, retrying with `english_title`
/// when the localized title produces no match.
#[cfg(target_os = "android")]
const YT_ANDROID_UA: &str = "com.google.android.youtube/20.10.38 (Linux; U; Android 11) gzip";

#[cfg(target_os = "android")]
fn yt_innertube_client_json() -> serde_json::Value {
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

#[cfg(target_os = "android")]
fn find_first_video_id(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(id)) = map.get("videoId")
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
        serde_json::Value::Array(arr) => {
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

#[cfg(target_os = "android")]
fn resolve_youtube_innertube_search(query: &str) -> Option<String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let resp: serde_json::Value = rt.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()
            .ok()?;
        let body = serde_json::json!({
            "query": query,
            "context": yt_innertube_client_json(),
        });
        client
            .post("https://www.youtube.com/youtubei/v1/search?prettyPrint=false")
            .header("User-Agent", YT_ANDROID_UA)
            .header("X-YouTube-Client-Name", "3")
            .header("X-YouTube-Client-Version", "20.10.38")
            .json(&body)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()
    })?;
    let id = find_first_video_id(&resp);
    if let Some(ref vid) = id {
        info!(query = %query, video_id = %vid, "Resolved YouTube search videoId via InnerTube");
    } else {
        warn!(query = %query, "InnerTube search returned no videoId");
    }
    id
}

#[cfg(target_os = "android")]
fn yt_innertube_ios_client_json() -> serde_json::Value {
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

#[cfg(target_os = "android")]
fn extract_innertube_mp4_urls(
    resp: &serde_json::Value,
    video_id: &str,
    client_label: &str,
    max_height: u32,
) -> Option<(String, Option<String>)> {
    let status = resp
        .pointer("/playabilityStatus/status")
        .and_then(|v| v.as_str())
        .unwrap_or("UNKNOWN");
    if status != "OK" {
        warn!(video_id = %video_id, client = client_label, status = %status, "InnerTube player not playable");
        return None;
    }

    let adaptive = resp
        .pointer("/streamingData/adaptiveFormats")
        .and_then(|v| v.as_array());
    let mut best_avc: Option<(u32, u64, String)> = None;
    let mut best_mp4: Option<(u32, u64, String)> = None;
    let mut best_audio: Option<(u64, String)> = None;

    if let Some(formats) = adaptive {
        for f in formats {
            let Some(url) = f.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            if !url.starts_with("http://") && !url.starts_with("https://") {
                continue;
            }
            let mime = f.get("mimeType").and_then(|v| v.as_str()).unwrap_or("");
            let bitrate = f.get("bitrate").and_then(|v| v.as_u64()).unwrap_or(0);
            if mime.starts_with("video/mp4") {
                let h = f.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                if h == 0 || h > max_height {
                    continue;
                }
                if mime.contains("avc1") {
                    let cand = (h, bitrate, url.to_owned());
                    if best_avc.as_ref().is_none_or(|b| (cand.0, cand.1) > (b.0, b.1)) {
                        best_avc = Some(cand);
                    }
                }
                let cand = (h, bitrate, url.to_owned());
                if best_mp4.as_ref().is_none_or(|b| (cand.0, cand.1) > (b.0, b.1)) {
                    best_mp4 = Some(cand);
                }
            } else if mime.starts_with("audio/mp4") {
                let cand = (bitrate, url.to_owned());
                if best_audio.as_ref().is_none_or(|b| cand.0 > b.0) {
                    best_audio = Some(cand);
                }
            }
        }
    }

    if let Some((h, _, video_url)) = best_avc.or(best_mp4) {
        let audio_url = best_audio.map(|(_, u)| u);
        info!(
            video_id = %video_id,
            client = client_label,
            height = h,
            has_audio = audio_url.is_some(),
            "Resolved YouTube trailer via InnerTube"
        );
        return Some((video_url, audio_url));
    }

    // Fallback to muxed formats if adaptive had no usable MP4 URL.
    if let Some(formats) = resp
        .pointer("/streamingData/formats")
        .and_then(|v| v.as_array())
    {
        for f in formats {
            if let Some(url) = f.get("url").and_then(|v| v.as_str())
                && (url.starts_with("http://") || url.starts_with("https://"))
            {
                info!(video_id = %video_id, client = client_label, "Resolved muxed YouTube trailer via InnerTube");
                return Some((url.to_owned(), None));
            }
        }
    }

    warn!(video_id = %video_id, client = client_label, "InnerTube returned no direct playable MP4 URLs");
    None
}

#[cfg(target_os = "android")]
fn resolve_youtube_innertube_player(
    video_id: &str,
    max_height: u32,
) -> Option<(String, Option<String>)> {
    const YT_IOS_UA: &str =
        "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)";
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;

    let android_resp: Option<serde_json::Value> = rt.block_on(async {
        let body = serde_json::json!({
            "videoId": video_id,
            "context": yt_innertube_client_json(),
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header("User-Agent", YT_ANDROID_UA)
            .header("X-YouTube-Client-Name", "3")
            .header("X-YouTube-Client-Version", "20.10.38")
            .json(&body)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()
    });
    if let Some(ref resp) = android_resp
        && let Some(urls) = extract_innertube_mp4_urls(resp, video_id, "ANDROID", max_height)
    {
        return Some(urls);
    }

    let ios_resp: Option<serde_json::Value> = rt.block_on(async {
        let body = serde_json::json!({
            "videoId": video_id,
            "context": yt_innertube_ios_client_json(),
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header("User-Agent", YT_IOS_UA)
            .header("X-YouTube-Client-Name", "5")
            .header("X-YouTube-Client-Version", "20.10.4")
            .json(&body)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()
    });
    if let Some(ref resp) = ios_resp
        && let Some(urls) = extract_innertube_mp4_urls(resp, video_id, "IOS", max_height)
    {
        return Some(urls);
    }

    None
}

#[cfg(target_os = "android")]
fn resolve_android_trailer_urls(
    tmdb_key: Option<&str>,
    title: &str,
    english_title: Option<&str>,
    year: Option<&str>,
    media_type: &str,
    max_height: u32,
) -> Option<(String, Option<String>)> {
    if let Some(key) = tmdb_key.map(str::trim).filter(|k| !k.is_empty())
        && let Some(res) = resolve_youtube_innertube_player(key, max_height)
    {
        return Some(res);
    }

    let search_for_title = |raw_title: &str| -> Option<(String, Option<String>)> {
        let clean_title = raw_title.trim();
        if clean_title.is_empty() {
            return None;
        }
        let kind_hint = if media_type == "tv" { "series " } else { "" };
        let primary_query = match year.map(str::trim).filter(|y| !y.is_empty()) {
            Some(y) => format!("{clean_title} {y} {kind_hint}official trailer"),
            None => format!("{clean_title} {kind_hint}official trailer"),
        };
        if let Some(id) = resolve_youtube_innertube_search(&primary_query)
            && let Some(res) = resolve_youtube_innertube_player(&id, max_height)
        {
            return Some(res);
        }
        let fallback_query = format!("{clean_title} trailer");
        let id = resolve_youtube_innertube_search(&fallback_query)?;
        resolve_youtube_innertube_player(&id, max_height)
    };

    if let Some(res) = search_for_title(title) {
        return Some(res);
    }
    let clean_primary = title.trim();
    if let Some(en_title) = english_title.map(str::trim).filter(|t| !t.is_empty())
        && !en_title.eq_ignore_ascii_case(clean_primary)
    {
        return search_for_title(en_title);
    }
    None
}

fn offline_details_dir() -> std::path::PathBuf {
    crate::storage::velvet_data_dir().join("offline_details")
}

fn offline_detail_cache_path(media_type: &str, id: u64) -> std::path::PathBuf {
    let norm = if media_type == "movie" { "movie" } else { "tv" };
    offline_details_dir().join(format!("detail_{norm}_{id}.json"))
}

fn offline_season_cache_path(tv_id: u64, season: u32) -> std::path::PathBuf {
    offline_details_dir().join(format!("episodes_{tv_id}_s{season}.json"))
}

fn save_offline_detail_cache(detail: &MediaDetail) {
    let dir = offline_details_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = offline_detail_cache_path(&detail.media_type, detail.id);
    if let Ok(json) = serde_json::to_vec(detail) {
        let _ = std::fs::write(path, json);
    }
}

fn load_offline_detail_cache(media_type: &str, id: u64) -> Option<MediaDetail> {
    let path = offline_detail_cache_path(media_type, id);
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_offline_season_cache(tv_id: u64, season: u32, episodes: &[EpisodeItem]) {
    let dir = offline_details_dir();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = offline_season_cache_path(tv_id, season);
    if let Ok(json) = serde_json::to_vec(episodes) {
        let _ = std::fs::write(path, json);
    }
}

fn load_offline_season_cache(tv_id: u64, season: u32) -> Option<Vec<EpisodeItem>> {
    let path = offline_season_cache_path(tv_id, season);
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn synthesize_offline_detail_from_downloads(
    media_type: &str,
    id: u64,
    downloads: &[DownloadRecord],
) -> Option<MediaDetail> {
    let first = downloads.iter().find(|r| r.tmdb_id == id)?;
    let poster_local = downloads
        .iter()
        .find_map(|r| r.poster_path.clone().filter(|p| !p.trim().is_empty()));
    let backdrop_local = downloads
        .iter()
        .find_map(|r| r.still_path.clone().filter(|p| !p.trim().is_empty()))
        .or_else(|| poster_local.clone());

    let mut season_counts: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
    for r in downloads.iter().filter(|r| r.tmdb_id == id) {
        if let Some(s) = r.season {
            let max_ep = r.episode.unwrap_or(1);
            let entry = season_counts.entry(s).or_insert(0);
            *entry = (*entry).max(max_ep);
        }
    }
    let seasons: Vec<velvet_core::models::SeasonSummary> = season_counts
        .into_iter()
        .map(|(snum, ep_count)| velvet_core::models::SeasonSummary {
            season_number: snum,
            name: format!("Season {snum}"),
            episode_count: ep_count.max(1),
            air_date: first.year.map(|y| y.to_string()),
            poster_url: poster_local.clone(),
        })
        .collect();

    Some(MediaDetail {
        id,
        media_type: if media_type == "movie" {
            "movie".to_owned()
        } else {
            "tv".to_owned()
        },
        imdb_id: first.imdb_id.clone(),
        original_language: None,
        title: first.title.clone(),
        english_title: Some(first.title.clone()),
        tagline: None,
        overview: String::new(),
        poster_url: poster_local,
        backdrop_url: backdrop_local,
        logo_url: None,
        release_date: first.year.map(|y| format!("{y}-01-01")),
        year: first.year.map(|y| y.to_string()),
        runtime: None,
        rating: 0.0,
        imdb_rating: None,
        imdb_votes: None,
        vote_count: 0,
        genres: Vec::new(),
        cast: Vec::new(),
        seasons,
        recommendations: Vec::new(),
        franchise_items: Vec::new(),
        collection_id: None,
        collection_name: None,
        trailer_key: None,
        certification: None,
    })
}

fn synthesize_offline_episodes_from_downloads(
    tv_id: u64,
    season: u32,
    downloads: &[DownloadRecord],
) -> Vec<EpisodeItem> {
    let mut by_ep: std::collections::BTreeMap<u32, EpisodeItem> = std::collections::BTreeMap::new();
    for r in downloads
        .iter()
        .filter(|r| r.tmdb_id == tv_id && r.season == Some(season))
    {
        let Some(ep_num) = r.episode else {
            continue;
        };
        by_ep.entry(ep_num).or_insert_with(|| EpisodeItem {
            episode_number: ep_num,
            season_number: season,
            name: r
                .episode_title
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Episode {ep_num}")),
            overview: String::new(),
            still_url: r.still_path.clone().or_else(|| r.poster_path.clone()),
            air_date: r.year.map(|y| y.to_string()),
            runtime: None,
            rating: 0.0,
        });
    }
    by_ep.into_values().collect()
}

pub fn resolve_trailer_urls(
    tmdb_key: Option<&str>,
    title: &str,
    english_title: Option<&str>,
    year: Option<&str>,
    media_type: &str,
) -> Option<(String, Option<String>)> {
    #[cfg(target_os = "android")]
    {
        return resolve_android_trailer_urls(
            tmdb_key,
            title,
            english_title,
            year,
            media_type,
            1080,
        );
    }
    #[cfg(not(target_os = "android"))]
    {
    let bin = find_yt_dlp_bin();
    if let Some(key) = tmdb_key.map(str::trim).filter(|k| !k.is_empty()) {
        let url = format!("https://www.youtube.com/watch?v={key}");
        if let Some(res) = run_yt_dlp_resolve(&bin, &url) {
            return Some(res);
        }
    }

    let search_for_title = |raw_title: &str| -> Option<(String, Option<String>)> {
        let clean_title = raw_title.trim();
        if clean_title.is_empty() {
            return None;
        }
        let primary_query = match year.map(str::trim).filter(|y| !y.is_empty()) {
            Some(y) => format!("ytsearch1:{clean_title} {y} official trailer"),
            None => format!("ytsearch1:{clean_title} official trailer"),
        };
        if let Some(res) = run_yt_dlp_resolve(&bin, &primary_query) {
            return Some(res);
        }
        if media_type == "tv" {
            let season_query = format!("ytsearch1:{clean_title} season 1 official trailer");
            if let Some(res) = run_yt_dlp_resolve(&bin, &season_query) {
                return Some(res);
            }
        }
        let fallback_query = format!("ytsearch1:{clean_title} trailer");
        run_yt_dlp_resolve(&bin, &fallback_query)
    };

    if let Some(res) = search_for_title(title) {
        return Some(res);
    }

    let clean_primary = title.trim();
    if let Some(en_title) = english_title.map(str::trim).filter(|t| !t.is_empty())
        && !en_title.eq_ignore_ascii_case(clean_primary)
    {
        return search_for_title(en_title);
    }

    None
    }
}

#[cfg(not(target_os = "android"))]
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
        "bv*[height<=720][vcodec^=avc1]+ba[ext=m4a]/bv*[height<=720]+ba/best[height<=720]/best",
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
    #[cfg(target_os = "android")]
    {
        return resolve_android_trailer_urls(tmdb_key, title, None, year, media_type, 720);
    }
    #[cfg(not(target_os = "android"))]
    {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use velvet_core::intro::{SegmentKind, SegmentSource};

    fn dummy_source(quality: &str, hash: &str, seeders: u32, debrid: bool) -> StreamSource {
        StreamSource {
            id: hash.to_owned(),
            info_hash: hash.to_owned(),
            quality: quality.to_owned(),
            seeders,
            is_debrid_cached: debrid,
            ..Default::default()
        }
    }

    #[test]
    fn player_shortcut_keymap_and_seek_step_deltas() {
        let none = egui::Modifiers::NONE;
        let shift = egui::Modifiers::SHIFT;

        for step in [5u32, 10, 15, 30] {
            assert_eq!(
                map_player_shortcut(egui::Key::ArrowLeft, none, step),
                Some(PlayerShortcutAction::SeekRelative(-(step as f64)))
            );
            assert_eq!(
                map_player_shortcut(egui::Key::J, none, step),
                Some(PlayerShortcutAction::SeekRelative(-(step as f64)))
            );
            assert_eq!(
                map_player_shortcut(egui::Key::ArrowRight, none, step),
                Some(PlayerShortcutAction::SeekRelative(step as f64))
            );
            assert_eq!(
                map_player_shortcut(egui::Key::L, none, step),
                Some(PlayerShortcutAction::SeekRelative(step as f64))
            );
            // Shift+Left/Right always seeks +/-30s regardless of custom step
            assert_eq!(
                map_player_shortcut(egui::Key::ArrowLeft, shift, step),
                Some(PlayerShortcutAction::SeekRelative(-30.0))
            );
            assert_eq!(
                map_player_shortcut(egui::Key::ArrowRight, shift, step),
                Some(PlayerShortcutAction::SeekRelative(30.0))
            );
        }

        // Invalid seek step sanitizes to 10s
        assert_eq!(
            map_player_shortcut(egui::Key::ArrowRight, none, 99),
            Some(PlayerShortcutAction::SeekRelative(10.0))
        );

        // 0-9 percentage jumps
        let digits = [
            (egui::Key::Num0, 0.0),
            (egui::Key::Num1, 0.1),
            (egui::Key::Num5, 0.5),
            (egui::Key::Num9, 0.9),
        ];
        for (k, pct) in digits {
            assert_eq!(
                map_player_shortcut(k, none, 10),
                Some(PlayerShortcutAction::SeekPercent(pct))
            );
        }

        assert_eq!(
            map_player_shortcut(egui::Key::C, none, 10),
            Some(PlayerShortcutAction::ToggleSubtitles)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::A, none, 10),
            Some(PlayerShortcutAction::CycleAudio)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::S, none, 10),
            Some(PlayerShortcutAction::SkipIntro)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::N, none, 10),
            Some(PlayerShortcutAction::NextEpisode)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::OpenBracket, none, 10),
            Some(PlayerShortcutAction::SpeedStep(-0.25))
        );
        assert_eq!(
            map_player_shortcut(egui::Key::CloseBracket, none, 10),
            Some(PlayerShortcutAction::SpeedStep(0.25))
        );
        assert_eq!(
            map_player_shortcut(egui::Key::Backspace, none, 10),
            Some(PlayerShortcutAction::SpeedReset)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::Comma, none, 10),
            Some(PlayerShortcutAction::FrameBack)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::Period, none, 10),
            Some(PlayerShortcutAction::FrameForward)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::P, none, 10),
            Some(PlayerShortcutAction::ToggleMiniPlayer)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::P, egui::Modifiers::CTRL | egui::Modifiers::SHIFT, 10),
            None
        );
        assert_eq!(
            map_player_shortcut(egui::Key::I, none, 10),
            Some(PlayerShortcutAction::ToggleStreamStats)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::Questionmark, none, 10),
            Some(PlayerShortcutAction::ToggleShortcutsOverlay)
        );
        assert_eq!(
            map_player_shortcut(egui::Key::Slash, shift, 10),
            Some(PlayerShortcutAction::ToggleShortcutsOverlay)
        );
    }

    #[test]
    fn skip_target_prefers_active_segment_and_falls_back_10s() {
        let segs = vec![MediaSegment {
            kind: SegmentKind::Intro,
            start_ms: 15_000,
            end_ms: 95_000,
            source: SegmentSource::TheIntroDb,
        }];
        let (target, label) = resolve_skip_target_secs(&segs, 22.0, 1400.0);
        assert!((target - 95.0).abs() < 0.001);
        assert_eq!(label, "Skip Intro");

        let (fb, fb_label) = resolve_skip_target_secs(&segs, 120.0, 1400.0);
        assert!((fb - 130.0).abs() < 0.001);
        assert_eq!(fb_label, "+10s");
    }

    #[test]
    fn auto_starter_source_and_adaptive_cache_sizing() {
        let streams = vec![
            dummy_source("4K", "h4k_deb", 0, true),
            dummy_source("1080p", "h1080", 80, false),
            dummy_source("720p", "h720", 90, false),
        ];
        // Cached Debrid starts directly at 4K when bandwidth >= 15 Mbps
        let deb_fast = pick_auto_starter_source(&streams, Some(25.0)).unwrap();
        assert_eq!(deb_fast.info_hash, "h4k_deb");

        // Slow network (< 15 Mbps) starts at 720p
        let slow = pick_auto_starter_source(&streams, Some(9.0)).unwrap();
        assert_eq!(slow.quality, "720p");

        // P2P >= 15 Mbps starts at 1080p
        let p2p = vec![
            dummy_source("4K", "h4k", 60, false),
            dummy_source("1080p", "h1080", 80, false),
            dummy_source("720p", "h720", 90, false),
        ];
        let p2p_fast = pick_auto_starter_source(&p2p, Some(30.0)).unwrap();
        assert_eq!(p2p_fast.quality, "1080p");

        assert!(
            adaptive_mpv_cache_bytes(Some(50.0), None, true, false)
                > adaptive_mpv_cache_bytes(Some(10.0), None, false, true)
        );
    }

    #[test]
    fn quick_play_auto_and_quality_picker_pick_best_enhanced_server_per_tier() {
        let mut s1080_plain = dummy_source("1080p", "h1080_plain", 3000, false);
        s1080_plain.codec = Some("H.264".to_owned());
        s1080_plain.audio = Some("AAC".to_owned());
        s1080_plain.size_bytes = Some(2 * 1024 * 1024 * 1024);

        let mut s1080_enh = dummy_source("1080p", "h1080_hdr_hevc", 55, false);
        s1080_enh.hdr = Some("HDR".to_owned());
        s1080_enh.codec = Some("HEVC".to_owned());
        s1080_enh.audio = Some("Atmos".to_owned());
        s1080_enh.title = "Movie.2025.1080p.WEB-DL.HEVC.10bit.HDR.Atmos-NTb".to_owned();
        s1080_enh.size_bytes = Some(7 * 1024 * 1024 * 1024);

        let mut s4k_plain = dummy_source("4K", "h4k_plain", 400, false);
        s4k_plain.codec = Some("H.264".to_owned());

        let mut s4k_enh = dummy_source("4K", "h4k_dv_hevc", 45, false);
        s4k_enh.hdr = Some("DV + HDR".to_owned());
        s4k_enh.codec = Some("HEVC".to_owned());
        s4k_enh.audio = Some("Atmos".to_owned());

        let mut s2k_plain = dummy_source("1440p", "h2k_plain", 200, false);
        s2k_plain.codec = Some("H.264".to_owned());

        let mut s2k_enh = dummy_source("1440p", "h2k_hdr_hevc", 35, false);
        s2k_enh.hdr = Some("HDR10+".to_owned());
        s2k_enh.codec = Some("HEVC".to_owned());

        let mut s720_plain = dummy_source("720p", "h720_plain", 900, false);
        s720_plain.codec = Some("H.264".to_owned());

        let mut s720_enh = dummy_source("720p", "h720_hdr_hevc", 40, false);
        s720_enh.hdr = Some("HDR".to_owned());
        s720_enh.codec = Some("HEVC".to_owned());
        s720_enh.audio = Some("DDP 5.1".to_owned());

        // Plain streams appear first in unsorted order to verify selectors always evaluate enhancements
        let streams = vec![
            s4k_plain,
            s4k_enh,
            s2k_plain,
            s2k_enh,
            s1080_plain,
            s1080_enh,
            s720_plain,
            s720_enh,
        ];

        // Quick Play + Auto (>= 15 Mbps) picks best enhanced 1080p starter
        assert_eq!(
            pick_auto_starter_source(&streams, Some(40.0)).unwrap().info_hash,
            "h1080_hdr_hevc"
        );
        // Slow Auto (< 15 Mbps) picks best enhanced 720p starter
        assert_eq!(
            pick_auto_starter_source(&streams, Some(10.0)).unwrap().info_hash,
            "h720_hdr_hevc"
        );
        // Quality Picker + Ladder pick best enhanced server in every tier
        assert_eq!(
            best_source_for_quality(&streams, PreferredQuality::Uhd4k).unwrap().info_hash,
            "h4k_dv_hevc"
        );
        assert_eq!(
            best_source_for_quality(&streams, PreferredQuality::Qhd1440p).unwrap().info_hash,
            "h2k_hdr_hevc"
        );
        assert_eq!(
            best_source_for_quality(&streams, PreferredQuality::Fhd1080p).unwrap().info_hash,
            "h1080_hdr_hevc"
        );
        assert_eq!(
            best_source_for_quality(&streams, PreferredQuality::Hd720p).unwrap().info_hash,
            "h720_hdr_hevc"
        );
        assert_eq!(
            best_source_for_tier(&streams, QualityTier::Uhd4k).unwrap().info_hash,
            "h4k_dv_hevc"
        );
        assert_eq!(
            best_source_for_tier(&streams, QualityTier::Qhd1440).unwrap().info_hash,
            "h2k_hdr_hevc"
        );
        assert_eq!(
            best_source_for_tier(&streams, QualityTier::Fhd1080).unwrap().info_hash,
            "h1080_hdr_hevc"
        );
        assert_eq!(
            best_source_for_tier(&streams, QualityTier::Hd720).unwrap().info_hash,
            "h720_hdr_hevc"
        );
    }

    #[test]
    fn quick_play_and_quality_picker_prefer_healthy_multilingual_per_tier() {
        let mut s1080_single_dv = dummy_source("1080p", "h1080_single_dv", 400, false);
        s1080_single_dv.hdr = Some("DV + HDR".to_owned());
        s1080_single_dv.codec = Some("HEVC".to_owned());
        s1080_single_dv.audio = Some("Atmos".to_owned());

        let mut s1080_multi_plain = dummy_source("1080p", "h1080_multi_plain", 900, false);
        s1080_multi_plain.codec = Some("H.264".to_owned());
        s1080_multi_plain.is_multi_audio = true;
        s1080_multi_plain.dub_langs = vec!["EN".into(), "KO".into(), "FR".into()];

        let mut s1080_multi_enh = dummy_source("1080p", "h1080_multi_enh", 45, false);
        s1080_multi_enh.hdr = Some("HDR".to_owned());
        s1080_multi_enh.codec = Some("HEVC".to_owned());
        s1080_multi_enh.audio = Some("Atmos".to_owned());
        s1080_multi_enh.is_multi_audio = true;
        s1080_multi_enh.dub_langs = vec!["EN".into(), "KO".into()];

        let mut s4k_multi = dummy_source("4K", "h4k_multi", 30, false);
        s4k_multi.hdr = Some("HDR".to_owned());
        s4k_multi.codec = Some("HEVC".to_owned());
        s4k_multi.is_multi_audio = true;

        let mut s1080_multi_dead = dummy_source("1080p", "h1080_multi_dead", 1, false);
        s1080_multi_dead.is_multi_audio = true;

        // Dead MULTI must NOT beat healthy single-language when no healthy MULTI exists in 720p
        let s720_single = dummy_source("720p", "h720_single", 120, false);
        let mut s720_multi_dead = dummy_source("720p", "h720_multi_dead", 1, false);
        s720_multi_dead.is_multi_audio = true;

        let streams = vec![
            s1080_single_dv,
            s1080_multi_plain,
            s1080_multi_enh,
            s1080_multi_dead,
            s4k_multi,
            s720_single,
            s720_multi_dead,
        ];

        assert_eq!(
            pick_auto_starter_source(&streams, Some(40.0)).unwrap().info_hash,
            "h1080_multi_enh"
        );
        assert_eq!(
            best_source_for_quality(&streams, PreferredQuality::Fhd1080p)
                .unwrap()
                .info_hash,
            "h1080_multi_enh"
        );
        assert_eq!(
            best_source_for_quality(&streams, PreferredQuality::Uhd4k)
                .unwrap()
                .info_hash,
            "h4k_multi"
        );
        assert_eq!(
            best_source_for_quality(&streams, PreferredQuality::Hd720p)
                .unwrap()
                .info_hash,
            "h720_single"
        );
    }

    #[test]
    fn select_next_failover_stream_skips_tried_and_caps_at_three() {
        let s4k_slow = dummy_source("4K", "hash_4k_slow", 40, false);
        let s4k_fast = dummy_source("4K", "hash_4k_fast", 150, false);
        let s1080_debrid = dummy_source("1080p", "hash_1080_debrid", 0, true);
        let s1080_healthy = dummy_source("1080p", "hash_1080_healthy", 90, false);
        let s720_fallback = dummy_source("720p", "hash_720_fallback", 60, false);
        let streams = vec![
            s4k_slow,
            s4k_fast,
            s1080_debrid,
            s1080_healthy,
            s720_fallback,
        ];

        // 1) Skips already-tried slow 4K and stays on healthy 4K first when failing over from 4K.
        let mut tried: HashSet<String> = HashSet::from(["hash_4k_slow".to_owned()]);
        let pick1 = select_next_failover_stream(&streams, &tried, "4K", 0).unwrap();
        assert_eq!(pick1.info_hash, "hash_4k_fast");

        // 2) After 4K is exhausted, steps down to 1080p and prefers cached Debrid first.
        tried.insert("hash_4k_fast".to_owned());
        let pick2 = select_next_failover_stream(&streams, &tried, "4K", 1).unwrap();
        assert_eq!(pick2.info_hash, "hash_1080_debrid");

        // 3) Next untried healthy server is 1080p P2P (beats 720p).
        tried.insert("hash_1080_debrid".to_owned());
        let pick3 = select_next_failover_stream(&streams, &tried, "1080p", 2).unwrap();
        assert_eq!(pick3.info_hash, "hash_1080_healthy");

        // 4) Once auto_failover_count reaches 3, failover stops even when untried streams remain.
        assert!(select_next_failover_stream(&streams, &tried, "1080p", 3).is_none());
        assert!(select_next_failover_stream(&streams, &tried, "1080p", 5).is_none());
    }

    #[test]
    fn failover_from_slow_1080p_prefers_light_1080p_over_remux_and_never_jumps_to_4k() {
        let mut s4k_debrid = dummy_source("4K", "hash_4k_debrid", 500, true);
        s4k_debrid.size_bytes = Some(25 * 1024 * 1024 * 1024);

        let mut s1080_remux = dummy_source("1080p", "hash_1080_remux", 140, false);
        s1080_remux.title = "Movie.1080p.BluRay.REMUX".to_owned();
        s1080_remux.size_bytes = Some(18 * 1024 * 1024 * 1024);

        let mut s1080_light = dummy_source("1080p", "hash_1080_light", 120, false);
        s1080_light.title = "Movie.1080p.WEB-DL".to_owned();
        s1080_light.size_bytes = Some(1_800 * 1024 * 1024);

        let s1080_slow = dummy_source("1080p", "hash_1080_slow", 15, false);

        let streams = vec![s4k_debrid, s1080_remux, s1080_light, s1080_slow];
        let tried = HashSet::from(["hash_1080_slow".to_owned()]);

        let pick = select_next_failover_stream(&streams, &tried, "1080p", 0).unwrap();
        assert_eq!(pick.info_hash, "hash_1080_light");
    }

    #[test]
    fn failover_from_slow_1080p_falls_back_to_healthy_720p_when_1080p_exhausted_or_dead() {
        let s4k_debrid = dummy_source("4K", "hash_4k_debrid", 500, true);
        let s1080_tried = dummy_source("1080p", "hash_1080_tried", 80, false);
        let s1080_dead = dummy_source("1080p", "hash_1080_dead", 9, false);
        let s720_healthy = dummy_source("720p", "hash_720_healthy", 45, false);

        let streams = vec![s4k_debrid, s1080_tried, s1080_dead, s720_healthy];
        let tried = HashSet::from(["hash_1080_tried".to_owned()]);

        let pick = select_next_failover_stream(&streams, &tried, "1080p", 0).unwrap();
        assert_eq!(pick.info_hash, "hash_720_healthy");
    }

    #[test]
    fn failover_from_slow_4k_prefers_lighter_4k_then_steps_down_1080p_to_720p() {
        let mut s4k_slow = dummy_source("4K", "hash_4k_slow", 30, false);
        s4k_slow.size_bytes = Some(40 * 1024 * 1024 * 1024);

        let mut s4k_heavy = dummy_source("4K", "hash_4k_heavy", 150, false);
        s4k_heavy.title = "Movie.2160p.REMUX".to_owned();
        s4k_heavy.size_bytes = Some(55 * 1024 * 1024 * 1024);

        let mut s4k_light = dummy_source("4K", "hash_4k_light", 110, false);
        s4k_light.title = "Movie.2160p.WEB-DL".to_owned();
        s4k_light.size_bytes = Some(6 * 1024 * 1024 * 1024);

        let mut s1080_ok = dummy_source("1080p", "hash_1080_ok", 70, false);
        s1080_ok.size_bytes = Some(2 * 1024 * 1024 * 1024);

        let mut s720_ok = dummy_source("720p", "hash_720_ok", 55, false);
        s720_ok.size_bytes = Some(1024 * 1024 * 1024);

        let streams = vec![s4k_slow, s4k_heavy, s4k_light, s1080_ok, s720_ok];
        let mut tried = HashSet::from(["hash_4k_slow".to_owned()]);

        // Step 0: picks lighter non-REMUX 4K over heavy 4K REMUX
        let pick1 = select_next_failover_stream(&streams, &tried, "4K", 0).unwrap();
        assert_eq!(pick1.info_hash, "hash_4k_light");

        // Step 1: once remaining 4K is heavy REMUX vs 1080p, still exhausts healthy same-tier 4K
        // unless caller already stepped down; verify step-down from 4K -> 1080p -> 720p when 4K tried
        tried.insert("hash_4k_light".to_owned());
        tried.insert("hash_4k_heavy".to_owned());
        let pick2 = select_next_failover_stream(&streams, &tried, "4K", 1).unwrap();
        assert_eq!(pick2.info_hash, "hash_1080_ok");

        tried.insert("hash_1080_ok".to_owned());
        let pick3 = select_next_failover_stream(&streams, &tried, "1080p", 2).unwrap();
        assert_eq!(pick3.info_hash, "hash_720_ok");

        tried.insert("hash_720_ok".to_owned());
        assert!(select_next_failover_stream(&streams, &tried, "720p", 3).is_none());
    }

    #[test]
    fn anime_cache_key_normalizes_movies_season_to_all() {
        assert_eq!(
            VelvetApp::canonical_anime_key(AnimeKind::Movies, Some(2025), AnimeSeason::Spring),
            (AnimeKind::Movies, Some(2025), AnimeSeason::All)
        );
        assert_eq!(
            VelvetApp::canonical_anime_key(AnimeKind::Seasons, Some(2025), AnimeSeason::Spring),
            (AnimeKind::Seasons, Some(2025), AnimeSeason::Spring)
        );
    }

    #[test]
    fn anime_cache_entry_has_content_respects_mode() {
        let mut entry = AnimeCacheEntry::default();
        assert!(!entry.has_content(false));
        assert!(!entry.has_content(true));

        entry.rows.push(CatalogRow {
            id: "anime_top".to_owned(),
            title: "Top Anime".to_owned(),
            items: Vec::new(),
            source: RowSource::Static,
        });
        assert!(entry.has_content(false));
        assert!(entry.has_content(true));
    }

    #[test]
    fn initial_next_page_for_row_sources_matches_preload_depth() {
        assert_eq!(
            VelvetApp::initial_next_page_for_source(&RowSource::PopularMovies),
            3
        );
        assert_eq!(
            VelvetApp::initial_next_page_for_source(&RowSource::DiscoverTv { genre_id: 80 }),
            3
        );
        assert_eq!(
            VelvetApp::initial_next_page_for_source(&RowSource::MedievalFantasyTv),
            2
        );
        assert_eq!(
            VelvetApp::initial_next_page_for_source(&RowSource::AnimePopular {
                kind: AnimeKind::Seasons,
                year: None,
                season: AnimeSeason::All,
            }),
            2
        );
        assert_eq!(
            VelvetApp::initial_next_page_for_source(&RowSource::DetailRecommendations {
                media_type: "movie".to_owned(),
                id: 1,
            }),
            2
        );
        assert_eq!(
            VelvetApp::initial_next_page_for_source(&RowSource::DetailSimilar {
                media_type: "tv".to_owned(),
                id: 2,
            }),
            2
        );
    }

    #[test]
    fn evaluate_slow_failover_protects_healthy_buffer_and_cache() {
        // Healthy downloaded buffer (>= 4 MiB) must NOT trigger Case A at 15-30s even if
        // download speed paused (0.0 Mbps) while mpv is still opening/probing.
        let buffered = SlowFailoverInput {
            is_http: false,
            is_http_cdn: false,
            startup_unready: true,
            mpv_waiting: true,
            frames_advancing: false,
            fatal_mpv_error: false,
            since_stream_load_secs: 25.0,
            mid_stall_secs: 0.0,
            speed_mbps: 0.0,
            peers_live: 0,
            downloaded_bytes: 18 * 1024 * 1024,
            cache_ahead_secs: 0.0,
            mpv_duration_secs: 1400.0,
            mpv_idle: false,
        };
        assert_eq!(evaluate_slow_failover(buffered), (false, false));

        // Healthy demuxer cache ahead (>= 2s) blocks both Case A and Case B.
        let cached = SlowFailoverInput {
            downloaded_bytes: 1024 * 1024,
            cache_ahead_secs: 4.5,
            mid_stall_secs: 15.0,
            ..buffered
        };
        assert_eq!(evaluate_slow_failover(cached), (false, false));

        // Hard lock on idle/unparsed stream for >= 45s still triggers Case A recovery.
        let hard_locked = SlowFailoverInput {
            since_stream_load_secs: 46.0,
            mpv_idle: true,
            ..buffered
        };
        assert_eq!(evaluate_slow_failover(hard_locked), (true, false));

        // Genuinely starved startup (< 4 MiB, low speed) triggers Case A at >= 20s (not 12s).
        let starved_early = SlowFailoverInput {
            downloaded_bytes: 512 * 1024,
            since_stream_load_secs: 14.0,
            speed_mbps: 0.4,
            peers_live: 1,
            cache_ahead_secs: 0.0,
            ..buffered
        };
        assert_eq!(evaluate_slow_failover(starved_early), (false, false));

        let starved_late = SlowFailoverInput {
            since_stream_load_secs: 21.0,
            ..starved_early
        };
        assert_eq!(evaluate_slow_failover(starved_late), (true, false));

        // Mid-playback stall while still downloading (> 0.0 Mbps) and < 25s does NOT trigger Case B.
        let mid_stall_downloading = SlowFailoverInput {
            is_http: false,
            is_http_cdn: false,
            startup_unready: false,
            mpv_waiting: false,
            frames_advancing: false,
            fatal_mpv_error: false,
            since_stream_load_secs: 90.0,
            mid_stall_secs: 10.5,
            speed_mbps: 0.5,
            peers_live: 2,
            downloaded_bytes: 50 * 1024 * 1024,
            cache_ahead_secs: 0.3,
            mpv_duration_secs: 1400.0,
            mpv_idle: false,
        };
        assert_eq!(evaluate_slow_failover(mid_stall_downloading), (false, false));

        // Sustained 0-byte stall >= 25.0s with empty cache triggers Case B.
        let sustained_zero_byte_stall = SlowFailoverInput {
            speed_mbps: 0.0,
            mid_stall_secs: 25.0,
            ..mid_stall_downloading
        };
        assert_eq!(evaluate_slow_failover(sustained_zero_byte_stall), (false, true));
    }

    #[test]
    fn evaluate_slow_failover_suppresses_mid_stream_when_advancing_or_downloading() {
        let base_mid = SlowFailoverInput {
            is_http: true,
            is_http_cdn: true,
            startup_unready: false,
            mpv_waiting: false,
            frames_advancing: true,
            fatal_mpv_error: false,
            since_stream_load_secs: 60.0,
            mid_stall_secs: 30.0,
            speed_mbps: 0.0,
            peers_live: 0,
            downloaded_bytes: 12 * 1024 * 1024,
            cache_ahead_secs: 0.5,
            mpv_duration_secs: 1800.0,
            mpv_idle: false,
        };
        // Playback frames advancing suppresses mid-stream failover even if stall timer were non-zero.
        assert_eq!(evaluate_slow_failover(base_mid), (false, false));

        // cache_ahead_secs > 1.5 suppresses mid-stream failover.
        let cached_ahead = SlowFailoverInput {
            frames_advancing: false,
            cache_ahead_secs: 1.6,
            ..base_mid
        };
        assert_eq!(evaluate_slow_failover(cached_ahead), (false, false));

        // speed_mbps > 0.0 suppresses mid-stream failover.
        let active_dl = SlowFailoverInput {
            frames_advancing: false,
            cache_ahead_secs: 0.0,
            speed_mbps: 0.25,
            ..base_mid
        };
        assert_eq!(evaluate_slow_failover(active_dl), (false, false));

        // < 25.0s 0-byte stall does not fail over yet.
        let brief_zero_stall = SlowFailoverInput {
            frames_advancing: false,
            cache_ahead_secs: 0.0,
            speed_mbps: 0.0,
            mid_stall_secs: 24.9,
            ..base_mid
        };
        assert_eq!(evaluate_slow_failover(brief_zero_stall), (false, false));

        // >= 25.0s 0-byte stall triggers Case B failover.
        let sustained_zero_stall = SlowFailoverInput {
            mid_stall_secs: 25.0,
            ..brief_zero_stall
        };
        assert_eq!(evaluate_slow_failover(sustained_zero_stall), (false, true));

        // Fatal mpv EOF/error triggers immediate mid-stream failover even if cache > 1.5 or < 25s.
        let fatal_eof = SlowFailoverInput {
            frames_advancing: false,
            fatal_mpv_error: true,
            mid_stall_secs: 0.0,
            cache_ahead_secs: 3.0,
            ..base_mid
        };
        assert_eq!(evaluate_slow_failover(fatal_eof), (false, true));
    }

    #[test]
    fn select_next_detail_preload_candidate_cascades_same_tier_then_steps_down() {
        let s4k_a = dummy_source("4K", "h4k_a", 120, true);
        let s4k_b = dummy_source("4K", "h4k_b", 80, true);
        let s1440 = dummy_source("1440p", "h1440", 90, true);
        let s1080 = dummy_source("1080p", "h1080", 150, true);
        let s720 = dummy_source("720p", "h720", 60, false);
        let streams = vec![s4k_a, s4k_b, s1440, s1080, s720];

        let mut failed = HashSet::from(["h4k_a".to_owned()]);
        let c1 = select_next_detail_preload_candidate(
            &streams,
            &failed,
            PreferredQuality::Uhd4k,
            None,
            Some("4K"),
        )
        .unwrap();
        assert_eq!(c1.info_hash, "h4k_b");

        failed.insert("h4k_b".to_owned());
        let c2 = select_next_detail_preload_candidate(
            &streams,
            &failed,
            PreferredQuality::Uhd4k,
            None,
            Some("4K"),
        )
        .unwrap();
        assert_eq!(c2.info_hash, "h1440");

        failed.insert("h1440".to_owned());
        let c3 = select_next_detail_preload_candidate(
            &streams,
            &failed,
            PreferredQuality::Uhd4k,
            None,
            Some("1440p"),
        )
        .unwrap();
        assert_eq!(c3.info_hash, "h1080");

        failed.insert("h1080".to_owned());
        let c4 = select_next_detail_preload_candidate(
            &streams,
            &failed,
            PreferredQuality::Uhd4k,
            None,
            Some("1080p"),
        )
        .unwrap();
        assert_eq!(c4.info_hash, "h720");
    }

    #[test]
    fn server_source_filter_matches_cdn_debrid_p2p() {
        let mut cdn = dummy_source("1080p", "", 0, false);
        cdn.is_http_cdn = true;
        let debrid = dummy_source("4K", "deb", 10, true);
        let p2p = dummy_source("1080p", "p2p", 50, false);

        assert!(ServerSourceFilter::All.matches(&cdn));
        assert!(ServerSourceFilter::Cdn.matches(&cdn));
        assert!(!ServerSourceFilter::Debrid.matches(&cdn));
        assert!(!ServerSourceFilter::P2p.matches(&cdn));

        assert!(ServerSourceFilter::Debrid.matches(&debrid));
        assert!(!ServerSourceFilter::Cdn.matches(&debrid));

        assert!(ServerSourceFilter::P2p.matches(&p2p));
        assert!(!ServerSourceFilter::Debrid.matches(&p2p));
    }

    #[test]
    fn evaluate_slow_failover_triggers_15s_startup_and_early_idle_for_http_cdn() {
        let cdn_loading = SlowFailoverInput {
            is_http: true,
            is_http_cdn: true,
            startup_unready: true,
            mpv_waiting: true,
            frames_advancing: false,
            fatal_mpv_error: false,
            since_stream_load_secs: 14.5,
            mid_stall_secs: 0.0,
            speed_mbps: 0.0,
            peers_live: 0,
            downloaded_bytes: 0,
            cache_ahead_secs: 0.0,
            mpv_duration_secs: 0.0,
            mpv_idle: false,
        };
        assert_eq!(evaluate_slow_failover(cdn_loading), (false, false));

        // 15.0s startup stall with no rendered frame triggers failover.
        let cdn_stalled_15s = SlowFailoverInput {
            since_stream_load_secs: 15.0,
            ..cdn_loading
        };
        assert_eq!(evaluate_slow_failover(cdn_stalled_15s), (true, false));

        // 403/404/EOF dropping mpv back to idle before playback starts triggers after >=3.0s.
        let cdn_idle_error = SlowFailoverInput {
            since_stream_load_secs: 3.1,
            mpv_idle: true,
            mpv_duration_secs: 0.0,
            ..cdn_loading
        };
        assert_eq!(evaluate_slow_failover(cdn_idle_error), (true, false));
    }

    #[test]
    fn select_next_http_failover_stream_walks_unified_ladder_and_auto_starter_prefers_cdn() {
        let mut cdn1_4k = dummy_source("4K", "", 0, false);
        cdn1_4k.id = "http:0:4k".to_string();
        cdn1_4k.is_http_cdn = true;
        cdn1_4k.direct_url = Some("https://cdn1.example.com/4k.mkv".to_string());
        cdn1_4k.http_backend_name = Some("PlavioHD".to_string());
        cdn1_4k.http_backend_priority = Some(0);

        let mut cdn1_a = dummy_source("1080p", "", 0, false);
        cdn1_a.id = "http:0:0".to_string();
        cdn1_a.is_http_cdn = true;
        cdn1_a.direct_url = Some("https://cdn1.example.com/a.m3u8".to_string());
        cdn1_a.http_backend_name = Some("PlavioHD".to_string());
        cdn1_a.http_backend_priority = Some(0);

        let mut cdn1_b = dummy_source("720p", "", 0, false);
        cdn1_b.id = "http:0:1".to_string();
        cdn1_b.is_http_cdn = true;
        cdn1_b.direct_url = Some("https://cdn1.example.com/b.m3u8".to_string());
        cdn1_b.http_backend_name = Some("PlavioHD".to_string());
        cdn1_b.http_backend_priority = Some(0);

        let mut cdn2 = dummy_source("1080p", "", 0, false);
        cdn2.id = "http:1:0".to_string();
        cdn2.is_http_cdn = true;
        cdn2.direct_url = Some("https://cdn2.example.com/a.mp4".to_string());
        cdn2.http_backend_name = Some("HdHub".to_string());
        cdn2.http_backend_priority = Some(1);

        let mut cdn3_sd = dummy_source("SD", "", 0, false);
        cdn3_sd.id = "http:2:sd".to_string();
        cdn3_sd.is_http_cdn = true;
        cdn3_sd.direct_url = Some("https://cdn3.example.com/sd.mp4".to_string());
        cdn3_sd.http_backend_name = Some("Hyper".to_string());
        cdn3_sd.http_backend_priority = Some(2);

        let debrid = dummy_source("4K", "debridhash", 10, true);
        let p2p = dummy_source("1080p", "p2phash", 200, false);
        let ladder = vec![
            cdn1_4k.clone(),
            cdn1_a.clone(),
            cdn1_b.clone(),
            cdn2.clone(),
            cdn3_sd.clone(),
            debrid.clone(),
            p2p.clone(),
        ];

        // Auto starter on CDN always starts at 1080p (or 720p on slow <15 Mbps connections),
        // even when 4K CDN is present, so 4K upgrades smoothly over time.
        let starter = pick_auto_starter_source(&ladder, Some(50.0)).unwrap();
        assert_eq!(starter.id, "http:0:0");
        let slow_starter = pick_auto_starter_source(&ladder, Some(8.0)).unwrap();
        assert_eq!(slow_starter.id, "http:0:1");

        // Failing over from backend #1 1080p prefers #2 1080p over #3 SD or Debrid.
        let mut tried = HashSet::new();
        tried.insert(stream_source_key(&cdn1_a));
        let hop1 = select_next_http_failover_stream(&ladder, &tried, &cdn1_a, 0).unwrap();
        assert_eq!(hop1.id, "http:1:0");

        // Failing over from backend #2 1080p stays on HD CDN (#1 720p) before touching SD/Debrid.
        tried.insert(stream_source_key(&cdn2));
        let hop2 = select_next_http_failover_stream(&ladder, &tried, &cdn2, 1).unwrap();
        assert_eq!(hop2.id, "http:0:1");

        // Once 720p & 1080p CDN fail (and 4K exceeds cur_q=720p), Debrid beats SD clip.
        tried.insert(stream_source_key(&cdn1_b));
        tried.insert(stream_source_key(&cdn1_4k));
        let hop3 = select_next_http_failover_stream(&ladder, &tried, &cdn1_b, 2).unwrap();
        assert_eq!(hop3.info_hash, "debridhash");
    }

    #[test]
    fn scoped_sources_and_quality_tiers_isolate_cdn_vs_p2p() {
        let mut cdn_4k = dummy_source("4K", "", 0, false);
        cdn_4k.id = "cdn-4k".to_string();
        cdn_4k.is_http_cdn = true;
        cdn_4k.direct_url = Some("https://cdn.example/4k.mkv".to_string());

        let mut cdn_1080 = dummy_source("1080p", "", 0, false);
        cdn_1080.id = "cdn-1080".to_string();
        cdn_1080.is_http_cdn = true;
        cdn_1080.direct_url = Some("https://cdn.example/1080.mkv".to_string());

        let mut p2p_1080 = dummy_source("1080p", "p2p1080", 300, false);
        p2p_1080.score = 900;
        let mut p2p_720 = dummy_source("720p", "p2p720", 120, false);
        p2p_720.score = 600;

        let mixed = vec![cdn_4k, cdn_1080, p2p_1080, p2p_720];

        // When connected to CDN, Video Quality only sees CDN 4K & CDN 1080p (never P2P 720p).
        let cdn_pool = scoped_sources_for_active(&mixed, true);
        let cdn_tiers = available_quality_tiers(&cdn_pool);
        assert_eq!(cdn_tiers.len(), 2);
        assert!(cdn_tiers.iter().all(|(_, s)| s.is_http_cdn));

        // When connected to P2P, Video Quality only sees P2P 1080p & P2P 720p (never CDN 4K).
        let p2p_pool = scoped_sources_for_active(&mixed, false);
        let p2p_tiers = available_quality_tiers(&p2p_pool);
        assert_eq!(p2p_tiers.len(), 2);
        assert!(p2p_tiers.iter().all(|(_, s)| !s.is_http_cdn));

        // Toggling between CDN and P2P selects valid starter sources from each isolated pool.
        let cdn_starter = pick_auto_starter_source(&cdn_pool, Some(25.0)).unwrap();
        assert!(cdn_starter.is_http_cdn);
        assert_eq!(cdn_starter.quality, "1080p");
        let p2p_starter = pick_auto_starter_source(&p2p_pool, Some(25.0)).unwrap();
        assert!(!p2p_starter.is_http_cdn);
        assert_eq!(p2p_starter.quality, "1080p");

        // Strict filtering detects empty opposite pools cleanly.
        assert_eq!(mixed.iter().filter(|s| s.is_http_cdn).count(), 2);
        assert_eq!(mixed.iter().filter(|s| !s.is_http_cdn).count(), 2);
        let cdn_only = [cdn_starter];
        assert_eq!(cdn_only.iter().filter(|s| !s.is_http_cdn).count(), 0);
    }

    #[test]
    fn offline_matcher_rejects_mismatched_name_and_sort_orders_by_latency() {
        let mut backends = vec![
            velvet_core::models::HttpBackendConfig {
                id: "b0".to_string(),
                name: "PlavioHD".to_string(),
                url: "https://hd.plavio.site/local".to_string(),
                kind: "Stremio HTTP".to_string(),
                enabled: true,
            },
            velvet_core::models::HttpBackendConfig {
                id: "b1".to_string(),
                name: "Hyper".to_string(),
                url: "https://hyper.stravo.site/local".to_string(),
                kind: "MovieBox".to_string(),
                enabled: true,
            },
            velvet_core::models::HttpBackendConfig {
                id: "n0".to_string(),
                name: "4KHDHub".to_string(),
                url: "native://4khdhub".to_string(),
                kind: "Native CDN".to_string(),
                enabled: true,
            },
        ];

        // A native source with stale/wrong priority=1 must NOT mark Hyper offline.
        let mut mismatched = dummy_source("1080p", "h", 0, false);
        mismatched.is_http_cdn = true;
        mismatched.http_backend_priority = Some(1);
        mismatched.http_backend_name = Some("UnknownNative".to_string());
        assert_eq!(match_http_backend_id_for_source(&backends, &mismatched), None);

        // Matching name still resolves the right backend even if order shifted.
        let mut shifted = mismatched.clone();
        shifted.http_backend_name = Some("4KHDHub".to_string());
        assert_eq!(
            match_http_backend_id_for_source(&backends, &shifted).as_deref(),
            Some("n0")
        );

        let statuses = HashMap::from([
            (
                "b0".to_string(),
                HttpBackendStatus::Ready {
                    latency_ms: 850,
                    detected_name: None,
                    detected_kind: None,
                },
            ),
            (
                "b1".to_string(),
                HttpBackendStatus::Offline {
                    error: "timeout".to_string(),
                },
            ),
            (
                "n0".to_string(),
                HttpBackendStatus::Ready {
                    latency_ms: 210,
                    detected_name: None,
                    detected_kind: None,
                },
            ),
        ]);
        assert!(sort_http_backends_by_status(&mut backends, &statuses));
        let ids: Vec<&str> = backends.iter().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, vec!["n0", "b0", "b1"]);
    }

    #[test]
    fn native_first_in_tier_original_dub_and_embedded_sub_selection() {
        let mut addon_1080 = dummy_source("1080p", "a1", 0, false);
        addon_1080.id = "http:addon:0".to_string();
        addon_1080.is_http_cdn = true;
        addon_1080.direct_url = Some("https://cdn.example/addon.mkv".to_string());
        addon_1080.score = 920;
        addon_1080.http_backend_priority = Some(0);
        addon_1080.dub_langs = vec!["Hindi".to_string()];

        let mut native_1080 = dummy_source("1080p", "n1", 0, false);
        native_1080.id = "native:4KHDHub:0".to_string();
        native_1080.is_http_cdn = true;
        native_1080.direct_url = Some("https://abc.r2.cloudflarestorage.com/hub/1".to_string());
        native_1080.score = 850;
        native_1080.http_backend_priority = Some(5);
        native_1080.dub_langs = vec!["English".to_string()];

        let picked = pick_auto_starter_source_for_lang(
            &[addon_1080.clone(), native_1080.clone()],
            Some(40.0),
            Some("en"),
        )
        .unwrap();
        assert_eq!(picked.id, "native:4KHDHub:0");

        // Non-original single-dub stream is skipped in favor of matching original language.
        assert!(!source_matches_original_lang(&addon_1080, Some("en")));
        assert!(source_matches_original_lang(&native_1080, Some("en")));

        // Text embedded track is picked over bitmap PGS for embedded_first.
        let tracks = vec![
            crate::mpv_gl::MediaTrack {
                id: 1,
                kind: "sub".to_string(),
                lang: Some("en".to_string()),
                title: Some("English PGS".to_string()),
                codec: Some("hdmv_pgs_subtitle".to_string()),
                channels: None,
                selected: false,
                default: false,
                forced: false,
                hearing_impaired: false,
            },
            crate::mpv_gl::MediaTrack {
                id: 2,
                kind: "sub".to_string(),
                lang: Some("en".to_string()),
                title: Some("English SRT".to_string()),
                codec: Some("subrip".to_string()),
                channels: None,
                selected: false,
                default: false,
                forced: false,
                hearing_impaired: false,
            },
        ];
        let emb = find_best_embedded_sub(&tracks, "en").unwrap();
        assert_eq!(emb.best_track_id, 2);
        assert!(!emb.is_bitmap);
    }
}