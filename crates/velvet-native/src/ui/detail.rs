use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::{EpisodeItem, MediaItem, StreamSource};

use crate::app::{Screen, StreamFilter, VelvetApp};
use crate::images::cover_uv;
use crate::motion::{ease_out_quint, progress};
use crate::theme::{
    Palette, cinema_button, font_bold, font_regular, lerp_color, paint_badge,
    paint_horizontal_gradient, paint_vertical_gradient, with_alpha,
};
use crate::ui::home::render_poster_grid;

pub fn render_detail(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();

    let Some(detail_state_snapshot) = app.detail.as_ref().map(|d| {
        (
            d.stub.clone(),
            d.detail.clone(),
            d.loading,
            d.selected_season,
            d.episodes.clone(),
            d.loading_episodes,
            d.selected_episode.clone(),
            d.streams.clone(),
            d.loading_streams,
            d.filter,
            d.entered_at,
        )
    }) else {
        app.screen = Screen::Home;
        return;
    };

    let (
        stub,
        detail_opt,
        _loading,
        selected_season,
        episodes,
        loading_episodes,
        selected_episode,
        streams,
        loading_streams,
        filter,
        entered_at,
    ) = detail_state_snapshot;

    // Smooth 190ms ease-out entrance (opacity 0 -> 1, subtle vertical settle; never scale(0))
    let enter_p = progress(entered_at.elapsed().as_secs_f32(), 0.19);
    if enter_p < 1.0 {
        ctx.request_repaint();
    }
    let enter_e = ease_out_quint(enter_p);
    let enter_offset_y = (1.0 - enter_e) * 14.0;

    let mut action_back = false;
    let mut action_play_best = false;
    let mut action_toggle_list = false;
    let mut action_play_source: Option<StreamSource> = None;
    let mut action_change_season: Option<u32> = None;
    let mut action_select_episode: Option<(EpisodeItem, bool)> = None;
    let mut action_change_filter: Option<StreamFilter> = None;
    let mut action_open_rec: Option<MediaItem> = None;

    let in_watchlist = app.store.is_in_watchlist(&stub.media_type, stub.id);

    egui::ScrollArea::vertical()
        .id_salt(format!("detail_scroll_{}", stub.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // =========================================================================
            // 1. NETFLIX-STYLE FULL-BLEED CINEMA HERO (58% viewport height)
            // =========================================================================
            let hero_h = (ctx.screen_rect().height() * 0.58).clamp(430.0, 580.0);
            let (hero_rect, _) =
                ui.allocate_exact_size(Vec2::new(full_rect.width(), hero_h), egui::Sense::hover());
            let painter = ui.painter_at(hero_rect);
            painter.rect_filled(hero_rect, 0.0, Palette::SURFACE);

            let backdrop_url = detail_opt
                .as_ref()
                .and_then(|d| d.backdrop_url.as_deref())
                .or(stub.backdrop_url.as_deref());

            if let Some(url) = backdrop_url {
                if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                    let uv = cover_uv(size, hero_rect.size());
                    painter.image(tex, hero_rect, uv, with_alpha(Color32::WHITE, alpha * enter_e));
                }
            }

            // Left cinema vignette
            let left_vig = Rect::from_min_size(
                hero_rect.min,
                Vec2::new(hero_rect.width() * 0.72, hero_rect.height()),
            );
            paint_horizontal_gradient(
                &painter,
                left_vig,
                Color32::from_rgba_unmultiplied(10, 10, 13, 244),
                Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                28,
            );

            // Bottom melt into #0A0A0D obsidian canvas
            let bottom_vig = Rect::from_min_max(
                Pos2::new(hero_rect.left(), hero_rect.bottom() - hero_rect.height() * 0.56),
                hero_rect.max,
            );
            paint_vertical_gradient(
                &painter,
                bottom_vig,
                Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                Palette::CANVAS,
                28,
            );

            // Editorial Hero Foreground: Left title + CTA | Right Netflix Cast/Genres column
            let pad_x = 52.0;
            let content_top = hero_rect.bottom() - 278.0 + enter_offset_y;
            let left_w = ((hero_rect.width() - pad_x * 2.0) * 0.62).clamp(380.0, 680.0);
            let left_rect = Rect::from_min_max(
                Pos2::new(hero_rect.left() + pad_x, content_top),
                Pos2::new(hero_rect.left() + pad_x + left_w, hero_rect.bottom() - 24.0),
            );

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
                ui.vertical(|ui| {
                    // TMDB Title Logo when available, otherwise bold Display Title
                    let mut painted_logo = false;
                    if let Some(logo_url) = detail_opt.as_ref().and_then(|d| d.logo_url.as_deref()) {
                        if let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, logo_url) {
                            let max_w = 340.0_f32;
                            let max_h = 84.0_f32;
                            let ratio = (max_w / img_size.x).min(max_h / img_size.y).min(1.0);
                            let draw_size = img_size * ratio;
                            let (lrect, _) = ui.allocate_exact_size(draw_size, egui::Sense::hover());
                            ui.painter().image(
                                tex,
                                lrect,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                with_alpha(Color32::WHITE, alpha * enter_e),
                            );
                            painted_logo = true;
                        }
                    }

                    if !painted_logo {
                        let title = detail_opt
                            .as_ref()
                            .map(|d| d.title.as_str())
                            .unwrap_or(&stub.title);
                        ui.label(
                            egui::RichText::new(title)
                                .font(font_bold(42.0))
                                .color(with_alpha(Palette::INK, enter_e)),
                        );
                    }

                    ui.add_space(10.0);

                    // Netflix Metadata Strip: Match %, Year, Runtime, Quality pills
                    let rating = detail_opt.as_ref().map(|d| d.rating).unwrap_or(stub.rating);
                    let year = detail_opt
                        .as_ref()
                        .and_then(|d| d.year.as_deref())
                        .or(stub.year.as_deref());
                    let runtime = detail_opt.as_ref().and_then(|d| d.runtime);
                    let has_4k = streams.iter().any(|s| s.quality == "4K");
                    let has_hdr = streams.iter().any(|s| s.hdr.is_some());

                    ui.horizontal(|ui| {
                        let match_pct = ((rating * 10.0).round() as u32).clamp(60, 99);
                        ui.label(
                            egui::RichText::new(format!("{match_pct}% Match"))
                                .font(font_bold(14.0))
                                .color(Palette::EMERALD),
                        );

                        if let Some(y) = year {
                            ui.add_space(10.0);
                            ui.label(
                                egui::RichText::new(y)
                                    .font(font_regular(14.0))
                                    .color(Palette::INK_SECONDARY),
                            );
                        }

                        if let Some(mins) = runtime.filter(|m| *m > 0) {
                            ui.add_space(10.0);
                            let h = mins / 60;
                            let m = mins % 60;
                            let rt = if h > 0 {
                                format!("{h}h {m}m")
                            } else {
                                format!("{m}m")
                            };
                            ui.label(
                                egui::RichText::new(rt)
                                    .font(font_regular(14.0))
                                    .color(Palette::INK_SECONDARY),
                            );
                        } else if let Some(d) = detail_opt.as_ref() {
                            if !d.seasons.is_empty() {
                                ui.add_space(10.0);
                                let count = d.seasons.iter().filter(|s| s.season_number >= 1).count();
                                let lbl = if count == 1 {
                                    "1 Season".to_owned()
                                } else {
                                    format!("{count} Seasons")
                                };
                                ui.label(
                                    egui::RichText::new(lbl)
                                        .font(font_regular(14.0))
                                        .color(Palette::INK_SECONDARY),
                                );
                            }
                        }

                        ui.add_space(10.0);
                        let p = ui.cursor().min;
                        let w = paint_badge(
                            ui.painter(),
                            p,
                            if has_4k { "4K" } else { "HD" },
                            Palette::INK,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                            Some(Palette::BORDER_HOVER),
                        );
                        ui.allocate_space(Vec2::new(w + 4.0, 20.0));

                        if has_hdr {
                            let p2 = ui.cursor().min;
                            let w2 = paint_badge(
                                ui.painter(),
                                p2,
                                "HDR",
                                Palette::GOLD,
                                Color32::from_rgba_unmultiplied(245, 197, 24, 24),
                                Some(Color32::from_rgba_unmultiplied(245, 197, 24, 90)),
                            );
                            ui.allocate_space(Vec2::new(w2, 20.0));
                        }
                    });

                    ui.add_space(12.0);
                    let overview = detail_opt
                        .as_ref()
                        .map(|d| d.overview.as_str())
                        .unwrap_or(&stub.overview);
                    let mut clamped = overview.to_owned();
                    if clamped.len() > 260 {
                        clamped.truncate(257);
                        clamped.push_str("...");
                    }
                    ui.label(
                        egui::RichText::new(clamped)
                            .font(font_regular(14.5))
                            .color(Color32::from_rgb(218, 218, 226)),
                    );

                    ui.add_space(22.0);
                    ui.horizontal(|ui| {
                        let play_label = if loading_streams {
                            "Resolving..."
                        } else if let Some(ep) = selected_episode.as_ref() {
                            if stub.media_type == "tv" {
                                // Show concise episode play CTA
                                let _ = ep;
                                "▶   Play Episode"
                            } else {
                                "▶   Play"
                            }
                        } else {
                            "▶   Play"
                        };

                        if cinema_button(ui, "detail_play", play_label, true, Vec2::new(152.0, 46.0))
                            .clicked()
                        {
                            action_play_best = true;
                        }
                        ui.add_space(12.0);
                        let list_label = if in_watchlist { "✓   In My List" } else { "+   My List" };
                        if cinema_button(ui, "detail_list", list_label, false, Vec2::new(146.0, 46.0))
                            .clicked()
                        {
                            action_toggle_list = true;
                        }
                    });
                });
            });

            // Right Netflix Metadata Column (Cast, Genres, Tagline)
            if let Some(d) = detail_opt.as_ref() {
                if hero_rect.width() > 920.0 {
                    let right_x = hero_rect.left() + pad_x + left_w + 40.0;
                    let right_rect = Rect::from_min_max(
                        Pos2::new(right_x, hero_rect.bottom() - 188.0 + enter_offset_y),
                        Pos2::new(hero_rect.right() - pad_x, hero_rect.bottom() - 28.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_rect), |ui| {
                        ui.vertical(|ui| {
                            if !d.cast.is_empty() {
                                let names: Vec<&str> =
                                    d.cast.iter().take(4).map(|c| c.name.as_str()).collect();
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new("Cast: ")
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(names.join(", "))
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_SECONDARY),
                                    );
                                });
                                ui.add_space(6.0);
                            }
                            if !d.genres.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new("Genres: ")
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(d.genres.join(", "))
                                            .font(font_regular(13.0))
                                            .color(Palette::INK_SECONDARY),
                                    );
                                });
                                ui.add_space(6.0);
                            }
                            if let Some(tag) = d.tagline.as_deref().filter(|t| !t.trim().is_empty()) {
                                ui.label(
                                    egui::RichText::new(format!("\"{tag}\""))
                                        .font(font_regular(12.5))
                                        .italics()
                                        .color(Palette::INK_MUTED),
                                );
                            }
                        });
                    });
                }
            }

            // =========================================================================
            // 2. NETFLIX EPISODES SECTION (TV SHOWS)
            // =========================================================================
            if stub.media_type == "tv" {
                if let Some(d) = detail_opt.as_ref() {
                    let seasons: Vec<_> = d.seasons.iter().filter(|s| s.season_number >= 1).collect();
                    if !seasons.is_empty() {
                        ui.add_space(28.0);
                        ui.horizontal(|ui| {
                            ui.add_space(pad_x);
                            ui.label(
                                egui::RichText::new("Episodes")
                                    .font(font_bold(21.0))
                                    .color(Palette::INK),
                            );
                            ui.add_space(20.0);
                            for s in &seasons {
                                let active = s.season_number == selected_season;
                                let btn = ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(format!("Season {}", s.season_number))
                                            .font(if active { font_bold(13.0) } else { font_regular(13.0) })
                                            .color(if active { Color32::BLACK } else { Palette::INK_SECONDARY }),
                                    )
                                    .fill(if active { Palette::INK } else { Palette::ELEVATED })
                                    .corner_radius(CornerRadius::same(6)),
                                );
                                if btn.clicked() && !active {
                                    action_change_season = Some(s.season_number);
                                }
                            }
                        });
                        ui.add_space(14.0);

                        if loading_episodes {
                            ui.horizontal(|ui| {
                                ui.add_space(pad_x);
                                ui.spinner();
                            });
                        } else {
                            let row_w = (full_rect.width() - pad_x * 2.0).min(1180.0);
                            for ep in &episodes {
                                let is_sel = selected_episode
                                    .as_ref()
                                    .map(|e| {
                                        e.season_number == ep.season_number
                                            && e.episode_number == ep.episode_number
                                    })
                                    .unwrap_or(false);
                                ui.horizontal(|ui| {
                                    ui.add_space(pad_x);
                                    if episode_row(app, ui, ep, is_sel, row_w) {
                                        action_select_episode = Some((ep.clone(), false));
                                    }
                                });
                                ui.add_space(8.0);
                            }
                        }
                    }
                }
            }

            // =========================================================================
            // 3. AVAILABLE STREAMS (CLEAN QUALITY-FILTERED ROWS)
            // =========================================================================
            ui.add_space(28.0);
            ui.horizontal(|ui| {
                ui.add_space(pad_x);
                let heading = if let Some(ep) = selected_episode.as_ref().filter(|_| stub.media_type == "tv") {
                    format!("Sources · S{:02}E{:02} {}", ep.season_number, ep.episode_number, ep.name)
                } else {
                    "Available Sources".to_owned()
                };
                ui.label(
                    egui::RichText::new(heading)
                        .font(font_bold(20.0))
                        .color(Palette::INK),
                );
                ui.add_space(20.0);

                for (f, label) in [
                    (StreamFilter::All, "All"),
                    (StreamFilter::Uhd4k, "4K"),
                    (StreamFilter::Fhd1080p, "1080p"),
                    (StreamFilter::Hdr, "HDR / DV"),
                ] {
                    let active = filter == f;
                    let resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(label)
                                .font(if active { font_bold(12.5) } else { font_regular(12.5) })
                                .color(if active { Color32::BLACK } else { Palette::INK_SECONDARY }),
                        )
                        .fill(if active { Palette::INK } else { Palette::ELEVATED })
                        .corner_radius(CornerRadius::same(16)),
                    );
                    if resp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        action_change_filter = Some(f);
                    }
                }
            });

            ui.add_space(12.0);
            if loading_streams {
                ui.horizontal(|ui| {
                    ui.add_space(pad_x);
                    ui.spinner();
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("Finding high-bitrate P2P sources...")
                            .font(font_regular(13.5))
                            .color(Palette::INK_SECONDARY),
                    );
                });
            } else {
                let filtered: Vec<&StreamSource> = streams
                    .iter()
                    .filter(|s| match filter {
                        StreamFilter::All => true,
                        StreamFilter::Uhd4k => s.quality == "4K",
                        StreamFilter::Fhd1080p => s.quality == "1080p",
                        StreamFilter::Hdr => s.hdr.is_some(),
                    })
                    .take(14)
                    .collect();

                if filtered.is_empty() {
                    ui.horizontal(|ui| {
                        ui.add_space(pad_x);
                        ui.label(
                            egui::RichText::new("No sources match this filter.")
                                .font(font_regular(13.5))
                                .color(Palette::INK_MUTED),
                        );
                    });
                } else {
                    let row_w = (full_rect.width() - pad_x * 2.0).min(1180.0);
                    for (idx, src) in filtered.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_space(pad_x);
                            if stream_source_row(ui, src, idx, row_w) {
                                action_play_source = Some((*src).clone());
                            }
                        });
                        ui.add_space(8.0);
                    }
                }
            }

            // =========================================================================
            // 4. CAST RAIL + MORE LIKE THIS
            // =========================================================================
            if let Some(d) = detail_opt.as_ref() {
                if !d.cast.is_empty() {
                    ui.add_space(32.0);
                    ui.horizontal(|ui| {
                        ui.add_space(pad_x);
                        ui.label(
                            egui::RichText::new("Cast")
                                .font(font_bold(19.0))
                                .color(Palette::INK),
                        );
                    });
                    ui.add_space(12.0);
                    egui::ScrollArea::horizontal()
                        .id_salt(format!("cast_rail_{}", d.id))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.add_space(pad_x);
                                for member in d.cast.iter().take(14) {
                                    cast_card(app, ui, &member.name, &member.character, member.profile_url.as_deref());
                                    ui.add_space(14.0);
                                }
                                ui.add_space(36.0);
                            });
                        });
                }

                if !d.recommendations.is_empty() {
                    ui.add_space(32.0);
                    ui.horizontal(|ui| {
                        ui.add_space(pad_x);
                        ui.label(
                            egui::RichText::new("More Like This")
                                .font(font_bold(19.0))
                                .color(Palette::INK),
                        );
                    });
                    ui.add_space(14.0);
                    let recs: Vec<MediaItem> = d.recommendations.iter().take(12).cloned().collect();
                    render_poster_grid(app, ui, "rec", &recs, &mut action_open_rec);
                }
            }

            ui.add_space(52.0);
        });

    // Floating Back Button pinned top-left over Hero
    egui::Area::new(egui::Id::new("detail_back_btn"))
        .fixed_pos(Pos2::new(full_rect.left() + 28.0, full_rect.top() + 20.0))
        .order(egui::Order::Foreground)
        .show(&ctx, |ui| {
            if cinema_button(ui, "detail_back", "←  Back", false, Vec2::new(104.0, 38.0)).clicked() {
                action_back = true;
            }
        });

    // Apply deferred actions cleanly
    if action_back {
        app.screen = Screen::Home;
    } else if action_toggle_list {
        app.store.toggle_watchlist(stub);
    } else if action_play_best {
        if let Some(best) = streams.first().cloned() {
            app.start_playback(stub, selected_episode, best, streams, &ctx);
        } else if let Some(d) = app.detail.as_mut() {
            d.autoplay_when_ready = true;
        }
    } else if let Some(src) = action_play_source {
        app.start_playback(stub, selected_episode, src, streams, &ctx);
    } else if let Some(snum) = action_change_season {
        app.load_season(stub.id, snum, &ctx);
    } else if let Some((ep, autoplay)) = action_select_episode {
        app.select_episode_and_resolve(ep, autoplay, &ctx);
    } else if let Some(f) = action_change_filter {
        if let Some(d) = app.detail.as_mut() {
            d.filter = f;
        }
    } else if let Some(rec) = action_open_rec {
        app.open_detail(rec, false, &ctx);
    }
}

fn episode_row(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    ep: &EpisodeItem,
    selected: bool,
    width: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(("ep_row", ep.season_number, ep.episode_number));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 108.0), egui::Sense::click());
    let hovered = response.hovered();
    let hover_t = ctx.animate_bool_with_time(id, hovered, 0.14);

    let bg = if selected {
        Palette::ELEVATED_HOVER
    } else {
        lerp_color(Palette::SURFACE, Palette::ELEVATED, hover_t)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(
            1.0_f32,
            if selected {
                Palette::ACCENT
            } else {
                lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_t)
            },
        ),
        egui::StrokeKind::Inside,
    );

    // Episode Number
    let num_galley = painter.layout_no_wrap(
        format!("{}", ep.episode_number),
        font_bold(20.0),
        if selected { Palette::INK } else { Palette::INK_MUTED },
    );
    painter.galley(
        Pos2::new(rect.left() + 22.0, rect.center().y - num_galley.size().y * 0.5),
        num_galley,
        Palette::INK,
    );

    // 16:9 Still Thumbnail
    let thumb_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 62.0, rect.top() + 12.0),
        Vec2::new(150.0, 84.0),
    );
    painter.rect_filled(thumb_rect, CornerRadius::same(6), Palette::ELEVATED);
    if let Some(url) = ep.still_url.as_deref() {
        if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
            let uv = cover_uv(size, thumb_rect.size());
            painter.image(tex, thumb_rect, uv, with_alpha(Color32::WHITE, alpha));
        }
    }
    if hover_t > 0.05 {
        painter.circle_filled(
            thumb_rect.center(),
            16.0,
            Color32::from_rgba_unmultiplied(10, 10, 13, (200.0 * hover_t) as u8),
        );
        let play_g = painter.layout_no_wrap(
            "▶".to_owned(),
            font_bold(13.0),
            with_alpha(Palette::INK, hover_t),
        );
        painter.galley(
            thumb_rect.center() - play_g.size() * 0.5 + Vec2::new(1.5, 0.0),
            play_g,
            Palette::INK,
        );
    }

    // Episode Title, Runtime, Synopsis
    let text_x = thumb_rect.right() + 18.0;
    let text_w = (rect.right() - text_x - 20.0).max(120.0);
    let title_g = painter.layout(ep.name.clone(), font_bold(15.0), Palette::INK, text_w - 60.0);
    painter.galley(Pos2::new(text_x, rect.top() + 16.0), title_g, Palette::INK);

    if let Some(rt) = ep.runtime.filter(|r| *r > 0) {
        let rt_g = painter.layout_no_wrap(format!("{rt}m"), font_regular(13.0), Palette::INK_MUTED);
        painter.galley(
            Pos2::new(rect.right() - rt_g.size().x - 20.0, rect.top() + 18.0),
            rt_g,
            Palette::INK_MUTED,
        );
    }

    let mut ov = ep.overview.clone();
    if ov.len() > 160 {
        ov.truncate(157);
        ov.push_str("...");
    }
    let ov_g = painter.layout(ov, font_regular(13.0), Palette::INK_SECONDARY, text_w);
    painter.galley(Pos2::new(text_x, rect.top() + 42.0), ov_g, Palette::INK_SECONDARY);

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

fn stream_source_row(ui: &mut egui::Ui, src: &StreamSource, idx: usize, width: f32) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(("src_row", &src.id, idx));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 62.0), egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let hover_t = ctx.animate_bool_with_time(id.with("h"), hovered, 0.14);
    let press_t = ctx.animate_bool_with_time(id.with("p"), pressed, 0.10);

    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.008 * press_t));
    let painter = ui.painter();
    painter.rect_filled(
        draw_rect,
        CornerRadius::same(8),
        lerp_color(Palette::SURFACE, Palette::ELEVATED_HOVER, hover_t),
    );
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_t)),
        egui::StrokeKind::Inside,
    );

    let mut x = draw_rect.left() + 16.0;
    let badge_y = draw_rect.center().y - 10.5;

    let (q_fg, q_bg) = if src.quality == "4K" {
        (Palette::ACCENT, Color32::from_rgba_unmultiplied(229, 9, 20, 34))
    } else {
        (Palette::INK, Color32::from_rgba_unmultiplied(255, 255, 255, 18))
    };
    x += paint_badge(painter, Pos2::new(x, badge_y), &src.quality, q_fg, q_bg, None) + 8.0;

    if let Some(hdr) = src.hdr.as_deref() {
        x += paint_badge(
            painter,
            Pos2::new(x, badge_y),
            hdr,
            Palette::GOLD,
            Color32::from_rgba_unmultiplied(245, 197, 24, 24),
            None,
        ) + 8.0;
    }

    if let Some(audio) = src.audio.as_deref() {
        x += paint_badge(
            painter,
            Pos2::new(x, badge_y),
            audio,
            Palette::INK_SECONDARY,
            Color32::from_rgba_unmultiplied(255, 255, 255, 12),
            None,
        ) + 8.0;
    }

    // Release title / filename
    let right_reserve = 210.0;
    let title_w = (draw_rect.right() - x - right_reserve).max(120.0);
    let label = src
        .filename
        .as_deref()
        .unwrap_or(&src.title)
        .lines()
        .next()
        .unwrap_or(&src.title);
    let title_g = painter.layout(label.to_owned(), font_regular(13.5), Palette::INK, title_w);
    painter.galley(
        Pos2::new(x + 6.0, draw_rect.center().y - title_g.size().y * 0.5),
        title_g,
        Palette::INK,
    );

    // Right stats: Size + Seeders + Play glyph
    let size_text = src.size_label.as_deref().unwrap_or("—");
    let meta = format!("{size_text}   ·   {} peers", src.seeders);
    let meta_g = painter.layout_no_wrap(meta, font_bold(12.5), Palette::EMERALD);
    painter.galley(
        Pos2::new(draw_rect.right() - meta_g.size().x - 46.0, draw_rect.center().y - meta_g.size().y * 0.5),
        meta_g,
        Palette::EMERALD,
    );

    let play_g = painter.layout_no_wrap(
        "▶".to_owned(),
        font_bold(14.0),
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_t),
    );
    painter.galley(
        Pos2::new(draw_rect.right() - 26.0, draw_rect.center().y - play_g.size().y * 0.5),
        play_g,
        Palette::INK,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

fn cast_card(app: &mut VelvetApp, ui: &mut egui::Ui, name: &str, character: &str, photo: Option<&str>) {
    let ctx = ui.ctx().clone();
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(112.0, 148.0), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(8), Palette::ELEVATED);
        if let Some(url) = photo {
            if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                let uv = cover_uv(size, rect.size());
                painter.image(tex, rect, uv, with_alpha(Color32::WHITE, alpha));
            }
        }
        painter.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, Palette::BORDER),
            egui::StrokeKind::Inside,
        );
        ui.add_space(6.0);
        ui.add_sized(
            Vec2::new(112.0, 18.0),
            egui::Label::new(egui::RichText::new(name).font(font_bold(12.5)).color(Palette::INK)).truncate(),
        );
        ui.add_sized(
            Vec2::new(112.0, 16.0),
            egui::Label::new(egui::RichText::new(character).font(font_regular(11.5)).color(Palette::INK_MUTED)).truncate(),
        );
    });
}