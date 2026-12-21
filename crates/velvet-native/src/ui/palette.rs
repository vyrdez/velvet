use std::collections::HashSet;
use std::time::Instant;

use eframe::egui::{
    self, Align, Color32, CornerRadius, Key, Modifiers, Order, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};
use velvet_core::models::MediaItem;

use crate::icons::{Icon, paint_icon};
use crate::theme::{
    HARBOR_HAIRLINE, HARBOR_SURFACE, Palette, Radius, Space, font_bold, font_regular,
    truncate_chars, with_alpha,
};

const MODAL_WIDTH: f32 = 580.0;
const MODAL_MAX_HEIGHT: f32 = 480.0;
const SEARCH_BAR_HEIGHT: f32 = 52.0;
const FOOTER_HEIGHT: f32 = 34.0;
const ROW_HEIGHT: f32 = 42.0;
const SECTION_HEADER_HEIGHT: f32 = 28.0;
const MAX_RECENTS: usize = 5;
const MAX_TITLE_RESULTS: usize = 10;

/// Action emitted by the global `Ctrl+K` command palette.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum PaletteAction {
    None,
    Close,
    OpenMedia(MediaItem),
    NavigateHome,
    NavigateMovies,
    NavigateTv,
    NavigateMyList,
    OpenGenreBrowse,
    SwitchProfile,
    OpenSettings,
    ToggleReduceMotion,
    TogglePerfHud,
}

/// Persistent UI state for the global command palette.
///
/// Motion rule (`MOTION_SPEC.md`): 0 ms animation on open, close, and keyboard selection.
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub selected_idx: usize,
    pub just_opened: bool,
    pub remote_results: Vec<MediaItem>,
    pub remote_loading: bool,
    pub last_query_sent: String,
    pub last_typed_at: Option<Instant>,
}

impl Default for CommandPaletteState {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandPaletteState {
    pub fn new() -> Self {
        Self {
            open: false,
            query: String::new(),
            selected_idx: 0,
            just_opened: false,
            remote_results: Vec::new(),
            remote_loading: false,
            last_query_sent: String::new(),
            last_typed_at: None,
        }
    }

    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected_idx = 0;
        self.just_opened = true;
        self.remote_results.clear();
        self.remote_loading = false;
        self.last_query_sent.clear();
        self.last_typed_at = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.just_opened = false;
        self.remote_loading = false;
        self.last_typed_at = None;
    }
}

#[derive(Clone)]
enum PaletteEntry {
    Command {
        icon: Icon,
        title: String,
        category: &'static str,
        keywords: &'static str,
        action: PaletteAction,
    },
    Media {
        item: MediaItem,
    },
}

impl PaletteEntry {
    fn into_action(self) -> PaletteAction {
        match self {
            Self::Command { action, .. } => action,
            Self::Media { item } => PaletteAction::OpenMedia(item),
        }
    }
}

enum DisplayRow {
    Header(&'static str),
    Entry(usize),
}

fn quick_action_commands(active_profile_name: &str, lang: &str) -> Vec<PaletteEntry> {
    let switch_base = crate::i18n::tr(lang, "palette.switch_profile");
    let switch_label = if active_profile_name.trim().is_empty() {
        switch_base.to_owned()
    } else {
        format!("{switch_base} ({})", active_profile_name.trim())
    };

    vec![
        PaletteEntry::Command {
            icon: Icon::User,
            title: switch_label,
            category: crate::i18n::tr(lang, "palette.cat.profile"),
            keywords: "profile account user switch avatar",
            action: PaletteAction::SwitchProfile,
        },
        PaletteEntry::Command {
            icon: Icon::Sliders,
            title: crate::i18n::tr(lang, "palette.browse_genre").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.discover"),
            keywords: "genre genres category browse filter discover",
            action: PaletteAction::OpenGenreBrowse,
        },
        PaletteEntry::Command {
            icon: Icon::Play,
            title: crate::i18n::tr(lang, "nav.movies").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.navigate"),
            keywords: "movies film cinema navigate tab",
            action: PaletteAction::NavigateMovies,
        },
        PaletteEntry::Command {
            icon: Icon::Captions,
            title: crate::i18n::tr(lang, "nav.tv_shows").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.navigate"),
            keywords: "tv shows series episodes television navigate tab",
            action: PaletteAction::NavigateTv,
        },
        PaletteEntry::Command {
            icon: Icon::Plus,
            title: crate::i18n::tr(lang, "nav.my_list").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.navigate"),
            keywords: "my list watchlist saved favorites bookmarks",
            action: PaletteAction::NavigateMyList,
        },
        PaletteEntry::Command {
            icon: Icon::Settings,
            title: crate::i18n::tr(lang, "nav.settings").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.system"),
            keywords: "settings preferences config audio video cache subtitles",
            action: PaletteAction::OpenSettings,
        },
        PaletteEntry::Command {
            icon: Icon::Sliders,
            title: crate::i18n::tr(lang, "palette.toggle_reduce_motion").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.accessibility"),
            keywords: "reduce motion accessibility animation instant disable",
            action: PaletteAction::ToggleReduceMotion,
        },
        PaletteEntry::Command {
            icon: Icon::Info,
            title: crate::i18n::tr(lang, "palette.toggle_perf_hud").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.developer"),
            keywords: "perf hud performance fps stats metrics overlay debug",
            action: PaletteAction::TogglePerfHud,
        },
    ]
}

fn all_searchable_commands(active_profile_name: &str, lang: &str) -> Vec<PaletteEntry> {
    let mut cmds = quick_action_commands(active_profile_name, lang);
    cmds.insert(
        2,
        PaletteEntry::Command {
            icon: Icon::Play,
            title: crate::i18n::tr(lang, "nav.home").to_owned(),
            category: crate::i18n::tr(lang, "palette.cat.navigate"),
            keywords: "home start feed main dashboard",
            action: PaletteAction::NavigateHome,
        },
    );
    cmds
}

fn build_palette_model(
    query: &str,
    local_matches: &[MediaItem],
    remote_results: &[MediaItem],
    recents: &[MediaItem],
    active_profile_name: &str,
    lang: &str,
) -> (Vec<PaletteEntry>, Vec<DisplayRow>) {
    let mut entries = Vec::new();
    let mut rows = Vec::new();
    let trimmed = query.trim();

    if trimmed.is_empty() {
        let quick = quick_action_commands(active_profile_name, lang);
        if !quick.is_empty() {
            rows.push(DisplayRow::Header(crate::i18n::tr(lang, "palette.quick_actions")));
            for cmd in quick {
                let idx = entries.len();
                entries.push(cmd);
                rows.push(DisplayRow::Entry(idx));
            }
        }

        if !recents.is_empty() {
            rows.push(DisplayRow::Header(crate::i18n::tr(lang, "palette.recent")));
            for item in recents.iter().take(MAX_RECENTS) {
                let idx = entries.len();
                entries.push(PaletteEntry::Media { item: item.clone() });
                rows.push(DisplayRow::Entry(idx));
            }
        }
    } else {
        let needle = trimmed.to_ascii_lowercase();

        let matching_cmds: Vec<PaletteEntry> = all_searchable_commands(active_profile_name, lang)
            .into_iter()
            .filter(|entry| match entry {
                PaletteEntry::Command {
                    title,
                    category,
                    keywords,
                    ..
                } => {
                    title.to_ascii_lowercase().contains(&needle)
                        || category.to_ascii_lowercase().contains(&needle)
                        || keywords.to_ascii_lowercase().contains(&needle)
                }
                PaletteEntry::Media { .. } => false,
            })
            .collect();

        if !matching_cmds.is_empty() {
            rows.push(DisplayRow::Header(crate::i18n::tr(lang, "palette.commands")));
            for cmd in matching_cmds {
                let idx = entries.len();
                entries.push(cmd);
                rows.push(DisplayRow::Entry(idx));
            }
        }

        let mut seen: HashSet<(String, u64)> = HashSet::new();
        let mut merged_titles: Vec<MediaItem> = Vec::with_capacity(MAX_TITLE_RESULTS);
        for item in local_matches.iter().chain(remote_results.iter()) {
            if merged_titles.len() >= MAX_TITLE_RESULTS {
                break;
            }
            let key = (item.media_type.clone(), item.id);
            if seen.insert(key) {
                merged_titles.push(item.clone());
            }
        }

        if !merged_titles.is_empty() {
            rows.push(DisplayRow::Header("Titles"));
            for item in merged_titles {
                let idx = entries.len();
                entries.push(PaletteEntry::Media { item });
                rows.push(DisplayRow::Entry(idx));
            }
        }
    }

    (entries, rows)
}

fn item_year_str(item: &MediaItem) -> Option<&str> {
    if let Some(y) = item.year.as_deref() {
        let trimmed = y.trim();
        if !trimmed.is_empty() {
            return Some(trimmed);
        }
    }
    item.release_date
        .as_deref()
        .and_then(|d| d.get(..4))
        .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
}

/// Renders the global `Ctrl+K` command palette with zero animation (`0 ms`).
pub fn render_command_palette(
    ctx: &egui::Context,
    state: &mut CommandPaletteState,
    local_matches: &[MediaItem],
    recents: &[MediaItem],
    active_profile_name: &str,
    lang: &str,
) -> PaletteAction {
    if !state.open {
        return PaletteAction::None;
    }
    let live_accent = ctx
        .data(|d| d.get_temp::<Color32>(egui::Id::new("velvet_live_accent")))
        .unwrap_or(Palette::ACCENT);

    let (entries, display_rows) = build_palette_model(
        &state.query,
        local_matches,
        &state.remote_results,
        recents,
        active_profile_name,
        lang,
    );

    let total_entries = entries.len();
    if total_entries == 0 || state.selected_idx >= total_entries {
        state.selected_idx = 0;
    }

    // Consume keyboard navigation synchronously (0 ms instant selection).
    let mut kb_escape = false;
    let mut kb_down = false;
    let mut kb_up = false;
    let mut kb_enter = false;
    let mut pointer_moved = false;

    ctx.input_mut(|i| {
        pointer_moved = i.pointer.delta() != Vec2::ZERO;
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            kb_escape = true;
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            kb_down = true;
        }
        if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            kb_up = true;
        }
        if i.consume_key(Modifiers::NONE, Key::Enter) {
            kb_enter = true;
        }
    });

    if kb_escape {
        state.close();
        return PaletteAction::Close;
    }

    let mut kb_navigated = false;
    if total_entries > 0 {
        if kb_down {
            state.selected_idx = (state.selected_idx + 1) % total_entries;
            kb_navigated = true;
        } else if kb_up {
            state.selected_idx = if state.selected_idx == 0 {
                total_entries - 1
            } else {
                state.selected_idx - 1
            };
            kb_navigated = true;
        }
    }

    if kb_enter && total_entries > 0 {
        let action = entries[state.selected_idx].clone().into_action();
        state.close();
        return action;
    }

    let screen = ctx.screen_rect();
    let mut result_action = PaletteAction::None;

    // 1. Full-screen dimmed backdrop — clicking outside closes the palette immediately.
    egui::Area::new(egui::Id::new("velvet_cmd_palette_backdrop"))
        .fixed_pos(screen.min)
        .order(Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(4, 4, 8, 175));
            if resp.clicked() {
                result_action = PaletteAction::Close;
            }
        });

    // 2. Centered dark-glass modal (580px wide, max 480px tall).
    let modal_w = MODAL_WIDTH.min((screen.width() - Space::XL).max(280.0));
    let modal_max_h = MODAL_MAX_HEIGHT.min((screen.height() - Space::XXL).max(220.0));
    let modal_x = (screen.center().x - modal_w * 0.5).round();
    let modal_y = (screen.top() + (screen.height() - modal_max_h) * 0.32)
        .max(screen.top() + Space::LG)
        .round();

    egui::Area::new(egui::Id::new("velvet_cmd_palette"))
        .fixed_pos(Pos2::new(modal_x, modal_y))
        .order(Order::Foreground)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_width(modal_w);

            egui::Frame::NONE
                .fill(HARBOR_SURFACE)
                .corner_radius(CornerRadius::same(Radius::MODAL))
                .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
                .show(ui, |ui| {
                    ui.set_width(modal_w);
                    ui.set_max_height(modal_max_h);
                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                    // --- Top search bar ---
                    let (bar_rect, _) = ui.allocate_exact_size(
                        Vec2::new(modal_w, SEARCH_BAR_HEIGHT),
                        Sense::hover(),
                    );
                    let painter = ui.painter();

                    // Search icon
                    let icon_rect = Rect::from_center_size(
                        Pos2::new(bar_rect.left() + Space::MD + 9.0, bar_rect.center().y),
                        Vec2::splat(17.0),
                    );
                    paint_icon(painter, icon_rect, Icon::Search, Palette::INK_SECONDARY);

                    // ESC keycap hint on the right
                    let esc_w = 34.0;
                    let esc_h = 22.0;
                    let esc_rect = Rect::from_center_size(
                        Pos2::new(
                            bar_rect.right() - Space::MD - esc_w * 0.5,
                            bar_rect.center().y,
                        ),
                        Vec2::new(esc_w, esc_h),
                    );
                    painter.rect_filled(
                        esc_rect,
                        CornerRadius::same(Radius::BADGE),
                        Palette::ELEVATED,
                    );
                    painter.rect_stroke(
                        esc_rect,
                        CornerRadius::same(Radius::BADGE),
                        Stroke::new(1.0_f32, HARBOR_HAIRLINE),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        esc_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "ESC",
                        font_bold(10.0),
                        Palette::INK_SECONDARY,
                    );

                    // Optional static "Searching..." label when remote query is in flight
                    let mut input_right = esc_rect.left() - Space::SM;
                    if state.remote_loading && !state.query.trim().is_empty() {
                        let loading_galley = painter.layout_no_wrap(
                            crate::i18n::tr(lang, "palette.searching").to_owned(),
                            font_regular(11.5),
                            Palette::INK_MUTED,
                        );
                        let lx = input_right - loading_galley.size().x - Space::XS;
                        painter.galley(
                            Pos2::new(lx, bar_rect.center().y - loading_galley.size().y * 0.5),
                            loading_galley,
                            Palette::INK_MUTED,
                        );
                        input_right = lx - Space::SM;
                    }

                    // Single-line query input
                    let input_left = icon_rect.right() + 10.0;
                    let input_w = (input_right - input_left).max(80.0);
                    let input_rect = Rect::from_min_size(
                        Pos2::new(input_left, bar_rect.center().y - 12.0),
                        Vec2::new(input_w, 24.0),
                    );
                    let mut child_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(input_rect)
                            .layout(egui::Layout::left_to_right(Align::Center)),
                    );
                    let edit_resp = child_ui.add(
                        egui::TextEdit::singleline(&mut state.query)
                            .frame(false)
                            .hint_text(crate::i18n::tr(lang, "palette.search_hint"))
                            .font(font_regular(15.0))
                            .text_color(Palette::INK)
                            .desired_width(input_w),
                    );

                    if state.just_opened {
                        edit_resp.request_focus();
                        state.just_opened = false;
                    }
                    if edit_resp.changed() {
                        state.selected_idx = 0;
                        state.last_typed_at = Some(Instant::now());
                    }

                    // Bottom divider under search bar
                    ui.painter().line_segment(
                        [
                            Pos2::new(bar_rect.left(), bar_rect.bottom()),
                            Pos2::new(bar_rect.right(), bar_rect.bottom()),
                        ],
                        Stroke::new(1.0_f32, Palette::BORDER),
                    );

                    // --- Scrollable results list ---
                    let list_max_h = (modal_max_h - SEARCH_BAR_HEIGHT - FOOTER_HEIGHT).max(80.0);
                    egui::ScrollArea::vertical()
                        .id_salt("velvet_cmd_palette_scroll")
                        .max_height(list_max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(modal_w);
                            ui.add_space(Space::SM);

                            if display_rows.is_empty() {
                                let (empty_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(modal_w, 64.0),
                                    Sense::hover(),
                                );
                                let empty_msg = if state.remote_loading {
                                    crate::i18n::tr(lang, "palette.searching")
                                } else {
                                    crate::i18n::tr(lang, "palette.empty")
                                };
                                ui.painter().text(
                                    empty_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    empty_msg,
                                    font_regular(13.5),
                                    Palette::INK_MUTED,
                                );
                            } else {
                                for row in &display_rows {
                                    match row {
                                        DisplayRow::Header(title) => {
                                            let (hdr_rect, _) = ui.allocate_exact_size(
                                                Vec2::new(modal_w, SECTION_HEADER_HEIGHT),
                                                Sense::hover(),
                                            );
                                            ui.painter().text(
                                                Pos2::new(
                                                    hdr_rect.left() + Space::MD,
                                                    hdr_rect.center().y,
                                                ),
                                                egui::Align2::LEFT_CENTER,
                                                *title,
                                                font_bold(11.0),
                                                Palette::INK_MUTED,
                                            );
                                        }
                                        DisplayRow::Entry(idx) => {
                                            let idx = *idx;
                                            let is_selected = idx == state.selected_idx;
                                            let (outer_rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(modal_w, ROW_HEIGHT),
                                                Sense::click(),
                                            );

                                            if resp.hovered() && pointer_moved {
                                                state.selected_idx = idx;
                                            }
                                            if is_selected && kb_navigated {
                                                ui.scroll_to_rect(outer_rect, None);
                                            }

                                            let row_rect = Rect::from_min_max(
                                                Pos2::new(
                                                    outer_rect.left() + Space::SM,
                                                    outer_rect.top() + 2.0,
                                                ),
                                                Pos2::new(
                                                    outer_rect.right() - Space::SM,
                                                    outer_rect.bottom() - 2.0,
                                                ),
                                            );

                                            let p = ui.painter();
                                            let is_active = is_selected || resp.hovered();
                                            if is_active {
                                                p.rect_filled(
                                                    row_rect,
                                                    CornerRadius::same(Radius::CONTROL),
                                                    Palette::ELEVATED_HOVER,
                                                );
                                            }

                                            // 2px left crimson indicator bar on selected row
                                            if is_selected {
                                                let bar = Rect::from_min_max(
                                                    Pos2::new(row_rect.left(), row_rect.top() + 6.0),
                                                    Pos2::new(
                                                        row_rect.left() + 2.0,
                                                        row_rect.bottom() - 6.0,
                                                    ),
                                                );
                                                p.rect_filled(
                                                    bar,
                                                    CornerRadius::same(1),
                                                    live_accent,
                                                );
                                            }

                                            match &entries[idx] {
                                                PaletteEntry::Command {
                                                    icon,
                                                    title,
                                                    category,
                                                    ..
                                                } => {
                                                    let ic_rect = Rect::from_center_size(
                                                        Pos2::new(
                                                            row_rect.left() + 20.0,
                                                            row_rect.center().y,
                                                        ),
                                                        Vec2::splat(15.0),
                                                    );
                                                    let ic_color = if is_selected {
                                                        Palette::INK
                                                    } else {
                                                        Palette::INK_SECONDARY
                                                    };
                                                    paint_icon(p, ic_rect, *icon, ic_color);

                                                    p.text(
                                                        Pos2::new(
                                                            ic_rect.right() + 12.0,
                                                            row_rect.center().y,
                                                        ),
                                                        egui::Align2::LEFT_CENTER,
                                                        title,
                                                        if is_selected {
                                                            font_bold(13.5)
                                                        } else {
                                                            font_regular(13.5)
                                                        },
                                                        Palette::INK,
                                                    );

                                                    p.text(
                                                        Pos2::new(
                                                            row_rect.right() - 12.0,
                                                            row_rect.center().y,
                                                        ),
                                                        egui::Align2::RIGHT_CENTER,
                                                        *category,
                                                        font_regular(11.5),
                                                        Palette::INK_MUTED,
                                                    );
                                                }
                                                PaletteEntry::Media { item } => {
                                                    let ic_rect = Rect::from_center_size(
                                                        Pos2::new(
                                                            row_rect.left() + 20.0,
                                                            row_rect.center().y,
                                                        ),
                                                        Vec2::splat(14.0),
                                                    );
                                                    paint_icon(
                                                        p,
                                                        ic_rect,
                                                        Icon::Play,
                                                        if is_selected {
                                                            live_accent
                                                        } else {
                                                            Palette::INK_SECONDARY
                                                        },
                                                    );

                                                    // Right-aligned metadata: rating + Movie/Series pill
                                                    let mut right_cursor = row_rect.right() - 12.0;

                                                    if item.rating > 0.0 {
                                                        let rating_txt =
                                                            format!("★ {:.1}", item.rating);
                                                        let galley = p.layout_no_wrap(
                                                            rating_txt,
                                                            font_bold(11.5),
                                                            Palette::GOLD,
                                                        );
                                                        let w = galley.size().x;
                                                        p.galley(
                                                            Pos2::new(
                                                                right_cursor - w,
                                                                row_rect.center().y
                                                                    - galley.size().y * 0.5,
                                                            ),
                                                            galley,
                                                            Palette::GOLD,
                                                        );
                                                        right_cursor -= w + Space::SM;
                                                    }

                                                    let is_tv = item.media_type == "tv";
                                                    let pill_label = crate::i18n::tr(
                                                        lang,
                                                        if is_tv {
                                                            "palette.badge_series"
                                                        } else {
                                                            "palette.badge_movie"
                                                        },
                                                    );
                                                    let pill_galley = p.layout_no_wrap(
                                                        pill_label.to_owned(),
                                                        font_bold(10.5),
                                                        Palette::INK_SECONDARY,
                                                    );
                                                    let pill_w = pill_galley.size().x + 12.0;
                                                    let pill_h = 20.0;
                                                    let pill_rect = Rect::from_center_size(
                                                        Pos2::new(
                                                            right_cursor - pill_w * 0.5,
                                                            row_rect.center().y,
                                                        ),
                                                        Vec2::new(pill_w, pill_h),
                                                    );
                                                    p.rect_filled(
                                                        pill_rect,
                                                        CornerRadius::same(Radius::BADGE),
                                                        with_alpha(Palette::ELEVATED, 0.95),
                                                    );
                                                    p.rect_stroke(
                                                        pill_rect,
                                                        CornerRadius::same(Radius::BADGE),
                                                        Stroke::new(1.0_f32, Palette::BORDER),
                                                        StrokeKind::Inside,
                                                    );
                                                    p.galley(
                                                        Pos2::new(
                                                            pill_rect.center().x
                                                                - pill_galley.size().x * 0.5,
                                                            pill_rect.center().y
                                                                - pill_galley.size().y * 0.5,
                                                        ),
                                                        pill_galley,
                                                        Palette::INK_SECONDARY,
                                                    );
                                                    right_cursor = pill_rect.left() - Space::SM;

                                                    // Title + optional year
                                                    let title_left = ic_rect.right() + 12.0;
                                                    let max_title_chars =
                                                        ((right_cursor - title_left) / 7.8)
                                                            .floor()
                                                            .clamp(12.0, 56.0)
                                                            as usize;
                                                    let title_display =
                                                        truncate_chars(&item.title, max_title_chars);
                                                    let title_galley = p.layout_no_wrap(
                                                        title_display,
                                                        if is_selected {
                                                            font_bold(13.5)
                                                        } else {
                                                            font_regular(13.5)
                                                        },
                                                        Palette::INK,
                                                    );
                                                    let title_w = title_galley.size().x;
                                                    p.galley(
                                                        Pos2::new(
                                                            title_left,
                                                            row_rect.center().y
                                                                - title_galley.size().y * 0.5,
                                                        ),
                                                        title_galley,
                                                        Palette::INK,
                                                    );

                                                    if let Some(year) = item_year_str(item) {
                                                        let year_x = title_left + title_w + 8.0;
                                                        if year_x + 32.0 < right_cursor {
                                                            p.text(
                                                                Pos2::new(
                                                                    year_x,
                                                                    row_rect.center().y,
                                                                ),
                                                                egui::Align2::LEFT_CENTER,
                                                                year,
                                                                font_regular(12.0),
                                                                Palette::INK_MUTED,
                                                            );
                                                        }
                                                    }
                                                }
                                            }

                                            if resp.clicked() {
                                                result_action = entries[idx].clone().into_action();
                                            }
                                        }
                                    }
                                }
                            }

                            ui.add_space(Space::SM);
                        });

                    // --- Subtle footer hint ---
                    let (footer_rect, _) = ui.allocate_exact_size(
                        Vec2::new(modal_w, FOOTER_HEIGHT),
                        Sense::hover(),
                    );
                    let fp = ui.painter();
                    fp.line_segment(
                        [
                            Pos2::new(footer_rect.left(), footer_rect.top()),
                            Pos2::new(footer_rect.right(), footer_rect.top()),
                        ],
                        Stroke::new(1.0_f32, Palette::BORDER),
                    );
                    fp.text(
                        Pos2::new(footer_rect.left() + Space::MD, footer_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        crate::i18n::tr(lang, "palette.footer_hint"),
                        font_regular(11.5),
                        Palette::INK_MUTED,
                    );
                });

        });

    if !matches!(result_action, PaletteAction::None) {
        state.close();
    }

    result_action
}
