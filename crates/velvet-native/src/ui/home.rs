use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::{HomeFeed, MediaItem};

use crate::app::{NavTab, VelvetApp};
use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::cover_uv;
use crate::motion::{
    Spring, animate_exp_bool, ease_out_quint, fade_duration, is_reduced_motion, stagger_progress,
};
use crate::storage::HistoryEntry;
use crate::theme::{
    GUTTER_X, LayoutScale, Palette, Radius, cinema_button, font_bold, font_regular, lerp_color,
    measure_badge, padded_section, paint_badge, paint_elevation_shadow, paint_horizontal_gradient,
    paint_rounded_image, paint_skeleton_rect, paint_vertical_gradient,
    paint_vertical_gradient_rounded, render_home_skeleton, truncate_chars, with_alpha,
};

pub fn render_home(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

    let scroll_out = egui::ScrollArea::vertical()
        .id_salt("home_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let is_searching = !app.search_query.trim().is_empty();

            if is_searching {
                ui.add_space(92.0);
                render_search_results(app, ui, dt);
            } else if app.nav_tab == NavTab::MyList {
                ui.add_space(92.0);
                render_my_list_grid(app, ui, dt);
            } else if app.loading_home && app.home_feed.is_none() {
                render_home_skeleton(ui, full_rect.width());
            } else if let Some(err) = app.engine_error.clone() {
                ui.add_space(140.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Could not initialize Velvet")
                            .font(font_bold(20.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(font_regular(13.0))
                            .color(Palette::INK_SECONDARY),
                    );
                });
            } else if let Some(feed) = app.home_feed.clone() {
                let hero_pool = collect_hero_pool(&feed, app.nav_tab);
                if !hero_pool.is_empty() {
                    render_hero_banner(app, ui, &hero_pool, full_rect.width(), dt);
                }

                ui.add_space(24.0);

                let mut first_rail = true;
                if !app.store.history.is_empty() && app.nav_tab == NavTab::Home {
                    let history_entries = app.store.history.clone();
                    render_continue_watching_rail(app, ui, &history_entries, dt);
                    first_rail = false;
                }

                match app.nav_tab {
                    NavTab::Home => {
                        if !first_rail {
                            ui.add_space(28.0);
                        }
                        render_top10_rail(app, ui, "Top 10 on Velvet Today", &feed.trending_all, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "Trending Now", &feed.trending_all, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "Popular Movies", &feed.trending_movies, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "Popular TV Shows", &feed.trending_tv, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "Top Rated Cinema", &feed.top_rated_movies, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "Acclaimed Series", &feed.top_rated_tv, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "In Theaters", &feed.now_playing, dt);
                    }
                    NavTab::Movies => {
                        render_top10_rail(app, ui, "Top 10 Movies Today", &feed.trending_movies, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "Top Rated Movies", &feed.top_rated_movies, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "In Theaters Now", &feed.now_playing, dt);
                    }
                    NavTab::Tv => {
                        render_top10_rail(app, ui, "Top 10 TV Shows Today", &feed.trending_tv, dt);
                        ui.add_space(28.0);
                        render_media_rail(app, ui, "Top Rated Series", &feed.top_rated_tv, dt);
                    }
                    NavTab::MyList => {}
                }

                ui.add_space(56.0);
            }
        });

    app.home_scroll_y = scroll_out.state.offset.y;
    render_top_navbar(app, &ctx, full_rect, dt);
}

fn render_top_navbar(app: &mut VelvetApp, ctx: &egui::Context, full_rect: Rect, dt: f32) {
    let nav_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 68.0));
    let scroll_t = (app.home_scroll_y / 80.0).clamp(0.0, 1.0);

    egui::Area::new(egui::Id::new("velvet_top_nav"))
        .fixed_pos(nav_rect.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let painter = ui.painter();
            // Smooth transition from top gradient to solid GLASS_BG + 28px soft edge feather (no harsh 1px line)
            if scroll_t < 0.99 {
                paint_vertical_gradient(
                    painter,
                    nav_rect,
                    Color32::from_rgba_unmultiplied(10, 10, 13, (235.0 * (1.0 - scroll_t)) as u8),
                    Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                    14,
                );
            }
            if scroll_t > 0.01 {
                painter.rect_filled(nav_rect, 0.0, with_alpha(Palette::GLASS_BG, scroll_t));
                let feather_rect = Rect::from_min_size(
                    Pos2::new(nav_rect.left(), nav_rect.bottom()),
                    Vec2::new(nav_rect.width(), 28.0),
                );
                paint_vertical_gradient(
                    painter,
                    feather_rect,
                    Color32::from_rgba_unmultiplied(16, 16, 20, (148.0 * scroll_t) as u8),
                    Color32::from_rgba_unmultiplied(16, 16, 20, 0),
                    12,
                );
            }

            let mut active_tab_rect: Option<Rect> = None;

            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(nav_rect.shrink2(Vec2::new(GUTTER_X, 14.0))),
                |ui| {
                    ui.horizontal_centered(|ui| {
                        let logo_resp = ui.add(
                            egui::Label::new(
                                egui::RichText::new("VELVET")
                                    .font(font_bold(24.0))
                                    .color(Palette::ACCENT)
                                    .extra_letter_spacing(2.4),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if logo_resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if logo_resp.clicked() {
                            if app.nav_tab != NavTab::Home {
                                app.nav_tab = NavTab::Home;
                                app.nav_tab_changed_at = Instant::now();
                                app.hero_idx = 0;
                                app.hero_prev_idx = None;
                                app.hero_switched_at = Instant::now();
                                app.hero_last_auto_at = Instant::now();
                            }
                            app.search_query.clear();
                            app.search_results.clear();
                        }

                        ui.add_space(32.0);

                        for (tab, label) in [
                            (NavTab::Home, "Home"),
                            (NavTab::Tv, "TV Shows"),
                            (NavTab::Movies, "Movies"),
                            (NavTab::MyList, "My List"),
                        ] {
                            let active = app.nav_tab == tab && app.search_query.trim().is_empty();
                            let tab_id = ui.make_persistent_id(("nav_tab", label));
                            let prev_hover = ctx.data_mut(|d| d.get_temp::<f32>(tab_id).unwrap_or(0.0));
                            let col = if active {
                                Palette::INK
                            } else {
                                lerp_color(Palette::INK_SECONDARY, Palette::INK, prev_hover)
                            };
                            let resp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(label)
                                        .font(if active { font_bold(14.0) } else { font_regular(14.0) })
                                        .color(col),
                                )
                                .sense(egui::Sense::click()),
                            );
                            let _ = animate_exp_bool(ctx, tab_id, resp.hovered(), 18.0, 14.0, dt);
                            if active {
                                active_tab_rect = Some(resp.rect);
                            }
                            if resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                if app.nav_tab != tab {
                                    app.nav_tab = tab;
                                    app.nav_tab_changed_at = Instant::now();
                                    app.hero_idx = 0;
                                    app.hero_prev_idx = None;
                                    app.hero_switched_at = Instant::now();
                                    app.hero_last_auto_at = Instant::now();
                                }
                                app.search_query.clear();
                                app.search_results.clear();
                            }
                            ui.add_space(20.0);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if cinema_button(
                                ui,
                                "home_settings_btn",
                                Some(Icon::Settings),
                                "Settings",
                                false,
                                Vec2::new(108.0, 34.0),
                            )
                            .clicked()
                            {
                                app.open_settings();
                            }

                            ui.add_space(12.0);

                            // Responsive Search Bar with Icon::Search + clickable Icon::Close clear button
                            let search_w = (full_rect.width() * 0.20).clamp(185.0, 270.0);
                            let (sbox_rect, _) = ui.allocate_exact_size(
                                Vec2::new(search_w, 34.0),
                                egui::Sense::hover(),
                            );
                            let has_query = !app.search_query.is_empty();
                            ui.painter().rect_filled(
                                sbox_rect,
                                CornerRadius::same(Radius::CONTROL),
                                Color32::from_rgba_unmultiplied(24, 24, 30, 224),
                            );
                            ui.painter().rect_stroke(
                                sbox_rect,
                                CornerRadius::same(Radius::CONTROL),
                                Stroke::new(1.0_f32, Palette::BORDER),
                                egui::StrokeKind::Inside,
                            );

                            let search_ic_rect = Rect::from_center_size(
                                Pos2::new(sbox_rect.left() + 17.0, sbox_rect.center().y),
                                Vec2::splat(14.0),
                            );
                            paint_icon(ui.painter(), search_ic_rect, Icon::Search, Palette::INK_MUTED);

                            let right_pad = if has_query { 30.0 } else { 10.0 };
                            let edit_rect = Rect::from_min_max(
                                Pos2::new(sbox_rect.left() + 30.0, sbox_rect.top() + 3.0),
                                Pos2::new(sbox_rect.right() - right_pad, sbox_rect.bottom() - 3.0),
                            );
                            let mut edit_ui = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect));
                            let search_resp = edit_ui.add_sized(
                                edit_rect.size(),
                                egui::TextEdit::singleline(&mut app.search_query)
                                    .frame(false)
                                    .hint_text("Titles, people, genres  (/)")
                                    .font(font_regular(13.5))
                                    .vertical_align(egui::Align::Center),
                            );
                            if app.focus_search {
                                search_resp.request_focus();
                                app.focus_search = false;
                            }
                            if search_resp.changed() {
                                app.last_search_edit = Some(Instant::now());
                            }

                            if has_query {
                                let clear_id = egui::Id::new("home_search_clear");
                                let clear_rect = Rect::from_center_size(
                                    Pos2::new(sbox_rect.right() - 15.0, sbox_rect.center().y),
                                    Vec2::splat(20.0),
                                );
                                let clear_resp = ui.interact(
                                    clear_rect,
                                    clear_id,
                                    egui::Sense::click(),
                                );
                                let c_hover = animate_exp_bool(ctx, clear_id.with("h"), clear_resp.hovered(), 18.0, 14.0, dt);
                                let c_press = animate_exp_bool(ctx, clear_id.with("p"), clear_resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
                                let c_scale = 1.0 - 0.03 * c_press;
                                if clear_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                paint_icon(
                                    ui.painter(),
                                    Rect::from_center_size(clear_rect.center(), Vec2::splat(11.0 * c_scale)),
                                    Icon::Close,
                                    lerp_color(Palette::INK_MUTED, Palette::INK, c_hover),
                                );
                                if clear_resp.clicked() {
                                    app.search_query.clear();
                                    app.search_results.clear();
                                    app.searching = false;
                                    app.last_search_edit = None;
                                    app.last_sent_search.clear();
                                }
                            }
                        });
                    });
                },
            );

            // Spring-sliding #E50914 2.5px underline under active nav tab (critically damped ζ = 1.0)
            if let Some(trect) = active_tab_rect {
                if !app.nav_indicator_init {
                    app.nav_indicator_x.value = trect.left();
                    app.nav_indicator_x.target = trect.left();
                    app.nav_indicator_w.value = trect.width();
                    app.nav_indicator_w.target = trect.width();
                    app.nav_indicator_init = true;
                } else {
                    app.nav_indicator_x.target = trect.left();
                    app.nav_indicator_w.target = trect.width();
                    let reduced = is_reduced_motion(ctx);
                    let m1 = app.nav_indicator_x.step_with_motion(dt, reduced);
                    let m2 = app.nav_indicator_w.step_with_motion(dt, reduced);
                    if m1 || m2 {
                        ctx.request_repaint();
                    }
                }
                let ind_rect = Rect::from_min_size(
                    Pos2::new(app.nav_indicator_x.value, nav_rect.bottom() - 4.0),
                    Vec2::new(app.nav_indicator_w.value.max(12.0), 2.5),
                );
                ui.painter()
                    .rect_filled(ind_rect, CornerRadius::same(2), Palette::ACCENT);
            }
        });
}

fn collect_hero_pool(feed: &HomeFeed, tab: NavTab) -> Vec<MediaItem> {
    let mut out: Vec<MediaItem> = Vec::new();
    let lists: Vec<&[MediaItem]> = match tab {
        NavTab::Movies => vec![&feed.trending_movies, &feed.now_playing, &feed.top_rated_movies],
        NavTab::Tv => vec![&feed.trending_tv, &feed.top_rated_tv],
        _ => vec![
            &feed.featured,
            &feed.trending_all,
            &feed.trending_movies,
            &feed.trending_tv,
            &feed.now_playing,
        ],
    };
    for list in lists {
        for item in list {
            if out.len() >= 12 {
                return out;
            }
            if item.backdrop_url.is_some()
                && !item.overview.trim().is_empty()
                && !out
                    .iter()
                    .any(|x| x.id == item.id && x.media_type == item.media_type)
            {
                out.push(item.clone());
            }
        }
    }
    if out.is_empty()
        && let Some(h) = feed.hero.clone() {
            out.push(h);
        }
    out
}

fn render_hero_banner(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    pool: &[MediaItem],
    width: f32,
    dt: f32,
) {
    let ctx = ui.ctx().clone();
    let count = pool.len();
    if count == 0 {
        return;
    }
    let idx = app.hero_idx % count;
    app.hero_idx = idx;
    let hero = &pool[idx];

    let hero_h = (ctx.screen_rect().height() * 0.66).clamp(480.0, 660.0);
    let (rect, hero_resp) = ui.allocate_exact_size(Vec2::new(width, hero_h), egui::Sense::hover());
    let hero_hovered = hero_resp.hovered()
        || ctx
            .input(|i| i.pointer.hover_pos())
            .map(|p| rect.contains(p))
            .unwrap_or(false);

    // Pre-warm next slide backdrop so stepping forward is instant
    if count > 1 {
        let next_idx = (idx + 1) % count;
        if let Some(next_url) = pool[next_idx].backdrop_url.as_deref() {
            let _ = app.images.get_or_load(&ctx, next_url);
        }
    }

    // Smooth auto-rotation every 8 seconds when not hovered & near top of page
    // Schedule a single wake-up at the exact 8.0s mark instead of 4 Hz polling (keeps idle CPU < 2%).
    let mut jump_to: Option<usize> = None;
    if count > 1 && !hero_hovered && app.home_scroll_y < 120.0 && !app.settings_open {
        let elapsed = app.hero_last_auto_at.elapsed().as_secs_f32();
        if elapsed >= 8.0 {
            jump_to = Some((idx + 1) % count);
        } else {
            let remaining = (8.0 - elapsed).max(0.05);
            ctx.request_repaint_after(std::time::Duration::from_secs_f32(remaining));
        }
    }

    // Crossfade transition factor (0.45s ease-out, capped <= 150ms under reduced motion)
    let hero_fade_dur = fade_duration(0.28, is_reduced_motion(&ctx));
    let trans_t = (app.hero_switched_at.elapsed().as_secs_f32() / hero_fade_dur).clamp(0.0, 1.0);
    let trans_e = ease_out_quint(trans_t);
    if trans_t < 1.0 {
        ctx.request_repaint();
    }

    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Palette::SURFACE);

    // Paint previous slide underneath during crossfade
    if trans_t < 1.0
        && let Some(prev_i) = app.hero_prev_idx.filter(|&p| p < count && p != idx)
            && let Some(prev_url) = pool[prev_i].backdrop_url.as_deref()
                && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, prev_url) {
                    let uv = cover_uv(size, rect.size());
                    painter.image(tex, rect, uv, with_alpha(Color32::WHITE, alpha));
                }

    if let Some(url) = hero.backdrop_url.as_deref()
        && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
            let uv = cover_uv(size, rect.size());
            painter.image(tex, rect, uv, with_alpha(Color32::WHITE, alpha * trans_e));
        }

    // 120px top vertical vignette for crisp navbar legibility
    let top_vignette = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 120.0));
    paint_vertical_gradient(
        &painter,
        top_vignette,
        Color32::from_rgba_unmultiplied(10, 10, 13, 185),
        Color32::from_rgba_unmultiplied(10, 10, 13, 0),
        16,
    );

    let left_vignette = Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.68, rect.height()));
    paint_horizontal_gradient(
        &painter,
        left_vignette,
        Color32::from_rgba_unmultiplied(10, 10, 13, 242),
        Color32::from_rgba_unmultiplied(10, 10, 13, 0),
        26,
    );

    let bottom_fade = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - rect.height() * 0.52),
        rect.max,
    );
    paint_vertical_gradient(
        &painter,
        bottom_fade,
        Color32::from_rgba_unmultiplied(10, 10, 13, 0),
        Palette::CANVAS,
        26,
    );

    // Generous non-clipping content rect clamped safely below navbar & clear of left carousel arrow
    let content_left = rect.left() + GUTTER_X + if count > 1 { 20.0 } else { 0.0 };
    let content_top = (rect.bottom() - 340.0).max(rect.top() + 84.0) + (1.0 - trans_e) * 6.0;
    let content_rect = Rect::from_min_max(
        Pos2::new(content_left, content_top),
        Pos2::new((content_left + 620.0).min(rect.right() - GUTTER_X - 48.0), rect.bottom() - 28.0),
    );

    let mut open_play = false;
    let mut open_info = false;

    {
        let mut hero_ui = ui.new_child(egui::UiBuilder::new().max_rect(content_rect));
        hero_ui.set_opacity(trans_e);
        hero_ui.vertical(|ui| {
            let kind = if hero.media_type == "tv" { "V  SERIES" } else { "V  FILM" };
            ui.label(
                egui::RichText::new(kind)
                    .font(font_bold(12.0))
                    .color(Palette::ACCENT)
                    .extra_letter_spacing(2.8),
            );
            ui.add_space(4.0);

            ui.label(
                egui::RichText::new(&hero.title)
                    .font(font_bold(44.0))
                    .color(Palette::INK)
                    .extra_letter_spacing(-0.8),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let match_pct = ((hero.rating * 10.0).round() as u32).clamp(60, 99);
                ui.label(
                    egui::RichText::new(format!("{match_pct}% Match"))
                        .font(font_bold(14.0))
                        .color(Palette::EMERALD),
                );
                if let Some(year) = hero.year.as_deref() {
                    ui.label(
                        egui::RichText::new(year)
                            .font(font_regular(14.0))
                            .color(Palette::INK_SECONDARY),
                    );
                }
                let b_sz = measure_badge(ui.painter(), "4K HDR");
                let (brect, _) = ui.allocate_exact_size(b_sz, egui::Sense::hover());
                paint_badge(
                    ui.painter(),
                    Pos2::new(brect.left(), brect.center().y - b_sz.y * 0.5),
                    "4K HDR",
                    Palette::INK,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                    Some(Palette::BORDER_HOVER),
                );
            });

            ui.add_space(10.0);
            let overview = truncate_chars(&hero.overview, 210);
            ui.label(
                egui::RichText::new(overview)
                    .font(font_regular(15.0))
                    .color(Color32::from_rgb(220, 220, 228)),
            );

            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if cinema_button(
                    ui,
                    "hero_play",
                    Some(Icon::Play),
                    "Play",
                    true,
                    Vec2::new(140.0, 46.0),
                )
                .clicked()
                {
                    open_play = true;
                }
                if cinema_button(
                    ui,
                    "hero_info",
                    Some(Icon::Info),
                    "More Info",
                    false,
                    Vec2::new(158.0, 46.0),
                )
                .clicked()
                {
                    open_info = true;
                }
            });
        });
    }

    // Carousel Controls: Left / Right glass chevron buttons + clickable pill indicators
    if count > 1 {
        let arrow_y = rect.center().y + 18.0;
        let btn_size = Vec2::splat(40.0);
        let prev_rect = Rect::from_center_size(Pos2::new(rect.left() + 28.0, arrow_y), btn_size);
        let next_rect = Rect::from_center_size(Pos2::new(rect.right() - 28.0, arrow_y), btn_size);

        for (btn_rect, id_str, icon, target_idx) in [
            (prev_rect, "hero_prev_btn", Icon::ChevronLeft, (idx + count - 1) % count),
            (next_rect, "hero_next_btn", Icon::ChevronRight, (idx + 1) % count),
        ] {
            let bid = ui.make_persistent_id(id_str);
            let resp = ui.interact(btn_rect, bid, egui::Sense::click());
            let hov = animate_exp_bool(&ctx, bid.with("h"), resp.hovered(), 18.0, 14.0, dt);
            let prs = animate_exp_bool(&ctx, bid.with("p"), resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
            let scale = 1.0 - 0.05 * prs;
            let r = 20.0 * scale;
            let base_alpha = if hero_hovered { 0.85 } else { 0.45 };
            let bg_a = (base_alpha + 0.15 * hov).clamp(0.0, 1.0);
            painter.circle_filled(
                btn_rect.center(),
                r,
                Color32::from_rgba_unmultiplied(18, 18, 24, (195.0 * bg_a) as u8),
            );
            painter.circle_stroke(
                btn_rect.center(),
                r,
                Stroke::new(
                    1.0_f32,
                    with_alpha(
                        lerp_color(Palette::BORDER, Color32::from_rgba_unmultiplied(255, 255, 255, 160), hov),
                        bg_a,
                    ),
                ),
            );
            paint_icon(
                &painter,
                Rect::from_center_size(btn_rect.center(), Vec2::splat(16.0 * scale)),
                icon,
                with_alpha(Palette::INK, (0.72 + 0.28 * hov) * (0.65 + 0.35 * base_alpha)),
            );
            if resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if resp.clicked() {
                jump_to = Some(target_idx);
            }
        }

        // Bottom-right clickable pill/dot indicators
        let active_w = 22.0_f32;
        let dot_w = 7.0_f32;
        let dot_h = 5.0_f32;
        let dot_gap = 6.0_f32;
        let total_dots_w = active_w + ((count.saturating_sub(1)) as f32) * (dot_w + dot_gap);
        let mut dx = rect.right() - GUTTER_X - total_dots_w;
        let dy = rect.bottom() - 34.0;
        for i in 0..count {
            let is_active = i == idx;
            let w = if is_active { active_w } else { dot_w };
            let pill_rect = Rect::from_min_size(Pos2::new(dx, dy), Vec2::new(w, dot_h));
            let hit_rect = pill_rect.expand2(Vec2::new(2.0, 8.0));
            let did = ui.make_persistent_id(("hero_dot", i));
            let dresp = ui.interact(hit_rect, did, egui::Sense::click());
            let fill = if is_active {
                Palette::INK
            } else if dresp.hovered() {
                Color32::from_rgba_unmultiplied(255, 255, 255, 190)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 76)
            };
            painter.rect_filled(pill_rect, CornerRadius::same(3), fill);
            if dresp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if dresp.clicked() && i != idx {
                jump_to = Some(i);
            }
            dx += w + dot_gap;
        }
    }

    if let Some(next_i) = jump_to {
        app.hero_prev_idx = Some(idx);
        app.hero_idx = next_i % count;
        app.hero_switched_at = Instant::now();
        app.hero_last_auto_at = Instant::now();
        ctx.request_repaint();
    } else if open_play {
        app.open_detail(hero.clone(), true, &ctx);
    } else if open_info {
        app.open_detail(hero.clone(), false, &ctx);
    }
}

/// Netflix 16:9 Continue Watching rail with red progress bar along the bottom edge.
fn render_continue_watching_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    entries: &[HistoryEntry],
    dt: f32,
) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    padded_section(ui, GUTTER_X, |ui, _| {
        ui.label(
            egui::RichText::new("Continue Watching")
                .font(font_bold(19.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(14.0);

    egui::ScrollArea::horizontal()
        .id_salt("rail_continue_watching")
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(GUTTER_X);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                    for entry in entries.iter().take(12) {
                        let id = ui.make_persistent_id(("cw_card", entry.item.id));
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(264.0, 154.0), egui::Sense::click());
                        let hovered = resp.hovered();
                        let pressed = resp.is_pointer_button_down_on();
                        let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 16.0, 13.0, dt);
                        let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);

                        let scale = 1.0 + 0.02 * hover_e - 0.03 * press_e;
                        let draw_rect = Rect::from_center_size(
                            rect.center() + Vec2::new(0.0, -2.0 * hover_e),
                            rect.size() * scale,
                        );

                        if hover_e > 0.02 {
                            paint_elevation_shadow(ui.painter(), draw_rect, Radius::CARD, hover_e * 0.65);
                        }
                        ui.painter().rect_filled(
                            draw_rect,
                            CornerRadius::same(Radius::CARD),
                            Palette::ELEVATED,
                        );
                        let img_url = entry
                            .item
                            .backdrop_url
                            .as_deref()
                            .or(entry.item.poster_url.as_deref());
                        if let Some(url) = img_url
                            && let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, url) {
                                let base_uv = cover_uv(img_size, draw_rect.size());
                                let zoom = 0.02 * hover_e;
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
                                    with_alpha(Color32::WHITE, alpha),
                                );
                            }

                        let painter = ui.painter();
                        let grad = Rect::from_min_max(
                            Pos2::new(draw_rect.left(), draw_rect.bottom() - 68.0),
                            draw_rect.max,
                        );
                        paint_vertical_gradient_rounded(
                            painter,
                            grad,
                            Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                            Color32::from_rgba_unmultiplied(10, 10, 13, 232),
                            12,
                            Radius::CARD,
                        );

                        let subtitle = match (entry.season, entry.episode) {
                            (Some(s), Some(e)) => format!("{}  ·  S{s}:E{e}", entry.item.title),
                            _ => entry.item.title.clone(),
                        };
                        let tg = painter.layout(
                            truncate_chars(&subtitle, 36),
                            font_bold(13.0),
                            Palette::INK,
                            draw_rect.width() - 20.0,
                        );
                        painter.galley(
                            Pos2::new(draw_rect.left() + 10.0, draw_rect.bottom() - 16.0 - tg.size().y),
                            tg,
                            Palette::INK,
                        );

                        // Netflix Red Progress Bar
                        let bar_bg = Rect::from_min_max(
                            Pos2::new(draw_rect.left() + 10.0, draw_rect.bottom() - 8.0),
                            Pos2::new(draw_rect.right() - 10.0, draw_rect.bottom() - 4.0),
                        );
                        painter.rect_filled(
                            bar_bg,
                            CornerRadius::same(2),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 55),
                        );
                        let frac = if entry.duration_secs > 10.0 {
                            (entry.position_secs / entry.duration_secs).clamp(0.05, 0.98) as f32
                        } else {
                            0.12
                        };
                        let bar_fg = Rect::from_min_max(
                            bar_bg.min,
                            Pos2::new(bar_bg.left() + bar_bg.width() * frac, bar_bg.bottom()),
                        );
                        painter.rect_filled(bar_fg, CornerRadius::same(2), Palette::ACCENT);

                        painter.rect_stroke(
                            draw_rect,
                            CornerRadius::same(Radius::CARD),
                            Stroke::new(
                                1.0_f32,
                                lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e),
                            ),
                            egui::StrokeKind::Inside,
                        );

                        if hovered {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            clicked = Some(entry.item.clone());
                        }
                    }
                    });
                    ui.add_space(GUTTER_X);
                });
                ui.add_space(4.0);
            });
        });

    if let Some(item) = clicked {
        app.open_detail(item, false, &ctx);
    }
}

/// Netflix Top 10 numbered rail (`218×230` slot, outlined big rank numbers with zero clipping).
fn render_top10_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    title: &str,
    items: &[MediaItem],
    dt: f32,
) {
    if items.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    padded_section(ui, GUTTER_X, |ui, _| {
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(19.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(14.0);

    egui::ScrollArea::horizontal()
        .id_salt(format!("top10_{title}"))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(GUTTER_X);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                    for (idx, item) in items.iter().take(10).enumerate() {
                        let rank = idx + 1;
                        let (slot_rect, _) =
                            ui.allocate_exact_size(Vec2::new(218.0, 230.0), egui::Sense::hover());

                        // Outlined big rank numeral (subtle crisp outline + deep obsidian interior, no clipping)
                        let num_text = format!("{rank}");
                        let font_sz = if rank == 10 { 74.0 } else { 96.0 };
                        let outline_col = Color32::from_rgb(84, 84, 96);
                        let fill_col = Color32::from_rgb(18, 18, 22);
                        let num_g_measure = ui.painter().layout_no_wrap(
                            num_text.clone(),
                            font_bold(font_sz),
                            outline_col,
                        );
                        let num_pos = Pos2::new(
                            slot_rect.left() + if rank == 10 { 0.0 } else { 8.0 },
                            slot_rect.bottom() - num_g_measure.size().y + 4.0,
                        );
                        for (ox, oy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5)] {
                            let g = ui.painter().layout_no_wrap(
                                num_text.clone(),
                                font_bold(font_sz),
                                outline_col,
                            );
                            ui.painter().galley(num_pos + Vec2::new(ox, oy), g, outline_col);
                        }
                        let fill_g = ui.painter().layout_no_wrap(num_text, font_bold(font_sz), fill_col);
                        ui.painter().galley(num_pos, fill_g, fill_col);

                        let poster_rect = Rect::from_min_size(
                            Pos2::new(slot_rect.left() + 68.0, slot_rect.top() + 4.0),
                            Vec2::new(148.0, 222.0),
                        );
                        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(poster_rect));
                        if poster_card(
                            app,
                            &mut child_ui,
                            item,
                            &format!("top10_{title}_{}", item.id),
                            poster_rect.size(),
                            idx,
                            dt,
                        ) {
                            clicked = Some(item.clone());
                        }
                    }
                    });
                    ui.add_space(GUTTER_X);
                });
                ui.add_space(4.0);
            });
        });

    if let Some(item) = clicked {
        app.open_detail(item, false, &ctx);
    }
}

fn render_media_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    title: &str,
    items: &[MediaItem],
    dt: f32,
) {
    if items.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let layout = LayoutScale::for_viewport(ctx.screen_rect().width());
    let mut clicked_item: Option<(MediaItem, Rect)> = None;

    padded_section(ui, layout.gutter_x, |ui, _| {
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(layout.section_title_size))
                .color(Palette::INK),
        );
    });
    ui.add_space(16.0);

    egui::ScrollArea::horizontal()
        .id_salt(format!("rail_{title}"))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(layout.gutter_x);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = layout.rail_gap;
                        for (idx, item) in items.iter().take(18).enumerate() {
                            if let Some(card_rect) = poster_card_with_rect(
                                app,
                                ui,
                                item,
                                &format!("{title}_{}", item.id),
                                layout.poster_size,
                                idx,
                                dt,
                            ) {
                                clicked_item = Some((item.clone(), card_rect));
                            }
                        }
                    });
                    ui.add_space(layout.gutter_x);
                });
                ui.add_space(4.0);
            });
        });

    if let Some((item, rect)) = clicked_item {
        app.open_detail_from_rect(item, false, Some(rect), &ctx);
    }
}

fn render_search_results(app: &mut VelvetApp, ui: &mut egui::Ui, dt: f32) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    padded_section(ui, GUTTER_X, |ui, _| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(
                egui::RichText::new(format!("Results for \"{}\"", app.search_query.trim()))
                    .font(font_bold(22.0))
                    .color(Palette::INK),
            );
            if app.searching {
                let (srect, _) = ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                paint_spinner(
                    ui.painter(),
                    srect.center(),
                    8.5,
                    2.2_f32,
                    Palette::ACCENT,
                    ctx.input(|i| i.time),
                );
                ctx.request_repaint();
            }
        });
    });
    ui.add_space(18.0);

    let results = app.search_results.clone();
    if results.is_empty() && !app.searching {
        padded_section(ui, GUTTER_X, |ui, _| {
            ui.label(
                egui::RichText::new("No matching titles found.")
                    .font(font_regular(14.5))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    render_poster_grid(app, ui, "search", &results, &mut clicked, dt);
    if let Some(item) = clicked {
        app.open_detail(item, false, &ctx);
    }
}

fn render_my_list_grid(app: &mut VelvetApp, ui: &mut egui::Ui, dt: f32) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    padded_section(ui, GUTTER_X, |ui, _| {
        ui.label(
            egui::RichText::new("My List")
                .font(font_bold(24.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(18.0);

    let list = app.store.watchlist.clone();
    if list.is_empty() {
        padded_section(ui, GUTTER_X, |ui, _| {
            ui.label(
                egui::RichText::new("Titles you add to My List will appear here.")
                    .font(font_regular(14.5))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    render_poster_grid(app, ui, "mylist", &list, &mut clicked, dt);
    if let Some(item) = clicked {
        app.open_detail(item, false, &ctx);
    }
}

pub fn render_poster_grid(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    salt: &str,
    items: &[MediaItem],
    clicked: &mut Option<MediaItem>,
    dt: f32,
) {
    padded_section(ui, GUTTER_X, |ui, avail_w| {
        let min_card_w = 172.0_f32;
        let gap = 16.0_f32;
        let cols = ((avail_w + gap) / (min_card_w + gap)).floor().max(2.0) as usize;
        let card_w = (avail_w - gap * (cols as f32 - 1.0)) / cols as f32;

        for (row_idx, chunk) in items.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (col_idx, item) in chunk.iter().enumerate() {
                    if poster_card(
                        app,
                        ui,
                        item,
                        &format!("{salt}_{row_idx}_{}", item.id),
                        Vec2::new(card_w, card_w * 1.5),
                        row_idx * cols + col_idx,
                        dt,
                    ) {
                        *clicked = Some(item.clone());
                    }
                }
            });
            ui.add_space(18.0);
        }
    });
}

pub fn poster_card(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    item: &MediaItem,
    id_salt: &str,
    size: Vec2,
    stagger_idx: usize,
    dt: f32,
) -> bool {
    poster_card_with_rect(app, ui, item, id_salt, size, stagger_idx, dt).is_some()
}

pub fn poster_card_with_rect(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    item: &MediaItem,
    id_salt: &str,
    size: Vec2,
    stagger_idx: usize,
    dt: f32,
) -> Option<Rect> {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(id_salt);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    // Staggered entrance on tab switch (35ms/item, capped at 8 items; pure <=150ms fade under reduced motion)
    let tab_elapsed = app.nav_tab_changed_at.elapsed().as_secs_f32();
    let enter_dur = fade_duration(0.24, reduced);
    let enter_p = if reduced {
        crate::motion::progress(tab_elapsed, enter_dur)
    } else {
        stagger_progress(tab_elapsed, stagger_idx, 0.035, enter_dur)
    };
    if enter_p < 1.0 {
        ctx.request_repaint();
    }
    let enter_e = ease_out_quint(enter_p);
    let enter_y = if reduced { 0.0 } else { (1.0 - enter_e) * 10.0 };

    // Critically damped spring hover (spring-snappy ζ = 1.0) + exp_decay press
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

    let poster_loaded = if let Some(url) = item.poster_url.as_deref() {
        if let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, url) {
            if alpha < 0.99 {
                paint_skeleton_rect(ui, draw_rect, Radius::CARD);
            }
            let base_uv = cover_uv(img_size, draw_rect.size());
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
            true
        } else {
            paint_skeleton_rect(ui, draw_rect, Radius::CARD);
            false
        }
    } else {
        ui.painter().rect_filled(
            draw_rect,
            CornerRadius::same(Radius::CARD),
            with_alpha(Palette::ELEVATED, enter_e),
        );
        false
    };
    let _ = poster_loaded;

    let painter = ui.painter();
    if h_clamped > 0.02 {
        let foot = Rect::from_min_max(
            Pos2::new(draw_rect.left(), draw_rect.bottom() - 74.0),
            draw_rect.max,
        );
        paint_vertical_gradient_rounded(
            painter,
            foot,
            Color32::from_rgba_unmultiplied(10, 10, 13, 0),
            Color32::from_rgba_unmultiplied(10, 10, 13, (232.0 * h_clamped * enter_e) as u8),
            12,
            Radius::CARD,
        );
        let title_galley = painter.layout(
            truncate_chars(&item.title, 34),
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

    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(
            1.0_f32 + 0.5 * h_clamped,
            with_alpha(lerp_color(Palette::BORDER, Palette::BORDER_HOVER, h_clamped), enter_e),
        ),
        egui::StrokeKind::Inside,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked().then_some(draw_rect)
}