//! Dedicated Downloads nav tab (Active Queue + Completed Library) and Smart Download Modal.
//!
//! Matches Velvet's OLED Cinema design system (`theme::surface_*_color`, `Palette::*`,
//! `font_bold`/`font_regular`, `0.97` press scale, `EASE_OUT` bezier, reduced-motion compliance).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Vec2};
use velvet_core::cache::available_disk_space_bytes;
use velvet_core::downloads::{
    DownloadKind, DownloadRecord, DownloadStatus, MIN_FREE_SPACE_BYTES, is_hls_url,
};
use velvet_core::models::{EpisodeItem, MediaItem, StreamSource};
use velvet_core::store::PreferredQuality;

use crate::app::VelvetApp;
use crate::i18n::tr;
use crate::icons::{Icon, paint_icon};
use crate::motion::{
    DurationToken, EASE_OUT, animate_exp_bool, is_reduced_motion, progress,
};
use crate::theme::{
    BTN_RADIUS, GUTTER_X, HARBOR_HAIRLINE, HARBOR_SURFACE_HOVER, Palette, Radius,
    accent_contrast_fg, font_bold, font_regular, lerp_color, padded_section,
    paint_focus_ring, paint_rounded_image, surface_card_color,
    surface_elevated_color, surface_scrim_color, truncate_chars, with_alpha,
};

// =============================================================================
// 1. PUBLIC TYPES & MODAL STATE
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownloadsFilter {
    #[default]
    All,
    Movies,
    Shows,
    Anime,
}

impl DownloadsFilter {
    pub fn matches_media_type(self, media_type: &str) -> bool {
        match self {
            Self::All => true,
            Self::Movies => media_type.eq_ignore_ascii_case("movie"),
            Self::Shows => media_type.eq_ignore_ascii_case("tv"),
            Self::Anime => media_type.eq_ignore_ascii_case("anime"),
        }
    }

    fn i18n_key(self) -> &'static str {
        match self {
            Self::All => "downloads.filter_all",
            Self::Movies => "downloads.filter_movies",
            Self::Shows => "downloads.filter_shows",
            Self::Anime => "downloads.filter_anime",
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
    /// Selected quality filter chip (`"ALL"`, `"4K"`, `"1440p"`, `"1080p"`, `"720p"`, `"SD"`).
    pub selected_quality: String,
    /// Selected index into `self.sources` for single-item mode.
    pub selected_source_idx: Option<usize>,
    /// Whether the expandable source switcher is open in single-item mode.
    pub show_all_sources: bool,
    /// Checklist rows for Season / AllSeasons batch mode.
    pub checklist: Vec<DownloadChecklistEpisode>,
    pub loading_checklist: bool,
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
            batch_quality: "default".to_owned(),
            batch_source_mode: BatchSourceMode::BestAvailable,
            free_disk_bytes,
            default_quality_label: preferred_quality_short(default_quality).to_owned(),
            opened_at: Instant::now(),
            just_opened: true,
        }
    }

    pub fn for_all_seasons(
        item: &MediaItem,
        media_type_override: &str,
        imdb_id: Option<String>,
        episodes: Vec<DownloadChecklistEpisode>,
        default_quality: PreferredQuality,
        free_disk_bytes: Option<u64>,
    ) -> Self {
        let loading = episodes.is_empty();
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

    pub fn estimated_bytes(&self) -> Option<u64> {
        if self.is_batch_mode() {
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
            let total: f64 = self
                .checklist
                .iter()
                .filter(|e| !e.already_downloaded && e.selected)
                .map(|e| {
                    let mins = f64::from(e.runtime_mins.unwrap_or(45).max(15));
                    gb_per_45m * (mins / 45.0) * 1_073_741_824.0
                })
                .sum();
            if total > 0.0 {
                Some(total.round() as u64)
            } else {
                None
            }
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
    source
        .direct_url
        .as_deref()
        .is_some_and(is_hls_url)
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

fn series_group_key(rec: &DownloadRecord) -> String {
    format!("{}:{}", rec.media_type, rec.tmdb_id)
}

fn source_kind_label<'a>(lang: &str, kind: DownloadKind) -> &'a str {
    match kind {
        DownloadKind::Http => tr(lang, "downloads.source_cdn"),
        DownloadKind::Debrid => tr(lang, "downloads.source_debrid"),
        DownloadKind::P2p => tr(lang, "downloads.source_p2p"),
    }
}

fn source_kind_color(kind: DownloadKind) -> Color32 {
    match kind {
        DownloadKind::Http => Color32::from_rgb(56, 189, 248),   // crisp sky blue
        DownloadKind::Debrid => Color32::from_rgb(245, 197, 24), // Palette::GOLD
        DownloadKind::P2p => Color32::from_rgb(168, 168, 179),   // neutral silver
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

fn status_color(status: DownloadStatus, accent: Color32) -> Color32 {
    match status {
        DownloadStatus::Queued => Palette::INK_SECONDARY,
        DownloadStatus::Downloading => accent,
        DownloadStatus::Paused => Palette::GOLD,
        DownloadStatus::Completed => Palette::EMERALD,
        DownloadStatus::Failed => Color32::from_rgb(239, 68, 68),
    }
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
                let handle = ctx.load_texture(
                    format!("dl_thumb::{path}"),
                    img,
                    TextureOptions::LINEAR,
                );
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
                    let img = if img.width() > 360 {
                        img.thumbnail(360, 540)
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
    let cached: Option<(PathBuf, Option<u64>, Instant)> =
        ctx.data(|d| d.get_temp(key));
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
// 4. CRISP GEOMETRIC MINI-ICONS (LOCAL TO DOWNLOADS UI)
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
// 5. REUSABLE OLED CONTROLS (0.97 PRESS FEEDBACK, REDUCED MOTION)
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn pressable_pill(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
    icon: Option<Icon>,
    bg: Color32,
    bg_hover: Color32,
    fg: Color32,
    border: Option<Color32>,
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
    let icon_sz = (font_size + 1.0).clamp(11.0, 16.0);
    let icon_gap = if icon.is_some() && !label.is_empty() { 6.0 } else { 0.0 };
    let content_w = galley.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };
    let pad_x = if label.is_empty() { 10.0 } else { 14.0 };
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
    if let Some(bc) = border {
        painter.rect_stroke(
            draw_rect,
            cr,
            Stroke::new(1.0_f32, lerp_color(bc, Palette::BORDER_HOVER, hover_e)),
            egui::StrokeKind::Inside,
        );
    }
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
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, Palette::INK);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn folder_action_pill(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    label: &str,
    bg: Color32,
    bg_hover: Color32,
    fg: Color32,
    border: Color32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let id = ui.make_persistent_id(id_salt);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(12.5), fg);
    let icon_sz = 14.0_f32;
    let icon_gap = 7.0_f32;
    let content_w = icon_sz + icon_gap + galley.size().x;
    let size = Vec2::new(content_w + 26.0, 34.0);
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
    painter.rect_stroke(
        draw_rect,
        cr,
        Stroke::new(1.0_f32, lerp_color(border, Palette::BORDER_HOVER, hover_e)),
        egui::StrokeKind::Inside,
    );
    let start_x = draw_rect.center().x - content_w * 0.5;
    let ic_rect = Rect::from_center_size(
        Pos2::new(start_x + icon_sz * 0.5, draw_rect.center().y),
        Vec2::splat(icon_sz * scale),
    );
    paint_folder_icon(painter, ic_rect, fg);
    painter.galley(
        Pos2::new(start_x + icon_sz + icon_gap, draw_rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, BTN_RADIUS, Palette::INK);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn render_meta_pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font_bold(10.5), fg);
    let size = Vec2::new(galley.size().x + 12.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(Radius::BADGE), bg);
    ui.painter().galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        fg,
    );
}

fn draw_thumb(
    ui: &egui::Ui,
    rect: Rect,
    local_path: Option<&str>,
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
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
        egui::StrokeKind::Inside,
    );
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
// 6. DOWNLOADS TAB (DECOUPLED RENDERER + VELVETAPP ADAPTER)
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum TabAction {
    OpenFolder,
    ResumeAll,
    PauseAll,
    Pause(String),
    Resume(String),
    Retry(String),
    Delete { id: String, delete_files: bool },
    PlayOffline(String),
    RevealFile(String),
    Redownload(String),
    SetFilter(DownloadsFilter),
    ToggleSeries(String),
}

struct TabViewProps<'a> {
    lang: &'a str,
    theme_key: &'a str,
    accent: Color32,
    downloads: &'a [DownloadRecord],
    filter: DownloadsFilter,
    expanded_series: &'a HashSet<String>,
    free_disk_bytes: Option<u64>,
}

pub fn render_downloads_tab(app: &mut VelvetApp, ui: &mut egui::Ui, _dt: f32) {
    let ctx = ui.ctx().clone();
    if let Ok(mut cache) = local_thumb_cache().lock() {
        cache.poll(&ctx);
    }

    let root = crate::storage::effective_download_root(&app.settings_page.harbor);
    let free_disk_bytes = cached_free_disk_bytes(&ctx, &root);
    let lang = app.app_language().to_owned();
    let theme_key = app.surface_theme_key().to_owned();
    let accent = app.accent_color();
    let filter = app.downloads_filter;

    let actions = {
        let props = TabViewProps {
            lang: &lang,
            theme_key: &theme_key,
            accent,
            downloads: &app.downloads,
            filter,
            expanded_series: &app.downloads_expanded_series,
            free_disk_bytes,
        };
        render_downloads_tab_view(ui, &props)
    };

    for act in actions {
        match act {
            TabAction::OpenFolder => app.open_download_folder(),
            TabAction::ResumeAll => app.resume_all_downloads(),
            TabAction::PauseAll => app.pause_all_downloads(),
            TabAction::Pause(id) => app.pause_download(&id),
            TabAction::Resume(id) => app.resume_download(&id),
            TabAction::Retry(id) => app.retry_download(&id),
            TabAction::Delete { id, delete_files } => app.delete_download(&id, delete_files),
            TabAction::PlayOffline(id) => {
                if let Some(rec) = app.downloads.iter().find(|r| r.id == id).cloned() {
                    app.play_offline_download(&rec, &ctx);
                }
            }
            TabAction::RevealFile(id) => {
                if let Some(path) = app
                    .downloads
                    .iter()
                    .find(|r| r.id == id)
                    .and_then(|r| r.final_path.as_deref())
                    .map(PathBuf::from)
                {
                    app.reveal_download_file(&path);
                }
            }
            TabAction::Redownload(id) => {
                if let Some(rec) = app.downloads.iter().find(|r| r.id == id).cloned() {
                    app.redownload_record(&rec, &ctx);
                }
            }
            TabAction::SetFilter(f) => app.downloads_filter = f,
            TabAction::ToggleSeries(key) => {
                if !app.downloads_expanded_series.remove(&key) {
                    app.downloads_expanded_series.insert(key);
                }
            }
        }
    }
}

fn render_downloads_tab_view(ui: &mut egui::Ui, props: &TabViewProps<'_>) -> Vec<TabAction> {
    let mut actions = Vec::new();
    let lang = props.lang;
    let card_bg = surface_card_color(props.theme_key);
    let elevated_bg = surface_elevated_color(props.theme_key);
    let accent = props.accent;
    let accent_fg = accent_contrast_fg(accent);

    let total_downloaded_bytes: u64 = props
        .downloads
        .iter()
        .filter(|r| r.status == DownloadStatus::Completed && !r.file_missing)
        .map(|r| r.total_bytes.unwrap_or(r.downloaded_bytes))
        .sum();

    let active_items: Vec<&DownloadRecord> = props
        .downloads
        .iter()
        .filter(|r| r.status != DownloadStatus::Completed)
        .collect();

    let completed_items: Vec<&DownloadRecord> = props
        .downloads
        .iter()
        .filter(|r| r.status == DownloadStatus::Completed)
        .collect();

    let has_running = active_items
        .iter()
        .any(|r| matches!(r.status, DownloadStatus::Downloading | DownloadStatus::Queued));
    let has_paused = active_items
        .iter()
        .any(|r| r.status == DownloadStatus::Paused);

    // ── Header Bar ──────────────────────────────────────────────────────────
    padded_section(ui, GUTTER_X, |ui, avail_w| {
        ui.horizontal(|ui| {
            ui.set_min_width(avail_w.max(320.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(
                    egui::RichText::new(tr(lang, "downloads.title"))
                        .font(font_bold(26.0))
                        .color(Palette::INK),
                );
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
                        .font(font_regular(13.5))
                        .color(Palette::INK_SECONDARY),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;

                if folder_action_pill(
                    ui,
                    "dl_hdr_open_folder",
                    tr(lang, "downloads.open_folder"),
                    elevated_bg,
                    HARBOR_SURFACE_HOVER,
                    Palette::INK,
                    HARBOR_HAIRLINE,
                )
                .clicked()
                {
                    actions.push(TabAction::OpenFolder);
                }

                if has_running
                    && pressable_pill(
                        ui,
                        "dl_hdr_pause_all",
                        tr(lang, "downloads.pause_all"),
                        Some(Icon::Pause),
                        elevated_bg,
                        HARBOR_SURFACE_HOVER,
                        Palette::INK,
                        Some(HARBOR_HAIRLINE),
                        34.0,
                        12.5,
                        true,
                    )
                    .clicked()
                {
                    actions.push(TabAction::PauseAll);
                }

                if has_paused
                    && pressable_pill(
                        ui,
                        "dl_hdr_resume_all",
                        tr(lang, "downloads.resume_all"),
                        Some(Icon::Play),
                        accent,
                        lerp_color(accent, Color32::WHITE, 0.12),
                        accent_fg,
                        None,
                        34.0,
                        12.5,
                        true,
                    )
                    .clicked()
                {
                    actions.push(TabAction::ResumeAll);
                }
            });
        });
    });

    ui.add_space(24.0);

    // ── Empty State ─────────────────────────────────────────────────────────
    if props.downloads.is_empty() {
        padded_section(ui, GUTTER_X, |ui, avail_w| {
            let box_rect = Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(avail_w.max(320.0), 220.0),
            );
            let (_, _) = ui.allocate_exact_size(box_rect.size(), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(box_rect, CornerRadius::same(Radius::MODAL), elevated_bg);
            painter.rect_stroke(
                box_rect,
                CornerRadius::same(Radius::MODAL),
                Stroke::new(1.0_f32, HARBOR_HAIRLINE),
                egui::StrokeKind::Inside,
            );
            let ic_circle = Rect::from_center_size(
                Pos2::new(box_rect.center().x, box_rect.top() + 72.0),
                Vec2::splat(48.0),
            );
            painter.circle_filled(ic_circle.center(), 24.0, card_bg);
            painter.circle_stroke(ic_circle.center(), 24.0, Stroke::new(1.0_f32, HARBOR_HAIRLINE));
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
        ui.add_space(48.0);
        return actions;
    }

    // ── Active Queue Section ────────────────────────────────────────────────
    if !active_items.is_empty() {
        padded_section(ui, GUTTER_X, |ui, avail_w| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr(lang, "downloads.active_queue"))
                        .font(font_bold(18.0))
                        .color(Palette::INK),
                );
                ui.add_space(4.0);
                render_meta_pill(
                    ui,
                    &active_items.len().to_string(),
                    Palette::INK,
                    with_alpha(accent, 0.28),
                );
            });
            ui.add_space(12.0);

            for rec in &active_items {
                render_active_queue_card(ui, props, rec, avail_w, &mut actions);
                ui.add_space(10.0);
            }
        });
        ui.add_space(24.0);
    }

    // ── Completed Library Section ───────────────────────────────────────────
    padded_section(ui, GUTTER_X, |ui, avail_w| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new(tr(lang, "downloads.completed_library"))
                    .font(font_bold(18.0))
                    .color(Palette::INK),
            );
            ui.add_space(16.0);
            ui.spacing_mut().item_spacing.x = 8.0;
            for f in [
                DownloadsFilter::All,
                DownloadsFilter::Movies,
                DownloadsFilter::Shows,
                DownloadsFilter::Anime,
            ] {
                let active = props.filter == f;
                let bg = if active { Palette::INK } else { elevated_bg };
                let bg_h = if active {
                    Color32::from_rgb(230, 230, 235)
                } else {
                    HARBOR_SURFACE_HOVER
                };
                let fg = if active {
                    Color32::from_rgb(12, 12, 15)
                } else {
                    Palette::INK_SECONDARY
                };
                if pressable_pill(
                    ui,
                    format!("dl_filter_{f:?}"),
                    tr(lang, f.i18n_key()),
                    None,
                    bg,
                    bg_h,
                    fg,
                    if active { None } else { Some(HARBOR_HAIRLINE) },
                    30.0,
                    12.5,
                    active,
                )
                .clicked()
                {
                    actions.push(TabAction::SetFilter(f));
                }
            }
        });

        ui.add_space(16.0);

        let filtered: Vec<&DownloadRecord> = completed_items
            .iter()
            .copied()
            .filter(|r| props.filter.matches_media_type(&r.media_type))
            .collect();

        if filtered.is_empty() {
            ui.label(
                egui::RichText::new(tr(lang, "downloads.empty_title"))
                    .font(font_regular(14.0))
                    .color(Palette::INK_MUTED),
            );
            return;
        }

        let movies: Vec<&DownloadRecord> = filtered
            .iter()
            .copied()
            .filter(|r| r.media_type.eq_ignore_ascii_case("movie"))
            .collect();

        let mut series_groups: BTreeMap<String, Vec<&DownloadRecord>> = BTreeMap::new();
        for rec in filtered
            .iter()
            .copied()
            .filter(|r| !r.media_type.eq_ignore_ascii_case("movie"))
        {
            series_groups
                .entry(series_group_key(rec))
                .or_default()
                .push(rec);
        }

        // Movies poster grid
        if !movies.is_empty() {
            let min_card_w = 172.0_f32;
            let gap = 16.0_f32;
            let cols = ((avail_w + gap) / (min_card_w + gap)).floor().max(2.0) as usize;
            let card_w = (avail_w - gap * (cols as f32 - 1.0)) / cols as f32;

            for chunk in movies.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for rec in chunk {
                        render_movie_library_card(ui, props, rec, card_w, &mut actions);
                    }
                });
                ui.add_space(18.0);
            }
        }

        // Collapsible TV / Anime series cards
        if !series_groups.is_empty() {
            for (group_key, mut eps) in series_groups {
                eps.sort_by_key(|r| (r.season.unwrap_or(0), r.episode.unwrap_or(0)));
                render_series_library_card(
                    ui,
                    props,
                    &group_key,
                    &eps,
                    avail_w,
                    &mut actions,
                );
                ui.add_space(12.0);
            }
        }
    });

    ui.add_space(48.0);
    actions
}

fn render_active_queue_card(
    ui: &mut egui::Ui,
    props: &TabViewProps<'_>,
    rec: &DownloadRecord,
    avail_w: f32,
    actions: &mut Vec<TabAction>,
) {
    let lang = props.lang;
    let card_bg = surface_elevated_color(props.theme_key);
    let thumb_bg = surface_card_color(props.theme_key);
    let accent = props.accent;

    let card_h = 94.0_f32;
    let frame = egui::Frame::NONE
        .fill(card_bg)
        .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
        .corner_radius(CornerRadius::same(Radius::CARD))
        .inner_margin(egui::Margin::symmetric(14, 12));

    frame.show(ui, |ui| {
        ui.set_min_width((avail_w - 28.0).max(280.0));
        ui.set_min_height(card_h - 24.0);
        ui.horizontal(|ui| {
            // Thumbnail
            let thumb_w = 112.0_f32;
            let thumb_h = 64.0_f32;
            let (thumb_rect, _) =
                ui.allocate_exact_size(Vec2::new(thumb_w, thumb_h), egui::Sense::hover());
            let thumb_path = rec.still_path.as_deref().or(rec.poster_path.as_deref());
            draw_thumb(
                ui,
                thumb_rect,
                thumb_path,
                &rec.title,
                Radius::BADGE,
                thumb_bg,
            );

            ui.add_space(14.0);

            // Center details + progress
            let right_controls_w = 240.0_f32;
            let mid_w = (avail_w - thumb_w - right_controls_w - 76.0).max(160.0);
            ui.vertical(|ui| {
                ui.set_width(mid_w);
                ui.spacing_mut().item_spacing.y = 6.0;

                // Title + Episode code + pills
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let mut heading = rec.title.clone();
                    if let (Some(s), Some(e)) = (rec.season, rec.episode) {
                        heading.push_str(&format!("  ·  S{s:02}E{e:02}"));
                    }
                    ui.label(
                        egui::RichText::new(truncate_chars(&heading, 48))
                            .font(font_bold(14.5))
                            .color(Palette::INK),
                    );
                    let kind_col = source_kind_color(rec.source_kind);
                    render_meta_pill(
                        ui,
                        source_kind_label(lang, rec.source_kind),
                        kind_col,
                        with_alpha(kind_col, 0.16),
                    );
                    render_meta_pill(
                        ui,
                        &rec.quality,
                        Palette::INK_SECONDARY,
                        with_alpha(Palette::INK, 0.08),
                    );
                    let st_col = status_color(rec.status, accent);
                    render_meta_pill(
                        ui,
                        status_label(lang, rec.status),
                        st_col,
                        with_alpha(st_col, 0.16),
                    );
                });

                // Progress bar
                let pct = rec.progress_fraction().clamp(0.0, 1.0);
                let (bar_rect, _) =
                    ui.allocate_exact_size(Vec2::new(mid_w, 5.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::same(3), thumb_bg);
                if pct > 0.0 {
                    let fill_rect = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new((bar_rect.width() * pct).max(4.0), bar_rect.height()),
                    );
                    ui.painter().rect_filled(
                        fill_rect,
                        CornerRadius::same(3),
                        status_color(rec.status, accent),
                    );
                }

                // Telemetry line: bytes / total · speed · ETA or error
                let mut meta = match rec.total_bytes {
                    Some(total) if total > 0 => format!(
                        "{} / {}  ({:.0}%)",
                        format_bytes(rec.downloaded_bytes),
                        format_bytes(total),
                        pct * 100.0
                    ),
                    _ => format_bytes(rec.downloaded_bytes),
                };
                if rec.status == DownloadStatus::Downloading {
                    if rec.speed_bps > 0 {
                        meta.push_str(&format!("  ·  {}", format_speed(rec.speed_bps)));
                    }
                    if let Some(eta) = rec.eta_secs {
                        meta.push_str(&format!("  ·  {}", format_eta(eta)));
                    }
                } else if rec.status == DownloadStatus::Failed
                    && let Some(err) = rec.error_message.as_deref()
                    && !err.trim().is_empty()
                {
                    meta = truncate_chars(err, 72);
                }
                let meta_col = if rec.status == DownloadStatus::Failed {
                    Color32::from_rgb(248, 113, 113)
                } else {
                    Palette::INK_SECONDARY
                };
                ui.label(
                    egui::RichText::new(meta)
                        .font(font_regular(12.0))
                        .color(meta_col),
                );
            });

            // Right actions
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                if pressable_pill(
                    ui,
                    format!("dl_del_{}", rec.id),
                    tr(lang, "downloads.cancel_delete"),
                    Some(Icon::Trash),
                    thumb_bg,
                    Color32::from_rgba_unmultiplied(120, 28, 32, 180),
                    Color32::from_rgb(248, 113, 113),
                    Some(HARBOR_HAIRLINE),
                    30.0,
                    11.5,
                    true,
                )
                .clicked()
                {
                    actions.push(TabAction::Delete {
                        id: rec.id.clone(),
                        delete_files: true,
                    });
                }

                match rec.status {
                    DownloadStatus::Downloading | DownloadStatus::Queued => {
                        if pressable_pill(
                            ui,
                            format!("dl_pause_{}", rec.id),
                            tr(lang, "downloads.pause"),
                            Some(Icon::Pause),
                            thumb_bg,
                            HARBOR_SURFACE_HOVER,
                            Palette::INK,
                            Some(HARBOR_HAIRLINE),
                            30.0,
                            11.5,
                            true,
                        )
                        .clicked()
                        {
                            actions.push(TabAction::Pause(rec.id.clone()));
                        }
                    }
                    DownloadStatus::Paused => {
                        if pressable_pill(
                            ui,
                            format!("dl_resume_{}", rec.id),
                            tr(lang, "downloads.resume"),
                            Some(Icon::Play),
                            accent,
                            lerp_color(accent, Color32::WHITE, 0.12),
                            accent_contrast_fg(accent),
                            None,
                            30.0,
                            11.5,
                            true,
                        )
                        .clicked()
                        {
                            actions.push(TabAction::Resume(rec.id.clone()));
                        }
                    }
                    DownloadStatus::Failed => {
                        if pressable_pill(
                            ui,
                            format!("dl_retry_{}", rec.id),
                            tr(lang, "downloads.retry"),
                            Some(Icon::Refresh),
                            accent,
                            lerp_color(accent, Color32::WHITE, 0.12),
                            accent_contrast_fg(accent),
                            None,
                            30.0,
                            11.5,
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

fn render_movie_library_card(
    ui: &mut egui::Ui,
    props: &TabViewProps<'_>,
    rec: &DownloadRecord,
    card_w: f32,
    actions: &mut Vec<TabAction>,
) {
    let ctx = ui.ctx().clone();
    let lang = props.lang;
    let card_bg = surface_card_color(props.theme_key);
    let elevated_bg = surface_elevated_color(props.theme_key);
    let accent = props.accent;
    let poster_h = card_w * 1.45;

    ui.vertical(|ui| {
        ui.set_width(card_w);
        ui.spacing_mut().item_spacing.y = 8.0;

        let (poster_rect, resp) =
            ui.allocate_exact_size(Vec2::new(card_w, poster_h), egui::Sense::click());
        let hover_e = animate_exp_bool(
            &ctx,
            ui.make_persistent_id(format!("dl_mv_h_{}", rec.id)),
            resp.hovered(),
            18.0,
            14.0,
            ctx.input(|i| i.stable_dt).clamp(0.001, 0.05),
        );
        draw_thumb(
            ui,
            poster_rect,
            rec.poster_path.as_deref(),
            &rec.title,
            Radius::CARD,
            card_bg,
        );
        if hover_e > 0.01 && !rec.file_missing {
            ui.painter().rect_filled(
                poster_rect,
                CornerRadius::same(Radius::CARD),
                Color32::from_rgba_unmultiplied(0, 0, 0, (110.0 * hover_e) as u8),
            );
            let play_circle = Rect::from_center_size(poster_rect.center(), Vec2::splat(44.0));
            ui.painter().circle_filled(
                play_circle.center(),
                22.0,
                with_alpha(accent, 0.92 * hover_e),
            );
            paint_icon(
                ui.painter(),
                play_circle.shrink(12.0),
                Icon::Play,
                with_alpha(accent_contrast_fg(accent), hover_e),
            );
        }
        // Corner badge: File missing or Quality
        let badge_pos = Pos2::new(poster_rect.left() + 8.0, poster_rect.top() + 8.0);
        if rec.file_missing {
            let txt = tr(lang, "downloads.file_missing");
            let g = ui
                .painter()
                .layout_no_wrap(txt.to_owned(), font_bold(10.5), Color32::WHITE);
            let br = Rect::from_min_size(badge_pos, Vec2::new(g.size().x + 12.0, 20.0));
            ui.painter().rect_filled(
                br,
                CornerRadius::same(Radius::BADGE),
                Color32::from_rgb(185, 28, 28),
            );
            ui.painter()
                .galley(Pos2::new(br.left() + 6.0, br.top() + 3.0), g, Color32::WHITE);
        } else {
            let g = ui
                .painter()
                .layout_no_wrap(rec.quality.clone(), font_bold(10.5), Palette::INK);
            let br = Rect::from_min_size(badge_pos, Vec2::new(g.size().x + 12.0, 20.0));
            ui.painter().rect_filled(
                br,
                CornerRadius::same(Radius::BADGE),
                Color32::from_rgba_unmultiplied(10, 10, 14, 210),
            );
            ui.painter()
                .galley(Pos2::new(br.left() + 6.0, br.top() + 3.0), g, Palette::INK);
        }

        if resp.hovered() && !rec.file_missing {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !rec.file_missing {
            actions.push(TabAction::PlayOffline(rec.id.clone()));
        }

        ui.label(
            egui::RichText::new(truncate_chars(&rec.title, 26))
                .font(font_bold(13.5))
                .color(Palette::INK),
        );
        let size_str = format_bytes(rec.total_bytes.unwrap_or(rec.downloaded_bytes));
        let year_str = rec.year.map(|y| format!("{y}  ·  ")).unwrap_or_default();
        ui.label(
            egui::RichText::new(format!("{year_str}{size_str}"))
                .font(font_regular(11.5))
                .color(Palette::INK_SECONDARY),
        );

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if rec.file_missing {
                if pressable_pill(
                    ui,
                    format!("dl_redl_{}", rec.id),
                    tr(lang, "downloads.redownload"),
                    Some(Icon::Refresh),
                    accent,
                    lerp_color(accent, Color32::WHITE, 0.12),
                    accent_contrast_fg(accent),
                    None,
                    26.0,
                    11.0,
                    true,
                )
                .clicked()
                {
                    actions.push(TabAction::Redownload(rec.id.clone()));
                }
            } else {
                if pressable_pill(
                    ui,
                    format!("dl_play_{}", rec.id),
                    tr(lang, "downloads.play"),
                    Some(Icon::Play),
                    elevated_bg,
                    HARBOR_SURFACE_HOVER,
                    Palette::INK,
                    Some(HARBOR_HAIRLINE),
                    26.0,
                    11.0,
                    true,
                )
                .clicked()
                {
                    actions.push(TabAction::PlayOffline(rec.id.clone()));
                }
                if pressable_pill(
                    ui,
                    format!("dl_rev_{}", rec.id),
                    "",
                    Some(Icon::Info),
                    elevated_bg,
                    HARBOR_SURFACE_HOVER,
                    Palette::INK_SECONDARY,
                    Some(HARBOR_HAIRLINE),
                    26.0,
                    11.0,
                    false,
                )
                .on_hover_text(tr(lang, "downloads.reveal_file"))
                .clicked()
                {
                    actions.push(TabAction::RevealFile(rec.id.clone()));
                }
            }
            if pressable_pill(
                ui,
                format!("dl_rm_{}", rec.id),
                "",
                Some(Icon::Trash),
                elevated_bg,
                Color32::from_rgba_unmultiplied(120, 28, 32, 180),
                Palette::INK_SECONDARY,
                Some(HARBOR_HAIRLINE),
                26.0,
                11.0,
                false,
            )
            .on_hover_text(tr(lang, "downloads.delete"))
            .clicked()
            {
                actions.push(TabAction::Delete {
                    id: rec.id.clone(),
                    delete_files: true,
                });
            }
        });
    });
}

fn render_series_library_card(
    ui: &mut egui::Ui,
    props: &TabViewProps<'_>,
    group_key: &str,
    eps: &[&DownloadRecord],
    avail_w: f32,
    actions: &mut Vec<TabAction>,
) {
    let ctx = ui.ctx().clone();
    let lang = props.lang;
    let elevated_bg = surface_elevated_color(props.theme_key);
    let card_bg = surface_card_color(props.theme_key);
    let accent = props.accent;
    let expanded = props.expanded_series.contains(group_key);

    let first = eps[0];
    let total_bytes: u64 = eps
        .iter()
        .filter(|r| !r.file_missing)
        .map(|r| r.total_bytes.unwrap_or(r.downloaded_bytes))
        .sum();
    let any_missing = eps.iter().any(|r| r.file_missing);

    let frame = egui::Frame::NONE
        .fill(elevated_bg)
        .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
        .corner_radius(CornerRadius::same(Radius::CARD))
        .inner_margin(egui::Margin::symmetric(16, 12));

    frame.show(ui, |ui| {
        ui.set_min_width((avail_w - 32.0).max(280.0));

        // Header toggle row
        let hdr_resp = ui.horizontal(|ui| {
            let (thumb_rect, _) =
                ui.allocate_exact_size(Vec2::new(48.0, 72.0), egui::Sense::hover());
            draw_thumb(
                ui,
                thumb_rect,
                first.poster_path.as_deref(),
                &first.title,
                Radius::BADGE,
                card_bg,
            );
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&first.title)
                            .font(font_bold(16.0))
                            .color(Palette::INK),
                    );
                    if any_missing {
                        render_meta_pill(
                            ui,
                            tr(lang, "downloads.file_missing"),
                            Color32::WHITE,
                            Color32::from_rgb(185, 28, 28),
                        );
                    }
                });
                let sub = format!(
                    "{} {}  ·  {}",
                    eps.len(),
                    tr(lang, "downloads.episodes_count"),
                    format_bytes(total_bytes)
                );
                ui.label(
                    egui::RichText::new(sub)
                        .font(font_regular(12.5))
                        .color(Palette::INK_SECONDARY),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (chev_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
                paint_icon(
                    ui.painter(),
                    chev_rect.shrink(4.0),
                    if expanded {
                        Icon::ChevronUp
                    } else {
                        Icon::ChevronDown
                    },
                    Palette::INK_SECONDARY,
                );
            });
        });

        let click_resp = ui.interact(
            hdr_resp.response.rect,
            ui.make_persistent_id(format!("dl_series_hdr_{group_key}")),
            egui::Sense::click(),
        );
        if click_resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if click_resp.clicked() {
            actions.push(TabAction::ToggleSeries(group_key.to_owned()));
        }

        // Expanded episode list
        if expanded {
            ui.add_space(10.0);
            ui.painter().line_segment(
                [
                    Pos2::new(ui.cursor().min.x, ui.cursor().min.y),
                    Pos2::new(ui.cursor().min.x + avail_w - 32.0, ui.cursor().min.y),
                ],
                Stroke::new(1.0_f32, HARBOR_HAIRLINE),
            );
            ui.add_space(8.0);

            for rec in eps {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let code = match (rec.season, rec.episode) {
                        (Some(s), Some(e)) => format!("S{s:02}E{e:02}"),
                        _ => "—".to_owned(),
                    };
                    ui.label(
                        egui::RichText::new(code)
                            .font(font_bold(12.5))
                            .color(Palette::INK_SECONDARY),
                    );
                    let ep_title = rec
                        .episode_title
                        .as_deref()
                        .unwrap_or(&rec.title);
                    ui.label(
                        egui::RichText::new(truncate_chars(ep_title, 44))
                            .font(font_regular(13.0))
                            .color(Palette::INK),
                    );
                    render_meta_pill(
                        ui,
                        &rec.quality,
                        Palette::INK_SECONDARY,
                        with_alpha(Palette::INK, 0.08),
                    );
                    if rec.file_missing {
                        render_meta_pill(
                            ui,
                            tr(lang, "downloads.file_missing"),
                            Color32::WHITE,
                            Color32::from_rgb(185, 28, 28),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format_bytes(
                                rec.total_bytes.unwrap_or(rec.downloaded_bytes),
                            ))
                            .font(font_regular(11.5))
                            .color(Palette::INK_MUTED),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if pressable_pill(
                            ui,
                            format!("dl_ep_del_{}", rec.id),
                            tr(lang, "downloads.delete"),
                            Some(Icon::Trash),
                            card_bg,
                            Color32::from_rgba_unmultiplied(120, 28, 32, 180),
                            Palette::INK_SECONDARY,
                            Some(HARBOR_HAIRLINE),
                            26.0,
                            11.0,
                            false,
                        )
                        .clicked()
                        {
                            actions.push(TabAction::Delete {
                                id: rec.id.clone(),
                                delete_files: true,
                            });
                        }

                        if rec.file_missing {
                            if pressable_pill(
                                ui,
                                format!("dl_ep_redl_{}", rec.id),
                                tr(lang, "downloads.redownload"),
                                Some(Icon::Refresh),
                                accent,
                                lerp_color(accent, Color32::WHITE, 0.12),
                                accent_contrast_fg(accent),
                                None,
                                26.0,
                                11.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::Redownload(rec.id.clone()));
                            }
                        } else {
                            if pressable_pill(
                                ui,
                                format!("dl_ep_rev_{}", rec.id),
                                tr(lang, "downloads.reveal_file"),
                                None,
                                card_bg,
                                HARBOR_SURFACE_HOVER,
                                Palette::INK_SECONDARY,
                                Some(HARBOR_HAIRLINE),
                                26.0,
                                11.0,
                                false,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::RevealFile(rec.id.clone()));
                            }
                            if pressable_pill(
                                ui,
                                format!("dl_ep_play_{}", rec.id),
                                tr(lang, "downloads.play"),
                                Some(Icon::Play),
                                accent,
                                lerp_color(accent, Color32::WHITE, 0.12),
                                accent_contrast_fg(accent),
                                None,
                                26.0,
                                11.0,
                                true,
                            )
                            .clicked()
                            {
                                actions.push(TabAction::PlayOffline(rec.id.clone()));
                            }
                        }
                    });
                });
                ui.add_space(6.0);
            }
        }
    });
}

// =============================================================================
// 7. SMART DOWNLOAD MODAL (DECOUPLED RENDERER + VELVETAPP ADAPTER)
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
    let accent = app.accent_color();

    let action = if let Some(modal) = app.download_modal.as_mut() {
        if modal.free_disk_bytes.is_none() {
            modal.free_disk_bytes = free_disk;
        }
        render_download_modal_view(ctx, modal, &lang, &theme_key, accent)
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
    accent: Color32,
) -> ModalAction {
    let mut action = ModalAction::None;

    // Keyboard shortcuts: Esc closes immediately; Enter confirms (skipping the opening frame).
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return ModalAction::Close;
    }
    let enter_pressed = !modal.just_opened && ctx.input(|i| i.key_pressed(egui::Key::Enter));

    let screen = ctx.screen_rect();
    let scrim = surface_scrim_color(theme_key);
    let panel_bg = surface_elevated_color(theme_key);
    let card_bg = surface_card_color(theme_key);

    // Subtle ease-out entrance (no scale(0), instant on reduced motion)
    let anim_t = if is_reduced_motion(ctx) {
        1.0
    } else {
        let p = progress(
            modal.opened_at.elapsed().as_secs_f32(),
            DurationToken::POPOVER_ENTER,
        );
        if p < 1.0 {
            ctx.request_repaint();
        }
        EASE_OUT.sample(p)
    };

    let bg_alpha = (205.0 * anim_t) as u8;
    let backdrop_color = Color32::from_rgba_unmultiplied(scrim.r(), scrim.g(), scrim.b(), bg_alpha);

    let mut backdrop_clicked = false;
    egui::Area::new(egui::Id::new("smart_download_modal_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(screen, CornerRadius::ZERO, backdrop_color);
            if resp.clicked() {
                backdrop_clicked = true;
            }
        });

    let modal_w = (screen.width() - 64.0).clamp(440.0, 660.0);
    let mut close_btn = false;
    let mut confirm_btn = false;

    egui::Area::new(egui::Id::new("smart_download_modal_panel"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            let frame = egui::Frame::NONE
                .fill(with_alpha(panel_bg, 0.98 * anim_t.max(0.05)))
                .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
                .corner_radius(CornerRadius::same(Radius::MODAL))
                .inner_margin(egui::Margin::same(24))
                .shadow(egui::Shadow {
                    offset: [0, 12],
                    blur: 32,
                    spread: 2,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, (140.0 * anim_t) as u8),
                });

            frame.show(ui, |ui| {
                ui.set_width(modal_w - 48.0);

                // ── Modal Header ────────────────────────────────────────────
                let title_key = match modal.mode {
                    DownloadModalMode::Movie => "dl_modal.title_movie",
                    DownloadModalMode::Episode => "dl_modal.title_episode",
                    DownloadModalMode::Season => "dl_modal.title_season",
                    DownloadModalMode::AllSeasons => "dl_modal.title_all_seasons",
                };
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(
                            egui::RichText::new(tr(lang, title_key))
                                .font(font_bold(20.0))
                                .color(Palette::INK),
                        );
                        let mut sub = modal.title.clone();
                        if let Some(y) = modal.year {
                            sub.push_str(&format!(" ({y})"));
                        }
                        match modal.mode {
                            DownloadModalMode::Episode => {
                                if let (Some(s), Some(e)) = (modal.season, modal.episode) {
                                    sub.push_str(&format!("  ·  S{s:02}E{e:02}"));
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
                                        "  ·  {} {s}",
                                        tr(lang, "detail.season")
                                    ));
                                }
                            }
                            _ => {}
                        }
                        ui.label(
                            egui::RichText::new(sub)
                                .font(font_regular(13.0))
                                .color(Palette::INK_SECONDARY),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        if pressable_pill(
                            ui,
                            "dl_modal_close_x",
                            "",
                            Some(Icon::Close),
                            card_bg,
                            HARBOR_SURFACE_HOVER,
                            Palette::INK_SECONDARY,
                            Some(HARBOR_HAIRLINE),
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

                ui.add_space(18.0);

                // ── Mode Body ───────────────────────────────────────────────
                if modal.is_batch_mode() {
                    render_modal_batch_body(ui, modal, lang, card_bg, accent);
                } else {
                    render_modal_single_body(ui, modal, lang, card_bg, accent);
                }

                ui.add_space(16.0);

                // ── Disk Space Bar + < 2 GB Warning ─────────────────────────
                render_modal_disk_guard(ui, modal, lang, card_bg, accent);

                ui.add_space(20.0);

                // ── Footer Buttons ──────────────────────────────────────────
                let can_confirm = modal.can_confirm();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;

                        let cta_label = if modal.is_batch_mode() {
                            let n = modal.selected_episode_count();
                            format!("{} ({n})", tr(lang, "dl_modal.queue_count"))
                        } else {
                            tr(lang, "dl_modal.queue_single").to_owned()
                        };
                        let cta_bg = if can_confirm {
                            accent
                        } else {
                            with_alpha(accent, 0.30)
                        };
                        let cta_fg = if can_confirm {
                            accent_contrast_fg(accent)
                        } else {
                            with_alpha(Palette::INK, 0.45)
                        };
                        let cta_resp = pressable_pill(
                            ui,
                            "dl_modal_confirm",
                            &cta_label,
                            None,
                            cta_bg,
                            if can_confirm {
                                lerp_color(accent, Color32::WHITE, 0.12)
                            } else {
                                cta_bg
                            },
                            cta_fg,
                            None,
                            36.0,
                            13.0,
                            true,
                        );
                        if can_confirm && cta_resp.clicked() {
                            confirm_btn = true;
                        }

                        if pressable_pill(
                            ui,
                            "dl_modal_cancel",
                            tr(lang, "dl_modal.cancel"),
                            None,
                            card_bg,
                            HARBOR_SURFACE_HOVER,
                            Palette::INK,
                            Some(HARBOR_HAIRLINE),
                            36.0,
                            13.0,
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
    card_bg: Color32,
    accent: Color32,
) {
    if modal.loading_sources {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Resolving sources…")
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

    // Quality chips
    ui.label(
        egui::RichText::new(tr(lang, "dl_modal.quality"))
            .font(font_bold(12.0))
            .color(Palette::INK_SECONDARY),
    );
    ui.add_space(6.0);
    let mut present_qualities: Vec<&'static str> = vec!["ALL"];
    for q in ["4K", "1440p", "1080p", "720p", "SD"] {
        if modal
            .sources
            .iter()
            .any(|s| normalize_quality_label(&s.quality) == q)
        {
            present_qualities.push(q);
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for q in present_qualities {
            let active = modal.selected_quality == q;
            let label = if q == "ALL" {
                tr(lang, "downloads.filter_all")
            } else {
                q
            };
            let bg = if active { Palette::INK } else { card_bg };
            let fg = if active {
                Color32::from_rgb(12, 12, 15)
            } else {
                Palette::INK_SECONDARY
            };
            if pressable_pill(
                ui,
                format!("dl_mq_{q}"),
                label,
                None,
                bg,
                if active {
                    Color32::from_rgb(230, 230, 235)
                } else {
                    HARBOR_SURFACE_HOVER
                },
                fg,
                if active { None } else { Some(HARBOR_HAIRLINE) },
                28.0,
                12.0,
                active,
            )
            .clicked()
            {
                modal.selected_quality = q.to_owned();
                modal.show_all_sources = true;
                // Auto-select first downloadable source matching this quality chip
                if let Some((idx, _)) = modal.sources.iter().enumerate().find(|(_, s)| {
                    is_source_downloadable(s)
                        && (q == "ALL" || normalize_quality_label(&s.quality) == q)
                }) {
                    modal.selected_source_idx = Some(idx);
                }
            }
        }
    });

    ui.add_space(14.0);

    // Selected source list / expandable switcher
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(tr(lang, "dl_modal.source"))
                .font(font_bold(12.0))
                .color(Palette::INK_SECONDARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggle_txt = if modal.show_all_sources {
                tr(lang, "dl_modal.hide")
            } else {
                tr(lang, "dl_modal.switch")
            };
            if ui
                .add(
                    egui::Label::new(
                        egui::RichText::new(toggle_txt)
                            .font(font_bold(11.5))
                            .color(accent),
                    )
                    .sense(egui::Sense::click()),
                )
                .clicked()
            {
                modal.show_all_sources = !modal.show_all_sources;
            }
        });
    });
    ui.add_space(6.0);

    let filter_q = modal.selected_quality.clone();
    let max_h = if modal.show_all_sources { 220.0 } else { 90.0 };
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
                    card_bg,
                    accent,
                    &mut modal.selected_source_idx,
                );
                ui.add_space(6.0);
            }
            if rendered == 0 {
                // Fall back to showing all sources (including HLS so users see why it's disabled)
                for (idx, src) in modal.sources.iter().enumerate() {
                    render_source_option_row(
                        ui,
                        idx,
                        src,
                        modal.selected_source_idx == Some(idx),
                        lang,
                        card_bg,
                        accent,
                        &mut modal.selected_source_idx,
                    );
                    ui.add_space(6.0);
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn render_source_option_row(
    ui: &mut egui::Ui,
    idx: usize,
    src: &StreamSource,
    selected: bool,
    lang: &str,
    card_bg: Color32,
    accent: Color32,
    selected_idx: &mut Option<usize>,
) {
    let is_hls = is_source_hls(src);
    let kind = source_download_kind(src);
    let kind_col = source_kind_color(kind);

    let bg = if selected && !is_hls {
        with_alpha(accent, 0.14)
    } else {
        card_bg
    };
    let border = if selected && !is_hls {
        accent
    } else {
        HARBOR_HAIRLINE
    };

    let frame = egui::Frame::NONE
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(Radius::CONTROL))
        .inner_margin(egui::Margin::symmetric(12, 10));

    let resp = frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;

            let text_col = if is_hls {
                Palette::INK_MUTED
            } else {
                Palette::INK
            };
            render_meta_pill(
                ui,
                source_kind_label(lang, kind),
                if is_hls { Palette::INK_MUTED } else { kind_col },
                with_alpha(if is_hls { Palette::INK_MUTED } else { kind_col }, 0.16),
            );
            render_meta_pill(
                ui,
                normalize_quality_label(&src.quality),
                text_col,
                with_alpha(Palette::INK, 0.08),
            );
            if is_hls {
                render_meta_pill(
                    ui,
                    tr(lang, "dl_modal.stream_only_hls"),
                    Palette::GOLD,
                    with_alpha(Palette::GOLD, 0.16),
                );
            }

            let mut meta_parts: Vec<String> = Vec::new();
            if let Some(c) = src.codec.as_deref() {
                meta_parts.push(c.to_owned());
            }
            if let Some(h) = src.hdr.as_deref() {
                meta_parts.push(h.to_owned());
            }
            if let Some(a) = src.audio.as_deref() {
                meta_parts.push(a.to_owned());
            }
            if kind == DownloadKind::P2p && src.seeders > 0 {
                meta_parts.push(format!("{} seeds", src.seeders));
            }
            let summary = if meta_parts.is_empty() {
                truncate_chars(&src.provider, 28)
            } else {
                meta_parts.join(" · ")
            };
            ui.label(
                egui::RichText::new(summary)
                    .font(font_regular(12.0))
                    .color(if is_hls {
                        Palette::INK_MUTED
                    } else {
                        Palette::INK_SECONDARY
                    }),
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
                            .font(font_bold(12.0))
                            .color(text_col),
                    );
                }
            });
        });
    });

    if !is_hls {
        let click = ui.interact(
            resp.response.rect,
            ui.make_persistent_id(format!("dl_src_row_{idx}")),
            egui::Sense::click(),
        );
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
    card_bg: Color32,
    accent: Color32,
) {
    // Target quality row
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            egui::RichText::new(tr(lang, "dl_modal.quality"))
                .font(font_bold(12.0))
                .color(Palette::INK_SECONDARY),
        );
        ui.add_space(4.0);
        let default_label = format!(
            "{} ({})",
            tr(lang, "dl_modal.match_default"),
            modal.default_quality_label
        );
        for (key, label) in [
            ("default", default_label.as_str()),
            ("4K", "4K"),
            ("1440p", "1440p"),
            ("1080p", "1080p"),
            ("720p", "720p"),
        ] {
            let active = modal.batch_quality == key;
            if pressable_pill(
                ui,
                format!("dl_bq_{key}"),
                label,
                None,
                if active { Palette::INK } else { card_bg },
                if active {
                    Color32::from_rgb(230, 230, 235)
                } else {
                    HARBOR_SURFACE_HOVER
                },
                if active {
                    Color32::from_rgb(12, 12, 15)
                } else {
                    Palette::INK_SECONDARY
                },
                if active { None } else { Some(HARBOR_HAIRLINE) },
                26.0,
                11.5,
                active,
            )
            .clicked()
            {
                modal.batch_quality = key.to_owned();
            }
        }
    });

    ui.add_space(10.0);

    // Source mode row + Select All / Deselect All
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for mode in [
            BatchSourceMode::BestAvailable,
            BatchSourceMode::DirectOnly,
            BatchSourceMode::P2pOnly,
        ] {
            let active = modal.batch_source_mode == mode;
            if pressable_pill(
                ui,
                format!("dl_bsm_{mode:?}"),
                tr(lang, mode.i18n_key()),
                None,
                if active {
                    with_alpha(accent, 0.22)
                } else {
                    card_bg
                },
                HARBOR_SURFACE_HOVER,
                if active {
                    Palette::INK
                } else {
                    Palette::INK_SECONDARY
                },
                Some(if active { accent } else { HARBOR_HAIRLINE }),
                26.0,
                11.5,
                active,
            )
            .clicked()
            {
                modal.batch_source_mode = mode;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if pressable_pill(
                ui,
                "dl_batch_none",
                tr(lang, "dl_modal.deselect_all"),
                None,
                card_bg,
                HARBOR_SURFACE_HOVER,
                Palette::INK_SECONDARY,
                Some(HARBOR_HAIRLINE),
                24.0,
                11.0,
                false,
            )
            .clicked()
            {
                modal.deselect_all();
            }
            if pressable_pill(
                ui,
                "dl_batch_all",
                tr(lang, "dl_modal.select_all"),
                None,
                card_bg,
                HARBOR_SURFACE_HOVER,
                Palette::INK,
                Some(HARBOR_HAIRLINE),
                24.0,
                11.0,
                true,
            )
            .clicked()
            {
                modal.select_all_available();
            }
        });
    });

    ui.add_space(12.0);

    // Episode checklist
    if modal.loading_checklist {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Loading episodes…")
                    .font(font_regular(13.0))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("dl_modal_checklist_scroll")
        .max_height(260.0)
        .show(ui, |ui| {
            let mut prev_season: Option<u32> = None;
            for (idx, ep) in modal.checklist.iter_mut().enumerate() {
                if modal.mode == DownloadModalMode::AllSeasons && prev_season != Some(ep.season) {
                    if prev_season.is_some() {
                        ui.add_space(8.0);
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {}",
                            tr(lang, "detail.season"),
                            ep.season
                        ))
                        .font(font_bold(12.5))
                        .color(Palette::INK_SECONDARY),
                    );
                    ui.add_space(4.0);
                    prev_season = Some(ep.season);
                }

                let row_bg = if ep.already_downloaded {
                    with_alpha(card_bg, 0.55)
                } else if ep.selected {
                    with_alpha(accent, 0.10)
                } else {
                    card_bg
                };
                egui::Frame::NONE
                    .fill(row_bg)
                    .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
                    .corner_radius(CornerRadius::same(Radius::CONTROL))
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            if ep.already_downloaded {
                                ui.add_enabled(false, egui::Checkbox::without_text(&mut false));
                            } else {
                                ui.push_id(format!("dl_chk_{idx}"), |ui| {
                                    ui.checkbox(&mut ep.selected, "");
                                });
                            }
                            ui.label(
                                egui::RichText::new(format!("S{:02}E{:02}", ep.season, ep.episode))
                                    .font(font_bold(12.0))
                                    .color(if ep.already_downloaded {
                                        Palette::INK_MUTED
                                    } else {
                                        Palette::INK_SECONDARY
                                    }),
                            );
                            ui.label(
                                egui::RichText::new(truncate_chars(&ep.title, 40))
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
                                        render_meta_pill(
                                            ui,
                                            tr(lang, "dl_modal.already_downloaded"),
                                            Palette::EMERALD,
                                            with_alpha(Palette::EMERALD, 0.16),
                                        );
                                    } else if let Some(mins) = ep.runtime_mins {
                                        ui.label(
                                            egui::RichText::new(format!("{mins}m"))
                                                .font(font_regular(11.5))
                                                .color(Palette::INK_MUTED),
                                        );
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(5.0);
            }
        });
}

fn render_modal_disk_guard(
    ui: &mut egui::Ui,
    modal: &DownloadModalState,
    lang: &str,
    card_bg: Color32,
    accent: Color32,
) {
    let blocked = modal.is_disk_blocked();
    let est = modal.estimated_bytes();
    let free = modal.free_disk_bytes;

    if let Some(free_b) = free {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(tr(lang, "dl_modal.disk_space"))
                    .font(font_bold(11.5))
                    .color(Palette::INK_SECONDARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut label = format!("{} {}", format_gb(free_b), tr(lang, "downloads.gb_free"));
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
        ui.add_space(4.0);
        let avail_w = ui.available_width();
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 4.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, CornerRadius::same(2), card_bg);
        if let Some(est_b) = est {
            let ratio = if free_b == 0 {
                1.0
            } else {
                (est_b as f32 / free_b as f32).clamp(0.02, 1.0)
            };
            let fill = Rect::from_min_size(
                bar_rect.min,
                Vec2::new(bar_rect.width() * ratio, bar_rect.height()),
            );
            ui.painter().rect_filled(
                fill,
                CornerRadius::same(2),
                if blocked {
                    Color32::from_rgb(239, 68, 68)
                } else {
                    accent
                },
            );
        }
    }

    if blocked {
        ui.add_space(10.0);
        let warn_col = Color32::from_rgb(245, 158, 11);
        egui::Frame::NONE
            .fill(with_alpha(warn_col, 0.12))
            .stroke(Stroke::new(1.0_f32, with_alpha(warn_col, 0.45)))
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
// 8. HEADLESS EGUI TESTS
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
    fn downloads_tab_renders_empty_state_cleanly() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let expanded = HashSet::new();
        let props = TabViewProps {
            lang: "en",
            theme_key: "pure_black",
            accent: Palette::ACCENT,
            downloads: &[],
            filter: DownloadsFilter::All,
            expanded_series: &expanded,
            free_disk_bytes: Some(50 * 1024 * 1024 * 1024),
        };
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let acts = render_downloads_tab_view(ui, &props);
                assert!(acts.is_empty());
            });
        });
        assert!(!out.shapes.is_empty());
    }

    #[test]
    fn downloads_tab_renders_queue_and_completed_filters() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let downloads = vec![
            test_record(
                "movie:1",
                1,
                "movie",
                "Active Movie",
                DownloadStatus::Downloading,
                None,
                None,
                false,
            ),
            test_record(
                "movie:2",
                2,
                "movie",
                "Done Movie",
                DownloadStatus::Completed,
                None,
                None,
                false,
            ),
            test_record(
                "movie:3",
                3,
                "movie",
                "Missing Movie",
                DownloadStatus::Completed,
                None,
                None,
                true,
            ),
            test_record(
                "tv:10:s01e01",
                10,
                "tv",
                "Severance",
                DownloadStatus::Completed,
                Some(1),
                Some(1),
                false,
            ),
            test_record(
                "tv:20:s01e01",
                20,
                "anime",
                "Frieren",
                DownloadStatus::Completed,
                Some(1),
                Some(1),
                false,
            ),
        ];

        assert!(DownloadsFilter::Movies.matches_media_type("movie"));
        assert!(!DownloadsFilter::Movies.matches_media_type("tv"));
        assert!(DownloadsFilter::Shows.matches_media_type("tv"));
        assert!(DownloadsFilter::Anime.matches_media_type("anime"));

        let mut expanded = HashSet::new();
        expanded.insert("tv:10".to_owned());

        for filter in [
            DownloadsFilter::All,
            DownloadsFilter::Movies,
            DownloadsFilter::Shows,
            DownloadsFilter::Anime,
        ] {
            let props = TabViewProps {
                lang: "en",
                theme_key: "pure_black",
                accent: Palette::ACCENT,
                downloads: &downloads,
                filter,
                expanded_series: &expanded,
                free_disk_bytes: Some(80 * 1024 * 1024 * 1024),
            };
            let out = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = render_downloads_tab_view(ui, &props);
                });
            });
            assert!(!out.shapes.is_empty());
        }
    }

    #[test]
    fn smart_modal_skips_hls_and_renders_disabled_badge() {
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
        // Auto-picker must choose the non-HLS MKV source (index 1) despite lower score.
        assert_eq!(modal.selected_source_idx, Some(1));
        assert!(modal.selected_source().is_some());
        modal.show_all_sources = true;

        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let act = render_download_modal_view(ctx, &mut modal, "en", "pure_black", Palette::ACCENT);
            assert_eq!(act, ModalAction::None);
        });
        assert!(!out.shapes.is_empty());
    }

    #[test]
    fn smart_modal_season_checklist_and_low_disk_guard() {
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
            Some(1024 * 1024 * 1024), // 1 GB free -> blocked by < 2 GB guard
        );
        assert_eq!(modal.selected_episode_count(), 1);
        assert!(modal.is_disk_blocked());
        assert!(!modal.can_confirm());

        modal.select_all_available();
        assert_eq!(modal.selected_episode_count(), 2); // skips already_downloaded ep 1
        modal.deselect_all();
        assert_eq!(modal.selected_episode_count(), 0);

        modal.select_all_available();
        modal.free_disk_bytes = Some(100 * 1024 * 1024 * 1024);
        assert!(!modal.is_disk_blocked());
        assert!(modal.can_confirm());

        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            let act = render_download_modal_view(ctx, &mut modal, "en", "pure_black", Palette::ACCENT);
            assert_eq!(act, ModalAction::None);
        });
        assert!(!out.shapes.is_empty());
    }
}
