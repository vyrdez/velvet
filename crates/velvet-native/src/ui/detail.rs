use std::collections::HashSet;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::{
    AnimeKind, AnimeSeason, EpisodeItem, HomeFeed, MediaItem, RowSource, StreamSource, UserRating,
};

use crate::app::{StreamFilter, VelvetApp, best_source_for_quality};
use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::{cover_uv, cover_uv_biased};

use crate::motion::{animate_exp_bool, ease_out_quint, exp_decay, is_reduced_motion};
use crate::storage::PreferredQuality;
use crate::theme::{
    BTN_RADIUS, GUTTER_X, HARBOR_HAIRLINE, Palette, Radius, cinema_button, font_bold,
    font_regular, lerp_color, measure_badge, paint_badge, paint_rounded_image, padded_section,
    paint_vertical_gradient, truncate_chars, with_alpha,
};

/// M8.4 translucent frosted-glass episode selector layout & surface constants.
pub(crate) const EPISODE_THUMB_WIDTH: f32 = 240.0;
pub(crate) const EPISODE_THUMB_HEIGHT: f32 = 135.0;
pub(crate) const EPISODE_THUMB_RADIUS: u8 = 10;
pub(crate) const EPISODE_CARD_PAD_X: f32 = 14.0;
pub(crate) const EPISODE_CARD_PAD_Y: f32 = 12.0;
pub(crate) const EPISODE_CARD_MIN_HEIGHT: f32 = EPISODE_THUMB_HEIGHT + EPISODE_CARD_PAD_Y * 2.0;
pub(crate) const EPISODE_CARD_RADIUS: u8 = 14;
pub(crate) const EPISODE_CARD_GAP: f32 = 12.0;
pub(crate) const EPISODE_NUM_COL_W: f32 = 36.0;
pub(crate) const EPISODE_SYNOPSIS_MAX_W: f32 = 720.0;

pub(crate) fn episode_backdrop_scrim(surface_theme: &str) -> Color32 {
    crate::theme::surface_scrim_color(surface_theme)
}
pub(crate) const EPISODE_CARD_GLASS_REST: Color32 =
    Color32::from_rgba_premultiplied(12, 12, 16, 12);
pub(crate) const EPISODE_CARD_GLASS_ACTIVE: Color32 =
    Color32::from_rgba_premultiplied(24, 24, 30, 24);
pub(crate) const EPISODE_CARD_GLASS_HOVER: Color32 =
    Color32::from_rgba_premultiplied(30, 30, 36, 30);
pub(crate) const EPISODE_CARD_SPECULAR_ACTIVE: Color32 =
    Color32::from_rgba_premultiplied(26, 26, 30, 26);
pub(crate) const EPISODE_CARD_SPECULAR_HOVER: Color32 =
    Color32::from_rgba_premultiplied(32, 32, 38, 32);

#[derive(Clone, Copy)]
struct SeasonTabIndicatorState {
    season: u32,
    row_y: f32,
    start_x: f32,
    start_w: f32,
    target_x: f32,
    target_w: f32,
    cur_x: f32,
    cur_w: f32,
    t: f32,
}

/// Computes the translucent frosted-glass fill and neutral specular stroke for an episode card.
/// Never applies an accent outline in rest, active, or hover states.
pub(crate) fn episode_card_visual_style(selected: bool, hover_e: f32) -> (Color32, Stroke) {
    let h = hover_e.clamp(0.0, 1.0);
    let base_fill = if selected {
        EPISODE_CARD_GLASS_ACTIVE
    } else {
        EPISODE_CARD_GLASS_REST
    };
    let fill = lerp_color(base_fill, EPISODE_CARD_GLASS_HOVER, h);
    let stroke = if selected {
        Stroke::new(
            1.0_f32,
            lerp_color(EPISODE_CARD_SPECULAR_ACTIVE, EPISODE_CARD_SPECULAR_HOVER, h),
        )
    } else if h > 0.01 {
        let a = (32.0 * h).round() as u8;
        let b = (38.0 * h).round() as u8;
        Stroke::new(1.0_f32, Color32::from_rgba_premultiplied(a, a, b, a))
    } else {
        Stroke::NONE
    };
    (fill, stroke)
}

/// Computes the full-width 16:9 FBO size `(fbo_w, fbo_h)` for the Detail hero trailer
/// and the hero stage height clamped cleanly to the viewport.
pub fn detail_hero_media_size(avail_w: f32, screen_h: f32) -> (f32, f32) {
    let fbo_w = avail_w.max(320.0);
    let fbo_h = (fbo_w * 9.0 / 16.0).max(180.0);
    let _ = screen_h;
    (fbo_w, fbo_h)
}

pub fn detail_hero_stage_height(avail_w: f32, screen_h: f32) -> f32 {
    let max_h = (screen_h - 100.0).clamp(460.0, 680.0);
    (avail_w * 0.45).clamp(460.0, 680.0).min(max_h)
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
    let surface_theme = app.surface_theme_key().to_owned();
    let canvas_bg = crate::theme::surface_canvas_color(&surface_theme);
    let elevated_bg = crate::theme::surface_elevated_color(&surface_theme);
    let card_bg = crate::theme::surface_card_color(&surface_theme);
    let scrim_bg = crate::theme::surface_scrim_color(&surface_theme);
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
    let offline_mode = app.detail_offline_mode;
    let trailer_autoplay_enabled = !offline_mode && app.settings_page.harbor.detail_trailer_autoplay;
    let show_imdb = app.settings_page.harbor.show_imdb_badge;
    let show_tmdb = app.settings_page.harbor.show_tmdb_badge;
    let ask_source_mode = app
        .settings_page
        .harbor
        .play_behavior
        .eq_ignore_ascii_case("ask_source");

    // Update dwell auto-play trailer state & smooth fade animations before rendering
    if offline_mode {
        if let Some(d) = app.detail.as_mut() {
            d.trailer_playing = false;
            d.trailer_ui_fade = 0.0;
            d.trailer_video_alpha = 0.0;
        }
    } else if let Some(d) = app.detail.as_mut() {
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
            // libmpv's render update callback already triggers repaints on each decoded frame;
            // keep only a low-frequency fallback timer here to save battery/GPU power.
            let poll_ms = if d.trailer_ready_frames { 500 } else { 100 };
            ctx.request_repaint_after(Duration::from_millis(poll_ms));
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
        app.navigate_back_from_detail(&ctx);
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
        raw_has_trailer,
        raw_trailer_loaded,
        raw_trailer_playing,
        trailer_user_paused,
        trailer_muted,
        raw_trailer_ui_fade,
        raw_trailer_video_alpha,
        trailer_ready_frames,
    ) = detail_state_snapshot;
    let has_trailer = !offline_mode && raw_has_trailer;
    let trailer_loaded = !offline_mode && raw_trailer_loaded;
    let trailer_playing = !offline_mode && raw_trailer_playing;
    let trailer_ui_fade = if offline_mode { 0.0 } else { raw_trailer_ui_fade };
    let trailer_video_alpha = if offline_mode { 0.0 } else { raw_trailer_video_alpha };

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

    let portrait = crate::theme::is_android_portrait(&ctx);
    let safe_top = crate::theme::android_safe_top_inset(&ctx);
    let pad_x = if portrait { 16.0 } else { GUTTER_X };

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
    let mut action_open_downloads = false;
    let mut action_dl_movie = false;
    let mut action_dl_season = false;
    let mut action_dl_episode: Option<EpisodeItem> = None;
    let mut action_reveal_path: Option<std::path::PathBuf> = None;
    let mut action_reveal_season: Option<u32> = None;
    let mut action_delete_dl_id: Option<String> = None;
    let mut action_delete_season: Option<u32> = None;
    let mut action_open_offline_detail: Option<MediaItem> = None;

    // Precompute downloaded episodes/seasons for offline mode and season button state
    let tv_downloaded_records: Vec<velvet_core::downloads::DownloadRecord> = if stub.media_type == "tv" {
        app.downloads
            .iter()
            .filter(|r| {
                r.tmdb_id == stub.id
                    && r.status == velvet_core::downloads::DownloadStatus::Completed
                    && !r.file_missing
                    && r.season.is_some()
                    && r.episode.is_some()
            })
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    let mut effective_season = selected_season;
    if offline_mode && stub.media_type == "tv" {
        let mut dl_season_nums: Vec<u32> = tv_downloaded_records
            .iter()
            .filter_map(|r| r.season)
            .collect();
        dl_season_nums.sort_unstable();
        dl_season_nums.dedup();
        if let Some(&first_s) = dl_season_nums.first()
            && !dl_season_nums.contains(&effective_season)
        {
            effective_season = first_s;
        }
    }
    let display_episodes: Vec<EpisodeItem> = if offline_mode && stub.media_type == "tv" {
        let dl_for_season: Vec<&velvet_core::downloads::DownloadRecord> = tv_downloaded_records
            .iter()
            .filter(|r| r.season == Some(effective_season))
            .collect();
        let mut out: Vec<EpisodeItem> = Vec::new();
        for ep in &episodes {
            if ep.season_number == effective_season
                && dl_for_season.iter().any(|r| r.episode == Some(ep.episode_number))
            {
                out.push(ep.clone());
            }
        }
        for rec in dl_for_season {
            let Some(ep_num) = rec.episode else { continue };
            if !out.iter().any(|e| e.episode_number == ep_num) {
                out.push(EpisodeItem {
                    season_number: effective_season,
                    episode_number: ep_num,
                    name: rec
                        .episode_title
                        .clone()
                        .unwrap_or_else(|| format!("Episode {ep_num}")),
                    overview: String::new(),
                    still_url: rec.still_path.clone(),
                    air_date: None,
                    runtime: None,
                    rating: 0.0,
                });
            }
        }
        out.sort_by_key(|e| e.episode_number);
        out
    } else {
        episodes.clone()
    };
    let season_total_eps = detail_opt
        .as_ref()
        .and_then(|d| {
            d.seasons
                .iter()
                .find(|s| s.season_number == effective_season)
                .map(|s| s.episode_count as usize)
        })
        .filter(|&n| n > 0)
        .unwrap_or(episodes.len());
    let season_all_downloaded = stub.media_type == "tv"
        && app.is_season_fully_downloaded(stub.id, effective_season, season_total_eps);
    let movie_dl_record_opt = if stub.media_type != "tv" {
        app.download_for_movie(stub.id).cloned()
    } else {
        None
    };
    let mut hero_dl_menu_anchor: Option<Rect> = None;
    let mut ep_dl_menu_target: Option<(Rect, String, Option<std::path::PathBuf>)> = None;

    let in_watchlist = app.store.is_in_watchlist(&stub.media_type, stub.id);
    let current_rating = app.get_media_rating(&stub.media_type, stub.id);

    // Subtle translucent cinema-glass ambient backdrop behind the scrollable detail/episodes view
    {
        let bg_painter = ui.painter_at(full_rect);
        let ambient_url = detail_opt
            .as_ref()
            .and_then(|d| d.backdrop_url.as_deref())
            .or(stub.backdrop_url.as_deref());
        if let Some(url) = ambient_url
            && let Some((btex, bsize, balpha)) = app.images.get_or_load_blurred(&ctx, url)
        {
            let buv = cover_uv_biased(bsize, full_rect.size(), 0.08);
            bg_painter.image(
                btex,
                full_rect,
                buv,
                with_alpha(Color32::WHITE, balpha * 0.42 * enter_e),
            );
            bg_painter.rect_filled(full_rect, 0.0, episode_backdrop_scrim(&surface_theme));
            paint_vertical_gradient(
                &bg_painter,
                full_rect,
                with_alpha(canvas_bg, 96.0 / 255.0),
                with_alpha(canvas_bg, 185.0 / 255.0),
                24,
            );
        }
    }

    let scroll_out = crate::theme::with_floating_cinema_scrollbar(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(format!("detail_scroll_{}", stub.id))
            .auto_shrink([false, false])
            .show(ui, |ui| {
            ui.multiply_opacity(enter_e);

            // =========================================================================
            // 1. FULL-BLEED TOP-FLUSH CINEMA HERO + AUTO-PLAY TRAILER (BOTTOM GRADIENT ONLY)
            // =========================================================================
            let trailer_blend = if trailer_loaded {
                trailer_video_alpha.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let portrait_trailer_h = (full_rect.width() * 9.0 / 16.0).round();
            let hero_h = if portrait {
                if trailer_blend > 0.05 {
                    (safe_top + 6.0 + portrait_trailer_h + 206.0).max(400.0)
                } else {
                    (full_rect.width() * 1.28).clamp(430.0, 560.0)
                }
            } else {
                detail_hero_stage_height(full_rect.width(), ctx.screen_rect().height())
            };
            let (hero_rect, hero_resp) =
                ui.allocate_exact_size(Vec2::new(full_rect.width(), hero_h), egui::Sense::click());
            let art_rect = if portrait {
                hero_rect
            } else {
                crate::theme::hero_stage_art_rect(hero_rect)
            };
            let trailer_rect = if portrait {
                Rect::from_min_size(
                    Pos2::new(hero_rect.left(), hero_rect.top() + safe_top + 6.0),
                    Vec2::new(hero_rect.width(), portrait_trailer_h),
                )
            } else {
                crate::theme::hero_stage_center_rect(hero_rect)
            };
            let backdrop_fade = 1.0 - trailer_blend;
            let painter = ui.painter_at(hero_rect);
            painter.rect_filled(hero_rect, 0.0, canvas_bg);

            let backdrop_url = detail_opt
                .as_ref()
                .and_then(|d| d.backdrop_url.as_deref())
                .or(stub.backdrop_url.as_deref());
            let hero_art_url = if portrait {
                detail_opt
                    .as_ref()
                    .and_then(|d| d.poster_url.as_deref())
                    .or(stub.poster_url.as_deref())
                    .or(backdrop_url)
            } else {
                backdrop_url
            };

            if backdrop_fade > 0.01
                && let Some(url) = hero_art_url
            {
                // Off-thread pre-blurred ambient backdrop (<= 320px wide, 0ms UI thread blocking)
                if let Some((btex, bsize, balpha)) = app.images.get_or_load_blurred(&ctx, url) {
                    let buv = cover_uv_biased(bsize, art_rect.size(), 0.08);
                    painter.image(
                        btex,
                        art_rect,
                        buv,
                        with_alpha(Color32::WHITE, balpha * 0.65 * backdrop_fade * enter_e),
                    );
                }
                if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                    // Frame wallpaper upper-weighted (y_bias = 0.08) so faces/heads aren't cropped at top edge
                    let uv = cover_uv_biased(size, art_rect.size(), 0.08);
                    painter.image(
                        tex,
                        art_rect,
                        uv,
                        with_alpha(Color32::WHITE, alpha * backdrop_fade * enter_e),
                    );
                }
            }

            // Shared-element card -> Detail hero rect/texture morph overlay (280ms ease-out; <=150ms fade reduced)
            if let Some(morph) = app.shared_morph.clone() {
                let morph_tex = morph
                    .image_url
                    .as_deref()
                    .and_then(|u| app.images.get_or_load(&ctx, u))
                    .map(|(t, s, _)| (t, s));
                if morph.paint(ui, art_rect, morph_tex, reduced) {
                    ctx.request_repaint();
                } else {
                    app.shared_morph = None;
                }
            }

            if backdrop_fade > 0.01 {
                crate::theme::paint_hero_stage_scrims(
                    &painter,
                    hero_rect,
                    art_rect,
                    canvas_bg,
                    details_vis,
                    72.0,
                );
            }

            // Crossfade live trailer into centered 16:9 stage with symmetric left/right edge fades
            if trailer_blend > 0.01
                && let Some(mpv) = &app.mpv
                    && mpv.texture_id != egui::TextureId::User(0) {
                        if trailer_blend < 0.99 {
                            painter.rect_filled(
                                hero_rect,
                                0.0,
                                with_alpha(canvas_bg, trailer_blend * enter_e),
                            );
                        }
                        let (raw_top_bar, raw_bot_bar) = mpv.detected_letterbox;
                        let active_frac = (1.0 - raw_top_bar - raw_bot_bar).clamp(0.45, 1.0);
                        let src_w = mpv.fbo_size.0.max(1) as f32;
                        let src_h = (mpv.fbo_size.1.max(1) as f32) * active_frac;
                        let sub_uv = cover_uv_biased(Vec2::new(src_w, src_h), trailer_rect.size(), 0.20);
                        let uv = Rect::from_min_max(
                            Pos2::new(sub_uv.min.x, raw_top_bar + sub_uv.min.y * active_frac),
                            Pos2::new(sub_uv.max.x, raw_top_bar + sub_uv.max.y * active_frac),
                        );
                        painter.image(
                            mpv.texture_id,
                            trailer_rect,
                            uv,
                            with_alpha(Color32::WHITE, trailer_blend * enter_e),
                        );
                        if portrait {
                            // Image 4 portrait trailer stage: thin accent progress bar along bottom edge
                            let prog_bg = Rect::from_min_size(
                                Pos2::new(trailer_rect.left(), trailer_rect.bottom()),
                                Vec2::new(trailer_rect.width(), 2.5),
                            );
                            painter.rect_filled(
                                prog_bg,
                                CornerRadius::ZERO,
                                Color32::from_rgba_unmultiplied(255, 255, 255, 48),
                            );
                            let snap = mpv.snapshot(false);
                            let frac = if snap.duration > 0.1 {
                                (snap.time_pos / snap.duration).clamp(0.0, 1.0) as f32
                            } else {
                                0.35
                            };
                            let prog_fg = Rect::from_min_size(
                                prog_bg.min,
                                Vec2::new(prog_bg.width() * frac, 2.5),
                            );
                            painter.rect_filled(prog_fg, CornerRadius::ZERO, app.accent_color());

                            // Top-right circular `×` stop-trailer button & bottom-right Mute button (Image 4)
                            let close_rect = Rect::from_center_size(
                                Pos2::new(trailer_rect.right() - 24.0, trailer_rect.top() + 24.0),
                                Vec2::splat(32.0),
                            );
                            let cresp = ui.interact(
                                close_rect,
                                ui.make_persistent_id("portrait_trailer_close"),
                                egui::Sense::click(),
                            );
                            painter.circle_filled(
                                close_rect.center(),
                                16.0,
                                Color32::from_rgba_unmultiplied(18, 20, 26, 205),
                            );
                            paint_icon(
                                &painter,
                                Rect::from_center_size(close_rect.center(), Vec2::splat(13.0)),
                                Icon::Close,
                                Color32::WHITE,
                            );
                            if cresp.clicked() {
                                action_toggle_trailer = true;
                            }

                            let mute_rect = Rect::from_center_size(
                                Pos2::new(trailer_rect.right() - 24.0, trailer_rect.bottom() - 24.0),
                                Vec2::splat(32.0),
                            );
                            let mresp = ui.interact(
                                mute_rect,
                                ui.make_persistent_id("portrait_trailer_mute"),
                                egui::Sense::click(),
                            );
                            painter.circle_filled(
                                mute_rect.center(),
                                16.0,
                                Color32::from_rgba_unmultiplied(18, 20, 26, 205),
                            );
                            paint_icon(
                                &painter,
                                Rect::from_center_size(mute_rect.center(), Vec2::splat(14.0)),
                                if trailer_muted { Icon::VolumeMute } else { Icon::VolumeHigh },
                                Color32::WHITE,
                            );
                            if mresp.clicked() {
                                action_toggle_trailer_mute = true;
                            }
                        } else {
                            crate::theme::paint_centered_trailer_scrims(
                                &painter,
                                hero_rect,
                                trailer_rect,
                                canvas_bg,
                                details_vis,
                                trailer_blend * enter_e,
                                72.0,
                            );
                        }
                    }

            // Portrait: Love, Like, Dislike anchored at upper-right of the hero (scrolls with
            // hero instead of following the viewport), hidden while trailer is playing.
            // Use `new_child` (never `allocate_new_ui`) so the parent vertical cursor stays at
            // `hero_rect.bottom()` instead of resetting back to the top of the hero.
            if portrait && !(trailer_playing && trailer_loaded) {
                let rate_bar_rect = Rect::from_min_max(
                    Pos2::new(hero_rect.right() - pad_x - 140.0, hero_rect.top() + safe_top + 16.0),
                    Pos2::new(hero_rect.right() - pad_x, hero_rect.top() + safe_top + 56.0),
                );
                let mut rate_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rate_bar_rect)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                rate_ui.spacing_mut().item_spacing.x = 8.0;
                for rating_opt in [
                    UserRating::NotForMe,
                    UserRating::Like,
                    UserRating::Love,
                ] {
                    let is_active = current_rating == Some(rating_opt);
                    let resp = rating_icon_button(
                        &mut rate_ui,
                        &format!("detail_top_rate_{}_{}", stub.id, rating_opt.as_str()),
                        rating_opt,
                        is_active,
                        &lang,
                        dt,
                    );
                    if resp.clicked() {
                        let next_rating = if is_active { None } else { Some(rating_opt) };
                        action_set_rating = Some(next_rating);
                    }
                }
            }

            let left_w = if portrait {
                (hero_rect.width() - pad_x * 2.0).max(200.0)
            } else {
                ((hero_rect.width() - pad_x * 2.0) * 0.56).clamp(380.0, 640.0)
            };
            let content_bottom = if portrait {
                hero_rect.bottom() - 118.0
            } else {
                hero_rect.bottom() - 74.0
            };
            let min_top = if portrait {
                if trailer_blend > 0.05 {
                    trailer_rect.bottom() + 12.0
                } else {
                    hero_rect.top() + safe_top + 60.0
                }
            } else {
                hero_rect.top() + 70.0
            };
            let max_left_h = (content_bottom - min_top).max(0.0);

            // Pre-load/measure hero logo or title so long synopses in any language expand upward
            // and never push down into Resume / +My List buttons or rows below.
            let logo_tex = detail_opt
                .as_ref()
                .and_then(|d| d.logo_url.as_deref())
                .and_then(|u| app.images.get_or_load(&ctx, u))
                .map(|(tex, img_size, alpha)| {
                    let max_w = if portrait {
                        (left_w * 0.72).min(240.0)
                    } else {
                        340.0_f32
                    };
                    let max_h = if portrait { 56.0_f32 } else { 84.0_f32 };
                    let ratio = (max_w / img_size.x).min(max_h / img_size.y).min(1.0);
                    (tex, img_size * ratio, alpha)
                });
            let title_galley_opt = if logo_tex.is_none() {
                let title = detail_opt
                    .as_ref()
                    .map(|d| d.title.as_str())
                    .unwrap_or(&stub.title);
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = left_w;
                job.wrap.max_rows = 2;
                job.wrap.overflow_character = Some('…');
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
                Some(ui.painter().layout_job(job))
            } else {
                None
            };
            let header_h = logo_tex
                .as_ref()
                .map(|(_, sz, _)| sz.y)
                .or_else(|| title_galley_opt.as_ref().map(|g| g.size().y))
                .unwrap_or(0.0);
            let meta_h = measure_badge(ui.painter(), "4K").y.max(24.0);

            let cast_label = crate::i18n::tr(&lang, "detail.cast_label");
            let genres_label = crate::i18n::tr(&lang, "detail.genres_label");
            let tagline_galley = detail_opt
                .as_ref()
                .and_then(|d| d.tagline.as_deref())
                .filter(|t| !t.trim().is_empty())
                .map(|tag| {
                    let mut job = egui::text::LayoutJob::default();
                    job.wrap.max_width = left_w;
                    job.wrap.max_rows = 2;
                    job.wrap.overflow_character = Some('…');
                    job.append(
                        &format!("\"{tag}\""),
                        0.0,
                        egui::TextFormat {
                            font_id: font_regular(13.0),
                            italics: true,
                            color: Color32::from_rgb(206, 206, 216),
                            ..Default::default()
                        },
                    );
                    ui.painter().layout_job(job)
                });
            let cast_galley = detail_opt
                .as_ref()
                .filter(|d| !d.cast.is_empty())
                .map(|d| {
                    let names: Vec<&str> = d.cast.iter().take(5).map(|c| c.name.as_str()).collect();
                    let mut job = egui::text::LayoutJob::default();
                    job.wrap.max_width = left_w;
                    job.wrap.max_rows = 2;
                    job.wrap.overflow_character = Some('…');
                    job.append(
                        cast_label,
                        0.0,
                        egui::TextFormat {
                            font_id: font_bold(12.5),
                            color: Color32::from_rgb(166, 166, 178),
                            ..Default::default()
                        },
                    );
                    job.append(
                        &names.join(" · "),
                        0.0,
                        egui::TextFormat {
                            font_id: font_regular(13.0),
                            color: Color32::from_rgb(224, 224, 234),
                            ..Default::default()
                        },
                    );
                    ui.painter().layout_job(job)
                });
            let genres_galley = detail_opt
                .as_ref()
                .filter(|d| !d.genres.is_empty())
                .map(|d| {
                    let mut job = egui::text::LayoutJob::default();
                    job.wrap.max_width = left_w;
                    job.wrap.max_rows = 2;
                    job.wrap.overflow_character = Some('…');
                    job.append(
                        genres_label,
                        0.0,
                        egui::TextFormat {
                            font_id: font_bold(12.5),
                            color: Color32::from_rgb(166, 166, 178),
                            ..Default::default()
                        },
                    );
                    job.append(
                        &d.genres.join(" · "),
                        0.0,
                        egui::TextFormat {
                            font_id: font_regular(13.0),
                            color: Color32::from_rgb(224, 224, 234),
                            ..Default::default()
                        },
                    );
                    ui.painter().layout_job(job)
                });
            let has_extras = tagline_galley.is_some()
                || cast_galley.is_some()
                || genres_galley.is_some();
            let mut extras_h = 0.0_f32;
            if has_extras {
                extras_h += 14.0;
                if let Some(ref g) = tagline_galley {
                    extras_h += g.size().y;
                    if cast_galley.is_some() || genres_galley.is_some() {
                        extras_h += 6.0;
                    }
                }
                if let Some(ref g) = cast_galley {
                    extras_h += g.size().y;
                    if genres_galley.is_some() {
                        extras_h += 3.0;
                    }
                }
                if let Some(ref g) = genres_galley {
                    extras_h += g.size().y;
                }
            }

            let overview_txt = detail_opt
                .as_ref()
                .map(|d| d.overview.as_str())
                .unwrap_or(&stub.overview)
                .trim();
            let fixed_h = header_h + 10.0 + meta_h + 10.0 + extras_h;
            let available_overview_h = (max_left_h - fixed_h).max(0.0);
            let overview_galley = crate::ui::home::layout_overview_to_fit(
                ui.painter(),
                overview_txt,
                left_w,
                available_overview_h,
                font_regular(14.5),
                Color32::from_rgb(232, 232, 240),
                None,
            );
            let total_h = if portrait {
                // In portrait mode, overview/cast/genres render below the action buttons, so only
                // title + metadata live inside the hero — anchoring them cleanly above Play/Resume.
                (header_h + 10.0 + meta_h).min(max_left_h)
            } else {
                (fixed_h
                    + if overview_galley.is_empty() {
                        0.0
                    } else {
                        overview_galley.size().y
                    })
                .min(max_left_h)
            };
            let content_top = (content_bottom - total_h).max(min_top)
                + enter_offset_y
                + trailer_ui_fade * 14.0;
            let left_rect = Rect::from_min_max(
                Pos2::new(hero_rect.left() + pad_x, content_top),
                Pos2::new(hero_rect.left() + pad_x + left_w, content_bottom),
            );

            let mut clicked_overlay_control = false;

            if details_vis > 0.03 {
                let mut left_ui = ui.new_child(egui::UiBuilder::new().max_rect(left_rect));
                left_ui.set_opacity(details_vis * enter_e);
                left_ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if let Some((tex, draw_size, alpha)) = logo_tex {
                        let (lrect, _) = ui.allocate_exact_size(draw_size, egui::Sense::hover());
                        ui.painter().image(
                            tex,
                            lrect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            with_alpha(Color32::WHITE, alpha * enter_e),
                        );
                    } else if let Some(galley) = title_galley_opt {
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
                                format!("{match_pct}{}", crate::i18n::tr(&lang, "home.match_suffix")),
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
                                    crate::i18n::tr(&lang, "detail.season_singular").to_owned()
                                } else {
                                    format!(
                                        "{count} {}",
                                        crate::i18n::tr(&lang, "detail.seasons_suffix")
                                    )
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

                    if !portrait {
                    ui.add_space(10.0);
                    if !overview_galley.is_empty() {
                        let (orect, _) =
                            ui.allocate_exact_size(overview_galley.size(), egui::Sense::hover());
                        ui.painter().galley(
                            orect.min,
                            overview_galley,
                            Color32::from_rgb(232, 232, 240),
                        );
                    }

                    // Cast, Genres & Tagline inside hero overlay — fades off cleanly while trailer plays
                    if has_extras {
                        ui.add_space(14.0);
                        if let Some(tag_g) = tagline_galley {
                            let (r, _) = ui.allocate_exact_size(tag_g.size(), egui::Sense::hover());
                            ui.painter().galley(r.min, tag_g, Color32::from_rgb(206, 206, 216));
                            if cast_galley.is_some() || genres_galley.is_some() {
                                ui.add_space(6.0);
                            }
                        }
                        if let Some(cast_g) = cast_galley {
                            let (r, _) =
                                ui.allocate_exact_size(cast_g.size(), egui::Sense::hover());
                            ui.painter().galley(r.min, cast_g, Color32::from_rgb(224, 224, 234));
                            if genres_galley.is_some() {
                                ui.add_space(3.0);
                            }
                        }
                        if let Some(gen_g) = genres_galley {
                            let (r, _) = ui.allocate_exact_size(gen_g.size(), egui::Sense::hover());
                            ui.painter().galley(r.min, gen_g, Color32::from_rgb(224, 224, 234));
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

                if trailer_loaded && trailer_playing && !portrait {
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
                    Some((Icon::Pause, crate::i18n::tr(&lang, "detail.trailer_playing")))
                } else if trailer_user_paused {
                    Some((Icon::Play, crate::i18n::tr(&lang, "detail.trailer_paused")))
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
                            Some((
                                s,
                                e,
                                Some(pos),
                                format!("{} S{s}:E{e}", crate::i18n::tr(&lang, "detail.resume")),
                            ))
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
                                format!(
                                    "{} S{next_s}:E{next_e}",
                                    crate::i18n::tr(&lang, "detail.play")
                                ),
                            ))
                        }
                    } else {
                        Some((
                            1,
                            1,
                            None,
                            format!("{} S1:E1", crate::i18n::tr(&lang, "detail.play")),
                        ))
                    }
                } else {
                    None
                };

            let movie_resume_secs = if stub.media_type != "tv" {
                app.store.resume_position(&stub.media_type, stub.id, None, None)
            } else {
                None
            };

            let action_bar_h = if portrait { 92.0 } else { 46.0 };
            let action_bar_w = (hero_rect.width() - pad_x * 2.0).max(260.0);
            let action_bar_rect = Rect::from_min_size(
                Pos2::new(hero_rect.left() + pad_x, hero_rect.bottom() - (action_bar_h + 14.0)),
                Vec2::new(action_bar_w, action_bar_h),
            );
            {
                let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(action_bar_rect));
                let _ = loading_streams;
                let play_lbl: String = if let Some((_, _, _, ref tv_lbl)) = tv_play_target {
                    tv_lbl.clone()
                } else if movie_resume_secs.is_some() {
                    crate::i18n::tr(&lang, "detail.resume").to_owned()
                } else {
                    crate::i18n::tr(&lang, "detail.play").to_owned()
                };
                let (list_icon, list_label) = if in_watchlist {
                    (Icon::Check, crate::i18n::tr(&lang, "detail.in_list"))
                } else {
                    (Icon::Plus, crate::i18n::tr(&lang, "detail.my_list"))
                };
                let dl_menu_id =
                    egui::Id::new(("detail_hero_dl_menu_open", stub.id, effective_season));
                let hero_dl_state = if stub.media_type != "tv" {
                    movie_dl_record_opt.as_ref().map(|rec| {
                        (rec.status, rec.file_missing, rec.progress_fraction())
                    })
                } else if season_all_downloaded {
                    Some((
                        velvet_core::downloads::DownloadStatus::Completed,
                        false,
                        1.0,
                    ))
                } else {
                    None
                };
                let dl_btn_label = if matches!(
                    hero_dl_state,
                    Some((velvet_core::downloads::DownloadStatus::Completed, false, _))
                ) {
                    crate::i18n::tr(&lang, "downloads.downloaded_btn").to_owned()
                } else if stub.media_type == "tv" {
                    crate::i18n::tr(&lang, "detail.download_season").to_owned()
                } else {
                    crate::i18n::tr(&lang, "detail.download").to_owned()
                };
                let show_dl_btn = !offline_mode
                    || matches!(
                        hero_dl_state,
                        Some((velvet_core::downloads::DownloadStatus::Completed, false, _))
                    );

                if portrait {
                    // Image 4 Portrait Action Stack: full-width white Play, then equal side-by-side My List & Download
                    bar_ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        let play_resp = cinema_button(
                            ui,
                            "detail_play",
                            Some(Icon::Play),
                            &play_lbl,
                            true,
                            Vec2::new(action_bar_w, 42.0),
                        );
                        if play_resp.hovered() || play_resp.clicked() {
                            clicked_overlay_control = true;
                        }
                        if play_resp.clicked() {
                            action_play_best = true;
                        }

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let half_w = if show_dl_btn {
                                ((action_bar_w - 10.0) * 0.5).floor()
                            } else {
                                action_bar_w
                            };
                            let list_resp = cinema_button(
                                ui,
                                "detail_list",
                                Some(list_icon),
                                list_label,
                                false,
                                Vec2::new(half_w, 40.0),
                            );
                            if list_resp.hovered() || list_resp.clicked() {
                                clicked_overlay_control = true;
                            }
                            if list_resp.clicked() {
                                action_toggle_list = true;
                            }

                            if show_dl_btn {
                                let dl_resp = cinema_button(
                                    ui,
                                    "detail_hero_dl",
                                    Some(Icon::DownloadCircle),
                                    &dl_btn_label,
                                    false,
                                    Vec2::new(half_w, 40.0),
                                );
                                if dl_resp.hovered() || dl_resp.clicked() {
                                    clicked_overlay_control = true;
                                }
                                if dl_resp.clicked() {
                                    match hero_dl_state {
                                        Some((
                                            velvet_core::downloads::DownloadStatus::Completed,
                                            false,
                                            _,
                                        )) => {
                                            ctx.data_mut(|d| {
                                                let cur = d.get_temp::<bool>(dl_menu_id).unwrap_or(false);
                                                d.insert_temp(dl_menu_id, !cur);
                                            });
                                        }
                                        Some((
                                            velvet_core::downloads::DownloadStatus::Downloading,
                                            _,
                                            _,
                                        ))
                                        | Some((
                                            velvet_core::downloads::DownloadStatus::Queued,
                                            _,
                                            _,
                                        )) => {
                                            action_open_downloads = true;
                                        }
                                        _ if stub.media_type == "tv" => {
                                            action_dl_season = true;
                                        }
                                        _ => {
                                            action_dl_movie = true;
                                        }
                                    }
                                }
                                if matches!(
                                    hero_dl_state,
                                    Some((
                                        velvet_core::downloads::DownloadStatus::Completed,
                                        false,
                                        _,
                                    ))
                                ) {
                                    hero_dl_menu_anchor = Some(dl_resp.rect);
                                }
                            }
                        });
                    });
                } else {
                bar_ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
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
                        Vec2::new(play_btn_w, action_bar_h),
                    );
                    if play_resp.hovered() || play_resp.clicked() {
                        clicked_overlay_control = true;
                    }
                    if play_resp.clicked() {
                        action_play_best = true;
                    }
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

                    if show_dl_btn {
                        let dl_resp = glass_download_button(
                            ui,
                            "detail_hero_dl",
                            &dl_btn_label,
                            hero_dl_state,
                            &lang,
                            dt,
                        );
                        if dl_resp.hovered() || dl_resp.clicked() {
                            clicked_overlay_control = true;
                        }
                        if dl_resp.clicked() {
                            match hero_dl_state {
                                Some((
                                    velvet_core::downloads::DownloadStatus::Completed,
                                    false,
                                    _,
                                )) => {
                                    ctx.data_mut(|d| {
                                        let cur = d.get_temp::<bool>(dl_menu_id).unwrap_or(false);
                                        d.insert_temp(dl_menu_id, !cur);
                                    });
                                }
                                Some((
                                    velvet_core::downloads::DownloadStatus::Downloading,
                                    _,
                                    _,
                                ))
                                | Some((
                                    velvet_core::downloads::DownloadStatus::Queued,
                                    _,
                                    _,
                                )) => {
                                    action_open_downloads = true;
                                }
                                _ if stub.media_type == "tv" => {
                                    action_dl_season = true;
                                }
                                _ => {
                                    action_dl_movie = true;
                                }
                            }
                        }
                        let is_completed_hero = matches!(
                            hero_dl_state,
                            Some((
                                velvet_core::downloads::DownloadStatus::Completed,
                                false,
                                _,
                            ))
                        );
                        if is_completed_hero {
                            hero_dl_menu_anchor = Some(dl_resp.rect);
                        }
                    }

                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for rating_opt in [
                        UserRating::Love,
                        UserRating::Like,
                        UserRating::NotForMe,
                    ] {
                        let is_active = current_rating == Some(rating_opt);
                        let resp = rating_icon_button(
                            ui,
                            &format!("detail_rate_{}_{}", stub.id, rating_opt.as_str()),
                            rating_opt,
                            is_active,
                            &lang,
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
            }

            // Image 4 Portrait Synopsis + Cast + Genres cleanly below the Play / My List / Download stack
            if portrait {
                let overview_txt_p = detail_opt
                    .as_ref()
                    .map(|d| d.overview.as_str())
                    .unwrap_or(&stub.overview)
                    .trim();
                let cast_str_p = detail_opt
                    .as_ref()
                    .filter(|d| !d.cast.is_empty())
                    .map(|d| {
                        d.cast
                            .iter()
                            .take(5)
                            .map(|c| c.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    });
                let genres_str_p = detail_opt
                    .as_ref()
                    .filter(|d| !d.genres.is_empty())
                    .map(|d| d.genres.join(" · "));
                if !overview_txt_p.is_empty() || cast_str_p.is_some() || genres_str_p.is_some() {
                    ui.add_space(6.0);
                    padded_section(ui, pad_x, |ui, _| {
                        if !overview_txt_p.is_empty() {
                            ui.label(
                                egui::RichText::new(overview_txt_p)
                                    .font(font_regular(13.5))
                                    .color(Color32::from_rgb(230, 232, 240)),
                            );
                        }
                        if let Some(cast_s) = cast_str_p {
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(format!("{}{}", crate::i18n::tr(&lang, "detail.cast_label"), cast_s))
                                    .font(font_regular(12.0))
                                    .color(Palette::INK_SECONDARY),
                            );
                        }
                        if let Some(gen_s) = genres_str_p {
                            ui.add_space(3.0);
                            ui.label(
                                egui::RichText::new(format!("{}{}", crate::i18n::tr(&lang, "detail.genres_label"), gen_s))
                                    .font(font_regular(12.0))
                                    .color(Palette::INK_SECONDARY),
                            );
                        }
                    });
                }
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
                let season_numbers: Vec<u32> = if offline_mode {
                    let mut nums: Vec<u32> = tv_downloaded_records
                        .iter()
                        .filter_map(|r| r.season)
                        .collect();
                    nums.sort_unstable();
                    nums.dedup();
                    nums
                } else {
                    detail_opt
                        .as_ref()
                        .map(|d| {
                            d.seasons
                                .iter()
                                .filter(|s| s.season_number >= 1)
                                .map(|s| s.season_number)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                if !season_numbers.is_empty() {
                    ui.add_space(28.0);
                    padded_section(ui, pad_x, |ui, content_w| {
                        ui.label(
                            egui::RichText::new(crate::i18n::tr(&lang, "detail.episodes"))
                                .font(font_bold(22.0))
                                .color(Palette::INK),
                        );
                        ui.add_space(10.0);
                        let mut active_season_rect: Option<Rect> = None;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(24.0, 8.0);
                            for snum in &season_numbers {
                                let active = *snum == effective_season;
                                let label = format!(
                                    "{} {}",
                                    crate::i18n::tr(&lang, "detail.season"),
                                    snum
                                );
                                let tab_id = ui.make_persistent_id((
                                    "detail_season_tab",
                                    stub.id,
                                    *snum,
                                ));
                                let bold_galley = ui.painter().layout_no_wrap(
                                    label.clone(),
                                    font_bold(14.5),
                                    Palette::INK,
                                );
                                let tab_w = bold_galley.size().x.ceil();
                                let (trect, tresp) = ui.allocate_exact_size(
                                    Vec2::new(tab_w, 34.0),
                                    egui::Sense::click(),
                                );
                                let hov = if reduced {
                                    if tresp.hovered() { 1.0 } else { 0.0 }
                                } else {
                                    animate_exp_bool(&ctx, tab_id, tresp.hovered(), 18.0, 14.0, dt)
                                };
                                let text_col = if active {
                                    Palette::INK
                                } else {
                                    lerp_color(
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 155),
                                        Palette::INK,
                                        hov,
                                    )
                                };
                                ui.painter().text(
                                    Pos2::new(trect.center().x, trect.center().y - 1.5),
                                    egui::Align2::CENTER_CENTER,
                                    &label,
                                    if active {
                                        font_bold(14.5)
                                    } else {
                                        font_regular(14.5)
                                    },
                                    text_col,
                                );
                                if active {
                                    active_season_rect = Some(trect);
                                }
                                if tresp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if tresp.clicked() && !active {
                                    action_change_season = Some(*snum);
                                }
                            }
                        });
                        if let Some(trect) = active_season_rect {
                            let ind_id =
                                egui::Id::new(("detail_season_indicator", stub.id));
                            let mut ind = ctx.data_mut(|d| {
                                d.get_temp::<SeasonTabIndicatorState>(ind_id).unwrap_or(
                                    SeasonTabIndicatorState {
                                        season: effective_season,
                                        row_y: trect.bottom(),
                                        start_x: trect.left(),
                                        start_w: trect.width(),
                                        target_x: trect.left(),
                                        target_w: trect.width(),
                                        cur_x: trect.left(),
                                        cur_w: trect.width(),
                                        t: 1.0,
                                    },
                                )
                            });
                            let row_changed = (ind.row_y - trect.bottom()).abs() > 2.0;
                            if ind.season != effective_season {
                                ind.season = effective_season;
                                ind.row_y = trect.bottom();
                                ind.target_x = trect.left();
                                ind.target_w = trect.width();
                                if reduced || row_changed {
                                    ind.start_x = trect.left();
                                    ind.start_w = trect.width();
                                    ind.cur_x = trect.left();
                                    ind.cur_w = trect.width();
                                    ind.t = 1.0;
                                } else {
                                    ind.start_x = ind.cur_x;
                                    ind.start_w = ind.cur_w;
                                    ind.t = 0.0;
                                }
                            } else if (ind.target_x - trect.left()).abs() > 0.5
                                || (ind.target_w - trect.width()).abs() > 0.5
                                || row_changed
                            {
                                ind.row_y = trect.bottom();
                                ind.target_x = trect.left();
                                ind.target_w = trect.width();
                                if ind.t >= 1.0 || reduced || row_changed {
                                    ind.cur_x = trect.left();
                                    ind.cur_w = trect.width();
                                }
                            }
                            if ind.t < 1.0 {
                                ind.t = (ind.t + dt / 0.18).min(1.0);
                                let e = ease_out_quint(ind.t);
                                ind.cur_x = ind.start_x + (ind.target_x - ind.start_x) * e;
                                ind.cur_w = ind.start_w + (ind.target_w - ind.start_w) * e;
                                ctx.request_repaint();
                            } else {
                                ind.cur_x = ind.target_x;
                                ind.cur_w = ind.target_w;
                            }
                            ctx.data_mut(|d| d.insert_temp(ind_id, ind));
                            let ind_rect = Rect::from_min_size(
                                Pos2::new(ind.cur_x, trect.bottom() - 3.5),
                                Vec2::new(ind.cur_w.max(16.0), 2.5),
                            );
                            ui.painter().rect_filled(ind_rect, CornerRadius::same(2), accent);
                        }
                        ui.add_space(16.0);

                        if loading_episodes && display_episodes.is_empty() {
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
                                effective_season as u64,
                                0.16,
                            );
                            ui.scope(|ui| {
                                ui.multiply_opacity(season_alpha);
                                if season_y > 0.01 {
                                    ui.add_space(season_y);
                                }
                                let fallback_thumb_url = detail_opt
                                    .as_ref()
                                    .and_then(|d| d.backdrop_url.as_deref())
                                    .filter(|u| !app.images.is_failed(u))
                                    .or_else(|| {
                                        stub.backdrop_url
                                            .as_deref()
                                            .filter(|u| !app.images.is_failed(u))
                                    })
                                    .or(stub.poster_url.as_deref());
                                for ep in &display_episodes {
                                    let is_sel = selected_episode
                                        .as_ref()
                                        .map(|e| {
                                            e.season_number == ep.season_number
                                                && e.episode_number == ep.episode_number
                                        })
                                        .unwrap_or(false);
                                    match episode_row(
                                        app,
                                        ui,
                                        &stub.media_type,
                                        stub.id,
                                        ep,
                                        fallback_thumb_url,
                                        is_sel,
                                        content_w,
                                        dt,
                                    ) {
                                        EpisodeRowAction::None => {}
                                        EpisodeRowAction::Select => {
                                            action_select_episode =
                                                Some((ep.clone(), !show_sources));
                                        }
                                        EpisodeRowAction::Download => {
                                            action_dl_episode = Some(ep.clone());
                                        }
                                        EpisodeRowAction::OpenDownloads => {
                                            action_open_downloads = true;
                                        }
                                        EpisodeRowAction::OpenDownloadedMenu(anchor, id, path) => {
                                            ep_dl_menu_target = Some((anchor, id, path));
                                        }
                                    }
                                    ui.add_space(EPISODE_CARD_GAP);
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
                                card_bg,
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
                                egui::RichText::new(crate::i18n::tr(&lang, "detail.finding_servers"))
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
                            if stream_source_row(
                                ui,
                                src,
                                idx,
                                content_w,
                                accent,
                                elevated_bg,
                                &lang,
                                dt,
                            ) {
                                action_play_source = Some((*src).clone());
                            }
                            ui.add_space(8.0);
                        }
                    }
                });
            }

            // =========================================================================
            // 4. HOME-STYLE POSTER RAILS (OR SINGLE "OFFLINE LIBRARY" ROW IN OFFLINE MODE)
            // =========================================================================
            if offline_mode {
                let offline_items: Vec<MediaItem> = app
                    .offline_library_items()
                    .into_iter()
                    .filter(|m| !(m.id == stub.id && m.media_type == stub.media_type))
                    .collect();
                if !offline_items.is_empty() {
                    ui.add_space(28.0);
                    action_open_offline_detail = render_offline_library_rail(
                        app,
                        ui,
                        crate::i18n::tr(&lang, "downloads.offline_library"),
                        &offline_items,
                        dt,
                    );
                }
            } else if let Some(d) = detail_opt.as_ref() {
                let mut shown_keys: HashSet<(String, u64)> = HashSet::new();
                shown_keys.insert((d.media_type.clone(), d.id));

                let franchise_items = collect_detail_rail_items(
                    &d.franchise_items,
                    &app.hidden_keys,
                    &mut shown_keys,
                    30,
                );
                if !franchise_items.is_empty() {
                    let franchise_name = d
                        .collection_name
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(d.title.as_str());
                    let franchise_title = format!(
                        "{} {franchise_name}",
                        crate::i18n::tr(&lang, "detail.from_prefix")
                    );
                    ui.add_space(28.0);
                    crate::ui::home::render_paginated_media_rail(
                        app,
                        ui,
                        &format!("detail_franchise_{}", d.id),
                        &franchise_title,
                        None,
                        &franchise_items,
                        RowSource::DetailFranchise {
                            media_type: d.media_type.clone(),
                            id: d.id,
                            collection_id: d.collection_id,
                        },
                        dt,
                    );
                }

                let mlt_items = collect_detail_rail_items(
                    &d.recommendations,
                    &app.hidden_keys,
                    &mut shown_keys,
                    30,
                );
                if !mlt_items.is_empty() {
                    ui.add_space(28.0);
                    crate::ui::home::render_paginated_media_rail(
                        app,
                        ui,
                        &format!("detail_mlt_{}", d.id),
                        crate::i18n::tr(&lang, "detail.similar"),
                        None,
                        &mlt_items,
                        RowSource::DetailRecommendations {
                            media_type: d.media_type.clone(),
                            id: d.id,
                        },
                        dt,
                    );
                }

                if let Some(feed) = app.home_feed.clone() {
                    let is_tv = d.media_type == "tv";
                    let (genre_title, genre_source, genre_row_source) =
                        pick_detail_genre_rail(&feed, is_tv, &d.genres, &lang);
                    let genre_items = collect_detail_rail_items(
                        genre_source,
                        &app.hidden_keys,
                        &mut shown_keys,
                        24,
                    );
                    if !genre_items.is_empty() {
                        ui.add_space(28.0);
                        crate::ui::home::render_paginated_media_rail(
                            app,
                            ui,
                            &format!("detail_genre_{}", d.id),
                            genre_title,
                            None,
                            &genre_items,
                            genre_row_source,
                            dt,
                        );
                    }

                    let acclaimed_source = if is_tv {
                        &feed.top_rated_tv
                    } else {
                        &feed.top_rated_movies
                    };
                    let acclaimed_row_source = if is_tv {
                        RowSource::TopRatedTv
                    } else {
                        RowSource::TopRatedMovies
                    };
                    let acclaimed_items = collect_detail_rail_items(
                        acclaimed_source,
                        &app.hidden_keys,
                        &mut shown_keys,
                        24,
                    );
                    if !acclaimed_items.is_empty() {
                        ui.add_space(28.0);
                        crate::ui::home::render_paginated_media_rail(
                            app,
                            ui,
                            &format!("detail_acclaimed_{}", d.id),
                            crate::i18n::tr(&lang, "detail.critically_acclaimed"),
                            None,
                            &acclaimed_items,
                            acclaimed_row_source,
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
                        egui::RichText::new(format!(
                            "{} {}",
                            crate::i18n::tr(&lang, "detail.about"),
                            d.title
                        ))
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
                                egui::RichText::new(format!(
                                    "{}: ",
                                    crate::i18n::tr(&lang, "detail.cast")
                                ))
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
                                egui::RichText::new(format!(
                                    "{}: ",
                                    crate::i18n::tr(&lang, "detail.genres")
                                ))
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

    // Floating Top-Left Back Button with smooth 104px scroll scrim (respects Android portrait notch)
    let top_scrim_t = (app.detail_scroll_y / 72.0).clamp(0.0, 1.0);
    let top_scrim_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 104.0 + safe_top));
    let top_bar_rect = Rect::from_min_size(
        Pos2::new(full_rect.left(), full_rect.top() + safe_top),
        Vec2::new(full_rect.width(), 72.0),
    );
    egui::Area::new(egui::Id::new("detail_top_controls"))
        .fixed_pos(full_rect.min)
        .order(egui::Order::Foreground)
        .fade_in(false)
        .show(&ctx, |ui| {
            if top_scrim_t > 0.01 {
                paint_vertical_gradient(
                    ui.painter(),
                    top_scrim_rect,
                    with_alpha(scrim_bg, top_scrim_t),
                    with_alpha(canvas_bg, 0.0),
                    18,
                );
            }
            ui.allocate_new_ui(
                egui::UiBuilder::new().max_rect(top_bar_rect.shrink2(Vec2::new(pad_x, 16.0))),
                |ui| {
                    ui.horizontal_centered(|ui| {
                        if detail_glass_back_button(ui, "detail_back", dt).clicked() {
                            action_back = true;
                        }
                    });
                },
            );
        });

    // Animated compact frosted popover for hero "✓ Downloaded" button
    {
        let dl_menu_id = egui::Id::new(("detail_hero_dl_menu_open", stub.id, effective_season));
        let hero_anim_id = egui::Id::new(("detail_hero_dl_menu_anim", stub.id, effective_season));
        let is_open = hero_dl_menu_anchor.is_some()
            && ctx.data(|d| d.get_temp::<bool>(dl_menu_id).unwrap_or(false));
        let anchor_store_id = hero_anim_id.with("anchor");
        if let Some(a) = hero_dl_menu_anchor
            && is_open
        {
            ctx.data_mut(|d| d.insert_temp(anchor_store_id, a));
        }
        let labels = [
            crate::i18n::tr(&lang, "downloads.reveal_in_folder"),
            crate::i18n::tr(&lang, "downloads.redownload"),
            crate::i18n::tr(&lang, "downloads.remove_download"),
        ];
        if let Some(anchor) = hero_dl_menu_anchor
            .or_else(|| ctx.data(|d| d.get_temp::<Rect>(anchor_store_id)))
            && let Some((clicked_idx, should_close)) = render_animated_dl_popover(
                &ctx,
                "detail_hero_dl_popup_area",
                hero_anim_id,
                anchor,
                is_open,
                &labels,
                dt,
            )
        {
            if let Some(idx) = clicked_idx {
                match idx {
                    0 => {
                        if stub.media_type == "tv" {
                            action_reveal_season = Some(effective_season);
                        } else if let Some(ref rec) = movie_dl_record_opt
                            && let Some(ref fp) = rec.final_path
                        {
                            action_reveal_path = Some(std::path::PathBuf::from(fp));
                        }
                    }
                    1 => {
                        if stub.media_type == "tv" {
                            action_dl_season = true;
                        } else {
                            action_dl_movie = true;
                        }
                    }
                    2 => {
                        if stub.media_type == "tv" {
                            action_delete_season = Some(effective_season);
                        } else if let Some(ref rec) = movie_dl_record_opt {
                            action_delete_dl_id = Some(rec.id.clone());
                        }
                    }
                    _ => {}
                }
            }
            if should_close {
                ctx.data_mut(|d| d.insert_temp(dl_menu_id, false));
            }
        }
    }

    // Animated compact frosted popover for downloaded episode checkmark
    {
        let ep_menu_state_id = egui::Id::new(("detail_ep_dl_menu_state", stub.id));
        let ep_open_id = egui::Id::new(("detail_ep_dl_menu_open", stub.id));
        let ep_anim_id = egui::Id::new(("detail_ep_dl_menu_anim", stub.id));
        if let Some((anchor, rec_id, path_opt)) = ep_dl_menu_target {
            ctx.data_mut(|d| {
                let is_open = d.get_temp::<bool>(ep_open_id).unwrap_or(false);
                let cur =
                    d.get_temp::<(Rect, String, Option<std::path::PathBuf>)>(ep_menu_state_id);
                if is_open && cur.as_ref().is_some_and(|(_, id, _)| id == &rec_id) {
                    d.insert_temp(ep_open_id, false);
                } else {
                    d.insert_temp(ep_menu_state_id, (anchor, rec_id, path_opt));
                    d.insert_temp(ep_open_id, true);
                }
            });
        }
        let is_open = ctx.data(|d| d.get_temp::<bool>(ep_open_id).unwrap_or(false));
        let labels = [
            crate::i18n::tr(&lang, "downloads.reveal_in_folder"),
            crate::i18n::tr(&lang, "downloads.remove_download"),
        ];
        if let Some((anchor, rec_id, path_opt)) =
            ctx.data(|d| d.get_temp::<(Rect, String, Option<std::path::PathBuf>)>(ep_menu_state_id))
            && let Some((clicked_idx, should_close)) = render_animated_dl_popover(
                &ctx,
                "detail_ep_dl_popup_area",
                ep_anim_id,
                anchor,
                is_open,
                &labels,
                dt,
            )
        {
            if let Some(idx) = clicked_idx {
                match idx {
                    0 => {
                        if let Some(p) = path_opt {
                            action_reveal_path = Some(p);
                        }
                    }
                    1 => {
                        action_delete_dl_id = Some(rec_id);
                    }
                    _ => {}
                }
            }
            if should_close {
                ctx.data_mut(|d| d.insert_temp(ep_open_id, false));
            }
        }
    }

    if action_back {
        app.navigate_back_from_detail(&ctx);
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
    } else if action_open_downloads {
        app.open_downloads_tab();
    } else if let Some(path) = action_reveal_path {
        app.reveal_download_file(&path);
    } else if let Some(snum) = action_reveal_season {
        app.reveal_first_season_download(stub.id, snum);
    } else if let Some(id) = action_delete_dl_id {
        app.delete_download(&id, true);
    } else if let Some(snum) = action_delete_season {
        app.delete_season_downloads(stub.id, snum);
    } else if let Some(item) = action_open_offline_detail {
        app.open_downloaded_detail(item, &ctx);
    } else if action_dl_movie {
        app.open_download_modal_movie(&stub, &streams, &ctx);
    } else if action_dl_season {
        app.open_download_modal_season(&stub, effective_season, &episodes, &ctx);
    } else if let Some(ep) = action_dl_episode {
        let ep_streams: &[StreamSource] = if selected_episode.as_ref().is_some_and(|sel| {
            sel.season_number == ep.season_number && sel.episode_number == ep.episode_number
        }) {
            &streams
        } else {
            &[]
        };
        app.open_download_modal_episode(&stub, ep.season_number, &ep, ep_streams, &ctx);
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
                app.select_episode_and_resolve_with_resume(
                    target_ep,
                    !ask_source_mode,
                    target_resume,
                    &ctx,
                );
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
            } else {
                let ep_title = selected_episode.as_ref().map(|e| e.name.clone());
                let is_loading = app
                    .detail
                    .as_ref()
                    .is_some_and(|d| d.loading || d.loading_streams);
                if let Some(d) = app.detail.as_mut() {
                    d.autoplay_when_ready = true;
                }
                app.enter_player_resolving(
                    stub.clone(),
                    Some(target_s),
                    Some(target_e),
                    ep_title,
                    target_resume,
                    &ctx,
                );
                if !is_loading {
                    if let Some(ep) = selected_episode {
                        app.select_episode_and_resolve_with_resume(ep, true, target_resume, &ctx);
                    } else if let Some(p) = app.player.as_mut() {
                        p.resolving_streams = false;
                        p.snapshot.buffering = false;
                        p.buffer_alpha = 0.0;
                        p.stream_error =
                            Some("No playable streams found for this episode.".to_owned());
                    }
                }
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
        } else {
            let resume_secs = app.store.resume_position(&stub.media_type, stub.id, None, None);
            let is_loading = app
                .detail
                .as_ref()
                .is_some_and(|d| d.loading || d.loading_streams);
            if let Some(d) = app.detail.as_mut() {
                d.autoplay_when_ready = true;
            }
            app.enter_player_resolving(stub.clone(), None, None, None, resume_secs, &ctx);
            if !is_loading {
                app.resolve_current_detail_movie_streams(&ctx);
            }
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
    card_bg: Color32,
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
            lerp_color(card_bg, Palette::ELEVATED_HOVER, hov),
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
    let portrait = crate::theme::is_android_portrait(&ctx);
    let font = font_bold(if portrait { 13.0 } else { 15.0 });
    let measure = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE);
    let icon_sz = if portrait { 15.0 } else { 17.0 };
    let icon_gap = if portrait { 6.0 } else { 9.0 };
    let width = if portrait {
        (measure.size().x + icon_sz + icon_gap + 22.0).max(96.0).ceil()
    } else {
        (measure.size().x + icon_sz + icon_gap + 36.0).max(140.0).ceil()
    };
    let size = Vec2::new(width, if portrait { 42.0 } else { 46.0 });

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
    lang: &str,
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
        UserRating::NotForMe => crate::i18n::tr(lang, "detail.rate_dislike"),
        UserRating::Like => crate::i18n::tr(lang, "detail.rate_like"),
        UserRating::Love => crate::i18n::tr(lang, "detail.rate_love"),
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
    lang: &str,
) -> (&'static str, &'a [MediaItem], RowSource) {
    let has_genre = |needle: &str| {
        genres
            .iter()
            .any(|g| g.to_ascii_lowercase().contains(needle))
    };

    if is_tv {
        if has_genre("animation") || has_genre("anime") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.anime_tv"),
                &feed.anime_tv,
                RowSource::AnimePopular {
                    kind: AnimeKind::Seasons,
                    year: None,
                    season: AnimeSeason::All,
                },
            )
        } else if has_genre("thriller") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.thriller_tv"),
                &feed.thriller_tv,
                RowSource::DiscoverTv { genre_id: 53 },
            )
        } else if has_genre("sci-fi") || has_genre("science fiction") || has_genre("fantasy") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.scifi_fantasy_tv"),
                &feed.scifi_fantasy_tv,
                RowSource::DiscoverTv { genre_id: 10765 },
            )
        } else if has_genre("action") || has_genre("adventure") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.action_adv_tv"),
                &feed.action_adventure_tv,
                RowSource::DiscoverTv { genre_id: 10759 },
            )
        } else if has_genre("comedy") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.comedy_tv"),
                &feed.comedy_tv,
                RowSource::DiscoverTv { genre_id: 35 },
            )
        } else if has_genre("mystery") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.mystery_tv"),
                &feed.mystery_tv,
                RowSource::DiscoverTv { genre_id: 9648 },
            )
        } else if has_genre("documentary") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.docuseries"),
                &feed.docuseries_tv,
                RowSource::DiscoverTv { genre_id: 99 },
            )
        } else if has_genre("crime") || has_genre("drama") {
            (
                crate::i18n::tr(lang, "detail.genre_rail.crime_drama_tv"),
                &feed.crime_drama_tv,
                RowSource::DiscoverTv { genre_id: 80 },
            )
        } else if !feed.popular_tv.is_empty() {
            (
                crate::i18n::tr(lang, "detail.genre_rail.trending_tv"),
                &feed.popular_tv,
                RowSource::PopularTv,
            )
        } else {
            (
                crate::i18n::tr(lang, "detail.genre_rail.trending_tv"),
                &feed.trending_tv,
                RowSource::TrendingTv,
            )
        }
    } else if has_genre("animation") || has_genre("anime") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.anime_movies"),
            &feed.anime_movies,
            RowSource::AnimePopular {
                kind: AnimeKind::Movies,
                year: None,
                season: AnimeSeason::All,
            },
        )
    } else if has_genre("thriller") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.thriller_movies"),
            &feed.thriller_movies,
            RowSource::DiscoverMovie { genre_id: 53 },
        )
    } else if has_genre("action") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.action_adv_movies"),
            &feed.action_movies,
            RowSource::DiscoverMovie { genre_id: 28 },
        )
    } else if has_genre("science fiction") || has_genre("sci-fi") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.scifi_movies"),
            &feed.scifi_movies,
            RowSource::DiscoverMovie { genre_id: 878 },
        )
    } else if has_genre("fantasy") || has_genre("adventure") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.fantasy_adv_movies"),
            &feed.fantasy_adventure_movies,
            RowSource::DiscoverMovie { genre_id: 12 },
        )
    } else if has_genre("comedy") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.comedy_movies"),
            &feed.comedy_movies,
            RowSource::DiscoverMovie { genre_id: 35 },
        )
    } else if has_genre("romance") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.romance_movies"),
            &feed.romance_movies,
            RowSource::DiscoverMovie { genre_id: 10749 },
        )
    } else if has_genre("horror") || has_genre("mystery") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.horror_mystery_movies"),
            &feed.horror_mystery_movies,
            RowSource::DiscoverMovie { genre_id: 27 },
        )
    } else if has_genre("documentary") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.documentaries"),
            &feed.documentary_movies,
            RowSource::DiscoverMovie { genre_id: 99 },
        )
    } else if has_genre("crime") || has_genre("drama") {
        (
            crate::i18n::tr(lang, "detail.genre_rail.drama_crime_movies"),
            &feed.drama_crime_movies,
            RowSource::DiscoverMovie { genre_id: 18 },
        )
    } else if !feed.popular_movies.is_empty() {
        (
            crate::i18n::tr(lang, "detail.genre_rail.trending_movies"),
            &feed.popular_movies,
            RowSource::PopularMovies,
        )
    } else {
        (
            crate::i18n::tr(lang, "detail.genre_rail.trending_movies"),
            &feed.trending_movies,
            RowSource::TrendingMovies,
        )
    }
}

fn render_detail_error_card(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    full_rect: Rect,
    err: &str,
) {
    let elevated_bg = crate::theme::surface_elevated_color(app.surface_theme_key());
    let card_w = (full_rect.width() - 48.0).clamp(300.0, 460.0);
    let top_space = ((full_rect.height() - 240.0) * 0.42).max(80.0);
    ui.add_space(top_space);
    ui.vertical_centered(|ui| {
        egui::Frame::NONE
            .fill(elevated_bg)
            .stroke(Stroke::new(1.0_f32, HARBOR_HAIRLINE))
            .corner_radius(CornerRadius::same(Radius::MODAL))
            .inner_margin(egui::Margin::symmetric(28, 26))
            .show(ui, |ui| {
                ui.set_width(card_w - 56.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::tr(app.app_language(), "detail.load_error"))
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
                            app.navigate_back_from_detail(ui.ctx());
                        }
                    });
                });
            });
    });
}

#[allow(clippy::too_many_arguments)]
/// Circular translucent frosted-glass back button (`36x36`, zero border, `scale(0.95)` press).
fn detail_glass_back_button(ui: &mut egui::Ui, id_salt: &str, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let pid = ui.make_persistent_id(id_salt);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let hover_e = if reduced {
        if hovered { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, pid.with("hover"), hovered, 18.0, 14.0, dt)
    };
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, pid.with("press"), pressed, 28.0, 22.0, dt)
    };

    let scale = if reduced { 1.0 } else { 1.0 - 0.05 * press_e };
    let center = rect.center();
    let painter = ui.painter();

    let rest_fill = Color32::from_rgba_premultiplied(18, 18, 22, 18);
    let hover_fill = Color32::from_rgba_premultiplied(36, 36, 42, 36);
    let fill = lerp_color(rest_fill, hover_fill, hover_e.max(press_e));
    painter.circle_filled(center, 18.0 * scale, fill);

    let icon_sz = 18.0 * scale;
    let shadow_rect = Rect::from_center_size(center + Vec2::new(0.0, 1.0), Vec2::splat(icon_sz));
    paint_icon(
        painter,
        shadow_rect,
        Icon::ArrowLeft,
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
    );
    paint_icon(
        painter,
        Rect::from_center_size(center, Vec2::splat(icon_sz)),
        Icon::ArrowLeft,
        Color32::WHITE,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

enum EpisodeRowAction {
    None,
    Select,
    Download,
    OpenDownloads,
    OpenDownloadedMenu(Rect, String, Option<std::path::PathBuf>),
}

fn paint_download_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let sw = (s * 0.105).clamp(1.4_f32, 2.4_f32);
    let stroke = Stroke::new(sw, color);
    // Vertical shaft
    let top_y = c.y - s * 0.34;
    let tip_y = c.y + s * 0.14;
    painter.line_segment([Pos2::new(c.x, top_y), Pos2::new(c.x, tip_y)], stroke);
    // Arrowhead
    let wing = s * 0.22;
    painter.line_segment(
        [Pos2::new(c.x - wing, tip_y - wing), Pos2::new(c.x, tip_y)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x + wing, tip_y - wing), Pos2::new(c.x, tip_y)],
        stroke,
    );
    // Tray base
    let tray_y = c.y + s * 0.32;
    let tray_half = s * 0.34;
    let tray_lip = s * 0.14;
    painter.line_segment(
        [
            Pos2::new(c.x - tray_half, tray_y - tray_lip),
            Pos2::new(c.x - tray_half, tray_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(c.x - tray_half, tray_y),
            Pos2::new(c.x + tray_half, tray_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(c.x + tray_half, tray_y - tray_lip),
            Pos2::new(c.x + tray_half, tray_y),
        ],
        stroke,
    );
}

/// Renders a compact content-hugging (`168..=196px`) frosted popover right-aligned to `anchor`
/// with smooth open (`150ms`) / close (`110ms`) fade + Y-lift + subtle scale, snapping on `Esc`.
fn render_animated_dl_popover(
    ctx: &egui::Context,
    area_id: &'static str,
    anim_id: egui::Id,
    anchor: Rect,
    is_open: bool,
    labels: &[&str],
    dt: f32,
) -> Option<(Option<usize>, bool)> {
    let reduced = is_reduced_motion(ctx);
    let esc_pressed = is_open && ctx.input(|i| i.key_pressed(egui::Key::Escape));

    let mut t = ctx.data(|d| d.get_temp::<f32>(anim_id).unwrap_or(0.0));
    if esc_pressed {
        ctx.data_mut(|d| d.insert_temp(anim_id, 0.0_f32));
        return Some((None, true));
    } else if reduced {
        t = if is_open { 1.0 } else { 0.0 };
    } else if is_open {
        t = (t + dt / 0.15).min(1.0);
    } else {
        t = (t - dt / 0.11).max(0.0);
    }
    ctx.data_mut(|d| d.insert_temp(anim_id, t));

    if t <= 0.01 {
        return if is_open { Some((None, false)) } else { None };
    }
    if (is_open && t < 1.0) || (!is_open && t > 0.0) {
        ctx.request_repaint();
    }

    let e = ease_out_quint(t);
    let scale = if reduced { 1.0 } else { 0.95 + 0.05 * e };
    let y_lift = if reduced { 0.0 } else { (1.0 - e) * -4.0 };

    let font = font_regular(13.5);
    let max_label_w = labels
        .iter()
        .map(|lbl| {
            ctx.fonts(|f| {
                f.layout_no_wrap((*lbl).to_owned(), font.clone(), Color32::WHITE)
                    .size()
                    .x
            })
        })
        .fold(0.0_f32, f32::max);
    let inner_pad = 6.0_f32;
    let menu_w = (max_label_w + 26.0).ceil().clamp(168.0, 196.0);
    let outer_w = menu_w + inner_pad * 2.0;
    let screen = ctx.screen_rect();
    let menu_x = (anchor.right() - outer_w)
        .clamp(screen.left() + 8.0, (screen.right() - outer_w - 8.0).max(8.0));
    let item_h = 34.0_f32;
    let item_gap = 2.0_f32;
    let content_h = labels.len() as f32 * item_h + labels.len().saturating_sub(1) as f32 * item_gap;
    let outer_h = content_h + inner_pad * 2.0;
    let menu_y = (anchor.bottom() + 6.0 + y_lift)
        .min((screen.bottom() - outer_h - 8.0).max(screen.top() + 8.0));
    let menu_pos = Pos2::new(menu_x, menu_y);
    let target_rect = Rect::from_min_size(menu_pos, Vec2::new(outer_w, outer_h));
    let draw_rect = Rect::from_center_size(
        Pos2::new(
            target_rect.right() - (outer_w * scale) * 0.5,
            target_rect.top() + (outer_h * scale) * 0.5,
        ),
        Vec2::new(outer_w * scale, outer_h * scale),
    );

    let mut clicked_idx: Option<usize> = None;
    let mut should_close = false;
    let area = egui::Area::new(egui::Id::new(area_id))
        .fixed_pos(draw_rect.min)
        .order(egui::Order::Foreground)
        .interactable(is_open)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_opacity(e);
            ui.painter().rect_filled(
                draw_rect,
                CornerRadius::same(10),
                Color32::from_rgba_unmultiplied(20, 20, 26, (245.0 * e).round() as u8),
            );
            let mut body_ui = ui.new_child(
                egui::UiBuilder::new().max_rect(draw_rect.shrink(inner_pad)),
            );
            body_ui.set_width(menu_w * scale);
            body_ui.spacing_mut().item_spacing.y = item_gap * scale;
            for (idx, lbl) in labels.iter().enumerate() {
                if frosted_menu_item(&mut body_ui, menu_w * scale, item_h * scale, lbl) {
                    clicked_idx = Some(idx);
                    should_close = true;
                }
            }
        });

    if is_open && !should_close && ctx.input(|i| i.pointer.any_pressed()) {
        let p = ctx.input(|i| i.pointer.interact_pos().unwrap_or(Pos2::ZERO));
        if !area.response.rect.contains(p) && !target_rect.contains(p) && !anchor.contains(p) {
            should_close = true;
        }
    }
    Some((clicked_idx, should_close))
}

fn frosted_menu_item(ui: &mut egui::Ui, width: f32, height: f32, label: &str) -> bool {
    let ctx = ui.ctx().clone();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(120.0), height.max(24.0)), egui::Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(255, 255, 255, 22),
        );
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        Pos2::new(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font_regular(13.5),
        Palette::INK,
    );
    resp.clicked()
}

fn render_offline_library_rail(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    title: &str,
    items: &[MediaItem],
    dt: f32,
) -> Option<MediaItem> {
    let mut clicked: Option<MediaItem> = None;
    padded_section(ui, GUTTER_X, |ui, _| {
        ui.label(
            egui::RichText::new(title)
                .font(font_bold(20.0))
                .color(Palette::INK),
        );
    });
    ui.add_space(12.0);
    egui::ScrollArea::horizontal()
        .id_salt("detail_offline_library_rail")
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(GUTTER_X);
                ui.spacing_mut().item_spacing.x = 14.0;
                for (idx, item) in items.iter().enumerate() {
                    if crate::ui::home::poster_card(
                        app,
                        ui,
                        item,
                        &format!("offline_rail_{}", item.id),
                        Vec2::new(168.0, 252.0),
                        idx,
                        dt,
                    ) {
                        clicked = Some(item.clone());
                    }
                }
                ui.add_space(GUTTER_X);
            });
        });
    clicked
}

fn glass_download_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    base_label: &str,
    dl_state: Option<(velvet_core::downloads::DownloadStatus, bool, f32)>,
    lang: &str,
    dt: f32,
) -> egui::Response {
    use velvet_core::downloads::DownloadStatus;
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let (label, is_completed, progress_opt) = match dl_state {
        Some((DownloadStatus::Completed, false, _)) => (base_label.to_owned(), true, None),
        Some((DownloadStatus::Downloading, _, p)) => {
            let pct = (p * 100.0).round().clamp(0.0, 100.0) as u32;
            (
                format!("{} {pct}%", crate::i18n::tr(lang, "detail.downloading_pct")),
                false,
                Some(p.clamp(0.0, 1.0)),
            )
        }
        Some((DownloadStatus::Queued, _, _)) => (
            crate::i18n::tr(lang, "downloads.status_queued").to_owned(),
            false,
            Some(0.0),
        ),
        _ => (base_label.to_owned(), false, None),
    };
    let portrait = crate::theme::is_android_portrait(&ctx);
    let label = if portrait && !is_completed && progress_opt.is_none() {
        crate::i18n::tr(lang, "detail.download").to_owned()
    } else {
        label
    };
    let font = font_bold(if portrait { 13.0 } else { 15.0 });
    let measure = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
    let icon_sz = if portrait { 15.0 } else { 17.0 };
    let icon_gap = if portrait { 6.0 } else { 9.0 };
    let width = if portrait {
        (measure.size().x + icon_sz + icon_gap + 22.0)
            .max(96.0)
            .ceil()
    } else {
        (measure.size().x + icon_sz + icon_gap + 36.0)
            .max(140.0)
            .ceil()
    };
    let size = Vec2::new(width, if portrait { 42.0 } else { 46.0 });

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

    // Matches glass_my_list_button pixel-for-pixel (borderless frosted translucent glass)
    let fill = if is_completed {
        let a = (28.0 + 18.0 * hov).round() as u8;
        Color32::from_rgba_premultiplied(a, a, a, a)
    } else {
        let a = (20.0 + 16.0 * hov).round() as u8;
        Color32::from_rgba_premultiplied(a, a, a, a)
    };
    let icon_col = if is_completed {
        Color32::WHITE
    } else {
        lerp_color(Color32::from_rgba_unmultiplied(245, 245, 250, 238), Color32::WHITE, hov)
    };
    let text_col = Color32::WHITE;

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(BTN_RADIUS as u8), fill);

    if let Some(p) = progress_opt {
        let bar_h = 3.0_f32;
        let fill_w = (draw_rect.width() - 8.0) * p.clamp(0.0, 1.0);
        if fill_w > 1.0 {
            let fill_rect = Rect::from_min_size(
                Pos2::new(draw_rect.left() + 4.0, draw_rect.bottom() - bar_h - 1.0),
                Vec2::new(fill_w, bar_h),
            );
            painter.rect_filled(fill_rect, CornerRadius::same(2), Color32::WHITE);
        }
    }

    let galley = painter.layout_no_wrap(label, font, text_col);
    let total_w = icon_sz + icon_gap + galley.size().x;
    let start_x = draw_rect.center().x - total_w * 0.5;
    let icon_rect = Rect::from_center_size(
        Pos2::new(start_x + icon_sz * 0.5, draw_rect.center().y),
        Vec2::splat(icon_sz),
    );
    if is_completed {
        paint_icon(painter, icon_rect, Icon::Check, icon_col);
    } else {
        paint_download_icon(painter, icon_rect, icon_col);
    }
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

#[allow(clippy::too_many_arguments)]
fn episode_row(
    app: &mut VelvetApp,
    ui: &mut egui::Ui,
    media_type: &str,
    media_id: u64,
    ep: &EpisodeItem,
    fallback_thumb_url: Option<&str>,
    selected: bool,
    width: f32,
    dt: f32,
) -> EpisodeRowAction {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let surface_theme = app.surface_theme_key().to_owned();
    let ep_canvas_bg = crate::theme::surface_canvas_color(&surface_theme);
    let ep_scrim_bg = crate::theme::surface_scrim_color(&surface_theme);
    let id = ui.make_persistent_id(("ep_row", ep.season_number, ep.episode_number));

    let ep_prefix = crate::i18n::tr(app.app_language(), "detail.episode_prefix");
    let trimmed_ep_name = ep.name.trim();
    let display_ep_name = if trimmed_ep_name.is_empty() {
        format!("{ep_prefix} {}", ep.episode_number)
    } else if let Some(rest) = trimmed_ep_name.strip_prefix("Episode ") {
        format!("{ep_prefix} {rest}")
    } else {
        ep.name.clone()
    };

    if crate::theme::is_android_portrait(&ctx) || width < 520.0 {
        let card_pad = 12.0_f32;
        let thumb_w = 122.0_f32;
        let thumb_h = 69.0_f32;
        let dl_btn_size = 34.0_f32;
        let mid_w = (width - card_pad * 2.0 - thumb_w - 12.0 - dl_btn_size - 6.0).max(96.0);
        let title_str = format!("{}. {}", ep.episode_number, display_ep_name);
        let title_g = ui.painter().layout(title_str, font_bold(14.5), Palette::INK, mid_w);
        let rt_str = ep.runtime.filter(|r| *r > 0).map(|r| format!("{r}m"));
        let rt_h = if rt_str.is_some() { 18.0 } else { 0.0 };
        let top_row_h = thumb_h.max(title_g.size().y + rt_h + 4.0);
        let has_overview = !ep.overview.trim().is_empty();
        let ov_g = if has_overview {
            Some(ui.painter().layout(
                truncate_chars(&ep.overview, 180),
                font_regular(12.5),
                Palette::INK_SECONDARY,
                (width - card_pad * 2.0).max(160.0),
            ))
        } else {
            None
        };
        let ov_h = ov_g.as_ref().map(|g| 10.0 + g.size().y).unwrap_or(0.0);
        let row_h = card_pad * 2.0 + top_row_h + ov_h;

        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, row_h), egui::Sense::click());
        let hovered = response.hovered();
        let accent = app.accent_color();
        let (bg, border_stroke) = episode_card_visual_style(selected, if hovered { 1.0 } else { 0.0 });
        let card_cr = CornerRadius::same(EPISODE_CARD_RADIUS);
        ui.painter().rect_filled(rect, card_cr, bg);
        if border_stroke != Stroke::NONE {
            ui.painter()
                .rect_stroke(rect, card_cr, border_stroke, egui::StrokeKind::Inside);
        }

        let thumb_rect = Rect::from_min_size(
            Pos2::new(rect.left() + card_pad, rect.top() + card_pad),
            Vec2::new(thumb_w, thumb_h),
        );
        let thumb_cr = CornerRadius::same(8);
        ui.painter().rect_filled(
            thumb_rect,
            thumb_cr,
            Color32::from_rgba_premultiplied(18, 18, 24, 18),
        );
        let thumb_url = ep
            .still_url
            .as_deref()
            .filter(|u| !app.images.is_failed(u))
            .or(fallback_thumb_url);
        if let Some(url) = thumb_url
            && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url)
        {
            let uv = cover_uv(size, thumb_rect.size());
            paint_rounded_image(
                ui,
                thumb_rect,
                tex,
                uv,
                thumb_cr,
                with_alpha(Color32::WHITE, alpha),
            );
        }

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
                let track_rect = Rect::from_min_max(
                    Pos2::new(thumb_rect.left(), thumb_rect.bottom() - 3.0),
                    thumb_rect.max,
                );
                ui.painter().rect_filled(track_rect, CornerRadius::ZERO, with_alpha(ep_canvas_bg, 0.78));
                ui.painter().rect_filled(
                    Rect::from_min_size(track_rect.min, Vec2::new((thumb_w * prog).max(2.0), 3.0)),
                    CornerRadius::same(1),
                    accent,
                );
            }
        }

        // Subtle centered play indicator on thumbnail
        ui.painter().circle_filled(
            thumb_rect.center(),
            15.0,
            Color32::from_rgba_unmultiplied(14, 14, 20, 155),
        );
        paint_icon(
            ui.painter(),
            Rect::from_center_size(thumb_rect.center() + Vec2::new(1.0, 0.0), Vec2::splat(11.0)),
            Icon::Play,
            Color32::WHITE,
        );

        let mid_x = thumb_rect.right() + 12.0;
        let title_y = thumb_rect.top() + 2.0;
        let title_h = title_g.size().y;
        ui.painter().galley(Pos2::new(mid_x, title_y), title_g, Palette::INK);
        if let Some(rt_txt) = rt_str {
            let rt_col = Color32::from_rgba_unmultiplied(255, 255, 255, 145);
            let rt_g = ui.painter().layout_no_wrap(rt_txt, font_regular(12.5), rt_col);
            ui.painter().galley(Pos2::new(mid_x, title_y + title_h + 4.0), rt_g, rt_col);
        }

        let dl_center = Pos2::new(
            rect.right() - card_pad - dl_btn_size * 0.5,
            thumb_rect.center().y,
        );
        let dl_rect = Rect::from_center_size(dl_center, Vec2::splat(dl_btn_size));
        let dl_id = id.with("dl_btn");
        let dl_resp = ui.interact(dl_rect, dl_id, egui::Sense::click());
        let dl_rec_info = app
            .download_for_episode(media_id, ep.season_number, ep.episode_number)
            .map(|rec| {
                (
                    rec.status,
                    rec.file_missing,
                    rec.progress_fraction(),
                    rec.id.clone(),
                    rec.final_path.as_deref().map(std::path::PathBuf::from),
                )
            });
        let dl_state = dl_rec_info.as_ref().map(|(s, m, p, _, _)| (*s, *m, *p));
        let p = ui.painter();
        match dl_state {
            Some((velvet_core::downloads::DownloadStatus::Completed, false, _)) => {
                paint_icon(p, Rect::from_center_size(dl_center, Vec2::splat(16.0)), Icon::Check, Color32::WHITE);
            }
            Some((velvet_core::downloads::DownloadStatus::Downloading, _, frac)) => {
                let pct = (frac * 100.0).round().clamp(0.0, 100.0) as u32;
                p.circle_filled(dl_center, 15.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
                p.text(dl_center, egui::Align2::CENTER_CENTER, format!("{pct}"), font_bold(9.5), Color32::WHITE);
            }
            Some((velvet_core::downloads::DownloadStatus::Queued, _, _)) => {
                p.text(dl_center, egui::Align2::CENTER_CENTER, "…", font_bold(12.0), Palette::INK_SECONDARY);
            }
            _ => {
                paint_download_icon(p, Rect::from_center_size(dl_center, Vec2::splat(16.0)), Color32::from_rgba_unmultiplied(230, 230, 238, 210));
            }
        }

        if let Some(ov_galley) = ov_g {
            ui.painter().galley(
                Pos2::new(rect.left() + card_pad, rect.top() + card_pad + top_row_h + 10.0),
                ov_galley,
                Palette::INK_SECONDARY,
            );
        }

        if dl_resp.clicked() {
            return match dl_rec_info {
                Some((velvet_core::downloads::DownloadStatus::Completed, false, _, rec_id, path_opt)) => {
                    EpisodeRowAction::OpenDownloadedMenu(dl_rect, rec_id, path_opt)
                }
                Some((velvet_core::downloads::DownloadStatus::Downloading, _, _, _, _))
                | Some((velvet_core::downloads::DownloadStatus::Queued, _, _, _, _)) => {
                    EpisodeRowAction::OpenDownloads
                }
                _ => EpisodeRowAction::Download,
            };
        }
        return if response.clicked() {
            EpisodeRowAction::Select
        } else {
            EpisodeRowAction::None
        };
    }

    let num_gap = 10.0_f32;
    let thumb_left_off = EPISODE_CARD_PAD_X + EPISODE_NUM_COL_W + num_gap;
    let text_gap = 20.0_f32;
    let text_offset_x = thumb_left_off + EPISODE_THUMB_WIDTH + text_gap;
    let right_pad = EPISODE_CARD_PAD_X + 4.0;
    let dl_reserve = 46.0;
    let duration_reserve = if ep.runtime.filter(|r| *r > 0).is_some() {
        60.0
    } else {
        0.0
    };
    let text_w = (width - text_offset_x - right_pad - dl_reserve).max(160.0);
    let now_playing_lbl =
        crate::i18n::tr(app.app_language(), "detail.now_playing").to_uppercase();
    let playing_badge_w = if selected {
        measure_badge(ui.painter(), &now_playing_lbl).x + 12.0
    } else {
        0.0
    };
    let title_w = (text_w - duration_reserve - playing_badge_w).max(120.0);
    let title_g = ui.painter().layout(
        display_ep_name,
        font_bold(16.5),
        Palette::INK,
        title_w,
    );
    let ov_w = (text_w - duration_reserve - 12.0).clamp(120.0, EPISODE_SYNOPSIS_MAX_W);
    let ov_g = ui.painter().layout(
        truncate_chars(&ep.overview, 260),
        font_regular(13.5),
        Palette::INK_SECONDARY,
        ov_w,
    );
    let text_block_h = title_g.size().y + 8.0 + ov_g.size().y;
    let row_h = (text_block_h + EPISODE_CARD_PAD_Y * 2.0).max(EPISODE_CARD_MIN_HEIGHT);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, row_h), egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let hover_e = if reduced {
        if hovered { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("h"), hovered, 16.0, 13.0, dt)
    };
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let press_scale = if reduced { 1.0 } else { 1.0 - 0.005 * press_e };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * press_scale);

    let accent = app.accent_color();
    let (bg, border_stroke) = episode_card_visual_style(selected, hover_e);
    let card_cr = CornerRadius::same(EPISODE_CARD_RADIUS);
    ui.painter().rect_filled(draw_rect, card_cr, bg);
    if border_stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(draw_rect, card_cr, border_stroke, egui::StrokeKind::Inside);
    }

    let num_col = if selected {
        accent
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(255, 255, 255, 145),
            Palette::INK,
            hover_e,
        )
    };
    let num_galley = ui
        .painter()
        .layout_no_wrap(format!("{}", ep.episode_number), font_bold(18.0), num_col);
    let num_center_x = draw_rect.left() + EPISODE_CARD_PAD_X + EPISODE_NUM_COL_W * 0.5;
    ui.painter().galley(
        Pos2::new(
            num_center_x - num_galley.size().x * 0.5,
            draw_rect.center().y - num_galley.size().y * 0.5,
        ),
        num_galley,
        num_col,
    );

    let thumb_rect = Rect::from_min_size(
        Pos2::new(
            draw_rect.left() + thumb_left_off,
            draw_rect.center().y - EPISODE_THUMB_HEIGHT * 0.5,
        ),
        Vec2::new(EPISODE_THUMB_WIDTH, EPISODE_THUMB_HEIGHT),
    );
    let thumb_cr = CornerRadius::same(EPISODE_THUMB_RADIUS);
    ui.painter().rect_filled(
        thumb_rect,
        thumb_cr,
        Color32::from_rgba_premultiplied(18, 18, 24, 18),
    );
    let thumb_url = ep
        .still_url
        .as_deref()
        .filter(|u| !app.images.is_failed(u))
        .or(fallback_thumb_url);
    if let Some(url) = thumb_url
        && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url)
    {
        let uv = cover_uv(size, thumb_rect.size());
        paint_rounded_image(
            ui,
            thumb_rect,
            tex,
            uv,
            thumb_cr,
            with_alpha(Color32::WHITE, alpha),
        );
    }

    let painter = ui.painter();

    // Per-episode watched progress bar along bottom edge of thumbnail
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
                with_alpha(ep_canvas_bg, 195.0 / 255.0),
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
                    thumb_rect.right() - badge_sz.x - 6.0,
                    thumb_rect.top() + 6.0,
                );
                paint_badge(
                    painter,
                    badge_pos,
                    "Watched",
                    Palette::EMERALD,
                    ep_scrim_bg,
                    Some(Color32::from_rgba_unmultiplied(34, 197, 94, 110)),
                );
            }
        }
    }

    let play_vis = if selected {
        hover_e.max(0.85)
    } else {
        hover_e
    };
    if play_vis > 0.02 {
        let play_scale = if reduced { 1.0 } else { 0.90 + 0.10 * play_vis };
        painter.circle_filled(
            thumb_rect.center(),
            22.0 * play_scale,
            Color32::from_rgba_unmultiplied(14, 14, 20, (175.0 * play_vis) as u8),
        );
        painter.circle_stroke(
            thumb_rect.center(),
            22.0 * play_scale,
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (72.0 * play_vis) as u8),
            ),
        );
        paint_icon(
            painter,
            Rect::from_center_size(
                thumb_rect.center() + Vec2::new(1.5, 0.0),
                Vec2::splat(16.0 * play_scale),
            ),
            Icon::Play,
            with_alpha(Palette::INK, play_vis),
        );
    }

    let text_x = thumb_rect.right() + text_gap;
    let text_top = draw_rect.center().y - text_block_h * 0.5;
    let title_w_actual = title_g.size().x;
    let title_h = title_g.size().y;
    painter.galley(Pos2::new(text_x, text_top), title_g, Palette::INK);

    if selected {
        let badge_sz = measure_badge(painter, &now_playing_lbl);
        let badge_x = text_x + title_w_actual + 10.0;
        let max_badge_right = draw_rect.right() - right_pad - duration_reserve;
        if badge_x + badge_sz.x <= max_badge_right {
            paint_badge(
                painter,
                Pos2::new(badge_x, text_top + (title_h - badge_sz.y) * 0.5),
                &now_playing_lbl,
                accent,
                premul_tint(accent, 42),
                None,
            );
        }
    }

    let dl_btn_size = 34.0;
    let dl_center = Pos2::new(
        draw_rect.right() - right_pad - dl_btn_size * 0.5,
        draw_rect.center().y,
    );
    let dl_rect = Rect::from_center_size(dl_center, Vec2::splat(dl_btn_size));
    let dl_id = id.with("dl_btn");
    let dl_resp = ui.interact(dl_rect, dl_id, egui::Sense::click());
    let dl_rec_info = app
        .download_for_episode(media_id, ep.season_number, ep.episode_number)
        .map(|rec| {
            (
                rec.status,
                rec.file_missing,
                rec.progress_fraction(),
                rec.id.clone(),
                rec.final_path.as_deref().map(std::path::PathBuf::from),
            )
        });
    let dl_state = dl_rec_info.as_ref().map(|(s, m, p, _, _)| (*s, *m, *p));

    let rt_right = dl_rect.left() - 12.0;
    if let Some(rt) = ep.runtime.filter(|r| *r > 0) {
        let rt_col = Color32::from_rgba_unmultiplied(255, 255, 255, 150);
        let rt_g = ui
            .painter()
            .layout_no_wrap(format!("{rt}m"), font_regular(13.5), rt_col);
        ui.painter().galley(
            Pos2::new(
                rt_right - rt_g.size().x,
                draw_rect.center().y - rt_g.size().y * 0.5,
            ),
            rt_g,
            rt_col,
        );
    }

    ui.painter().galley(
        Pos2::new(text_x, text_top + title_h + 8.0),
        ov_g,
        Palette::INK_SECONDARY,
    );

    // Compact borderless monochrome episode download button (icon / progress / bare white check)
    let dl_hov = if reduced {
        if dl_resp.hovered() { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, dl_id.with("h"), dl_resp.hovered(), 18.0, 14.0, dt)
    };
    let dl_prs = if reduced {
        0.0
    } else {
        animate_exp_bool(
            &ctx,
            dl_id.with("p"),
            dl_resp.is_pointer_button_down_on(),
            28.0,
            22.0,
            dt,
        )
    };
    let dl_scale = 1.0 - 0.04 * dl_prs;
    let dl_r = 16.0 * dl_scale;
    let p = ui.painter();
    match dl_state {
        Some((velvet_core::downloads::DownloadStatus::Completed, false, _)) => {
            if dl_hov > 0.01 {
                p.circle_filled(
                    dl_center,
                    dl_r,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (20.0 * dl_hov) as u8),
                );
            }
            paint_icon(
                p,
                Rect::from_center_size(dl_center, Vec2::splat(16.0 * dl_scale)),
                Icon::Check,
                Color32::WHITE,
            );
        }
        Some((velvet_core::downloads::DownloadStatus::Downloading, _, frac)) => {
            p.circle_filled(dl_center, dl_r, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
            let pct = (frac * 100.0).round().clamp(0.0, 100.0) as u32;
            let arc_pts: Vec<Pos2> = {
                let steps = ((frac.clamp(0.02, 1.0)) * 28.0).ceil() as usize;
                (0..=steps)
                    .map(|i| {
                        let a = -std::f32::consts::FRAC_PI_2
                            + std::f32::consts::TAU * frac.clamp(0.02, 1.0)
                                * (i as f32 / steps.max(1) as f32);
                        Pos2::new(dl_center.x + a.cos() * dl_r, dl_center.y + a.sin() * dl_r)
                    })
                    .collect()
            };
            p.add(egui::Shape::line(arc_pts, Stroke::new(2.0_f32, Color32::WHITE)));
            p.text(
                dl_center,
                egui::Align2::CENTER_CENTER,
                format!("{pct}"),
                font_bold(9.5),
                Color32::WHITE,
            );
        }
        Some((velvet_core::downloads::DownloadStatus::Queued, _, _)) => {
            p.circle_filled(dl_center, dl_r, Color32::from_rgba_unmultiplied(255, 255, 255, 12));
            p.text(
                dl_center,
                egui::Align2::CENTER_CENTER,
                "…",
                font_bold(12.0),
                Palette::INK_SECONDARY,
            );
        }
        _ => {
            if dl_hov > 0.01 {
                p.circle_filled(
                    dl_center,
                    dl_r,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (24.0 * dl_hov) as u8),
                );
            }
            paint_download_icon(
                p,
                Rect::from_center_size(dl_center, Vec2::splat(16.0 * dl_scale)),
                lerp_color(Color32::from_rgba_unmultiplied(230, 230, 238, 210), Color32::WHITE, dl_hov),
            );
        }
    }

    if dl_resp.hovered() || hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if dl_resp.clicked() {
        return match dl_rec_info {
            Some((
                velvet_core::downloads::DownloadStatus::Completed,
                false,
                _,
                rec_id,
                path_opt,
            )) => EpisodeRowAction::OpenDownloadedMenu(dl_rect, rec_id, path_opt),
            Some((velvet_core::downloads::DownloadStatus::Downloading, _, _, _, _))
            | Some((velvet_core::downloads::DownloadStatus::Queued, _, _, _, _)) => {
                EpisodeRowAction::OpenDownloads
            }
            _ => EpisodeRowAction::Download,
        };
    }
    if response.clicked() {
        EpisodeRowAction::Select
    } else {
        EpisodeRowAction::None
    }
}

#[allow(clippy::too_many_arguments)]
fn stream_source_row(
    ui: &mut egui::Ui,
    src: &StreamSource,
    idx: usize,
    width: f32,
    accent: Color32,
    elevated_bg: Color32,
    lang: &str,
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
        lerp_color(elevated_bg, Palette::ELEVATED_HOVER, hover_e),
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

    if src.is_http_cdn {
        x += paint_badge(
            painter,
            Pos2::new(x, badge_y),
            crate::i18n::tr(lang, "stream.cdn_badge"),
            Color32::from_rgb(110, 231, 183),
            Color32::from_rgba_unmultiplied(16, 185, 129, 36),
            None,
        ) + 8.0;
    }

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

    let (meta, meta_color) = if src.is_http_cdn {
        let provider = src
            .http_backend_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(&src.provider);
        let text = match src
            .size_label
            .as_deref()
            .filter(|s| !s.trim().is_empty() && *s != "-")
        {
            Some(sz) => format!("{sz}   ·   {provider}"),
            None => provider.to_owned(),
        };
        (text, Color32::from_rgb(110, 231, 183))
    } else {
        let size_text = src.size_label.as_deref().unwrap_or("-");
        (
            format!(
                "{size_text}   ·   {} {}",
                src.seeders,
                crate::i18n::tr(lang, "detail.peers_suffix")
            ),
            Palette::EMERALD,
        )
    };
    let meta_g = painter.layout_no_wrap(meta, font_bold(12.5), meta_color);
    painter.galley(
        Pos2::new(
            draw_rect.right() - meta_g.size().x - 46.0,
            draw_rect.center().y - meta_g.size().y * 0.5,
        ),
        meta_g,
        meta_color,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_selector_glass_redesign_dimensions_and_borderless_cards() {
        // 240x135 (16:9) thumbnail and proportionally larger card height >= 155px
        const {
            assert!(EPISODE_CARD_MIN_HEIGHT >= 155.0);
        }
        assert_eq!(EPISODE_THUMB_WIDTH, 240.0);
        assert_eq!(EPISODE_THUMB_HEIGHT, 135.0);
        assert!((EPISODE_THUMB_WIDTH / EPISODE_THUMB_HEIGHT - 16.0 / 9.0).abs() < 1e-4);
        assert_eq!(EPISODE_CARD_RADIUS, 14);
        assert_eq!(EPISODE_THUMB_RADIUS, 10);

        // Rest card: translucent premultiplied glass fill and Stroke::NONE
        let (rest_fill, rest_stroke) = episode_card_visual_style(false, 0.0);
        assert_eq!(rest_fill, EPISODE_CARD_GLASS_REST);
        assert_eq!(rest_stroke, Stroke::NONE);

        // Active & hovered cards: brighter glass fill and neutral specular hairline only (never accent)
        let accent_red = Color32::from_rgb(229, 9, 20);
        let (active_fill, active_stroke) = episode_card_visual_style(true, 0.0);
        assert_eq!(active_fill, EPISODE_CARD_GLASS_ACTIVE);
        assert_ne!(active_stroke.color, accent_red);
        assert_eq!(active_stroke.color, EPISODE_CARD_SPECULAR_ACTIVE);

        let (hover_fill, hover_stroke) = episode_card_visual_style(false, 1.0);
        assert_eq!(hover_fill, EPISODE_CARD_GLASS_HOVER);
        assert_ne!(hover_stroke.color, accent_red);
        assert_eq!(hover_stroke.color, EPISODE_CARD_SPECULAR_HOVER);

        // Smoke-render the circular 36x36 glass back button in a headless egui frame
        let ctx = egui::Context::default();
        let mut back_rect = Rect::NOTHING;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                back_rect = detail_glass_back_button(ui, "test_detail_back", 0.016).rect;
            });
        });
        assert!((back_rect.width() - 36.0).abs() < 0.5);
        assert!((back_rect.height() - 36.0).abs() < 0.5);
    }

    #[test]
    fn stream_source_row_renders_cdn_badge_and_hides_peer_count() {
        let cdn_src = StreamSource {
            id: "cdn_1".to_owned(),
            title: "Inception 1080p".to_owned(),
            provider: "Nuvio".to_owned(),
            quality: "1080p".to_owned(),
            hdr: Some("HDR".to_owned()),
            seeders: 0,
            is_http_cdn: true,
            http_backend_name: Some("Nuvio Cloud".to_owned()),
            ..StreamSource::default()
        };
        let p2p_src = StreamSource {
            id: "p2p_1".to_owned(),
            title: "Inception 4K".to_owned(),
            provider: "Torrentio".to_owned(),
            quality: "4K".to_owned(),
            seeders: 142,
            size_label: Some("18.4 GB".to_owned()),
            ..StreamSource::default()
        };

        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let collect = |shapes: &[egui::epaint::ClippedShape]| -> Vec<String> {
            let mut out = Vec::new();
            for s in shapes {
                if let egui::Shape::Text(t) = &s.shape {
                    out.push(t.galley.text().to_owned());
                }
            }
            out
        };

        let cdn_out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = stream_source_row(
                    ui,
                    &cdn_src,
                    0,
                    720.0,
                    Palette::ACCENT,
                    Palette::SURFACE,
                    "en",
                    0.016,
                );
            });
        });
        let cdn_texts = collect(&cdn_out.shapes);
        assert!(cdn_texts.iter().any(|t| t == "CDN"));
        assert!(cdn_texts.iter().any(|t| t == "Nuvio Cloud"));
        assert!(!cdn_texts.iter().any(|t| t.contains("peers")));

        let p2p_out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = stream_source_row(
                    ui,
                    &p2p_src,
                    1,
                    720.0,
                    Palette::ACCENT,
                    Palette::SURFACE,
                    "en",
                    0.016,
                );
            });
        });
        let p2p_texts = collect(&p2p_out.shapes);
        assert!(!p2p_texts.iter().any(|t| t == "CDN"));
        assert!(p2p_texts.iter().any(|t| t.contains("142 peers")));
    }
}