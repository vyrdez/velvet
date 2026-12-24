//! Dedicated Downloads nav tab (Poster Library + Active Queue sub-page) and Smart Download Modal.
//!
//! Styled in Velvet's monochrome cinema craft: matte dark surfaces, `Stroke::NONE` borderless
//! tonal glass buttons (`rgba(255,255,255,0.03–0.12)`), solid crisp white primary CTA
//! (`#F6F5F3` / `#0d0d10`) matching `Play`, sliding animated monochrome segmented controls,
//! two-pane multi-season modal, `0.97` press scale, `EASE_OUT` bezier, and reduced-motion safety.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Vec2,
};
use velvet_core::cache::available_disk_space_bytes;
use velvet_core::downloads::{
    DownloadKind, DownloadRecord, DownloadStatus, MIN_FREE_SPACE_BYTES, is_hls_url,
};
use velvet_core::models::{EpisodeItem, MediaItem, StreamSource};
use velvet_core::store::PreferredQuality;

use crate::app::{DownloadsView, VelvetApp};
use crate::i18n::tr;
use crate::icons::{Icon, paint_icon};
use crate::motion::{
    DurationToken, EASE_OUT, Spring, animate_exp_bool, ease_out_quint, fade_duration,
    is_reduced_motion, progress, stagger_progress,
};
use crate::theme::{
    BTN_RADIUS, GUTTER_X, HARBOR_WHITE_PILL, HARBOR_WHITE_PILL_TEXT, Palette, Radius, font_bold,
    font_regular, lerp_color, padded_section, paint_elevation_shadow, paint_focus_ring,
    paint_rounded_image, paint_skeleton_rect, paint_vertical_gradient_rounded,
    surface_canvas_color, surface_card_color, surface_scrim_color, truncate_chars, with_alpha,
};

// Monochrome cinema surface tokens
const MODAL_MATTE_BG: Color32 = Color32::from_rgb(16, 16, 20);
const TONAL_REST: Color32 = Color32::from_rgba_premultiplied(8, 8, 8, 8);            // ~0.03
const TONAL_HOVER: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);       // ~0.07
const TONAL_SELECTED: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 24);    // ~0.095
const TONAL_BTN: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);        // ~0.08
const TONAL_BTN_HOVER: Color32 = Color32::from_rgba_premultiplied(36, 36, 36, 36);   // ~0.14
const TRACK_DARK: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);        // ~0.10
const SEG_TRACK_BG: Color32 = Color32::from_rgb(24, 24, 29);
const SEG_THUMB_BG: Color32 = Color32::from_rgb(48, 48, 56);
const SEG_THUMB_TOP_RIM: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
const MODAL_PANE_DIVIDER: Color32 = Color32::from_rgba_premultiplied(14, 14, 14, 14);

// =============================================================================
// 1. PUBLIC TYPES & MODAL STATE
// =============================================================================

/// Retained for compatibility with `VelvetApp::downloads_filter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)]
pub enum DownloadsFilter {
    #[default]
    All,
    Movies,
    Shows,
    Anime,
}

impl DownloadsFilter {
    #[allow(dead_code)]
    pub fn matches_media_type(self, media_type: &str) -> bool {
        match self {
            Self::All => true,
            Self::Movies => media_type.eq_ignore_ascii_case("movie"),
            Self::Shows => media_type.eq_ignore_ascii_case("tv"),
            Self::Anime => media_type.eq_ignore_ascii_case("anime"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatchSourceMode {
    #[default]
    BestAvailable,
    DirectOnly,
    P2pOnly,
}

impl BatchSourceMode {
    fn i18n_key(self) -> &'static str {
        match self {
            Self::BestAvailable => "dl_modal.source_mode_best",
            Self::DirectOnly => "dl_modal.source_mode_direct",
            Self::P2pOnly => "dl_modal.source_mode_p2p",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadModalMode {
    Movie,
    Episode,
    Season,
    AllSeasons,
}

#[derive(Debug, Clone)]
pub struct DownloadChecklistEpisode {
    pub season: u32,
    pub episode: u32,
    pub title: String,
    pub runtime_mins: Option<u32>,
    pub still_url: Option<String>,
    pub already_downloaded: bool,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct DownloadModalState {
    pub mode: DownloadModalMode,
    pub tmdb_id: u64,
    pub imdb_id: Option<String>,
    /// `"movie"`, `"tv"`, or `"anime"`.
    pub media_type: String,
    pub title: String,
    pub year: Option<u32>,
    pub poster_url: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
    pub still_url: Option<String>,
    /// Available stream sources for single Movie / Episode mode.
    pub sources: Vec<StreamSource>,
    pub loading_sources: bool,
    /// Selected quality filter tab (`"ALL"`, `"4K"`, `"1440p"`, `"1080p"`, `"720p"`, `"SD"`).
    pub selected_quality: String,
    /// Selected index into `self.sources` for single-item mode.
    pub selected_source_idx: Option<usize>,
    /// Whether the expandable source list is open in single-item mode.
    pub show_all_sources: bool,
    /// Checklist rows for Season / AllSeasons batch mode.
    pub checklist: Vec<DownloadChecklistEpisode>,
    pub loading_checklist: bool,
    /// Currently browsed season inside the two-pane multi-season modal.
    pub active_season: u32,
    /// Optional `(season_number, display_name, episode_count)` summary for all seasons.
    pub season_list: Vec<(u32, String, usize)>,
    /// Target quality for batch mode (`"default"`, `"4K"`, `"1440p"`, `"1080p"`, `"720p"`).
    pub batch_quality: String,
    pub batch_source_mode: BatchSourceMode,
    /// Cached free bytes on the target download root disk.
    pub free_disk_bytes: Option<u64>,
    pub default_quality_label: String,
    pub opened_at: Instant,
    /// Ignore Enter on the first rendered frame so activating a button doesn't double-submit.
    pub just_opened: bool,
}

impl DownloadModalState {
    pub fn for_movie(
        item: &MediaItem,
        media_type_override: &str,
        imdb_id: Option<String>,
        sources: Vec<StreamSource>,
        default_quality: PreferredQuality,
        free_disk_bytes: Option<u64>,
    ) -> Self {
        let mut state = Self {
            mode: DownloadModalMode::Movie,
            tmdb_id: item.id,
            imdb_id,
            media_type: media_type_override.to_owned(),
            title: item.title.clone(),
            year: parse_year(item.year.as_deref().or(item.release_date.as_deref())),
            poster_url: item.poster_url.clone(),
            season: None,
            episode: None,
            episode_title: None,
            still_url: None,
            sources: Vec::new(),
            loading_sources: sources.is_empty(),
            selected_quality: preferred_quality_chip(default_quality).to_owned(),
            selected_source_idx: None,
            show_all_sources: false,
            checklist: Vec::new(),
            loading_checklist: false,
            active_season: 1,
            season_list: Vec::new(),
            batch_quality: "default".to_owned(),
            batch_source_mode: BatchSourceMode::BestAvailable,
            free_disk_bytes,
            default_quality_label: preferred_quality_short(default_quality).to_owned(),
            opened_at: Instant::now(),
            just_opened: true,
        };
        if !sources.is_empty() {
            state.set_sources(sources, default_quality);
        }
        state
    }

    #[allow(clippy::too_many_arguments)]
    pub fn for_episode(
        item: &MediaItem,
        media_type_override: &str,
        imdb_id: Option<String>,
        season: u32,
        ep: &EpisodeItem,
        sources: Vec<StreamSource>,
        default_quality: PreferredQuality,
        free_disk_bytes: Option<u64>,
    ) -> Self {
        let mut state = Self {
            mode: DownloadModalMode::Episode,
            tmdb_id: item.id,
            imdb_id,
            media_type: media_type_override.to_owned(),
            title: item.title.clone(),
            year: parse_year(item.year.as_deref().or(item.release_date.as_deref())),
            poster_url: item.poster_url.clone(),
            season: Some(season),
            episode: Some(ep.episode_number),
            episode_title: Some(ep.name.clone()),
            still_url: ep.still_url.clone(),
            sources: Vec::new(),
            loading_sources: sources.is_empty(),
            selected_quality: preferred_quality_chip(default_quality).to_owned(),
            selected_source_idx: None,
            show_all_sources: false,
            checklist: Vec::new(),
            loading_checklist: false,
            active_season: 1,
            season_list: Vec::new(),
            batch_quality: "default".to_owned(),
            batch_source_mode: BatchSourceMode::BestAvailable,
            free_disk_bytes,
            default_quality_label: preferred_quality_short(default_quality).to_owned(),
            opened_at: Instant::now(),
            just_opened: true,
        };
        if !sources.is_empty() {
            state.set_sources(sources, default_quality);
        }
        state
    }

    pub fn for_season(
        item: &MediaItem,
        media_type_override: &str,
        imdb_id: Option<String>,
        season: u32,
        episodes: Vec<DownloadChecklistEpisode>,
        default_quality: PreferredQuality,
        free_disk_bytes: Option<u64>,
    ) -> Self {
        let loading = episodes.is_empty();
        Self {
            mode: DownloadModalMode::Season,
            tmdb_id: item.id,
            imdb_id,
            media_type: media_type_override.to_owned(),
            title: item.title.clone(),
            year: parse_year(item.year.as_deref().or(item.release_date.as_deref())),
            poster_url: item.poster_url.clone(),
            season: Some(season),
            episode: None,
            episode_title: None,
            still_url: None,
            sources: Vec::new(),
            loading_sources: false,
            selected_quality: "ALL".to_owned(),
            selected_source_idx: None,
            show_all_sources: false,
            checklist: episodes,
            loading_checklist: loading,
            active_season: season,
            season_list: Vec::new(),
            batch_quality: "default".to_owned(),
            batch_source_mode: BatchSourceMode::BestAvailable,
            free_disk_bytes,
            default_quality_label: preferred_quality_short(default_quality).to_owned(),
            opened_at: Instant::now(),
            just_opened: true,
        }
    }

    #[allow(dead_code)]
    pub fn for_all_seasons(
        item: &MediaItem,
        media_type_override: &str,
        imdb_id: Option<String>,
        episodes: Vec<DownloadChecklistEpisode>,
        default_quality: PreferredQuality,
        free_disk_bytes: Option<u64>,
    ) -> Self {
        let loading = episodes.is_empty();
        let first_season = episodes.first().map(|e| e.season).unwrap_or(1);
        Self {
            mode: DownloadModalMode::AllSeasons,
            tmdb_id: item.id,
            imdb_id,
            media_type: media_type_override.to_owned(),
            title: item.title.clone(),
            year: parse_year(item.year.as_deref().or(item.release_date.as_deref())),
            poster_url: item.poster_url.clone(),
            season: None,
            episode: None,
            episode_title: None,
            still_url: None,
            sources: Vec::new(),
            loading_sources: false,
            selected_quality: "ALL".to_owned(),
            selected_source_idx: None,
            show_all_sources: false,
            checklist: episodes,
            loading_checklist: loading,
            active_season: first_season,
            season_list: Vec::new(),
            batch_quality: "default".to_owned(),
            batch_source_mode: BatchSourceMode::BestAvailable,
            free_disk_bytes,
            default_quality_label: preferred_quality_short(default_quality).to_owned(),
            opened_at: Instant::now(),
            just_opened: true,
        }
    }

    pub fn set_sources(&mut self, sources: Vec<StreamSource>, default_quality: PreferredQuality) {
        self.sources = sources;
        self.loading_sources = false;
        self.default_quality_label = preferred_quality_short(default_quality).to_owned();
        let best_idx = pick_best_downloadable_source(&self.sources, default_quality);
        self.selected_source_idx = best_idx;
        if let Some(idx) = best_idx
            && let Some(src) = self.sources.get(idx)
        {
            self.selected_quality = normalize_quality_label(&src.quality).to_owned();
        } else if !self.sources.is_empty() {
            self.selected_quality = "ALL".to_owned();
        }
    }

    pub fn is_batch_mode(&self) -> bool {
        matches!(self.mode, DownloadModalMode::Season | DownloadModalMode::AllSeasons)
    }

    pub fn selected_source(&self) -> Option<&StreamSource> {
        let idx = self.selected_source_idx?;
        let src = self.sources.get(idx)?;
        if is_source_hls(src) {
            None
        } else {
            Some(src)
        }
    }

    pub fn selected_episode_count(&self) -> usize {
        self.checklist
            .iter()
            .filter(|e| !e.already_downloaded && e.selected)
            .count()
    }

    /// Merges newly fetched season episodes without clobbering user selections on already-loaded seasons.
    pub fn merge_checklist_episodes(&mut self, episodes: Vec<DownloadChecklistEpisode>) {
        let existing_seasons: HashSet<u32> = self.checklist.iter().map(|e| e.season).collect();
        for ep in episodes {
            if !existing_seasons.contains(&ep.season) {
                self.checklist.push(ep);
            }
        }
        self.checklist.sort_by_key(|e| (e.season, e.episode));
        self.loading_checklist = false;
        if !self.checklist.iter().any(|e| e.season == self.active_season)
            && let Some(first) = self.checklist.first()
        {
            self.active_season = first.season;
        }
    }

    pub fn select_all_available(&mut self) {
        for ep in &mut self.checklist {
            if !ep.already_downloaded {
                ep.selected = true;
            }
        }
    }

    pub fn deselect_all(&mut self) {
        for ep in &mut self.checklist {
            ep.selected = false;
        }
    }

    pub fn select_season_available(&mut self, season: u32) {
        for ep in &mut self.checklist {
            if ep.season == season && !ep.already_downloaded {
                ep.selected = true;
            }
        }
    }

    pub fn deselect_season(&mut self, season: u32) {
        for ep in &mut self.checklist {
            if ep.season == season {
                ep.selected = false;
            }
        }
    }

    fn episode_est_bytes(&self, runtime_mins: Option<u32>) -> u64 {
        let quality = if self.batch_quality == "default" {
            self.default_quality_label.as_str()
        } else {
            self.batch_quality.as_str()
        };
        let gb_per_45m: f64 = match normalize_quality_label(quality) {
            "4K" => 3.6,
            "1440p" => 2.2,
            "720p" => 0.85,
            "SD" => 0.45,
            _ => 1.5,
        };
        let mins = f64::from(runtime_mins.unwrap_or(45).max(15));
        (gb_per_45m * (mins / 45.0) * 1_073_741_824.0).round() as u64
    }

    pub fn estimated_bytes(&self) -> Option<u64> {
        if self.is_batch_mode() {
            let total: u64 = self
                .checklist
                .iter()
                .filter(|e| !e.already_downloaded && e.selected)
                .map(|e| self.episode_est_bytes(e.runtime_mins))
                .sum();
            (total > 0).then_some(total)
        } else {
            self.selected_source().and_then(|s| s.size_bytes)
        }
    }

    pub fn is_disk_blocked(&self) -> bool {
        let Some(free) = self.free_disk_bytes else {
            return false;
        };
        if free < MIN_FREE_SPACE_BYTES {
            return true;
        }
        if let Some(est) = self.estimated_bytes() {
            return free.saturating_sub(est) < MIN_FREE_SPACE_BYTES;
        }
        false
    }

    pub fn can_confirm(&self) -> bool {
        if self.is_disk_blocked() {
            return false;
        }
        if self.is_batch_mode() {
            !self.loading_checklist && self.selected_episode_count() > 0
        } else {
            !self.loading_sources && self.selected_source().is_some()
        }
    }

    pub fn resolved_batch_quality(&self) -> &str {
        if self.batch_quality == "default" {
            self.default_quality_label.as_str()
        } else {
            self.batch_quality.as_str()
        }
    }
}

// =============================================================================
// 2. SOURCE CLASSIFICATION & FORMATTING HELPERS
// =============================================================================

pub fn is_source_hls(source: &StreamSource) -> bool {
    source.direct_url.as_deref().is_some_and(is_hls_url)
}

pub fn source_download_kind(source: &StreamSource) -> DownloadKind {
    if source.is_debrid_cached || source.debrid_provider.is_some() {
        DownloadKind::Debrid
    } else if source.direct_url.is_some() || source.is_http_cdn {
        DownloadKind::Http
    } else {
        DownloadKind::P2p
    }
}

fn is_source_downloadable(source: &StreamSource) -> bool {
    if is_source_hls(source) {
        return false;
    }
    let has_direct = source
        .direct_url
        .as_deref()
        .is_some_and(|u| !u.trim().is_empty());
    let has_hash = !source.info_hash.trim().is_empty();
    has_direct || has_hash
}

fn normalize_quality_label(raw: &str) -> &'static str {
    let up = raw.trim().to_ascii_uppercase();
    if up.contains("4K") || up.contains("2160") || up.contains("UHD") {
        "4K"
    } else if up.contains("1440") || up.contains("2K") || up.contains("QHD") {
        "1440p"
    } else if up.contains("1080") || up.contains("FHD") {
        "1080p"
    } else if up.contains("720") || up == "HD" {
        "720p"
    } else if up.contains("480") || up.contains("360") || up.contains("SD") {
        "SD"
    } else {
        "1080p"
    }
}

fn quality_rank(q: &str) -> i32 {
    match normalize_quality_label(q) {
        "4K" => 4,
        "1440p" => 3,
        "1080p" => 2,
        "720p" => 1,
        _ => 0,
    }
}

fn preferred_quality_short(q: PreferredQuality) -> &'static str {
    match q {
        PreferredQuality::Uhd4k => "4K",
        PreferredQuality::Qhd1440p => "1440p",
        PreferredQuality::Fhd1080p | PreferredQuality::Auto => "1080p",
        PreferredQuality::Hd720p => "720p",
    }
}

fn preferred_quality_chip(q: PreferredQuality) -> &'static str {
    match q {
        PreferredQuality::Auto => "ALL",
        PreferredQuality::Uhd4k => "4K",
        PreferredQuality::Qhd1440p => "1440p",
        PreferredQuality::Fhd1080p => "1080p",
        PreferredQuality::Hd720p => "720p",
    }
}

pub fn pick_best_downloadable_source(
    sources: &[StreamSource],
    default_quality: PreferredQuality,
) -> Option<usize> {
    let target_rank = match default_quality {
        PreferredQuality::Auto => None,
        other => Some(quality_rank(preferred_quality_short(other))),
    };

    sources
        .iter()
        .enumerate()
        .filter(|(_, s)| is_source_downloadable(s))
        .min_by_key(|(_, s)| {
            let q_dist = target_rank
                .map(|tr| (quality_rank(&s.quality) - tr).abs())
                .unwrap_or(0);
            let pool_prio = match source_download_kind(s) {
                DownloadKind::Http => 0,
                DownloadKind::Debrid => 1,
                DownloadKind::P2p => 2,
            };
            let unhealthy_p2p =
                i32::from(source_download_kind(s) == DownloadKind::P2p && s.seeders == 0);
            (
                q_dist,
                unhealthy_p2p,
                pool_prio,
                std::cmp::Reverse(s.score),
                std::cmp::Reverse(s.seeders),
            )
        })
        .map(|(i, _)| i)
}

fn parse_year(raw: Option<&str>) -> Option<u32> {
    let s = raw?.trim();
    if s.len() >= 4 {
        s[..4].parse::<u32>().ok()
    } else {
        None
    }
}

fn format_gb(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 10.0 {
        format!("{gb:.1}")
    } else {
        format!("{gb:.2}")
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn format_speed(bps: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const KB: f64 = 1024.0;
    let b = bps as f64;
    if b >= MB {
        format!("{:.1} MB/s", b / MB)
    } else if b >= KB {
        format!("{:.0} KB/s", b / KB)
    } else {
        format!("{bps} B/s")
    }
}

fn format_eta(secs: u64) -> String {
    if secs >= 3600 {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        format!("{h}h {m}m")
    } else if secs >= 60 {
        let m = secs / 60;
        let s = secs % 60;
        format!("{m}m {s:02}s")
    } else {
        format!("{secs}s")
    }
}

fn source_kind_label<'a>(lang: &str, kind: DownloadKind) -> &'a str {
    match kind {
        DownloadKind::Http => tr(lang, "downloads.source_cdn"),
        DownloadKind::Debrid => tr(lang, "downloads.source_debrid"),
        DownloadKind::P2p => tr(lang, "downloads.source_p2p"),
    }
}

fn status_label<'a>(lang: &str, status: DownloadStatus) -> &'a str {
    match status {
        DownloadStatus::Queued => tr(lang, "downloads.status_queued"),
        DownloadStatus::Downloading => tr(lang, "downloads.status_downloading"),
        DownloadStatus::Paused => tr(lang, "downloads.status_paused"),
        DownloadStatus::Completed => tr(lang, "downloads.status_completed"),
        DownloadStatus::Failed => tr(lang, "downloads.status_failed"),
    }
}

fn dedup_library_entries(downloads: &[DownloadRecord]) -> Vec<LibraryEntry> {
    let mut seen: HashSet<(bool, u64)> = HashSet::new();
    let mut out = Vec::new();
    for rec in downloads
        .iter()
        .filter(|r| r.status == DownloadStatus::Completed)
    {
        let is_movie = rec.media_type.eq_ignore_ascii_case("movie");
        if !seen.insert((is_movie, rec.tmdb_id)) {
            continue;
        }
        out.push(LibraryEntry {
            tmdb_id: rec.tmdb_id,
            is_movie,
            title: rec.title.clone(),
            local_poster_path: rec.poster_path.clone(),
            file_missing: rec.file_missing,
        });
    }
    out
}

#[derive(Debug, Clone)]
struct LibraryEntry {
    tmdb_id: u64,
    is_movie: bool,
    title: String,
    local_poster_path: Option<String>,
    file_missing: bool,
}

// =============================================================================
// 3. LOCAL THUMBNAIL & DISK-SPACE CACHES (ZERO UI-THREAD I/O)
// =============================================================================

struct LocalThumbEntry {
    handle: TextureHandle,
    loaded_at: Instant,
    settled: bool,
}

struct LocalThumbCache {
    textures: HashMap<String, LocalThumbEntry>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<(String, Option<egui::ColorImage>)>,
    rx: Receiver<(String, Option<egui::ColorImage>)>,
}

impl LocalThumbCache {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            textures: HashMap::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut loaded_any = false;
        while let Ok((path, img_opt)) = self.rx.try_recv() {
            self.in_flight.remove(&path);
            if let Some(img) = img_opt {
                let handle =
                    ctx.load_texture(format!("dl_thumb::{path}"), img, TextureOptions::LINEAR);
                self.textures.insert(
                    path,
                    LocalThumbEntry {
                        handle,
                        loaded_at: Instant::now(),
                        settled: false,
                    },
                );
                loaded_any = true;
            } else {
                self.failed.insert(path);
            }
        }
        if loaded_any {
            ctx.request_repaint();
        }
    }

    fn get_or_load(
        &mut self,
        ctx: &egui::Context,
        path: &str,
    ) -> Option<(egui::TextureId, Vec2, f32)> {
        if path.trim().is_empty() {
            return None;
        }
        if let Some(entry) = self.textures.get_mut(path) {
            let size = entry.handle.size_vec2();
            if entry.settled {
                return Some((entry.handle.id(), size, 1.0));
            }
            let fade_secs = if is_reduced_motion(ctx) {
                DurationToken::IMAGE_FADE_REDUCED
            } else {
                DurationToken::IMAGE_FADE
            };
            let p = progress(entry.loaded_at.elapsed().as_secs_f32(), fade_secs);
            if p >= 1.0 {
                entry.settled = true;
                return Some((entry.handle.id(), size, 1.0));
            }
            ctx.request_repaint();
            return Some((entry.handle.id(), size, EASE_OUT.sample(p)));
        }

        if !self.in_flight.contains(path) && !self.failed.contains(path) {
            self.in_flight.insert(path.to_owned());
            let path_owned = path.to_owned();
            let tx = self.tx.clone();
            let ctx_clone = ctx.clone();
            std::thread::spawn(move || {
                let decoded = image::open(&path_owned).ok().map(|img| {
                    let img = if img.width() > 500 {
                        img.thumbnail(500, 750)
                    } else {
                        img
                    };
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
                });
                let _ = tx.send((path_owned, decoded));
                ctx_clone.request_repaint();
            });
        }
        None
    }
}

fn local_thumb_cache() -> &'static Mutex<LocalThumbCache> {
    static CACHE: OnceLock<Mutex<LocalThumbCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(LocalThumbCache::new()))
}

fn cached_free_disk_bytes(ctx: &egui::Context, root: &Path) -> Option<u64> {
    let key = egui::Id::new("downloads_free_disk_cache");
    let now = Instant::now();
    let cached: Option<(PathBuf, Option<u64>, Instant)> = ctx.data(|d| d.get_temp(key));
    if let Some((cached_root, bytes, at)) = cached
        && cached_root == root
        && now.duration_since(at) < Duration::from_secs(3)
    {
        return bytes;
    }
    let bytes = available_disk_space_bytes(root).ok();
    ctx.data_mut(|d| d.insert_temp(key, (root.to_path_buf(), bytes, now)));
    bytes
}

// =============================================================================
// 4. CRISP GEOMETRIC MINI-ICONS
// =============================================================================

fn paint_folder_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let sw = (rect.height() * 0.11).clamp(1.2, 2.0);
    let stroke = Stroke::new(sw, color);
    let l = rect.left() + rect.width() * 0.10;
    let r = rect.right() - rect.width() * 0.10;
    let t = rect.top() + rect.height() * 0.22;
    let b = rect.bottom() - rect.height() * 0.18;
    let tab_x = l + (r - l) * 0.40;
    let tab_y = t + (b - t) * 0.24;
    let pts = vec![
        Pos2::new(l, b),
        Pos2::new(l, t),
        Pos2::new(tab_x - 2.0, t),
        Pos2::new(tab_x + 1.5, tab_y),
        Pos2::new(r, tab_y),
        Pos2::new(r, b),
        Pos2::new(l, b),
    ];
    painter.add(egui::Shape::line(pts, stroke));
}

fn paint_download_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let sw = (s * 0.115).clamp(1.4, 2.2);
    let stroke = Stroke::new(sw, color);
    let top_y = c.y - s * 0.34;
    let tip_y = c.y + s * 0.12;
    let arm = s * 0.22;
    painter.line_segment([Pos2::new(c.x, top_y), Pos2::new(c.x, tip_y)], stroke);
    painter.line_segment(
        [Pos2::new(c.x - arm, tip_y - arm * 0.9), Pos2::new(c.x, tip_y)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x + arm, tip_y - arm * 0.9), Pos2::new(c.x, tip_y)],
        stroke,
    );
    let tray_y = c.y + s * 0.33;
    let tw = s * 0.34;
    painter.line_segment(
        [Pos2::new(c.x - tw, tray_y), Pos2::new(c.x + tw, tray_y)],
        stroke,
    );
}

fn paint_warning_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let sw = (s * 0.11).clamp(1.3, 2.0);
    let stroke = Stroke::new(sw, color);
    let pts = vec![
        Pos2::new(c.x, c.y - s * 0.38),
        Pos2::new(c.x + s * 0.40, c.y + s * 0.32),
        Pos2::new(c.x - s * 0.40, c.y + s * 0.32),
        Pos2::new(c.x, c.y - s * 0.38),
    ];
    painter.add(egui::Shape::line(pts, stroke));
    painter.line_segment(
        [Pos2::new(c.x, c.y - s * 0.12), Pos2::new(c.x, c.y + s * 0.08)],
        stroke,
    );
    painter.circle_filled(Pos2::new(c.x, c.y + s * 0.21), (sw * 0.58).max(1.0), color);
}

// =============================================================================
// 5. MONOCHROME BORDERLESS CONTROLS (Stroke::NONE, 0.97 PRESS, REDUCED MOTION)
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn tonal_button(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
    icon: Option<Icon>,
    bg: Color32,
    bg_hover: Color32,
    fg: Color32,
    height: f32,
    font_size: f32,
    bold: bool,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let font = if bold {
        font_bold(font_size)
    } else {
        font_regular(font_size)
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, fg);
    let icon_sz = (font_size + 1.0).clamp(12.0, 16.0);
    let icon_gap = if icon.is_some() && !label.is_empty() { 7.0 } else { 0.0 };
    let content_w = galley.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };
    let pad_x = if label.is_empty() { 10.0 } else { 16.0 };
    let size = Vec2::new((content_w + pad_x * 2.0).max(height), height);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let scale = if is_reduced_motion(&ctx) {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let cr = CornerRadius::same(BTN_RADIUS as u8);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, cr, lerp_color(bg, bg_hover, hover_e));

    let mut x = draw_rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(
            Pos2::new(x + icon_sz * 0.5, draw_rect.center().y),
            Vec2::splat(icon_sz * scale),
        );
        paint_icon(painter, ic_rect, ic, fg);
        x += icon_sz + icon_gap;
    }
    if !label.is_empty() {
        let pos = Pos2::new(x, draw_rect.center().y - galley.size().y * 0.5);
        painter.galley(pos, galley, fg);
    }
    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn folder_tonal_button(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let fg = Palette::INK;
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(12.5), fg);
    let icon_sz = 14.0_f32;
    let icon_gap = 7.0_f32;
    let content_w = icon_sz + icon_gap + galley.size().x;
    let size = Vec2::new(content_w + 30.0, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let scale = if is_reduced_motion(&ctx) {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let cr = CornerRadius::same(BTN_RADIUS as u8);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, cr, lerp_color(TONAL_BTN, TONAL_BTN_HOVER, hover_e));
    let start_x = draw_rect.center().x - content_w * 0.5;
    let ic_rect = Rect::from_center_size(
        Pos2::new(start_x + icon_sz * 0.5, draw_rect.center().y),
        Vec2::splat(icon_sz * scale),
    );
    paint_folder_icon(painter, ic_rect, fg);
    painter.galley(
        Pos2::new(
            start_x + icon_sz + icon_gap,
            draw_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Sliding animated monochrome segmented control (critically damped `Spring` thumb).
fn sliding_segmented_control<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    options: &[(T, &str)],
    selected: T,
    font_size: f32,
    height: f32,
) -> Option<T> {
    if options.is_empty() {
        return None;
    }
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(id_salt);

    let pad = 3.0_f32;
    let inner_h = (height - pad * 2.0).max(20.0);
    let item_pad_x = 13.0_f32;

    // Pre-measure every segment width using bold metrics so text never shifts width on selection.
    let mut widths: Vec<f32> = Vec::with_capacity(options.len());
    let mut total_w = pad * 2.0;
    let mut selected_idx = 0usize;
    for (idx, (val, label)) in options.iter().enumerate() {
        let g = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), font_bold(font_size), Palette::INK);
        let w = (g.size().x + item_pad_x * 2.0).max(40.0);
        widths.push(w);
        total_w += w;
        if *val == selected {
            selected_idx = idx;
        }
    }

    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), egui::Sense::hover());
    ui.painter()
        .rect_filled(track_rect, CornerRadius::same(10), SEG_TRACK_BG);

    // Compute segment rects & target thumb rect.
    let mut seg_rects: Vec<Rect> = Vec::with_capacity(options.len());
    let mut cur_x = track_rect.left() + pad;
    for w in &widths {
        seg_rects.push(Rect::from_min_size(
            Pos2::new(cur_x, track_rect.top() + pad),
            Vec2::new(*w, inner_h),
        ));
        cur_x += *w;
    }
    let target = seg_rects[selected_idx];

    // Spring-animated thumb position & width (snaps immediately under reduced motion).
    let tx_id = id.with("thumb_x");
    let tw_id = id.with("thumb_w");
    let mut sp_x = ctx
        .data(|d| d.get_temp::<Spring>(tx_id))
        .unwrap_or_else(|| Spring::snappy(target.left()));
    let mut sp_w = ctx
        .data(|d| d.get_temp::<Spring>(tw_id))
        .unwrap_or_else(|| Spring::snappy(target.width()));
    sp_x.target = target.left();
    sp_w.target = target.width();
    let moving_x = sp_x.step_with_motion(dt, reduced);
    let moving_w = sp_w.step_with_motion(dt, reduced);
    if moving_x || moving_w {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| {
        d.insert_temp(tx_id, sp_x);
        d.insert_temp(tw_id, sp_w);
    });

    let thumb_rect = Rect::from_min_size(
        Pos2::new(sp_x.value, target.top()),
        Vec2::new(sp_w.value.max(12.0), inner_h),
    );
    let painter = ui.painter();
    painter.rect_filled(thumb_rect, CornerRadius::same(7), SEG_THUMB_BG);
    // Subtle 1px top highlight sheen for raised monochrome tactile depth.
    painter.line_segment(
        [
            Pos2::new(thumb_rect.left() + 6.0, thumb_rect.top() + 0.5),
            Pos2::new(thumb_rect.right() - 6.0, thumb_rect.top() + 0.5),
        ],
        Stroke::new(1.0_f32, SEG_THUMB_TOP_RIM),
    );

    let mut clicked = None;
    for (idx, (val, label)) in options.iter().enumerate() {
        let seg_rect = seg_rects[idx];
        let seg_id = id.with(("seg", idx));
        let resp = ui.interact(seg_rect, seg_id, egui::Sense::click());
        let hovered = resp.hovered();
        let active = *val == selected;
        let hov_e = animate_exp_bool(&ctx, seg_id.with("h"), hovered, 18.0, 14.0, dt);
        let fg = if active {
            Palette::INK
        } else {
            lerp_color(
                Color32::from_rgba_unmultiplied(255, 255, 255, 145),
                Color32::from_rgba_unmultiplied(255, 255, 255, 225),
                hov_e,
            )
        };
        let font = if active {
            font_bold(font_size)
        } else {
            font_regular(font_size)
        };
        let galley = ui.painter().layout_no_wrap((*label).to_owned(), font, fg);
        ui.painter().galley(
            Pos2::new(
                seg_rect.center().x - galley.size().x * 0.5,
                seg_rect.center().y - galley.size().y * 0.5,
            ),
            galley,
            fg,
        );
        if resp.has_focus() {
            paint_focus_ring(ui.painter(), seg_rect, 7.0, HARBOR_WHITE_PILL);
        }
        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !active {
            clicked = Some(*val);
        }
    }
    clicked
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TriState {
    Empty,
    Partial,
    Checked,
}

fn tri_state_checkbox(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    state: TriState,
) -> bool {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let filled = state != TriState::Empty;
    let fill_t = if is_reduced_motion(&ctx) {
        if filled { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("t"), filled, 26.0, 20.0, dt)
    };
    let rest_bg = if resp.hovered() {
        TONAL_BTN_HOVER
    } else {
        TONAL_BTN
    };
    let bg = lerp_color(rest_bg, HARBOR_WHITE_PILL, fill_t);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    if state == TriState::Checked && fill_t > 0.15 {
        let icon_rect = Rect::from_center_size(
            rect.center(),
            rect.size() * (0.55 + 0.15 * fill_t),
        );
        paint_icon(
            painter,
            icon_rect,
            Icon::Check,
            with_alpha(HARBOR_WHITE_PILL_TEXT, fill_t),
        );
    } else if state == TriState::Partial && fill_t > 0.15 {
        let hw = 4.0 * fill_t;
        painter.line_segment(
            [
                Pos2::new(rect.center().x - hw, rect.center().y),
                Pos2::new(rect.center().x + hw, rect.center().y),
            ],
            Stroke::new(2.0_f32, with_alpha(HARBOR_WHITE_PILL_TEXT, fill_t)),
        );
    }
    resp.clicked()
}

fn minimal_checkbox(ui: &mut egui::Ui, id_salt: impl std::hash::Hash, checked: &mut bool) -> bool {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let changed = resp.clicked();
    if changed {
        *checked = !*checked;
    }
    let check_t = if is_reduced_motion(&ctx) {
        if *checked { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("c"), *checked, 28.0, 22.0, dt)
    };
    let rest_bg = if resp.hovered() {
        TONAL_BTN_HOVER
    } else {
        TONAL_BTN
    };
    let bg = lerp_color(rest_bg, HARBOR_WHITE_PILL, check_t);
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    if check_t > 0.1 {
        let ic_rect = Rect::from_center_size(
            rect.center(),
            rect.size() * (0.50 + 0.20 * check_t),
        );
        paint_icon(
            painter,
            ic_rect,
            Icon::Check,
            with_alpha(HARBOR_WHITE_PILL_TEXT, check_t),
        );
    }
    changed
}

#[allow(clippy::too_many_arguments)]
fn draw_thumb(
    ui: &egui::Ui,
    rect: Rect,
    local_path: Option<&str>,
    fallback_url: Option<&str>,
    images: Option<&mut crate::images::ImageCache>,
    fallback_title: &str,
    radius: u8,
    card_bg: Color32,
) {
    let painter = ui.painter();
    let cr = CornerRadius::same(radius);
    painter.rect_filled(rect, cr, card_bg);
    if let Some(p) = local_path
        && let Ok(mut cache) = local_thumb_cache().lock()
        && let Some((tex_id, img_size, alpha)) = cache.get_or_load(ui.ctx(), p)
    {
        let uv = crate::images::cover_uv(img_size, rect.size());
        let tint = Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
        paint_rounded_image(ui, rect, tex_id, uv, cr, tint);
        return;
    }
    if let Some(url) = fallback_url
        && let Some(imgs) = images
        && let Some((tex_id, img_size, alpha)) = imgs.get_or_load(ui.ctx(), url)
    {
        let uv = crate::images::cover_uv(img_size, rect.size());
        let tint = Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0).round() as u8);
        paint_rounded_image(ui, rect, tex_id, uv, cr, tint);
        return;
    }
    let initial = fallback_title
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "V".to_owned());
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        font_bold((rect.height() * 0.28).clamp(14.0, 32.0)),
        Palette::INK_MUTED,
    );
}

// =============================================================================
// 6. DOWNLOADS TAB (POSTER LIBRARY + ACTIVE QUEUE SUB-PAGE)
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum TabAction {
    OpenQueue,
    BackToLibrary,
    OpenFolder,
    ResumeAll,
    PauseAll,
    Pause(String),
    Resume(String),
    Retry(String),
    Cancel(String),
    OpenDetail { tmdb_id: u64, is_movie: bool },
}

struct TabViewProps<'a> {
    lang: &'a str,
    theme_key: &'a str,
    downloads: &'a [DownloadRecord],
    free_disk_bytes: Option<u64>,
}

pub fn render_downloads_tab(app: &mut VelvetApp, ui: &mut egui::Ui, dt: f32) {
    let ctx = ui.ctx().clone();
    if let Ok(mut cache) = local_thumb_cache().lock() {
        cache.poll(&ctx);
    }

    let root = crate::storage::effective_download_root(&app.settings_page.harbor);
    let free_disk_bytes = cached_free_disk_bytes(&ctx, &root);
    let lang = app.app_language().to_owned();
    let theme_key = app.surface_theme_key().to_owned();
    let view = app.downloads_view;

    let library_items = if view == DownloadsView::Library {
        app.offline_library_items()
    } else {
        Vec::new()
    };

    let queue_fallback_urls: HashMap<String, String> = if view == DownloadsView::Queue {
        app.downloads
            .iter()
            .filter(|r| r.status != DownloadStatus::Completed)
            .filter_map(|r| {
                let (poster, backdrop) = app.resolve_media_artwork_for_id(
                    &r.media_type,
                    r.tmdb_id,
                    r.poster_path.as_deref(),
                    r.still_path.as_deref(),
                );
                poster.or(backdrop).map(|u| (r.id.clone(), u))
            })
            .collect()
    } else {
        HashMap::new()
    };

    let actions = {
        let downloads_snap = app.downloads.clone();
        let props = TabViewProps {
            lang: &lang,
            theme_key: &theme_key,
            downloads: &downloads_snap,
            free_disk_bytes,
        };
        match view {
            DownloadsView::Library => {
                render_downloads_library_view(app, ui, &props, &library_items, dt)
            }
            DownloadsView::Queue => render_downloads_queue_view(
                ui,
                &props,
                Some((&mut app.images, &queue_fallback_urls)),
            ),
        }
    };

    for act in actions {
        match act {
            TabAction::OpenQueue => app.downloads_view = DownloadsView::Queue,
            TabAction::BackToLibrary => app.downloads_view = DownloadsView::Library,
            TabAction::OpenFolder => app.open_download_folder(),
            TabAction::ResumeAll => app.resume_all_downloads(),
            TabAction::PauseAll => app.pause_all_downloads(),
            TabAction::Pause(id) => app.pause_download(&id),
            TabAction::Resume(id) => app.resume_download(&id),
            TabAction::Retry(id) => app.retry_download(&id),
            TabAction::Cancel(id) => app.delete_download(&id, true),
            TabAction::OpenDetail { tmdb_id, is_movie } => {
                let target_type = if is_movie { "movie" } else { "tv" };
                if let Some(item) = library_items
                    .iter()
                    .find(|i| i.id == tmdb_id && (i.media_type == "movie") == is_movie)
                    .cloned()
                    .or_else(|| {
                        app.downloads
                            .iter()
                            .find(|r| {
                                r.tmdb_id == tmdb_id
                                    && r.media_type.eq_ignore_ascii_case("movie") == is_movie
                            })
                            .map(|r| MediaItem {
                                id: r.tmdb_id,
                                media_type: target_type.to_owned(),
                                title: r.title.clone(),
                                overview: String::new(),
                                poster_url: None,
                                backdrop_url: None,
                                release_date: r.year.map(|y| format!("{y}-01-01")),
                                year: r.year.map(|y| y.to_string()),
                                rating: 0.0,
                                vote_count: 0,
                                genre_ids: if r.media_type.eq_ignore_ascii_case("anime") {
                                    vec![16]
                                } else {
                                    vec![]
                                },
                                certification: None,
                                imdb_rating: None,
                                imdb_votes: None,
                            })
                    })
                {
                    app.open_downloaded_detail(item, &ctx);
                }
            }
        }
    }
}

fn render_downloads_library_view(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    props: &TabViewProps<'_>,
    library_items: &[MediaItem],
    dt: f32,
) -> Vec<TabAction> {
    let mut actions = Vec::new();
    let lang = props.lang;
    let active_count = props
        .downloads
        .iter()
        .filter(|r| r.status != DownloadStatus::Completed)
        .count();
    let total_downloaded_bytes: u64 = props
        .downloads
        .iter()
        .filter(|r| r.status == DownloadStatus::Completed && !r.file_missing)
        .map(|r| r.total_bytes.unwrap_or(r.downloaded_bytes))
        .sum();

    let portrait = crate::theme::is_android_portrait(ui.ctx());
    let gutter = if portrait { 16.0 } else { GUTTER_X };

    if portrait {
        ui.add_space(10.0);
    }

    // ── Header Bar ──────────────────────────────────────────────────────────
    padded_section(ui, gutter, |ui, avail_w| {
        ui.horizontal(|ui| {
            ui.set_min_width(avail_w.max(if portrait { 260.0 } else { 320.0 }));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                if !portrait {
                    ui.label(
                        egui::RichText::new(tr(lang, "downloads.title"))
                            .font(font_bold(26.0))
                            .color(Palette::INK),
                    );
                }
                let mut summary = format!(
                    "{} {}",
                    format_gb(total_downloaded_bytes),
                    tr(lang, "downloads.gb_downloaded")
                );
                if let Some(free) = props.free_disk_bytes {
                    summary.push_str(&format!(
                        "  ·  {} {}",
                        format_gb(free),
                        tr(lang, "downloads.gb_free")
                    ));
                }
                ui.label(
                    egui::RichText::new(summary)
                        .font(font_regular(if portrait { 12.5 } else { 13.0 }))
                        .color(Palette::INK_MUTED),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;

                #[cfg(not(target_os = "android"))]
                if folder_tonal_button(
                    ui,
                    "dl_hdr_open_folder",
                    tr(lang, "downloads.open_folder"),
                )
                .clicked()
                {
                    actions.push(TabAction::OpenFolder);
                }

                // Queue button sits to the LEFT of Open folder (subtle inline count, zero red bubble)
                let queue_label = if active_count > 0 {
                    format!("{}  {active_count}", tr(lang, "downloads.queue_btn"))
                } else {
                    tr(lang, "downloads.queue_btn").to_owned()
                };
                if tonal_button(
                    ui,
                    "dl_hdr_queue_btn",
                    &queue_label,
                    None,
                    TONAL_BTN,
                    TONAL_BTN_HOVER,
                    Palette::INK,
                    if portrait { 32.0 } else { 34.0 },
                    if portrait { 12.0 } else { 12.5 },
                    true,
                )
                .clicked()
                {
                    actions.push(TabAction::OpenQueue);
                }
            });
        });
    });

    ui.add_space(if portrait { 16.0 } else { 22.0 });

    // ── Completed Poster Grid (1:1 parity with My List) ─────────────────────
    let entries = dedup_library_entries(props.downloads);
    if entries.is_empty() {
        render_library_empty_state(ui, lang);
        ui.add_space(48.0);
        return actions;
    }

    let canvas_bg = surface_canvas_color(props.theme_key);
    let card_bg = surface_card_color(props.theme_key);
    let tab_elapsed = app.nav_tab_changed_at.elapsed().as_secs_f32();

    padded_section(ui, gutter, |ui, avail_w| {
        // Exact `ui/home.rs::render_poster_grid` metrics (3-up compact grid in portrait)
        let (cols, gap) = if portrait {
            (3usize, 8.0_f32)
        } else {
            let min_card_w = 172.0_f32;
            let gap = 16.0_f32;
            let cols = ((avail_w + gap) / (min_card_w + gap)).floor().max(2.0) as usize;
            (cols, gap)
        };
        let card_w = (avail_w - gap * (cols as f32 - 1.0)) / cols as f32;
        let row_h = card_w * 1.5;

        for (row_idx, chunk) in entries.chunks(cols).enumerate() {
            let row_cull = Rect::from_min_size(ui.cursor().min, Vec2::new(avail_w, row_h));
            if !ui.is_rect_visible(row_cull.expand2(Vec2::new(0.0, 240.0))) {
                ui.allocate_exact_size(Vec2::new(avail_w, row_h), egui::Sense::hover());
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (col_idx, entry) in chunk.iter().enumerate() {
                        let online_url = library_items
                            .iter()
                            .find(|i| {
                                i.id == entry.tmdb_id
                                    && (i.media_type == "movie") == entry.is_movie
                            })
                            .and_then(|i| i.poster_url.as_deref());
                        if render_library_poster_card(
                            app,
                            ui,
                            entry,
                            online_url,
                            Vec2::new(card_w, row_h),
                            row_idx * cols + col_idx,
                            tab_elapsed,
                            dt,
                            canvas_bg,
                            card_bg,
                            lang,
                        ) {
                            actions.push(TabAction::OpenDetail {
                                tmdb_id: entry.tmdb_id,
                                is_movie: entry.is_movie,
                            });
                        }
                    }
                });
            }
            ui.add_space(18.0);
        }
    });

    ui.add_space(48.0);
    actions
}

#[allow(clippy::too_many_arguments)]
fn render_library_poster_card(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    entry: &LibraryEntry,
    fallback_poster_url: Option<&str>,
    size: Vec2,
    stagger_idx: usize,
    tab_elapsed: f32,
    dt: f32,
    canvas_bg: Color32,
    card_bg: Color32,
    lang: &str,
) -> bool {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(format!(
        "dl_lib_poster_{}_{}",
        if entry.is_movie { "m" } else { "s" },
        entry.tmdb_id
    ));
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if !ui.is_rect_visible(rect.expand(160.0)) && !response.hovered() {
        return false;
    }

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    let enter_dur = fade_duration(0.24, reduced);
    let enter_p = if reduced {
        progress(tab_elapsed, enter_dur)
    } else {
        stagger_progress(tab_elapsed, stagger_idx, 0.035, enter_dur)
    };
    if enter_p < 1.0 {
        ctx.request_repaint();
    }
    let enter_e = ease_out_quint(enter_p);
    let enter_y = if reduced { 0.0 } else { (1.0 - enter_e) * 10.0 };

    let spring_id = id.with("hover_spring");
    let mut hover_sp = ctx.data_mut(|d| {
        d.get_temp::<Spring>(spring_id)
            .unwrap_or_else(|| Spring::snappy(0.0))
    });
    hover_sp.target = if hovered { 1.0 } else { 0.0 };
    if hover_sp.step_with_motion(dt, reduced) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(spring_id, hover_sp));
    let hover_v = hover_sp.value.clamp(0.0, 1.05);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);

    let scale = if reduced {
        1.0
    } else {
        (1.0 + 0.03 * hover_v) * (1.0 - 0.03 * press_e)
    };
    let lift_y = if reduced { 0.0 } else { -3.0 * hover_v + enter_y };
    let draw_rect = Rect::from_center_size(
        rect.center() + Vec2::new(0.0, lift_y),
        rect.size() * scale,
    );

    let h_clamped = hover_v.clamp(0.0, 1.0);
    if h_clamped > 0.02 {
        paint_elevation_shadow(ui.painter(), draw_rect, Radius::CARD, h_clamped * enter_e * 0.65);
    }

    // Prefer local `.velvet-meta/` poster offline, falling back to `app.images` URL if needed.
    let mut painted = false;
    if let Some(p) = entry.local_poster_path.as_deref()
        && let Ok(mut cache) = local_thumb_cache().lock()
        && let Some((tex, img_size, alpha)) = cache.get_or_load(&ctx, p)
    {
        let base_uv = crate::images::cover_uv(img_size, draw_rect.size());
        let zoom = if reduced { 0.0 } else { 0.022 * h_clamped };
        let uv = Rect::from_min_max(
            Pos2::new(base_uv.min.x + zoom, base_uv.min.y + zoom),
            Pos2::new(base_uv.max.x - zoom, base_uv.max.y - zoom),
        );
        paint_rounded_image(
            ui,
            draw_rect,
            tex,
            uv,
            CornerRadius::same(Radius::CARD),
            with_alpha(Color32::WHITE, alpha * enter_e),
        );
        painted = true;
    }

    if !painted
        && let Some(url) = fallback_poster_url
        && let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, url)
    {
        if alpha < 0.99 {
            paint_skeleton_rect(ui, draw_rect, Radius::CARD);
        }
        let base_uv = crate::images::cover_uv(img_size, draw_rect.size());
        let zoom = if reduced { 0.0 } else { 0.022 * h_clamped };
        let uv = Rect::from_min_max(
            Pos2::new(base_uv.min.x + zoom, base_uv.min.y + zoom),
            Pos2::new(base_uv.max.x - zoom, base_uv.max.y - zoom),
        );
        paint_rounded_image(
            ui,
            draw_rect,
            tex,
            uv,
            CornerRadius::same(Radius::CARD),
            with_alpha(Color32::WHITE, alpha * enter_e),
        );
        painted = true;
    }

    if !painted {
        ui.painter().rect_filled(
            draw_rect,
            CornerRadius::same(Radius::CARD),
            with_alpha(card_bg, enter_e),
        );
        let initial = entry
            .title
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "V".to_owned());
        ui.painter().text(
            draw_rect.center(),
            egui::Align2::CENTER_CENTER,
            initial,
            font_bold(28.0),
            with_alpha(Palette::INK_MUTED, enter_e),
        );
    }

    // Subtle bottom title scrim on hover (matches My List poster_card)
    let painter = ui.painter();
    if h_clamped > 0.02 {
        let foot = Rect::from_min_max(
            Pos2::new(draw_rect.left(), draw_rect.bottom() - 74.0),
            draw_rect.max,
        );
        paint_vertical_gradient_rounded(
            painter,
            foot,
            Color32::from_rgba_unmultiplied(canvas_bg.r(), canvas_bg.g(), canvas_bg.b(), 0),
            Color32::from_rgba_unmultiplied(
                canvas_bg.r(),
                canvas_bg.g(),
                canvas_bg.b(),
                (232.0 * h_clamped * enter_e) as u8,
            ),
            12,
            Radius::CARD,
        );
        let title_galley = painter.layout(
            truncate_chars(&entry.title, 34),
            font_bold(13.0),
            with_alpha(Palette::INK, h_clamped * enter_e),
            draw_rect.width() - 18.0,
        );
        painter.galley(
            Pos2::new(
                draw_rect.left() + 9.0,
                draw_rect.bottom() - 28.0 - title_galley.size().y * 0.5,
            ),
            title_galley,
            with_alpha(Palette::INK, h_clamped * enter_e),
        );
    }

    // Subtle muted label only if file is missing on disk
    if entry.file_missing {
        let txt = tr(lang, "downloads.file_missing");
        let g = painter.layout_no_wrap(txt.to_owned(), font_bold(10.5), Color32::WHITE);
        let br = Rect::from_min_size(
            Pos2::new(draw_rect.left() + 8.0, draw_rect.top() + 8.0),
            Vec2::new(g.size().x + 12.0, 20.0),
        );
        painter.rect_filled(
            br,
            CornerRadius::same(Radius::BADGE),
            Color32::from_rgba_unmultiplied(12, 12, 16, 215),
        );
        painter.galley(Pos2::new(br.left() + 6.0, br.top() + 3.0), g, Color32::WHITE);
    }

    if response.has_focus() {
        paint_focus_ring(painter, draw_rect, Radius::CARD as f32, HARBOR_WHITE_PILL);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

fn render_library_empty_state(ui: &mut egui::Ui, lang: &str) {
    padded_section(ui, GUTTER_X, |ui, avail_w| {
        let box_rect = Rect::from_min_size(
            ui.cursor().min,
            Vec2::new(avail_w.max(320.0), 220.0),
        );
        ui.allocate_exact_size(box_rect.size(), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(box_rect, CornerRadius::same(Radius::MODAL), TONAL_REST);
        let ic_circle = Rect::from_center_size(
            Pos2::new(box_rect.center().x, box_rect.top() + 72.0),
            Vec2::splat(48.0),
        );
        painter.circle_filled(ic_circle.center(), 24.0, TONAL_BTN);
        paint_download_icon(painter, ic_circle.shrink(12.0), Palette::INK_SECONDARY);

        painter.text(
            Pos2::new(box_rect.center().x, box_rect.top() + 124.0),
            egui::Align2::CENTER_CENTER,
            tr(lang, "downloads.empty_title"),
            font_bold(18.0),
            Palette::INK,
        );
        let body_galley = painter.layout(
            tr(lang, "downloads.empty_body").to_owned(),
            font_regular(13.5),
            Palette::INK_SECONDARY,
            (avail_w - 64.0).clamp(240.0, 520.0),
        );
        painter.galley(
            Pos2::new(
                box_rect.center().x - body_galley.size().x * 0.5,
                box_rect.top() + 148.0,
            ),
            body_galley,
            Palette::INK_SECONDARY,
        );
    });
}

// =============================================================================
// 7. DEDICATED ACTIVE QUEUE SUB-PAGE (MONOCHROME FLAT BORDERLESS ROWS)
// =============================================================================

fn render_downloads_queue_view(
    ui: &mut egui::Ui,
    props: &TabViewProps<'_>,
    mut images: Option<(&mut crate::images::ImageCache, &HashMap<String, String>)>,
) -> Vec<TabAction> {
    let mut actions = Vec::new();
    let lang = props.lang;
    let active_items: Vec<&DownloadRecord> = props
        .downloads
        .iter()
        .filter(|r| r.status != DownloadStatus::Completed)
        .collect();

    let has_running = active_items
        .iter()
        .any(|r| matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Queued));
    let has_paused = active_items
        .iter()
        .any(|r| r.status == DownloadStatus::Paused);

    let portrait = crate::theme::is_android_portrait(ui.ctx());
    let gutter_x = if portrait { 16.0 } else { GUTTER_X };
    padded_section(ui, gutter_x, |ui, avail_w| {
        ui.horizontal(|ui| {
            ui.set_min_width(avail_w.max(280.0));
            ui.spacing_mut().item_spacing.x = if portrait { 10.0 } else { 14.0 };

            // Simple left-arrow back button matching the rest of the app UI
            let (back_rect, back_resp) =
                ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
            if back_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter().circle_filled(
                    back_rect.center(),
                    18.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                );
            }
            paint_icon(
                ui.painter(),
                Rect::from_center_size(back_rect.center(), Vec2::splat(20.0)),
                Icon::ArrowLeft,
                Palette::INK,
            );
            if back_resp.clicked() {
                actions.push(TabAction::BackToLibrary);
            }

            ui.label(
                egui::RichText::new(tr(lang, "downloads.active_queue"))
                    .font(font_bold(if portrait { 19.5 } else { 22.0 }))
                    .color(Palette::INK),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                if has_running
                    && tonal_button(
                        ui,
                        "dl_q_pause_all",
                        tr(lang, "downloads.pause_all"),
                        Some(Icon::Pause),
                        TONAL_BTN,
                        TONAL_BTN_HOVER,
                        Palette::INK,
                        32.0,
                        12.0,
                        true,
                    )
                    .clicked()
                {
                    actions.push(TabAction::PauseAll);
                }

                if has_paused
                    && tonal_button(
                        ui,
                        "dl_q_resume_all",
                        tr(lang, "downloads.resume_all"),
                        Some(Icon::Play),
                        HARBOR_WHITE_PILL,
                        Color32::from_rgb(0xe2, 0xe1, 0xde),
                        HARBOR_WHITE_PILL_TEXT,
                        32.0,
                        12.0,
                        true,
                    )
                    .clicked()
                {
                    actions.push(TabAction::ResumeAll);
                }
            });
        });

        ui.add_space(22.0);

        if active_items.is_empty() {
            let box_rect = Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(avail_w.max(320.0), 160.0),
            );
            ui.allocate_exact_size(box_rect.size(), egui::Sense::hover());
            ui.painter()
                .rect_filled(box_rect, CornerRadius::same(Radius::MODAL), TONAL_REST);
            ui.painter().text(
                box_rect.center(),
                egui::Align2::CENTER_CENTER,
                tr(lang, "downloads.no_active"),
                font_regular(14.5),
                Palette::INK_MUTED,
            );
            return;
        }

        for rec in &active_items {
            let fallback_url = images.as_ref().and_then(|(_, m)| m.get(&rec.id).map(String::as_str));
            let img_cache = images.as_mut().map(|(c, _)| &mut **c);
            render_queue_row(ui, props, rec, fallback_url, img_cache, avail_w, &mut actions);
            ui.add_space(10.0);
        }
    });

    ui.add_space(48.0);
    actions
}

fn render_queue_row(
    ui: &mut egui::Ui,
    props: &TabViewProps<'_>,
    rec: &DownloadRecord,
    fallback_url: Option<&str>,
    images: Option<&mut crate::images::ImageCache>,
    avail_w: f32,
    actions: &mut Vec<TabAction>,
) {
    let lang = props.lang;
    let thumb_bg = surface_card_color(props.theme_key);
    let compact_card = crate::theme::is_android_portrait(ui.ctx()) || avail_w < 540.0;

    if compact_card {
        egui::Frame::NONE
            .fill(TONAL_REST)
            .stroke(Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, 16),
            ))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::symmetric(14, 14))
            .show(ui, |ui| {
                let inner_w = (avail_w - 28.0).max(240.0);
                ui.set_min_width(inner_w);
                ui.set_max_width(inner_w);

                // Top row: 16:9 thumbnail + clean stacked title & source metadata
                ui.horizontal_top(|ui| {
                    let thumb_w = 46.0_f32;
                    let thumb_h = 69.0_f32;
                    let (thumb_rect, _) =
                        ui.allocate_exact_size(Vec2::new(thumb_w, thumb_h), egui::Sense::hover());
                    let thumb_path = rec.poster_path.as_deref().or(rec.still_path.as_deref());
                    draw_thumb(
                        ui,
                        thumb_rect,
                        thumb_path,
                        fallback_url,
                        images,
                        &rec.title,
                        Radius::BADGE,
                        thumb_bg,
                    );

                    ui.add_space(12.0);

                    let text_w = (inner_w - thumb_w - 12.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, thumb_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(truncate_chars(&rec.title, 44))
                                        .font(font_bold(14.5))
                                        .color(Palette::INK),
                                )
                                .wrap(),
                            );
                            let mut tag_parts: Vec<String> = Vec::new();
                            if let (Some(s), Some(e)) = (rec.season, rec.episode) {
                                tag_parts.push(format!("S{s:02}E{e:02}"));
                            }
                            if !rec.quality.trim().is_empty() {
                                tag_parts.push(rec.quality.clone());
                            }
                            tag_parts.push(source_kind_label(lang, rec.source_kind).to_owned());
                            ui.label(
                                egui::RichText::new(tag_parts.join("  ·  "))
                                    .font(font_regular(12.0))
                                    .color(Palette::INK_SECONDARY),
                            );
                        },
                    );
                });

                ui.add_space(10.0);

                // Full-width crisp 3px monochrome progress bar
                let pct = rec.progress_fraction().clamp(0.0, 1.0);
                let (bar_rect, _) =
                    ui.allocate_exact_size(Vec2::new(inner_w, 3.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(2), TRACK_DARK);
                if pct > 0.0 {
                    let fill_color = match rec.status {
                        DownloadStatus::Failed => Color32::from_rgb(239, 68, 68),
                        DownloadStatus::Paused => Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                        _ => Color32::from_rgba_unmultiplied(255, 255, 255, 235),
                    };
                    let fill_rect = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new((bar_rect.width() * pct).max(3.0), bar_rect.height()),
                    );
                    ui.painter()
                        .rect_filled(fill_rect, CornerRadius::same(2), fill_color);
                }

                ui.add_space(6.0);

                // Status / bytes on left, live speed & ETA on right
                let left_stat = if rec.status == DownloadStatus::Downloading {
                    if let Some(total) = rec.total_bytes.filter(|&t| t > 0) {
                        format!(
                            "{} / {} ({:.0}%)",
                            format_bytes(rec.downloaded_bytes),
                            format_bytes(total),
                            pct * 100.0
                        )
                    } else {
                        format_bytes(rec.downloaded_bytes)
                    }
                } else if rec.status == DownloadStatus::Failed {
                    rec.error_message
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .map(|err| truncate_chars(err, 44))
                        .unwrap_or_else(|| status_label(lang, rec.status).to_owned())
                } else if let Some(total) = rec.total_bytes.filter(|&t| t > 0) {
                    format!(
                        "{}  ·  {} / {} ({:.0}%)",
                        status_label(lang, rec.status),
                        format_bytes(rec.downloaded_bytes),
                        format_bytes(total),
                        pct * 100.0
                    )
                } else {
                    status_label(lang, rec.status).to_owned()
                };

                let mut right_parts: Vec<String> = Vec::new();
                if rec.status == DownloadStatus::Downloading {
                    if rec.speed_bps > 0 {
                        right_parts.push(format_speed(rec.speed_bps));
                    }
                    if let Some(eta) = rec.eta_secs {
                        right_parts.push(format_eta(eta));
                    }
                }
                let right_stat = right_parts.join("  ·  ");
                let stat_col = if rec.status == DownloadStatus::Failed {
                    Color32::from_rgb(248, 113, 113)
                } else {
                    Palette::INK_SECONDARY
                };

                ui.horizontal(|ui| {
                    ui.set_min_width(inner_w);
                    ui.label(
                        egui::RichText::new(left_stat)
                            .font(font_regular(11.5))
                            .color(stat_col),
                    );
                    if !right_stat.is_empty() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(right_stat)
                                    .font(font_regular(11.5))
                                    .color(Palette::INK_MUTED),
                            );
                        });
                    }
                });

                ui.add_space(10.0);

                // Clean bottom action bar (never overlaps metadata)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if tonal_button(
                        ui,
                        format!("dl_q_cancel_{}", rec.id),
                        tr(lang, "downloads.cancel"),
                        None,
                        Color32::TRANSPARENT,
                        TONAL_BTN,
                        Palette::INK_SECONDARY,
                        32.0,
                        12.0,
                        false,
                    )
                    .clicked()
                    {
                        actions.push(TabAction::Cancel(rec.id.clone()));
                    }

                    match rec.status {
                        DownloadStatus::Downloading | DownloadStatus::Queued => {
                            if tonal_button(
                                ui,
                                format!("dl_q_pause_{}", rec.id),
                                tr(lang, "downloads.pause"),
                                Some(Icon::Pause),
                                TONAL_BTN,
                                TONAL_BTN_HOVER,
                                Palette::INK,
                                32.0,
                                12.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::Pause(rec.id.clone()));
                            }
                        }
                        DownloadStatus::Paused => {
                            if tonal_button(
                                ui,
                                format!("dl_q_resume_{}", rec.id),
                                tr(lang, "downloads.resume"),
                                Some(Icon::Play),
                                HARBOR_WHITE_PILL,
                                Color32::from_rgb(0xe2, 0xe1, 0xde),
                                HARBOR_WHITE_PILL_TEXT,
                                32.0,
                                12.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::Resume(rec.id.clone()));
                            }
                        }
                        DownloadStatus::Failed => {
                            if tonal_button(
                                ui,
                                format!("dl_q_retry_{}", rec.id),
                                tr(lang, "downloads.retry"),
                                Some(Icon::Refresh),
                                TONAL_BTN,
                                TONAL_BTN_HOVER,
                                Palette::INK,
                                32.0,
                                12.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::Retry(rec.id.clone()));
                            }
                        }
                        DownloadStatus::Completed => {}
                    }
                });
            });
        return;
    }

    egui::Frame::NONE
        .fill(TONAL_REST)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_min_width((avail_w - 32.0).max(280.0));
            ui.horizontal(|ui| {
                // Poster thumbnail (2:3)
                let thumb_w = 48.0_f32;
                let thumb_h = 72.0_f32;
                let (thumb_rect, _) =
                    ui.allocate_exact_size(Vec2::new(thumb_w, thumb_h), egui::Sense::hover());
                let thumb_path = rec.poster_path.as_deref().or(rec.still_path.as_deref());
                draw_thumb(
                    ui,
                    thumb_rect,
                    thumb_path,
                    fallback_url,
                    images,
                    &rec.title,
                    Radius::BADGE,
                    thumb_bg,
                );

                ui.add_space(16.0);

                // Center title, plain muted metadata, thin 3px bar
                let right_controls_w = 196.0_f32;
                let mid_w = (avail_w - thumb_w - right_controls_w - 84.0).max(160.0);
                ui.vertical(|ui| {
                    ui.set_width(mid_w);
                    ui.spacing_mut().item_spacing.y = 7.0;

                    ui.label(
                        egui::RichText::new(truncate_chars(&rec.title, 54))
                            .font(font_bold(14.5))
                            .color(Palette::INK),
                    );

                    // Clean plain muted metadata string (ZERO colored chips)
                    let pct = rec.progress_fraction().clamp(0.0, 1.0);
                    let mut parts: Vec<String> = Vec::new();
                    if let (Some(s), Some(e)) = (rec.season, rec.episode) {
                        parts.push(format!("S{s:02}E{e:02}"));
                    }
                    parts.push(rec.quality.clone());
                    parts.push(source_kind_label(lang, rec.source_kind).to_owned());
                    if rec.status == DownloadStatus::Downloading {
                        if let Some(total) = rec.total_bytes.filter(|&t| t > 0) {
                            parts.push(format!(
                                "{} / {} ({:.0}%)",
                                format_bytes(rec.downloaded_bytes),
                                format_bytes(total),
                                pct * 100.0
                            ));
                        } else {
                            parts.push(format_bytes(rec.downloaded_bytes));
                        }
                        if rec.speed_bps > 0 {
                            parts.push(format_speed(rec.speed_bps));
                        }
                        if let Some(eta) = rec.eta_secs {
                            parts.push(format_eta(eta));
                        }
                    } else if rec.status == DownloadStatus::Failed {
                        if let Some(err) = rec
                            .error_message
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                        {
                            parts.push(truncate_chars(err, 48));
                        } else {
                            parts.push(status_label(lang, rec.status).to_owned());
                        }
                    } else {
                        parts.push(status_label(lang, rec.status).to_owned());
                        if let Some(total) = rec.total_bytes.filter(|&t| t > 0) {
                            parts.push(format!(
                                "{} / {} ({:.0}%)",
                                format_bytes(rec.downloaded_bytes),
                                format_bytes(total),
                                pct * 100.0
                            ));
                        }
                    }

                    let meta_col = if rec.status == DownloadStatus::Failed {
                        Color32::from_rgb(248, 113, 113)
                    } else {
                        Palette::INK_SECONDARY
                    };
                    ui.label(
                        egui::RichText::new(parts.join("  ·  "))
                            .font(font_regular(12.0))
                            .color(meta_col),
                    );

                    // Thin crisp 3px monochrome progress bar
                    let (bar_rect, _) =
                        ui.allocate_exact_size(Vec2::new(mid_w, 3.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(bar_rect, CornerRadius::same(2), TRACK_DARK);
                    if pct > 0.0 {
                        let fill_color = match rec.status {
                            DownloadStatus::Failed => Color32::from_rgb(239, 68, 68),
                            DownloadStatus::Paused => Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                            _ => Color32::from_rgba_unmultiplied(255, 255, 255, 235),
                        };
                        let fill_rect = Rect::from_min_size(
                            bar_rect.min,
                            Vec2::new((bar_rect.width() * pct).max(3.0), bar_rect.height()),
                        );
                        ui.painter()
                            .rect_filled(fill_rect, CornerRadius::same(2), fill_color);
                    }
                });

                // Right borderless controls
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if tonal_button(
                        ui,
                        format!("dl_q_cancel_{}", rec.id),
                        tr(lang, "downloads.cancel"),
                        None,
                        Color32::TRANSPARENT,
                        TONAL_BTN,
                        Palette::INK_SECONDARY,
                        30.0,
                        12.0,
                        false,
                    )
                    .clicked()
                    {
                        actions.push(TabAction::Cancel(rec.id.clone()));
                    }

                    match rec.status {
                        DownloadStatus::Downloading | DownloadStatus::Queued => {
                            if tonal_button(
                                ui,
                                format!("dl_q_pause_{}", rec.id),
                                tr(lang, "downloads.pause"),
                                Some(Icon::Pause),
                                TONAL_BTN,
                                TONAL_BTN_HOVER,
                                Palette::INK,
                                30.0,
                                12.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::Pause(rec.id.clone()));
                            }
                        }
                        DownloadStatus::Paused => {
                            if tonal_button(
                                ui,
                                format!("dl_q_resume_{}", rec.id),
                                tr(lang, "downloads.resume"),
                                Some(Icon::Play),
                                HARBOR_WHITE_PILL,
                                Color32::from_rgb(0xe2, 0xe1, 0xde),
                                HARBOR_WHITE_PILL_TEXT,
                                30.0,
                                12.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::Resume(rec.id.clone()));
                            }
                        }
                        DownloadStatus::Failed => {
                            if tonal_button(
                                ui,
                                format!("dl_q_retry_{}", rec.id),
                                tr(lang, "downloads.retry"),
                                Some(Icon::Refresh),
                                TONAL_BTN,
                                TONAL_BTN_HOVER,
                                Palette::INK,
                                30.0,
                                12.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::Retry(rec.id.clone()));
                            }
                        }
                        DownloadStatus::Completed => {}
                    }
                });
            });
        });
}

// =============================================================================
// 8. SMART DOWNLOAD MODAL (MONOCHROME CINEMA CRAFT)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalAction {
    None,
    Close,
    Confirm,
}

pub fn render_download_modal(app: &mut VelvetApp, ctx: &egui::Context) {
    if app.download_modal.is_none() {
        return;
    }

    let root = crate::storage::effective_download_root(&app.settings_page.harbor);
    let free_disk = cached_free_disk_bytes(ctx, &root);
    let lang = app.app_language().to_owned();
    let theme_key = app.surface_theme_key().to_owned();

    let action = if let Some(modal) = app.download_modal.as_mut() {
        if modal.free_disk_bytes.is_none() {
            modal.free_disk_bytes = free_disk;
        }
        render_download_modal_view(ctx, modal, &lang, &theme_key)
    } else {
        ModalAction::None
    };

    match action {
        ModalAction::None => {}
        ModalAction::Close => {
            app.download_modal = None;
        }
        ModalAction::Confirm => {
            if let Some(modal) = app.download_modal.take() {
                app.enqueue_download_from_modal(modal, ctx);
            }
        }
    }
}

fn render_download_modal_view(
    ctx: &egui::Context,
    modal: &mut DownloadModalState,
    lang: &str,
    theme_key: &str,
) -> ModalAction {
    let mut action = ModalAction::None;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return ModalAction::Close;
    }
    let enter_pressed = !modal.just_opened && ctx.input(|i| i.key_pressed(egui::Key::Enter));

    let screen = ctx.screen_rect();
    let scrim = surface_scrim_color(theme_key);

    let anim_t = if is_reduced_motion(ctx) {
        1.0
    } else {
        let p = progress(
            modal.opened_at.elapsed().as_secs_f32(),
            0.19,
        );
        if p < 1.0 {
            ctx.request_repaint();
        }
        EASE_OUT.sample(p)
    };
    let y_rise = if is_reduced_motion(ctx) {
        0.0
    } else {
        (1.0 - anim_t) * 10.0
    };

    let bg_alpha = (212.0 * anim_t) as u8;
    let backdrop_color = Color32::from_rgba_unmultiplied(scrim.r(), scrim.g(), scrim.b(), bg_alpha);

    let mut backdrop_clicked = false;
    egui::Area::new(egui::Id::new("smart_download_modal_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(screen, CornerRadius::ZERO, backdrop_color);
            if resp.clicked() {
                backdrop_clicked = true;
            }
        });

    let portrait = crate::theme::is_android_portrait(ctx);
    let base_modal_w = if portrait {
        (screen.width() - 20.0).clamp(280.0, 420.0)
    } else if modal.is_batch_mode() {
        (screen.width() - 64.0).clamp(640.0, 840.0)
    } else {
        (screen.width() - 64.0).clamp(460.0, 620.0)
    };
    let modal_margin: i8 = if portrait { 14 } else { 24 };
    // Subtle 0.96 -> 1.0 width settle on open (never scale(0))
    let modal_w = base_modal_w * (0.96 + 0.04 * anim_t);
    let mut close_btn = false;
    let mut confirm_btn = false;

    egui::Area::new(egui::Id::new("smart_download_modal_panel"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, y_rise))
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(with_alpha(MODAL_MATTE_BG, 0.99 * anim_t.max(0.05)))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(12, 12, 12, 12)))
                .corner_radius(CornerRadius::same(Radius::MODAL))
                .inner_margin(egui::Margin::same(modal_margin))
                .shadow(egui::Shadow {
                    offset: [0, (16.0 * anim_t) as i8],
                    blur: (38.0 * anim_t.max(0.2)) as u8,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, (175.0 * anim_t) as u8),
                });

            frame.show(ui, |ui| {
                let inner_pad = f32::from(modal_margin) * 2.0;
                let inner_w = (modal_w - inner_pad).max(if portrait { 252.0 } else { 360.0 });
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);

                // ── Modal Header ────────────────────────────────────────────
                let title_key = match modal.mode {
                    DownloadModalMode::Movie => "dl_modal.title_movie",
                    DownloadModalMode::Episode => "dl_modal.title_episode",
                    DownloadModalMode::Season => "dl_modal.title_season",
                    DownloadModalMode::AllSeasons => "dl_modal.title_all_seasons",
                };
                let header_text_w = (inner_w - 42.0).max(160.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_max_width(header_text_w);
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(tr(lang, title_key))
                                    .font(font_bold(20.0))
                                    .color(Palette::INK),
                            )
                            .wrap(),
                        );
                        let mut sub = modal.title.clone();
                        if let Some(y) = modal.year {
                            sub.push_str(&format!(" ({y})"));
                        }
                        match modal.mode {
                            DownloadModalMode::Episode => {
                                if let (Some(s), Some(e)) = (modal.season, modal.episode) {
                                    sub.push_str(&format!(" · S{s:02}E{e:02}"));
                                }
                                if let Some(et) = modal.episode_title.as_deref()
                                    && !et.trim().is_empty()
                                {
                                    sub.push_str(&format!(" · {}", truncate_chars(et, 36)));
                                }
                            }
                            DownloadModalMode::Season => {
                                if let Some(s) = modal.season {
                                    sub.push_str(&format!(
                                        " · {} {s}",
                                        tr(lang, "detail.season")
                                    ));
                                }
                            }
                            _ => {}
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(sub)
                                    .font(font_regular(13.0))
                                    .color(Palette::INK_MUTED),
                            )
                            .wrap(),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        if tonal_button(
                            ui,
                            "dl_modal_close_x",
                            "",
                            Some(Icon::Close),
                            Color32::TRANSPARENT,
                            TONAL_BTN,
                            Palette::INK_SECONDARY,
                            30.0,
                            12.0,
                            false,
                        )
                        .clicked()
                        {
                            close_btn = true;
                        }
                    });
                });

                ui.add_space(20.0);

                // ── Mode Body ───────────────────────────────────────────────
                if modal.is_batch_mode() {
                    render_modal_batch_body(ui, modal, lang);
                } else {
                    render_modal_single_body(ui, modal, lang);
                }

                ui.add_space(18.0);

                // ── Disk Space Bar + < 2 GB Warning ─────────────────────────
                render_modal_disk_guard(ui, modal, lang);

                ui.add_space(22.0);

                // ── Footer Buttons ──────────────────────────────────────────
                let can_confirm = modal.can_confirm();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        let cta_label = if modal.is_batch_mode() {
                            let n = modal.selected_episode_count();
                            if n == 0 {
                                tr(lang, "dl_modal.select_episodes").to_owned()
                            } else {
                                let noun = if n == 1 {
                                    tr(lang, "dl_modal.episode_singular")
                                } else {
                                    tr(lang, "dl_modal.episode_plural")
                                };
                                format!("{} {n} {noun}", tr(lang, "dl_modal.queue_btn"))
                            }
                        } else {
                            tr(lang, "dl_modal.queue_single").to_owned()
                        };
                        let cta_bg = if can_confirm {
                            HARBOR_WHITE_PILL
                        } else {
                            with_alpha(HARBOR_WHITE_PILL, 0.25)
                        };
                        let cta_fg = if can_confirm {
                            HARBOR_WHITE_PILL_TEXT
                        } else {
                            with_alpha(HARBOR_WHITE_PILL_TEXT, 0.65)
                        };
                        let cta_resp = tonal_button(
                            ui,
                            "dl_modal_confirm",
                            &cta_label,
                            None,
                            cta_bg,
                            if can_confirm {
                                Color32::from_rgb(0xe2, 0xe1, 0xde)
                            } else {
                                cta_bg
                            },
                            cta_fg,
                            if portrait { 34.0 } else { 38.0 },
                            if portrait { 12.0 } else { 13.0 },
                            true,
                        );
                        if can_confirm && cta_resp.clicked() {
                            confirm_btn = true;
                        }

                        if tonal_button(
                            ui,
                            "dl_modal_cancel",
                            tr(lang, "downloads.cancel"),
                            None,
                            TONAL_BTN,
                            TONAL_BTN_HOVER,
                            Palette::INK,
                            if portrait { 34.0 } else { 38.0 },
                            if portrait { 12.0 } else { 13.0 },
                            true,
                        )
                        .clicked()
                        {
                            close_btn = true;
                        }
                    });
                });
            });
        });

    modal.just_opened = false;

    if close_btn || backdrop_clicked {
        action = ModalAction::Close;
    } else if confirm_btn || (enter_pressed && modal.can_confirm()) {
        action = ModalAction::Confirm;
    }
    action
}

fn render_modal_single_body(
    ui: &mut egui::Ui,
    modal: &mut DownloadModalState,
    lang: &str,
) {
    if modal.loading_sources {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(tr(lang, "downloads.resolving_sources"))
                    .font(font_regular(13.0))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    if modal.sources.is_empty() {
        ui.label(
            egui::RichText::new(tr(lang, "dl_modal.no_sources"))
                .font(font_regular(13.5))
                .color(Palette::INK_SECONDARY),
        );
        return;
    }

    // Quality sliding segmented control (ZERO underline tabs, ZERO outlined pills)
    let mut present_qualities: Vec<&'static str> = vec!["ALL"];
    for q in ["720p", "1080p", "1440p", "4K", "SD"] {
        if modal
            .sources
            .iter()
            .any(|s| normalize_quality_label(&s.quality) == q)
        {
            present_qualities.push(q);
        }
    }
    let all_label = tr(lang, "downloads.filter_all");
    let q_options: Vec<(&'static str, &str)> = present_qualities
        .iter()
        .map(|&q| (q, if q == "ALL" { all_label } else { q }))
        .collect();
    let current_q = present_qualities
        .iter()
        .copied()
        .find(|&q| q == modal.selected_quality)
        .unwrap_or("ALL");
    if let Some(new_q) = sliding_segmented_control(
        ui,
        "dl_single_quality_seg",
        &q_options,
        current_q,
        12.5,
        34.0,
    ) {
        modal.selected_quality = new_q.to_owned();
        modal.show_all_sources = true;
        if let Some((idx, _)) = modal.sources.iter().enumerate().find(|(_, s)| {
            is_source_downloadable(s)
                && (new_q == "ALL" || normalize_quality_label(&s.quality) == new_q)
        }) {
            modal.selected_source_idx = Some(idx);
        }
    }

    ui.add_space(16.0);

    // Source header + subtle muted grey/white toggle link (NOT red)
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(tr(lang, "dl_modal.source"))
                .font(font_bold(11.5))
                .color(Palette::INK_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggle_txt = if modal.show_all_sources {
                tr(lang, "downloads.hide")
            } else {
                tr(lang, "downloads.show_all")
            };
            let lbl = ui.add(
                egui::Label::new(
                    egui::RichText::new(toggle_txt)
                        .font(font_regular(12.0))
                        .color(Color32::from_rgba_unmultiplied(255, 255, 255, 165)),
                )
                .sense(egui::Sense::click()),
            );
            if lbl.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if lbl.clicked() {
                modal.show_all_sources = !modal.show_all_sources;
            }
        });
    });
    ui.add_space(8.0);

    let filter_q = modal.selected_quality.clone();
    let max_h = if modal.show_all_sources { 232.0 } else { 72.0 };
    egui::ScrollArea::vertical()
        .id_salt("dl_modal_sources_scroll")
        .max_height(max_h)
        .show(ui, |ui| {
            let mut rendered = 0usize;
            for (idx, src) in modal.sources.iter().enumerate() {
                let matches_q =
                    filter_q == "ALL" || normalize_quality_label(&src.quality) == filter_q;
                if modal.show_all_sources {
                    if !matches_q {
                        continue;
                    }
                } else if Some(idx) != modal.selected_source_idx {
                    continue;
                }
                rendered += 1;
                render_source_option_row(
                    ui,
                    idx,
                    src,
                    modal.selected_source_idx == Some(idx),
                    lang,
                    &mut modal.selected_source_idx,
                );
                ui.add_space(6.0);
            }
            if rendered == 0 {
                for (idx, src) in modal.sources.iter().enumerate() {
                    render_source_option_row(
                        ui,
                        idx,
                        src,
                        modal.selected_source_idx == Some(idx),
                        lang,
                        &mut modal.selected_source_idx,
                    );
                    ui.add_space(6.0);
                }
            }
        });
}

fn render_source_option_row(
    ui: &mut egui::Ui,
    idx: usize,
    src: &StreamSource,
    selected: bool,
    lang: &str,
    selected_idx: &mut Option<usize>,
) {
    let is_hls = is_source_hls(src);
    let kind = source_download_kind(src);
    let row_id = ui.make_persistent_id(format!("dl_src_row_{idx}"));

    let prev_hov: bool = ui
        .ctx()
        .data(|d| d.get_temp(row_id.with("hov")).unwrap_or(false));

    let bg = if selected && !is_hls {
        TONAL_SELECTED
    } else if prev_hov && !is_hls {
        TONAL_HOVER
    } else {
        TONAL_REST
    };

    let frame = egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(Radius::CONTROL))
        .inner_margin(egui::Margin::symmetric(14, 11));

    let resp = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;

            // Left crisp white checkmark indicator (NO red border!)
            let (chk_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
            if selected && !is_hls {
                paint_icon(ui.painter(), chk_rect, Icon::Check, Palette::INK);
            }

            // Plain muted metadata string (ZERO colored chips)
            let mut parts: Vec<String> = Vec::new();
            parts.push(source_kind_label(lang, kind).to_owned());
            parts.push(normalize_quality_label(&src.quality).to_owned());
            if let Some(c) = src.codec.as_deref() {
                parts.push(c.to_owned());
            }
            if let Some(h) = src.hdr.as_deref() {
                parts.push(h.to_owned());
            }
            if let Some(a) = src.audio.as_deref() {
                parts.push(a.to_owned());
            }
            if kind == DownloadKind::P2p && src.seeders > 0 {
                parts.push(format!("{} {}", src.seeders, tr(lang, "downloads.seeds_suffix")));
            }
            if is_hls {
                parts.push(tr(lang, "dl_modal.stream_only_hls").to_owned());
            }

            let text_col = if is_hls {
                Palette::INK_MUTED
            } else if selected {
                Palette::INK
            } else {
                Palette::INK_SECONDARY
            };
            ui.label(
                egui::RichText::new(parts.join("  ·  "))
                    .font(if selected && !is_hls {
                        font_bold(12.5)
                    } else {
                        font_regular(12.5)
                    })
                    .color(text_col),
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let sz = src
                    .size_label
                    .clone()
                    .or_else(|| src.size_bytes.map(format_bytes))
                    .unwrap_or_default();
                if !sz.is_empty() {
                    ui.label(
                        egui::RichText::new(sz)
                            .font(font_regular(12.5))
                            .color(if is_hls {
                                Palette::INK_MUTED
                            } else {
                                Palette::INK
                            }),
                    );
                }
            });
        });
    });

    if !is_hls {
        let click = ui.interact(resp.response.rect, row_id, egui::Sense::click());
        ui.ctx()
            .data_mut(|d| d.insert_temp(row_id.with("hov"), click.hovered()));
        if click.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if click.clicked() {
            *selected_idx = Some(idx);
        }
    }
}

fn render_modal_batch_body(
    ui: &mut egui::Ui,
    modal: &mut DownloadModalState,
    lang: &str,
) {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(&ctx);
    let portrait = crate::theme::is_android_portrait(&ctx);

    // Top row: Sliding animated Quality + Source segmented controls (compact stacked rows in portrait)
    let default_label = if portrait {
        "Auto".to_owned()
    } else {
        format!(
            "{} / {}",
            tr(lang, "dl_modal.default_label"),
            modal.default_quality_label
        )
    };
    let q_options = [
        ("default", default_label.as_str()),
        ("720p", "720p"),
        ("1080p", "1080p"),
        ("1440p", "1440p"),
        ("4K", "4K"),
    ];
    let current_q = q_options
        .iter()
        .map(|(k, _)| *k)
        .find(|&k| k == modal.batch_quality)
        .unwrap_or("default");
    let s_options = [
        (BatchSourceMode::BestAvailable, tr(lang, BatchSourceMode::BestAvailable.i18n_key())),
        (BatchSourceMode::DirectOnly, tr(lang, BatchSourceMode::DirectOnly.i18n_key())),
        (BatchSourceMode::P2pOnly, tr(lang, BatchSourceMode::P2pOnly.i18n_key())),
    ];

    if portrait {
        if let Some(new_q) = sliding_segmented_control(
            ui,
            "dl_batch_quality_seg",
            &q_options,
            current_q,
            11.0,
            30.0,
        ) {
            modal.batch_quality = new_q.to_owned();
        }
        ui.add_space(8.0);
        if let Some(new_m) = sliding_segmented_control(
            ui,
            "dl_batch_source_seg",
            &s_options,
            modal.batch_source_mode,
            11.0,
            30.0,
        ) {
            modal.batch_source_mode = new_m;
        }
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.spacing_mut().item_spacing.y = 8.0;

            if let Some(new_q) = sliding_segmented_control(
                ui,
                "dl_batch_quality_seg",
                &q_options,
                current_q,
                12.0,
                34.0,
            ) {
                modal.batch_quality = new_q.to_owned();
            }

            if let Some(new_m) = sliding_segmented_control(
                ui,
                "dl_batch_source_seg",
                &s_options,
                modal.batch_source_mode,
                12.0,
                34.0,
            ) {
                modal.batch_source_mode = new_m;
            }
        });
    }

    ui.add_space(if portrait { 12.0 } else { 16.0 });

    // Build ordered season summary list from `season_list` + `checklist`.
    let mut seasons_map: BTreeMap<u32, (String, usize)> = BTreeMap::new();
    for (snum, sname, ep_cnt) in &modal.season_list {
        let label = if sname.trim().is_empty() {
            format!("{} {snum}", tr(lang, "detail.season"))
        } else {
            sname.clone()
        };
        seasons_map.insert(*snum, (label, *ep_cnt));
    }
    for ep in &modal.checklist {
        seasons_map
            .entry(ep.season)
            .or_insert_with(|| (format!("{} {}", tr(lang, "detail.season"), ep.season), 0));
    }
    let season_nums: Vec<u32> = seasons_map.keys().copied().collect();
    if !season_nums.is_empty() && !season_nums.contains(&modal.active_season) {
        modal.active_season = season_nums[0];
    }

    if portrait {
        // ── Portrait Single-Column Mobile Layout ────────────────────────────
        // 1. Horizontal scrollable Season chip bar
        if season_nums.len() > 1 {
            egui::ScrollArea::horizontal()
                .id_salt("dl_portrait_seasons_strip")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for snum in &season_nums {
                            let mut ep_total = 0usize;
                            let mut selected_cnt = 0usize;
                            for ep in modal.checklist.iter().filter(|e| e.season == *snum) {
                                ep_total += 1;
                                if !ep.already_downloaded && ep.selected {
                                    selected_cnt += 1;
                                }
                            }
                            let is_active = modal.active_season == *snum;
                            let chip_text = if selected_cnt > 0 && ep_total > 0 {
                                format!("S{snum}  {selected_cnt}/{ep_total}")
                            } else {
                                format!("{} {snum}", tr(lang, "detail.season"))
                            };
                            let chip_bg = if is_active {
                                HARBOR_WHITE_PILL
                            } else {
                                TONAL_REST
                            };
                            let chip_fg = if is_active {
                                HARBOR_WHITE_PILL_TEXT
                            } else {
                                Palette::INK_SECONDARY
                            };
                            if tonal_button(
                                ui,
                                ("dl_p_season_chip", *snum),
                                &chip_text,
                                None,
                                chip_bg,
                                if is_active { chip_bg } else { TONAL_HOVER },
                                chip_fg,
                                28.0,
                                11.5,
                                is_active,
                            )
                            .clicked()
                            {
                                modal.active_season = *snum;
                            }
                        }
                    });
                });
            ui.add_space(10.0);
        }

        // 2. Active season header + Select all / Deselect all
        let active_s = modal.active_season;
        let active_label = seasons_map
            .get(&active_s)
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| format!("{} {active_s}", tr(lang, "detail.season")));
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(active_label)
                    .font(font_bold(12.0))
                    .color(Palette::INK_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if subtle_text_link(ui, "dl_p_ep_none", tr(lang, "dl_modal.none_short")) {
                    modal.deselect_season(active_s);
                }
                if subtle_text_link(ui, "dl_p_ep_all", tr(lang, "dl_modal.all_short")) {
                    modal.select_season_available(active_s);
                }
            });
        });
        ui.add_space(6.0);

        let has_active_eps = modal.checklist.iter().any(|e| e.season == active_s);
        if modal.loading_checklist || !has_active_eps {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tr(lang, "downloads.loading_episodes"))
                        .font(font_regular(12.0))
                        .color(Palette::INK_SECONDARY),
                );
            });
            return;
        }

        let quality_est = modal.resolved_batch_quality().to_owned();
        let est_fn = |mins: Option<u32>| -> u64 {
            let gb_per_45m: f64 = match normalize_quality_label(&quality_est) {
                "4K" => 3.6,
                "1440p" => 2.2,
                "720p" => 0.85,
                "SD" => 0.45,
                _ => 1.5,
            };
            let m = f64::from(mins.unwrap_or(45).max(15));
            (gb_per_45m * (m / 45.0) * 1_073_741_824.0).round() as u64
        };

        let list_h = (ctx.screen_rect().height() * 0.32).clamp(160.0, 260.0);
        let row_avail_w = ui.available_width();
        let max_title_chars = ((row_avail_w - 148.0) / 6.8).floor().clamp(12.0, 28.0) as usize;

        egui::ScrollArea::vertical()
            .id_salt(("dl_p_modal_checklist_scroll", active_s))
            .max_height(list_h)
            .show(ui, |ui| {
                for (idx, ep) in modal.checklist.iter_mut().enumerate() {
                    if ep.season != active_s {
                        continue;
                    }
                    let row_bg = if ep.already_downloaded {
                        Color32::TRANSPARENT
                    } else if ep.selected {
                        TONAL_HOVER
                    } else {
                        TONAL_REST
                    };
                    egui::Frame::NONE
                        .fill(row_bg)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(Radius::CONTROL))
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if ep.already_downloaded {
                                    let (ic_rect, _) = ui.allocate_exact_size(
                                        Vec2::splat(16.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_icon(
                                        ui.painter(),
                                        ic_rect.shrink(2.0),
                                        Icon::Check,
                                        with_alpha(Palette::INK, 0.55),
                                    );
                                } else {
                                    minimal_checkbox(
                                        ui,
                                        ("dl_p_chk", idx, ep.season, ep.episode),
                                        &mut ep.selected,
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(format!("E{:02}", ep.episode))
                                        .font(font_bold(11.5))
                                        .color(if ep.already_downloaded {
                                            Palette::INK_MUTED
                                        } else {
                                            Palette::INK_SECONDARY
                                        }),
                                );
                                ui.label(
                                    egui::RichText::new(truncate_chars(&ep.title, max_title_chars))
                                        .font(font_regular(12.0))
                                        .color(if ep.already_downloaded {
                                            Palette::INK_MUTED
                                        } else {
                                            Palette::INK
                                        }),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ep.already_downloaded {
                                            ui.label(
                                                egui::RichText::new(tr(
                                                    lang,
                                                    "dl_modal.already_downloaded",
                                                ))
                                                .font(font_regular(10.5))
                                                .color(Palette::INK_MUTED),
                                            );
                                        } else {
                                            let est_b = est_fn(ep.runtime_mins);
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "~{} GB",
                                                    format_gb(est_b)
                                                ))
                                                .font(font_regular(11.0))
                                                .color(Palette::INK_SECONDARY),
                                            );
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
            });
        return;
    }

    // Two-pane layout: Left Seasons list (~252px) | Right active Season episodes
    let total_w = ui.available_width();
    let left_w = 252.0_f32.min((total_w * 0.36).max(200.0));
    let pane_gap = 20.0_f32;
    let right_w = (total_w - left_w - pane_gap - 1.0).max(260.0);
    let pane_h = 316.0_f32;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;

        // ── Left Pane: Seasons List ─────────────────────────────────────────
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, pane_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(tr(lang, "dl_modal.seasons"))
                            .font(font_bold(12.0))
                            .color(Palette::INK_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if subtle_text_link(ui, "dl_all_none", tr(lang, "dl_modal.none_short")) {
                            modal.deselect_all();
                        }
                        if subtle_text_link(ui, "dl_all_all", tr(lang, "dl_modal.all_short")) {
                            modal.select_all_available();
                        }
                    });
                });
                ui.add_space(8.0);

                egui::ScrollArea::vertical()
                    .id_salt("dl_modal_seasons_scroll")
                    .max_height(pane_h - 32.0)
                    .show(ui, |ui| {
                        let mut active_row_y: Option<(f32, f32)> = None;
                        let list_origin_y = ui.cursor().min.y;
                        let mut toggle_season: Option<(u32, bool)> = None;

                        for snum in &season_nums {
                            let (sname, hint_count) = seasons_map
                                .get(snum)
                                .cloned()
                                .unwrap_or_else(|| (format!("{} {snum}", tr(lang, "detail.season")), 0));

                            let mut ep_total = 0usize;
                            let mut avail_total = 0usize;
                            let mut selected_cnt = 0usize;
                            let mut subtotal_bytes = 0u64;
                            for ep in modal.checklist.iter().filter(|e| e.season == *snum) {
                                ep_total += 1;
                                if !ep.already_downloaded {
                                    avail_total += 1;
                                    if ep.selected {
                                        selected_cnt += 1;
                                        subtotal_bytes += modal.episode_est_bytes(ep.runtime_mins);
                                    }
                                }
                            }
                            let display_total = if ep_total > 0 { ep_total } else { hint_count };
                            let tri = if avail_total == 0 && ep_total > 0 {
                                TriState::Checked
                            } else if selected_cnt == 0 {
                                TriState::Empty
                            } else if selected_cnt >= avail_total {
                                TriState::Checked
                            } else {
                                TriState::Partial
                            };

                            let is_active = modal.active_season == *snum;
                            let row_id = ui.make_persistent_id(("dl_season_row", *snum));
                            let prev_hov: bool = ctx
                                .data(|d| d.get_temp(row_id.with("h")).unwrap_or(false));
                            let row_bg = if is_active {
                                TONAL_SELECTED
                            } else if prev_hov {
                                TONAL_HOVER
                            } else {
                                Color32::TRANSPARENT
                            };

                            let row_resp = egui::Frame::NONE
                                .fill(row_bg)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(egui::Margin::symmetric(10, 9))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 9.0;
                                        if tri_state_checkbox(ui, ("dl_s_chk", *snum), tri)
                                            && avail_total > 0
                                        {
                                            toggle_season = Some((*snum, selected_cnt < avail_total));
                                        }
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                egui::RichText::new(truncate_chars(&sname, 20))
                                                    .font(if is_active {
                                                        font_bold(12.5)
                                                    } else {
                                                        font_regular(12.5)
                                                    })
                                                    .color(if is_active {
                                                        Palette::INK
                                                    } else {
                                                        Palette::INK_SECONDARY
                                                    }),
                                            );
                                            let caption = if ep_total > 0 {
                                                format!(
                                                    "{selected_cnt} {} {display_total} {}",
                                                    tr(lang, "dl_modal.of_word"),
                                                    tr(lang, "dl_modal.selected")
                                                )
                                            } else {
                                                let noun = if display_total == 1 {
                                                    tr(lang, "dl_modal.episode_singular")
                                                } else {
                                                    tr(lang, "dl_modal.episode_plural")
                                                };
                                                format!("{display_total} {noun}")
                                            };
                                            ui.label(
                                                egui::RichText::new(caption)
                                                    .font(font_regular(10.5))
                                                    .color(Palette::INK_MUTED),
                                            );
                                        });
                                        if subtotal_bytes > 0 {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{} GB",
                                                            format_gb(subtotal_bytes)
                                                        ))
                                                        .font(font_regular(11.0))
                                                        .color(Palette::INK_SECONDARY),
                                                    );
                                                },
                                            );
                                        }
                                    });
                                });

                            let rect = row_resp.response.rect;
                            if is_active {
                                active_row_y = Some((rect.top() + 7.0, rect.height() - 14.0));
                            }
                            let hit = ui.interact(
                                rect.with_min_x(rect.left() + 28.0),
                                row_id,
                                egui::Sense::click(),
                            );
                            ctx.data_mut(|d| d.insert_temp(row_id.with("h"), hit.hovered()));
                            if hit.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if hit.clicked() {
                                modal.active_season = *snum;
                            }
                            ui.add_space(4.0);
                        }

                        // Sliding 2px left white active-season indicator bar
                        if let Some((target_y, bar_h)) = active_row_y {
                            let ind_id = egui::Id::new("dl_active_season_bar_y");
                            let mut sp_y = ctx
                                .data(|d| d.get_temp::<Spring>(ind_id))
                                .unwrap_or_else(|| Spring::snappy(target_y));
                            // Reset if scroll shifted dramatically (first frame after layout change)
                            if (sp_y.value - list_origin_y).abs() > 800.0 {
                                sp_y.value = target_y;
                            }
                            sp_y.target = target_y;
                            if sp_y.step_with_motion(dt, reduced) {
                                ctx.request_repaint();
                            }
                            ctx.data_mut(|d| d.insert_temp(ind_id, sp_y));
                            let bar_rect = Rect::from_min_size(
                                Pos2::new(ui.min_rect().left() + 1.0, sp_y.value),
                                Vec2::new(2.0, bar_h.max(12.0)),
                            );
                            ui.painter().rect_filled(
                                bar_rect,
                                CornerRadius::same(1),
                                HARBOR_WHITE_PILL,
                            );
                        }

                        if let Some((snum, check_all)) = toggle_season {
                            if check_all {
                                modal.select_season_available(snum);
                            } else {
                                modal.deselect_season(snum);
                            }
                        }
                    });
            },
        );

        // Subtle vertical divider between panes
        ui.add_space(pane_gap * 0.5);
        let div_x = ui.cursor().min.x;
        let div_top = ui.cursor().min.y;
        ui.painter().line_segment(
            [Pos2::new(div_x, div_top), Pos2::new(div_x, div_top + pane_h)],
            Stroke::new(1.0_f32, MODAL_PANE_DIVIDER),
        );
        ui.add_space(1.0 + pane_gap * 0.5);

        // ── Right Pane: Active Season Episodes ──────────────────────────────
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, pane_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                let active_s = modal.active_season;
                let active_label = seasons_map
                    .get(&active_s)
                    .map(|(n, _)| n.clone())
                    .unwrap_or_else(|| format!("{} {active_s}", tr(lang, "detail.season")));

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(active_label)
                            .font(font_bold(12.0))
                            .color(Palette::INK_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if subtle_text_link(ui, "dl_ep_none", tr(lang, "dl_modal.deselect_all")) {
                            modal.deselect_season(active_s);
                        }
                        if subtle_text_link(ui, "dl_ep_all", tr(lang, "dl_modal.select_all")) {
                            modal.select_season_available(active_s);
                        }
                    });
                });
                ui.add_space(8.0);

                let has_active_eps = modal.checklist.iter().any(|e| e.season == active_s);
                if modal.loading_checklist || !has_active_eps {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(tr(lang, "downloads.loading_episodes"))
                                .font(font_regular(12.5))
                                .color(Palette::INK_SECONDARY),
                        );
                    });
                    return;
                }

                let quality_est = modal.resolved_batch_quality().to_owned();
                let est_fn = |mins: Option<u32>| -> u64 {
                    let gb_per_45m: f64 = match normalize_quality_label(&quality_est) {
                        "4K" => 3.6,
                        "1440p" => 2.2,
                        "720p" => 0.85,
                        "SD" => 0.45,
                        _ => 1.5,
                    };
                    let m = f64::from(mins.unwrap_or(45).max(15));
                    (gb_per_45m * (m / 45.0) * 1_073_741_824.0).round() as u64
                };

                egui::ScrollArea::vertical()
                    .id_salt(("dl_modal_checklist_scroll", active_s))
                    .max_height(pane_h - 32.0)
                    .show(ui, |ui| {
                        for (idx, ep) in modal.checklist.iter_mut().enumerate() {
                            if ep.season != active_s {
                                continue;
                            }
                            let row_bg = if ep.already_downloaded {
                                Color32::TRANSPARENT
                            } else if ep.selected {
                                TONAL_HOVER
                            } else {
                                TONAL_REST
                            };
                            egui::Frame::NONE
                                .fill(row_bg)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(Radius::CONTROL))
                                .inner_margin(egui::Margin::symmetric(12, 8))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 10.0;
                                        if ep.already_downloaded {
                                            let (ic_rect, _) = ui.allocate_exact_size(
                                                Vec2::splat(16.0),
                                                egui::Sense::hover(),
                                            );
                                            paint_icon(
                                                ui.painter(),
                                                ic_rect.shrink(2.0),
                                                Icon::Check,
                                                with_alpha(Palette::INK, 0.55),
                                            );
                                        } else {
                                            minimal_checkbox(
                                                ui,
                                                ("dl_chk", idx, ep.season, ep.episode),
                                                &mut ep.selected,
                                            );
                                        }
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "S{:02}E{:02}",
                                                ep.season, ep.episode
                                            ))
                                            .font(font_bold(11.5))
                                            .color(if ep.already_downloaded {
                                                Palette::INK_MUTED
                                            } else {
                                                Palette::INK_SECONDARY
                                            }),
                                        );
                                        ui.label(
                                            egui::RichText::new(truncate_chars(&ep.title, 30))
                                                .font(font_regular(12.5))
                                                .color(if ep.already_downloaded {
                                                    Palette::INK_MUTED
                                                } else {
                                                    Palette::INK
                                                }),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ep.already_downloaded {
                                                    ui.label(
                                                        egui::RichText::new(tr(
                                                            lang,
                                                            "dl_modal.already_downloaded",
                                                        ))
                                                        .font(font_regular(11.0))
                                                        .color(Palette::INK_MUTED),
                                                    );
                                                } else {
                                                    let est_b = est_fn(ep.runtime_mins);
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "~{} GB",
                                                            format_gb(est_b)
                                                        ))
                                                        .font(font_regular(11.0))
                                                        .color(Palette::INK_SECONDARY),
                                                    );
                                                    if let Some(mins) = ep.runtime_mins {
                                                        ui.add_space(6.0);
                                                        ui.label(
                                                            egui::RichText::new(format!("{mins}m"))
                                                                .font(font_regular(11.0))
                                                                .color(Palette::INK_MUTED),
                                                        );
                                                    }
                                                }
                                            },
                                        );
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
            },
        );
    });
}

fn subtle_text_link(ui: &mut egui::Ui, id_salt: impl std::hash::Hash, label: &str) -> bool {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_regular(11.5), Palette::INK);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + Vec2::new(4.0, 2.0), egui::Sense::click());
    let hov = animate_exp_bool(&ctx, id.with("h"), resp.hovered(), 18.0, 14.0, dt);
    let fg = lerp_color(
        Color32::from_rgba_unmultiplied(255, 255, 255, 145),
        Palette::INK,
        hov,
    );
    ui.painter()
        .galley(Pos2::new(rect.left() + 2.0, rect.top() + 1.0), galley, fg);
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn render_modal_disk_guard(ui: &mut egui::Ui, modal: &DownloadModalState, lang: &str) {
    let blocked = modal.is_disk_blocked();
    let est = modal.estimated_bytes();
    let free = modal.free_disk_bytes;

    if let Some(free_b) = free {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr(lang, "dl_modal.disk_space"))
                    .font(font_regular(11.5))
                    .color(Palette::INK_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut label = format!(
                    "{} GB {}",
                    format_gb(free_b),
                    tr(lang, "dl_modal.free_suffix")
                );
                if let Some(est_b) = est {
                    label = format!("~{}  /  {label}", format_bytes(est_b));
                }
                ui.label(
                    egui::RichText::new(label)
                        .font(font_regular(11.5))
                        .color(if blocked {
                            Color32::from_rgb(248, 113, 113)
                        } else {
                            Palette::INK_SECONDARY
                        }),
                );
            });
        });
        ui.add_space(5.0);
        let avail_w = ui.available_width();
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 3.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(2), TRACK_DARK);
        let target_ratio = est.map_or(0.0, |est_b| {
            if free_b == 0 {
                1.0
            } else {
                (est_b as f32 / free_b as f32).clamp(0.02, 1.0)
            }
        });
        let fill_ratio = if is_reduced_motion(ui.ctx()) {
            target_ratio
        } else {
            ui.ctx()
                .animate_value_with_time(egui::Id::new("dl_modal_disk_fill_ratio"), target_ratio, 0.22)
        };
        if fill_ratio > 0.005 {
            let fill = Rect::from_min_size(
                bar_rect.min,
                Vec2::new(bar_rect.width() * fill_ratio, bar_rect.height()),
            );
            ui.painter().rect_filled(
                fill,
                CornerRadius::same(2),
                if blocked {
                    Color32::from_rgb(239, 68, 68)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 210)
                },
            );
        }
    }

    if blocked {
        ui.add_space(10.0);
        let warn_col = Color32::from_rgb(245, 158, 11);
        egui::Frame::NONE
            .fill(with_alpha(warn_col, 0.12))
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(Radius::CONTROL))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (ic_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                    paint_warning_icon(ui.painter(), ic_rect, warn_col);
                    ui.label(
                        egui::RichText::new(tr(lang, "dl_modal.low_disk_warning"))
                            .font(font_regular(12.0))
                            .color(warn_col),
                    );
                });
            });
    }
}

// =============================================================================
// 9. HEADLESS EGUI TESTS
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn test_media_item(id: u64, media_type: &str, title: &str) -> MediaItem {
        MediaItem {
            id,
            media_type: media_type.to_owned(),
            title: title.to_owned(),
            overview: String::new(),
            poster_url: None,
            backdrop_url: None,
            release_date: Some("2024-05-01".to_owned()),
            year: Some("2024".to_owned()),
            rating: 8.5,
            vote_count: 1000,
            genre_ids: vec![],
            certification: None,
            imdb_rating: None,
            imdb_votes: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn test_record(
        id: &str,
        tmdb_id: u64,
        media_type: &str,
        title: &str,
        status: DownloadStatus,
        season: Option<u32>,
        episode: Option<u32>,
        file_missing: bool,
    ) -> DownloadRecord {
        DownloadRecord {
            id: id.to_owned(),
            tmdb_id,
            imdb_id: None,
            media_type: media_type.to_owned(),
            title: title.to_owned(),
            year: Some(2024),
            season,
            episode,
            episode_title: episode.map(|e| format!("Episode {e}")),
            source_kind: DownloadKind::Http,
            quality: "1080p".to_owned(),
            codec: Some("HEVC".to_owned()),
            hdr: None,
            audio: Some("AAC".to_owned()),
            provider: "TestCDN".to_owned(),
            release_label: None,
            source_url: Some("https://cdn.example/file.mkv".to_owned()),
            http_headers: vec![],
            info_hash: None,
            file_idx: None,
            trackers: vec![],
            status,
            downloaded_bytes: 512 * 1024 * 1024,
            total_bytes: Some(1024 * 1024 * 1024),
            etag: None,
            last_modified: None,
            staging_path: None,
            final_path: Some("/tmp/video.mkv".to_owned()),
            subtitle_paths: vec![],
            poster_path: None,
            still_path: None,
            error_message: if status == DownloadStatus::Failed {
                Some("HTTP 503".to_owned())
            } else {
                None
            },
            retry_count: 0,
            added_at: 1,
            completed_at: if status == DownloadStatus::Completed {
                Some(2)
            } else {
                None
            },
            last_played_at: None,
            file_missing,
            speed_bps: if status == DownloadStatus::Downloading {
                12 * 1024 * 1024
            } else {
                0
            },
            eta_secs: if status == DownloadStatus::Downloading {
                Some(42)
            } else {
                None
            },
        }
    }

    fn test_source(
        id: &str,
        quality: &str,
        direct_url: Option<&str>,
        info_hash: &str,
        is_debrid: bool,
        score: i64,
    ) -> StreamSource {
        StreamSource {
            id: id.to_owned(),
            info_hash: info_hash.to_owned(),
            file_idx: Some(0),
            title: id.to_owned(),
            provider: "TestProvider".to_owned(),
            quality: quality.to_owned(),
            size_bytes: Some(2 * 1024 * 1024 * 1024),
            size_label: Some("2.0 GB".to_owned()),
            score,
            seeders: 40,
            direct_url: direct_url.map(str::to_owned),
            is_debrid_cached: is_debrid,
            is_http_cdn: direct_url.is_some() && !is_debrid,
            ..Default::default()
        }
    }

    #[test]
    fn downloads_tab_queue_empty_and_active_render_cleanly() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let empty_props = TabViewProps {
            lang: "en",
            theme_key: "pure_black",
            downloads: &[],
            free_disk_bytes: Some(50 * 1024 * 1024 * 1024),
        };
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let acts = render_downloads_queue_view(ui, &empty_props, None);
                assert!(acts.is_empty());
            });
        });
        assert!(!out.shapes.is_empty());

        let downloads = vec![
            test_record(
                "tv:10:s01e01",
                10,
                "tv",
                "Severance",
                DownloadStatus::Downloading,
                Some(1),
                Some(1),
                false,
            ),
            test_record(
                "movie:2",
                2,
                "movie",
                "Done Movie",
                DownloadStatus::Paused,
                None,
                None,
                false,
            ),
            test_record(
                "movie:3",
                3,
                "movie",
                "Failed Movie",
                DownloadStatus::Failed,
                None,
                None,
                false,
            ),
        ];
        let props = TabViewProps {
            lang: "en",
            theme_key: "pure_black",
            downloads: &downloads,
            free_disk_bytes: Some(80 * 1024 * 1024 * 1024),
        };
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_downloads_queue_view(ui, &props, None);
            });
        });
        assert!(!out.shapes.is_empty());
    }

    #[test]
    fn dedup_library_entries_groups_series_into_one_poster() {
        let downloads = vec![
            test_record("movie:1", 1, "movie", "Movie A", DownloadStatus::Completed, None, None, false),
            test_record("tv:10:s01e01", 10, "tv", "Severance", DownloadStatus::Completed, Some(1), Some(1), false),
            test_record("tv:10:s01e02", 10, "tv", "Severance", DownloadStatus::Completed, Some(1), Some(2), false),
            test_record("tv:20:s01e01", 20, "anime", "Frieren", DownloadStatus::Completed, Some(1), Some(1), false),
            test_record("movie:9", 9, "movie", "In Flight", DownloadStatus::Downloading, None, None, false),
        ];
        let entries = dedup_library_entries(&downloads);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].tmdb_id, 1);
        assert!(entries[0].is_movie);
        assert_eq!(entries[1].tmdb_id, 10);
        assert!(!entries[1].is_movie);
        assert_eq!(entries[2].tmdb_id, 20);
        assert!(!entries[2].is_movie);
    }

    #[test]
    fn smart_modal_skips_hls_and_renders_monochrome() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let item = test_media_item(42, "movie", "Inception");
        let hls = test_source(
            "hls",
            "1080p",
            Some("https://cdn.example/master.m3u8?token=abc"),
            "",
            false,
            999,
        );
        let mkv = test_source(
            "mkv",
            "1080p",
            Some("https://cdn.example/movie.mkv"),
            "",
            false,
            500,
        );
        assert!(is_source_hls(&hls));
        assert!(!is_source_hls(&mkv));

        let mut modal = DownloadModalState::for_movie(
            &item,
            "movie",
            None,
            vec![hls, mkv],
            PreferredQuality::Fhd1080p,
            Some(40 * 1024 * 1024 * 1024),
        );
        assert_eq!(modal.selected_source_idx, Some(1));
        assert!(modal.selected_source().is_some());
        modal.show_all_sources = true;

        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let act = render_download_modal_view(ctx, &mut modal, "en", "pure_black");
            assert_eq!(act, ModalAction::None);
        });
        assert!(!out.shapes.is_empty());
    }

    #[test]
    fn smart_modal_season_checklist_and_low_disk_guard() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let item = test_media_item(77, "tv", "Severance");
        let episodes = vec![
            DownloadChecklistEpisode {
                season: 1,
                episode: 1,
                title: "Good News About Hell".to_owned(),
                runtime_mins: Some(57),
                still_url: None,
                already_downloaded: true,
                selected: false,
            },
            DownloadChecklistEpisode {
                season: 1,
                episode: 2,
                title: "Half Loop".to_owned(),
                runtime_mins: Some(44),
                still_url: None,
                already_downloaded: false,
                selected: true,
            },
            DownloadChecklistEpisode {
                season: 1,
                episode: 3,
                title: "In Perpetuity".to_owned(),
                runtime_mins: Some(55),
                still_url: None,
                already_downloaded: false,
                selected: false,
            },
        ];

        let mut modal = DownloadModalState::for_season(
            &item,
            "tv",
            None,
            1,
            episodes,
            PreferredQuality::Fhd1080p,
            Some(1024 * 1024 * 1024),
        );
        assert_eq!(modal.selected_episode_count(), 1);
        assert!(modal.is_disk_blocked());
        assert!(!modal.can_confirm());

        modal.select_all_available();
        assert_eq!(modal.selected_episode_count(), 2);
        modal.deselect_all();
        assert_eq!(modal.selected_episode_count(), 0);

        modal.select_all_available();
        modal.free_disk_bytes = Some(100 * 1024 * 1024 * 1024);
        assert!(!modal.is_disk_blocked());
        assert!(modal.can_confirm());

        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let act = render_download_modal_view(ctx, &mut modal, "en", "pure_black");
            assert_eq!(act, ModalAction::None);
        });
        assert!(!out.shapes.is_empty());
    }

    #[test]
    fn two_pane_modal_merges_seasons_without_clobbering_selection() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let item = test_media_item(99, "tv", "Attack on Titan");
        let s1 = vec![DownloadChecklistEpisode {
            season: 1,
            episode: 1,
            title: "To You, in 2000 Years".to_owned(),
            runtime_mins: Some(24),
            still_url: None,
            already_downloaded: false,
            selected: true,
        }];
        let mut modal = DownloadModalState::for_season(
            &item,
            "anime",
            None,
            1,
            s1,
            PreferredQuality::Fhd1080p,
            Some(80 * 1024 * 1024 * 1024),
        );
        modal.season_list = vec![
            (1, "Season 1".to_owned(), 1),
            (2, "Season 2".to_owned(), 2),
        ];
        // User unchecks S1E1 before S2 arrives from background fetch.
        modal.deselect_season(1);
        assert_eq!(modal.selected_episode_count(), 0);

        modal.merge_checklist_episodes(vec![
            DownloadChecklistEpisode {
                season: 1,
                episode: 1,
                title: "Duplicate S1E1".to_owned(),
                runtime_mins: Some(24),
                still_url: None,
                already_downloaded: false,
                selected: true, // must NOT overwrite user's unchecked state
            },
            DownloadChecklistEpisode {
                season: 2,
                episode: 1,
                title: "Beast Titan".to_owned(),
                runtime_mins: Some(24),
                still_url: None,
                already_downloaded: false,
                selected: false,
            },
            DownloadChecklistEpisode {
                season: 2,
                episode: 2,
                title: "I'm Home".to_owned(),
                runtime_mins: Some(24),
                still_url: None,
                already_downloaded: true,
                selected: false,
            },
        ]);

        assert_eq!(modal.checklist.len(), 3);
        assert_eq!(modal.selected_episode_count(), 0);
        modal.select_season_available(2);
        assert_eq!(modal.selected_episode_count(), 1); // skips already_downloaded S2E2
        modal.active_season = 2;

        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let act = render_download_modal_view(ctx, &mut modal, "en", "pure_black");
            assert_eq!(act, ModalAction::None);
        });
        assert!(!out.shapes.is_empty());
    }
}
