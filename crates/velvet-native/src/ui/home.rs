use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::MediaItem;

use crate::app::{NavTab, VelvetApp};
use crate::images::cover_uv;
use crate::theme::{
    Palette, cinema_button, font_bold, font_regular, lerp_color, paint_badge,
    paint_horizontal_gradient, paint_vertical_gradient, with_alpha,
};

pub fn render_home(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();

    // Scrollable main cinema body
    egui::ScrollArea::vertical()
        .id_salt("home_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // Reserve top navbar space if searching or on filtered tab; on Home hero bleeds under nav
            let is_searching = !app.search_query.trim().is_empty();

            if is_searching {
                ui.add_space(78.0);
                render_search_results(app, ui);
            } else if app.nav_tab == NavTab::MyList {
                ui.add_space(86.0);
                render_my_list_grid(app, ui);
            } else if app.loading_home && app.home_feed.is_none() {
                ui.add_space(160.0);
                ui.vertical_centered(|ui| {
                    ui.spinner();
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("Loading Velvet...")
                            .font(font_regular(15.0))
                            .color(Palette::INK_SECONDARY),
                    );
                });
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
                let hero_item = match app.nav_tab {
                    NavTab::Movies => feed.trending_movies.first().cloned().or(feed.hero.clone()),
                    NavTab::Tv => feed.trending_tv.first().cloned().or(feed.hero.clone()),
                    _ => feed.hero.clone().or_else(|| feed.trending_all.first().cloned()),
                };

                if let Some(hero) = hero_item {
                    render_hero_banner(app, ui, &hero, full_rect.width());
                }

                ui.add_space(20.0);

                if !app.store.history.is_empty() && app.nav_tab == NavTab::Home {
                    let history_items: Vec<MediaItem> =
                        app.store.history.iter().map(|h| h.item.clone()).collect();
                    render_media_rail(app, ui, "Continue Watching", &history_items);
                }

                match app.nav_tab {
                    NavTab::Home => {
                        render_media_rail(app, ui, "Trending Now", &feed.trending_all);
                        render_media_rail(app, ui, "Popular Movies", &feed.trending_movies);
                        render_media_rail(app, ui, "Popular TV Shows", &feed.trending_tv);
                        render_media_rail(app, ui, "Top Rated Cinema", &feed.top_rated_movies);
                        render_media_rail(app, ui, "Acclaimed Series", &feed.top_rated_tv);
                        render_media_rail(app, ui, "In Theaters", &feed.now_playing);
                    }
                    NavTab::Movies => {
                        render_media_rail(app, ui, "Trending Movies", &feed.trending_movies);
                        render_media_rail(app, ui, "Top Rated Movies", &feed.top_rated_movies);
                        render_media_rail(app, ui, "In Theaters Now", &feed.now_playing);
                    }
                    NavTab::Tv => {
                        render_media_rail(app, ui, "Trending Series", &feed.trending_tv);
                        render_media_rail(app, ui, "Top Rated Series", &feed.top_rated_tv);
                    }
                    NavTab::MyList => {}
                }

                ui.add_space(48.0);
            }
        });

    // Floating translucent cinema top navbar pinned over hero
    render_top_navbar(app, &ctx, full_rect);
}

fn render_top_navbar(app: &mut VelvetApp, ctx: &egui::Context, full_rect: Rect) {
    let nav_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 64.0));
    egui::Area::new(egui::Id::new("velvet_top_nav"))
        .fixed_pos(nav_rect.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let painter = ui.painter();
            paint_vertical_gradient(
                painter,
                nav_rect,
                Color32::from_rgba_unmultiplied(10, 10, 13, 232),
                Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                12,
            );

            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(nav_rect.shrink2(Vec2::new(40.0, 12.0))),
                |ui| {
                    ui.horizontal_centered(|ui| {
                        // Brand wordmark — crisp Netflix-inspired red accent
                        if ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new("VELVET")
                                        .font(font_bold(22.0))
                                        .color(Palette::ACCENT)
                                        .extra_letter_spacing(2.2),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            app.nav_tab = NavTab::Home;
                            app.search_query.clear();
                            app.search_results.clear();
                        }

                        ui.add_space(28.0);

                        for (tab, label) in [
                            (NavTab::Home, "Home"),
                            (NavTab::Movies, "Movies"),
                            (NavTab::Tv, "TV Shows"),
                            (NavTab::MyList, "My List"),
                        ] {
                            let active = app.nav_tab == tab && app.search_query.trim().is_empty();
                            let resp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new(label)
                                        .font(if active { font_bold(14.0) } else { font_regular(14.0) })
                                        .color(if active { Palette::INK } else { Palette::INK_SECONDARY }),
                                )
                                .sense(egui::Sense::click()),
                            );
                            if resp.hovered() {
                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                app.nav_tab = tab;
                                app.search_query.clear();
                                app.search_results.clear();
                            }
                            ui.add_space(18.0);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let search_resp = ui.add_sized(
                                Vec2::new(260.0, 34.0),
                                egui::TextEdit::singleline(&mut app.search_query)
                                    .hint_text("Search movies & shows  (/)")
                                    .font(font_regular(13.5))
                                    .margin(egui::Margin::symmetric(12, 7)),
                            );
                            if app.focus_search {
                                search_resp.request_focus();
                                app.focus_search = false;
                            }
                            if search_resp.changed() {
                                app.last_search_edit = Some(std::time::Instant::now());
                            }
                        });
                    });
                },
            );
        });
}

fn render_hero_banner(app: &mut VelvetApp, ui: &mut egui::Ui, hero: &MediaItem, width: f32) {
    let ctx = ui.ctx().clone();
    let hero_h = (ctx.screen_rect().height() * 0.62).clamp(440.0, 620.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, hero_h), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 0.0, Palette::SURFACE);

    if let Some(url) = hero.backdrop_url.as_deref() {
        if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
            let uv = cover_uv(size, rect.size());
            painter.image(tex, rect, uv, with_alpha(Color32::WHITE, alpha));
        }
    }

    // Left-to-right cinema vignette for crisp text contrast
    let left_vignette = Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.68, rect.height()));
    paint_horizontal_gradient(
        &painter,
        left_vignette,
        Color32::from_rgba_unmultiplied(10, 10, 13, 240),
        Color32::from_rgba_unmultiplied(10, 10, 13, 0),
        24,
    );

    // Bottom fade melting seamlessly into #0A0A0D canvas
    let bottom_fade = Rect::from_min_max(
        Pos2::new(rect.left(), rect.bottom() - rect.height() * 0.50),
        rect.max,
    );
    paint_vertical_gradient(
        &painter,
        bottom_fade,
        Color32::from_rgba_unmultiplied(10, 10, 13, 0),
        Palette::CANVAS,
        24,
    );

    // Editorial Hero Content (left-aligned, Netflix hierarchy)
    let content_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 48.0, rect.bottom() - 280.0),
        Pos2::new((rect.left() + 640.0).min(rect.right() - 48.0), rect.bottom() - 32.0),
    );

    let mut open_play = false;
    let mut open_info = false;

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(content_rect), |ui| {
        ui.vertical(|ui| {
            // Subtle category kicker
            let kind = if hero.media_type == "tv" { "SERIES" } else { "FILM" };
            ui.label(
                egui::RichText::new(kind)
                    .font(font_bold(11.5))
                    .color(Palette::ACCENT)
                    .extra_letter_spacing(2.4),
            );
            ui.add_space(4.0);

            ui.label(
                egui::RichText::new(&hero.title)
                    .font(font_bold(42.0))
                    .color(Palette::INK),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let match_pct = ((hero.rating * 10.0).round() as u32).clamp(60, 99);
                ui.label(
                    egui::RichText::new(format!("{match_pct}% Match"))
                        .font(font_bold(13.5))
                        .color(Palette::EMERALD),
                );
                if let Some(year) = hero.year.as_deref() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(year)
                            .font(font_regular(13.5))
                            .color(Palette::INK_SECONDARY),
                    );
                }
                ui.add_space(8.0);
                let badge_pos = ui.cursor().min;
                let w = paint_badge(
                    ui.painter(),
                    badge_pos,
                    "4K HDR",
                    Palette::INK,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                    Some(Palette::BORDER_HOVER),
                );
                ui.allocate_space(Vec2::new(w, 20.0));
            });

            ui.add_space(10.0);
            let mut overview = hero.overview.clone();
            if overview.len() > 210 {
                overview.truncate(207);
                overview.push_str("...");
            }
            ui.label(
                egui::RichText::new(overview)
                    .font(font_regular(14.5))
                    .color(Color32::from_rgb(212, 212, 220)),
            );

            ui.add_space(20.0);
            ui.horizontal(|ui| {
                if cinema_button(ui, "hero_play", "▶   Play", true, Vec2::new(136.0, 44.0)).clicked() {
                    open_play = true;
                }
                ui.add_space(12.0);
                if cinema_button(ui, "hero_info", "More Info", false, Vec2::new(146.0, 44.0)).clicked() {
                    open_info = true;
                }
            });
        });
    });

    if open_play {
        app.open_detail(hero.clone(), true, &ctx);
    } else if open_info {
        app.open_detail(hero.clone(), false, &ctx);
    }
}

fn render_media_rail(app: &mut VelvetApp, ui: &mut egui::Ui, title: &str, items: &[MediaItem]) {
    if items.is_empty() {
        return;
    }
    let ctx = ui.ctx().clone();
    let mut clicked_item: Option<MediaItem> = None;

    ui.add_space(16.0);
    ui.horizontal(|ui| {
        ui.add_space(48.0);
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(18.5))
                .color(Palette::INK),
        );
    });
    ui.add_space(10.0);

    egui::ScrollArea::horizontal()
        .id_salt(format!("rail_{title}"))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(48.0);
                for item in items.iter().take(18) {
                    if poster_card(app, ui, item, &format!("{title}_{}", item.id), Vec2::new(164.0, 246.0)) {
                        clicked_item = Some(item.clone());
                    }
                    ui.add_space(14.0);
                }
                ui.add_space(34.0);
            });
        });

    if let Some(item) = clicked_item {
        app.open_detail(item, false, &ctx);
    }
}

fn render_search_results(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    ui.horizontal(|ui| {
        ui.add_space(48.0);
        ui.label(
            egui::RichText::new(format!("Results for \"{}\"", app.search_query.trim()))
                .font(font_bold(22.0))
                .color(Palette::INK),
        );
        if app.searching {
            ui.add_space(12.0);
            ui.spinner();
        }
    });
    ui.add_space(18.0);

    let results = app.search_results.clone();
    if results.is_empty() && !app.searching {
        ui.horizontal(|ui| {
            ui.add_space(48.0);
            ui.label(
                egui::RichText::new("No matching titles found.")
                    .font(font_regular(14.5))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    render_poster_grid(app, ui, "search", &results, &mut clicked);
    if let Some(item) = clicked {
        app.open_detail(item, false, &ctx);
    }
}

fn render_my_list_grid(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let mut clicked: Option<MediaItem> = None;

    ui.horizontal(|ui| {
        ui.add_space(48.0);
        ui.label(
            egui::RichText::new("My List")
                .font(font_bold(24.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(18.0);

    let list = app.store.watchlist.clone();
    if list.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(48.0);
            ui.label(
                egui::RichText::new("Titles you add to My List will appear here.")
                    .font(font_regular(14.5))
                    .color(Palette::INK_SECONDARY),
            );
        });
        return;
    }

    render_poster_grid(app, ui, "mylist", &list, &mut clicked);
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
) {
    let avail_w = (ui.available_width() - 96.0).max(320.0);
    let card_w = 172.0;
    let gap = 16.0;
    let cols = ((avail_w + gap) / (card_w + gap)).floor().max(2.0) as usize;

    for (row_idx, chunk) in items.chunks(cols).enumerate() {
        ui.horizontal(|ui| {
            ui.add_space(48.0);
            for item in chunk {
                if poster_card(
                    app,
                    ui,
                    item,
                    &format!("{salt}_{row_idx}_{}", item.id),
                    Vec2::new(card_w, card_w * 1.5),
                ) {
                    *clicked = Some(item.clone());
                }
                ui.add_space(gap);
            }
        });
        ui.add_space(18.0);
    }
}

/// Clean Netflix-grade poster card: smooth image zoom inside rounded clip rect, crisp border on hover, zero tilt.
pub fn poster_card(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    item: &MediaItem,
    id_salt: &str,
    size: Vec2,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    let hover_t = ctx.animate_bool_with_time(id.with("h"), hovered, 0.17);
    let press_t = ctx.animate_bool_with_time(id.with("p"), pressed, 0.10);

    let scale = 1.0 - 0.025 * press_t;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let painter = ui.painter();

    painter.rect_filled(draw_rect, CornerRadius::same(8), Palette::ELEVATED);

    if let Some(url) = item.poster_url.as_deref() {
        if let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, url) {
            // Subtle 1.0 -> 1.045 zoom inside clip rect via UV inset (zero overflow, GPU fast)
            let base_uv = cover_uv(img_size, draw_rect.size());
            let zoom = 0.022 * hover_t;
            let uv = Rect::from_min_max(
                Pos2::new(base_uv.min.x + zoom, base_uv.min.y + zoom),
                Pos2::new(base_uv.max.x - zoom, base_uv.max.y - zoom),
            );
            let mesh_rect = draw_rect;
            painter.image(tex, mesh_rect, uv, with_alpha(Color32::WHITE, alpha));
        }
    }

    // Subtle bottom hover caption overlay
    if hover_t > 0.02 {
        let foot = Rect::from_min_max(
            Pos2::new(draw_rect.left(), draw_rect.bottom() - 74.0),
            draw_rect.max,
        );
        paint_vertical_gradient(
            painter,
            foot,
            Color32::from_rgba_unmultiplied(10, 10, 13, 0),
            Color32::from_rgba_unmultiplied(10, 10, 13, (230.0 * hover_t) as u8),
            10,
        );
        let title_galley = painter.layout(
            item.title.clone(),
            font_bold(13.0),
            with_alpha(Palette::INK, hover_t),
            draw_rect.width() - 18.0,
        );
        painter.galley(
            Pos2::new(draw_rect.left() + 9.0, draw_rect.bottom() - 28.0 - title_galley.size().y * 0.5),
            title_galley,
            with_alpha(Palette::INK, hover_t),
        );
    }

    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0 + 0.5 * hover_t,
            lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_t),
        ),
        egui::StrokeKind::Inside,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}