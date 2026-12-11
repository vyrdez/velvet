//! M4 Genre Browse Grid (`Screen::Browse`) — Responsive 2:3 poster grid with
//! Movies / TV Shows toggle, genre filter pills, infinite scroll, and polished
//! loading, error/offline, and empty states.
//!
//! Strictly decoupled from `VelvetApp`: `render_genre_browse` operates on
//! `(&mut GenreBrowseState, &mut ImageCache, &HashSet<(String, u64)>, &mut egui::Ui, f32)`
//! and returns a `BrowseAction`.

use std::collections::HashSet;

use eframe::egui::epaint::PathShape;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use velvet_core::models::MediaItem;

use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::{ImageCache, cover_uv};
use crate::motion::{animate_exp_bool, is_reduced_motion};
use crate::theme::{
    LayoutScale, Palette, Radius, Space, cinema_button, font_bold, font_regular, lerp_color,
    padded_section, paint_elevation_shadow, paint_rounded_image, paint_skeleton_rect,
    paint_vertical_gradient_rounded, pill_button, truncate_chars, with_alpha,
};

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
    BrowseGenreOption { id: Some(10759), label: "Action & Adventure" },
    BrowseGenreOption { id: Some(10765), label: "Sci-Fi & Fantasy" },
    BrowseGenreOption { id: Some(80), label: "Crime" },
    BrowseGenreOption { id: Some(18), label: "Drama" },
    BrowseGenreOption { id: Some(35), label: "Comedy" },
    BrowseGenreOption { id: Some(9648), label: "Mystery" },
    BrowseGenreOption { id: Some(99), label: "Documentary" },
    BrowseGenreOption { id: Some(16), label: "Animation" },
];

#[derive(Debug, Clone)]
pub struct GenreBrowseState {
    pub media_type: BrowseMediaType,
    pub selected_genre: Option<u64>,
    pub sort_field: BrowseSortField,
    pub sort_dir: BrowseSortDir,
    pub items: Vec<MediaItem>,
    pub page: u32,
    pub has_more: bool,
    pub loading: bool,
    pub error: Option<String>,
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
            items: Vec::new(),
            page: 1,
            has_more: true,
            loading: false,
            error: None,
        }
    }

    pub fn reset_for(&mut self, media_type: BrowseMediaType, genre_id: Option<u64>) {
        self.media_type = media_type;
        self.selected_genre = genre_id;
        self.items.clear();
        self.page = 1;
        self.has_more = true;
        self.loading = true;
        self.error = None;
    }

    pub fn reset_for_sort(&mut self, sort_field: BrowseSortField, sort_dir: BrowseSortDir) {
        self.sort_field = sort_field;
        self.sort_dir = sort_dir;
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

    let mut action = BrowseAction::None;

    // Paint OLED canvas background across the screen area.
    let screen_rect = ui.max_rect();
    ui.painter().rect_filled(screen_rect, CornerRadius::ZERO, Palette::CANVAS);

    ui.add_space(Space::LG);

    // ── Top Bar: Back button, Title, Movies / TV Shows segmented toggle ──
    padded_section(ui, layout.gutter_x, |ui, content_w| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = Space::MD;

            if cinema_button(
                ui,
                "browse_back_btn",
                Some(Icon::ArrowLeft),
                "Back",
                false,
                Vec2::new(88.0, 36.0),
            )
            .clicked()
            {
                action = BrowseAction::Back;
            }

            let title_sz = (layout.section_title_size + 5.0).clamp(22.0, 30.0);
            ui.label(
                egui::RichText::new("Browse by Genre")
                    .font(font_bold(title_sz))
                    .color(Palette::INK),
            );

            // Right-aligned Movies / TV Shows segmented toggle pills
            let remaining_w = (content_w - 340.0).max(0.0);
            if remaining_w > 0.0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = Space::SM;

                    let tv_active = state.media_type == BrowseMediaType::Tv;
                    if pill_button(ui, "browse_type_tv", None, "TV Shows", tv_active, true)
                        .clicked()
                        && !tv_active
                    {
                        state.reset_for(BrowseMediaType::Tv, None);
                        action = BrowseAction::FetchPage {
                            media_type: BrowseMediaType::Tv,
                            genre_id: None,
                            page: 1,
                            sort_by: state.tmdb_sort_by(),
                        };
                    }

                    let movie_active = state.media_type == BrowseMediaType::Movie;
                    if pill_button(ui, "browse_type_movies", None, "Movies", movie_active, true)
                        .clicked()
                        && !movie_active
                    {
                        state.reset_for(BrowseMediaType::Movie, None);
                        action = BrowseAction::FetchPage {
                            media_type: BrowseMediaType::Movie,
                            genre_id: None,
                            page: 1,
                            sort_by: state.tmdb_sort_by(),
                        };
                    }
                });
            }
        });

        ui.add_space(Space::MD);

        // ── Wrapped Genre Filter Pills ──
        let genres = match state.media_type {
            BrowseMediaType::Movie => MOVIE_GENRES,
            BrowseMediaType::Tv => TV_GENRES,
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(Space::SM, Space::SM);
            for opt in genres {
                let active = state.selected_genre == opt.id;
                let id_salt = format!(
                    "browse_genre_{}_{}",
                    state.media_type.as_tmdb_str(),
                    opt.id.unwrap_or(0)
                );
                if pill_button(ui, &id_salt, None, opt.label, active, true).clicked() && !active {
                    state.reset_for(state.media_type, opt.id);
                    action = BrowseAction::FetchPage {
                        media_type: state.media_type,
                        genre_id: opt.id,
                        page: 1,
                        sort_by: state.tmdb_sort_by(),
                    };
                }
            }
        });

        ui.add_space(Space::SM);

        // ── Sort Bar: Field Pills + Direction Toggle ──
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(Space::SM, Space::SM);
            ui.label(
                egui::RichText::new("Sort:")
                    .font(font_regular(12.5))
                    .color(Palette::INK_MUTED),
            );

            for &field in BrowseSortField::ALL {
                let active = state.sort_field == field;
                let id_salt = format!("browse_sort_{}", field.label());
                if pill_button(ui, &id_salt, None, field.label(), active, true).clicked() {
                    let next_dir = if active {
                        state.sort_dir.toggle()
                    } else {
                        field.default_dir()
                    };
                    state.reset_for_sort(field, next_dir);
                    action = BrowseAction::FetchPage {
                        media_type: state.media_type,
                        genre_id: state.selected_genre,
                        page: 1,
                        sort_by: state.tmdb_sort_by(),
                    };
                }
            }

            ui.add_space(Space::XS);

            if pill_button(ui, "browse_sort_dir", None, state.sort_dir.label(), false, false)
                .clicked()
            {
                let next_dir = state.sort_dir.toggle();
                state.reset_for_sort(state.sort_field, next_dir);
                action = BrowseAction::FetchPage {
                    media_type: state.media_type,
                    genre_id: state.selected_genre,
                    page: 1,
                    sort_by: state.tmdb_sort_by(),
                };
            }
        });
    });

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
            ui.add_space(Space::MD);

            padded_section(ui, layout.gutter_x, |ui, content_w| {
                let gap = layout.rail_gap;
                let cols = compute_grid_columns(content_w, layout);
                let card_w =
                    ((content_w - gap * (cols.saturating_sub(1)) as f32) / cols as f32)
                        .floor()
                        .max(120.0);
                let card_size = Vec2::new(card_w, (card_w * 1.5).round());

                let visible_items: Vec<&MediaItem> = state
                    .items
                    .iter()
                    .filter(|item| !hidden_keys.contains(&(item.media_type.clone(), item.id)))
                    .collect();

                if state.loading && state.items.is_empty() {
                    // Initial loading: 12 animated 2:3 poster skeletons
                    render_skeleton_grid(ui, cols, gap, card_size);
                } else if let Some(err_msg) = state.error.clone().filter(|_| state.items.is_empty())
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
                                    ui, images, item, card_size, dt, reduced,
                                ) {
                                    action = BrowseAction::OpenMedia((*item).clone(), rect);
                                }
                            }
                        });
                        ui.add_space(gap);
                    }

                    // Loading next page footer
                    if state.loading {
                        render_loading_footer(ui, content_w, reduced);
                    } else if let Some(err_msg) = state.error.as_deref()
                        && render_inline_retry_footer(ui, content_w, err_msg)
                    {
                        action = BrowseAction::Retry;
                    }
                }
            });

            ui.add_space(Space::XXL);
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

    let mut painted_poster = false;
    if let Some(url) = item.poster_url.as_deref() {
        if let Some((tex, tex_size, img_alpha)) = images.get_or_load(&ctx, url) {
            let uv = cover_uv(tex_size, visual_rect.size());
            let tint = with_alpha(Color32::WHITE, img_alpha);
            painter.rect_filled(visual_rect, cr, Palette::SURFACE);
            paint_rounded_image(ui, visual_rect, tex, uv, cr, tint);
            painted_poster = true;
        } else {
            paint_skeleton_rect(ui, visual_rect, Radius::CARD);
        }
    } else {
        painter.rect_filled(visual_rect, cr, Palette::SURFACE);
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
    paint_vertical_gradient_rounded(
        painter,
        scrim_rect,
        Color32::TRANSPARENT,
        Color32::from_rgba_unmultiplied(8, 8, 11, (232.0 * scrim_strength) as u8),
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
    if item.rating > 0.0 {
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
            .fill(Palette::GLASS_BG)
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .stroke(Stroke::new(1.0_f32, Palette::BORDER_HOVER))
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

        let frame = egui::Frame::NONE
            .fill(Palette::GLASS_BG)
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .inner_margin(egui::Margin::symmetric(32, 28));

        frame.show(ui, |ui| {
            ui.set_width((card_w - 64.0).max(200.0));
            ui.vertical_centered(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                ui.painter().circle_filled(icon_rect.center(), 22.0, Palette::ELEVATED);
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
fn render_loading_footer(ui: &mut egui::Ui, content_w: f32, reduced: bool) {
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
        paint_spinner(ui.painter(), spin_rect.center(), 8.0, 2.0, Palette::ACCENT, time);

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
