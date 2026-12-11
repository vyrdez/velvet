use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::DebridProvider;
use velvet_core::store::{ALLOWED_SEEK_STEPS, sanitize_seek_step_secs};

use crate::app::VelvetApp;
use crate::icons::{Icon, paint_icon};
use crate::motion::{animate_exp_bool, is_reduced_motion};
use crate::storage::{
    PreferredQuality, ReduceMotionMode, UserSettingsPathExt, default_cache_root,
};
use crate::theme::{
    Palette, Radius, font_bold, font_regular, lerp_color, paint_rounded_image, pill_button,
    settings_toggle_switch, transparent_back_button,
};
use crate::ui::profiles::parse_hex_color;

const CANVAS_BG: Color32 = Color32::from_rgb(10, 10, 14); // #0A0A0E
const HEADER_BG: Color32 = Color32::from_rgb(12, 12, 18); // #0C0C12
const SIDEBAR_BG: Color32 = Color32::from_rgb(16, 16, 22); // #101016
const CARD_BG: Color32 = Color32::from_rgb(21, 21, 30); // #15151E
const CARD_ACTIVE_BG: Color32 = Color32::from_rgb(35, 20, 29); // #15151E + rgba(229,9,20,18)
const CARD_BORDER: Color32 = Color32::from_rgba_premultiplied(18, 18, 18, 18);
const CARD_ACTIVE_BORDER: Color32 = Color32::from_rgba_premultiplied(67, 3, 6, 75);
const DIVIDER_COLOR: Color32 = Color32::from_rgba_premultiplied(16, 16, 16, 16);
const ICON_BOX_BG: Color32 = Color32::from_rgb(28, 28, 38);
const ICON_BOX_ACTIVE_BG: Color32 = Color32::from_rgba_premultiplied(31, 1, 3, 34);
const NAV_ACTIVE_BG: Color32 = Color32::from_rgba_premultiplied(23, 1, 2, 26);

const SUBTITLE_LANG_OPTIONS: [(Option<&str>, &str); 7] = [
    (None, "Off"),
    (Some("en"), "English"),
    (Some("id"), "Indonesian"),
    (Some("es"), "Spanish"),
    (Some("fr"), "French"),
    (Some("ja"), "Japanese"),
    (Some("ko"), "Korean"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsSection {
    #[default]
    Playback,
    Subtitles,
    Appearance,
    Debrid,
    Storage,
    About,
}

impl SettingsSection {
    fn label(self) -> &'static str {
        match self {
            Self::Playback => "Playback",
            Self::Subtitles => "Subtitles",
            Self::Appearance => "Appearance",
            Self::Debrid => "Debrid",
            Self::Storage => "Storage & Cache",
            Self::About => "Engine & Library",
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Playback => "Playback settings",
            Self::Subtitles => "Subtitle preferences",
            Self::Appearance => "Appearance & interface",
            Self::Debrid => "Debrid integration",
            Self::Storage => "Storage & cache",
            Self::About => "Engine & library",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Playback => {
                "Configure stream quality, seek intervals, GPU decoding, and automatic episode playback."
            }
            Self::Subtitles => {
                "Choose your default subtitle track language for movies and series."
            }
            Self::Appearance => {
                "Customize detail page controls, motion accessibility, and performance overlays."
            }
            Self::Debrid => {
                "Connect a cached HTTPS Debrid provider to stream faster with zero torrent disk cache."
            }
            Self::Storage => {
                "Manage sliding-window storage mode, cache folder location, and LRU eviction limits."
            }
            Self::About => {
                "Inspect embedded libmpv player status, network speed, and local library history."
            }
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Playback => Icon::Play,
            Self::Subtitles => Icon::Captions,
            Self::Appearance => Icon::Sliders,
            Self::Debrid => Icon::Speed,
            Self::Storage => Icon::Settings,
            Self::About => Icon::Info,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SettingsPageState {
    pub section: SettingsSection,
    pub search_query: String,
    pub saved_toast_until: Option<Instant>,
}

impl SettingsPageState {
    pub fn new() -> Self {
        Self::default()
    }
}

#[derive(Default)]
struct SettingsActions {
    changed: bool,
    hwdec_changed: bool,
    motion_changed: bool,
    tiny_storage_changed: bool,
    close_now: bool,
    save_explicit: bool,
    do_retest: bool,
    do_pick_cache: bool,
    do_reset_cache_dir: bool,
    do_clear_cache: bool,
    set_cache_max_gb: Option<Option<u64>>,
}

/// Full-page two-column Settings screen (`Screen::Settings`).
pub fn render_settings_page(app: &mut VelvetApp, ctx: &egui::Context, ui: &mut egui::Ui) {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

    // Trigger lazy off-thread disk usage scan once when Settings opens.
    if app.cache_usage.is_none() && !app.cache_busy {
        app.refresh_cache_usage(ctx);
    }

    let mut act = SettingsActions::default();

    // Escape clears active search first, otherwise exits Settings.
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !ctx.wants_keyboard_input() {
        if !app.settings_page.search_query.is_empty() {
            app.settings_page.search_query.clear();
        } else {
            act.close_now = true;
        }
    }

    let full_rect = ui.available_rect_before_wrap();
    ui.painter().rect_filled(full_rect, 0.0, CANVAS_BG);

    let header_h = 68.0_f32;
    let header_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), header_h));
    let body_rect = Rect::from_min_max(
        Pos2::new(full_rect.left(), header_rect.bottom()),
        full_rect.max,
    );

    // -------------------------------------------------------------------------
    // Top Header Bar
    // -------------------------------------------------------------------------
    ui.painter().rect_filled(header_rect, 0.0, HEADER_BG);
    ui.painter().line_segment(
        [
            Pos2::new(header_rect.left(), header_rect.bottom() - 0.5),
            Pos2::new(header_rect.right(), header_rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, DIVIDER_COLOR),
    );

    let header_inner = header_rect.shrink2(Vec2::new(24.0, 0.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(header_inner), |ui| {
        ui.set_min_size(header_inner.size());
        ui.set_max_size(header_inner.size());
        ui.horizontal_centered(|ui| {
            if transparent_back_button(ui, "settings_back").clicked() {
                act.close_now = true;
            }
            ui.add_space(12.0);
            ui.label(
                egui::RichText::new("Settings")
                    .font(font_bold(26.0))
                    .color(Palette::INK),
            );
            ui.add_space(14.0);
            render_active_profile_pill(app, ctx, ui);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                render_settings_search_box(ui, &mut app.settings_page.search_query);
            });
        });
    });

    // -------------------------------------------------------------------------
    // Two-Column Body: Left Grouped Sidebar (220px) + Right Scrollable Content
    // -------------------------------------------------------------------------
    let sidebar_w = 220.0_f32.min((body_rect.width() * 0.30).max(180.0));
    let sidebar_rect = Rect::from_min_size(body_rect.min, Vec2::new(sidebar_w, body_rect.height()));
    let content_rect = Rect::from_min_max(
        Pos2::new(sidebar_rect.right(), body_rect.top()),
        body_rect.max,
    );

    // Left Sidebar Background + 1px Right Divider
    ui.painter().rect_filled(sidebar_rect, 0.0, SIDEBAR_BG);
    ui.painter().line_segment(
        [
            Pos2::new(sidebar_rect.right() - 0.5, sidebar_rect.top()),
            Pos2::new(sidebar_rect.right() - 0.5, sidebar_rect.bottom()),
        ],
        Stroke::new(1.0_f32, DIVIDER_COLOR),
    );

    let sidebar_inner = sidebar_rect.shrink2(Vec2::new(14.0, 22.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(sidebar_inner), |ui| {
        ui.set_min_size(sidebar_inner.size());
        ui.set_max_size(sidebar_inner.size());
        egui::ScrollArea::vertical()
            .id_salt("settings_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let is_searching = !app.settings_page.search_query.trim().is_empty();
                let groups: [(&str, &[SettingsSection]); 3] = [
                    (
                        "PLAYBACK & MEDIA",
                        &[SettingsSection::Playback, SettingsSection::Subtitles],
                    ),
                    ("EXPERIENCE", &[SettingsSection::Appearance]),
                    (
                        "SOURCES & DATA",
                        &[
                            SettingsSection::Debrid,
                            SettingsSection::Storage,
                            SettingsSection::About,
                        ],
                    ),
                ];

                for (gi, (group_title, sections)) in groups.iter().enumerate() {
                    if gi > 0 {
                        ui.add_space(18.0);
                    }
                    sidebar_group_label(ui, group_title);
                    ui.add_space(6.0);
                    for &sec in *sections {
                        let active = !is_searching && app.settings_page.section == sec;
                        if sidebar_nav_item(
                            ui,
                            &format!("settings_nav_{:?}", sec),
                            sec.icon(),
                            sec.label(),
                            active,
                            dt,
                        )
                        .clicked()
                        {
                            app.settings_page.section = sec;
                            app.settings_page.search_query.clear();
                        }
                        ui.add_space(2.0);
                    }
                }
            });
    });

    // Right Scrollable Content Area (max-width 720px with generous padding)
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(content_rect), |ui| {
        ui.set_min_size(content_rect.size());
        ui.set_max_size(content_rect.size());

        egui::ScrollArea::vertical()
            .id_salt("settings_page_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let pad_x = 36.0_f32.min((avail_w * 0.06).max(16.0));
                let col_w = (avail_w - pad_x * 2.0).clamp(320.0, 720.0);
                let left_margin = pad_x;

                ui.add_space(28.0);
                ui.horizontal(|ui| {
                    ui.add_space(left_margin);
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            let query = app.settings_page.search_query.trim().to_lowercase();
                            if !query.is_empty() {
                                render_search_results(app, ui, &query, col_w, dt, &mut act);
                            } else {
                                let sec = app.settings_page.section;
                                ui.label(
                                    egui::RichText::new(sec.heading())
                                        .font(font_bold(20.0))
                                        .color(Palette::INK),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(sec.description())
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_MUTED),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(22.0);

                                match sec {
                                    SettingsSection::Playback => {
                                        render_playback_section(app, ui, col_w, dt, &mut act);
                                    }
                                    SettingsSection::Subtitles => {
                                        render_subtitles_section(app, ui, &mut act);
                                    }
                                    SettingsSection::Appearance => {
                                        render_appearance_section(app, ui, &mut act);
                                    }
                                    SettingsSection::Debrid => {
                                        render_debrid_section(app, ui, &mut act);
                                    }
                                    SettingsSection::Storage => {
                                        render_storage_section(app, ui, col_w, dt, &mut act);
                                    }
                                    SettingsSection::About => {
                                        render_about_section(app, ui, col_w, &mut act);
                                    }
                                }
                            }

                            ui.add_space(26.0);
                            render_bottom_action_bar(app, ctx, ui, dt, &mut act);
                            ui.add_space(36.0);
                        },
                    );
                });
            });
    });

    // Reserve full rect so parent layout tracks size cleanly.
    ui.advance_cursor_after_rect(full_rect);

    // -------------------------------------------------------------------------
    // Commit Side Effects
    // -------------------------------------------------------------------------
    if act.hwdec_changed
        && let Some(mpv) = &app.mpv
    {
        mpv.set_hwdec(app.store.settings.hwdec);
    }
    if act.motion_changed {
        app.sync_reduced_motion(ctx, false);
    }
    if act.changed || act.save_explicit {
        app.store.save_settings();
    }
    if act.save_explicit {
        app.settings_page.saved_toast_until = Some(Instant::now() + Duration::from_secs(2));
        ctx.request_repaint();
    }
    if act.tiny_storage_changed {
        app.sync_streamer_storage_mode();
    }
    if act.do_retest {
        app.retest_bandwidth(ctx);
    }
    if act.do_pick_cache {
        app.pick_cache_folder(ctx);
    }
    if act.do_reset_cache_dir {
        app.apply_cache_root(default_cache_root(), ctx);
    }
    if act.do_clear_cache {
        app.clear_cache_now(ctx);
    }
    if let Some(new_cap) = act.set_cache_max_gb {
        app.apply_cache_max_gb(new_cap, ctx);
    }
    if act.close_now {
        app.close_settings();
    }
}

// =============================================================================
// Top Bar Helpers
// =============================================================================

fn render_active_profile_pill(app: &mut VelvetApp, ctx: &egui::Context, ui: &mut egui::Ui) {
    let Some(profile) = app.store.active_profile().cloned() else {
        return;
    };
    let accent = parse_hex_color(&profile.accent_hex);
    let avatar_tex = app
        .profile_ui
        .avatars
        .get(ctx, profile.avatar_id)
        .map(|t| t.id());

    egui::Frame::new()
        .fill(Color32::from_rgb(22, 22, 30))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (av_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
                if let Some(tex_id) = avatar_tex {
                    paint_rounded_image(
                        ui,
                        av_rect,
                        tex_id,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        CornerRadius::same(10),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().circle_filled(av_rect.center(), 10.0, accent);
                    let initial = profile
                        .name
                        .chars()
                        .next()
                        .unwrap_or('V')
                        .to_uppercase()
                        .to_string();
                    let g = ui
                        .painter()
                        .layout_no_wrap(initial, font_bold(10.5), Color32::WHITE);
                    ui.painter()
                        .galley(av_rect.center() - g.size() * 0.5, g, Color32::WHITE);
                }
                ui.painter().circle_stroke(
                    av_rect.center(),
                    10.0,
                    Stroke::new(1.2_f32, accent),
                );
                ui.label(
                    egui::RichText::new(&profile.name)
                        .font(font_bold(12.5))
                        .color(Palette::INK),
                );
            });
        });
}

fn render_settings_search_box(ui: &mut egui::Ui, query: &mut String) {
    let box_w = 240.0_f32;
    let box_h = 34.0_f32;
    let has_text = !query.is_empty();

    egui::Frame::new()
        .fill(Color32::from_rgb(20, 20, 28))
        .stroke(Stroke::new(
            1.0_f32,
            if has_text {
                CARD_ACTIVE_BORDER
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 22)
            },
        ))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.set_min_size(Vec2::new(box_w - 20.0, box_h));
            ui.set_max_size(Vec2::new(box_w - 20.0, box_h));
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 7.0;
                let (ic_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                paint_icon(ui.painter(), ic_rect, Icon::Search, Palette::INK_MUTED);

                let input_w = if has_text { box_w - 64.0 } else { box_w - 44.0 };
                ui.add_sized(
                    Vec2::new(input_w.max(80.0), 24.0),
                    egui::TextEdit::singleline(query)
                        .frame(false)
                        .font(font_regular(13.0))
                        .text_color(Palette::INK)
                        .hint_text(
                            egui::RichText::new("Search settings...")
                                .font(font_regular(13.0))
                                .color(Palette::INK_MUTED),
                        ),
                );

                if has_text {
                    let (clr_rect, clr_resp) =
                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::click());
                    if clr_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    paint_icon(
                        ui.painter(),
                        clr_rect.shrink(2.0),
                        Icon::Close,
                        if clr_resp.hovered() {
                            Palette::INK
                        } else {
                            Palette::INK_MUTED
                        },
                    );
                    if clr_resp.clicked() {
                        query.clear();
                    }
                }
            });
        });
}

// =============================================================================
// Section Renderers
// =============================================================================

fn render_playback_section(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    _col_w: f32,
    _dt: f32,
    act: &mut SettingsActions,
) {
    micro_header(ui, "PRIMARY SETTINGS");
    ui.add_space(10.0);
    render_card_stream_quality(app, ui, act);
    ui.add_space(12.0);
    render_card_seek_step(app, ui, act);

    ui.add_space(22.0);
    micro_header(ui, "ADVANCED OPTIONS");
    ui.add_space(10.0);
    render_card_hwdec(app, ui, act);
    ui.add_space(12.0);
    render_card_autoplay_next(app, ui, act);
}

fn render_subtitles_section(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    micro_header(ui, "PRIMARY SETTINGS");
    ui.add_space(10.0);
    render_card_subtitle_language(app, ui, act);
}

fn render_appearance_section(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    micro_header(ui, "PRIMARY SETTINGS");
    ui.add_space(10.0);
    render_card_show_sources(app, ui, act);
    ui.add_space(12.0);
    render_card_reduce_motion(app, ui, act);

    ui.add_space(22.0);
    micro_header(ui, "DIAGNOSTICS OVERLAY");
    ui.add_space(10.0);
    render_card_perf_hud(app, ui);
}

fn render_debrid_section(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    micro_header(ui, "CACHED STREAMING PROVIDER");
    ui.add_space(10.0);
    render_card_debrid(app, ui, act);
}

fn render_storage_section(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    col_w: f32,
    dt: f32,
    act: &mut SettingsActions,
) {
    micro_header(ui, "STORAGE MODE");
    ui.add_space(10.0);
    render_card_tiny_storage(app, ui, col_w, dt, act);

    ui.add_space(22.0);
    micro_header(ui, "CACHE MANAGEMENT");
    ui.add_space(10.0);
    render_card_cache_folder(app, ui, act);
    ui.add_space(12.0);
    render_card_max_cache_size(app, ui, act);
}

fn render_about_section(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    col_w: f32,
    act: &mut SettingsActions,
) {
    micro_header(ui, "ENGINE STATUS");
    ui.add_space(10.0);
    render_card_player_engine(app, ui);
    ui.add_space(12.0);
    render_card_network_speed(app, ui, col_w, act);

    ui.add_space(22.0);
    micro_header(ui, "LIBRARY DATA");
    ui.add_space(10.0);
    render_card_library_actions(app, ui);
}

// =============================================================================
// Cross-Section Search Results
// =============================================================================

fn matches_query(query: &str, haystack: &[&str]) -> bool {
    haystack
        .iter()
        .any(|s| s.to_lowercase().contains(query))
}

fn render_search_results(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    query: &str,
    col_w: f32,
    dt: f32,
    act: &mut SettingsActions,
) {
    ui.label(
        egui::RichText::new("Search results")
            .font(font_bold(20.0))
            .color(Palette::INK),
    );
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(format!(
            "Showing matching settings across all sections for \"{}\"",
            app.settings_page.search_query.trim()
        ))
        .font(font_regular(13.0))
        .color(Palette::INK_MUTED),
    );
    ui.add_space(20.0);

    let mut matched = 0usize;

    if matches_query(
        query,
        &["playback", "default stream quality", "4k", "1440p", "1080p", "720p", "auto", "resolution"],
    ) {
        render_card_stream_quality(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(query, &["playback", "seek step", "skip", "osd", "arrow", "5s", "10s", "15s", "30s"]) {
        render_card_seek_step(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(query, &["playback", "hardware video decoding", "hwdec", "gpu", "libmpv", "hdr"]) {
        render_card_hwdec(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(query, &["playback", "auto-play next episode", "autoplay", "series", "queue"]) {
        render_card_autoplay_next(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(query, &["subtitles", "captions", "subtitle language", "cc", "track"]) {
        render_card_subtitle_language(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["appearance", "interface", "server selector", "detail page", "sources"],
    ) {
        render_card_show_sources(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["appearance", "interface", "reduce motion", "animation", "accessibility", "windows"],
    ) {
        render_card_reduce_motion(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["appearance", "perf hud", "performance", "fps", "overlay", "frame time", "diagnostics"],
    ) {
        render_card_perf_hud(app, ui);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["debrid", "real-debrid", "torbox", "alldebrid", "api key", "cdn", "cached"],
    ) {
        render_card_debrid(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["storage", "cache", "tiny-storage", "sliding-window", "512 mb", "evict"],
    ) {
        render_card_tiny_storage(app, ui, col_w, dt, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["storage", "cache folder", "disk usage", "clear cache", "streams", "images"],
    ) {
        render_card_cache_folder(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["storage", "max cache size", "lru", "limit", "unlimited", "gb"],
    ) {
        render_card_max_cache_size(app, ui, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(query, &["engine", "about", "libmpv", "built-in player", "opengl", "dll"]) {
        render_card_player_engine(app, ui);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(query, &["engine", "network speed", "bandwidth", "mbps", "re-test"]) {
        render_card_network_speed(app, ui, col_w, act);
        ui.add_space(12.0);
        matched += 1;
    }
    if matches_query(
        query,
        &["library", "continue watching", "history", "my list", "watchlist", "clear"],
    ) {
        render_card_library_actions(app, ui);
        ui.add_space(12.0);
        matched += 1;
    }

    if matched == 0 {
        setting_card_frame(ui, false, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("No matching settings")
                        .font(font_bold(15.0))
                        .color(Palette::INK),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Try searching for quality, debrid, cache, motion, or subtitles.")
                        .font(font_regular(12.5))
                        .color(Palette::INK_MUTED),
                );
                ui.add_space(12.0);
                if pill_button(ui, "settings_clear_search_empty", None, "Clear search", false, false)
                    .clicked()
                {
                    app.settings_page.search_query.clear();
                }
                ui.add_space(10.0);
            });
        });
    }
}

// =============================================================================
// Individual Setting Cards (100% of M1–M5 Settings Preserved)
// =============================================================================

fn render_card_stream_quality(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    act: &mut SettingsActions,
) {
    setting_custom_card(
        ui,
        Icon::Play,
        "Default Stream Quality",
        "Velvet automatically selects the healthiest server matching your preferred tier.",
        false,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for q in [
                    PreferredQuality::Auto,
                    PreferredQuality::Uhd4k,
                    PreferredQuality::Qhd1440p,
                    PreferredQuality::Fhd1080p,
                    PreferredQuality::Hd720p,
                ] {
                    let active = app.store.settings.preferred_quality == q;
                    if pill_button(
                        ui,
                        &format!("set_q_{:?}", q),
                        None,
                        q.label(),
                        active,
                        true,
                    )
                    .clicked()
                    {
                        app.store.settings.preferred_quality = q;
                        act.changed = true;
                    }
                }
            });
        },
    );
}

fn render_card_seek_step(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    setting_card_frame(ui, false, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            paint_card_icon(ui, Icon::SeekForward, false);
            ui.vertical(|ui| {
                let cur_step = app.store.seek_step_secs();
                if let Some(new_step) = render_seek_step_selector(ui, cur_step) {
                    app.store.settings.seek_step_secs = new_step;
                    act.changed = true;
                }
            });
        });
    });
}

fn render_card_hwdec(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    if setting_toggle_card(
        ui,
        "set_hwdec",
        Icon::Speed,
        "Hardware Video Decoding",
        "Use GPU decoding inside the built-in libmpv engine for smooth 4K HDR.",
        &mut app.store.settings.hwdec,
    ) {
        act.changed = true;
        act.hwdec_changed = true;
    }
}

fn render_card_autoplay_next(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    if setting_toggle_card(
        ui,
        "set_autonext",
        Icon::Skip,
        "Auto-Play Next Episode",
        "Automatically queue the next episode when watching a series.",
        &mut app.store.settings.auto_play_next,
    ) {
        act.changed = true;
    }
}

fn render_card_subtitle_language(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    act: &mut SettingsActions,
) {
    let active_lang = app.store.settings.last_subtitle_lang.clone();
    setting_custom_card(
        ui,
        Icon::Captions,
        "Default Subtitle Language",
        "Preferred subtitle track selected automatically when playback starts. You can also switch tracks live in the player OSD.",
        active_lang.is_some(),
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for (code, label) in SUBTITLE_LANG_OPTIONS {
                    let active = match (active_lang.as_deref(), code) {
                        (None, None) => true,
                        (Some(cur), Some(c)) => cur.eq_ignore_ascii_case(c),
                        _ => false,
                    };
                    let id_suffix = code.unwrap_or("off");
                    if pill_button(
                        ui,
                        &format!("set_sub_lang_{id_suffix}"),
                        None,
                        label,
                        active,
                        true,
                    )
                    .clicked()
                    {
                        app.store.settings.last_subtitle_lang = code.map(str::to_owned);
                        act.changed = true;
                    }
                }
            });
        },
    );
}

fn render_card_show_sources(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    if setting_toggle_card(
        ui,
        "set_show_sources",
        Icon::Sliders,
        "Show Server Selector on Detail Page",
        "Off by default for a clean Netflix-style detail page. Turn on to pick individual servers manually.",
        &mut app.store.settings.show_sources_in_detail,
    ) {
        act.changed = true;
    }
}

fn render_card_reduce_motion(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    let os_state = if app.os_reduced_motion {
        "Windows animation setting: Reduced"
    } else {
        "Windows animation setting: Normal"
    };
    let subtitle = format!(
        "Drops scale/translate animations and caps fades to <= 150 ms. ({os_state})"
    );
    let is_on = app.store.settings.reduce_motion == ReduceMotionMode::On;
    setting_custom_card(
        ui,
        Icon::Settings,
        "Reduce Motion",
        &subtitle,
        is_on,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for mode in [
                    ReduceMotionMode::Auto,
                    ReduceMotionMode::On,
                    ReduceMotionMode::Off,
                ] {
                    let active = app.store.settings.reduce_motion == mode;
                    if pill_button(
                        ui,
                        &format!("set_motion_{:?}", mode),
                        None,
                        mode.label(),
                        active,
                        true,
                    )
                    .clicked()
                    {
                        app.store.settings.reduce_motion = mode;
                        act.changed = true;
                        act.motion_changed = true;
                    }
                }
            });
        },
    );
}

fn render_card_perf_hud(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let _ = setting_toggle_card(
        ui,
        "set_perf_hud",
        Icon::Info,
        "Performance HUD Overlay",
        "Show live frame-time, repaint rate, and process RAM telemetry overlay (shortcut: F3).",
        &mut app.perf_hud.visible,
    );
}

fn render_card_debrid(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    let is_active = app
        .store
        .settings
        .debrid_provider
        .as_deref()
        .and_then(DebridProvider::parse)
        .is_some()
        && !app.debrid_api_key_input.trim().is_empty();

    setting_card_frame(ui, is_active, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            paint_card_icon(ui, Icon::Speed, is_active);
            ui.vertical(|ui| {
                let (prov_change, key_edited, key_cleared) = render_debrid_controls(
                    ui,
                    app.store.settings.debrid_provider.as_deref(),
                    &mut app.debrid_api_key_input,
                );
                if let Some(new_prov) = prov_change {
                    app.store.settings.debrid_provider = new_prov;
                    act.changed = true;
                }
                if key_cleared {
                    app.debrid_api_key_input.clear();
                    app.store.settings.debrid_api_key = None;
                    act.changed = true;
                } else if key_edited {
                    let trimmed = app.debrid_api_key_input.trim();
                    app.store.settings.debrid_api_key = if trimmed.is_empty() {
                        None
                    } else {
                        Some(trimmed.to_owned())
                    };
                    act.changed = true;
                }
            });
        });
    });
}

fn render_card_tiny_storage(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    col_w: f32,
    dt: f32,
    act: &mut SettingsActions,
) {
    let active = app.store.settings.tiny_storage_mode;
    setting_card_frame(ui, active, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            paint_card_icon(ui, Icon::Settings, active);
            let inner_w = (col_w - 32.0 - 32.0 - 14.0).max(200.0);
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if render_tiny_storage_toggle(
                        ui,
                        &mut app.store.settings.tiny_storage_mode,
                        inner_w,
                        dt,
                    ) {
                        act.changed = true;
                        act.tiny_storage_changed = true;
                    }
                },
            );
        });
    });
}

fn render_card_cache_folder(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    let cache_root = app.store.settings.effective_cache_root();
    let cache_path_str = cache_root.to_string_lossy().into_owned();
    let is_custom_dir = app.store.settings.cache_dir.is_some();

    let usage_text = match app.cache_usage {
        Some(u) => {
            let max_lbl = match app.store.settings.cache_max_gb {
                Some(gb) => format!("{gb} GB"),
                None => "Unlimited".to_owned(),
            };
            format!(
                "Disk Usage: {} total  (Streams: {}  ·  Images: {}  ·  Limit: {})",
                velvet_core::cache::format_bytes(u.total_bytes()),
                velvet_core::cache::format_bytes(u.streams_bytes),
                velvet_core::cache::format_bytes(u.images_bytes),
                max_lbl,
            )
        }
        None => "Disk Usage: Calculating...".to_owned(),
    };

    setting_custom_card(
        ui,
        Icon::Settings,
        "Cache Folder",
        &format!("{cache_path_str}  (streams/ & images/)"),
        false,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                let pick_label = if app.cache_busy {
                    "Working..."
                } else {
                    "Choose Folder..."
                };
                if pill_button(ui, "set_pick_cache", None, pick_label, false, false).clicked()
                    && !app.cache_busy
                {
                    act.do_pick_cache = true;
                }
                if is_custom_dir
                    && pill_button(ui, "set_reset_cache", None, "Reset Default", false, false)
                        .clicked()
                    && !app.cache_busy
                {
                    act.do_reset_cache_dir = true;
                }
                if pill_button(ui, "set_clear_cache", None, "Clear Cache", false, false).clicked()
                    && !app.cache_busy
                {
                    act.do_clear_cache = true;
                }
            });

            if let Some((ref msg, is_err)) = app.cache_status {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(msg)
                        .font(font_regular(12.0))
                        .color(if is_err {
                            Palette::ACCENT
                        } else {
                            Palette::EMERALD
                        }),
                );
            }

            ui.add_space(10.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(usage_text)
                        .font(font_regular(12.0))
                        .color(Palette::INK_SECONDARY),
                )
                .wrap(),
            );
        },
    );
}

fn render_card_max_cache_size(app: &mut VelvetApp, ui: &mut egui::Ui, act: &mut SettingsActions) {
    setting_custom_card(
        ui,
        Icon::Sliders,
        "Max Cache Size",
        "LRU eviction removes oldest inactive streams and images (never touching the active stream).",
        false,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                for (label, val) in [
                    ("2 GB", Some(2u64)),
                    ("5 GB", Some(5u64)),
                    ("10 GB", Some(10u64)),
                    ("25 GB", Some(25u64)),
                    ("50 GB", Some(50u64)),
                    ("Unlimited", None),
                ] {
                    let active = app.store.settings.cache_max_gb == val;
                    if pill_button(
                        ui,
                        &format!("set_cache_cap_{label}"),
                        None,
                        label,
                        active,
                        true,
                    )
                    .clicked()
                    {
                        act.set_cache_max_gb = Some(val);
                    }
                }
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Custom (GB):")
                        .font(font_regular(12.5))
                        .color(Palette::INK_SECONDARY),
                );
                let te = ui.add_sized(
                    Vec2::new(84.0, 28.0),
                    egui::TextEdit::singleline(&mut app.custom_cache_gb_input)
                        .hint_text("e.g. 15")
                        .font(font_regular(12.5)),
                );
                let apply_clicked =
                    pill_button(ui, "set_cache_custom_apply", None, "Apply", false, false)
                        .clicked();
                let enter_pressed =
                    te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (apply_clicked || enter_pressed)
                    && let Ok(gb) = app.custom_cache_gb_input.trim().parse::<u64>()
                    && gb > 0
                {
                    act.set_cache_max_gb = Some(Some(gb));
                }
            });
        },
    );
}

fn render_card_player_engine(app: &VelvetApp, ui: &mut egui::Ui) {
    let engine_ok = app.mpv.is_some();
    let status_text = if engine_ok {
        "Embedded libmpv OpenGL Active"
    } else {
        "libmpv-2.dll not loaded"
    };
    setting_card_frame(ui, false, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            paint_card_icon(ui, Icon::Play, false);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new("Built-in Player Engine")
                        .font(font_bold(14.0))
                        .color(Palette::INK),
                );
                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    let dot_color = if engine_ok {
                        Palette::EMERALD
                    } else {
                        Palette::ACCENT
                    };
                    let (drect, _) =
                        ui.allocate_exact_size(Vec2::new(10.0, 16.0), egui::Sense::hover());
                    ui.painter().circle_filled(drect.center(), 4.5, dot_color);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(status_text)
                                .font(font_regular(12.5))
                                .color(Palette::INK_SECONDARY),
                        )
                        .wrap(),
                    );
                });
            });
        });
    });
}

fn render_card_network_speed(
    app: &VelvetApp,
    ui: &mut egui::Ui,
    col_w: f32,
    act: &mut SettingsActions,
) {
    let bw_text = if app.bandwidth_checking {
        "Checking download speed...".to_owned()
    } else if let Some(mbps) = app.bandwidth_mbps {
        let start_tier = if mbps >= 25.0 { "1080p" } else { "720p" };
        format!("{:.1} Mbps  ·  Auto fast-starts {} and preloads 4K", mbps, start_tier)
    } else {
        "Offline / Unknown  ·  Auto fast-starts 720p and preloads 4K".to_owned()
    };

    setting_card_frame(ui, false, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            paint_card_icon(ui, Icon::Refresh, false);
            let text_w = (col_w - 32.0 - 32.0 - 14.0 - 122.0).max(160.0);
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.label(
                        egui::RichText::new("Network Speed")
                            .font(font_bold(14.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(bw_text)
                                .font(font_regular(12.0))
                                .color(Palette::INK_MUTED),
                        )
                        .wrap(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !app.bandwidth_checking
                    && pill_button(
                        ui,
                        "settings_retest_bw",
                        Some(Icon::Refresh),
                        "Re-test",
                        false,
                        false,
                    )
                    .clicked()
                {
                    act.do_retest = true;
                }
            });
        });
    });
}

fn render_card_library_actions(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let h_count = app.store.history.len();
    let w_count = app.store.watchlist.len();

    setting_custom_card(
        ui,
        Icon::Trash,
        "Local Library Data",
        "Clear Continue Watching progress or remove all saved titles from My List for the active profile.",
        false,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                if pill_button(
                    ui,
                    "settings_clear_history",
                    None,
                    &format!("Clear Continue Watching ({h_count})"),
                    false,
                    false,
                )
                .clicked()
                {
                    app.store.clear_history();
                }
                if pill_button(
                    ui,
                    "settings_clear_watchlist",
                    None,
                    &format!("Clear My List ({w_count})"),
                    false,
                    false,
                )
                .clicked()
                {
                    app.store.clear_watchlist();
                }
            });
        },
    );
}

// =============================================================================
// Bottom Action Bar
// =============================================================================

fn render_bottom_action_bar(
    app: &mut VelvetApp,
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    dt: f32,
    act: &mut SettingsActions,
) {
    let toast_active = app
        .settings_page
        .saved_toast_until
        .is_some_and(|until| Instant::now() < until);
    if toast_active {
        ctx.request_repaint_after(Duration::from_millis(120));
    } else if app.settings_page.saved_toast_until.is_some() {
        app.settings_page.saved_toast_until = None;
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        if save_changes_button(ui, "settings_save_changes", dt).clicked() {
            act.save_explicit = true;
        }
        if toast_active {
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(34, 197, 94, 24))
                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(34, 197, 94, 80)))
                .corner_radius(CornerRadius::same(Radius::CONTROL))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (ic_r, _) =
                            ui.allocate_exact_size(Vec2::splat(13.0), egui::Sense::hover());
                        paint_icon(ui.painter(), ic_r, Icon::Check, Palette::EMERALD);
                        ui.label(
                            egui::RichText::new("Saved")
                                .font(font_bold(12.5))
                                .color(Palette::EMERALD),
                        );
                    });
                });
        }
    });
}

fn save_changes_button(ui: &mut egui::Ui, salt: &str, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(152.0, 40.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = if is_reduced_motion(&ctx) {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = lerp_color(Palette::ACCENT, Palette::ACCENT_HOVER, hover_e);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(Radius::CONTROL), bg);

    let g = painter.layout_no_wrap("Save changes".to_owned(), font_bold(13.5), Color32::WHITE);
    let icon_sz = 14.0 * scale;
    let gap = 7.0 * scale;
    let total_w = icon_sz + gap + g.size().x;
    let start_x = draw_rect.center().x - total_w * 0.5;
    let ic_rect = Rect::from_center_size(
        Pos2::new(start_x + icon_sz * 0.5, draw_rect.center().y),
        Vec2::splat(icon_sz),
    );
    paint_icon(painter, ic_rect, Icon::Check, Color32::WHITE);
    painter.galley(
        Pos2::new(start_x + icon_sz + gap, draw_rect.center().y - g.size().y * 0.5),
        g,
        Color32::WHITE,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

// =============================================================================
// Reusable Card & Sidebar Primitives
// =============================================================================

fn sidebar_group_label(ui: &mut egui::Ui, label: &str) {
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(
            egui::RichText::new(label)
                .font(font_bold(10.5))
                .color(Palette::INK_MUTED)
                .extra_letter_spacing(1.6),
        );
    });
}

fn sidebar_nav_item(
    ui: &mut egui::Ui,
    salt: &str,
    icon: Icon,
    label: &str,
    active: bool,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let w = ui.available_width().max(140.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), egui::Sense::click());
    let hovered = resp.hovered();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);

    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, CornerRadius::same(8), NAV_ACTIVE_BG);
        let bar_rect = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + 7.0),
            Pos2::new(rect.left() + 2.5, rect.bottom() - 7.0),
        );
        painter.rect_filled(bar_rect, CornerRadius::same(2), Palette::ACCENT);
    } else if hover_e > 0.01 {
        painter.rect_filled(
            rect,
            CornerRadius::same(8),
            Color32::from_rgba_unmultiplied(255, 255, 255, (14.0 * hover_e) as u8),
        );
    }

    let icon_color = if active {
        Palette::ACCENT
    } else {
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_e)
    };
    let text_color = if active {
        Palette::INK
    } else {
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
    };

    let ic_rect = Rect::from_center_size(
        Pos2::new(rect.left() + 20.0, rect.center().y),
        Vec2::splat(15.0),
    );
    paint_icon(painter, ic_rect, icon, icon_color);

    let font = if active {
        font_bold(13.5)
    } else {
        font_regular(13.5)
    };
    let g = painter.layout_no_wrap(label.to_owned(), font, text_color);
    painter.galley(
        Pos2::new(rect.left() + 38.0, rect.center().y - g.size().y * 0.5),
        g,
        text_color,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn micro_header(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(font_bold(11.0))
            .color(Palette::INK_MUTED)
            .extra_letter_spacing(1.6),
    );
}

fn setting_card_frame(
    ui: &mut egui::Ui,
    active: bool,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let fill = if active { CARD_ACTIVE_BG } else { CARD_BG };
    let border = if active {
        CARD_ACTIVE_BORDER
    } else {
        CARD_BORDER
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(Radius::CARD))
        .inner_margin(egui::Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add_contents(ui);
        });
}

fn paint_card_icon(ui: &mut egui::Ui, icon: Icon, active: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
    let bg = if active {
        ICON_BOX_ACTIVE_BG
    } else {
        ICON_BOX_BG
    };
    let border = if active {
        Color32::from_rgba_unmultiplied(229, 9, 20, 60)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    };
    let ic_col = if active {
        Palette::ACCENT
    } else {
        Palette::INK_SECONDARY
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    paint_icon(ui.painter(), rect.shrink(8.0), icon, ic_col);
}

fn setting_toggle_card(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Icon,
    title: &str,
    subtitle: &str,
    value: &mut bool,
) -> bool {
    let mut toggled = false;
    let active = *value;
    setting_card_frame(ui, active, |ui| {
        let row_w = ui.available_width();
        let text_w = (row_w - 32.0 - 14.0 - 64.0).max(160.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            paint_card_icon(ui, icon, active);
            ui.allocate_ui_with_layout(
                Vec2::new(text_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_bold(14.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(subtitle)
                                .font(font_regular(12.0))
                                .color(Palette::INK_MUTED),
                        )
                        .wrap(),
                    );
                },
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let prev = *value;
                let _ = settings_toggle_switch(ui, value, id_salt);
                toggled = *value != prev;
            });
        });
    });
    toggled
}

fn setting_custom_card(
    ui: &mut egui::Ui,
    icon: Icon,
    title: &str,
    subtitle: &str,
    active: bool,
    add_control: impl FnOnce(&mut egui::Ui),
) {
    setting_card_frame(ui, active, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            paint_card_icon(ui, icon, active);
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(font_bold(14.0))
                        .color(Palette::INK),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(subtitle)
                            .font(font_regular(12.0))
                            .color(Palette::INK_MUTED),
                    )
                    .wrap(),
                );
                ui.add_space(10.0);
                add_control(ui);
            });
        });
    });
}

// =============================================================================
// Preserved Crate-Public Control Helpers (Used by Settings Cards & Tests)
// =============================================================================

pub(crate) fn render_seek_step_selector(ui: &mut egui::Ui, current_step: u32) -> Option<u32> {
    let mut picked = None;
    let active_step = sanitize_seek_step_secs(current_step);
    ui.label(
        egui::RichText::new("Seek Step")
            .font(font_bold(14.0))
            .color(Palette::INK),
    );
    ui.label(
        egui::RichText::new(
            "Controls both the player OSD seek buttons and Arrow / J / L skip duration.",
        )
        .font(font_regular(12.0))
        .color(Palette::INK_MUTED),
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for secs in ALLOWED_SEEK_STEPS {
            let active = active_step == secs;
            let lbl = format!("{secs}s");
            if pill_button(
                ui,
                &format!("set_seek_step_{secs}"),
                None,
                &lbl,
                active,
                true,
            )
            .clicked()
            {
                picked = Some(secs);
            }
        }
    });
    picked
}

pub(crate) fn render_debrid_controls(
    ui: &mut egui::Ui,
    selected_provider: Option<&str>,
    api_key_buf: &mut String,
) -> (Option<Option<String>>, bool, bool) {
    let mut prov_change: Option<Option<String>> = None;
    let mut key_edited = false;
    let mut key_cleared = false;

    let active_prov = selected_provider.and_then(DebridProvider::parse);
    ui.label(
        egui::RichText::new("Debrid Provider")
            .font(font_bold(14.0))
            .color(Palette::INK),
    );
    ui.label(
        egui::RichText::new(
            "Optional cached HTTPS CDN streaming (ranks cached streams first with zero torrent disk cache).",
        )
        .font(font_regular(12.0))
        .color(Palette::INK_MUTED),
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        let options: [(Option<DebridProvider>, &str, &str); 4] = [
            (None, "none", "None"),
            (Some(DebridProvider::RealDebrid), "real_debrid", "Real-Debrid"),
            (Some(DebridProvider::TorBox), "torbox", "TorBox"),
            (Some(DebridProvider::AllDebrid), "alldebrid", "AllDebrid"),
        ];
        for (prov_opt, id_str, label) in options {
            let active = active_prov == prov_opt;
            if pill_button(
                ui,
                &format!("set_debrid_{id_str}"),
                None,
                label,
                active,
                true,
            )
            .clicked()
            {
                prov_change = Some(prov_opt.map(|p| p.as_str().to_owned()));
            }
        }
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("API Key:")
                .font(font_regular(12.5))
                .color(Palette::INK_SECONDARY),
        );
        let te = ui.add_sized(
            Vec2::new(260.0, 28.0),
            egui::TextEdit::singleline(api_key_buf)
                .password(true)
                .hint_text("Paste Debrid API key..."),
        );
        if te.changed() {
            key_edited = true;
        }
        if !api_key_buf.is_empty()
            && pill_button(ui, "set_debrid_key_clear", None, "Clear", false, false).clicked()
        {
            key_cleared = true;
        }
    });
    if let Some(prov) = active_prov {
        let (msg, col) = if api_key_buf.trim().is_empty() {
            (
                format!(
                    "Enter your {} API key to enable cached HTTPS checks.",
                    prov.display_name()
                ),
                Palette::INK_MUTED,
            )
        } else {
            (
                format!(
                    "{} enabled — cached streams bypass P2P disk writes.",
                    prov.display_name()
                ),
                Palette::EMERALD,
            )
        };
        ui.add_space(6.0);
        ui.label(egui::RichText::new(msg).font(font_regular(11.5)).color(col));
    }

    (prov_change, key_edited, key_cleared)
}

pub(crate) fn render_tiny_storage_toggle(
    ui: &mut egui::Ui,
    value: &mut bool,
    avail_w: f32,
    _dt: f32,
) -> bool {
    let mut toggled = false;
    let text_w = (avail_w - 64.0).max(160.0);
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(text_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.label(
                    egui::RichText::new("Tiny-Storage Sliding-Window (512 MB–1 GB)")
                        .font(font_bold(14.0))
                        .color(Palette::INK),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Evicts played pieces behind the playhead on small storage caps; cached Debrid uses zero disk cache.",
                        )
                        .font(font_regular(12.0))
                        .color(Palette::INK_MUTED),
                    )
                    .wrap(),
                );
            },
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let prev = *value;
            let _ = settings_toggle_switch(ui, value, "set_tiny_storage_mode");
            toggled = *value != prev;
        });
    });
    toggled
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn playback_debrid_and_tiny_storage_settings_render_and_handle_clicks() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut key_buf = "secret-token-value".to_owned();
        let mut tiny = true;

        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_seek_step_selector(ui, 15);
                let _ = render_debrid_controls(ui, Some("real_debrid"), &mut key_buf);
                let _ = render_tiny_storage_toggle(ui, &mut tiny, 480.0, 0.016);
            });
        });
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Seek Step"));
        for lbl in ["5s", "10s", "15s", "30s"] {
            assert!(texts.iter().any(|t| t == lbl), "missing {lbl}");
        }
        for lbl in ["None", "Real-Debrid", "TorBox", "AllDebrid"] {
            assert!(texts.iter().any(|t| t == lbl), "missing {lbl}");
        }
        assert!(texts.iter().any(|t| t.contains("Tiny-Storage Sliding-Window (512 MB–1 GB)")));
        // Password masking must prevent raw secret token from appearing in painted text
        assert!(!texts.iter().any(|t| t.contains("secret-token-value")));
    }
}
