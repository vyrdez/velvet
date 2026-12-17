//! M4 Genre Browse Grid (`Screen::Browse`) — Responsive 2:3 poster grid with
//! Movies / TV Shows underline tabs, genre filter tabs, sort dropdown menu,
//! infinite scroll, and polished loading, error/offline, and empty states.
//!
//! Strictly decoupled from `VelvetApp`: `render_genre_browse` operates on
//! `(&mut GenreBrowseState, &mut ImageCache, &HashSet<(String, u64)>, &mut egui::Ui, f32)`
//! and returns a `BrowseAction`.

use std::collections::HashSet;

use eframe::egui::epaint::PathShape;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use velvet_core::country::{country_code_to_series_label, is_standalone_region};
use velvet_core::models::{MediaItem, RowSource};

use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::{ImageCache, cover_uv};
use crate::motion::{animate_exp_bool, is_reduced_motion};
use crate::theme::{
    HARBOR_HAIRLINE, LayoutScale, Palette, Radius, SURFACE_CINEMA_OBSIDIAN,
    SURFACE_GRAPHITE_SLATE, SURFACE_PURE_BLACK, Space, cinema_button, font_bold, font_regular,
    lerp_color, padded_section, paint_elevation_shadow, paint_focus_ring, paint_rounded_image,
    paint_skeleton_rect, paint_vertical_gradient_rounded, surface_canvas_color,
    surface_card_color, surface_elevated_color, surface_scrim_color, truncate_chars, with_alpha,
};

/// Maps a synced `canvas_bg` color back to its canonical surface theme key.
pub(crate) fn surface_theme_from_canvas(canvas_bg: Color32) -> &'static str {
    if canvas_bg == SURFACE_CINEMA_OBSIDIAN {
        "cinema_obsidian"
    } else if canvas_bg == SURFACE_GRAPHITE_SLATE {
        "graphite_slate"
    } else {
        "pure_black"
    }
}

fn live_surface_theme(ctx: &egui::Context) -> &'static str {
    ctx.data(|d| d.get_temp::<&'static str>(egui::Id::new("velvet_live_surface_theme")))
        .unwrap_or("pure_black")
}

const INITIAL_SKELETON_COUNT: usize = 12;
const INFINITE_SCROLL_THRESHOLD_PX: f32 = 360.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseMediaType {
    Movie,
    Tv,
}

impl BrowseMediaType {
    pub fn as_tmdb_str(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Tv => "tv",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseSortField {
    Popularity,
    Rating,
    Year,
    Title,
    MostVoted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowseSortDir {
    Desc,
    Asc,
}

#[allow(dead_code)]
impl BrowseSortField {
    pub const ALL: &'static [BrowseSortField] = &[
        Self::Popularity,
        Self::Rating,
        Self::Year,
        Self::Title,
        Self::MostVoted,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Popularity => "Popularity",
            Self::Rating => "Rating",
            Self::Year => "Year",
            Self::Title => "Title",
            Self::MostVoted => "Votes",
        }
    }

    pub fn default_dir(self) -> BrowseSortDir {
        match self {
            Self::Title => BrowseSortDir::Asc,
            _ => BrowseSortDir::Desc,
        }
    }

    pub fn tmdb_sort_by(self, media_type: BrowseMediaType, dir: BrowseSortDir) -> &'static str {
        match (self, media_type, dir) {
            (Self::Popularity, _, BrowseSortDir::Desc) => "popularity.desc",
            (Self::Popularity, _, BrowseSortDir::Asc) => "popularity.asc",
            (Self::Rating, _, BrowseSortDir::Desc) => "vote_average.desc",
            (Self::Rating, _, BrowseSortDir::Asc) => "vote_average.asc",
            (Self::Year, BrowseMediaType::Movie, BrowseSortDir::Desc) => {
                "primary_release_date.desc"
            }
            (Self::Year, BrowseMediaType::Movie, BrowseSortDir::Asc) => "primary_release_date.asc",
            (Self::Year, BrowseMediaType::Tv, BrowseSortDir::Desc) => "first_air_date.desc",
            (Self::Year, BrowseMediaType::Tv, BrowseSortDir::Asc) => "first_air_date.asc",
            (Self::Title, BrowseMediaType::Movie, BrowseSortDir::Desc) => "title.desc",
            (Self::Title, BrowseMediaType::Movie, BrowseSortDir::Asc) => "title.asc",
            (Self::Title, BrowseMediaType::Tv, BrowseSortDir::Desc) => "name.desc",
            (Self::Title, BrowseMediaType::Tv, BrowseSortDir::Asc) => "name.asc",
            (Self::MostVoted, _, BrowseSortDir::Desc) => "vote_count.desc",
            (Self::MostVoted, _, BrowseSortDir::Asc) => "vote_count.asc",
        }
    }
}

#[allow(dead_code)]
impl BrowseSortDir {
    pub fn toggle(self) -> Self {
        match self {
            Self::Desc => Self::Asc,
            Self::Asc => Self::Desc,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Desc => "↓ Desc",
            Self::Asc => "↑ Asc",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BrowseGenreOption {
    pub id: Option<u64>, // None = All Popular
    pub label: &'static str,
}

pub const MOVIE_GENRES: &[BrowseGenreOption] = &[
    BrowseGenreOption { id: None, label: "All" },
    BrowseGenreOption { id: Some(28), label: "Action" },
    BrowseGenreOption { id: Some(12), label: "Adventure" },
    BrowseGenreOption { id: Some(878), label: "Sci-Fi" },
    BrowseGenreOption { id: Some(14), label: "Fantasy" },
    BrowseGenreOption { id: Some(53), label: "Thriller" },
    BrowseGenreOption { id: Some(80), label: "Crime" },
    BrowseGenreOption { id: Some(18), label: "Drama" },
    BrowseGenreOption { id: Some(35), label: "Comedy" },
    BrowseGenreOption { id: Some(27), label: "Horror" },
    BrowseGenreOption { id: Some(9648), label: "Mystery" },
    BrowseGenreOption { id: Some(10749), label: "Romance" },
    BrowseGenreOption { id: Some(99), label: "Documentary" },
    BrowseGenreOption { id: Some(16), label: "Animation" },
];

pub const TV_GENRES: &[BrowseGenreOption] = &[
    BrowseGenreOption { id: None, label: "All" },
    BrowseGenreOption { id: Some(28), label: "Action" },
    BrowseGenreOption { id: Some(12), label: "Adventure" },
    BrowseGenreOption { id: Some(878), label: "Sci-Fi" },
    BrowseGenreOption { id: Some(14), label: "Fantasy" },
    BrowseGenreOption { id: Some(80), label: "Crime" },
    BrowseGenreOption { id: Some(18), label: "Drama" },
    BrowseGenreOption { id: Some(35), label: "Comedy" },
    BrowseGenreOption { id: Some(9648), label: "Mystery" },
    BrowseGenreOption { id: Some(99), label: "Documentary" },
    BrowseGenreOption { id: Some(16), label: "Animation" },
];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BrowseRegionTab {
    Korean,
    Japanese,
    Asian,
    Local(String),
}

fn regional_tabs_for_country(country_code: Option<&str>) -> Vec<(BrowseRegionTab, String)> {
    let mut tabs = vec![
        (BrowseRegionTab::Korean, "Korean Series".to_owned()),
        (BrowseRegionTab::Japanese, "Japanese Series".to_owned()),
        (BrowseRegionTab::Asian, "Asian Series".to_owned()),
    ];
    if let Some(code) = country_code
        .map(str::trim)
        .filter(|c| !c.is_empty() && !is_standalone_region(c))
        && let Some(label) = country_code_to_series_label(code)
    {
        tabs.push((
            BrowseRegionTab::Local(code.to_ascii_uppercase()),
            label,
        ));
    }
    tabs
}

const SORT_OPTIONS: &[(&str, BrowseSortField, BrowseSortDir)] = &[
    ("Most Popular", BrowseSortField::Popularity, BrowseSortDir::Desc),
    ("Least Popular", BrowseSortField::Popularity, BrowseSortDir::Asc),
    ("Highest Rated", BrowseSortField::Rating, BrowseSortDir::Desc),
    ("Lowest Rated", BrowseSortField::Rating, BrowseSortDir::Asc),
    ("Newest First", BrowseSortField::Year, BrowseSortDir::Desc),
    ("Oldest First", BrowseSortField::Year, BrowseSortDir::Asc),
    ("Title A–Z", BrowseSortField::Title, BrowseSortDir::Asc),
    ("Title Z–A", BrowseSortField::Title, BrowseSortDir::Desc),
    ("Most Voted", BrowseSortField::MostVoted, BrowseSortDir::Desc),
];

fn current_sort_label(field: BrowseSortField, dir: BrowseSortDir) -> &'static str {
    match (field, dir) {
        (BrowseSortField::Popularity, BrowseSortDir::Desc) => "Most Popular",
        (BrowseSortField::Popularity, BrowseSortDir::Asc) => "Least Popular",
        (BrowseSortField::Rating, BrowseSortDir::Desc) => "Highest Rated",
        (BrowseSortField::Rating, BrowseSortDir::Asc) => "Lowest Rated",
        (BrowseSortField::Year, BrowseSortDir::Desc) => "Newest First",
        (BrowseSortField::Year, BrowseSortDir::Asc) => "Oldest First",
        (BrowseSortField::Title, BrowseSortDir::Asc) => "Title A–Z",
        (BrowseSortField::Title, BrowseSortDir::Desc) => "Title Z–A",
        (BrowseSortField::MostVoted, BrowseSortDir::Desc) => "Most Voted",
        (BrowseSortField::MostVoted, BrowseSortDir::Asc) => "Least Voted",
    }
}

#[derive(Debug, Clone)]
pub struct GenreBrowseState {
    pub media_type: BrowseMediaType,
    pub selected_genre: Option<u64>,
    pub sort_field: BrowseSortField,
    pub sort_dir: BrowseSortDir,
    pub sort_menu_open: bool,
    pub items: Vec<MediaItem>,
    pub page: u32,
    pub has_more: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub lang: String,
    pub accent: Color32,
    pub canvas_bg: Color32,
    pub show_imdb_badge: bool,
    pub show_tmdb_badge: bool,
    pub selected_region: Option<BrowseRegionTab>,
    pub detected_country_code: Option<String>,
}

impl Default for GenreBrowseState {
    fn default() -> Self {
        Self::new()
    }
}

impl GenreBrowseState {
    pub fn new() -> Self {
        Self {
            media_type: BrowseMediaType::Movie,
            selected_genre: None,
            sort_field: BrowseSortField::Popularity,
            sort_dir: BrowseSortDir::Desc,
            sort_menu_open: false,
            items: Vec::new(),
            page: 1,
            has_more: true,
            loading: false,
            error: None,
            lang: "en".to_owned(),
            accent: Palette::ACCENT,
            canvas_bg: SURFACE_PURE_BLACK,
            show_imdb_badge: true,
            show_tmdb_badge: true,
            selected_region: None,
            detected_country_code: None,
        }
    }

    pub fn reset_for(&mut self, media_type: BrowseMediaType, genre_id: Option<u64>) {
        self.media_type = media_type;
        self.selected_genre = genre_id;
        self.selected_region = None;
        self.sort_menu_open = false;
        self.items.clear();
        self.page = 1;
        self.has_more = true;
        self.loading = true;
        self.error = None;
    }

    pub fn reset_for_region(&mut self, region: BrowseRegionTab) {
        self.media_type = BrowseMediaType::Tv;
        self.selected_genre = None;
        self.selected_region = Some(region);
        self.sort_menu_open = false;
        self.items.clear();
        self.page = 1;
        self.has_more = true;
        self.loading = true;
        self.error = None;
    }

    /// Maps the current Browse selection (regional tab or Movie/TV genre) to `RowSource`
    /// for paginated TMDB queries.
    #[allow(dead_code)]
    pub fn row_source_for_selection(&self) -> RowSource {
        if let Some(region) = &self.selected_region {
            return match region {
                BrowseRegionTab::Korean => RowSource::KoreanSeries,
                BrowseRegionTab::Japanese => RowSource::JapaneseSeries,
                BrowseRegionTab::Asian => RowSource::AsianSeries,
                BrowseRegionTab::Local(country_code) => RowSource::LocalCountrySeries {
                    country_code: country_code.clone(),
                },
            };
        }
        match (self.media_type, self.selected_genre) {
            (BrowseMediaType::Tv, Some(28)) => RowSource::ActionTv,
            (BrowseMediaType::Tv, Some(12)) => RowSource::AdventureTv,
            (BrowseMediaType::Tv, Some(878)) => RowSource::SciFiTv,
            (BrowseMediaType::Tv, Some(14)) => RowSource::FantasyTv,
            (BrowseMediaType::Tv, Some(genre_id)) => RowSource::DiscoverTv {
                genre_id: genre_id as u32,
            },
            (BrowseMediaType::Tv, None) => RowSource::PopularTv,
            (BrowseMediaType::Movie, Some(genre_id)) => RowSource::DiscoverMovie {
                genre_id: genre_id as u32,
            },
            (BrowseMediaType::Movie, None) => RowSource::PopularMovies,
        }
    }

    pub fn reset_for_sort(&mut self, sort_field: BrowseSortField, sort_dir: BrowseSortDir) {
        self.sort_field = sort_field;
        self.sort_dir = sort_dir;
        self.sort_menu_open = false;
        self.items.clear();
        self.page = 0;
        self.has_more = true;
        self.loading = true;
        self.error = None;
    }

    pub fn tmdb_sort_by(&self) -> &'static str {
        self.sort_field.tmdb_sort_by(self.media_type, self.sort_dir)
    }
}

#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum BrowseAction {
    None,
    Back,
    OpenMedia(MediaItem, Rect),
    FetchPage {
        media_type: BrowseMediaType,
        genre_id: Option<u64>,
        page: u32,
        sort_by: &'static str,
    },
    Retry,
}

/// Renders the Genre Browse screen with top bar, segmented Movies/TV toggle,
/// wrapped genre filter pills, responsive 2:3 poster grid, infinite scroll,
/// and loading/error/empty states.
pub fn render_genre_browse(
    state: &mut GenreBrowseState,
    images: &mut ImageCache,
    hidden_keys: &HashSet<(String, u64)>,
    ui: &mut egui::Ui,
    dt: f32,
) -> BrowseAction {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let dt = dt.clamp(0.001, 0.05);
    let full_w = ui.available_width();
    let layout = LayoutScale::for_viewport(full_w);
    let surface_key = surface_theme_from_canvas(state.canvas_bg);
    ctx.data_mut(|d| {
        d.insert_temp(egui::Id::new("velvet_live_accent"), state.accent);
        d.insert_temp(egui::Id::new("velvet_live_surface_theme"), surface_key);
    });

    let mut action = BrowseAction::None;

    // Paint canvas background across the screen area.
    let screen_rect = ui.max_rect();
    ui.painter()
        .rect_filled(screen_rect, CornerRadius::ZERO, surface_canvas_color(surface_key));
    let accent = state.accent;
    let lang = state.lang.clone();

    ui.add_space(Space::LG);

    // ── Top Bar: Transparent Back Arrow, Title, Movies / TV Shows underline tabs & Sort dropdown ──
    let mut sort_trigger_rect: Option<Rect> = None;
    let mut sort_trigger_clicked = false;
    let underline_anim_time = if reduced { 0.0 } else { 0.18 };

    padded_section(ui, layout.gutter_x, |ui, content_w| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = Space::MD;

            if crate::theme::transparent_back_button(ui, "browse_back").clicked() {
                action = BrowseAction::Back;
            }

            let title_sz = (layout.section_title_size + 5.0).clamp(22.0, 30.0);
            ui.label(
                egui::RichText::new(crate::i18n::tr(&lang, "browse.title"))
                    .font(font_bold(title_sz))
                    .color(Palette::INK),
            );

            // Right-aligned Movies / TV Shows underline tabs + Sort by dropdown trigger
            let remaining_w = (content_w - 260.0).max(0.0);
            if remaining_w > 0.0 {
                let mut active_media_rect: Option<Rect> = None;

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;

                    // Sort dropdown trigger (far right)
                    let sort_label = format!(
                        "{}: {} ▾",
                        crate::i18n::tr(&lang, "browse.sort_by"),
                        current_sort_label(state.sort_field, state.sort_dir)
                    );
                    let trigger_resp = render_sort_trigger(
                        ui,
                        &sort_label,
                        state.sort_menu_open,
                        dt,
                        reduced,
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
                        "browse_media_tab",
                        crate::i18n::tr(&lang, "nav.tv_shows"),
                        tv_active,
                        14.5,
                        dt,
                    );
                    if tv_active {
                        active_media_rect = Some(tv_resp.rect);
                    }
                    if tv_resp.clicked() && (!tv_active || state.selected_region.is_some()) {
                        state.reset_for(BrowseMediaType::Tv, None);
                        action = BrowseAction::FetchPage {
                            media_type: BrowseMediaType::Tv,
                            genre_id: None,
                            page: 1,
                            sort_by: state.tmdb_sort_by(),
                        };
                    }

                    ui.add_space(20.0);

                    // Movies tab (left of TV Shows)
                    let movie_active = state.media_type == BrowseMediaType::Movie;
                    let movie_resp = render_underline_tab(
                        ui,
                        "browse_media_tab",
                        crate::i18n::tr(&lang, "nav.movies"),
                        movie_active,
                        14.5,
                        dt,
                    );
                    if movie_active {
                        active_media_rect = Some(movie_resp.rect);
                    }
                    if movie_resp.clicked() && (!movie_active || state.selected_region.is_some()) {
                        state.reset_for(BrowseMediaType::Movie, None);
                        action = BrowseAction::FetchPage {
                            media_type: BrowseMediaType::Movie,
                            genre_id: None,
                            page: 1,
                            sort_by: state.tmdb_sort_by(),
                        };
                    }
                });

                if let Some(trect) = active_media_rect {
                    let anim_x = ctx.animate_value_with_time(
                        egui::Id::new("browse_media_underline_x"),
                        trect.left(),
                        underline_anim_time,
                    );
                    let anim_w = ctx.animate_value_with_time(
                        egui::Id::new("browse_media_underline_w"),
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
            }
        });

        ui.add_space(Space::MD);

        // ── Wrapped Genre Filter Underline Tabs ──
        let genres = match state.media_type {
            BrowseMediaType::Movie => MOVIE_GENRES,
            BrowseMediaType::Tv => TV_GENRES,
        };
        let regional_tabs = regional_tabs_for_country(state.detected_country_code.as_deref());
        let mut active_genre_rect: Option<Rect> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(20.0, 12.0);
            for opt in genres {
                let active = state.selected_region.is_none() && state.selected_genre == opt.id;
                let resp = render_underline_tab(
                    ui,
                    ("browse_genre_tab", state.media_type.as_tmdb_str()),
                    opt.label,
                    active,
                    14.0,
                    dt,
                );
                if active {
                    active_genre_rect = Some(resp.rect);
                }
                if resp.clicked() && !active {
                    state.reset_for(state.media_type, opt.id);
                    action = BrowseAction::FetchPage {
                        media_type: state.media_type,
                        genre_id: opt.id,
                        page: 1,
                        sort_by: state.tmdb_sort_by(),
                    };
                }
            }
            for (region_tab, label) in &regional_tabs {
                let active = state.selected_region.as_ref() == Some(region_tab);
                let resp = render_underline_tab(
                    ui,
                    ("browse_region_tab", label.as_str()),
                    label,
                    active,
                    14.0,
                    dt,
                );
                if active {
                    active_genre_rect = Some(resp.rect);
                }
                if resp.clicked() && !active {
                    state.reset_for_region(region_tab.clone());
                    action = BrowseAction::FetchPage {
                        media_type: BrowseMediaType::Tv,
                        genre_id: None,
                        page: 1,
                        sort_by: state.tmdb_sort_by(),
                    };
                }
            }
        });

        if let Some(trect) = active_genre_rect {
            let anim_x = ctx.animate_value_with_time(
                egui::Id::new("browse_genre_underline_x"),
                trect.left(),
                underline_anim_time,
            );
            let anim_y = ctx.animate_value_with_time(
                egui::Id::new("browse_genre_underline_y"),
                trect.bottom() + 4.0,
                underline_anim_time,
            );
            let anim_w = ctx.animate_value_with_time(
                egui::Id::new("browse_genre_underline_w"),
                trect.width(),
                underline_anim_time,
            );
            let ind_rect = Rect::from_min_size(
                Pos2::new(anim_x, anim_y),
                Vec2::new(anim_w.max(12.0), 2.0),
            );
            ui.painter()
                .rect_filled(ind_rect, CornerRadius::same(1), accent);
        }

        ui.add_space(4.0);
    });

    // ── Floating Sort Dropdown Panel ──
    if state.sort_menu_open
        && let Some(trigger_rect) = sort_trigger_rect
    {
        let menu_w = 220.0_f32;
        let menu_x = (trigger_rect.right() - menu_w).max(screen_rect.left() + layout.gutter_x);
        let menu_pos = Pos2::new(menu_x, trigger_rect.bottom() + 6.0);
            let mut panel_rect = Rect::NOTHING;

            egui::Area::new(egui::Id::new("browse_sort_dropdown"))
                .order(egui::Order::Foreground)
                .fixed_pos(menu_pos)
                .fade_in(false)
                .show(&ctx, |ui| {
                    let est_h = 12.0 + SORT_OPTIONS.len() as f32 * 34.0;
                    paint_elevation_shadow(
                        ui.painter(),
                        Rect::from_min_size(menu_pos, Vec2::new(menu_w, est_h)),
                        Radius::CARD,
                        0.72,
                    );

                    let frame = egui::Frame::NONE
                        .fill(surface_elevated_color(surface_key))
                        .corner_radius(CornerRadius::same(Radius::CARD))
                        .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
                        .inner_margin(egui::Margin::symmetric(0, 6));

                    let resp = frame.show(ui, |ui| {
                        ui.set_width(menu_w);
                        ui.spacing_mut().item_spacing.y = 0.0;

                        for &(label, field, dir) in SORT_OPTIONS {
                            let is_active =
                                state.sort_field == field && state.sort_dir == dir;
                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                Vec2::new(menu_w, 34.0),
                                Sense::click(),
                            );
                            let hovered = row_resp.hovered();
                            if hovered {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if row_resp.has_focus() {
                                paint_focus_ring(ui.painter(), row_rect.shrink(1.0), 4.0, Palette::INK);
                            }

                            if is_active || hovered {
                                ui.painter().rect_filled(
                                    row_rect,
                                    CornerRadius::ZERO,
                                    Color32::from_rgba_unmultiplied(
                                        accent.r(),
                                        accent.g(),
                                        accent.b(),
                                        42,
                                    ),
                                );
                            }

                            let text_color = if is_active || hovered {
                                Palette::INK
                            } else {
                                Palette::INK_SECONDARY
                            };

                            ui.painter().text(
                                Pos2::new(row_rect.left() + 14.0, row_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                if is_active {
                                    font_bold(13.5)
                                } else {
                                    font_regular(13.5)
                                },
                                text_color,
                            );

                            if is_active {
                                ui.painter().circle_filled(
                                    Pos2::new(row_rect.right() - 14.0, row_rect.center().y),
                                    3.0,
                                    accent,
                                );
                            }

                            if row_resp.clicked() {
                                state.sort_menu_open = false;
                                if state.sort_field != field || state.sort_dir != dir {
                                    state.reset_for_sort(field, dir);
                                    action = BrowseAction::FetchPage {
                                        media_type: state.media_type,
                                        genre_id: state.selected_genre,
                                        page: 1,
                                        sort_by: state.tmdb_sort_by(),
                                    };
                                }
                            }
                        }
                    });

                    panel_rect = resp.response.rect;
                });

            let escape_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            let clicked_outside = !sort_trigger_clicked
                && ctx.input(|i| i.pointer.any_pressed())
                && ctx.input(|i| {
                    i.pointer
                        .interact_pos()
                        .map(|pos| !panel_rect.contains(pos) && !trigger_rect.contains(pos))
                        .unwrap_or(false)
                });
            if escape_pressed || clicked_outside {
                state.sort_menu_open = false;
            }
    }

    ui.add_space(Space::MD);

    // Subtle hairline divider between sticky filter header and scroll body
    let div_rect = Rect::from_min_size(
        Pos2::new(screen_rect.left() + layout.gutter_x, ui.cursor().top()),
        Vec2::new((full_w - layout.gutter_x * 2.0).max(0.0), 1.0),
    );
    ui.painter().rect_filled(div_rect, CornerRadius::ZERO, Palette::BORDER);
    ui.add_space(Space::XS);

    // ── Scrollable Poster Grid & States ──
    let scroll_out = egui::ScrollArea::vertical()
        .id_salt((
            "browse_genre_scroll",
            state.media_type.as_tmdb_str(),
            state.selected_genre,
            state.tmdb_sort_by(),
        ))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let show_imdb = state.show_imdb_badge;
            let show_tmdb = state.show_tmdb_badge;
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    right: 12,
                    ..egui::Margin::ZERO
                })
                .show(ui, |ui| {
                    let browse_entry_key = {
                        use std::hash::{Hash, Hasher};
                        let mut h = std::collections::hash_map::DefaultHasher::new();
                        (state.media_type as u8).hash(&mut h);
                        state.selected_genre.hash(&mut h);
                        h.finish()
                    };
                    let (entry_alpha, entry_y) = crate::theme::page_entry_progress(
                        &ctx,
                        egui::Id::new("page_entry_browse"),
                        browse_entry_key,
                        0.20,
                    );
                    ui.multiply_opacity(entry_alpha);
                    if entry_y > 0.01 {
                        ui.add_space(entry_y);
                    }
                    ui.add_space(Space::MD);

                    padded_section(ui, layout.gutter_x, |ui, content_w| {
                        let gap = layout.rail_gap;
                        let cols = compute_grid_columns(content_w, layout);
                        let card_w = ((content_w - gap * (cols.saturating_sub(1)) as f32)
                            / cols as f32)
                            .floor()
                            .max(120.0);
                        let card_size = Vec2::new(card_w, (card_w * 1.5).round());

                        let exclude_animation = state.selected_region.is_some();
                        let visible_items: Vec<&MediaItem> = state
                            .items
                            .iter()
                            .filter(|item| !hidden_keys.contains(&(item.media_type.clone(), item.id)))
                            .filter(|item| !exclude_animation || !item.genre_ids.contains(&16))
                            .collect();

                        if state.loading && state.items.is_empty() {
                            // Initial loading: 12 animated 2:3 poster skeletons
                            render_skeleton_grid(ui, cols, gap, card_size);
                        } else if let Some(err_msg) =
                            state.error.clone().filter(|_| state.items.is_empty())
                        {
                            // Error / Offline state
                            if render_error_card(ui, content_w, &err_msg) {
                                action = BrowseAction::Retry;
                            }
                        } else if !state.loading && visible_items.is_empty() {
                            // Empty state
                            if render_empty_card(ui, content_w) {
                                state.sort_field = BrowseSortField::Popularity;
                                state.sort_dir = BrowseSortDir::Desc;
                                state.reset_for(state.media_type, None);
                                action = BrowseAction::FetchPage {
                                    media_type: state.media_type,
                                    genre_id: None,
                                    page: 1,
                                    sort_by: state.tmdb_sort_by(),
                                };
                            }
                        } else {
                            // Responsive 2:3 poster grid
                            for row in visible_items.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for item in row {
                                        if let Some(rect) = render_poster_card(
                                            ui,
                                            images,
                                            item,
                                            card_size,
                                            dt,
                                            reduced,
                                            show_imdb || show_tmdb,
                                        ) {
                                            action =
                                                BrowseAction::OpenMedia((*item).clone(), rect);
                                        }
                                    }
                                });
                                ui.add_space(gap);
                            }

                            // Loading next page footer
                            if state.loading {
                                render_loading_footer(ui, content_w, reduced, state.accent);
                            } else if let Some(err_msg) = state.error.as_deref()
                                && render_inline_retry_footer(ui, content_w, err_msg)
                            {
                                action = BrowseAction::Retry;
                            }
                        }
                    });

                    ui.add_space(Space::XXL);
                });
        });

    // ── Infinite Scroll Trigger ──
    if matches!(action, BrowseAction::None)
        && !state.loading
        && state.has_more
        && !state.items.is_empty()
    {
        let content_h = scroll_out.content_size.y;
        let viewport_h = scroll_out.inner_rect.height();
        let offset_y = scroll_out.state.offset.y;
        let remaining = content_h - (offset_y + viewport_h);
        if content_h > 0.0 && remaining <= INFINITE_SCROLL_THRESHOLD_PX {
            state.loading = true;
            action = BrowseAction::FetchPage {
                media_type: state.media_type,
                genre_id: state.selected_genre,
                page: state.page + 1,
                sort_by: state.tmdb_sort_by(),
            };
        }
    }

    action
}

/// Computes 5–7 columns based on `LayoutScale::for_viewport` and available content width.
fn compute_grid_columns(content_w: f32, layout: LayoutScale) -> usize {
    let ideal = ((content_w + layout.rail_gap) / (layout.poster_size.x + layout.rail_gap)).floor();
    (ideal as usize).clamp(5, 7)
}

/// Renders 12 animated 2:3 poster skeletons in the responsive grid.
fn render_skeleton_grid(ui: &mut egui::Ui, cols: usize, gap: f32, card_size: Vec2) {
    let mut remaining = INITIAL_SKELETON_COUNT;
    while remaining > 0 {
        let row_count = remaining.min(cols);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for _ in 0..row_count {
                let (rect, _) = ui.allocate_exact_size(card_size, Sense::hover());
                paint_skeleton_rect(ui, rect, Radius::CARD);
            }
        });
        ui.add_space(gap);
        remaining -= row_count;
    }
}

/// Renders a single 2:3 poster card with hover lift (`1.035`), press compression (`0.97`),
/// reduced-motion compliance, cover UV cropping, and bottom scrim metadata.
fn render_poster_card(
    ui: &mut egui::Ui,
    images: &mut ImageCache,
    item: &MediaItem,
    card_size: Vec2,
    dt: f32,
    reduced: bool,
    show_rating: bool,
) -> Option<Rect> {
    let ctx = ui.ctx().clone();
    let (alloc_rect, response) = ui.allocate_exact_size(card_size, Sense::click());

    if !ui.is_rect_visible(alloc_rect.expand(24.0)) {
        return response.clicked().then_some(alloc_rect);
    }

    let id = ui.make_persistent_id(("browse_poster_card", &item.media_type, item.id));
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let hover_e = animate_exp_bool(&ctx, id.with("hover"), hovered, 24.0, 20.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("press"), pressed, 32.0, 24.0, dt);

    // Zero layout reflow: scale visual_rect inside fixed alloc_rect.
    // Hover lifts 1.0 -> 1.035; press compresses toward 0.97; reduced motion stays 1.0.
    let scale = if reduced {
        1.0
    } else {
        let hover_scale = 1.0 + 0.035 * hover_e;
        let press_scale = 1.0 - 0.03 * press_e;
        (hover_scale * press_scale).clamp(0.95, 1.05)
    };

    let visual_rect = Rect::from_center_size(alloc_rect.center(), alloc_rect.size() * scale);
    let cr = CornerRadius::same(Radius::CARD);
    let painter = ui.painter();

    if hover_e > 0.01 {
        paint_elevation_shadow(painter, visual_rect, Radius::CARD, hover_e * 0.8);
    }

    let surface_key = live_surface_theme(&ctx);
    let card_fill = surface_card_color(surface_key);
    let mut painted_poster = false;
    if let Some(url) = item.poster_url.as_deref() {
        if let Some((tex, tex_size, img_alpha)) = images.get_or_load(&ctx, url) {
            let uv = cover_uv(tex_size, visual_rect.size());
            let tint = with_alpha(Color32::WHITE, img_alpha);
            painter.rect_filled(visual_rect, cr, card_fill);
            paint_rounded_image(ui, visual_rect, tex, uv, cr, tint);
            painted_poster = true;
        } else {
            paint_skeleton_rect(ui, visual_rect, Radius::CARD);
        }
    } else {
        painter.rect_filled(visual_rect, cr, card_fill);
    }

    // Bottom gradient scrim for title/year/rating legibility
    let scrim_strength = if painted_poster {
        0.68 + 0.22 * hover_e
    } else {
        0.85
    };
    let scrim_h = (visual_rect.height() * 0.42).clamp(64.0, 128.0);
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
            (232.0 * scrim_strength) as u8,
        ),
        10,
        Radius::CARD,
    );

    // Title + Year + Rating
    let max_title_chars = ((visual_rect.width() / 7.5) as usize).clamp(14, 28);
    let title_str = truncate_chars(&item.title, max_title_chars);
    let title_galley = painter.layout_no_wrap(title_str, font_bold(12.5), Palette::INK);

    let mut meta_parts = Vec::with_capacity(2);
    if let Some(year) = item.year.as_deref().filter(|y| !y.is_empty()) {
        meta_parts.push(year.to_owned());
    }
    if show_rating && item.rating > 0.0 {
        meta_parts.push(format!("{:.1}", item.rating));
    }
    let meta_str = meta_parts.join("  •  ");
    let meta_galley = if !meta_str.is_empty() {
        Some(painter.layout_no_wrap(meta_str, font_regular(11.0), Palette::INK_SECONDARY))
    } else {
        None
    };

    let pad_x = 10.0;
    let pad_bottom = 10.0;
    let mut text_y = visual_rect.bottom() - pad_bottom;
    if let Some(mg) = meta_galley {
        text_y -= mg.size().y;
        painter.galley(Pos2::new(visual_rect.left() + pad_x, text_y), mg, Palette::INK_SECONDARY);
        text_y -= 2.0;
    }
    text_y -= title_galley.size().y;
    painter.galley(Pos2::new(visual_rect.left() + pad_x, text_y), title_galley, Palette::INK);

    // Subtle border highlight on hover
    let border_color = lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e);
    painter.rect_stroke(
        visual_rect,
        cr,
        Stroke::new(if hover_e > 0.05 { 1.5_f32 } else { 1.0_f32 }, border_color),
        StrokeKind::Inside,
    );

    response.clicked().then_some(visual_rect)
}

/// Centered dark-glass Error / Offline card with warning icon and "Try Again" primary button.
fn render_error_card(ui: &mut egui::Ui, content_w: f32, error_msg: &str) -> bool {
    let mut retry_clicked = false;
    let card_w = content_w.min(460.0);

    ui.add_space(Space::XXL);
    ui.horizontal(|ui| {
        let pad_left = ((content_w - card_w) * 0.5).max(0.0);
        ui.add_space(pad_left);

        let frame = egui::Frame::NONE
            .fill(surface_elevated_color(live_surface_theme(ui.ctx())))
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
            .inner_margin(egui::Margin::symmetric(32, 28));

        let resp = frame.show(ui, |ui| {
            ui.set_width((card_w - 64.0).max(200.0));
            ui.vertical_centered(|ui| {
                // Warning triangle icon inside subtle crimson-tinted badge
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                ui.painter().circle_filled(
                    icon_rect.center(),
                    24.0,
                    Color32::from_rgba_unmultiplied(229, 9, 20, 28),
                );
                paint_warning_icon(ui.painter(), icon_rect.shrink(11.0), Palette::ACCENT);

                ui.add_space(Space::MD);

                let lower = error_msg.to_ascii_lowercase();
                let heading = if lower.contains("offline")
                    || lower.contains("network")
                    || lower.contains("connect")
                    || lower.contains("dns")
                    || lower.contains("timed out")
                {
                    "You Appear to Be Offline"
                } else {
                    "Couldn't Load Titles"
                };

                ui.label(
                    egui::RichText::new(heading)
                        .font(font_bold(18.0))
                        .color(Palette::INK),
                );

                ui.add_space(Space::SM);

                ui.label(
                    egui::RichText::new(error_msg)
                        .font(font_regular(13.5))
                        .color(Palette::INK_SECONDARY),
                );

                ui.add_space(Space::LG);

                if cinema_button(
                    ui,
                    "browse_retry_btn",
                    Some(Icon::Refresh),
                    "Try Again",
                    true,
                    Vec2::new(148.0, 40.0),
                )
                .clicked()
                {
                    retry_clicked = true;
                }
            });
        });

        paint_elevation_shadow(ui.painter(), resp.response.rect, Radius::MODAL, 0.55);
    });

    retry_clicked
}

/// Centered clean empty state card with "No titles found in this genre" and "Reset Filters" action.
fn render_empty_card(ui: &mut egui::Ui, content_w: f32) -> bool {
    let mut reset_clicked = false;
    let card_w = content_w.min(440.0);

    ui.add_space(Space::XXL);
    ui.horizontal(|ui| {
        let pad_left = ((content_w - card_w) * 0.5).max(0.0);
        ui.add_space(pad_left);

        let surface_key = live_surface_theme(ui.ctx());
        let frame = egui::Frame::NONE
            .fill(surface_elevated_color(surface_key))
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .inner_margin(egui::Margin::symmetric(32, 28));

        frame.show(ui, |ui| {
            ui.set_width((card_w - 64.0).max(200.0));
            ui.vertical_centered(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter().circle_filled(
                    icon_rect.center(),
                    22.0,
                    surface_card_color(surface_key),
                );
                paint_icon(ui.painter(), icon_rect.shrink(11.0), Icon::Search, Palette::INK_MUTED);

                ui.add_space(Space::MD);

                ui.label(
                    egui::RichText::new("No titles found in this genre")
                        .font(font_bold(17.0))
                        .color(Palette::INK),
                );

                ui.add_space(Space::SM);

                ui.label(
                    egui::RichText::new(
                        "Try switching media types or resetting your genre filter to explore popular titles.",
                    )
                    .font(font_regular(13.5))
                    .color(Palette::INK_SECONDARY),
                );

                ui.add_space(Space::LG);

                if cinema_button(
                    ui,
                    "browse_reset_filters_btn",
                    Some(Icon::Refresh),
                    "Reset Filters",
                    false,
                    Vec2::new(152.0, 38.0),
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

/// Compact centered spinner + "Loading more titles..." footer during infinite scroll pagination.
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
        paint_spinner(ui.painter(), spin_rect.center(), 8.0, 2.0, accent, time);

        ui.label(
            egui::RichText::new("Loading more titles...")
                .font(font_regular(13.5))
                .color(Palette::INK_SECONDARY),
        );
    });
}

/// Compact inline retry footer when a subsequent pagination fetch fails while items are already visible.
fn render_inline_retry_footer(ui: &mut egui::Ui, content_w: f32, error_msg: &str) -> bool {
    let mut retry_clicked = false;
    ui.add_space(Space::SM);
    ui.vertical_centered(|ui| {
        ui.set_max_width(content_w);
        ui.label(
            egui::RichText::new(error_msg)
                .font(font_regular(13.0))
                .color(Palette::INK_SECONDARY),
        );
        ui.add_space(Space::SM);
        if cinema_button(
            ui,
            "browse_page_retry_btn",
            Some(Icon::Refresh),
            "Try Again",
            false,
            Vec2::new(124.0, 34.0),
        )
        .clicked()
        {
            retry_clicked = true;
        }
    });
    retry_clicked
}

/// Crisp geometric warning triangle with exclamation mark matching `crate::icons` stroke conventions.
fn paint_warning_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let sw = (s * 0.095).clamp(1.6, 2.6);
    let stroke = Stroke::new(sw, color);

    let top = Pos2::new(c.x, c.y - s * 0.40);
    let bl = Pos2::new(c.x - s * 0.44, c.y + s * 0.36);
    let br = Pos2::new(c.x + s * 0.44, c.y + s * 0.36);

    painter.add(PathShape::closed_line(vec![top, br, bl], stroke));
    painter.line_segment(
        [Pos2::new(c.x, c.y - s * 0.12), Pos2::new(c.x, c.y + s * 0.12)],
        stroke,
    );
    painter.circle_filled(Pos2::new(c.x, c.y + s * 0.24), sw * 0.6, color);
}

/// Home-style minimal text tab with smooth hover brightening and zero pill chrome.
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

/// Sleek dark-glass trigger button for the Sort dropdown (`Radius::CONTROL`, 1px border, 0.97 press compression).
fn render_sort_trigger(
    ui: &mut egui::Ui,
    label: &str,
    open: bool,
    dt: f32,
    reduced: bool,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id("browse_sort_trigger");
    let font = font_regular(13.0);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, Palette::INK);
    let desired = Vec2::new((galley.size().x + 24.0).max(132.0), 32.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered || open, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if reduced { 1.0 } else { 1.0 - 0.03 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let surface_key = live_surface_theme(&ctx);
    let bg = lerp_color(
        surface_elevated_color(surface_key),
        surface_card_color(surface_key),
        hover_e,
    );
    let border = lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e);
    let fg = lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e);

    let painter = ui.painter();
    let cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    painter.rect_filled(draw_rect, cr, bg);
    painter.rect_stroke(draw_rect, cr, Stroke::new(1.0_f32, border), StrokeKind::Inside);
    painter.text(
        draw_rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font_regular(13.0),
        fg,
    );

    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tv_genres_split_action_adventure_scifi_fantasy() {
        assert!(!TV_GENRES.iter().any(|g| g.id == Some(10759)));
        assert!(!TV_GENRES.iter().any(|g| g.id == Some(10765)));
        let labels: Vec<&str> = TV_GENRES.iter().map(|g| g.label).collect();
        for expected in ["Action", "Adventure", "Sci-Fi", "Fantasy"] {
            assert!(labels.contains(&expected), "missing split TV genre: {expected}");
        }
    }

    #[test]
    fn regional_tabs_exclude_standalone_kr_jp_and_include_local_country() {
        let kr = regional_tabs_for_country(Some("KR"));
        assert_eq!(kr.len(), 3);
        let jp = regional_tabs_for_country(Some("JP"));
        assert_eq!(jp.len(), 3);
        let id = regional_tabs_for_country(Some("id"));
        assert_eq!(id.len(), 4);
        assert_eq!(id[3].0, BrowseRegionTab::Local("ID".to_owned()));
        assert_eq!(id[3].1, "Indonesian Series");
    }

    #[test]
    fn row_source_for_selection_maps_split_tv_and_regional_tabs() {
        let mut state = GenreBrowseState::new();
        state.reset_for(BrowseMediaType::Tv, Some(28));
        assert_eq!(state.row_source_for_selection(), RowSource::ActionTv);
        state.reset_for(BrowseMediaType::Tv, Some(12));
        assert_eq!(state.row_source_for_selection(), RowSource::AdventureTv);
        state.reset_for(BrowseMediaType::Tv, Some(878));
        assert_eq!(state.row_source_for_selection(), RowSource::SciFiTv);
        state.reset_for(BrowseMediaType::Tv, Some(14));
        assert_eq!(state.row_source_for_selection(), RowSource::FantasyTv);

        state.reset_for_region(BrowseRegionTab::Korean);
        assert_eq!(state.row_source_for_selection(), RowSource::KoreanSeries);
        state.reset_for_region(BrowseRegionTab::Local("GB".to_owned()));
        assert_eq!(
            state.row_source_for_selection(),
            RowSource::LocalCountrySeries {
                country_code: "GB".to_owned()
            }
        );
    }

    #[test]
    fn surface_theme_from_canvas_maps_all_three_themes() {
        assert_eq!(surface_theme_from_canvas(SURFACE_PURE_BLACK), "pure_black");
        assert_eq!(
            surface_theme_from_canvas(SURFACE_CINEMA_OBSIDIAN),
            "cinema_obsidian"
        );
        assert_eq!(
            surface_theme_from_canvas(SURFACE_GRAPHITE_SLATE),
            "graphite_slate"
        );
    }
}
