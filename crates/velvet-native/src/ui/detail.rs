use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::{EpisodeItem, MediaItem, StreamSource};

use crate::app::{Screen, StreamFilter, VelvetApp, best_source_for_quality};
use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::cover_uv;
use std::time::{Duration, Instant};

use crate::motion::{animate_exp_bool, ease_out_quint, exp_decay, progress};
use crate::storage::PreferredQuality;
use crate::theme::{
    GUTTER_X, Palette, Radius, cinema_button, font_bold, font_regular, lerp_color, measure_badge,
    paint_badge, paint_elevation_shadow, paint_horizontal_gradient, paint_rounded_image,
    padded_section, paint_vertical_gradient, pill_button, truncate_chars, with_alpha,
};

/// Computes the exact 16:9 media frame `(media_w, hero_h)` for the Detail hero so trailers
/// render at native 16:9 with zero cropping while keeping the Play / My List bar visible below.
pub fn detail_hero_media_size(avail_w: f32, screen_h: f32) -> (f32, f32) {
    let max_h = (screen_h - 116.0).clamp(400.0, 760.0);
    let hero_h = (avail_w * 9.0 / 16.0).min(max_h);
    let media_w = (hero_h * 16.0 / 9.0).min(avail_w);
    (media_w, hero_h)
}

pub fn render_detail(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let show_sources = app.store.settings.show_sources_in_detail;
    let preferred_quality = app.store.settings.preferred_quality;

    // Update dwell auto-play trailer state & smooth fade animations before rendering
    if let Some(d) = app.detail.as_mut() {
        let scrolled_away = app.detail_scroll_y > 140.0;
        let at_top = app.detail_scroll_y < 80.0;

        if scrolled_away || app.settings_open {
            if d.trailer_playing {
                if let Some(mpv) = &app.mpv {
                    mpv.set_pause(true);
                }
                d.trailer_playing = false;
            }
            if scrolled_away {
                d.trailer_dwell_started_at = Instant::now();
            }
        } else if at_top && !d.trailer_user_paused && !d.autoplay_when_ready {
            if let Some((ref video_url, ref audio_url)) = d.trailer_urls {
                let dwell_secs = d.trailer_dwell_started_at.elapsed().as_secs_f32();
                if dwell_secs >= 3.5 {
                    if !d.trailer_loaded {
                        if let Some(mpv) = app.mpv.as_mut() {
                            mpv.reset_letterbox_scan();
                            mpv.load_trailer(video_url, audio_url.as_deref(), d.trailer_muted);
                            d.trailer_loaded = true;
                            d.trailer_playing = true;
                            d.trailer_ready_frames = false;
                        }
                    } else if !d.trailer_playing {
                        if let Some(mpv) = &app.mpv {
                            mpv.set_pause(false);
                        }
                        d.trailer_playing = true;
                    }
                } else {
                    ctx.request_repaint_after(Duration::from_millis(120));
                }
            } else if d.trailer_resolving {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }

        if d.trailer_loaded && d.trailer_playing {
            if !d.trailer_ready_frames {
                if let Some(mpv) = &app.mpv {
                    if mpv.is_video_ready() {
                        d.trailer_ready_frames = true;
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_millis(16));
        }

        let target_fade = if d.trailer_playing && d.trailer_ready_frames {
            1.0_f32
        } else {
            0.0_f32
        };
        let speed = if target_fade > d.trailer_ui_fade { 3.2 } else { 5.2 };
        d.trailer_ui_fade = exp_decay(d.trailer_ui_fade, target_fade, speed, dt);
        if (target_fade - d.trailer_ui_fade).abs() < 0.005 {
            d.trailer_ui_fade = target_fade;
        } else {
            ctx.request_repaint();
        }
        d.trailer_video_alpha = exp_decay(d.trailer_video_alpha, target_fade, 4.2, dt);
        if (target_fade - d.trailer_video_alpha).abs() < 0.005 {
            d.trailer_video_alpha = target_fade;
        } else {
            ctx.request_repaint();
        }
    }

    let Some(detail_state_snapshot) = app.detail.as_ref().map(|d| {
        (
            d.stub.clone(),
            d.detail.clone(),
            d.selected_season,
            d.episodes.clone(),
            d.loading_episodes,
            d.selected_episode.clone(),
            d.streams.clone(),
            d.loading_streams,
            d.filter,
            d.entered_at,
            d.trailer_urls.is_some(),
            d.trailer_loaded,
            d.trailer_playing,
            d.trailer_user_paused,
            d.trailer_muted,
            d.trailer_ui_fade,
            d.trailer_video_alpha,
            d.trailer_ready_frames,
        )
    }) else {
        app.screen = Screen::Home;
        return;
    };

    let (
        stub,
        detail_opt,
        selected_season,
        episodes,
        loading_episodes,
        selected_episode,
        streams,
        loading_streams,
        filter,
        entered_at,
        has_trailer,
        trailer_loaded,
        trailer_playing,
        trailer_user_paused,
        trailer_muted,
        trailer_ui_fade,
        trailer_video_alpha,
        trailer_ready_frames,
    ) = detail_state_snapshot;

    let enter_p = progress(entered_at.elapsed().as_secs_f32(), 0.18);
    if enter_p < 1.0 {
        ctx.request_repaint();
    }
    let enter_e = ease_out_quint(enter_p);
    let enter_offset_y = (1.0 - enter_e) * 12.0;
    let details_vis = (1.0 - trailer_ui_fade).clamp(0.0, 1.0);

    let pad_x = GUTTER_X;

    let mut action_back = false;
    let mut action_open_settings = false;
    let mut action_play_best = false;
    let mut action_toggle_list = false;
    let mut action_toggle_trailer = false;
    let mut action_toggle_trailer_mute = false;
    let mut action_play_source: Option<StreamSource> = None;
    let mut action_change_season: Option<u32> = None;
    let mut action_select_episode: Option<(EpisodeItem, bool)> = None;
    let mut action_change_filter: Option<StreamFilter> = None;
    let mut action_open_rec: Option<MediaItem> = None;
    let mut action_toggle_rec_list: Option<MediaItem> = None;

    let in_watchlist = app.store.is_in_watchlist(&stub.media_type, stub.id);

    let scroll_out = egui::ScrollArea::vertical()
        .id_salt(format!("detail_scroll_{}", stub.id))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_opacity(enter_e);

            // =========================================================================
            // 1. EXACT 16:9 CINEMA HERO STAGE (ZERO TRAILER CROP) + AUTO-PLAY TRAILER
            // =========================================================================
            let (media_w, hero_h) =
                detail_hero_media_size(full_rect.width(), ctx.screen_rect().height());
            let (hero_rect, hero_resp) =
                ui.allocate_exact_size(Vec2::new(full_rect.width(), hero_h), egui::Sense::click());
            let media_left = hero_rect.left() + ((hero_rect.width() - media_w) * 0.5).max(0.0);
            let media_rect = Rect::from_min_size(
                Pos2::new(media_left, hero_rect.top()),
                Vec2::new(media_w, hero_h),
            );
            let painter = ui.painter_at(hero_rect);
            painter.rect_filled(hero_rect, 0.0, Palette::CANVAS);

            let backdrop_url = detail_opt
                .as_ref()
                .and_then(|d| d.backdrop_url.as_deref())
                .or(stub.backdrop_url.as_deref());

            if let Some(url) = backdrop_url {
                if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                    let uv = cover_uv(size, media_rect.size());
                    painter.image(tex, media_rect, uv, with_alpha(Color32::WHITE, alpha * enter_e));
                }
            }

            // Crossfade live 16:9 trailer video inside exact 16:9 media_rect (zero cropping)
            if trailer_loaded && trailer_video_alpha > 0.01 {
                if let Some(mpv) = &app.mpv {
                    if mpv.texture_id != egui::TextureId::User(0) {
                        painter.image(
                            mpv.texture_id,
                            media_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            with_alpha(Color32::WHITE, trailer_video_alpha * enter_e),
                        );
                    }
                }
            }

            // Seamless side edge feathering when viewport is wider than 16:9 stage
            if media_w < hero_rect.width() - 2.0 {
                let feather_w = 80.0_f32.min(media_w * 0.14);
                let left_edge = Rect::from_min_size(media_rect.min, Vec2::new(feather_w, hero_h));
                paint_horizontal_gradient(
                    &painter,
                    left_edge,
                    Palette::CANVAS,
                    Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                    16,
                );
                let right_edge = Rect::from_min_size(
                    Pos2::new(media_rect.right() - feather_w, media_rect.top()),
                    Vec2::new(feather_w, hero_h),
                );
                paint_horizontal_gradient(
                    &painter,
                    right_edge,
                    Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                    Palette::CANVAS,
                    16,
                );
            }

            // Align top & bottom cinema fade gradients to the actual picture edges (handles 2.39:1 baked bars!)
            let (raw_top_bar, raw_bot_bar) = if trailer_loaded && trailer_video_alpha > 0.05 {
                app.mpv
                    .as_ref()
                    .map(|m| m.detected_letterbox)
                    .unwrap_or((0.0, 0.0))
            } else {
                (0.0, 0.0)
            };
            let top_bar_px = (raw_top_bar * hero_h) * trailer_video_alpha;
            let bot_bar_px = (raw_bot_bar * hero_h) * trailer_video_alpha;
            let pic_top = media_rect.top() + top_bar_px;
            let pic_bottom = media_rect.bottom() - bot_bar_px;

            // Cover any detected black letterbox region with exact Palette::CANVAS so there is zero color seam
            if top_bar_px > 1.0 {
                painter.rect_filled(
                    Rect::from_min_max(
                        hero_rect.min,
                        Pos2::new(hero_rect.right(), (pic_top + 2.0).min(hero_rect.bottom())),
                    ),
                    0.0,
                    Palette::CANVAS,
                );
            }
            if bot_bar_px > 1.0 {
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(hero_rect.left(), (pic_bottom - 2.0).max(hero_rect.top())),
                        hero_rect.max,
                    ),
                    0.0,
                    Palette::CANVAS,
                );
            }

            // Smooth top cinema gradient anchored right at pic_top (melts top picture edge into CANVAS)
            let top_fade_h = (hero_h * 0.17).clamp(84.0, 125.0);
            let top_vig = Rect::from_min_size(
                Pos2::new(hero_rect.left(), pic_top),
                Vec2::new(hero_rect.width(), top_fade_h),
            );
            paint_vertical_gradient(
                &painter,
                top_vig,
                Palette::CANVAS,
                Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                20,
            );

            // Left scrim smoothly fades off while trailer plays so video is bright and unobstructed
            if details_vis > 0.02 {
                let left_vig = Rect::from_min_size(
                    hero_rect.min,
                    Vec2::new(hero_rect.width() * 0.72, hero_rect.height()),
                );
                paint_horizontal_gradient(
                    &painter,
                    left_vig,
                    Color32::from_rgba_unmultiplied(10, 10, 13, (238.0 * details_vis) as u8),
                    Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                    28,
                );
            }

            // Smooth bottom cinema gradient anchored right at pic_bottom (melts bottom picture edge into CANVAS)
            let bot_fade_h = (hero_h * (0.19 + 0.34 * details_vis)).clamp(96.0, 340.0);
            let bottom_vig = Rect::from_min_max(
                Pos2::new(hero_rect.left(), (pic_bottom - bot_fade_h).max(hero_rect.top())),
                Pos2::new(hero_rect.right(), pic_bottom),
            );
            paint_vertical_gradient(
                &painter,
                bottom_vig,
                Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                Palette::CANVAS,
                28,
            );

            let content_top = (hero_rect.bottom() - 420.0).max(hero_rect.top() + 72.0)
                + enter_offset_y
                + trailer_ui_fade * 14.0;
            let left_w = ((hero_rect.width() - pad_x * 2.0) * 0.56).clamp(380.0, 640.0);
            let left_rect = Rect::from_min_max(
                Pos2::new(hero_rect.left() + pad_x, content_top),
                Pos2::new(hero_rect.left() + pad_x + left_w, hero_rect.bottom() - 78.0),
            );

            let mut clicked_overlay_control = false;

            if details_vis > 0.03 {
                let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
                left_ui.set_opacity(details_vis * enter_e);
                left_ui.vertical(|ui| {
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
                                .color(with_alpha(Palette::INK, enter_e))
                                .extra_letter_spacing(-0.8),
                        );
                    }

                    ui.add_space(10.0);

                    let rating = detail_opt.as_ref().map(|d| d.rating).unwrap_or(stub.rating);
                    let year = detail_opt
                        .as_ref()
                        .and_then(|d| d.year.as_deref())
                        .or(stub.year.as_deref());
                    let runtime = detail_opt.as_ref().and_then(|d| d.runtime);
                    let has_4k = streams.iter().any(|s| s.quality == "4K");
                    let has_hdr = streams.iter().any(|s| s.hdr.is_some());

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        let match_pct = ((rating * 10.0).round() as u32).clamp(60, 99);
                        ui.label(
                            egui::RichText::new(format!("{match_pct}% Match"))
                                .font(font_bold(14.5))
                                .color(Palette::EMERALD),
                        );

                        if let Some(y) = year {
                            ui.label(
                                egui::RichText::new(y)
                                    .font(font_regular(14.0))
                                    .color(Palette::INK_SECONDARY),
                            );
                        }

                        if let Some(mins) = runtime.filter(|m| *m > 0) {
                            let h = mins / 60;
                            let m = mins % 60;
                            let rt = if h > 0 { format!("{h}h {m}m") } else { format!("{m}m") };
                            ui.label(
                                egui::RichText::new(rt)
                                    .font(font_regular(14.0))
                                    .color(Palette::INK_SECONDARY),
                            );
                        } else if let Some(d) = detail_opt.as_ref() {
                            if !d.seasons.is_empty() {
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

                        let q_badge_txt = if has_4k { "4K" } else { "HD" };
                        let b1_sz = measure_badge(ui.painter(), q_badge_txt);
                        let (b1_rect, _) = ui.allocate_exact_size(b1_sz, egui::Sense::hover());
                        paint_badge(
                            ui.painter(),
                            Pos2::new(b1_rect.left(), b1_rect.center().y - b1_sz.y * 0.5),
                            q_badge_txt,
                            Palette::INK,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                            Some(Palette::BORDER_HOVER),
                        );

                        if has_hdr {
                            let b2_sz = measure_badge(ui.painter(), "HDR");
                            let (b2_rect, _) = ui.allocate_exact_size(b2_sz, egui::Sense::hover());
                            paint_badge(
                                ui.painter(),
                                Pos2::new(b2_rect.left(), b2_rect.center().y - b2_sz.y * 0.5),
                                "HDR",
                                Palette::GOLD,
                                Color32::from_rgba_unmultiplied(245, 197, 24, 24),
                                Some(Color32::from_rgba_unmultiplied(245, 197, 24, 90)),
                            );
                        }
                    });

                    ui.add_space(10.0);
                    let overview = detail_opt
                        .as_ref()
                        .map(|d| d.overview.as_str())
                        .unwrap_or(&stub.overview);
                    let clamped = truncate_chars(overview, 240);
                    ui.label(
                        egui::RichText::new(clamped)
                            .font(font_regular(14.5))
                            .color(Color32::from_rgb(220, 220, 228)),
                    );

                    // Cast, Genres & Tagline inside hero overlay — fades off cleanly while trailer plays
                    if let Some(d) = detail_opt.as_ref() {
                        let has_cast = !d.cast.is_empty();
                        let has_genres = !d.genres.is_empty();
                        let tagline = d.tagline.as_deref().filter(|t| !t.trim().is_empty());
                        if has_cast || has_genres || tagline.is_some() {
                            ui.add_space(14.0);
                            if let Some(tag) = tagline {
                                ui.label(
                                    egui::RichText::new(format!("\"{tag}\""))
                                        .font(font_regular(13.0))
                                        .italics()
                                        .color(Palette::INK_SECONDARY),
                                );
                                ui.add_space(6.0);
                            }
                            if has_cast {
                                let names: Vec<&str> =
                                    d.cast.iter().take(5).map(|c| c.name.as_str()).collect();
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.label(
                                        egui::RichText::new("Cast: ")
                                            .font(font_bold(12.5))
                                            .color(Palette::INK_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(names.join(" · "))
                                            .font(font_regular(13.0))
                                            .color(Color32::from_rgb(212, 212, 222)),
                                    );
                                });
                                ui.add_space(3.0);
                            }
                            if has_genres {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 0.0;
                                    ui.label(
                                        egui::RichText::new("Genres: ")
                                            .font(font_bold(12.5))
                                            .color(Palette::INK_MUTED),
                                    );
                                    ui.label(
                                        egui::RichText::new(d.genres.join(" · "))
                                            .font(font_regular(13.0))
                                            .color(Color32::from_rgb(212, 212, 222)),
                                    );
                                });
                            }
                        }
                    }
                });
            }

            // Subtle trailer audio mute toggle & status pill in bottom-right of hero
            if has_trailer {
                let mut right_edge = hero_rect.right() - pad_x;
                let ctrl_y = hero_rect.bottom() - 37.0;

                if trailer_loaded && trailer_playing {
                    let mute_rect = Rect::from_center_size(
                        Pos2::new(right_edge - 19.0, ctrl_y),
                        Vec2::splat(38.0),
                    );
                    let mid = ui.make_persistent_id("detail_trailer_mute");
                    let mresp = ui.interact(mute_rect, mid, egui::Sense::click());
                    let mhov = animate_exp_bool(&ctx, mid.with("h"), mresp.hovered(), 18.0, 14.0, dt);
                    painter.circle_filled(
                        mute_rect.center(),
                        19.0,
                        Color32::from_rgba_unmultiplied(18, 18, 24, (185.0 + 45.0 * mhov) as u8),
                    );
                    painter.circle_stroke(
                        mute_rect.center(),
                        19.0,
                        Stroke::new(
                            1.0_f32,
                            lerp_color(Palette::BORDER, Color32::from_rgba_unmultiplied(255, 255, 255, 165), mhov),
                        ),
                    );
                    paint_icon(
                        &painter,
                        Rect::from_center_size(mute_rect.center(), Vec2::splat(16.0)),
                        if trailer_muted { Icon::VolumeMute } else { Icon::VolumeHigh },
                        Palette::INK,
                    );
                    if mresp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if mresp.clicked() {
                        action_toggle_trailer_mute = true;
                        clicked_overlay_control = true;
                    }
                    right_edge -= 48.0;
                }

                let hint_text = if trailer_playing && trailer_ready_frames {
                    Some("Trailer  ·  Click to pause")
                } else if trailer_user_paused {
                    Some("Trailer paused  ·  Click banner to resume")
                } else {
                    None
                };
                if let Some(txt) = hint_text {
                    let g = painter.layout_no_wrap(
                        txt.to_owned(),
                        font_regular(12.0),
                        Color32::from_rgba_unmultiplied(230, 230, 238, 210),
                    );
                    let pw = g.size().x + 22.0;
                    let ph = 28.0;
                    let prect = Rect::from_min_size(
                        Pos2::new(right_edge - pw, ctrl_y - ph * 0.5),
                        Vec2::new(pw, ph),
                    );
                    painter.rect_filled(
                        prect,
                        CornerRadius::same(14),
                        Color32::from_rgba_unmultiplied(16, 16, 22, 165),
                    );
                    painter.rect_stroke(
                        prect,
                        CornerRadius::same(14),
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 36)),
                        egui::StrokeKind::Inside,
                    );
                    painter.galley(
                        Pos2::new(prect.left() + 11.0, prect.center().y - g.size().y * 0.5),
                        g,
                        Color32::from_rgba_unmultiplied(230, 230, 238, 210),
                    );
                }
            }

            // Persistent Play / Resume + My List bar anchored cleanly at bottom-left of hero (never fades during trailer!)
            let action_bar_rect = Rect::from_min_size(
                Pos2::new(hero_rect.left() + pad_x, hero_rect.bottom() - 60.0),
                Vec2::new(330.0, 46.0),
            );
            {
                let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(action_bar_rect));
                let has_resume = app
                    .store
                    .resume_position(
                        &stub.media_type,
                        stub.id,
                        selected_episode.as_ref().map(|e| e.season_number),
                        selected_episode.as_ref().map(|e| e.episode_number),
                    )
                    .is_some();
                bar_ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let _ = loading_streams;
                    let play_lbl = if has_resume { "Resume" } else { "Play" };
                    let play_resp = cinema_button(
                        ui,
                        "detail_play",
                        Some(Icon::Play),
                        play_lbl,
                        true,
                        Vec2::new(148.0, 46.0),
                    );
                    if play_resp.hovered() || play_resp.clicked() {
                        clicked_overlay_control = true;
                    }
                    if play_resp.clicked() {
                        action_play_best = true;
                    }
                    let (list_icon, list_label) = if in_watchlist {
                        (Icon::Check, "In My List")
                    } else {
                        (Icon::Plus, "My List")
                    };
                    let list_resp = cinema_button(
                        ui,
                        "detail_list",
                        Some(list_icon),
                        list_label,
                        false,
                        Vec2::new(148.0, 46.0),
                    );
                    if list_resp.hovered() || list_resp.clicked() {
                        clicked_overlay_control = true;
                    }
                    if list_resp.clicked() {
                        action_toggle_list = true;
                    }
                });
            }

            if has_trailer && hero_resp.hovered() && !clicked_overlay_control {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if has_trailer && hero_resp.clicked() && !clicked_overlay_control {
                action_toggle_trailer = true;
            }
            // =========================================================================
            // 2. NETFLIX EPISODES SECTION (PIXEL-EXACT GUTTER_X ALIGNMENT)
            // =========================================================================
            if stub.media_type == "tv" {
                if let Some(d) = detail_opt.as_ref() {
                    let seasons: Vec<_> = d.seasons.iter().filter(|s| s.season_number >= 1).collect();
                    if !seasons.is_empty() {
                        ui.add_space(28.0);
                        padded_section(ui, pad_x, |ui, content_w| {
                            ui.label(
                                egui::RichText::new("Episodes")
                                    .font(font_bold(22.0))
                                    .color(Palette::INK),
                            );
                            ui.add_space(12.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                for s in &seasons {
                                    let active = s.season_number == selected_season;
                                    if pill_button(
                                        ui,
                                        &format!("season_pill_{}", s.season_number),
                                        None,
                                        &format!("Season {}", s.season_number),
                                        active,
                                        false,
                                    )
                                    .clicked()
                                        && !active
                                    {
                                        action_change_season = Some(s.season_number);
                                    }
                                }
                            });
                            ui.add_space(16.0);

                            if loading_episodes {
                                let (srect, _) =
                                    ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                                paint_spinner(
                                    ui.painter(),
                                    srect.center(),
                                    11.0,
                                    2.5_f32,
                                    Palette::ACCENT,
                                    ctx.input(|i| i.time),
                                );
                                ctx.request_repaint();
                            } else {
                                for ep in &episodes {
                                    let is_sel = selected_episode
                                        .as_ref()
                                        .map(|e| {
                                            e.season_number == ep.season_number
                                                && e.episode_number == ep.episode_number
                                        })
                                        .unwrap_or(false);
                                    if episode_row(app, ui, ep, is_sel, content_w, dt) {
                                        action_select_episode = Some((ep.clone(), !show_sources));
                                    }
                                    ui.add_space(8.0);
                                }
                            }
                        });
                    }
                }
            }

            // =========================================================================
            // 3. OPTIONAL SERVER / SOURCE PICKER (HIDDEN BY DEFAULT, TOGGLE IN SETTINGS)
            // =========================================================================
            if show_sources {
                ui.add_space(32.0);
                padded_section(ui, pad_x, |ui, content_w| {
                    let heading = if let Some(ep) =
                        selected_episode.as_ref().filter(|_| stub.media_type == "tv")
                    {
                        format!(
                            "Sources · S{:02}E{:02} {}",
                            ep.season_number, ep.episode_number, ep.name
                        )
                    } else {
                        "Available Servers".to_owned()
                    };
                    ui.label(
                        egui::RichText::new(heading)
                            .font(font_bold(20.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                        for (f, label) in [
                            (StreamFilter::All, "All"),
                            (StreamFilter::Uhd4k, "4K"),
                            (StreamFilter::Qhd1440p, "1440p"),
                            (StreamFilter::Fhd1080p, "1080p"),
                            (StreamFilter::Hd720p, "720p"),
                        ] {
                            let active = filter == f;
                            if pill_button(
                                ui,
                                &format!("src_filter_{:?}", f),
                                None,
                                label,
                                active,
                                false,
                            )
                            .clicked()
                            {
                                action_change_filter = Some(f);
                            }
                        }
                    });
                    ui.add_space(14.0);

                    if loading_streams {
                        ui.horizontal(|ui| {
                            let (srect, _) =
                                ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::hover());
                            paint_spinner(
                                ui.painter(),
                                srect.center(),
                                8.5,
                                2.2_f32,
                                Palette::ACCENT,
                                ctx.input(|i| i.time),
                            );
                            ctx.request_repaint();
                            ui.label(
                                egui::RichText::new("Finding best servers...")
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
                                StreamFilter::Qhd1440p => s.quality == "1440p",
                                StreamFilter::Fhd1080p => s.quality == "1080p",
                                StreamFilter::Hd720p => s.quality == "720p",
                            })
                            .take(14)
                            .collect();

                        for (idx, src) in filtered.iter().enumerate() {
                            if stream_source_row(ui, src, idx, content_w, dt) {
                                action_play_source = Some((*src).clone());
                            }
                            ui.add_space(8.0);
                        }
                    }
                });
            }

            // =========================================================================
            // 4. 1:1 NETFLIX "MORE LIKE THIS" (EDGE-TO-EDGE GUTTER_X GRID)
            // =========================================================================
            if let Some(d) = detail_opt.as_ref() {
                if !d.recommendations.is_empty() {
                    ui.add_space(28.0);
                    padded_section(ui, pad_x, |ui, content_w| {
                        ui.label(
                            egui::RichText::new("More Like This")
                                .font(font_bold(22.0))
                                .color(Palette::INK),
                        );
                        ui.add_space(16.0);

                        let cols = if content_w >= 1320.0 {
                            4
                        } else if content_w >= 820.0 {
                            3
                        } else {
                            2
                        };
                        let gap = 18.0;
                        let card_w = (content_w - gap * (cols as f32 - 1.0)) / cols as f32;
                        let max_items = if cols == 4 { 12 } else { 9 };

                        for chunk in d.recommendations.iter().take(max_items).collect::<Vec<_>>().chunks(cols) {
                            let row_card_h = chunk
                                .iter()
                                .map(|rec| measure_similar_card_height(ui, rec, card_w))
                                .fold(0.0_f32, f32::max);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for rec in chunk {
                                    let in_list = app.store.is_in_watchlist(&rec.media_type, rec.id);
                                    let (open, toggle) = netflix_similar_card(
                                        app, ui, rec, in_list, card_w, row_card_h, dt,
                                    );
                                    if toggle {
                                        action_toggle_rec_list = Some((*rec).clone());
                                    } else if open {
                                        action_open_rec = Some((*rec).clone());
                                    }
                                }
                            });
                            ui.add_space(18.0);
                        }
                    });
                }

                // =====================================================================
                // 5. NETFLIX "ABOUT [TITLE]" FOOTER CREDITS
                // =====================================================================
                ui.add_space(28.0);
                padded_section(ui, pad_x, |ui, content_w| {
                    ui.set_max_width(content_w.min(960.0));
                    ui.label(
                        egui::RichText::new(format!("About {}", d.title))
                            .font(font_bold(20.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(10.0);
                    if !d.cast.is_empty() {
                        let cast_all: Vec<&str> =
                            d.cast.iter().take(10).map(|c| c.name.as_str()).collect();
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.label(
                                egui::RichText::new("Cast: ")
                                    .font(font_regular(13.5))
                                    .color(Palette::INK_MUTED),
                            );
                            ui.label(
                                egui::RichText::new(cast_all.join(", "))
                                    .font(font_regular(13.5))
                                    .color(Palette::INK_SECONDARY),
                            );
                        });
                        ui.add_space(4.0);
                    }
                    if !d.genres.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.label(
                                egui::RichText::new("Genres: ")
                                    .font(font_regular(13.5))
                                    .color(Palette::INK_MUTED),
                            );
                            ui.label(
                                egui::RichText::new(d.genres.join(", "))
                                    .font(font_regular(13.5))
                                    .color(Palette::INK_SECONDARY),
                            );
                        });
                    }
                });
            }

            ui.add_space(56.0);
        });

    app.detail_scroll_y = scroll_out.state.offset.y;

    // Floating Top-Left Back Button + Top-Right Settings Button with smooth 104px scroll scrim
    let top_scrim_t = (app.detail_scroll_y / 72.0).clamp(0.0, 1.0);
    let top_scrim_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 104.0));
    let top_bar_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 72.0));
    egui::Area::new(egui::Id::new("detail_top_controls"))
        .fixed_pos(full_rect.min)
        .order(egui::Order::Foreground)
        .show(&ctx, |ui| {
            if top_scrim_t > 0.01 {
                paint_vertical_gradient(
                    ui.painter(),
                    top_scrim_rect,
                    Color32::from_rgba_unmultiplied(10, 10, 13, (232.0 * top_scrim_t) as u8),
                    Color32::from_rgba_unmultiplied(10, 10, 13, 0),
                    18,
                );
            }
            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(top_bar_rect.shrink2(Vec2::new(GUTTER_X, 16.0))),
                |ui| {
                    ui.horizontal_centered(|ui| {
                        if cinema_button(
                            ui,
                            "detail_back",
                            Some(Icon::ArrowLeft),
                            "Back",
                            false,
                            Vec2::new(102.0, 38.0),
                        )
                        .clicked()
                        {
                            action_back = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if cinema_button(
                                ui,
                                "detail_settings",
                                Some(Icon::Settings),
                                "Settings",
                                false,
                                Vec2::new(112.0, 38.0),
                            )
                            .clicked()
                            {
                                action_open_settings = true;
                            }
                        });
                    });
                },
            );
        });

    if action_back {
        app.stop_detail_trailer();
        app.screen = Screen::Home;
    } else if action_toggle_trailer_mute {
        if let Some(d) = app.detail.as_mut() {
            d.trailer_muted = !d.trailer_muted;
            if let Some(mpv) = &app.mpv {
                mpv.set_mute(d.trailer_muted);
            }
        }
    } else if action_toggle_trailer {
        if let Some(d) = app.detail.as_mut() {
            if d.trailer_playing {
                if let Some(mpv) = &app.mpv {
                    mpv.set_pause(true);
                }
                d.trailer_playing = false;
                d.trailer_user_paused = true;
            } else if let Some((ref video_url, ref audio_url)) = d.trailer_urls {
                if !d.trailer_loaded {
                    if let Some(mpv) = app.mpv.as_mut() {
                        mpv.reset_letterbox_scan();
                        mpv.load_trailer(video_url, audio_url.as_deref(), d.trailer_muted);
                        d.trailer_loaded = true;
                        d.trailer_ready_frames = false;
                    }
                } else if let Some(mpv) = &app.mpv {
                    mpv.set_pause(false);
                }
                d.trailer_playing = true;
                d.trailer_user_paused = false;
            }
        }
    } else if action_open_settings {
        app.open_settings();
    } else if action_toggle_list {
        app.store.toggle_watchlist(stub);
    } else if let Some(rec) = action_toggle_rec_list {
        app.store.toggle_watchlist(rec);
    } else if action_play_best {
        if !streams.is_empty() {
            if preferred_quality == PreferredQuality::Auto {
                app.start_auto_playback(stub, selected_episode, streams, None, &ctx);
            } else if let Some(best) = best_source_for_quality(&streams, preferred_quality) {
                app.start_playback(stub, selected_episode, best, preferred_quality, streams, None, &ctx);
            }
        } else if let Some(d) = app.detail.as_mut() {
            d.autoplay_when_ready = true;
        }
    } else if let Some(src) = action_play_source {
        app.start_playback(stub, selected_episode, src, preferred_quality, streams, None, &ctx);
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

fn measure_similar_card_height(ui: &egui::Ui, item: &MediaItem, width: f32) -> f32 {
    let img_h = width * 0.5625;
    let title_g = ui.painter().layout(
        truncate_chars(&item.title, 48),
        font_bold(14.0),
        Palette::INK,
        width - 28.0,
    );
    let ov_g = ui.painter().layout(
        truncate_chars(&item.overview, 118),
        font_regular(12.5),
        Palette::INK_SECONDARY,
        width - 28.0,
    );
    // img_h + 12 top pad + 26 meta row + title_h + 6 gap + ov_h + 16 bottom pad
    img_h + 12.0 + 26.0 + title_g.size().y + 6.0 + ov_g.size().y + 16.0
}

/// 1:1 Netflix "More Like This" card with dynamic height, hover lift/scrim, and press scale.
fn netflix_similar_card(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    item: &MediaItem,
    in_list: bool,
    width: f32,
    total_h: f32,
    dt: f32,
) -> (bool, bool) {
    let ctx = ui.ctx().clone();
    let img_h = width * 0.5625;
    let id = ui.make_persistent_id(("sim_card", item.id));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, total_h), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 16.0, 13.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);

    let card_scale = 1.0 - 0.015 * press_e;
    let draw_rect = Rect::from_center_size(
        rect.center() + Vec2::new(0.0, -2.0 * hover_e),
        rect.size() * card_scale,
    );

    if hover_e > 0.02 {
        paint_elevation_shadow(ui.painter(), draw_rect, Radius::CARD, hover_e * 0.55);
    }

    ui.painter().rect_filled(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        lerp_color(Palette::SURFACE, Palette::ELEVATED, hover_e),
    );

    let img_rect = Rect::from_min_size(draw_rect.min, Vec2::new(draw_rect.width(), img_h * card_scale));
    let img_corners = CornerRadius {
        nw: Radius::CARD,
        ne: Radius::CARD,
        sw: 0,
        se: 0,
    };
    ui.painter().rect_filled(img_rect, img_corners, Palette::ELEVATED);
    let url_opt = item.backdrop_url.as_deref().or(item.poster_url.as_deref());
    if let Some(url) = url_opt {
        if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
            let base_uv = cover_uv(size, img_rect.size());
            let zoom = 0.02 * hover_e;
            let uv = Rect::from_min_max(
                Pos2::new(base_uv.min.x + zoom, base_uv.min.y + zoom),
                Pos2::new(base_uv.max.x - zoom, base_uv.max.y - zoom),
            );
            paint_rounded_image(
                ui,
                img_rect,
                tex,
                uv,
                img_corners,
                with_alpha(Color32::WHITE, alpha),
            );
        }
    }

    let painter = ui.painter();

    // Hover scrim + 0.90 -> 1.0 play circle scale
    if hover_e > 0.02 {
        painter.rect_filled(
            img_rect,
            img_corners,
            Color32::from_rgba_unmultiplied(10, 10, 13, (96.0 * hover_e) as u8),
        );
        let play_scale = 0.90 + 0.10 * hover_e;
        let play_r = 22.0 * play_scale;
        painter.circle_filled(
            img_rect.center(),
            play_r,
            Color32::from_rgba_unmultiplied(10, 10, 13, (210.0 * hover_e) as u8),
        );
        painter.circle_stroke(
            img_rect.center(),
            play_r,
            Stroke::new(1.5_f32, with_alpha(Palette::INK, hover_e)),
        );
        paint_icon(
            painter,
            Rect::from_center_size(
                img_rect.center() + Vec2::new(1.5 * play_scale, 0.0),
                Vec2::splat(16.0 * play_scale),
            ),
            Icon::Play,
            with_alpha(Palette::INK, hover_e),
        );
    }

    // Card Body (dynamically stacked Y — zero text overlap!)
    let body_top = img_rect.bottom() + 12.0;
    let match_pct = ((item.rating * 10.0).round() as u32).clamp(60, 99);
    let m_g = painter.layout_no_wrap(format!("{match_pct}% Match"), font_bold(12.5), Palette::EMERALD);
    let m_w = m_g.size().x;
    painter.galley(Pos2::new(draw_rect.left() + 14.0, body_top), m_g, Palette::EMERALD);

    if let Some(y) = item.year.as_deref() {
        let y_g = painter.layout_no_wrap(y.to_owned(), font_regular(12.5), Palette::INK_MUTED);
        painter.galley(
            Pos2::new(draw_rect.left() + 14.0 + m_w + 10.0, body_top),
            y_g,
            Palette::INK_MUTED,
        );
    }

    // Quick + My List circular button on top-right of body with scale(0.97) press
    let plus_id = id.with("plus");
    let plus_rect = Rect::from_center_size(
        Pos2::new(draw_rect.right() - 26.0, body_top + 10.0),
        Vec2::splat(28.0),
    );
    let plus_resp = ui.interact(plus_rect, plus_id, egui::Sense::click());
    let plus_h = animate_exp_bool(&ctx, plus_id.with("h"), plus_resp.hovered(), 18.0, 14.0, dt);
    let plus_p = animate_exp_bool(&ctx, plus_id.with("p"), plus_resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
    let plus_scale = 1.0 - 0.03 * plus_p;
    painter.circle_filled(
        plus_rect.center(),
        14.0 * plus_scale,
        lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, plus_h),
    );
    painter.circle_stroke(
        plus_rect.center(),
        14.0 * plus_scale,
        Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, plus_h)),
    );
    paint_icon(
        painter,
        Rect::from_center_size(plus_rect.center(), Vec2::splat(13.0 * plus_scale)),
        if in_list { Icon::Check } else { Icon::Plus },
        Palette::INK,
    );

    let title_y = body_top + 26.0;
    let title_g = painter.layout(
        truncate_chars(&item.title, 48),
        font_bold(14.0),
        Palette::INK,
        (draw_rect.width() - 28.0).max(80.0),
    );
    let title_h = title_g.size().y;
    painter.galley(Pos2::new(draw_rect.left() + 14.0, title_y), title_g, Palette::INK);

    let ov_y = title_y + title_h + 6.0;
    let ov_g = painter.layout(
        truncate_chars(&item.overview, 118),
        font_regular(12.5),
        Palette::INK_SECONDARY,
        (draw_rect.width() - 28.0).max(80.0),
    );
    painter.galley(Pos2::new(draw_rect.left() + 14.0, ov_y), ov_g, Palette::INK_SECONDARY);

    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e)),
        egui::StrokeKind::Inside,
    );

    if hovered || plus_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    (resp.clicked() && !plus_resp.clicked(), plus_resp.clicked())
}

fn episode_row(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    ep: &EpisodeItem,
    selected: bool,
    width: f32,
    dt: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(("ep_row", ep.season_number, ep.episode_number));

    // Pre-layout text to compute exact dynamic height (zero overlap!)
    let text_offset_x = 62.0 + 150.0 + 18.0;
    let text_w = (width - text_offset_x - 20.0).max(140.0);
    let title_g = ui.painter().layout(
        ep.name.clone(),
        font_bold(15.0),
        Palette::INK,
        (text_w - 58.0).max(100.0),
    );
    let ov_g = ui.painter().layout(
        truncate_chars(&ep.overview, 180),
        font_regular(13.0),
        Palette::INK_SECONDARY,
        text_w,
    );
    let text_block_h = title_g.size().y + 6.0 + ov_g.size().y;
    let row_h = (text_block_h + 32.0).max(108.0);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, row_h), egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 16.0, 13.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);

    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.008 * press_e));

    let bg = if selected {
        Palette::ELEVATED_HOVER
    } else {
        lerp_color(Palette::SURFACE, Palette::ELEVATED, hover_e)
    };
    ui.painter().rect_filled(draw_rect, CornerRadius::same(Radius::CARD), bg);
    ui.painter().rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(
            1.0_f32,
            if selected {
                Palette::ACCENT
            } else {
                lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e)
            },
        ),
        egui::StrokeKind::Inside,
    );

    let num_galley = ui.painter().layout_no_wrap(
        format!("{}", ep.episode_number),
        font_bold(20.0),
        if selected { Palette::INK } else { Palette::INK_MUTED },
    );
    ui.painter().galley(
        Pos2::new(draw_rect.left() + 22.0, draw_rect.center().y - num_galley.size().y * 0.5),
        num_galley,
        Palette::INK,
    );

    let thumb_rect = Rect::from_min_size(
        Pos2::new(draw_rect.left() + 62.0, draw_rect.center().y - 42.0),
        Vec2::new(150.0, 84.0),
    );
    ui.painter()
        .rect_filled(thumb_rect, CornerRadius::same(Radius::BADGE), Palette::ELEVATED);
    if let Some(url) = ep.still_url.as_deref() {
        if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
            let uv = cover_uv(size, thumb_rect.size());
            paint_rounded_image(
                ui,
                thumb_rect,
                tex,
                uv,
                CornerRadius::same(Radius::BADGE),
                with_alpha(Color32::WHITE, alpha),
            );
        }
    }

    let painter = ui.painter();
    if hover_e > 0.02 {
        let play_scale = 0.90 + 0.10 * hover_e;
        painter.circle_filled(
            thumb_rect.center(),
            17.0 * play_scale,
            Color32::from_rgba_unmultiplied(10, 10, 13, (210.0 * hover_e) as u8),
        );
        paint_icon(
            painter,
            Rect::from_center_size(
                thumb_rect.center() + Vec2::new(1.0, 0.0),
                Vec2::splat(13.0 * play_scale),
            ),
            Icon::Play,
            with_alpha(Palette::INK, hover_e),
        );
    }

    let text_x = thumb_rect.right() + 18.0;
    let text_top = draw_rect.center().y - text_block_h * 0.5;
    let title_h = title_g.size().y;
    painter.galley(Pos2::new(text_x, text_top), title_g, Palette::INK);

    if let Some(rt) = ep.runtime.filter(|r| *r > 0) {
        let rt_g = painter.layout_no_wrap(format!("{rt}m"), font_regular(13.0), Palette::INK_MUTED);
        painter.galley(
            Pos2::new(draw_rect.right() - rt_g.size().x - 20.0, text_top + 2.0),
            rt_g,
            Palette::INK_MUTED,
        );
    }

    painter.galley(Pos2::new(text_x, text_top + title_h + 6.0), ov_g, Palette::INK_SECONDARY);

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}

fn stream_source_row(
    ui: &mut egui::Ui,
    src: &StreamSource,
    idx: usize,
    width: f32,
    dt: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(("src_row", &src.id, idx));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 58.0), egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 16.0, 13.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);

    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.008 * press_e));
    let painter = ui.painter();
    painter.rect_filled(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        lerp_color(Palette::SURFACE, Palette::ELEVATED_HOVER, hover_e),
    );
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::CARD),
        Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e)),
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

    let right_reserve = 215.0;
    let avail_label_w = (draw_rect.right() - x - right_reserve).max(90.0);
    let max_chars = ((avail_label_w / 7.5).floor() as usize).clamp(14, 96);
    let raw_label = src
        .filename
        .as_deref()
        .unwrap_or(&src.title)
        .lines()
        .next()
        .unwrap_or(&src.title);
    let title_g = painter.layout_no_wrap(
        truncate_chars(raw_label, max_chars),
        font_regular(13.5),
        Palette::INK,
    );
    painter.galley(
        Pos2::new(x + 6.0, draw_rect.center().y - title_g.size().y * 0.5),
        title_g,
        Palette::INK,
    );

    let size_text = src.size_label.as_deref().unwrap_or("-");
    let meta = format!("{size_text}   ·   {} peers", src.seeders);
    let meta_g = painter.layout_no_wrap(meta, font_bold(12.5), Palette::EMERALD);
    painter.galley(
        Pos2::new(
            draw_rect.right() - meta_g.size().x - 46.0,
            draw_rect.center().y - meta_g.size().y * 0.5,
        ),
        meta_g,
        Palette::EMERALD,
    );

    paint_icon(
        painter,
        Rect::from_center_size(
            Pos2::new(draw_rect.right() - 22.0, draw_rect.center().y),
            Vec2::splat(13.0),
        ),
        Icon::Play,
        lerp_color(Palette::INK_MUTED, Palette::INK, hover_e),
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}