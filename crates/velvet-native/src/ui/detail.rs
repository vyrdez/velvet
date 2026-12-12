use std::collections::HashSet;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::{EpisodeItem, HomeFeed, MediaItem, StreamSource, UserRating};

use crate::app::{Screen, StreamFilter, VelvetApp, best_source_for_quality};
use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::{cover_uv, cover_uv_biased};

use crate::motion::{animate_exp_bool, exp_decay, is_reduced_motion};
use crate::storage::PreferredQuality;
use crate::theme::{
    BTN_RADIUS, GUTTER_X, HARBOR_HAIRLINE, HARBOR_SURFACE, Palette, Radius, cinema_button,
    font_bold, font_regular, lerp_color, measure_badge, paint_badge, paint_rounded_image,
    padded_section, paint_vertical_gradient, truncate_chars, with_alpha,
};

/// Computes the full-width 16:9 FBO size `(fbo_w, fbo_h)` for the Detail hero trailer
/// and the hero stage height clamped cleanly to the viewport.
pub fn detail_hero_media_size(avail_w: f32, screen_h: f32) -> (f32, f32) {
    let fbo_w = avail_w.max(320.0);
    let fbo_h = (fbo_w * 9.0 / 16.0).max(180.0);
    let _ = screen_h;
    (fbo_w, fbo_h)
}

pub fn detail_hero_stage_height(avail_w: f32, screen_h: f32) -> f32 {
    let max_h = (screen_h - 110.0).clamp(460.0, 620.0);
    (avail_w * 0.45).clamp(460.0, 620.0).min(max_h)
}

/// Smooth multi-stop horizontal gradient scrim using a single shared-vertex `egui::epaint::Mesh`
/// (zero overlapping strips, zero banding).
fn paint_horizontal_scrim(painter: &egui::Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || stops.len() < 2 {
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;
    for (i, &(t, color)) in stops.iter().enumerate() {
        let x = rect.left() + rect.width() * t.clamp(0.0, 1.0);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x, rect.top()),
            uv: white_uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(x, rect.bottom()),
            uv: white_uv,
            color,
        });
        if i > 0 {
            let base = ((i - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Smooth multi-stop vertical gradient scrim using a single shared-vertex `egui::epaint::Mesh`
/// (zero overlapping strips, zero banding).
fn paint_vertical_scrim(painter: &egui::Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || stops.len() < 2 {
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;
    for (i, &(t, color)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * t.clamp(0.0, 1.0);
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.left(), y),
            uv: white_uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: Pos2::new(rect.right(), y),
            uv: white_uv,
            color,
        });
        if i > 0 {
            let base = ((i - 1) * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base + 1, base + 3, base + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints single-line hero metadata text with a subtle drop shadow for legibility over bright frames.
fn paint_shadowed_inline(
    ui: &mut egui::Ui,
    text: impl Into<String>,
    font: egui::FontId,
    color: Color32,
    shadow_offset: Vec2,
    shadow_alpha: u8,
) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), font, Color32::PLACEHOLDER);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    let shadow = Color32::from_rgba_unmultiplied(0, 0, 0, shadow_alpha);
    ui.painter()
        .galley(rect.min + shadow_offset, galley.clone(), shadow);
    ui.painter().galley(rect.min, galley, color);
}

pub fn render_detail(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let lang = app.app_language().to_owned();
    let accent = app.accent_color();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_live_accent"), accent));
    let canvas_bg =
        crate::theme::surface_canvas_color(&app.settings_page.harbor.surface_theme);
    let force_show_sources = app
        .detail
        .as_ref()
        .map(|d| d.force_show_sources)
        .unwrap_or(false);
    let mut scroll_to_sources_now = app
        .detail
        .as_ref()
        .map(|d| d.scroll_to_sources)
        .unwrap_or(false);
    let show_sources = app.store.settings.show_sources_in_detail || force_show_sources;
    let preferred_quality = app.store.settings.preferred_quality;
    let trailer_autoplay_enabled = app.settings_page.harbor.detail_trailer_autoplay;
    let show_imdb = app.settings_page.harbor.show_imdb_badge;
    let show_tmdb = app.settings_page.harbor.show_tmdb_badge;
    let ask_source_mode = app
        .settings_page
        .harbor
        .play_behavior
        .eq_ignore_ascii_case("ask_source");

    // Update dwell auto-play trailer state & smooth fade animations before rendering
    if let Some(d) = app.detail.as_mut() {
        let scrolled_away = app.detail_scroll_y > 140.0;
        let at_top = app.detail_scroll_y < 80.0;

        if scrolled_away {
            if d.trailer_playing {
                if let Some(mpv) = &app.mpv {
                    mpv.set_pause(true);
                }
                d.trailer_playing = false;
            }
            if scrolled_away {
                d.trailer_dwell_started_at = Instant::now();
            }
        } else if trailer_autoplay_enabled && at_top && !d.trailer_user_paused && !d.autoplay_when_ready {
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
                    let rem = (3.5 - dwell_secs).max(0.05);
                    ctx.request_repaint_after(Duration::from_secs_f32(rem));
                }
            } else if d.trailer_resolving {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }

        if d.trailer_loaded && d.trailer_playing {
            if !d.trailer_ready_frames
                && let Some(mpv) = &app.mpv
                    && mpv.is_video_ready() {
                        d.trailer_ready_frames = true;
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

    let detail_failed = app.detail_error.is_some()
        && match app.detail.as_ref() {
            None => true,
            Some(d) => d.detail.is_none() && !d.loading,
        };
    if detail_failed {
        let err = app.detail_error.clone().unwrap_or_default();
        render_detail_error_card(app, ui, full_rect, &err);
        return;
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

    let reduced = is_reduced_motion(&ctx);
    let detail_entry_key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        stub.id.hash(&mut h);
        stub.media_type.hash(&mut h);
        entered_at.hash(&mut h);
        h.finish()
    };
    let (enter_e, enter_offset_y) = crate::theme::page_entry_progress(
        &ctx,
        egui::Id::new("page_entry_detail"),
        detail_entry_key,
        0.20,
    );
    let details_vis = (1.0 - trailer_ui_fade).clamp(0.0, 1.0);

    let pad_x = GUTTER_X;

    let mut action_back = false;
    let mut action_play_best = false;
    let mut action_toggle_list = false;
    let mut action_set_rating: Option<Option<UserRating>> = None;
    let mut action_toggle_trailer = false;
    let mut action_toggle_trailer_mute = false;
    let mut action_play_source: Option<StreamSource> = None;
    let mut action_change_season: Option<u32> = None;
    let mut action_select_episode: Option<(EpisodeItem, bool)> = None;
    let mut action_change_filter: Option<StreamFilter> = None;

    let in_watchlist = app.store.is_in_watchlist(&stub.media_type, stub.id);
    let current_rating = app.get_media_rating(&stub.media_type, stub.id);

    let scroll_out = crate::theme::with_floating_cinema_scrollbar(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(format!("detail_scroll_{}", stub.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
            ui.multiply_opacity(enter_e);

            // =========================================================================
            // 1. FULL-BLEED TOP-FLUSH CINEMA HERO + AUTO-PLAY TRAILER (BOTTOM GRADIENT ONLY)
            // =========================================================================
            let hero_h = detail_hero_stage_height(full_rect.width(), ctx.screen_rect().height());
            let (hero_rect, hero_resp) =
                ui.allocate_exact_size(Vec2::new(full_rect.width(), hero_h), egui::Sense::click());
            let painter = ui.painter_at(hero_rect);
            painter.rect_filled(hero_rect, 0.0, canvas_bg);

            let backdrop_url = detail_opt
                .as_ref()
                .and_then(|d| d.backdrop_url.as_deref())
                .or(stub.backdrop_url.as_deref());

            if let Some(url) = backdrop_url {
                // Off-thread pre-blurred ambient backdrop (<= 320px wide, 0ms UI thread blocking)
                if let Some((btex, bsize, balpha)) = app.images.get_or_load_blurred(&ctx, url) {
                    let buv = cover_uv_biased(bsize, hero_rect.size(), 0.08);
                    painter.image(btex, hero_rect, buv, with_alpha(Color32::WHITE, balpha * 0.65 * enter_e));
                }
                if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                    // Frame wallpaper upper-weighted (y_bias = 0.08) so faces/heads aren't cropped at top edge
                    let uv = cover_uv_biased(size, hero_rect.size(), 0.08);
                    painter.image(tex, hero_rect, uv, with_alpha(Color32::WHITE, alpha * enter_e));
                }
            }

            // Shared-element card -> Detail hero rect/texture morph overlay (280ms ease-out; <=150ms fade reduced)
            if let Some(morph) = app.shared_morph.clone() {
                let morph_tex = morph
                    .image_url
                    .as_deref()
                    .and_then(|u| app.images.get_or_load(&ctx, u))
                    .map(|(t, s, _)| (t, s));
                if morph.paint(ui, hero_rect, morph_tex, reduced) {
                    ctx.request_repaint();
                } else {
                    app.shared_morph = None;
                }
            }

            // Crossfade live trailer into the EXACT SAME hero_rect height (zero height/gradient jump!)
            if trailer_loaded && trailer_video_alpha > 0.01
                && let Some(mpv) = &app.mpv
                    && mpv.texture_id != egui::TextureId::User(0) {
                        let (raw_top_bar, raw_bot_bar) = mpv.detected_letterbox;
                        let active_frac = (1.0 - raw_top_bar - raw_bot_bar).clamp(0.45, 1.0);
                        let src_w = mpv.fbo_size.0.max(1) as f32;
                        let src_h = (mpv.fbo_size.1.max(1) as f32) * active_frac;
                        let sub_uv = cover_uv_biased(Vec2::new(src_w, src_h), hero_rect.size(), 0.20);
                        let uv = Rect::from_min_max(
                            Pos2::new(sub_uv.min.x, raw_top_bar + sub_uv.min.y * active_frac),
                            Pos2::new(sub_uv.max.x, raw_top_bar + sub_uv.max.y * active_frac),
                        );
                        painter.image(
                            mpv.texture_id,
                            hero_rect,
                            uv,
                            with_alpha(Color32::WHITE, trailer_video_alpha * enter_e),
                        );
                    }

            // Cinema-grade multi-stop scrims (Netflix / Apple TV+ legibility over pure white backdrops):
            // 1. Left-to-right directional scrim (softens gently while full-bleed trailer plays)
            let scrim_l = 0.25 + 0.75 * details_vis;
            paint_horizontal_scrim(
                &painter,
                hero_rect,
                &[
                    (0.00, Color32::from_rgba_unmultiplied(10, 10, 14, (165.0 * scrim_l).round() as u8)),
                    (0.26, Color32::from_rgba_unmultiplied(10, 10, 14, (125.0 * scrim_l).round() as u8)),
                    (0.44, Color32::from_rgba_unmultiplied(10, 10, 14, (62.0 * scrim_l).round() as u8)),
                    (0.60, Color32::from_rgba_unmultiplied(10, 10, 14, (10.0 * scrim_l).round() as u8)),
                    (1.00, Color32::from_rgba_unmultiplied(10, 10, 14, 0)),
                ],
            );

            // 2. Bottom-to-top cinema fade anchored strictly at hero_rect (zero jump on trailer start)
            paint_vertical_scrim(
                &painter,
                hero_rect,
                &[
                    (0.55, Color32::from_rgba_unmultiplied(10, 10, 14, 0)),
                    (0.78, Color32::from_rgba_unmultiplied(10, 10, 14, 95)),
                    (0.92, Color32::from_rgba_unmultiplied(10, 10, 14, 205)),
                    (1.00, canvas_bg),
                ],
            );

            // 3. Subtle top edge vignette (0..72px) so Back & Settings pills pop over bright skies
            let top_vig = Rect::from_min_size(
                hero_rect.min,
                Vec2::new(hero_rect.width(), 72.0_f32.min(hero_h)),
            );
            paint_vertical_gradient(
                &painter,
                top_vig,
                Color32::from_rgba_unmultiplied(10, 10, 14, 78),
                Color32::from_rgba_unmultiplied(10, 10, 14, 0),
                14,
            );

            let content_top = (hero_rect.bottom() - 372.0).max(hero_rect.top() + 70.0)
                + enter_offset_y
                + trailer_ui_fade * 14.0;
            let left_w = ((hero_rect.width() - pad_x * 2.0) * 0.56).clamp(380.0, 640.0);
            let left_rect = Rect::from_min_max(
                Pos2::new(hero_rect.left() + pad_x, content_top),
                Pos2::new(hero_rect.left() + pad_x + left_w, hero_rect.bottom() - 74.0),
            );

            let mut clicked_overlay_control = false;

            if details_vis > 0.03 {
                let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
                left_ui.set_opacity(details_vis * enter_e);
                left_ui.vertical(|ui| {
                    let mut painted_logo = false;
                    if let Some(logo_url) = detail_opt.as_ref().and_then(|d| d.logo_url.as_deref())
                        && let Some((tex, img_size, alpha)) = app.images.get_or_load(&ctx, logo_url) {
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

                    if !painted_logo {
                        let title = detail_opt
                            .as_ref()
                            .map(|d| d.title.as_str())
                            .unwrap_or(&stub.title);
                        let mut job = egui::text::LayoutJob::default();
                        job.wrap.max_width = ui.available_width();
                        job.append(
                            title,
                            0.0,
                            egui::TextFormat {
                                font_id: font_bold(42.0),
                                color: Color32::PLACEHOLDER,
                                extra_letter_spacing: -0.8,
                                ..Default::default()
                            },
                        );
                        let galley = ui.painter().layout_job(job);
                        let (trect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                        ui.painter().galley(
                            trect.min + Vec2::new(0.0, 2.0),
                            galley.clone(),
                            with_alpha(Color32::from_rgba_unmultiplied(0, 0, 0, 175), enter_e),
                        );
                        ui.painter()
                            .galley(trect.min, galley, with_alpha(Palette::INK, enter_e));
                    }

                    ui.add_space(10.0);

                    let rating = detail_opt.as_ref().map(|d| d.rating).unwrap_or(stub.rating);
                    let imdb_rating = detail_opt
                        .as_ref()
                        .and_then(|d| d.imdb_rating)
                        .or(stub.imdb_rating);
                    let imdb_votes = detail_opt
                        .as_ref()
                        .and_then(|d| d.imdb_votes)
                        .or(stub.imdb_votes);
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
                        let hero_meta_secondary = Color32::from_rgb(220, 220, 228);
                        let hero_emerald = Color32::from_rgb(74, 222, 128);
                        if show_tmdb {
                            paint_shadowed_inline(
                                ui,
                                format!("{match_pct}% Match"),
                                font_bold(14.5),
                                hero_emerald,
                                Vec2::new(0.0, 1.0),
                                175,
                            );
                        }

                        if show_imdb && let Some(imdb) = imdb_rating {
                            let imdb_sz = measure_badge(ui.painter(), "IMDb");
                            let score_txt = velvet_core::imdb::format_imdb_badge(imdb, imdb_votes);
                            let score_galley = ui.painter().layout_no_wrap(
                                score_txt,
                                font_bold(13.5),
                                Color32::PLACEHOLDER,
                            );
                            let total_w = imdb_sz.x + 6.0 + score_galley.size().x;
                            let total_h = imdb_sz.y.max(score_galley.size().y);
                            let (imdb_rect, _) = ui.allocate_exact_size(
                                Vec2::new(total_w, total_h),
                                egui::Sense::hover(),
                            );
                            paint_badge(
                                ui.painter(),
                                Pos2::new(imdb_rect.left(), imdb_rect.center().y - imdb_sz.y * 0.5),
                                "IMDb",
                                Color32::from_rgb(12, 12, 14),
                                Palette::GOLD,
                                None,
                            );
                            let score_pos = Pos2::new(
                                imdb_rect.left() + imdb_sz.x + 6.0,
                                imdb_rect.center().y - score_galley.size().y * 0.5,
                            );
                            ui.painter().galley(
                                score_pos + Vec2::new(0.0, 1.0),
                                score_galley.clone(),
                                Color32::from_rgba_unmultiplied(0, 0, 0, 175),
                            );
                            ui.painter().galley(score_pos, score_galley, Palette::INK);
                        }

                        if let Some(y) = year {
                            paint_shadowed_inline(
                                ui,
                                y,
                                font_regular(14.0),
                                hero_meta_secondary,
                                Vec2::new(0.0, 1.0),
                                175,
                            );
                        }

                        if let Some(mins) = runtime.filter(|m| *m > 0) {
                            let h = mins / 60;
                            let m = mins % 60;
                            let rt = if h > 0 { format!("{h}h {m}m") } else { format!("{m}m") };
                            paint_shadowed_inline(
                                ui,
                                rt,
                                font_regular(14.0),
                                hero_meta_secondary,
                                Vec2::new(0.0, 1.0),
                                175,
                            );
                        } else if let Some(d) = detail_opt.as_ref()
                            && !d.seasons.is_empty() {
                                let count = d.seasons.iter().filter(|s| s.season_number >= 1).count();
                                let lbl = if count == 1 {
                                    "1 Season".to_owned()
                                } else {
                                    format!("{count} Seasons")
                                };
                                paint_shadowed_inline(
                                    ui,
                                    lbl,
                                    font_regular(14.0),
                                    hero_meta_secondary,
                                    Vec2::new(0.0, 1.0),
                                    175,
                                );
                            }

                        let q_badge_txt = if has_4k { "4K" } else { "HD" };
                        let b1_sz = measure_badge(ui.painter(), q_badge_txt);
                        let (b1_rect, _) = ui.allocate_exact_size(b1_sz, egui::Sense::hover());
                        paint_badge(
                            ui.painter(),
                            Pos2::new(b1_rect.left(), b1_rect.center().y - b1_sz.y * 0.5),
                            q_badge_txt,
                            Palette::INK,
                            Color32::from_rgba_unmultiplied(12, 12, 16, 155),
                            Some(Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
                        );

                        if has_hdr {
                            let b2_sz = measure_badge(ui.painter(), "HDR");
                            let (b2_rect, _) = ui.allocate_exact_size(b2_sz, egui::Sense::hover());
                            paint_badge(
                                ui.painter(),
                                Pos2::new(b2_rect.left(), b2_rect.center().y - b2_sz.y * 0.5),
                                "HDR",
                                Palette::GOLD,
                                Color32::from_rgba_unmultiplied(12, 12, 16, 155),
                                Some(Color32::from_rgba_unmultiplied(245, 197, 24, 150)),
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
                            .color(Color32::from_rgb(232, 232, 240)),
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
                                        .color(Color32::from_rgb(206, 206, 216)),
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
                                            .color(Color32::from_rgb(166, 166, 178)),
                                    );
                                    ui.label(
                                        egui::RichText::new(names.join(" · "))
                                            .font(font_regular(13.0))
                                            .color(Color32::from_rgb(224, 224, 234)),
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
                                            .color(Color32::from_rgb(166, 166, 178)),
                                    );
                                    ui.label(
                                        egui::RichText::new(d.genres.join(" · "))
                                            .font(font_regular(13.0))
                                            .color(Color32::from_rgb(224, 224, 234)),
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
                let reduced = is_reduced_motion(&ctx);

                if trailer_loaded && trailer_playing {
                    let mute_rect = Rect::from_center_size(
                        Pos2::new(right_edge - 18.0, ctrl_y),
                        Vec2::splat(36.0),
                    );
                    let mid = ui.make_persistent_id("detail_trailer_mute");
                    let mresp = ui.interact(mute_rect, mid, egui::Sense::click());
                    let mhov = if reduced {
                        if mresp.hovered() { 1.0 } else { 0.0 }
                    } else {
                        animate_exp_bool(&ctx, mid.with("h"), mresp.hovered(), 18.0, 14.0, dt)
                    };
                    let mprs = if reduced {
                        0.0
                    } else {
                        animate_exp_bool(
                            &ctx,
                            mid.with("p"),
                            mresp.is_pointer_button_down_on(),
                            28.0,
                            22.0,
                            dt,
                        )
                    };
                    let mscale = 1.0 - 0.05 * mprs;
                    let ma = (18.0 + 18.0 * mhov).round() as u8;
                    painter.circle_filled(
                        mute_rect.center(),
                        18.0 * mscale,
                        Color32::from_rgba_premultiplied(ma, ma, ma, ma),
                    );
                    paint_icon(
                        &painter,
                        Rect::from_center_size(mute_rect.center(), Vec2::splat(16.0 * mscale)),
                        if trailer_muted { Icon::VolumeMute } else { Icon::VolumeHigh },
                        Color32::WHITE,
                    );
                    if mresp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if mresp.hovered() || mresp.clicked() {
                        clicked_overlay_control = true;
                    }
                    if mresp.clicked() {
                        action_toggle_trailer_mute = true;
                    }
                    right_edge -= 46.0;
                }

                let hint_state = if trailer_playing && trailer_ready_frames {
                    Some((Icon::Pause, "Trailer · Click to pause"))
                } else if trailer_user_paused {
                    Some((Icon::Play, "Trailer paused · Click to resume"))
                } else {
                    None
                };
                if let Some((glyph, txt)) = hint_state {
                    let text_col = Color32::from_rgba_unmultiplied(245, 245, 250, 232);
                    let g = painter.layout_no_wrap(txt.to_owned(), font_regular(12.0), text_col);
                    let icon_w = 10.0;
                    let icon_gap = 7.0;
                    let pw = g.size().x + icon_w + icon_gap + 24.0;
                    let ph = 30.0;
                    let prect = Rect::from_min_size(
                        Pos2::new(right_edge - pw, ctrl_y - ph * 0.5),
                        Vec2::new(pw, ph),
                    );
                    let pid = ui.make_persistent_id("detail_trailer_pill");
                    let presp = ui.interact(prect, pid, egui::Sense::click());
                    let phov = if reduced {
                        if presp.hovered() { 1.0 } else { 0.0 }
                    } else {
                        animate_exp_bool(&ctx, pid.with("h"), presp.hovered(), 18.0, 14.0, dt)
                    };
                    let pprs = if reduced {
                        0.0
                    } else {
                        animate_exp_bool(
                            &ctx,
                            pid.with("p"),
                            presp.is_pointer_button_down_on(),
                            28.0,
                            22.0,
                            dt,
                        )
                    };
                    let pscale = 1.0 - 0.03 * pprs;
                    let draw_prect = Rect::from_center_size(prect.center(), prect.size() * pscale);
                    let pa = (16.0 + 16.0 * phov).round() as u8;
                    painter.rect_filled(
                        draw_prect,
                        CornerRadius::same(16),
                        Color32::from_rgba_premultiplied(pa, pa, pa, pa),
                    );
                    let content_col = lerp_color(text_col, Color32::WHITE, phov);
                    let icon_cx = draw_prect.left() + 12.0 + icon_w * 0.5;
                    paint_icon(
                        &painter,
                        Rect::from_center_size(
                            Pos2::new(icon_cx, draw_prect.center().y),
                            Vec2::splat(icon_w * pscale),
                        ),
                        glyph,
                        content_col,
                    );
                    painter.galley(
                        Pos2::new(
                            draw_prect.left() + 12.0 + icon_w + icon_gap,
                            draw_prect.center().y - g.size().y * 0.5,
                        ),
                        g,
                        content_col,
                    );
                    if presp.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if presp.hovered() || presp.clicked() {
                        clicked_overlay_control = true;
                    }
                    if presp.clicked() {
                        action_toggle_trailer = true;
                    }
                }
            }

            // Persistent Play / Resume + My List + 3-state Rating bar anchored cleanly at bottom-left of hero (never fades during trailer!)
            let tv_play_target: Option<(u32, u32, Option<f64>, String)> =
                if stub.media_type == "tv" {
                    let profile_id = app.store.active_profile_id.unwrap_or(1);
                    let hist_len = app.store.history.len();
                    let hist_ts = app
                        .store
                        .history
                        .first()
                        .map(|h| h.updated_at as i64)
                        .unwrap_or(0);
                    let cache_id = egui::Id::new("velvet_detail_latest_show_progress");
                    let cached = ctx.data(|d| {
                        d.get_temp::<(i64, u64, usize, i64, Option<(u32, u32, f64, f64)>)>(cache_id)
                    });
                    let latest_progress = match cached {
                        Some((p, sid, hl, ht, val))
                            if p == profile_id && sid == stub.id && hl == hist_len && ht == hist_ts =>
                        {
                            val
                        }
                        _ => {
                            let fetched = app
                                .store
                                .store
                                .latest_show_progress(profile_id, stub.id)
                                .ok()
                                .flatten()
                                .and_then(|entry| {
                                    Some((
                                        entry.season?,
                                        entry.episode?,
                                        entry.position_secs,
                                        entry.duration_secs,
                                    ))
                                });
                            ctx.data_mut(|d| {
                                d.insert_temp(
                                    cache_id,
                                    (profile_id, stub.id, hist_len, hist_ts, fetched),
                                );
                            });
                            fetched
                        }
                    };

                    if let Some((s, e, pos, dur)) = latest_progress {
                        let ratio = if dur > 0.0 { pos / dur } else { 0.0 };
                        if ratio < 0.90 {
                            Some((s, e, Some(pos), format!("Resume S{s}:E{e}")))
                        } else {
                            let next_in_loaded = episodes
                                .iter()
                                .filter(|ep| ep.season_number == s && ep.episode_number > e)
                                .min_by_key(|ep| ep.episode_number)
                                .map(|ep| (ep.season_number, ep.episode_number));
                            let next_from_seasons = detail_opt.as_ref().and_then(|d| {
                                if d.seasons
                                    .iter()
                                    .any(|ss| ss.season_number == s && ss.episode_count > e)
                                {
                                    Some((s, e + 1))
                                } else if d.seasons.iter().any(|ss| ss.season_number == s + 1) {
                                    Some((s + 1, 1))
                                } else {
                                    None
                                }
                            });
                            let (next_s, next_e) =
                                next_in_loaded.or(next_from_seasons).unwrap_or((s, e));
                            Some((
                                next_s,
                                next_e,
                                Some(0.0),
                                format!("Play S{next_s}:E{next_e}"),
                            ))
                        }
                    } else {
                        Some((1, 1, None, "Play S1:E1".to_owned()))
                    }
                } else {
                    None
                };

            let movie_resume_secs = if stub.media_type != "tv" {
                app.store.resume_position(&stub.media_type, stub.id, None, None)
            } else {
                None
            };

            let action_bar_w = (hero_rect.width() - pad_x * 2.0).max(330.0);
            let action_bar_rect = Rect::from_min_size(
                Pos2::new(hero_rect.left() + pad_x, hero_rect.bottom() - 60.0),
                Vec2::new(action_bar_w, 46.0),
            );
            {
                let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(action_bar_rect));
                bar_ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let _ = loading_streams;
                    let play_lbl: String = if let Some((_, _, _, ref tv_lbl)) = tv_play_target {
                        tv_lbl.clone()
                    } else if movie_resume_secs.is_some() {
                        crate::i18n::tr(&lang, "detail.resume").to_owned()
                    } else {
                        crate::i18n::tr(&lang, "detail.play").to_owned()
                    };
                    let play_text_w = ui
                        .painter()
                        .layout_no_wrap(play_lbl.clone(), font_bold(15.0), Palette::INK)
                        .size()
                        .x;
                    let play_btn_w = (play_text_w + 62.0).max(148.0);
                    let play_resp = cinema_button(
                        ui,
                        "detail_play",
                        Some(Icon::Play),
                        &play_lbl,
                        true,
                        Vec2::new(play_btn_w, 46.0),
                    );
                    if play_resp.hovered() || play_resp.clicked() {
                        clicked_overlay_control = true;
                    }
                    if play_resp.clicked() {
                        action_play_best = true;
                    }
                    let (list_icon, list_label) = if in_watchlist {
                        (Icon::Check, crate::i18n::tr(&lang, "detail.in_list"))
                    } else {
                        (Icon::Plus, crate::i18n::tr(&lang, "detail.my_list"))
                    };
                    let list_resp = glass_my_list_button(
                        ui,
                        "detail_list",
                        list_icon,
                        list_label,
                        in_watchlist,
                        dt,
                    );
                    if list_resp.hovered() || list_resp.clicked() {
                        clicked_overlay_control = true;
                    }
                    if list_resp.clicked() {
                        action_toggle_list = true;
                    }

                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for rating_opt in [
                        UserRating::NotForMe,
                        UserRating::Like,
                        UserRating::Love,
                    ] {
                        let is_active = current_rating == Some(rating_opt);
                        let resp = rating_icon_button(
                            ui,
                            &format!("detail_rate_{}_{}", stub.id, rating_opt.as_str()),
                            rating_opt,
                            is_active,
                            dt,
                        );
                        if resp.hovered() || resp.clicked() {
                            clicked_overlay_control = true;
                        }
                        if resp.clicked() {
                            let next_rating = if is_active { None } else { Some(rating_opt) };
                            action_set_rating = Some(next_rating);
                        }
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
            if stub.media_type == "tv"
                && let Some(d) = detail_opt.as_ref() {
                    let seasons: Vec<_> = d.seasons.iter().filter(|s| s.season_number >= 1).collect();
                    if !seasons.is_empty() {
                        ui.add_space(28.0);
                        padded_section(ui, pad_x, |ui, content_w| {
                            ui.label(
                                egui::RichText::new(crate::i18n::tr(&lang, "detail.episodes"))
                                    .font(font_bold(22.0))
                                    .color(Palette::INK),
                            );
                            ui.add_space(12.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                for s in &seasons {
                                    let active = s.season_number == selected_season;
                                    if detail_accent_pill(
                                        ui,
                                        &format!("season_pill_{}", s.season_number),
                                        &format!("Season {}", s.season_number),
                                        active,
                                        accent,
                                        dt,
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
                                    accent,
                                    ctx.input(|i| i.time),
                                );
                                ctx.request_repaint();
                            } else {
                                let (season_alpha, season_y) = crate::theme::page_entry_progress(
                                    &ctx,
                                    egui::Id::new(("detail_season_entry", stub.id)),
                                    selected_season as u64,
                                    0.16,
                                );
                                ui.scope(|ui| {
                                    ui.multiply_opacity(season_alpha);
                                    if season_y > 0.01 {
                                        ui.add_space(season_y);
                                    }
                                    for ep in &episodes {
                                        let is_sel = selected_episode
                                            .as_ref()
                                            .map(|e| {
                                                e.season_number == ep.season_number
                                                    && e.episode_number == ep.episode_number
                                            })
                                            .unwrap_or(false);
                                        if episode_row(
                                            app,
                                            ui,
                                            &stub.media_type,
                                            stub.id,
                                            ep,
                                            is_sel,
                                            content_w,
                                            dt,
                                        ) {
                                            action_select_episode =
                                                Some((ep.clone(), !show_sources));
                                        }
                                        ui.add_space(8.0);
                                    }
                                });
                            }
                        });
                    }
                }

            // =========================================================================
            // 3. OPTIONAL SERVER / SOURCE PICKER (HIDDEN BY DEFAULT, TOGGLE IN SETTINGS)
            // =========================================================================
            if show_sources {
                ui.add_space(32.0);
                if scroll_to_sources_now {
                    ui.scroll_to_cursor(Some(egui::Align::TOP));
                    scroll_to_sources_now = false;
                    if let Some(d) = app.detail.as_mut() {
                        d.scroll_to_sources = false;
                    }
                }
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
                            if detail_accent_pill(
                                ui,
                                &format!("src_filter_{:?}", f),
                                label,
                                active,
                                accent,
                                dt,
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
                                accent,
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
                            if stream_source_row(ui, src, idx, content_w, accent, dt) {
                                action_play_source = Some((*src).clone());
                            }
                            ui.add_space(8.0);
                        }
                    }
                });
            }

            // =========================================================================
            // 4. HOME-STYLE POSTER RAILS: "MORE LIKE THIS" + GENRE & ACCLAIMED DISCOVERY
            // =========================================================================
            if let Some(d) = detail_opt.as_ref() {
                let mut shown_keys: HashSet<(String, u64)> = HashSet::new();
                shown_keys.insert((d.media_type.clone(), d.id));

                let mlt_items = collect_detail_rail_items(
                    &d.recommendations,
                    &app.hidden_keys,
                    &mut shown_keys,
                    30,
                );
                if !mlt_items.is_empty() {
                    ui.add_space(28.0);
                    crate::ui::home::render_media_rail_with_subtitle(
                        app,
                        ui,
                        &format!("detail_mlt_{}", d.id),
                        crate::i18n::tr(&lang, "detail.similar"),
                        None,
                        &mlt_items,
                        dt,
                    );
                }

                if let Some(feed) = app.home_feed.clone() {
                    let is_tv = d.media_type == "tv";
                    let (genre_title, genre_source) =
                        pick_detail_genre_rail(&feed, is_tv, &d.genres);
                    let genre_items = collect_detail_rail_items(
                        genre_source,
                        &app.hidden_keys,
                        &mut shown_keys,
                        24,
                    );
                    if !genre_items.is_empty() {
                        ui.add_space(28.0);
                        crate::ui::home::render_media_rail_with_subtitle(
                            app,
                            ui,
                            &format!("detail_genre_{}", d.id),
                            genre_title,
                            None,
                            &genre_items,
                            dt,
                        );
                    }

                    let acclaimed_source = if is_tv {
                        &feed.top_rated_tv
                    } else {
                        &feed.top_rated_movies
                    };
                    let acclaimed_items = collect_detail_rail_items(
                        acclaimed_source,
                        &app.hidden_keys,
                        &mut shown_keys,
                        24,
                    );
                    if !acclaimed_items.is_empty() {
                        ui.add_space(28.0);
                        crate::ui::home::render_media_rail_with_subtitle(
                            app,
                            ui,
                            &format!("detail_acclaimed_{}", d.id),
                            "Critically Acclaimed",
                            None,
                            &acclaimed_items,
                            dt,
                        );
                    }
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
        })
    });

    app.detail_scroll_y = scroll_out.state.offset.y;

    // Floating Top-Left Back Button with smooth 104px scroll scrim
    let top_scrim_t = (app.detail_scroll_y / 72.0).clamp(0.0, 1.0);
    let top_scrim_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 104.0));
    let top_bar_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 72.0));
    egui::Area::new(egui::Id::new("detail_top_controls"))
        .fixed_pos(full_rect.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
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
                        if crate::theme::transparent_back_button(ui, "detail_back").clicked() {
                            action_back = true;
                        }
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
    } else if action_toggle_list {
        app.store.toggle_watchlist(stub);
    } else if let Some(next_rating) = action_set_rating {
        app.set_media_rating(&stub, next_rating);
    } else if action_play_best {
        if stub.media_type == "tv" {
            let (target_s, target_e, target_resume) = {
                let profile_id = app.store.active_profile_id.unwrap_or(1);
                let latest = app
                    .store
                    .store
                    .latest_show_progress(profile_id, stub.id)
                    .ok()
                    .flatten()
                    .and_then(|entry| {
                        Some((
                            entry.season?,
                            entry.episode?,
                            entry.position_secs,
                            entry.duration_secs,
                        ))
                    });
                if let Some((s, e, pos, dur)) = latest {
                    let ratio = if dur > 0.0 { pos / dur } else { 0.0 };
                    if ratio < 0.90 {
                        (s, e, Some(pos))
                    } else {
                        let next_in_loaded = episodes
                            .iter()
                            .filter(|ep| ep.season_number == s && ep.episode_number > e)
                            .min_by_key(|ep| ep.episode_number)
                            .map(|ep| (ep.season_number, ep.episode_number));
                        let next_from_seasons = detail_opt.as_ref().and_then(|d| {
                            if d.seasons
                                .iter()
                                .any(|ss| ss.season_number == s && ss.episode_count > e)
                            {
                                Some((s, e + 1))
                            } else if d.seasons.iter().any(|ss| ss.season_number == s + 1) {
                                Some((s + 1, 1))
                            } else {
                                None
                            }
                        });
                        let (ns, ne) = next_in_loaded.or(next_from_seasons).unwrap_or((s, e));
                        (ns, ne, Some(0.0))
                    }
                } else {
                    (1, 1, None)
                }
            };
            let selected_matches_target = selected_episode
                .as_ref()
                .is_some_and(|ep| ep.season_number == target_s && ep.episode_number == target_e);
            if !selected_matches_target {
                let target_ep = episodes
                    .iter()
                    .find(|ep| ep.season_number == target_s && ep.episode_number == target_e)
                    .cloned()
                    .unwrap_or_else(|| velvet_core::models::EpisodeItem {
                        episode_number: target_e,
                        season_number: target_s,
                        name: format!("Episode {target_e}"),
                        overview: String::new(),
                        still_url: None,
                        air_date: None,
                        runtime: None,
                        rating: 0.0,
                    });
                if selected_season != target_s {
                    app.load_season(stub.id, target_s, &ctx);
                }
                app.select_episode_and_resolve(target_ep, !ask_source_mode, &ctx);
                if ask_source_mode
                    && let Some(d) = app.detail.as_mut()
                {
                    d.force_show_sources = true;
                    d.scroll_to_sources = true;
                }
            } else if ask_source_mode {
                if let Some(d) = app.detail.as_mut() {
                    d.force_show_sources = true;
                    d.scroll_to_sources = true;
                }
            } else if !streams.is_empty() {
                if preferred_quality == PreferredQuality::Auto {
                    app.start_auto_playback(stub, selected_episode, streams, target_resume, &ctx);
                } else if let Some(best) = best_source_for_quality(&streams, preferred_quality) {
                    app.start_playback(
                        stub,
                        selected_episode,
                        best,
                        preferred_quality,
                        streams,
                        target_resume,
                        &ctx,
                    );
                }
            } else if let Some(d) = app.detail.as_mut() {
                d.autoplay_when_ready = true;
            }
        } else if ask_source_mode {
            if let Some(d) = app.detail.as_mut() {
                d.force_show_sources = true;
                d.scroll_to_sources = true;
            }
        } else if !streams.is_empty() {
            let resume_secs = app.store.resume_position(&stub.media_type, stub.id, None, None);
            if preferred_quality == PreferredQuality::Auto {
                app.start_auto_playback(stub, selected_episode, streams, resume_secs, &ctx);
            } else if let Some(best) = best_source_for_quality(&streams, preferred_quality) {
                app.start_playback(
                    stub,
                    selected_episode,
                    best,
                    preferred_quality,
                    streams,
                    resume_secs,
                    &ctx,
                );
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
    } else if let Some(f) = action_change_filter
        && let Some(d) = app.detail.as_mut()
    {
        d.filter = f;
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

fn detail_accent_pill(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    active: bool,
    accent: Color32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let font = font_bold(13.0);
    let measure = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), Palette::INK);
    let size = Vec2::new((measure.size().x + 30.0).ceil(), 34.0);
    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hov = if reduced {
        if hovered { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt)
    };
    let prs = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * prs));

    let (fill, border, fg) = if active {
        let fg = contrast_on_accent(accent);
        (accent, Color32::TRANSPARENT, fg)
    } else {
        (
            lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, hov),
            lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hov),
            lerp_color(Palette::INK_SECONDARY, Palette::INK, hov),
        )
    };

    let painter = ui.painter();
    let cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    painter.rect_filled(draw_rect, cr, fill);
    if border != Color32::TRANSPARENT {
        painter.rect_stroke(
            draw_rect,
            cr,
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
    }
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    painter.galley(draw_rect.center() - galley.size() * 0.5, galley, fg);
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Converts an opaque RGB color to a premultiplied translucent `Color32` so egui does not
/// sRGB-lift low-alpha overlays into muddy opaque grey.
fn premul_tint(c: Color32, alpha: u8) -> Color32 {
    let a = alpha as f32 / 255.0;
    Color32::from_rgba_premultiplied(
        (c.r() as f32 * a).round() as u8,
        (c.g() as f32 * a).round() as u8,
        (c.b() as f32 * a).round() as u8,
        alpha,
    )
}

/// Modern transparent Netflix-style glass button for `+ My List` / `✓ In My List`.
/// 46px height, `BTN_RADIUS` (8px) radius, `Stroke::NONE`, premultiplied glass fill, 0.97 press compression
/// — sized identically to the primary `Play` / `Resume` `cinema_button`.
fn glass_my_list_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Icon,
    label: &str,
    in_list: bool,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let live_accent = ctx
        .data(|d| d.get_temp::<Color32>(egui::Id::new("velvet_live_accent")))
        .unwrap_or(Color32::WHITE);
    let font = font_bold(15.0);
    let measure = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let icon_sz = 17.0;
    let icon_gap = 9.0;
    let width = (measure.size().x + icon_sz + icon_gap + 36.0).max(140.0).ceil();
    let size = Vec2::new(width, 46.0);

    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();

    let hov = if reduced {
        if hovered { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt)
    };
    let prs = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.03 * prs;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let fill = if in_list {
        premul_tint(live_accent, (30.0 + 18.0 * hov).round() as u8)
    } else {
        let a = (20.0 + 16.0 * hov).round() as u8;
        Color32::from_rgba_premultiplied(a, a, a, a)
    };
    let icon_col = if in_list {
        live_accent
    } else {
        lerp_color(Color32::from_rgba_unmultiplied(245, 245, 250, 238), Color32::WHITE, hov)
    };
    let text_col = Color32::WHITE;

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(BTN_RADIUS as u8), fill);

    let galley = painter.layout_no_wrap(label.to_owned(), font, text_col);
    let total_w = icon_sz + icon_gap + galley.size().x;
    let start_x = draw_rect.center().x - total_w * 0.5;
    paint_icon(
        painter,
        Rect::from_center_size(
            Pos2::new(start_x + icon_sz * 0.5, draw_rect.center().y),
            Vec2::splat(icon_sz * scale),
        ),
        icon,
        icon_col,
    );
    painter.galley(
        Pos2::new(
            start_x + icon_sz + icon_gap,
            draw_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_col,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Evaluates a cubic Bézier curve at parameter `t ∈ [0, 1]`.
fn cubic_bezier(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let tt = t * t;
    let uu = u * u;
    let uuu = uu * u;
    let ttt = tt * t;
    Pos2::new(
        uuu * p0.x + 3.0 * uu * t * p1.x + 3.0 * u * tt * p2.x + ttt * p3.x,
        uuu * p0.y + 3.0 * uu * t * p1.y + 3.0 * u * tt * p2.y + ttt * p3.y,
    )
}

/// Draws a crisp vector Heart icon centered at `c` with half-size `r`.
fn paint_heart_icon(painter: &egui::Painter, c: Pos2, r: f32, color: Color32, filled: bool) {
    let pt = |x: f32, y: f32| Pos2::new(c.x + x * r, c.y + y * r);
    let b0 = pt(0.0, 0.76);
    let r1 = pt(0.42, 0.44);
    let r2 = pt(0.92, 0.14);
    let r3 = pt(0.92, -0.26);
    let r4 = pt(0.92, -0.68);
    let r5 = pt(0.44, -0.84);
    let top = pt(0.0, -0.36);
    let l5 = pt(-0.44, -0.84);
    let l4 = pt(-0.92, -0.68);
    let l3 = pt(-0.92, -0.26);
    let l2 = pt(-0.92, 0.14);
    let l1 = pt(-0.42, 0.44);

    let steps = 8usize;
    let mut pts = Vec::with_capacity(steps * 4);
    let mut sample = |p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2| {
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            pts.push(cubic_bezier(p0, p1, p2, p3, t));
        }
    };
    sample(b0, r1, r2, r3);
    sample(r3, r4, r5, top);
    sample(top, l5, l4, l3);
    sample(l3, l2, l1, b0);

    if filled {
        // Star-shaped triangle fan from interior kernel point (0, 0.08) preserves the top cleft.
        let mut mesh = egui::epaint::Mesh::default();
        let white_uv = egui::epaint::WHITE_UV;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: pt(0.0, 0.08),
            uv: white_uv,
            color,
        });
        for &p in &pts {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: p,
                uv: white_uv,
                color,
            });
        }
        let n = pts.len() as u32;
        for i in 0..n {
            let next = if i + 1 == n { 0 } else { i + 1 };
            mesh.add_triangle(0, i + 1, next + 1);
        }
        painter.add(egui::Shape::mesh(mesh));
        painter.add(egui::epaint::PathShape::closed_line(
            pts,
            Stroke::new(0.8_f32, color),
        ));
    } else {
        painter.add(egui::epaint::PathShape::closed_line(
            pts,
            Stroke::new(1.65_f32, color),
        ));
    }
}

/// Draws a crisp vector Thumbs Up (`flipped = false`) or Thumbs Down (`flipped = true`) icon
/// centered at `c` with half-size `r`.
fn paint_thumb_icon(
    painter: &egui::Painter,
    c: Pos2,
    r: f32,
    color: Color32,
    filled: bool,
    flipped: bool,
) {
    let ys = if flipped { -1.0_f32 } else { 1.0_f32 };
    let pt = |x: f32, y: f32| Pos2::new(c.x + x * r, c.y + y * ys * r);

    let y_top = (-0.12 * ys).min(0.66 * ys);
    let y_bot = (-0.12 * ys).max(0.66 * ys);
    let cuff_rect = Rect::from_min_max(
        Pos2::new(c.x - 0.84 * r, c.y + y_top * r),
        Pos2::new(c.x - 0.46 * r, c.y + y_bot * r),
    );

    if filled {
        painter.rect_filled(cuff_rect, CornerRadius::same(2), color);
        // Split hand + thumb into two overlapping convex polygons so the thumb crook stays crisp.
        let palm = vec![
            pt(-0.30, 0.66),
            pt(-0.30, -0.18),
            pt(0.68, -0.18),
            pt(0.84, -0.04),
            pt(0.75, 0.48),
            pt(0.58, 0.66),
        ];
        let thumb = vec![
            pt(-0.30, -0.10),
            pt(-0.08, -0.56),
            pt(-0.02, -0.78),
            pt(0.14, -0.78),
            pt(0.22, -0.56),
            pt(0.16, -0.10),
        ];
        painter.add(egui::epaint::PathShape::convex_polygon(palm, color, Stroke::NONE));
        painter.add(egui::epaint::PathShape::convex_polygon(thumb, color, Stroke::NONE));
    } else {
        let stroke = Stroke::new(1.6_f32, color);
        painter.rect_stroke(
            cuff_rect,
            CornerRadius::same(2),
            stroke,
            egui::StrokeKind::Middle,
        );
        let hand_outline = vec![
            pt(-0.30, 0.66),
            pt(-0.30, -0.12),
            pt(-0.08, -0.56),
            pt(-0.02, -0.78),
            pt(0.14, -0.78),
            pt(0.22, -0.56),
            pt(0.16, -0.18),
            pt(0.68, -0.18),
            pt(0.84, -0.04),
            pt(0.75, 0.48),
            pt(0.58, 0.66),
        ];
        painter.add(egui::epaint::PathShape::closed_line(hand_outline, stroke));
    }
}

/// Circular transparent glass rating icon button (44×44, `Stroke::NONE`, premultiplied glass,
/// custom vector Thumbs Down / Thumbs Up / Heart icon, 0.95 press compression, hover tooltip).
fn rating_icon_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    rating: UserRating,
    active: bool,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let live_accent = ctx
        .data(|d| d.get_temp::<Color32>(egui::Id::new("velvet_live_accent")))
        .unwrap_or(Color32::WHITE);

    let id = ui.make_persistent_id(id_salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();

    let hov = if reduced {
        if hovered { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt)
    };
    let prs = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.05 * prs;
    let radius = 22.0 * scale;

    let fill = if active {
        premul_tint(live_accent, (34.0 + 18.0 * hov).round() as u8)
    } else {
        let a = (16.0 + 18.0 * hov).round() as u8;
        Color32::from_rgba_premultiplied(a, a, a, a)
    };
    let icon_col = if active {
        live_accent
    } else {
        lerp_color(Color32::from_rgba_unmultiplied(240, 240, 248, 222), Color32::WHITE, hov)
    };

    let painter = ui.painter();
    painter.circle_filled(rect.center(), radius, fill);

    let icon_r = 9.5 * scale;
    match rating {
        UserRating::NotForMe => {
            paint_thumb_icon(painter, rect.center(), icon_r, icon_col, active, true);
        }
        UserRating::Like => {
            paint_thumb_icon(painter, rect.center(), icon_r, icon_col, active, false);
        }
        UserRating::Love => {
            paint_heart_icon(painter, rect.center(), icon_r, icon_col, active);
        }
    }

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let tooltip = match rating {
        UserRating::NotForMe => "Not for me",
        UserRating::Like => "I like this",
        UserRating::Love => "Love this!",
    };
    resp.on_hover_text(tooltip)
}

fn collect_detail_rail_items(
    source: &[MediaItem],
    hidden_keys: &HashSet<(String, u64)>,
    shown_keys: &mut HashSet<(String, u64)>,
    limit: usize,
) -> Vec<MediaItem> {
    let mut out = Vec::with_capacity(limit.min(source.len()));
    for item in source {
        if out.len() >= limit {
            break;
        }
        let key = (item.media_type.clone(), item.id);
        if hidden_keys.contains(&key) || !shown_keys.insert(key) {
            continue;
        }
        out.push(item.clone());
    }
    out
}

fn pick_detail_genre_rail<'a>(
    feed: &'a HomeFeed,
    is_tv: bool,
    genres: &[String],
) -> (&'static str, &'a [MediaItem]) {
    let has_genre = |needle: &str| {
        genres
            .iter()
            .any(|g| g.to_ascii_lowercase().contains(needle))
    };

    if is_tv {
        if has_genre("animation") || has_genre("anime") {
            ("More Anime Series", &feed.anime_tv)
        } else if has_genre("thriller") {
            ("More Thriller Series", &feed.thriller_tv)
        } else if has_genre("sci-fi") || has_genre("science fiction") || has_genre("fantasy") {
            ("More Sci-Fi & Fantasy Series", &feed.scifi_fantasy_tv)
        } else if has_genre("action") || has_genre("adventure") {
            ("More Action & Adventure Series", &feed.action_adventure_tv)
        } else if has_genre("comedy") {
            ("More Comedy Series", &feed.comedy_tv)
        } else if has_genre("mystery") {
            ("More Mystery & Suspense Series", &feed.mystery_tv)
        } else if has_genre("documentary") {
            ("More Docuseries", &feed.docuseries_tv)
        } else if has_genre("crime") || has_genre("drama") {
            ("More Crime & Drama Series", &feed.crime_drama_tv)
        } else if !feed.popular_tv.is_empty() {
            ("Trending Series", &feed.popular_tv)
        } else {
            ("Trending Series", &feed.trending_tv)
        }
    } else if has_genre("animation") || has_genre("anime") {
        ("More Anime & Animated Movies", &feed.anime_movies)
    } else if has_genre("thriller") {
        ("More Thriller Movies", &feed.thriller_movies)
    } else if has_genre("action") {
        ("More Action & Adventure Movies", &feed.action_movies)
    } else if has_genre("science fiction") || has_genre("sci-fi") {
        ("More Sci-Fi Movies", &feed.scifi_movies)
    } else if has_genre("fantasy") || has_genre("adventure") {
        ("More Fantasy & Adventure Movies", &feed.fantasy_adventure_movies)
    } else if has_genre("comedy") {
        ("More Comedy Movies", &feed.comedy_movies)
    } else if has_genre("romance") {
        ("More Romance Movies", &feed.romance_movies)
    } else if has_genre("horror") || has_genre("mystery") {
        ("More Horror & Mystery Movies", &feed.horror_mystery_movies)
    } else if has_genre("documentary") {
        ("More Documentaries", &feed.documentary_movies)
    } else if has_genre("crime") || has_genre("drama") {
        ("More Drama & Crime Movies", &feed.drama_crime_movies)
    } else if !feed.popular_movies.is_empty() {
        ("Trending Live-Action Movies", &feed.popular_movies)
    } else {
        ("Trending Live-Action Movies", &feed.trending_movies)
    }
}

fn render_detail_error_card(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    full_rect: Rect,
    err: &str,
) {
    let card_w = (full_rect.width() - 48.0).clamp(300.0, 460.0);
    let top_space = ((full_rect.height() - 240.0) * 0.42).max(80.0);
    ui.add_space(top_space);
    ui.vertical_centered(|ui| {
        egui::Frame::NONE
            .fill(HARBOR_SURFACE)
            .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .inner_margin(egui::Margin::symmetric(28, 26))
            .show(ui, |ui| {
                ui.set_width(card_w - 56.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Couldn't load title details")
                            .font(font_bold(20.0))
                            .color(Palette::INK),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(err)
                            .font(font_regular(13.5))
                            .color(Palette::INK_SECONDARY),
                    );
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        let btns_w = 128.0 + 12.0 + 112.0;
                        let lead = ((ui.available_width() - btns_w) * 0.5).max(0.0);
                        ui.add_space(lead);
                        if cinema_button(
                            ui,
                            "detail_error_retry",
                            Some(Icon::Refresh),
                            "Retry",
                            true,
                            Vec2::new(128.0, 40.0),
                        )
                        .clicked()
                        {
                            app.retry_detail();
                        }
                        ui.add_space(12.0);
                        if cinema_button(
                            ui,
                            "detail_error_back",
                            Some(Icon::ArrowLeft),
                            crate::i18n::tr(app.app_language(), "detail.back"),
                            false,
                            Vec2::new(112.0, 40.0),
                        )
                        .clicked()
                        {
                            app.detail = None;
                            app.detail_error = None;
                            app.screen = Screen::Home;
                        }
                    });
                });
            });
    });
}

#[allow(clippy::too_many_arguments)]
fn episode_row(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    media_type: &str,
    media_id: u64,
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

    let reduced = is_reduced_motion(ui.ctx());
    let press_scale = if reduced { 1.0 } else { 1.0 - 0.008 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * press_scale);

    let accent = app.accent_color();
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
                accent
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
    if let Some(url) = ep.still_url.as_deref()
        && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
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

    let painter = ui.painter();

    // Per-episode watched progress bar along bottom edge of thumbnail (3px Netflix crimson bar)
    let ep_key = crate::storage::resume_key(
        media_type,
        media_id,
        Some(ep.season_number),
        Some(ep.episode_number),
    );
    if let Some(&(pos, dur)) = app.store.resume_map.get(&ep_key)
        && dur > 0.0
    {
        let prog = (pos / dur).clamp(0.0, 1.0) as f32;
        if prog > 0.02 {
            let bar_h = 3.0_f32;
            let track_rect = Rect::from_min_max(
                Pos2::new(thumb_rect.left(), thumb_rect.bottom() - bar_h),
                thumb_rect.max,
            );
            painter.rect_filled(
                track_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(10, 10, 13, 195),
            );
            let fill_frac = if prog >= 0.90 { 1.0 } else { prog };
            let fill_rect = Rect::from_min_size(
                track_rect.min,
                Vec2::new((thumb_rect.width() * fill_frac).max(2.0), bar_h),
            );
            painter.rect_filled(fill_rect, CornerRadius::same(1), accent);

            if prog >= 0.90 {
                let badge_sz = measure_badge(painter, "Watched");
                let badge_pos = Pos2::new(
                    thumb_rect.right() - badge_sz.x - 5.0,
                    thumb_rect.top() + 5.0,
                );
                paint_badge(
                    painter,
                    badge_pos,
                    "Watched",
                    Palette::EMERALD,
                    Color32::from_rgba_unmultiplied(10, 10, 13, 215),
                    Some(Color32::from_rgba_unmultiplied(34, 197, 94, 110)),
                );
            }
        }
    }

    if hover_e > 0.02 {
        let play_scale = if reduced { 1.0 } else { 0.90 + 0.10 * hover_e };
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
    accent: Color32,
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
        (
            accent,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 34),
        )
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