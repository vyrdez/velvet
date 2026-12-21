//! M3 Taste Onboarding UI — Full-bleed OLED-dark Genre-Browser poster picker for building a
//! profile's initial taste vector before entering the personalized Home feed.
//!
//! Strictly decoupled from `VelvetApp`: `render_onboarding` operates on
//! `(&mut OnboardingState, &mut ImageCache, &mut egui::Ui)` and returns an `OnboardingAction`.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use velvet_core::models::MediaItem;

use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::{ImageCache, cover_uv};
use crate::motion::{animate_exp_bool, ease_out_quint, is_reduced_motion, stagger_progress};
use crate::theme::{
    HARBOR_HAIRLINE, LayoutScale, Palette, Radius, SURFACE_PURE_BLACK, Space, cinema_button,
    font_bold, font_regular, glass_dropdown_frame, glass_dropdown_open_t,
    glass_dropdown_snap_closed, lerp_color, padded_section, paint_elevation_shadow,
    paint_focus_ring, paint_glass_dropdown_row, paint_glass_dropdown_trigger, paint_rounded_image,
    paint_skeleton_rect, paint_vertical_gradient_rounded, surface_canvas_color, surface_card_color,
    surface_elevated_color, surface_scrim_color, truncate_chars, with_alpha,
};
use crate::ui::browse::{
    BrowseMediaType, BrowseRegionTab, MOVIE_GENRES, TV_GENRES, regional_tabs_for_country,
    surface_theme_from_canvas,
};

fn live_surface_theme(ctx: &egui::Context) -> &'static str {
    ctx.data(|d| d.get_temp::<&'static str>(egui::Id::new("velvet_live_surface_theme")))
        .unwrap_or("pure_black")
}
const MIN_SELECTIONS: usize = 3;
const STAGGER_STEP_SECS: f32 = 0.045; // 45ms stagger, capped at 8 items in `stagger_progress`
const ENTRANCE_DURATION_SECS: f32 = 0.24; // 240ms ease_out_quint
const REDUCED_ENTRANCE_SECS: f32 = 0.14; // <= 140ms opacity-only under reduced motion
const BOTTOM_BAR_HEIGHT: f32 = 80.0;
const SKELETON_COUNT: usize = 18;
const SCROLLBAR_CLEARANCE_PX: f32 = 12.0;
const INFINITE_SCROLL_THRESHOLD_PX: f32 = 360.0;

/// Sort modes available in the onboarding `Sort by ▾` matte dropdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnboardingSort {
    #[default]
    Popular,
    LeastPopular,
    TopRated,
    LowestRated,
    Newest,
    Oldest,
    TitleAsc,
    TitleDesc,
    MostVoted,
}

impl OnboardingSort {
    pub const ALL: &'static [OnboardingSort] = &[
        Self::Popular,
        Self::LeastPopular,
        Self::TopRated,
        Self::LowestRated,
        Self::Newest,
        Self::Oldest,
        Self::TitleAsc,
        Self::TitleDesc,
        Self::MostVoted,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Popular => "Most Popular",
            Self::LeastPopular => "Least Popular",
            Self::TopRated => "Highest Rated",
            Self::LowestRated => "Lowest Rated",
            Self::Newest => "Newest First",
            Self::Oldest => "Oldest First",
            Self::TitleAsc => "Title A–Z",
            Self::TitleDesc => "Title Z–A",
            Self::MostVoted => "Most Voted",
        }
    }

    pub fn tmdb_sort_by(self, media_type: BrowseMediaType) -> &'static str {
        match (self, media_type) {
            (Self::Popular, _) => "popularity.desc",
            (Self::LeastPopular, _) => "popularity.asc",
            (Self::TopRated, _) => "vote_average.desc",
            (Self::LowestRated, _) => "vote_average.asc",
            (Self::Newest, BrowseMediaType::Movie) => "primary_release_date.desc",
            (Self::Newest, BrowseMediaType::Tv) => "first_air_date.desc",
            (Self::Oldest, BrowseMediaType::Movie) => "primary_release_date.asc",
            (Self::Oldest, BrowseMediaType::Tv) => "first_air_date.asc",
            (Self::TitleAsc, BrowseMediaType::Movie) => "title.asc",
            (Self::TitleAsc, BrowseMediaType::Tv) => "name.asc",
            (Self::TitleDesc, BrowseMediaType::Movie) => "title.desc",
            (Self::TitleDesc, BrowseMediaType::Tv) => "name.desc",
            (Self::MostVoted, _) => "vote_count.desc",
        }
    }
}

/// Live TMDB discover fetch request emitted via `OnboardingState::pending_fetch`
/// whenever the user changes Media Type, Genre, Sort, or scrolls near the end of the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnboardingFetchRequest {
    pub media_type: BrowseMediaType,
    pub genre_id: Option<u64>,
    pub region: Option<BrowseRegionTab>,
    pub sort_by: &'static str,
    pub page: u32,
}

/// Persistent UI state for the M3 taste onboarding poster-selection screen.
pub struct OnboardingState {
    pub profile_id: i64,
    pub profile_name: String,
    pub catalog: Vec<MediaItem>,
    pub loading: bool,
    pub selected: HashSet<(String, u64)>,
    pub entered_at: Instant,
    /// Full `MediaItem` snapshots for selected titles so picks survive media-type, genre,
    /// and pagination catalog refreshes.
    pub selected_items: HashMap<(String, u64), MediaItem>,
    /// Active media-type tab (`Movies` or `TV Shows`).
    pub media_type: BrowseMediaType,
    /// Active TMDB genre filter (`None` = `All`).
    pub selected_genre: Option<u64>,
    /// Active regional/country filter tab (`None` = none).
    pub selected_region: Option<BrowseRegionTab>,
    /// Auto-detected/overridden ISO country code for the local regional tab.
    pub detected_country_code: Option<String>,
    /// Region-specific items fetched while `selected_region.is_some()`.
    pub region_catalog: Vec<MediaItem>,
    /// Active sort order in the `Sort by ▾` dropdown.
    pub sort: OnboardingSort,
    /// Whether the floating `Sort by ▾` dropdown panel is open.
    pub sort_menu_open: bool,
    /// Compact quick-filter search query (`Filter titles...`).
    pub search_query: String,
    /// Current discover page loaded for the active filter combination.
    pub page: u32,
    /// Whether additional discover pages can be fetched on scroll.
    pub has_more: bool,
    /// True while a background discover/pagination fetch is in flight.
    pub fetching_catalog: bool,
    /// Pending live TMDB discover fetch request for `app.rs` to drain via `take_pending_fetch()`.
    pub pending_fetch: Option<OnboardingFetchRequest>,
    /// Active UI language code (`en`, `id`, `es`, `fr`, `de`, `ja`) synced from `VelvetApp`.
    pub lang: String,
    /// Active user accent color synced from `VelvetApp`.
    pub accent: Color32,
    /// Active surface canvas color synced from `VelvetApp`.
    pub canvas_bg: Color32,
}

impl OnboardingState {
    pub fn new(profile_id: i64, profile_name: String, catalog: Vec<MediaItem>) -> Self {
        let loading = catalog.is_empty();
        Self {
            profile_id,
            profile_name,
            catalog,
            loading,
            selected: HashSet::new(),
            entered_at: Instant::now(),
            selected_items: HashMap::new(),
            media_type: BrowseMediaType::Movie,
            selected_genre: None,
            selected_region: None,
            detected_country_code: None,
            region_catalog: Vec::new(),
            sort: OnboardingSort::default(),
            sort_menu_open: false,
            search_query: String::new(),
            page: 1,
            has_more: true,
            fetching_catalog: false,
            pending_fetch: None,
            lang: "en".to_owned(),
            accent: Palette::ACCENT,
            canvas_bg: SURFACE_PURE_BLACK,
        }
    }

    pub fn tmdb_sort_by(&self) -> &'static str {
        self.sort.tmdb_sort_by(self.media_type)
    }

    /// Drains any pending live catalog fetch request queued by UI interactions.
    pub fn take_pending_fetch(&mut self) -> Option<OnboardingFetchRequest> {
        self.pending_fetch.take()
    }

    /// Queues a live TMDB discover fetch for the current `(media_type, selected_genre, sort)` state.
    pub fn queue_fetch(&mut self, page: u32) {
        self.pending_fetch = Some(OnboardingFetchRequest {
            media_type: self.media_type,
            genre_id: self.selected_genre,
            region: self.selected_region.clone(),
            sort_by: self.tmdb_sort_by(),
            page,
        });
    }

    /// Merges newly fetched discover titles into `catalog` (or `region_catalog`), deduplicating by `(media_type, id)`.
    pub fn merge_catalog(&mut self, items: Vec<MediaItem>, page: u32, has_more: bool) {
        let target = if self.selected_region.is_some() {
            &mut self.region_catalog
        } else {
            &mut self.catalog
        };
        if page == 1 && self.selected_region.is_some() {
            target.clear();
        }
        let mut seen: HashSet<(String, u64)> = target
            .iter()
            .map(|item| (item.media_type.clone(), item.id))
            .collect();
        for item in items {
            let key = (item.media_type.clone(), item.id);
            if seen.insert(key) {
                target.push(item);
            }
        }
        self.page = page;
        self.has_more = has_more;
        self.loading = false;
        self.fetching_catalog = false;
    }

    /// Toggles selection for `item`, keeping `selected` and `selected_items` synchronized.
    pub fn toggle_selection(&mut self, item: &MediaItem) {
        let key = (item.media_type.clone(), item.id);
        if self.selected.remove(&key) {
            self.selected_items.remove(&key);
        } else {
            self.selected.insert(key.clone());
            self.selected_items.insert(key, item.clone());
        }
    }

    /// Clears all selected titles.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
        self.selected_items.clear();
    }

    /// Returns true once the user has selected at least `MIN_SELECTIONS` (3) titles.
    pub fn is_ready(&self) -> bool {
        self.selected.len() >= MIN_SELECTIONS
    }

    /// Collects all selected `MediaItem`s, preserving picks made across tabs/genres.
    pub fn collect_selected_items(&self) -> Vec<MediaItem> {
        let mut out = Vec::with_capacity(self.selected.len());
        let mut included = HashSet::with_capacity(self.selected.len());

        for item in &self.catalog {
            let key = (item.media_type.clone(), item.id);
            if self.selected.contains(&key) && included.insert(key) {
                out.push(item.clone());
            }
        }
        for (key, item) in &self.selected_items {
            if self.selected.contains(key) && included.insert(key.clone()) {
                out.push(item.clone());
            }
        }
        out
    }

    /// Filters and sorts `catalog` locally for the active `media_type`, `selected_genre`,
    /// `search_query`, and `sort`.
    pub fn filtered_catalog(&self) -> Vec<&MediaItem> {
        let target_type = self.media_type.as_tmdb_str();
        let query = self.search_query.trim().to_ascii_lowercase();
        let source = if self.selected_region.is_some() {
            &self.region_catalog
        } else {
            &self.catalog
        };
        let exclude_animation = matches!(
            self.selected_region,
            Some(BrowseRegionTab::Japanese | BrowseRegionTab::Asian)
        );

        let mut items: Vec<&MediaItem> = source
            .iter()
            .filter(|item| item.media_type.eq_ignore_ascii_case(target_type))
            .filter(|item| !exclude_animation || !item.genre_ids.contains(&16))
            .filter(|item| {
                if self.selected_region.is_some() {
                    return true;
                }
                match self.selected_genre {
                    Some(gid) => {
                        if self.media_type == BrowseMediaType::Tv {
                            match gid {
                                28 | 12 => {
                                    item.genre_ids.contains(&gid) || item.genre_ids.contains(&10759)
                                }
                                878 | 14 => {
                                    item.genre_ids.contains(&gid) || item.genre_ids.contains(&10765)
                                }
                                _ => item.genre_ids.contains(&gid),
                            }
                        } else {
                            item.genre_ids.contains(&gid)
                        }
                    }
                    None => true,
                }
            })
            .filter(|item| {
                if query.is_empty() {
                    true
                } else {
                    item.title.to_ascii_lowercase().contains(&query)
                }
            })
            .collect();

        match self.sort {
            OnboardingSort::Popular => {}
            OnboardingSort::LeastPopular => {
                items.reverse();
            }
            OnboardingSort::TopRated => {
                items.sort_by(|a, b| {
                    b.rating
                        .partial_cmp(&a.rating)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| b.vote_count.cmp(&a.vote_count))
                });
            }
            OnboardingSort::LowestRated => {
                items.sort_by(|a, b| {
                    a.rating
                        .partial_cmp(&b.rating)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.vote_count.cmp(&b.vote_count))
                });
            }
            OnboardingSort::Newest => {
                items.sort_by(|a, b| {
                    let da = a
                        .release_date
                        .as_deref()
                        .or(a.year.as_deref())
                        .unwrap_or("");
                    let db = b
                        .release_date
                        .as_deref()
                        .or(b.year.as_deref())
                        .unwrap_or("");
                    db.cmp(da)
                });
            }
            OnboardingSort::Oldest => {
                items.sort_by(|a, b| {
                    let da = a
                        .release_date
                        .as_deref()
                        .or(a.year.as_deref())
                        .unwrap_or("");
                    let db = b
                        .release_date
                        .as_deref()
                        .or(b.year.as_deref())
                        .unwrap_or("");
                    da.cmp(db)
                });
            }
            OnboardingSort::MostVoted => {
                items.sort_by_key(|a| std::cmp::Reverse(a.vote_count));
            }
            OnboardingSort::TitleAsc => {
                items.sort_by(|a, b| {
                    a.title
                        .to_ascii_lowercase()
                        .cmp(&b.title.to_ascii_lowercase())
                });
            }
            OnboardingSort::TitleDesc => {
                items.sort_by(|a, b| {
                    b.title
                        .to_ascii_lowercase()
                        .cmp(&a.title.to_ascii_lowercase())
                });
            }
        }

        items
    }
}

/// Action emitted by `render_onboarding` back to the host application.
#[derive(Debug, Clone)]
pub enum OnboardingAction {
    None,
    /// User selected at least 3 titles and clicked Continue.
    Completed(Vec<MediaItem>),
    /// User clicked "Skip for now".
    Skipped,
}

/// Renders the full-bleed taste onboarding screen with Genre-Browser top bar (Movies / TV Shows
/// underline tabs + Sort dropdown), genre underline filter bar + quick search, responsive 2:3
/// poster grid with generous scrollbar clearance, and frosted sticky bottom action bar.
pub fn render_onboarding(
    state: &mut OnboardingState,
    images: &mut ImageCache,
    ui: &mut egui::Ui,
) -> OnboardingAction {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let elapsed = state.entered_at.elapsed().as_secs_f32();
    let underline_anim_time = if reduced { 0.0 } else { 0.18 };

    // Idle repaint discipline: drive entrance frames only until the last staggered item settles.
    let entrance_total = if reduced {
        REDUCED_ENTRANCE_SECS
    } else {
        8.0 * STAGGER_STEP_SECS + ENTRANCE_DURATION_SECS
    };
    if elapsed < entrance_total {
        ctx.request_repaint();
    }

    let full_rect = ui.available_rect_before_wrap();
    let full_w = full_rect.width().max(320.0);
    let portrait = crate::theme::is_android_portrait(&ctx);
    let safe_top = crate::theme::android_safe_top_inset(&ctx);
    let safe_bottom = crate::theme::android_safe_bottom_inset(&ctx);
    let layout = LayoutScale::for_viewport(full_w);
    let active_gutter = if portrait { 16.0 } else { layout.gutter_x };
    let lang = state.lang.clone();
    let accent = state.accent;
    let surface_key = surface_theme_from_canvas(state.canvas_bg);
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new("velvet_live_accent"), accent);
        d.insert_temp(egui::Id::new("velvet_live_surface_theme"), surface_key);
    });

    // Full-bleed themed surface canvas
    ui.painter()
        .rect_filled(full_rect, CornerRadius::ZERO, surface_canvas_color(surface_key));

    let bar_h = if portrait { 66.0 + safe_bottom } else { BOTTOM_BAR_HEIGHT };
    let bar_rect = Rect::from_min_max(
        Pos2::new(
            full_rect.left(),
            (full_rect.bottom() - bar_h).max(full_rect.top()),
        ),
        full_rect.max,
    );

    // Header entrance (index 0)
    let hdr_t = if reduced {
        (elapsed / REDUCED_ENTRANCE_SECS).clamp(0.0, 1.0)
    } else {
        ease_out_quint((elapsed / ENTRANCE_DURATION_SECS).clamp(0.0, 1.0))
    };

    let onboarding_entry_key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        state.entered_at.hash(&mut h);
        h.finish()
    };
    let (entry_alpha, entry_y) = crate::theme::page_entry_progress(
        &ctx,
        egui::Id::new("page_entry_onboarding"),
        onboarding_entry_key,
        0.20,
    );
    ui.multiply_opacity(entry_alpha);
    if entry_y > 0.01 {
        ui.add_space(entry_y);
    }

    ui.add_space(if portrait { safe_top + 10.0 } else { Space::LG });

    // ── Row 1: Top Header (Left: Wordmark + Title + Subtitle; Right: Movies | TV Shows + Sort by) ──
    let mut sort_trigger_rect: Option<Rect> = None;
    let mut sort_trigger_clicked = false;

    padded_section(ui, active_gutter, |ui, content_w| {
        let wordmark_color = with_alpha(accent, hdr_t);
        let title_color = with_alpha(Palette::INK, hdr_t);
        let subtitle_color = with_alpha(Palette::INK_SECONDARY, hdr_t);

        if portrait {
            // Compact mobile-first stacked header
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(
                    egui::RichText::new("VELVET")
                        .font(font_bold(13.0))
                        .color(wordmark_color)
                        .extra_letter_spacing(2.8),
                );
                ui.label(
                    egui::RichText::new(crate::i18n::tr(&lang, "onboarding.title"))
                        .font(font_bold(22.0))
                        .color(title_color),
                );
                let subtitle = format!(
                    "Tailoring Velvet for {} — pick 3+ titles you love.",
                    state.profile_name
                );
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(font_regular(12.5))
                        .color(subtitle_color),
                );
            });
            ui.add_space(10.0);

            let mut active_media_rect: Option<Rect> = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let movie_active = state.media_type == BrowseMediaType::Movie;
                let movie_resp = render_underline_tab(
                    ui,
                    "onboarding_media_tab",
                    crate::i18n::tr(&lang, "nav.movies"),
                    movie_active,
                    14.0,
                    dt,
                );
                if movie_active {
                    active_media_rect = Some(movie_resp.rect);
                }
                if movie_resp.clicked() && !movie_active {
                    state.media_type = BrowseMediaType::Movie;
                    state.selected_genre = None;
                    state.selected_region = None;
                    state.region_catalog.clear();
                    state.sort_menu_open = false;
                    state.page = 1;
                    state.has_more = true;
                    state.queue_fetch(1);
                }

                let tv_active = state.media_type == BrowseMediaType::Tv;
                let tv_resp = render_underline_tab(
                    ui,
                    "onboarding_media_tab",
                    crate::i18n::tr(&lang, "nav.tv_shows"),
                    tv_active,
                    14.0,
                    dt,
                );
                if tv_active {
                    active_media_rect = Some(tv_resp.rect);
                }
                if tv_resp.clicked() && !tv_active {
                    state.media_type = BrowseMediaType::Tv;
                    state.selected_genre = None;
                    state.selected_region = None;
                    state.region_catalog.clear();
                    state.sort_menu_open = false;
                    state.page = 1;
                    state.has_more = true;
                    state.queue_fetch(1);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let sort_label = state.sort.label().to_string();
                    let trigger_resp = paint_glass_dropdown_trigger(
                        ui,
                        egui::Id::new("onboarding_sort_trigger"),
                        &sort_label,
                        state.sort_menu_open,
                        110.0,
                    );
                    sort_trigger_rect = Some(trigger_resp.rect);
                    if trigger_resp.clicked() {
                        state.sort_menu_open = !state.sort_menu_open;
                        sort_trigger_clicked = true;
                    }
                });
            });
            if let Some(trect) = active_media_rect {
                let ind_rect = Rect::from_min_size(
                    Pos2::new(trect.left(), trect.bottom() + 3.0),
                    Vec2::new(trect.width().max(12.0), 2.0),
                );
                ui.painter()
                    .rect_filled(ind_rect, CornerRadius::same(1), accent);
            }

            ui.add_space(10.0);
            render_quick_filter_input(ui, &mut state.search_query, content_w);
            ui.add_space(8.0);

            // Horizontally scrollable single-row genre strip in portrait
            let genres = match state.media_type {
                BrowseMediaType::Movie => MOVIE_GENRES,
                BrowseMediaType::Tv => TV_GENRES,
            };
            let regional_tabs = regional_tabs_for_country(
                state.detected_country_code.as_deref(),
                state.media_type,
            );
            egui::ScrollArea::horizontal()
                .id_salt(("onboarding_portrait_genres", state.media_type.as_tmdb_str()))
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.0;
                        for opt in genres {
                            let active =
                                state.selected_region.is_none() && state.selected_genre == opt.id;
                            let resp = render_underline_tab(
                                ui,
                                ("onboarding_genre_tab", state.media_type.as_tmdb_str()),
                                opt.label,
                                active,
                                13.5,
                                dt,
                            );
                            if active {
                                let ind_rect = Rect::from_min_max(
                                    Pos2::new(resp.rect.left(), resp.rect.bottom() + 2.0),
                                    Pos2::new(resp.rect.right(), resp.rect.bottom() + 4.0),
                                );
                                ui.painter()
                                    .rect_filled(ind_rect, CornerRadius::same(1), accent);
                            }
                            if resp.clicked() && !active {
                                state.selected_genre = opt.id;
                                state.selected_region = None;
                                state.region_catalog.clear();
                                state.sort_menu_open = false;
                                state.page = 1;
                                state.has_more = true;
                                state.queue_fetch(1);
                            }
                        }
                        for (region_tab, label) in &regional_tabs {
                            let active = state.selected_region.as_ref() == Some(region_tab);
                            let resp = render_underline_tab(
                                ui,
                                ("onboarding_region_tab", label.as_str()),
                                label,
                                active,
                                13.5,
                                dt,
                            );
                            if active {
                                let ind_rect = Rect::from_min_max(
                                    Pos2::new(resp.rect.left(), resp.rect.bottom() + 2.0),
                                    Pos2::new(resp.rect.right(), resp.rect.bottom() + 4.0),
                                );
                                ui.painter()
                                    .rect_filled(ind_rect, CornerRadius::same(1), accent);
                            }
                            if resp.clicked() && !active {
                                state.selected_genre = None;
                                state.selected_region = Some(region_tab.clone());
                                state.region_catalog.clear();
                                state.sort_menu_open = false;
                                state.page = 1;
                                state.has_more = true;
                                state.queue_fetch(1);
                            }
                        }
                    });
                });
            ui.add_space(4.0);
        } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = Space::MD;

            // Left identity block
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new("VELVET")
                        .font(font_bold(15.0))
                        .color(wordmark_color)
                        .extra_letter_spacing(3.2),
                );
                ui.add_space(2.0);
                let title_size = if full_w >= 1680.0 { 34.0 } else { 28.0 };
                ui.label(
                    egui::RichText::new(crate::i18n::tr(&lang, "onboarding.title"))
                        .font(font_bold(title_size))
                        .color(title_color),
                );
                let subtitle = format!(
                    "Tailoring Velvet for {} \u{2014} we'll build your home feed from these.",
                    state.profile_name
                );
                ui.label(
                    egui::RichText::new(subtitle)
                        .font(font_regular(layout.body_size))
                        .color(subtitle_color),
                );
            });

            // Right-aligned Movies | TV Shows sliding-underline tabs + Sort by ▾ dropdown
            let mut active_media_rect: Option<Rect> = None;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                // Sort dropdown trigger (far right)
                let sort_label = format!(
                    "{}: {}",
                    crate::i18n::tr(&lang, "browse.sort_by"),
                    state.sort.label()
                );
                let trigger_resp = paint_glass_dropdown_trigger(
                    ui,
                    egui::Id::new("onboarding_sort_trigger"),
                    &sort_label,
                    state.sort_menu_open,
                    132.0,
                );
                sort_trigger_rect = Some(trigger_resp.rect);
                if trigger_resp.clicked() {
                    state.sort_menu_open = !state.sort_menu_open;
                    sort_trigger_clicked = true;
                }

                ui.add_space(Space::LG);

                // TV Shows tab (right of Movies)
                let tv_active = state.media_type == BrowseMediaType::Tv;
                let tv_resp = render_underline_tab(
                    ui,
                    "onboarding_media_tab",
                    crate::i18n::tr(&lang, "nav.tv_shows"),
                    tv_active,
                    14.5,
                    dt,
                );
                if tv_active {
                    active_media_rect = Some(tv_resp.rect);
                }
                if tv_resp.clicked() && !tv_active {
                    state.media_type = BrowseMediaType::Tv;
                    state.selected_genre = None;
                    state.selected_region = None;
                    state.region_catalog.clear();
                    state.sort_menu_open = false;
                    state.page = 1;
                    state.has_more = true;
                    state.queue_fetch(1);
                }

                ui.add_space(20.0);

                // Movies tab (left of TV Shows)
                let movie_active = state.media_type == BrowseMediaType::Movie;
                let movie_resp = render_underline_tab(
                    ui,
                    "onboarding_media_tab",
                    crate::i18n::tr(&lang, "nav.movies"),
                    movie_active,
                    14.5,
                    dt,
                );
                if movie_active {
                    active_media_rect = Some(movie_resp.rect);
                }
                if movie_resp.clicked() && !movie_active {
                    state.media_type = BrowseMediaType::Movie;
                    state.selected_genre = None;
                    state.selected_region = None;
                    state.region_catalog.clear();
                    state.sort_menu_open = false;
                    state.page = 1;
                    state.has_more = true;
                    state.queue_fetch(1);
                }
            });

            if let Some(trect) = active_media_rect {
                let anim_x = ctx.animate_value_with_time(
                    egui::Id::new("onboarding_media_underline_x"),
                    trect.left(),
                    underline_anim_time,
                );
                let anim_w = ctx.animate_value_with_time(
                    egui::Id::new("onboarding_media_underline_w"),
                    trect.width(),
                    underline_anim_time,
                );
                let ind_rect = Rect::from_min_size(
                    Pos2::new(anim_x, trect.bottom() + 4.0),
                    Vec2::new(anim_w.max(12.0), 2.0),
                );
                ui.painter()
                    .rect_filled(ind_rect, CornerRadius::same(1), accent);
            }
        });

        ui.add_space(Space::MD);

        // ── Row 2: Genre Sliding-Underline Filter Bar + Compact Quick-Filter Search Box ──
        let search_w = 220.0_f32.min((content_w * 0.30).max(160.0));
        let genre_area_w = (content_w - search_w - Space::MD).max(200.0);
        let genres = match state.media_type {
            BrowseMediaType::Movie => MOVIE_GENRES,
            BrowseMediaType::Tv => TV_GENRES,
        };

        let mut active_genre_rect: Option<Rect> = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = Space::MD;

            // Left: wrapped genre sliding-underline tabs (zero pill clutter)
            ui.allocate_ui_with_layout(
                Vec2::new(genre_area_w, 32.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.add_space(4.0);
                    let regional_tabs = regional_tabs_for_country(
                        state.detected_country_code.as_deref(),
                        state.media_type,
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(18.0, 12.0);
                        for opt in genres {
                            let active =
                                state.selected_region.is_none() && state.selected_genre == opt.id;
                            let resp = render_underline_tab(
                                ui,
                                ("onboarding_genre_tab", state.media_type.as_tmdb_str()),
                                opt.label,
                                active,
                                14.0,
                                dt,
                            );
                            if active {
                                active_genre_rect = Some(resp.rect);
                            }
                            if resp.clicked() && !active {
                                state.selected_genre = opt.id;
                                state.selected_region = None;
                                state.region_catalog.clear();
                                state.sort_menu_open = false;
                                state.page = 1;
                                state.has_more = true;
                                state.queue_fetch(1);
                            }
                        }
                        for (region_tab, label) in &regional_tabs {
                            let active = state.selected_region.as_ref() == Some(region_tab);
                            let resp = render_underline_tab(
                                ui,
                                ("onboarding_region_tab", label.as_str()),
                                label,
                                active,
                                14.0,
                                dt,
                            );
                            if active {
                                active_genre_rect = Some(resp.rect);
                            }
                            if resp.clicked() && !active {
                                state.selected_genre = None;
                                state.selected_region = Some(region_tab.clone());
                                state.region_catalog.clear();
                                state.sort_menu_open = false;
                                state.page = 1;
                                state.has_more = true;
                                state.queue_fetch(1);
                            }
                        }
                    });
                },
            );

            // Right: compact quick-filter search box (`Filter titles...`)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                render_quick_filter_input(ui, &mut state.search_query, search_w);
            });
        });

        if let Some(tab_rect) = active_genre_rect {
            let ind_rect = Rect::from_min_max(
                Pos2::new(tab_rect.left(), tab_rect.bottom() + 3.0),
                Pos2::new(tab_rect.right(), tab_rect.bottom() + 5.0),
            );
            ui.painter()
                .rect_filled(ind_rect, CornerRadius::same(1), accent);
        }

        ui.add_space(6.0);
        } // end else (!portrait)
    });

    // ── Floating Glass Sort Dropdown Panel (matching Genre Browser) ──
    if let Some(trigger_rect) = sort_trigger_rect {
        let anim_id = egui::Id::new("onboarding_sort_dropdown_anim");
        let escape_pressed = state.sort_menu_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape_pressed {
            state.sort_menu_open = false;
            glass_dropdown_snap_closed(&ctx, anim_id);
        }
        let open_t = glass_dropdown_open_t(&ctx, anim_id, state.sort_menu_open);
        if open_t > 0.005 {
            let y_offset = if reduced { 0.0 } else { -4.0 * (1.0 - open_t) };
            let row_w = 204.0_f32;
            let menu_w = row_w + 16.0;
            let min_x = full_rect.left() + layout.gutter_x;
            let max_x = (full_rect.right() - menu_w - 8.0).max(min_x);
            let menu_x = (trigger_rect.right() - menu_w).clamp(min_x, max_x);
            let menu_pos = Pos2::new(menu_x, trigger_rect.bottom() + 6.0 + y_offset);
            let mut panel_rect = Rect::NOTHING;

            egui::Area::new(egui::Id::new("onboarding_sort_dropdown"))
                .order(egui::Order::Foreground)
                .fixed_pos(menu_pos)
                .fade_in(false)
                .interactable(state.sort_menu_open)
                .show(&ctx, |ui| {
                    ui.multiply_opacity(open_t);
                    let resp = glass_dropdown_frame(&ctx, open_t).show(ui, |ui| {
                        ui.set_width(row_w);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        for &sort_opt in OnboardingSort::ALL {
                            let is_active = state.sort == sort_opt;
                            let row_resp =
                                paint_glass_dropdown_row(ui, sort_opt.label(), is_active, None);
                            if row_resp.has_focus() {
                                paint_focus_ring(
                                    ui.painter(),
                                    row_resp.rect.shrink(1.0),
                                    10.0,
                                    Palette::INK,
                                );
                            }

                            if state.sort_menu_open && row_resp.clicked() {
                                state.sort_menu_open = false;
                                if state.sort != sort_opt {
                                    state.sort = sort_opt;
                                    state.page = 1;
                                    state.has_more = true;
                                    state.queue_fetch(1);
                                }
                            }
                        }
                    });

                    panel_rect = resp.response.rect;
                });

            let clicked_outside = state.sort_menu_open
                && !sort_trigger_clicked
                && ctx.input(|i| i.pointer.any_pressed())
                && ctx.input(|i| {
                    i.pointer
                        .interact_pos()
                        .map(|pos| !panel_rect.contains(pos) && !trigger_rect.contains(pos))
                        .unwrap_or(false)
                });
            if clicked_outside {
                state.sort_menu_open = false;
            }
        }
    }

    ui.add_space(Space::SM);

    // Subtle hairline divider between sticky filter header and scroll body
    let div_rect = Rect::from_min_size(
        Pos2::new(full_rect.left() + layout.gutter_x, ui.cursor().top()),
        Vec2::new((full_w - layout.gutter_x * 2.0).max(0.0), 1.0),
    );
    ui.painter()
        .rect_filled(div_rect, CornerRadius::ZERO, Palette::BORDER);
    ui.add_space(Space::XS);

    // ── Scrollable Responsive 6-Column Poster Grid (with 12px right scrollbar clearance) ──
    let scroll_h = (bar_rect.top() - ui.cursor().top()).max(160.0);
    let mut toggled_items: Vec<MediaItem> = Vec::new();
    let mut reset_filters_clicked = false;

    let scroll_out = egui::ScrollArea::vertical()
        .id_salt((
            "velvet_onboarding_grid",
            state.profile_id,
            state.media_type.as_tmdb_str(),
            state.selected_genre,
        ))
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.add_space(Space::MD);

            // Reserve `layout.gutter_x` on the left and `layout.gutter_x + 12px` on the right
            // so the vertical scrollbar never overlaps or blocks the rightmost poster column.
            let avail_w = ui.available_width();
            let right_pad = if portrait {
                active_gutter
            } else {
                layout.gutter_x + SCROLLBAR_CLEARANCE_PX
            };
            let content_w = (avail_w - active_gutter - right_pad).max(200.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(active_gutter);
                ui.vertical(|ui| {
                    ui.set_width(content_w);
                    let gap = if portrait { 10.0 } else { Space::MD };
                    let cols = if portrait { 3 } else { grid_columns(content_w) };
                    let card_w = ((content_w - gap * (cols.saturating_sub(1) as f32))
                        / cols as f32)
                        .floor()
                        .max(if portrait { 84.0 } else { 110.0 });
                    let card_h = (card_w * 1.5).round(); // 2:3 poster aspect ratio
                    let card_size = Vec2::new(card_w, card_h);

                    let filtered = state.filtered_catalog();

                    if state.loading && state.catalog.is_empty() {
                        render_skeleton_grid(ui, cols, gap, card_size);
                    } else if state.catalog.is_empty() && state.selected_region.is_none() {
                        ui.add_space(Space::XL);
                        ui.label(
                            egui::RichText::new(
                                "No titles available right now. You can skip and start browsing.",
                            )
                            .font(font_regular(layout.body_size))
                            .color(Palette::INK_SECONDARY),
                        );
                    } else if filtered.is_empty() {
                        if render_empty_filter_card(ui, content_w) {
                            reset_filters_clicked = true;
                        }
                    } else {
                        for (row_idx, chunk) in filtered.chunks(cols).enumerate() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for (col_idx, item) in chunk.iter().enumerate() {
                                    let item_idx = row_idx * cols + col_idx;
                                    let key = (item.media_type.clone(), item.id);
                                    let is_selected = state.selected.contains(&key);

                                    if render_poster_card(
                                        ui,
                                        images,
                                        item,
                                        item_idx,
                                        card_size,
                                        is_selected,
                                        accent,
                                        elapsed,
                                        dt,
                                        reduced,
                                    ) {
                                        toggled_items.push((*item).clone());
                                    }
                                }
                            });
                            ui.add_space(gap);
                        }

                        if state.fetching_catalog {
                            render_loading_footer(ui, content_w, reduced, accent);
                        }
                    }

                    // Breathing room so the final row clears the frosted bottom bar comfortably
                    ui.add_space(Space::LG);
                });
                ui.add_space(right_pad);
            });
        });

    for item in toggled_items {
        state.toggle_selection(&item);
    }

    if reset_filters_clicked {
        state.selected_genre = None;
        state.selected_region = None;
        state.region_catalog.clear();
        state.search_query.clear();
        state.sort = OnboardingSort::Popular;
        state.page = 1;
        state.has_more = true;
        state.queue_fetch(1);
    }

    // Infinite scroll trigger for Wave 2 multi-page TMDB discover loading (48–80+ titles)
    if !state.loading
        && !state.fetching_catalog
        && state.has_more
        && state.pending_fetch.is_none()
        && state.search_query.trim().is_empty()
        && !state.catalog.is_empty()
    {
        let content_h = scroll_out.content_size.y;
        let viewport_h = scroll_out.inner_rect.height();
        let offset_y = scroll_out.state.offset.y;
        let remaining = content_h - (offset_y + viewport_h);
        if content_h > 0.0 && remaining <= INFINITE_SCROLL_THRESHOLD_PX {
            state.queue_fetch(state.page + 1);
        }
    }

    // Sticky frosted bottom bar
    render_sticky_bottom_bar(ui, bar_rect, layout.gutter_x, state, dt, reduced)
}

/// Computes responsive column count centered on 6 columns for standard desktop viewports.
fn grid_columns(content_w: f32) -> usize {
    if content_w >= 1560.0 {
        7
    } else if content_w >= 1040.0 {
        6
    } else if content_w >= 760.0 {
        5
    } else {
        4
    }
}

fn render_skeleton_grid(ui: &mut egui::Ui, cols: usize, gap: f32, card_size: Vec2) {
    let rows = SKELETON_COUNT.div_ceil(cols);
    for r in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in 0..cols {
                if r * cols + c >= SKELETON_COUNT {
                    break;
                }
                let (rect, _) = ui.allocate_exact_size(card_size, Sense::hover());
                paint_skeleton_rect(ui, rect, Radius::CARD);
            }
        });
        ui.add_space(gap);
    }
}

fn contrast_on_accent(accent: Color32) -> Color32 {
    let lum = 0.299 * accent.r() as f32 + 0.587 * accent.g() as f32 + 0.114 * accent.b() as f32;
    if lum > 160.0 {
        Color32::from_rgb(13, 13, 16)
    } else {
        Color32::WHITE
    }
}

fn accent_hover_fill(accent: Color32) -> Color32 {
    let lum = 0.299 * accent.r() as f32 + 0.587 * accent.g() as f32 + 0.114 * accent.b() as f32;
    if lum > 160.0 {
        lerp_color(accent, Color32::from_rgb(13, 13, 16), 0.10)
    } else {
        lerp_color(accent, Color32::WHITE, 0.14)
    }
}

#[allow(clippy::too_many_arguments)]
fn render_poster_card(
    ui: &mut egui::Ui,
    images: &mut ImageCache,
    item: &MediaItem,
    index: usize,
    card_size: Vec2,
    selected: bool,
    accent: Color32,
    elapsed: f32,
    dt: f32,
    reduced: bool,
) -> bool {
    let ctx = ui.ctx().clone();
    let (alloc_rect, response) = ui.allocate_exact_size(card_size, Sense::click());

    // Skip expensive painting when scrolled outside the clip rect
    if !ui.is_rect_visible(alloc_rect.expand(16.0)) {
        return response.clicked();
    }

    let id = ui.make_persistent_id(("onboarding_card", &item.media_type, item.id));
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Staggered entrance: 45ms stagger capped at 8 via `stagger_progress`, 240ms ease_out_quint.
    // Under reduced motion: <= 140ms opacity-only with zero translation/scale.
    let (enter_alpha, enter_dy) = if reduced {
        let a = (elapsed / REDUCED_ENTRANCE_SECS).clamp(0.0, 1.0);
        (a, 0.0_f32)
    } else {
        let raw = stagger_progress(elapsed, index, STAGGER_STEP_SECS, ENTRANCE_DURATION_SECS);
        let eased = ease_out_quint(raw);
        (eased, (1.0 - eased) * 14.0)
    };

    // Interruptible hover (~160ms settle), press compression (0.97), and selection state
    let hover_e = animate_exp_bool(&ctx, id.with("hover"), hovered, 24.0, 20.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("press"), pressed, 32.0, 24.0, dt);
    let sel_e = animate_exp_bool(&ctx, id.with("sel"), selected, 24.0, 20.0, dt);

    // Zero layout reflow: compute scaled visual_rect inside fixed alloc_rect.
    // Hover lifts 1.0 -> 1.035; press compresses toward 0.97; reduced motion stays at 1.0.
    let scale = if reduced {
        1.0
    } else {
        let hover_scale = 1.0 + 0.035 * hover_e;
        let press_scale = 1.0 - 0.03 * press_e;
        (hover_scale * press_scale).clamp(0.95, 1.05)
    };

    let center = alloc_rect.center() + Vec2::new(0.0, enter_dy);
    let visual_rect = Rect::from_center_size(center, alloc_rect.size() * scale);
    let cr = CornerRadius::same(Radius::CARD);
    let painter = ui.painter();

    // Soft elevation shadow when hovered or selected
    let shadow_alpha = ((hover_e * 0.75).max(sel_e * 0.45)) * enter_alpha;
    if shadow_alpha > 0.01 {
        paint_elevation_shadow(painter, visual_rect, Radius::CARD, shadow_alpha);
    }

    // Subtle outer accent glow when selected
    if sel_e > 0.01 {
        let glow_rect = visual_rect.expand(3.0);
        painter.rect_stroke(
            glow_rect,
            CornerRadius::same(Radius::CARD.saturating_add(2)),
            Stroke::new(2.5_f32, with_alpha(accent, 0.28 * sel_e * enter_alpha)),
            StrokeKind::Outside,
        );
    }

    // Card poster image or skeleton placeholder while decoding
    let surface_key = live_surface_theme(&ctx);
    let card_fill = surface_card_color(surface_key);
    let mut painted_poster = false;
    if let Some(url) = item.poster_url.as_deref() {
        if let Some((tex, tex_size, img_alpha)) = images.get_or_load(&ctx, url) {
            let uv = cover_uv(tex_size, visual_rect.size());
            let tint = with_alpha(Color32::WHITE, img_alpha * enter_alpha);
            painter.rect_filled(visual_rect, cr, with_alpha(card_fill, enter_alpha));
            paint_rounded_image(ui, visual_rect, tex, uv, cr, tint);
            painted_poster = true;
        } else {
            paint_skeleton_rect(ui, visual_rect, Radius::CARD);
        }
    } else {
        painter.rect_filled(visual_rect, cr, with_alpha(card_fill, enter_alpha));
    }

    // Bottom scrim + title/year/rating metadata for legibility
    let scrim_strength = if painted_poster {
        (0.72 + 0.16 * hover_e.max(sel_e)) * enter_alpha
    } else {
        0.85 * enter_alpha
    };
    let scrim_h = (visual_rect.height() * 0.42).clamp(64.0, 124.0);
    let scrim_rect = Rect::from_min_max(
        Pos2::new(visual_rect.left(), visual_rect.bottom() - scrim_h),
        visual_rect.max,
    );
    let scrim_base = surface_scrim_color(surface_key);
    paint_vertical_gradient_rounded(
        painter,
        scrim_rect,
        Color32::TRANSPARENT,
        Color32::from_rgba_unmultiplied(
            scrim_base.r(),
            scrim_base.g(),
            scrim_base.b(),
            (230.0 * scrim_strength) as u8,
        ),
        10,
        Radius::CARD,
    );

    let max_title_chars = ((visual_rect.width() / 7.5) as usize).clamp(14, 28);
    let title_str = truncate_chars(&item.title, max_title_chars);
    let title_galley = painter.layout_no_wrap(
        title_str,
        font_bold(12.5),
        with_alpha(Palette::INK, enter_alpha),
    );

    let mut meta_parts = Vec::with_capacity(2);
    if let Some(year) = item.year.as_deref().filter(|y| !y.is_empty()) {
        meta_parts.push(year.to_owned());
    }
    if item.rating > 0.0 {
        meta_parts.push(format!("{:.1}", item.rating));
    }
    let meta_str = meta_parts.join("  •  ");
    let meta_galley = if !meta_str.is_empty() {
        Some(painter.layout_no_wrap(
            meta_str,
            font_regular(11.0),
            with_alpha(Palette::INK_SECONDARY, enter_alpha),
        ))
    } else {
        None
    };

    let pad_x = 10.0;
    let pad_bottom = 10.0;
    let meta_h = meta_galley.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let title_pos = Pos2::new(
        visual_rect.left() + pad_x,
        visual_rect.bottom() - pad_bottom - meta_h - title_galley.size().y,
    );
    painter.galley(title_pos, title_galley, with_alpha(Palette::INK, enter_alpha));
    if let Some(mg) = meta_galley {
        let meta_pos = Pos2::new(
            visual_rect.left() + pad_x,
            visual_rect.bottom() - pad_bottom - mg.size().y,
        );
        painter.galley(meta_pos, mg, with_alpha(Palette::INK_SECONDARY, enter_alpha));
    }

    // Border: crisp 2.5px accent when selected, otherwise subtle hover highlight
    if sel_e > 0.01 {
        let border_w = 1.0 + 1.5 * sel_e; // reaches 2.5px when selected
        let border_col = lerp_color(
            lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e),
            accent,
            sel_e,
        );
        painter.rect_stroke(
            visual_rect,
            cr,
            Stroke::new(border_w, with_alpha(border_col, enter_alpha)),
            StrokeKind::Inside,
        );
    } else {
        let border_col = lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e);
        let stroke_w = if hover_e > 0.05 { 1.5_f32 } else { 1.0_f32 };
        painter.rect_stroke(
            visual_rect,
            cr,
            Stroke::new(stroke_w, with_alpha(border_col, enter_alpha)),
            StrokeKind::Inside,
        );
    }

    // Top-right circular accent badge with contrast-safe Icon::Check when selected (never scale(0))
    if sel_e > 0.01 {
        let badge_scale = if reduced { 1.0 } else { 0.85 + 0.15 * sel_e };
        let badge_r = 13.0 * badge_scale;
        let badge_center = Pos2::new(visual_rect.right() - 18.0, visual_rect.top() + 18.0);
        let badge_alpha = sel_e * enter_alpha;
        let check_fg = contrast_on_accent(accent);

        painter.circle_filled(
            badge_center,
            badge_r,
            with_alpha(accent, badge_alpha),
        );
        painter.circle_stroke(
            badge_center,
            badge_r,
            Stroke::new(1.5_f32, with_alpha(check_fg, 0.45 * badge_alpha)),
        );
        let icon_rect = Rect::from_center_size(badge_center, Vec2::splat(13.0 * badge_scale));
        paint_icon(
            painter,
            icon_rect,
            Icon::Check,
            with_alpha(check_fg, badge_alpha),
        );
    }

    response.clicked()
}

fn render_sticky_bottom_bar(
    ui: &mut egui::Ui,
    bar_rect: Rect,
    gutter_x: f32,
    state: &mut OnboardingState,
    dt: f32,
    reduced: bool,
) -> OnboardingAction {
    let surface_key = surface_theme_from_canvas(state.canvas_bg);
    let painter = ui.painter();
    // Frosted glass bar background + 1px top border
    painter.rect_filled(
        bar_rect,
        CornerRadius::ZERO,
        surface_scrim_color(surface_key),
    );
    painter.line_segment(
        [
            Pos2::new(bar_rect.left(), bar_rect.top() + 0.5),
            Pos2::new(bar_rect.right(), bar_rect.top() + 0.5),
        ],
        Stroke::new(1.0_f32, Palette::BORDER_HOVER),
    );

    let count = state.selected.len();
    let ready = state.is_ready();
    let mut action = OnboardingAction::None;

    let portrait = crate::theme::is_android_portrait(ui.ctx());
    let safe_bottom = crate::theme::android_safe_bottom_inset(ui.ctx());
    let inner_gutter = if portrait { 16.0 } else { gutter_x };
    let inner_rect = Rect::from_min_max(
        Pos2::new(bar_rect.left() + inner_gutter, bar_rect.top()),
        Pos2::new(bar_rect.right() - inner_gutter, (bar_rect.bottom() - safe_bottom).max(bar_rect.top() + 44.0)),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = Space::SM;

            // Left: live status pill + optional "Clear" ghost button when N > 0
            let bar_accent = state.accent;
            if portrait {
                let short_txt = format!("{count}/3");
                let fg = if ready { Color32::WHITE } else { Palette::INK_SECONDARY };
                let bg = if ready {
                    with_alpha(bar_accent, 0.24)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                };
                egui::Frame::NONE
                    .fill(bg)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new(short_txt).font(font_bold(12.5)).color(fg));
                    });
            } else {
                paint_counter_badge(ui, count, ready, bar_accent);
            }

            if count > 0
                && !portrait
                && render_clear_ghost_button(ui, dt, reduced).clicked()
            {
                state.clear_selection();
            }

            // Right: Skip for now + Continue
            let footer_lang = state.lang.clone();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = if portrait { 8.0 } else { Space::MD };

                if crimson_continue_button(
                    ui,
                    "onboarding_continue",
                    crate::i18n::tr(&footer_lang, "onboarding.continue"),
                    ready,
                    bar_accent,
                    dt,
                    reduced,
                )
                .clicked()
                    && ready
                {
                    let selected_items = state.collect_selected_items();
                    action = OnboardingAction::Completed(selected_items);
                }

                if cinema_button(
                    ui,
                    "onboarding_skip",
                    None,
                    crate::i18n::tr(&footer_lang, "onboarding.skip"),
                    false,
                    Vec2::new(if portrait { 84.0 } else { 124.0 }, if portrait { 38.0 } else { 42.0 }),
                )
                .clicked()
                {
                    action = OnboardingAction::Skipped;
                }
            });
        });
    });

    action
}

fn paint_counter_badge(ui: &mut egui::Ui, count: usize, ready: bool, accent: Color32) {
    let text = if ready {
        format!("Ready to personalize · {count} selected")
    } else {
        let remaining = MIN_SELECTIONS.saturating_sub(count);
        format!("Pick {remaining} more")
    };

    let fg = if ready {
        Palette::INK
    } else {
        Palette::INK_SECONDARY
    };
    let font = if ready {
        font_bold(13.5)
    } else {
        font_regular(13.5)
    };
    let galley = ui.painter().layout_no_wrap(text, font, fg);

    let seg_w = 14.0_f32;
    let seg_h = 3.5_f32;
    let seg_gap = 4.0_f32;
    let segs_total_w = MIN_SELECTIONS as f32 * seg_w + (MIN_SELECTIONS - 1) as f32 * seg_gap;
    let gap_to_text = 12.0_f32;
    let size = Vec2::new(segs_total_w + gap_to_text + galley.size().x, 32.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());

    let painter = ui.painter();
    let seg_y = rect.center().y - seg_h * 0.5;
    for idx in 0..MIN_SELECTIONS {
        let seg_x = rect.left() + idx as f32 * (seg_w + seg_gap);
        let seg_rect = Rect::from_min_size(Pos2::new(seg_x, seg_y), Vec2::new(seg_w, seg_h));
        let filled = idx < count;
        let col = if filled {
            accent
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 36)
        };
        painter.rect_filled(seg_rect, CornerRadius::same(2), col);
    }

    let text_pos = Pos2::new(
        rect.left() + segs_total_w + gap_to_text,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, fg);
}

/// Subtle ghost "Clear" button shown beside the status pill when at least 1 title is selected.
fn render_clear_ghost_button(ui: &mut egui::Ui, dt: f32, reduced: bool) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id("onboarding_clear_selection");
    let galley = ui
        .painter()
        .layout_no_wrap("Clear".to_owned(), font_regular(13.0), Palette::INK_SECONDARY);
    let size = Vec2::new(galley.size().x + 22.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = with_alpha(surface_card_color(live_surface_theme(&ctx)), 0.75 * hover_e);
    let border = lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e);
    let fg = lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e);

    let painter = ui.painter();
    let cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    if hover_e > 0.01 {
        painter.rect_filled(draw_rect, cr, bg);
    }
    painter.rect_stroke(draw_rect, cr, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        "Clear",
        font_regular(13.0),
        fg,
    );

    resp
}

/// Primary accent CTA button with interruptible `0.97` press compression,
/// contrast-safe foreground text, and disabled muted state when fewer than 3 titles are selected.
fn crimson_continue_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    enabled: bool,
    accent: Color32,
    dt: f32,
    reduced: bool,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let measure_galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(14.5), Palette::INK);
    let size = Vec2::new((measure_galley.size().x + 48.0).max(136.0), 42.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("hover"), hovered, 22.0, 18.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("press"), pressed, 30.0, 22.0, dt);

    let scale = if reduced || !enabled {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if enabled {
        lerp_color(accent, accent_hover_fill(accent), hover_e)
    } else {
        surface_elevated_color(live_surface_theme(&ctx))
    };
    let fg = if enabled {
        contrast_on_accent(bg)
    } else {
        Palette::INK_MUTED
    };

    let painter = ui.painter();
    let cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    painter.rect_filled(draw_rect, cr, bg);
    if !enabled {
        painter.rect_stroke(
            draw_rect,
            cr,
            Stroke::new(1.0_f32, Palette::BORDER),
            StrokeKind::Inside,
        );
    }

    let galley = painter.layout_no_wrap(label.to_owned(), font_bold(14.5), fg);
    let text_pos = draw_rect.center() - galley.size() * 0.5;
    painter.galley(text_pos, galley, fg);

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Genre Browser-style minimal text tab with smooth hover brightening and zero pill chrome.
fn render_underline_tab<H: std::hash::Hash>(
    ui: &mut egui::Ui,
    group_salt: H,
    label: &str,
    active: bool,
    font_size: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let tab_id = ui.make_persistent_id((group_salt, label));
    let prev_hover = ctx.data_mut(|d| d.get_temp::<f32>(tab_id).unwrap_or(0.0));
    let col = if active {
        Palette::INK
    } else {
        lerp_color(Palette::INK_MUTED, Palette::INK, prev_hover)
    };
    let resp = ui.add(
        egui::Label::new(
            egui::RichText::new(label)
                .font(if active {
                    font_bold(font_size)
                } else {
                    font_regular(font_size)
                })
                .color(col),
        )
        .sense(Sense::click()),
    );
    let _ = animate_exp_bool(&ctx, tab_id, resp.hovered(), 18.0, 14.0, dt);
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}


/// Compact matte quick-filter search box (`Filter titles...`) for Row 2.
fn render_quick_filter_input(ui: &mut egui::Ui, query: &mut String, width: f32) {
    let frame = egui::Frame::NONE
        .fill(surface_elevated_color(live_surface_theme(ui.ctx())))
        .corner_radius(CornerRadius::same(Radius::CONTROL))
        .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
        .inner_margin(egui::Margin::symmetric(10, 5));

    frame.show(ui, |ui| {
        ui.set_width((width - 20.0).max(120.0));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;

            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            paint_icon(ui.painter(), icon_rect, Icon::Search, Palette::INK_MUTED);

            let clear_w = if query.is_empty() { 0.0 } else { 20.0 };
            let edit_w = (ui.available_width() - clear_w).max(60.0);
            ui.add_sized(
                Vec2::new(edit_w, 20.0),
                egui::TextEdit::singleline(query)
                    .frame(false)
                    .font(font_regular(13.0))
                    .text_color(Palette::INK)
                    .hint_text(
                        egui::RichText::new("Filter titles...")
                            .font(font_regular(13.0))
                            .color(Palette::INK_MUTED),
                    ),
            );

            if !query.is_empty() {
                let (x_rect, x_resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                if x_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let x_col = if x_resp.hovered() {
                    Palette::INK
                } else {
                    Palette::INK_MUTED
                };
                paint_icon(ui.painter(), x_rect.shrink(2.0), Icon::Close, x_col);
                if x_resp.clicked() {
                    query.clear();
                }
            }
        });
    });
}

/// Centered empty-filter state card with a "Reset Filters" action.
fn render_empty_filter_card(ui: &mut egui::Ui, content_w: f32) -> bool {
    let mut reset_clicked = false;
    let card_w = content_w.min(440.0);

    ui.add_space(Space::XL);
    ui.horizontal(|ui| {
        let pad_left = ((content_w - card_w) * 0.5).max(0.0);
        ui.add_space(pad_left);

        let surface_key = live_surface_theme(ui.ctx());
        let frame = egui::Frame::NONE
            .fill(surface_elevated_color(surface_key))
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .inner_margin(egui::Margin::symmetric(32, 24));

        frame.show(ui, |ui| {
            ui.set_width((card_w - 64.0).max(200.0));
            ui.vertical_centered(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
                ui.painter()
                    .circle_filled(icon_rect.center(), 20.0, surface_card_color(surface_key));
                paint_icon(
                    ui.painter(),
                    icon_rect.shrink(10.0),
                    Icon::Search,
                    Palette::INK_MUTED,
                );

                ui.add_space(Space::SM);
                ui.label(
                    egui::RichText::new("No matching titles")
                        .font(font_bold(16.5))
                        .color(Palette::INK),
                );
                ui.add_space(Space::XS);
                ui.label(
                    egui::RichText::new(
                        "Try another genre, switch between Movies and TV Shows, or reset your filter.",
                    )
                    .font(font_regular(13.0))
                    .color(Palette::INK_SECONDARY),
                );
                ui.add_space(Space::MD);

                if cinema_button(
                    ui,
                    "onboarding_reset_filters",
                    Some(Icon::Refresh),
                    "Reset Filters",
                    false,
                    Vec2::new(148.0, 36.0),
                )
                .clicked()
                {
                    reset_clicked = true;
                }
            });
        });
    });

    reset_clicked
}

/// Compact centered spinner footer while loading additional discover pages.
fn render_loading_footer(ui: &mut egui::Ui, content_w: f32, reduced: bool, accent: Color32) {
    ui.add_space(Space::SM);
    let time = if reduced {
        0.0
    } else {
        ui.ctx().request_repaint();
        ui.ctx().input(|i| i.time)
    };

    let footer_w = 190.0_f32;
    ui.horizontal(|ui| {
        let pad_left = ((content_w - footer_w) * 0.5).max(0.0);
        ui.add_space(pad_left);
        ui.spacing_mut().item_spacing.x = Space::SM;

        let (spin_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        paint_spinner(
            ui.painter(),
            spin_rect.center(),
            8.0,
            2.0,
            accent,
            time,
        );

        ui.label(
            egui::RichText::new("Loading more titles...")
                .font(font_regular(13.5))
                .color(Palette::INK_SECONDARY),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::set_reduced_motion;

    fn sample_item(
        id: u64,
        media_type: &str,
        title: &str,
        year: &str,
        rating: f64,
        vote_count: u64,
        genre_ids: Vec<u64>,
    ) -> MediaItem {
        MediaItem {
            id,
            media_type: media_type.to_owned(),
            title: title.to_owned(),
            overview: String::new(),
            poster_url: None,
            backdrop_url: None,
            release_date: Some(format!("{year}-06-15")),
            year: Some(year.to_owned()),
            rating,
            vote_count,
            genre_ids,
            certification: None,
            imdb_rating: None,
            imdb_votes: None,
        }
    }

    fn sample_catalog() -> Vec<MediaItem> {
        vec![
            sample_item(1, "movie", "Dune: Part Two", "2024", 8.4, 5200, vec![878, 12]),
            sample_item(2, "movie", "Mad Max: Fury Road", "2015", 7.6, 22000, vec![28, 12, 878]),
            sample_item(3, "movie", "Blade Runner 2049", "2017", 8.0, 13000, vec![878, 18]),
            sample_item(4, "movie", "Arrival", "2016", 7.9, 17500, vec![18, 878, 9648]),
            sample_item(5, "tv", "Severance", "2022", 8.5, 4100, vec![18, 9648, 10765]),
            sample_item(6, "tv", "Arcane", "2021", 8.7, 4500, vec![16, 10765, 10759]),
        ]
    }

    fn collect_text(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.job.text.clone()),
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    #[test]
    fn filters_by_media_type_genre_and_search_query() {
        let mut state = OnboardingState::new(1, "Alex".to_owned(), sample_catalog());

        // Default is Movies + All genres -> 4 movies
        assert_eq!(state.filtered_catalog().len(), 4);

        // Filter to Action (28) -> only Mad Max
        state.selected_genre = Some(28);
        let action_movies = state.filtered_catalog();
        assert_eq!(action_movies.len(), 1);
        assert_eq!(action_movies[0].title, "Mad Max: Fury Road");

        // Filter to Sci-Fi (878) + search "runner" -> Blade Runner 2049
        state.selected_genre = Some(878);
        state.search_query = "RUNNER".to_owned();
        let scifi_runner = state.filtered_catalog();
        assert_eq!(scifi_runner.len(), 1);
        assert_eq!(scifi_runner[0].id, 3);

        // Switch to TV Shows + All genres -> 2 shows
        state.media_type = BrowseMediaType::Tv;
        state.selected_genre = None;
        state.search_query.clear();
        assert_eq!(state.filtered_catalog().len(), 2);

        // Filter TV to Animation (16) -> Arcane
        state.selected_genre = Some(16);
        let tv_anim = state.filtered_catalog();
        assert_eq!(tv_anim.len(), 1);
        assert_eq!(tv_anim[0].title, "Arcane");
    }

    #[test]
    fn sorts_catalog_by_all_five_modes() {
        let mut state = OnboardingState::new(1, "Alex".to_owned(), sample_catalog());

        state.sort = OnboardingSort::TopRated;
        assert_eq!(state.filtered_catalog()[0].title, "Dune: Part Two");

        state.sort = OnboardingSort::Newest;
        assert_eq!(state.filtered_catalog()[0].title, "Dune: Part Two");

        state.sort = OnboardingSort::MostVoted;
        assert_eq!(state.filtered_catalog()[0].title, "Mad Max: Fury Road");

        state.sort = OnboardingSort::TitleAsc;
        assert_eq!(state.filtered_catalog()[0].title, "Arrival");

        assert_eq!(
            OnboardingSort::Newest.tmdb_sort_by(BrowseMediaType::Movie),
            "primary_release_date.desc"
        );
        assert_eq!(
            OnboardingSort::Newest.tmdb_sort_by(BrowseMediaType::Tv),
            "first_air_date.desc"
        );
    }

    #[test]
    fn selection_threshold_requires_three_and_persists_across_catalog_merges() {
        let catalog = sample_catalog();
        let mut state = OnboardingState::new(7, "Sam".to_owned(), catalog.clone());

        assert!(!state.is_ready());
        state.toggle_selection(&catalog[0]);
        state.toggle_selection(&catalog[1]);
        assert!(!state.is_ready());
        assert_eq!(state.selected.len(), 2);

        // Third pick from TV tab satisfies >= 3 threshold
        state.toggle_selection(&catalog[4]);
        assert!(state.is_ready());
        assert_eq!(state.selected.len(), 3);

        // Even if catalog is replaced by a fresh genre fetch, selected_items preserves all 3 picks
        state.catalog.clear();
        state.merge_catalog(vec![catalog[5].clone()], 2, false);
        assert_eq!(state.page, 2);
        assert!(!state.has_more);
        assert_eq!(state.collect_selected_items().len(), 3);

        // Clear resets selection cleanly
        state.clear_selection();
        assert!(!state.is_ready());
        assert!(state.selected.is_empty());
        assert!(state.selected_items.is_empty());
    }

    #[test]
    fn headless_egui_renders_genre_browser_controls_and_footer_states() {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        let temp_dir = std::env::temp_dir().join(format!(
            "velvet_onboarding_test_{}",
            std::process::id()
        ));
        let mut images = ImageCache::new(rt.handle().clone(), temp_dir.clone(), 1024 * 1024);

        // Build 60 movie titles to verify multi-row 6-column scrolling grid
        let catalog: Vec<MediaItem> = (1..=60)
            .map(|i| {
                sample_item(
                    i,
                    "movie",
                    &format!("Movie Title {i}"),
                    "2024",
                    7.5,
                    1000 + i,
                    vec![28, 878],
                )
            })
            .collect();
        let mut state = OnboardingState::new(1, "Jordan".to_owned(), catalog.clone());

        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        set_reduced_motion(&ctx, true);

        let raw_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            ..Default::default()
        };

        // Frame 1: 0 selected -> "Pick 3 more" + genre/media/sort controls
        let out_0 = ctx.run(raw_input.clone(), |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let action = render_onboarding(&mut state, &mut images, ui);
                    assert!(matches!(action, OnboardingAction::None));
                });
        });
        let texts_0 = collect_text(&out_0.shapes);
        assert!(texts_0.iter().any(|t| t == "VELVET"));
        assert!(texts_0.iter().any(|t| t == "Pick 3+ you love"));
        assert!(texts_0.iter().any(|t| t == "Movies"));
        assert!(texts_0.iter().any(|t| t == "TV Shows"));
        assert!(texts_0.iter().any(|t| t.contains("Sort by: Most Popular")));
        assert!(texts_0.iter().any(|t| t == "Action"));
        assert!(texts_0.iter().any(|t| t == "Sci-Fi"));
        assert!(texts_0.iter().any(|t| t == "Pick 3 more"));
        assert!(!texts_0.iter().any(|t| t == "Clear"));

        // Frame 2: 3 selected -> "Ready to personalize · 3 selected" + "Clear" button visible
        state.toggle_selection(&catalog[0]);
        state.toggle_selection(&catalog[1]);
        state.toggle_selection(&catalog[2]);

        let out_3 = ctx.run(raw_input, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| {
                    let action = render_onboarding(&mut state, &mut images, ui);
                    assert!(matches!(action, OnboardingAction::None));
                });
        });
        let texts_3 = collect_text(&out_3.shapes);
        assert!(texts_3
            .iter()
            .any(|t| t == "Ready to personalize · 3 selected"));
        assert!(texts_3.iter().any(|t| t == "Clear"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}
