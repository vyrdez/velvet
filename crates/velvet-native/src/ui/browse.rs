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
use velvet_core::country::{
    country_code_to_movies_label, country_code_to_series_label, is_standalone_region,
};
use velvet_core::models::MediaItem;

use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::{ImageCache, cover_uv};
use crate::motion::{animate_exp_bool, is_reduced_motion};
use crate::theme::{
    HARBOR_HAIRLINE, LayoutScale, Palette, Radius, SURFACE_CINEMA_OBSIDIAN,
    SURFACE_GRAPHITE_SLATE, SURFACE_PURE_BLACK, Space, cinema_button, font_bold, font_regular,
    glass_dropdown_frame, glass_dropdown_open_t, glass_dropdown_snap_closed, lerp_color,
    padded_section,
    paint_elevation_shadow, paint_focus_ring, paint_glass_dropdown_row,
    paint_glass_dropdown_trigger, paint_rounded_image, paint_skeleton_rect,
    paint_vertical_gradient_rounded, surface_canvas_color, surface_card_color,
    surface_elevated_color, surface_scrim_color, truncate_chars, with_alpha,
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

pub const CANONICAL_GENRES: &[BrowseGenreOption] = &[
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

pub const MOVIE_GENRES: &[BrowseGenreOption] = CANONICAL_GENRES;

pub const TV_GENRES: &[BrowseGenreOption] = CANONICAL_GENRES;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BrowseRegionTab {
    Korean,
    Japanese,
    Asian,
    Local(String),
}

pub(crate) fn region_discover_params(
    region: Option<&BrowseRegionTab>,
) -> (Option<String>, Option<String>) {
    match region {
        Some(BrowseRegionTab::Korean) => (Some("KR".to_string()), None),
        Some(BrowseRegionTab::Japanese) => (Some("JP".to_string()), Some("16".to_string())),
        Some(BrowseRegionTab::Asian) => (
            Some(velvet_core::country::ASIAN_ORIGIN_COUNTRIES_EXCLUDING_KR_JP.to_string()),
            Some("16".to_string()),
        ),
        Some(BrowseRegionTab::Local(code)) => (Some(code.clone()), None),
        None => (None, None),
    }
}

pub(crate) fn regional_tabs_for_country(
    country_code: Option<&str>,
    media_type: BrowseMediaType,
) -> Vec<(BrowseRegionTab, String)> {
    let mut tabs = match media_type {
        BrowseMediaType::Movie => vec![
            (BrowseRegionTab::Korean, "Korean Movies".to_owned()),
            (BrowseRegionTab::Japanese, "Japanese Movies".to_owned()),
            (BrowseRegionTab::Asian, "Asian Movies".to_owned()),
        ],
        BrowseMediaType::Tv => vec![
            (BrowseRegionTab::Korean, "Korean Series".to_owned()),
            (BrowseRegionTab::Japanese, "Japanese Series".to_owned()),
            (BrowseRegionTab::Asian, "Asian Series".to_owned()),
        ],
    };
    if let Some(code) = country_code
        .map(str::trim)
        .filter(|c| !c.is_empty() && !is_standalone_region(c))
    {
        let label = match media_type {
            BrowseMediaType::Movie => Some(country_code_to_movies_label(code)),
            BrowseMediaType::Tv => country_code_to_series_label(code),
        };
        if let Some(label) = label {
            tabs.push((BrowseRegionTab::Local(code.to_ascii_uppercase()), label));
        }
    }
    tabs
}

const SORT_OPTIONS: &[(&str, BrowseSortField, BrowseSortDir)] = &[
    ("browse.sort_most_popular", BrowseSortField::Popularity, BrowseSortDir::Desc),
    ("browse.sort_least_popular", BrowseSortField::Popularity, BrowseSortDir::Asc),
    ("browse.sort_highest_rated", BrowseSortField::Rating, BrowseSortDir::Desc),
    ("browse.sort_lowest_rated", BrowseSortField::Rating, BrowseSortDir::Asc),
    ("browse.sort_newest_first", BrowseSortField::Year, BrowseSortDir::Desc),
    ("browse.sort_oldest_first", BrowseSortField::Year, BrowseSortDir::Asc),
    ("browse.sort_title_az", BrowseSortField::Title, BrowseSortDir::Asc),
    ("browse.sort_title_za", BrowseSortField::Title, BrowseSortDir::Desc),
    ("browse.sort_most_voted", BrowseSortField::MostVoted, BrowseSortDir::Desc),
];

fn current_sort_label(lang: &str, field: BrowseSortField, dir: BrowseSortDir) -> &str {
    let key = match (field, dir) {
        (BrowseSortField::Popularity, BrowseSortDir::Desc) => "browse.sort_most_popular",
        (BrowseSortField::Popularity, BrowseSortDir::Asc) => "browse.sort_least_popular",
        (BrowseSortField::Rating, BrowseSortDir::Desc) => "browse.sort_highest_rated",
        (BrowseSortField::Rating, BrowseSortDir::Asc) => "browse.sort_lowest_rated",
        (BrowseSortField::Year, BrowseSortDir::Desc) => "browse.sort_newest_first",
        (BrowseSortField::Year, BrowseSortDir::Asc) => "browse.sort_oldest_first",
        (BrowseSortField::Title, BrowseSortDir::Asc) => "browse.sort_title_az",
        (BrowseSortField::Title, BrowseSortDir::Desc) => "browse.sort_title_za",
        (BrowseSortField::MostVoted, BrowseSortDir::Desc) => "browse.sort_most_voted",
        (BrowseSortField::MostVoted, BrowseSortDir::Asc) => "browse.sort_least_voted",
    };
    crate::i18n::tr(lang, key)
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

    pub fn reset_for_media_type(&mut self, media_type: BrowseMediaType) {
        self.media_type = media_type;
        self.sort_menu_open = false;
        self.items.clear();
        self.page = 1;
        self.has_more = true;
        self.loading = true;
        self.error = None;
    }

    pub fn reset_for_region(&mut self, region: BrowseRegionTab) {
        self.selected_genre = None;
        self.selected_region = Some(region);
        self.sort_menu_open = false;
        self.items.clear();
        self.page = 1;
        self.has_more = true;
        self.loading = true;
        self.error = None;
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
    OpenSearch,
    OpenMedia(MediaItem, Rect),
    FetchPage {
        media_type: BrowseMediaType,
        genre_id: Option<u64>,
        region: Option<BrowseRegionTab>,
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

    let safe_top = crate::theme::android_safe_top_inset(&ctx);
    let portrait = crate::theme::is_android_portrait(&ctx);
    ui.add_space(if portrait { safe_top + 10.0 } else { Space::LG });

    // ── Top Bar: Transparent Back Arrow, Title, Movies / TV Shows underline tabs & Sort dropdown ──
    let mut sort_trigger_rect: Option<Rect> = None;
    let mut sort_trigger_clicked = false;
    let mut tab_strip_rect = Rect::NOTHING;
    let underline_anim_time = if reduced { 0.0 } else { 0.18 };
    let browse_burger_id = egui::Id::new("android_browse_burger_open");
    let mut browse_burger_open = if portrait {
        ctx.data(|d| d.get_temp::<bool>(browse_burger_id).unwrap_or(false))
    } else {
        ctx.data_mut(|d| d.insert_temp(browse_burger_id, false));
        false
    };
    let mut browse_burger_rect = Rect::NOTHING;

    let genres = match state.media_type {
        BrowseMediaType::Movie => MOVIE_GENRES,
        BrowseMediaType::Tv => TV_GENRES,
    };
    let regional_tabs =
        regional_tabs_for_country(state.detected_country_code.as_deref(), state.media_type);
    let active_filter_label: String = if let Some(ref reg) = state.selected_region {
        regional_tabs
            .iter()
            .find(|(t, _)| t == reg)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| crate::i18n::tr(&lang, "nav.genres").to_owned())
    } else {
        genres
            .iter()
            .find(|g| g.id == state.selected_genre)
            .map(|g| g.label.to_owned())
            .unwrap_or_else(|| "All".to_owned())
    };

    padded_section(ui, layout.gutter_x, |ui, content_w| {
        if portrait {
            // Image 3 Portrait Header: `[Genre ▾]` on left (opens full-screen More overlay) + Search icon on right
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let title_text = if state.selected_genre.is_none() && state.selected_region.is_none() {
                    crate::i18n::tr(&lang, "nav.genres").to_owned()
                } else {
                    active_filter_label.clone()
                };
                let g = ui.painter().layout_no_wrap(
                    title_text,
                    font_bold(21.0),
                    Color32::WHITE,
                );
                let trigger_w = (g.size().x + 26.0).min((content_w - 48.0).max(110.0));
                let (brect, bresp) = ui.allocate_exact_size(
                    Vec2::new(trigger_w, 36.0),
                    egui::Sense::click(),
                );
                browse_burger_rect = brect;
                let prs = animate_exp_bool(
                    &ctx,
                    egui::Id::new("portrait_browse_genre_btn_p"),
                    bresp.is_pointer_button_down_on(),
                    28.0,
                    22.0,
                    dt,
                );
                let sc = if reduced { 1.0 } else { 1.0 - 0.03 * prs };
                let drect = Rect::from_center_size(brect.center(), brect.size() * sc);
                ui.painter().galley(
                    Pos2::new(drect.left(), drect.center().y - g.size().y * 0.5),
                    g,
                    Color32::WHITE,
                );
                crate::icons::paint_icon(
                    ui.painter(),
                    Rect::from_center_size(
                        Pos2::new(drect.right() - 8.0, drect.center().y + 1.0),
                        Vec2::splat(13.0),
                    ),
                    crate::icons::Icon::ChevronDown,
                    Color32::WHITE,
                );
                if bresp.clicked() {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("android_more_overlay_open"), true);
                    });
                    state.sort_menu_open = false;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (srect, sresp) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
                    let sprs = animate_exp_bool(
                        &ctx,
                        egui::Id::new("portrait_browse_search_p"),
                        sresp.is_pointer_button_down_on(),
                        28.0,
                        22.0,
                        dt,
                    );
                    let ssc = if reduced { 1.0 } else { 1.0 - 0.03 * sprs };
                    crate::icons::paint_icon(
                        ui.painter(),
                        Rect::from_center_size(srect.center(), Vec2::splat(19.0 * ssc)),
                        crate::icons::Icon::Search,
                        Color32::WHITE,
                    );
                    if sresp.clicked() {
                        action = BrowseAction::OpenSearch;
                    }
                });
            });

            ui.add_space(10.0);

            // Row 2: Movies / TV Shows tabs on left + Sort by dropdown on right
            let row2_resp = ui.horizontal(|ui| {
                let mut active_media_rect: Option<Rect> = None;
                let movie_active = state.media_type == BrowseMediaType::Movie;
                let movie_resp = render_underline_tab(
                    ui,
                    "browse_media_tab",
                    crate::i18n::tr(&lang, "nav.movies"),
                    movie_active,
                    14.0,
                    dt,
                );
                if movie_active {
                    active_media_rect = Some(movie_resp.rect);
                }
                if movie_resp.clicked() && !movie_active {
                    state.reset_for_media_type(BrowseMediaType::Movie);
                    action = BrowseAction::FetchPage {
                        media_type: BrowseMediaType::Movie,
                        genre_id: state.selected_genre,
                        region: state.selected_region.clone(),
                        page: 1,
                        sort_by: state.tmdb_sort_by(),
                    };
                }
                ui.add_space(16.0);
                let tv_active = state.media_type == BrowseMediaType::Tv;
                let tv_resp = render_underline_tab(
                    ui,
                    "browse_media_tab",
                    crate::i18n::tr(&lang, "nav.tv_shows"),
                    tv_active,
                    14.0,
                    dt,
                );
                if tv_active {
                    active_media_rect = Some(tv_resp.rect);
                }
                if tv_resp.clicked() && !tv_active {
                    state.reset_for_media_type(BrowseMediaType::Tv);
                    action = BrowseAction::FetchPage {
                        media_type: BrowseMediaType::Tv,
                        genre_id: state.selected_genre,
                        region: state.selected_region.clone(),
                        page: 1,
                        sort_by: state.tmdb_sort_by(),
                    };
                }
                if let Some(trect) = active_media_rect {
                    let ind_rect = Rect::from_min_size(
                        Pos2::new(trect.left(), trect.bottom() + 4.0),
                        Vec2::new(trect.width().max(12.0), 2.0),
                    );
                    ui.painter()
                        .rect_filled(ind_rect, CornerRadius::same(1), accent);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let sort_label = format!(
                        "{}: {}",
                        crate::i18n::tr(&lang, "browse.sort_by"),
                        current_sort_label(&lang, state.sort_field, state.sort_dir)
                    );
                    let trigger_resp = paint_glass_dropdown_trigger(
                        ui,
                        egui::Id::new("browse_sort_trigger"),
                        &sort_label,
                        state.sort_menu_open,
                        116.0,
                    );
                    sort_trigger_rect = Some(trigger_resp.rect);
                    if trigger_resp.clicked() {
                        state.sort_menu_open = !state.sort_menu_open;
                        sort_trigger_clicked = true;
                        browse_burger_open = false;
                    }
                });
            });
            tab_strip_rect = row2_resp.response.rect;
            ui.add_space(6.0);
        } else {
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
                        "{}: {}",
                        crate::i18n::tr(&lang, "browse.sort_by"),
                        current_sort_label(&lang, state.sort_field, state.sort_dir)
                    );
                    let trigger_resp = paint_glass_dropdown_trigger(
                        ui,
                        egui::Id::new("browse_sort_trigger"),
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
                        "browse_media_tab",
                        crate::i18n::tr(&lang, "nav.tv_shows"),
                        tv_active,
                        14.5,
                        dt,
                    );
                    if tv_active {
                        active_media_rect = Some(tv_resp.rect);
                    }
                    if tv_resp.clicked() && !tv_active {
                        state.reset_for_media_type(BrowseMediaType::Tv);
                        action = BrowseAction::FetchPage {
                            media_type: BrowseMediaType::Tv,
                            genre_id: state.selected_genre,
                            region: state.selected_region.clone(),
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
                    if movie_resp.clicked() && !movie_active {
                        state.reset_for_media_type(BrowseMediaType::Movie);
                        action = BrowseAction::FetchPage {
                            media_type: BrowseMediaType::Movie,
                            genre_id: state.selected_genre,
                            region: state.selected_region.clone(),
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
        let mut active_genre_rect: Option<Rect> = None;
        let strip_resp = ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(18.0, 12.0);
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
                        region: state.selected_region.clone(),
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
                        media_type: state.media_type,
                        genre_id: None,
                        region: state.selected_region.clone(),
                        page: 1,
                        sort_by: state.tmdb_sort_by(),
                    };
                }
            }
        });
        tab_strip_rect = strip_resp.response.rect;

        if let Some(tab_rect) = active_genre_rect {
            let ind_rect = Rect::from_min_max(
                Pos2::new(tab_rect.left(), tab_rect.bottom() + 3.0),
                Pos2::new(tab_rect.right(), tab_rect.bottom() + 5.0),
            );
            ui.painter()
                .rect_filled(ind_rect, CornerRadius::same(1), accent);
        }

        ui.add_space(6.0);
        }
    });

    // ── Android Portrait: Scrollable Genre & Region Burger Menu Drawer ──
    if portrait {
        if browse_burger_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            browse_burger_open = false;
        }
        if browse_burger_open {
            egui::Area::new(egui::Id::new("android_browse_burger_scrim"))
                .order(egui::Order::Middle)
                .fixed_pos(screen_rect.min)
                .fade_in(false)
                .show(&ctx, |ui| {
                    let sresp = ui.allocate_response(screen_rect.size(), egui::Sense::click());
                    ui.painter().rect_filled(
                        screen_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(0, 0, 0, 150),
                    );
                    if sresp.clicked() {
                        browse_burger_open = false;
                    }
                });

            let menu_w = 248.0_f32.min((screen_rect.width() - 32.0).max(190.0));
            let menu_x = (browse_burger_rect.right() - menu_w)
                .clamp(screen_rect.left() + 12.0, (screen_rect.right() - menu_w - 12.0).max(12.0));
            let menu_pos = Pos2::new(menu_x, browse_burger_rect.bottom() + 6.0);
            let max_h = (screen_rect.height() * 0.66).clamp(240.0, 500.0);
            let mut close_menu = false;

            egui::Area::new(egui::Id::new("android_browse_burger_menu"))
                .order(egui::Order::Tooltip)
                .fixed_pos(menu_pos)
                .fade_in(false)
                .show(&ctx, |ui| {
                    glass_dropdown_frame(&ctx, 1.0)
                        .show(ui, |ui| {
                            ui.set_width(menu_w);
                            egui::ScrollArea::vertical()
                                .id_salt("android_browse_burger_scroll")
                                .max_height(max_h)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    for opt in genres {
                                        let active = state.selected_region.is_none()
                                            && state.selected_genre == opt.id;
                                        let row_resp =
                                            paint_glass_dropdown_row(ui, opt.label, active, None);
                                        if row_resp.clicked() {
                                            if !active {
                                                state.reset_for(state.media_type, opt.id);
                                                action = BrowseAction::FetchPage {
                                                    media_type: state.media_type,
                                                    genre_id: opt.id,
                                                    region: state.selected_region.clone(),
                                                    page: 1,
                                                    sort_by: state.tmdb_sort_by(),
                                                };
                                            }
                                            close_menu = true;
                                        }
                                    }
                                    if !regional_tabs.is_empty() {
                                        ui.add_space(4.0);
                                        let (drect, _) = ui.allocate_exact_size(
                                            Vec2::new(menu_w - 8.0, 1.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(drect, 0.0, Palette::BORDER);
                                        ui.add_space(4.0);
                                        for (region_tab, label) in &regional_tabs {
                                            let active =
                                                state.selected_region.as_ref() == Some(region_tab);
                                            let row_resp =
                                                paint_glass_dropdown_row(ui, label, active, None);
                                            if row_resp.clicked() {
                                                if !active {
                                                    state.reset_for_region(region_tab.clone());
                                                    action = BrowseAction::FetchPage {
                                                        media_type: state.media_type,
                                                        genre_id: None,
                                                        region: state.selected_region.clone(),
                                                        page: 1,
                                                        sort_by: state.tmdb_sort_by(),
                                                    };
                                                }
                                                close_menu = true;
                                            }
                                        }
                                    }
                                });
                        });
                });

            if close_menu {
                browse_burger_open = false;
            }
        }
        ctx.data_mut(|d| d.insert_temp(browse_burger_id, browse_burger_open));
    }

    // ── Floating Sort Dropdown Panel ──
    if let Some(trigger_rect) = sort_trigger_rect {
        let anim_id = egui::Id::new("browse_sort_dropdown_anim");
        let escape_pressed = state.sort_menu_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape_pressed {
            state.sort_menu_open = false;
            glass_dropdown_snap_closed(&ctx, anim_id);
        }
        let open_t = glass_dropdown_open_t(&ctx, anim_id, state.sort_menu_open);
        if open_t > 0.005 {
            let y_offset = if is_reduced_motion(&ctx) {
                0.0
            } else {
                -4.0 * (1.0 - open_t)
            };
            let row_w = 204.0_f32;
            let menu_w = row_w + 16.0;
            let min_x = screen_rect.left() + layout.gutter_x;
            let max_x = (screen_rect.right() - menu_w - 8.0).max(min_x);
            let menu_x = (trigger_rect.right() - menu_w).clamp(min_x, max_x);
            let menu_pos = Pos2::new(menu_x, trigger_rect.bottom() + 6.0 + y_offset);
            let mut panel_rect = Rect::NOTHING;

            egui::Area::new(egui::Id::new("browse_sort_dropdown"))
                .order(egui::Order::Foreground)
                .fixed_pos(menu_pos)
                .fade_in(false)
                .interactable(state.sort_menu_open)
                .show(&ctx, |ui| {
                    ui.multiply_opacity(open_t);
                    let resp = glass_dropdown_frame(&ctx, open_t).show(ui, |ui| {
                        ui.set_width(row_w);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        for &(label_key, field, dir) in SORT_OPTIONS {
                            let is_active = state.sort_field == field && state.sort_dir == dir;
                            let row_resp = paint_glass_dropdown_row(
                                ui,
                                crate::i18n::tr(&lang, label_key),
                                is_active,
                                None,
                            );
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
                                if state.sort_field != field || state.sort_dir != dir {
                                    state.reset_for_sort(field, dir);
                                    action = BrowseAction::FetchPage {
                                        media_type: state.media_type,
                                        genre_id: state.selected_genre,
                                        region: state.selected_region.clone(),
                                        page: 1,
                                        sort_by: state.tmdb_sort_by(),
                                    };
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

    // Subtle hairline divider cleanly below the entire wrapped tab strip
    let div_y = ui.cursor().top().max(tab_strip_rect.bottom() + 8.0);
    let advance_to_div = (div_y - ui.cursor().top()).max(0.0);
    if advance_to_div > 0.0 {
        ui.add_space(advance_to_div);
    }
    let div_rect = Rect::from_min_size(
        Pos2::new(screen_rect.left() + layout.gutter_x, div_y),
        Vec2::new((full_w - layout.gutter_x * 2.0).max(0.0), 1.0),
    );
    ui.painter().rect_filled(div_rect, CornerRadius::ZERO, Palette::BORDER);
    ui.add_space(1.0);

    // ── Scrollable Poster Grid & States ──
    let scroll_out = egui::ScrollArea::vertical()
        .id_salt((
            "browse_genre_scroll",
            state.media_type.as_tmdb_str(),
            state.selected_genre,
            &state.selected_region,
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
                        state.selected_region.hash(&mut h);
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
                    ui.add_space(16.0);

                    padded_section(ui, layout.gutter_x, |ui, content_w| {
                        let is_portrait = crate::theme::is_android_portrait(&ctx);
                        let gap = if is_portrait {
                            8.0
                        } else {
                            layout.rail_gap
                        };
                        let cols = if is_portrait {
                            3
                        } else {
                            compute_grid_columns(content_w, layout)
                        };
                        let card_w = ((content_w - gap * (cols.saturating_sub(1)) as f32)
                            / cols as f32)
                            .floor()
                            .max(80.0);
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
                            if render_error_card(ui, content_w, &err_msg, &lang) {
                                action = BrowseAction::Retry;
                            }
                        } else if !state.loading && visible_items.is_empty() {
                            // Empty state
                            if render_empty_card(ui, content_w, &lang) {
                                state.sort_field = BrowseSortField::Popularity;
                                state.sort_dir = BrowseSortDir::Desc;
                                state.reset_for(state.media_type, None);
                                action = BrowseAction::FetchPage {
                                    media_type: state.media_type,
                                    genre_id: None,
                                    region: state.selected_region.clone(),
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
                                render_loading_footer(ui, content_w, reduced, state.accent, &lang);
                            } else if let Some(err_msg) = state.error.as_deref()
                                && render_inline_retry_footer(ui, content_w, err_msg, &lang)
                            {
                                action = BrowseAction::Retry;
                            }
                        }
                    });

                    ui.add_space(Space::XXL + crate::theme::android_portrait_bottom_nav_height(&ctx));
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
                region: state.selected_region.clone(),
                page: state.page + 1,
                sort_by: state.tmdb_sort_by(),
            };
        }
    }

    action
}

/// Computes 3 columns on portrait phones and 5–7 columns on landscape/desktop.
fn compute_grid_columns(content_w: f32, layout: LayoutScale) -> usize {
    if content_w < 540.0 {
        return 3;
    }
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
fn render_error_card(ui: &mut egui::Ui, content_w: f32, error_msg: &str, lang: &str) -> bool {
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
                    crate::i18n::tr(lang, "browse.try_again"),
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
fn render_empty_card(ui: &mut egui::Ui, content_w: f32, lang: &str) -> bool {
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
                    egui::RichText::new(crate::i18n::tr(lang, "browse.empty_genre_title"))
                        .font(font_bold(17.0))
                        .color(Palette::INK),
                );

                ui.add_space(Space::SM);

                ui.label(
                    egui::RichText::new(crate::i18n::tr(lang, "browse.empty_genre_body"))
                    .font(font_regular(13.5))
                    .color(Palette::INK_SECONDARY),
                );

                ui.add_space(Space::LG);

                if cinema_button(
                    ui,
                    "browse_reset_filters_btn",
                    Some(Icon::Refresh),
                    crate::i18n::tr(lang, "browse.reset_filters"),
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
fn render_loading_footer(
    ui: &mut egui::Ui,
    content_w: f32,
    reduced: bool,
    accent: Color32,
    lang: &str,
) {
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
            egui::RichText::new(crate::i18n::tr(lang, "browse.loading_more"))
                .font(font_regular(13.5))
                .color(Palette::INK_SECONDARY),
        );
    });
}

/// Compact inline retry footer when a subsequent pagination fetch fails while items are already visible.
fn render_inline_retry_footer(
    ui: &mut egui::Ui,
    content_w: f32,
    error_msg: &str,
    lang: &str,
) -> bool {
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
            crate::i18n::tr(lang, "browse.try_again"),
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
/// Uses exact non-wrapping galley bounds so wrapped tabs never stretch to full row width.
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
    let font = if active {
        font_bold(font_size)
    } else {
        font_regular(font_size)
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, col);
    let (rect, resp) = ui.allocate_exact_size(galley.size(), Sense::click());
    ui.painter().galley(rect.min, galley, col);
    let _ = animate_exp_bool(&ctx, tab_id, resp.hovered(), 18.0, 14.0, dt);
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movie_and_tv_genres_share_identical_canonical_tabs_and_order() {
        let expected_labels = [
            "All",
            "Action",
            "Adventure",
            "Sci-Fi",
            "Fantasy",
            "Thriller",
            "Crime",
            "Drama",
            "Comedy",
            "Horror",
            "Mystery",
            "Romance",
            "Documentary",
            "Animation",
        ];
        assert_eq!(MOVIE_GENRES.len(), 14);
        assert_eq!(TV_GENRES.len(), MOVIE_GENRES.len());
        assert_eq!(MOVIE_GENRES, TV_GENRES);

        let movie_labels: Vec<&str> = MOVIE_GENRES.iter().map(|g| g.label).collect();
        let tv_labels: Vec<&str> = TV_GENRES.iter().map(|g| g.label).collect();
        assert_eq!(movie_labels, expected_labels);
        assert_eq!(tv_labels, expected_labels);
    }

    #[test]
    fn switching_media_type_preserves_selected_genre() {
        let mut state = GenreBrowseState::new();
        for genre_id in [
            Some(14),    // Fantasy
            Some(53),    // Thriller
            Some(27),    // Horror
            Some(10749), // Romance
            Some(99),    // Documentary
            Some(28),    // Action
        ] {
            state.reset_for(BrowseMediaType::Movie, genre_id);
            assert_eq!(state.media_type, BrowseMediaType::Movie);
            assert_eq!(state.selected_genre, genre_id);

            state.reset_for_media_type(BrowseMediaType::Tv);
            assert_eq!(state.media_type, BrowseMediaType::Tv);
            assert_eq!(state.selected_genre, genre_id);

            state.reset_for_media_type(BrowseMediaType::Movie);
            assert_eq!(state.media_type, BrowseMediaType::Movie);
            assert_eq!(state.selected_genre, genre_id);
        }
    }

    #[test]
    fn tv_genres_split_action_adventure_scifi_fantasy() {
        assert!(!TV_GENRES.iter().any(|g| g.id == Some(10759)));
        assert!(!TV_GENRES.iter().any(|g| g.id == Some(10765)));
        let labels: Vec<&str> = TV_GENRES.iter().map(|g| g.label).collect();
        for expected in [
            "Action",
            "Adventure",
            "Sci-Fi",
            "Fantasy",
            "Thriller",
            "Horror",
            "Romance",
        ] {
            assert!(labels.contains(&expected), "missing split TV genre: {expected}");
        }
    }

    #[test]
    fn regional_tabs_adapt_labels_to_movie_and_tv_and_exclude_standalone_kr_jp() {
        let kr_tv = regional_tabs_for_country(Some("KR"), BrowseMediaType::Tv);
        assert_eq!(kr_tv.len(), 3);
        assert_eq!(kr_tv[0], (BrowseRegionTab::Korean, "Korean Series".to_owned()));
        assert_eq!(kr_tv[1], (BrowseRegionTab::Japanese, "Japanese Series".to_owned()));
        assert_eq!(kr_tv[2], (BrowseRegionTab::Asian, "Asian Series".to_owned()));

        let jp_movie = regional_tabs_for_country(Some("JP"), BrowseMediaType::Movie);
        assert_eq!(jp_movie.len(), 3);
        assert_eq!(jp_movie[0], (BrowseRegionTab::Korean, "Korean Movies".to_owned()));
        assert_eq!(jp_movie[1], (BrowseRegionTab::Japanese, "Japanese Movies".to_owned()));
        assert_eq!(jp_movie[2], (BrowseRegionTab::Asian, "Asian Movies".to_owned()));

        let id_tv = regional_tabs_for_country(Some("id"), BrowseMediaType::Tv);
        assert_eq!(id_tv.len(), 4);
        assert_eq!(id_tv[3], (BrowseRegionTab::Local("ID".to_owned()), "Indonesian Series".to_owned()));

        let id_movie = regional_tabs_for_country(Some("id"), BrowseMediaType::Movie);
        assert_eq!(id_movie.len(), 4);
        assert_eq!(
            id_movie[3],
            (BrowseRegionTab::Local("ID".to_owned()), "Indonesian Movies".to_owned())
        );
    }

    #[test]
    fn reset_for_region_preserves_media_type() {
        let mut state = GenreBrowseState::new();
        assert_eq!(state.media_type, BrowseMediaType::Movie);

        state.reset_for_region(BrowseRegionTab::Korean);
        assert_eq!(state.media_type, BrowseMediaType::Movie);
        assert_eq!(state.selected_region, Some(BrowseRegionTab::Korean));
        assert_eq!(state.selected_genre, None);

        state.reset_for_media_type(BrowseMediaType::Tv);
        assert_eq!(state.media_type, BrowseMediaType::Tv);
        assert_eq!(state.selected_region, Some(BrowseRegionTab::Korean));

        state.reset_for_region(BrowseRegionTab::Japanese);
        assert_eq!(state.media_type, BrowseMediaType::Tv);
        assert_eq!(state.selected_region, Some(BrowseRegionTab::Japanese));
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
