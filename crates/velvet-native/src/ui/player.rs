use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use tracing::{info, warn};
use velvet_core::intro::{MediaSegment, SegmentKind};
use velvet_core::models::{
    ActiveStreamInfo, EpisodeItem, ExternalSubtitle, StreamSource, UserRating,
};

enum SubAction {
    Off,
    External(ExternalSubtitle),
    Embedded(i64, String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NextEpCardAction {
    PlayNow,
    Cancel,
    SetRating(Option<UserRating>),
    DismissRating,
}

struct MergedSubOption {
    code: String,
    display_name: String,
    ext: Option<ExternalSubtitle>,
    embedded_id: Option<i64>,
    embedded_clean: bool,
}

use crate::app::{
    EngineEvent, PlayerDrawer, VelvetApp, available_quality_tiers, best_source_for_quality,
};
use crate::icons::{Icon, draw_seek_icon, paint_icon, paint_spinner};
use crate::images::cover_uv;
use crate::ladder::{QualityLadderState, QualityTier};
use crate::motion::{
    DurationToken, EASE_OUT, Tween, animate_exp_bool, ease_out_quint, exp_decay,
    is_reduced_motion, progress,
};
use crate::mpv_gl::{PlaybackSnapshot, dedup_sub_tracks};
use crate::storage::PreferredQuality;
use crate::theme::{
    Palette, Radius, font_bold, font_regular, format_time, lerp_color, paint_elevation_shadow,
    paint_vertical_gradient, with_alpha,
};

const OSD_MARGIN: f32 = 36.0;

fn audio_lang_aliases(target: &str) -> &'static [&'static str] {
    match target.trim().to_ascii_lowercase().as_str() {
        "english" | "en" | "eng" => &["english", "en", "eng"],
        "japanese" | "ja" | "jpn" | "jp" => &["japanese", "ja", "jpn", "jp"],
        "korean" | "ko" | "kor" => &["korean", "ko", "kor"],
        "spanish" | "es" | "spa" => &["spanish", "es", "spa"],
        "indonesian" | "id" | "ind" | "in" => &["indonesian", "id", "ind", "in"],
        "french" | "fr" | "fre" | "fra" => &["french", "fr", "fre", "fra"],
        _ => &[],
    }
}

fn audio_track_matches_pref(track: &crate::mpv_gl::MediaTrack, target: &str) -> bool {
    let want = target.trim().to_ascii_lowercase();
    if want.is_empty() {
        return false;
    }
    let aliases = audio_lang_aliases(&want);
    let check_field = |field: &str| {
        let lower = field.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return false;
        }
        if lower == want || lower.starts_with(&want) || lower.contains(&want) {
            return true;
        }
        let base = lower
            .split(|c: char| c == '-' || c == '_' || c.is_whitespace())
            .next()
            .unwrap_or("");
        aliases.iter().any(|&a| {
            base == a || lower == a || (a.len() >= 3 && lower.contains(a))
        })
    };
    track.lang.as_deref().is_some_and(check_field)
        || track.title.as_deref().is_some_and(check_field)
}

pub fn render_player(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(&ctx);
    let mut act_swap_preloaded: Option<(StreamSource, ActiveStreamInfo)> = None;
    let mut act_fallback_ladder: Option<f64> = None;
    let mut act_start_upgrade: Option<crate::ladder::QualityTier> = None;
    let mut act_auto_ext_sub: Option<ExternalSubtitle> = None;

    if let Some(p) = app.player.as_mut() {
        if p.last_poll.elapsed() >= Duration::from_millis(100) {
            p.last_poll = Instant::now();
            let include_tracks = p.drawer == PlayerDrawer::Tracks
                || p.snapshot.audio_tracks.is_empty()
                || p.needs_sub_apply
                || p.needs_audio_apply;
            if let Some(mpv) = &app.mpv {
                let mut snap = mpv.snapshot(include_tracks);
                if !include_tracks {
                    snap.audio_tracks = p.snapshot.audio_tracks.clone();
                    snap.sub_tracks = p.snapshot.sub_tracks.clone();
                }

                // Track last valid playback timestamp for stall fallback & freeze detection
                if !snap.idle && snap.time_pos > 0.5 {
                    p.last_valid_time_pos = snap.time_pos;
                }
                if (snap.time_pos - p.last_observed_time_pos).abs() >= 0.05 && !snap.idle {
                    p.last_observed_time_pos = snap.time_pos;
                    p.last_time_progress_at = Instant::now();
                }

                let no_progress_secs = p.last_time_progress_at.elapsed().as_secs_f64();
                let is_frozen = !snap.paused
                    && (snap.buffering
                        || snap.idle
                        || snap.core_idle
                        || snap.seeking
                        || no_progress_secs >= 1.2);
                if is_frozen != p.was_frozen {
                    p.was_frozen = is_frozen;
                    if p.first_frame_at.is_some() {
                        if is_frozen {
                            p.rebuffer_started_at = Some(Instant::now());
                        } else if let Some(started) = p.rebuffer_started_at.take() {
                            let dur_ms = started.elapsed().as_millis() as u64;
                            if dur_ms >= 50 {
                                crate::telemetry::record_metric(
                                    &crate::telemetry::MetricEvent::Rebuffer {
                                        ts_ms: crate::telemetry::now_unix_ms(),
                                        title: p.item.title.clone(),
                                        quality: p.active_source.quality.clone(),
                                        duration_ms: dur_ms,
                                    },
                                );
                            }
                        }
                    }
                    info!(
                        frozen = is_frozen,
                        buffering = snap.buffering,
                        idle = snap.idle,
                        core_idle = snap.core_idle,
                        seeking = snap.seeking,
                        no_progress_secs = format_args!("{:.2}", no_progress_secs),
                        time_pos = format_args!("{:.2}", snap.time_pos),
                        quality = %p.active_source.quality,
                        "Player freeze/buffering transition"
                    );
                }

                // Enforce per-title remembered audio track, falling back to active profile preference
                if p.needs_audio_apply && !snap.idle && !snap.audio_tracks.is_empty() {
                    let desired_audio = app
                        .store
                        .remembered_audio_lang(&p.item.media_type, p.item.id)
                        .or_else(|| {
                            app.store
                                .active_profile()
                                .map(|prof| prof.preferred_audio_lang.clone())
                                .filter(|lang| {
                                    let t = lang.trim();
                                    !t.is_empty() && !t.eq_ignore_ascii_case("Original")
                                })
                        });
                    if let Some(target_lang) = desired_audio
                        && let Some(matched) = snap
                            .audio_tracks
                            .iter()
                            .find(|t| audio_track_matches_pref(t, &target_lang))
                        && !matched.selected
                    {
                        mpv.set_audio_track(matched.id);
                    }
                    p.needs_audio_apply = false;
                }

                // Enforce subtitle preference (Off by default, or carried language across quality swap)
                if p.needs_sub_apply && !snap.idle && snap.duration > 1.0 {
                    match p.preferred_sub_lang.as_deref() {
                        None => {
                            mpv.set_sub_track(None);
                            p.needs_sub_apply = false;
                        }
                        Some(code) => {
                            // Prefer 100% frame-synced clean embedded track if present; else cached or fetched external .srt
                            let clean_emb = dedup_sub_tracks(&snap.sub_tracks)
                                .into_iter()
                                .find(|o| o.canonical_code == code && o.best_score >= 400);
                            if let Some(emb) = clean_emb {
                                mpv.set_sub_track(Some(emb.best_track_id));
                                mpv.set_sub_delay(0.0);
                                p.sub_delay_secs = 0.0;
                                p.needs_sub_apply = false;
                            } else if let Some((ext_code, ext_path)) = p.active_ext_sub_path.as_ref() {
                                if ext_code == code && ext_path.exists() {
                                    mpv.add_external_sub(&ext_path.to_string_lossy());
                                    mpv.set_sub_delay(p.sub_delay_secs);
                                    p.needs_sub_apply = false;
                                }
                            } else if p.downloading_sub_lang.is_none()
                                && let Some(ext) = p.external_subs.iter().find(|s| s.lang_code == code) {
                                    act_auto_ext_sub = Some(ext.clone());
                                    p.needs_sub_apply = false;
                                }
                        }
                    }
                }

                // Backup seek if mpv started before seeking to exact timestamp
                if let Some(seek_to) = p.pending_seek_secs
                    && snap.duration > 5.0 && !snap.idle {
                        if (snap.time_pos - seek_to).abs() > 3.0 {
                            mpv.seek_absolute(seek_to);
                        }
                        p.pending_seek_secs = None;
                    }

                // Mark the moment actual playback begins so 1080p gets 100% exclusive bandwidth first.
                if p.first_frame_at.is_none()
                    && !snap.idle
                    && !snap.buffering
                    && !snap.paused
                    && snap.duration > 2.0
                    && snap.time_pos > 0.2
                {
                    let now = Instant::now();
                    p.first_frame_at = Some(now);
                    p.ladder.on_first_frame(now);
                    let ttff_ms = p.opened_at.elapsed().as_millis() as u64;
                    p.ttff_ms = Some(ttff_ms);
                    crate::telemetry::record_metric(&crate::telemetry::MetricEvent::Ttff {
                        ts_ms: crate::telemetry::now_unix_ms(),
                        title: p.item.title.clone(),
                        quality: p.active_source.quality.clone(),
                        duration_ms: ttff_ms,
                    });
                }

                // Stepped Quality Ladder Pre-Loading (75s starter startup -> 60s per intermediate tier):
                let now = Instant::now();
                if p.ladder.is_auto
                    && !p.ladder.manual_override
                    && let Some(target_tier) = p.ladder.next_upgrade_tier()
                    && let Some(target) = p.auto_upgrade_target.clone()
                {
                    let actively_playing = !snap.idle && !snap.buffering && !snap.paused;
                    if !p.preload_started
                        && p.ladder.ready_for_upgrade(now, actively_playing) == Some(target_tier)
                    {
                        act_start_upgrade = Some(target_tier);
                    }

                    if let Some(preload) = p.preload_info.as_ref() {
                        // Buffer deeply (>=15s warm & 24-48MB cached) before cutting over
                        // so upgraded playback starts smoothly without hitting a re-buffer.
                        let warmed = p
                            .preload_ready_at
                            .map(|t| t.elapsed() >= Duration::from_secs(15))
                            .unwrap_or(false);
                        let is_hot = warmed
                            && ((preload.downloaded_bytes >= 32 * 1024 * 1024
                                && preload.download_speed_mbps >= 4.0
                                && preload.peers_live >= 3)
                                || (preload.downloaded_bytes >= 24 * 1024 * 1024
                                    && preload.peers_live >= 2
                                    && preload.download_speed_mbps >= 8.0)
                                || (preload.downloaded_bytes >= 48 * 1024 * 1024
                                    && preload.download_speed_mbps >= 2.5));
                        let actively_watching = !snap.paused
                            && !snap.buffering
                            && !snap.idle
                            && snap.duration > 10.0;
                        if is_hot && actively_watching {
                            act_swap_preloaded = Some((target, preload.clone()));
                        }
                    }
                }

                // Per-tier Stall Watchdog -> stepped lower-tier fallback (4K -> 2K -> 1080p -> 720p)
                if p.ladder.watchdog_armed(now) {
                    let is_stalled = !snap.paused
                        && (snap.buffering
                            || snap.idle
                            || snap.core_idle
                            || snap.seeking
                            || no_progress_secs >= 1.5);
                    if is_stalled {
                        let started = *p.stall_started_at.get_or_insert_with(Instant::now);
                        let stall_elapsed = started.elapsed().as_secs_f64();
                        if stall_elapsed >= crate::ladder::STALL_TRIGGER_SECS {
                            let resume_at = p.last_valid_time_pos.max(snap.time_pos);
                            warn!(
                                tier = %p.active_source.quality,
                                buffering = snap.buffering,
                                idle = snap.idle,
                                core_idle = snap.core_idle,
                                seeking = snap.seeking,
                                no_progress_secs = format_args!("{:.2}", no_progress_secs),
                                stall_elapsed_secs = format_args!("{:.2}", stall_elapsed),
                                resume_at = format_args!("{:.2}", resume_at),
                                "Ladder stall watchdog triggered -> stepped tier fallback"
                            );
                            act_fallback_ladder = Some(resume_at);
                        }
                    } else {
                        p.stall_started_at = None;
                    }
                } else {
                    p.stall_started_at = None;
                }

                p.snapshot = snap;
            }
        }

        // Poll active stream + background preload torrent stats every 1s
        if p.last_stats_poll.elapsed() >= Duration::from_secs(1) {
            p.last_stats_poll = Instant::now();
            if let Some(engine) = app.engine.clone() {
                if let Some(info) = p.stream_info.as_ref() {
                    let hash = info.info_hash.clone();
                    let tx = app.tx.clone();
                    let eng = engine.clone();
                    app.runtime.spawn(async move {
                        if let Some(stats) = eng.get_stream_stats(&hash).await {
                            let _ = tx.send(EngineEvent::StreamStats(stats));
                        }
                    });
                }
                if p.preload_started && p.ladder.is_auto && !p.ladder.manual_override
                    && let Some(target) = p.auto_upgrade_target.as_ref() {
                        let hash = target.info_hash.clone();
                        let tx = app.tx.clone();
                        app.runtime.spawn(async move {
                            if let Some(stats) = engine.get_stream_stats(&hash).await {
                                let _ = tx.send(EngineEvent::PreloadStats(stats));
                            }
                        });
                    }
            }
        }

        if p.last_history_save.elapsed() >= Duration::from_secs(5)
            && p.snapshot.time_pos > 1.0
            && p.snapshot.duration > 10.0
        {
            p.last_history_save = Instant::now();
            app.store.record_watch(
                p.item.clone(),
                p.episode.as_ref().map(|e| e.season_number),
                p.episode.as_ref().map(|e| e.episode_number),
                p.snapshot.time_pos,
                p.snapshot.duration,
            );
        }

        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        if pointer_pos != p.last_pointer_pos {
            p.last_pointer_pos = pointer_pos;
            p.last_mouse_move = Instant::now();
        }

        let in_controls_zone = pointer_pos
            .map(|pos| pos.y > full_rect.bottom() - 152.0 || pos.y < full_rect.top() + 92.0)
            .unwrap_or(false);

        let should_show_osd = p.snapshot.paused
            || p.snapshot.buffering
            || p.snapshot.idle
            || p.drawer != PlayerDrawer::None
            || in_controls_zone
            || p.last_mouse_move.elapsed() < Duration::from_millis(2800);

        let target_alpha = if should_show_osd { 1.0 } else { 0.0 };
        let speed = if reduced {
            46.0
        } else if target_alpha > p.osd_alpha {
            10.0
        } else {
            4.8
        };
        p.osd_alpha = exp_decay(p.osd_alpha, target_alpha, speed, dt);
        if (target_alpha - p.osd_alpha).abs() < 0.005 {
            p.osd_alpha = target_alpha;
        } else {
            ctx.request_repaint();
        }

        // Smooth exp_decay buffering overlay alpha
        let no_progress_now = p.last_time_progress_at.elapsed().as_secs_f64();
        let want_buf = p.snapshot.idle
            || (!p.snapshot.paused
                && (p.snapshot.buffering
                    || p.snapshot.core_idle
                    || p.snapshot.seeking
                    || no_progress_now >= 1.2));
        let buf_target = if want_buf { 1.0_f32 } else { 0.0_f32 };
        let buf_speed = if reduced {
            46.0
        } else if want_buf {
            12.0
        } else {
            8.0
        };
        p.buffer_alpha = exp_decay(p.buffer_alpha, buf_target, buf_speed, dt);
        if (buf_target - p.buffer_alpha).abs() < 0.005 {
            p.buffer_alpha = buf_target;
        } else {
            ctx.request_repaint();
        }

        // Critically damped spring popover animation (520/45.6 open, 680/52.2 close)
        if p.drawer != PlayerDrawer::None {
            p.last_drawer = p.drawer;
            p.drawer_spring.stiffness = 520.0;
            p.drawer_spring.damping = 45.6;
            p.drawer_spring.target = 1.0;
        } else {
            p.drawer_spring.stiffness = 680.0;
            p.drawer_spring.damping = 52.2;
            p.drawer_spring.target = 0.0;
        }
        if p.drawer_spring.step_with_motion(dt, reduced) {
            ctx.request_repaint();
        }
    }

    ctx.request_repaint_after(Duration::from_millis(50));

    let seek_step_secs = app.store.seek_step_secs();
    let tiny_storage_mode = app.store.tiny_storage_mode();
    let (item_type_for_rating, item_id_for_rating) = app
        .player
        .as_ref()
        .map(|p| (p.item.media_type.clone(), p.item.id))
        .unwrap_or_default();
    let current_rating = app.get_media_rating(&item_type_for_rating, item_id_for_rating);

    let Some(p_ro) = app.player.as_ref() else {
        return;
    };

    let osd_alpha = p_ro.osd_alpha;
    let buffer_alpha = p_ro.buffer_alpha;
    let snapshot = p_ro.snapshot.clone();
    let active_source = p_ro.active_source.clone();
    let selected_quality = p_ro.selected_quality;
    let available_sources = p_ro.available_sources.clone();
    let stream_info = p_ro.stream_info.clone();
    let preload_info = p_ro.preload_info.clone();
    let preload_started = p_ro.preload_started;
    let stream_error = p_ro.stream_error.clone();
    let auto_upgrade_target = p_ro.auto_upgrade_target.clone();
    let item = p_ro.item.clone();
    let episode = p_ro.episode.clone();
    let drawer = p_ro.drawer;
    let last_drawer = p_ro.last_drawer;
    let drawer_val = p_ro.drawer_spring.value.clamp(0.0, 1.0);
    let center_flash = p_ro.center_flash.clone();
    let notice = p_ro.notice.clone();
    let is_fullscreen = p_ro.is_fullscreen;
    let external_subs = p_ro.external_subs.clone();
    let preferred_sub_lang = p_ro.preferred_sub_lang.clone();
    let sub_delay_secs = p_ro.sub_delay_secs;
    let audio_delay_secs = p_ro.audio_delay_secs;
    let ladder = p_ro.ladder.clone();
    let intro_segments = p_ro.intro_segments.clone();
    let next_episode = p_ro.next_episode.clone();
    let next_ep_countdown = p_ro.next_ep_countdown;
    let next_ep_cancelled = p_ro.next_ep_cancelled;
    let post_credits_rating_shown = p_ro.post_credits_rating_shown;
    let show_shortcuts = p_ro.show_shortcuts;

    // =========================================================================
    // 1. BUILT-IN FULL-WINDOW LIBMPV VIDEO SURFACE (ZERO SEPARATE WINDOW)
    // =========================================================================
    let painter = ui.painter_at(full_rect);
    painter.rect_filled(full_rect, 0.0, Color32::BLACK);

    if let Some(mpv) = &app.mpv {
        if !snapshot.idle && mpv.texture_id != egui::TextureId::User(0) {
            painter.image(
                mpv.texture_id,
                full_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else if let Some(url) = item.backdrop_url.as_deref()
            && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                let uv = cover_uv(size, full_rect.size());
                painter.image(tex, full_rect, uv, with_alpha(Color32::from_gray(82), alpha));
            }
    }

    let center_rect = Rect::from_min_max(
        Pos2::new(full_rect.left(), full_rect.top() + 86.0),
        Pos2::new(full_rect.right(), full_rect.bottom() - 138.0),
    );
    let center_resp = ui.interact(
        center_rect,
        egui::Id::new("player_video_surface"),
        egui::Sense::click(),
    );

    let mut act_back = false;
    let mut act_toggle_pause = false;
    let mut act_seek_rel: Option<f64> = None;
    let mut act_seek_abs: Option<f64> = None;
    let mut act_set_vol: Option<f64> = None;
    let mut act_toggle_mute = false;
    let mut act_toggle_fs = false;
    let mut act_drawer: Option<PlayerDrawer> = None;
    let mut act_audio_track: Option<(i64, String)> = None;
    let mut act_sub_choice: Option<SubAction> = None;
    let mut act_sub_delay: Option<f64> = None;
    let mut act_switch_quality: Option<PreferredQuality> = None;
    let mut act_hot_swap: Option<(StreamSource, f64)> = None;
    let mut act_pick_ext_audio = false;
    let mut act_audio_delay: Option<f64> = None;
    let mut act_skip_intro = false;
    let mut act_next_ep_action: Option<NextEpCardAction> = None;
    let mut act_toggle_mini_player = false;
    let mut act_toggle_shortcuts = false;
    let mut act_reset_speed = false;
    let mut quality_btn_rect: Option<Rect> = None;
    let mut tracks_btn_rect: Option<Rect> = None;
    let mut stats_btn_rect: Option<Rect> = None;

    if center_resp.double_clicked() {
        act_toggle_fs = true;
    } else if center_resp.clicked() {
        if drawer != PlayerDrawer::None {
            act_drawer = Some(PlayerDrawer::None);
        } else {
            act_toggle_pause = true;
        }
    }

    // =========================================================================
    // 2. BUFFERING / ERROR / CENTER FLASH INDICATOR
    // =========================================================================
    if let Some(err) = stream_error.as_deref().or(app.mpv_error.as_deref()) {
        let box_rect = Rect::from_center_size(full_rect.center(), Vec2::new(460.0, 128.0));
        paint_elevation_shadow(&painter, box_rect, Radius::MODAL, 1.0);
        painter.rect_filled(
            box_rect,
            CornerRadius::same(Radius::MODAL),
            Color32::from_rgba_unmultiplied(18, 18, 22, 232),
        );
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(Radius::MODAL),
            Stroke::new(1.0_f32, Palette::BORDER_HOVER),
            egui::StrokeKind::Inside,
        );
        let sp = Radius::MODAL as f32;
        painter.line_segment(
            [
                Pos2::new(box_rect.left() + sp, box_rect.top() + 0.5),
                Pos2::new(box_rect.right() - sp, box_rect.top() + 0.5),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 30)),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(box_rect.shrink(20.0)), |ui| {
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("Playback Unavailable")
                        .font(font_bold(17.0))
                        .color(Palette::INK),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(err)
                        .font(font_regular(12.5))
                        .color(Palette::INK_SECONDARY),
                );
            });
        });
    } else if buffer_alpha > 0.01 {
        // YouTube-style transparent centered buffering ring (zero opaque box, zero text clutter)
        let center = full_rect.center();
        let radius = 24.0_f32;
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                5.5_f32,
                Color32::from_rgba_unmultiplied(0, 0, 0, (64.0 * buffer_alpha) as u8),
            ),
        );
        painter.circle_stroke(
            center,
            radius,
            Stroke::new(
                3.4_f32,
                Color32::from_rgba_unmultiplied(255, 255, 255, (42.0 * buffer_alpha) as u8),
            ),
        );
        paint_spinner(
            &painter,
            center,
            radius,
            3.4_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (238.0 * buffer_alpha) as u8),
            ctx.input(|i| i.time),
        );
        ctx.request_repaint();
    } else if let Some((icon, sub_label, flashed_at)) = center_flash.as_ref() {
        // Snappy 280ms vector icon center flash (150ms opacity-only under reduced motion)
        let flash_dur = if reduced { DurationToken::REDUCED_MAX_FADE } else { 0.28 };
        let fp = progress(flashed_at.elapsed().as_secs_f32(), flash_dur);
        if fp < 1.0 {
            ctx.request_repaint();
            let fe = ease_out_quint(fp);
            let alpha = 1.0 - fe;
            let r = if reduced { 34.0 } else { 34.0 + 8.0 * fe };
            painter.circle_filled(
                full_rect.center(),
                r,
                Color32::from_rgba_unmultiplied(12, 12, 16, (198.0 * alpha) as u8),
            );
            painter.circle_stroke(
                full_rect.center(),
                r,
                Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, alpha)),
            );
            let ic_center = if sub_label.is_some() {
                full_rect.center() + Vec2::new(0.0, -5.0)
            } else {
                full_rect.center()
            };
            if matches!(icon, Icon::SeekBack | Icon::SeekForward) {
                draw_seek_icon(
                    &painter,
                    ic_center,
                    26.0,
                    *icon == Icon::SeekForward,
                    seek_step_secs,
                    with_alpha(Palette::INK, alpha),
                );
            } else {
                paint_icon(
                    &painter,
                    Rect::from_center_size(ic_center, Vec2::splat(26.0)),
                    *icon,
                    with_alpha(Palette::INK, alpha),
                );
            }
            if let Some(txt) = sub_label.as_deref() {
                let g = painter.layout_no_wrap(
                    txt.to_owned(),
                    font_bold(11.0),
                    with_alpha(Palette::INK_SECONDARY, alpha),
                );
                painter.galley(
                    Pos2::new(full_rect.center().x - g.size().x * 0.5, full_rect.center().y + 12.0),
                    g,
                    with_alpha(Palette::INK_SECONDARY, alpha),
                );
            }
        }
    }

    // Subtle top-center notice pill (e.g. "Switched to 1080p")
    if let Some((msg, shown_at)) = notice.as_ref() {
        let elapsed = shown_at.elapsed().as_secs_f32();
        if elapsed < 3.2 {
            ctx.request_repaint();
            let fade_in = ease_out_quint((elapsed / if reduced { 0.15 } else { 0.22 }).clamp(0.0, 1.0));
            let fade_out = 1.0 - ((elapsed - 2.6) / if reduced { 0.15 } else { 0.6 }).clamp(0.0, 1.0);
            let n_alpha = (fade_in * fade_out).clamp(0.0, 1.0);
            let g = painter.layout_no_wrap(
                msg.clone(),
                font_bold(12.5),
                with_alpha(Palette::INK, n_alpha),
            );
            let pill_sz = g.size() + Vec2::new(28.0, 14.0);
            let slide = if reduced { 0.0 } else { (1.0 - fade_in) * -6.0 };
            let pill_y = full_rect.top() + OSD_MARGIN + slide;
            let pill_rect = Rect::from_center_size(
                Pos2::new(full_rect.center().x, pill_y + pill_sz.y * 0.5),
                pill_sz,
            );
            paint_elevation_shadow(&painter, pill_rect, Radius::PILL, n_alpha * 0.8);
            painter.rect_filled(
                pill_rect,
                CornerRadius::same(Radius::PILL),
                Color32::from_rgba_unmultiplied(18, 18, 22, (232.0 * n_alpha) as u8),
            );
            painter.rect_stroke(
                pill_rect,
                CornerRadius::same(Radius::PILL),
                Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, n_alpha)),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                pill_rect.center() - g.size() * 0.5,
                g,
                with_alpha(Palette::INK, n_alpha),
            );
        }
    }

    // =========================================================================
    // 3. 1:1 NETFLIX AUTO-HIDING OSD (TOP BAR + BOTTOM DOCK, 6px SLIDE)
    // =========================================================================
    if osd_alpha > 0.01 {
        let top_slide = if reduced { 0.0 } else { -6.0 * (1.0 - osd_alpha) };
        let bot_slide = if reduced { 0.0 } else { 6.0 * (1.0 - osd_alpha) };

        let top_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 104.0));
        paint_vertical_gradient(
            &painter,
            top_rect,
            Color32::from_rgba_unmultiplied(8, 8, 10, (225.0 * osd_alpha) as u8),
            Color32::from_rgba_unmultiplied(8, 8, 10, 0),
            16,
        );

        let top_content_rect = top_rect
            .shrink2(Vec2::new(OSD_MARGIN, 20.0))
            .translate(Vec2::new(0.0, top_slide));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(top_content_rect), |ui| {
            ui.horizontal_centered(|ui| {
                if osd_icon_btn(ui, "osd_back", Icon::ArrowLeft, 42.0, osd_alpha, dt).clicked() {
                    act_back = true;
                }
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(&item.title)
                            .font(font_bold(19.0))
                            .color(with_alpha(Palette::INK, osd_alpha)),
                    );
                    if let Some(ep) = episode.as_ref() {
                        ui.label(
                            egui::RichText::new(format!(
                                "S{}:E{}  {}",
                                ep.season_number, ep.episode_number, ep.name
                            ))
                            .font(font_regular(13.0))
                            .color(with_alpha(Palette::INK_SECONDARY, osd_alpha)),
                        );
                    }
                });
            });
        });

        let bot_h = 138.0;
        let bot_rect = Rect::from_min_max(
            Pos2::new(full_rect.left(), full_rect.bottom() - bot_h),
            full_rect.max,
        );
        paint_vertical_gradient(
            &painter,
            bot_rect,
            Color32::from_rgba_unmultiplied(8, 8, 10, 0),
            Color32::from_rgba_unmultiplied(8, 8, 10, (245.0 * osd_alpha) as u8),
            20,
        );

        // Netflix Scrub Row: Red Bar + Remaining Time on the Right
        let dur = snapshot.duration.max(1.0);
        let remaining = (snapshot.duration - snapshot.time_pos).max(0.0);
        let rem_text = format!("-{}", format_time(remaining));
        let rem_g = painter.layout_no_wrap(
            rem_text,
            font_regular(13.0),
            with_alpha(Palette::INK_SECONDARY, osd_alpha),
        );
        let rem_w = rem_g.size().x + 16.0;

        let scrub_outer = Rect::from_min_max(
            Pos2::new(full_rect.left() + OSD_MARGIN, bot_rect.top() + 26.0 + bot_slide),
            Pos2::new(full_rect.right() - OSD_MARGIN - rem_w, bot_rect.top() + 56.0 + bot_slide),
        );
        painter.galley(
            Pos2::new(scrub_outer.right() + 14.0, scrub_outer.center().y - rem_g.size().y * 0.5),
            rem_g,
            Palette::INK_SECONDARY,
        );

        let scrub_resp = ui.interact(
            scrub_outer,
            egui::Id::new("netflix_scrub_bar"),
            egui::Sense::click_and_drag(),
        );
        let scrub_hot = scrub_resp.hovered() || scrub_resp.dragged();

        let scrub_expand = if let Some(p) = app.player.as_mut() {
            p.scrub_spring.target = if scrub_hot { 1.0 } else { 0.0 };
            if p.scrub_spring.step(dt) {
                ctx.request_repaint();
            }
            p.scrub_spring.value
        } else {
            0.0
        };

        let bar_h = 4.0 + 4.0 * scrub_expand;
        let bar_rect = Rect::from_center_size(
            scrub_outer.center(),
            Vec2::new(scrub_outer.width(), bar_h),
        );
        let play_frac = (snapshot.time_pos / dur).clamp(0.0, 1.0) as f32;
        let cache_frac = (snapshot.cache_end / dur).clamp(play_frac as f64, 1.0) as f32;

        painter.rect_filled(
            bar_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(255, 255, 255, (54.0 * osd_alpha) as u8),
        );
        let cache_rect = Rect::from_min_max(
            bar_rect.min,
            Pos2::new(bar_rect.left() + bar_rect.width() * cache_frac, bar_rect.bottom()),
        );
        painter.rect_filled(
            cache_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(255, 255, 255, (96.0 * osd_alpha) as u8),
        );
        let played_x = bar_rect.left() + bar_rect.width() * play_frac;
        let played_rect = Rect::from_min_max(bar_rect.min, Pos2::new(played_x, bar_rect.bottom()));
        painter.rect_filled(
            played_rect,
            CornerRadius::same(4),
            with_alpha(Palette::ACCENT, osd_alpha),
        );

        if scrub_expand > 0.05 {
            painter.circle_filled(
                Pos2::new(played_x, bar_rect.center().y),
                6.5 * scrub_expand + 2.0,
                with_alpha(Palette::ACCENT, osd_alpha),
            );
        }

        if let Some(pos) = scrub_resp.hover_pos().or_else(|| {
            if scrub_resp.dragged() {
                ctx.input(|i| i.pointer.interact_pos())
            } else {
                None
            }
        }) {
            let hover_frac = ((pos.x - bar_rect.left()) / bar_rect.width()).clamp(0.0, 1.0);
            let hover_secs = hover_frac as f64 * dur;
            if scrub_hot {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let tip_a = (scrub_expand * osd_alpha).clamp(0.0, 1.0);
            if tip_a > 0.02 {
                let tip_scale = if reduced {
                    1.0
                } else {
                    0.95 + 0.05 * scrub_expand.clamp(0.0, 1.0)
                };
                let tip_text = format_time(hover_secs);
                let tip_g = painter.layout_no_wrap(
                    tip_text,
                    font_bold(12.5),
                    with_alpha(Palette::INK, tip_a),
                );
                let tip_size = (tip_g.size() + Vec2::new(16.0, 8.0)) * tip_scale;
                let tip_x = pos.x.clamp(
                    bar_rect.left() + tip_size.x * 0.5,
                    bar_rect.right() - tip_size.x * 0.5,
                );
                let tip_rect = Rect::from_center_size(
                    Pos2::new(tip_x, bar_rect.top() - 22.0 + (1.0 - tip_scale) * 8.0),
                    tip_size,
                );
                paint_elevation_shadow(&painter, tip_rect, Radius::CONTROL, tip_a * 0.7);
                painter.rect_filled(
                    tip_rect,
                    CornerRadius::same(Radius::CONTROL),
                    Color32::from_rgba_unmultiplied(18, 18, 22, (232.0 * tip_a) as u8),
                );
                painter.rect_stroke(
                    tip_rect,
                    CornerRadius::same(Radius::CONTROL),
                    Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, tip_a)),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    tip_rect.center() - tip_g.size() * 0.5,
                    tip_g,
                    with_alpha(Palette::INK, tip_a),
                );
            }
            if scrub_resp.clicked() || scrub_resp.dragged() {
                act_seek_abs = Some(hover_secs);
            }
        }

        // Bottom Transport Controls Row
        let ctrl_rect = Rect::from_min_max(
            Pos2::new(full_rect.left() + OSD_MARGIN, bot_rect.top() + 64.0 + bot_slide),
            Pos2::new(full_rect.right() - OSD_MARGIN, bot_rect.bottom() - 20.0 + bot_slide),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ctrl_rect), |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let pp_icon = if snapshot.paused { Icon::Play } else { Icon::Pause };
                if osd_icon_btn(ui, "osd_pp", pp_icon, 44.0, osd_alpha, dt).clicked() {
                    act_toggle_pause = true;
                }
                if let Some(delta) = render_osd_seek_buttons(ui, seek_step_secs, osd_alpha, dt) {
                    act_seek_rel = Some(delta);
                }
                ui.add_space(8.0);
                let vol_icon = if snapshot.muted || snapshot.volume < 1.0 {
                    Icon::VolumeMute
                } else {
                    Icon::VolumeHigh
                };
                if osd_icon_btn(ui, "osd_mute", vol_icon, 40.0, osd_alpha, dt).clicked() {
                    act_toggle_mute = true;
                }

                // Custom Netflix-style 0-200% volume slider (100% unity mark at center)
                let cur_vol = if snapshot.muted { 0.0 } else { snapshot.volume as f32 };
                if let Some(new_vol) = netflix_volume_slider(ui, cur_vol, osd_alpha, dt) {
                    act_set_vol = Some(new_vol as f64);
                }
                ui.add_space(4.0);
                let vol_color = if cur_vol > 100.5 {
                    Palette::ACCENT
                } else {
                    Palette::INK_SECONDARY
                };
                ui.label(
                    egui::RichText::new(format!("{:.0}%", cur_vol))
                        .font(font_regular(12.0))
                        .color(with_alpha(vol_color, osd_alpha)),
                );

                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(format_time(snapshot.time_pos))
                        .font(font_regular(13.0))
                        .color(with_alpha(Palette::INK_SECONDARY, osd_alpha)),
                );
                if let Some(speed_lbl) = format_speed_badge(snapshot.speed) {
                    ui.add_space(6.0);
                    if osd_speed_badge(ui, &speed_lbl, osd_alpha, dt).clicked() {
                        act_reset_speed = true;
                    }
                }

                // Right side: Fullscreen, Mini-Player, Quality, Audio & Subtitles, Stats, Shortcuts
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let fs_icon = if is_fullscreen { Icon::Minimize } else { Icon::Maximize };
                    if osd_icon_btn(ui, "osd_fs", fs_icon, 42.0, osd_alpha, dt).clicked() {
                        act_toggle_fs = true;
                    }
                    ui.add_space(4.0);
                    if osd_icon_btn(ui, "osd_mini_player", Icon::MiniPlayer, 40.0, osd_alpha, dt)
                        .clicked()
                    {
                        act_toggle_mini_player = true;
                    }
                    ui.add_space(8.0);

                    let q_label = if selected_quality == PreferredQuality::Auto {
                        if let Some(up) = auto_upgrade_target.as_ref().filter(|_| preload_started) {
                            format!("Auto ({} · Buffering {})", active_source.quality, up.quality)
                        } else {
                            format!("Auto ({})", active_source.quality)
                        }
                    } else {
                        active_source.quality.clone()
                    };
                    let q_resp = osd_pill_btn(
                        ui,
                        "osd_quality",
                        Some(Icon::Sliders),
                        &q_label,
                        drawer == PlayerDrawer::Quality,
                        osd_alpha,
                        dt,
                    );
                    quality_btn_rect = Some(q_resp.rect);
                    if q_resp.clicked() {
                        act_drawer = Some(if drawer == PlayerDrawer::Quality {
                            PlayerDrawer::None
                        } else {
                            PlayerDrawer::Quality
                        });
                    }

                    ui.add_space(8.0);
                    let t_resp = osd_pill_btn(
                        ui,
                        "osd_tracks",
                        Some(Icon::Captions),
                        "Audio & Subtitles",
                        drawer == PlayerDrawer::Tracks,
                        osd_alpha,
                        dt,
                    );
                    tracks_btn_rect = Some(t_resp.rect);
                    if t_resp.clicked() {
                        act_drawer = Some(if drawer == PlayerDrawer::Tracks {
                            PlayerDrawer::None
                        } else {
                            PlayerDrawer::Tracks
                        });
                    }

                    ui.add_space(8.0);
                    let st_resp = osd_toggle_icon_btn(
                        ui,
                        "osd_stats",
                        Icon::Info,
                        drawer == PlayerDrawer::Stats,
                        osd_alpha,
                        dt,
                    );
                    stats_btn_rect = Some(st_resp.rect);
                    if st_resp.clicked() {
                        act_drawer = Some(if drawer == PlayerDrawer::Stats {
                            PlayerDrawer::None
                        } else {
                            PlayerDrawer::Stats
                        });
                    }

                    ui.add_space(6.0);
                    if osd_toggle_icon_btn(
                        ui,
                        "osd_shortcuts",
                        Icon::Shortcuts,
                        show_shortcuts,
                        osd_alpha,
                        dt,
                    )
                    .clicked()
                    {
                        act_toggle_shortcuts = true;
                    }
                });
            });
        });
    }

    if let Some(p) = app.player.as_mut() {
        if quality_btn_rect.is_some() {
            p.quality_btn_rect = quality_btn_rect;
        }
        if tracks_btn_rect.is_some() {
            p.tracks_btn_rect = tracks_btn_rect;
        }
        if stats_btn_rect.is_some() {
            p.stats_btn_rect = stats_btn_rect;
        }
    }

    // =========================================================================
    // 4. ORIGIN-AWARE FLOATING NETFLIX POPOVERS (QUALITY / TRACKS / STATS)
    // =========================================================================
    let active_pop = if drawer != PlayerDrawer::None {
        drawer
    } else {
        last_drawer
    };
    if drawer_val > 0.005 && active_pop != PlayerDrawer::None {
        let de = drawer_val;
        let (base_w, base_h) = match active_pop {
            PlayerDrawer::Tracks => (560.0_f32, 412.0_f32),
            PlayerDrawer::Stats => (388.0_f32, 356.0_f32),
            PlayerDrawer::Quality | PlayerDrawer::None => (300.0_f32, 296.0_f32),
        };
        let pop_w = base_w.min((full_rect.width() - 2.0 * OSD_MARGIN).max(260.0));
        let pop_h = base_h.min((full_rect.height() - 2.0 * OSD_MARGIN).max(220.0));

        let trigger_rect = app.player.as_ref().and_then(|p| match active_pop {
            PlayerDrawer::Quality => p.quality_btn_rect,
            PlayerDrawer::Tracks => p.tracks_btn_rect,
            PlayerDrawer::Stats => p.stats_btn_rect,
            PlayerDrawer::None => None,
        });

        let anchor_right = trigger_rect
            .map(|r| r.right())
            .unwrap_or(full_rect.right() - OSD_MARGIN);
        let anchor_bottom = trigger_rect
            .map(|r| r.top() - 12.0)
            .unwrap_or(full_rect.bottom() - 96.0);

        let pop_x = (anchor_right - pop_w)
            .clamp(full_rect.left() + OSD_MARGIN, full_rect.right() - pop_w - OSD_MARGIN);
        let y_shift = if reduced { 0.0 } else { (1.0 - de) * 8.0 };
        let pop_y = (anchor_bottom - pop_h + y_shift)
            .clamp(full_rect.top() + OSD_MARGIN, full_rect.bottom() - pop_h - OSD_MARGIN);
        let pop_rect = Rect::from_min_size(Pos2::new(pop_x, pop_y), Vec2::new(pop_w, pop_h));

        // Origin-aware visual shell scale (0.95 -> 1.0 from bottom-right anchor; 1.0 under reduced motion)
        let scale = if reduced { 1.0 } else { 0.95 + 0.05 * de };
        let scaled_w = pop_w * scale;
        let scaled_h = pop_h * scale;
        let visual_rect = Rect::from_min_size(
            Pos2::new(pop_rect.right() - scaled_w, pop_rect.bottom() - scaled_h),
            Vec2::new(scaled_w, scaled_h),
        );

        egui::Area::new(egui::Id::new("player_drawer_popover"))
            .fixed_pos(pop_rect.min)
            .order(egui::Order::Foreground)
            .show(&ctx, |ui| {
                let p_paint = ui.painter();
                paint_elevation_shadow(p_paint, visual_rect, Radius::POPOVER, de);
                p_paint.rect_filled(
                    visual_rect,
                    CornerRadius::same(Radius::POPOVER),
                    Color32::from_rgba_unmultiplied(18, 18, 22, (232.0 * de) as u8),
                );
                p_paint.rect_stroke(
                    visual_rect,
                    CornerRadius::same(Radius::POPOVER),
                    Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, de)),
                    egui::StrokeKind::Inside,
                );
                let sp = Radius::POPOVER as f32;
                p_paint.line_segment(
                    [
                        Pos2::new(visual_rect.left() + sp, visual_rect.top() + 0.5),
                        Pos2::new(visual_rect.right() - sp, visual_rect.top() + 0.5),
                    ],
                    Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(255, 255, 255, (30.0 * de) as u8),
                    ),
                );

                let inner_rect = pop_rect.shrink(18.0);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                    ui.set_opacity(de);
                    ui.set_min_size(inner_rect.size());
                    ui.set_max_size(inner_rect.size());

                    match active_pop {
                        PlayerDrawer::Quality => {
                            ui.label(
                                egui::RichText::new("Video Quality")
                                    .font(font_bold(15.5))
                                    .color(Palette::INK),
                            );
                            ui.label(
                                egui::RichText::new("Automatically picks the best server")
                                    .font(font_regular(11.5))
                                    .color(Palette::INK_MUTED),
                            );
                            ui.add_space(12.0);

                            let is_auto = selected_quality == PreferredQuality::Auto;
                            let best_q = available_sources
                                .first()
                                .map(|s| s.quality.as_str())
                                .unwrap_or("HD");
                            let auto_lbl = format!("Auto (Best · {best_q})");
                            if popover_row(ui, "pop_q_auto", &auto_lbl, is_auto, inner_rect.width(), dt)
                                .clicked()
                                && !is_auto
                            {
                                act_switch_quality = Some(PreferredQuality::Auto);
                            }

                            ui.add_space(4.0);
                            let tiers = available_quality_tiers(&available_sources);
                            for (tier, best) in tiers {
                                let is_cur = selected_quality == tier;
                                let mut tags: Vec<&str> = Vec::new();
                                if let Some(h) = best.hdr.as_deref() {
                                    tags.push(h);
                                }
                                if let Some(c) = best.codec.as_deref()
                                    && matches!(c, "HEVC" | "AV1")
                                {
                                    tags.push(c);
                                }
                                let spec = if tags.is_empty() {
                                    String::new()
                                } else {
                                    format!(" · {}", tags.join(" · "))
                                };
                                let tier_title = match tier {
                                    PreferredQuality::Uhd4k => "4K  (2160p)",
                                    PreferredQuality::Qhd1440p => "1440p  (QHD)",
                                    PreferredQuality::Fhd1080p => "1080p  (Full HD)",
                                    PreferredQuality::Hd720p => "720p  (HD)",
                                    PreferredQuality::Auto => "Auto",
                                };
                                let lbl = format!("{tier_title}{spec}");
                                if popover_row(
                                    ui,
                                    &format!("pop_q_{:?}", tier),
                                    &lbl,
                                    is_cur,
                                    inner_rect.width(),
                                    dt,
                                )
                                .clicked()
                                    && selected_quality != tier
                                {
                                    act_switch_quality = Some(tier);
                                }
                                ui.add_space(2.0);
                            }
                        }
                        PlayerDrawer::Tracks => {
                            let col_w = (inner_rect.width() - 16.0) * 0.5;
                            let dubbed_sources = filter_dubbed_releases(&available_sources);
                            ui.columns(2, |cols| {
                                cols[0].label(
                                    egui::RichText::new("Audio")
                                        .font(font_bold(15.0))
                                        .color(Palette::INK),
                                );
                                cols[0].add_space(10.0);
                                let audio_scroll_h = (inner_rect.height() - 94.0).max(120.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("drawer_audio")
                                    .max_height(audio_scroll_h)
                                    .show(&mut cols[0], |ui| {
                                        if snapshot.audio_tracks.is_empty() {
                                            ui.label(
                                                egui::RichText::new("Default audio track")
                                                    .font(font_regular(13.0))
                                                    .color(Palette::INK_MUTED),
                                            );
                                        }
                                        for t in &snapshot.audio_tracks {
                                            if popover_row(
                                                ui,
                                                &format!("pop_aud_{}", t.id),
                                                &t.display_label(),
                                                t.selected,
                                                col_w,
                                                dt,
                                            )
                                            .clicked()
                                            {
                                                let pref_label = t
                                                    .lang
                                                    .clone()
                                                    .filter(|s| !s.trim().is_empty())
                                                    .or_else(|| {
                                                        t.title
                                                            .clone()
                                                            .filter(|s| !s.trim().is_empty())
                                                    })
                                                    .unwrap_or_else(|| t.display_label());
                                                act_audio_track = Some((t.id, pref_label));
                                            }
                                            ui.add_space(2.0);
                                        }

                                        if !dubbed_sources.is_empty() {
                                            ui.add_space(10.0);
                                            ui.label(
                                                egui::RichText::new("Dubbed Releases")
                                                    .font(font_bold(12.0))
                                                    .color(Palette::INK_MUTED),
                                            );
                                            ui.add_space(6.0);
                                            if let Some(chosen) = render_dubbed_releases_list(
                                                ui,
                                                &dubbed_sources,
                                                &active_source.info_hash,
                                                col_w,
                                                dt,
                                            ) {
                                                act_hot_swap = Some((chosen, snapshot.time_pos));
                                            }
                                        }
                                    });

                                cols[0].add_space(8.0);
                                cols[0].horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if sync_nudge_btn(ui, "ext_audio_pick", "Load Audio...", dt)
                                        .clicked()
                                    {
                                        act_pick_ext_audio = true;
                                    }
                                });
                                cols[0].add_space(6.0);
                                cols[0].horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    ui.label(
                                        egui::RichText::new("Sync")
                                            .font(font_regular(12.0))
                                            .color(Palette::INK_MUTED),
                                    );
                                    if sync_nudge_btn(ui, "aud_sync_minus", "-0.5s", dt).clicked() {
                                        act_audio_delay =
                                            Some(((audio_delay_secs - 0.5) * 10.0).round() / 10.0);
                                    }
                                    let delay_lbl = if audio_delay_secs.abs() < 0.05 {
                                        "0.0s".to_owned()
                                    } else {
                                        format!("{:+.1}s", audio_delay_secs)
                                    };
                                    if sync_nudge_btn(ui, "aud_sync_reset", &delay_lbl, dt)
                                        .clicked()
                                    {
                                        act_audio_delay = Some(0.0);
                                    }
                                    if sync_nudge_btn(ui, "aud_sync_plus", "+0.5s", dt).clicked() {
                                        act_audio_delay =
                                            Some(((audio_delay_secs + 0.5) * 10.0).round() / 10.0);
                                    }
                                });

                                cols[1].label(
                                    egui::RichText::new("Subtitles")
                                        .font(font_bold(15.0))
                                        .color(Palette::INK),
                                );
                                cols[1].add_space(10.0);
                                let sub_list_h = if preferred_sub_lang.is_some() {
                                    (inner_rect.height() - 68.0).max(120.0)
                                } else {
                                    (inner_rect.height() - 34.0).max(150.0)
                                };
                                egui::ScrollArea::vertical()
                                    .id_salt("drawer_subs")
                                    .max_height(sub_list_h)
                                    .show(&mut cols[1], |ui| {
                                        let embedded_subs = dedup_sub_tracks(&snapshot.sub_tracks);
                                        let mut merged_map: HashMap<String, MergedSubOption> = HashMap::new();
                                        for ext in &external_subs {
                                            merged_map.insert(
                                                ext.lang_code.clone(),
                                                MergedSubOption {
                                                    code: ext.lang_code.clone(),
                                                    display_name: ext.display_name.clone(),
                                                    ext: Some(ext.clone()),
                                                    embedded_id: None,
                                                    embedded_clean: false,
                                                },
                                            );
                                        }
                                        for emb in &embedded_subs {
                                            let is_clean = emb.best_score >= 400;
                                            merged_map
                                                .entry(emb.canonical_code.to_owned())
                                                .and_modify(|m| {
                                                    m.embedded_id = Some(emb.best_track_id);
                                                    m.embedded_clean = is_clean;
                                                })
                                                .or_insert_with(|| MergedSubOption {
                                                    code: emb.canonical_code.to_owned(),
                                                    display_name: emb.display_name.to_owned(),
                                                    ext: None,
                                                    embedded_id: Some(emb.best_track_id),
                                                    embedded_clean: is_clean,
                                                });
                                        }
                                        let mut merged_subs: Vec<MergedSubOption> =
                                            merged_map.into_values().collect();
                                        merged_subs.sort_by(|a, b| {
                                            let rank = |code: &str| match code {
                                                "en" => 0u8,
                                                "und" => 2u8,
                                                _ => 1u8,
                                            };
                                            rank(&a.code)
                                                .cmp(&rank(&b.code))
                                                .then_with(|| a.display_name.cmp(&b.display_name))
                                        });

                                        let is_off = preferred_sub_lang.is_none();
                                        if popover_row(ui, "pop_sub_off", "Off", is_off, col_w, dt)
                                            .clicked()
                                        {
                                            act_sub_choice = Some(SubAction::Off);
                                        }
                                        ui.add_space(2.0);
                                        for opt in &merged_subs {
                                            let is_sel = preferred_sub_lang.as_deref()
                                                == Some(opt.code.as_str());
                                            if popover_row(
                                                ui,
                                                &format!("pop_sub_{}", opt.code),
                                                &opt.display_name,
                                                is_sel,
                                                col_w,
                                                dt,
                                            )
                                            .clicked()
                                            {
                                                // Prefer 100% frame-synced clean embedded track first; external release-matched sub otherwise
                                                if opt.embedded_clean {
                                                    if let Some(tid) = opt.embedded_id {
                                                        act_sub_choice = Some(SubAction::Embedded(
                                                            tid,
                                                            opt.code.clone(),
                                                        ));
                                                    }
                                                } else if let Some(ext) = opt.ext.clone() {
                                                    act_sub_choice = Some(SubAction::External(ext));
                                                } else if let Some(tid) = opt.embedded_id {
                                                    act_sub_choice = Some(SubAction::Embedded(
                                                        tid,
                                                        opt.code.clone(),
                                                    ));
                                                }
                                            }
                                            ui.add_space(2.0);
                                        }
                                    });

                                if preferred_sub_lang.is_some() {
                                    cols[1].add_space(8.0);
                                    cols[1].horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        ui.label(
                                            egui::RichText::new("Sync")
                                                .font(font_regular(12.0))
                                                .color(Palette::INK_MUTED),
                                        );
                                        if sync_nudge_btn(ui, "sub_sync_minus", "-0.5s", dt).clicked() {
                                            act_sub_delay = Some(((sub_delay_secs - 0.5) * 10.0).round() / 10.0);
                                        }
                                        let delay_lbl = if sub_delay_secs.abs() < 0.05 {
                                            "0.0s".to_owned()
                                        } else {
                                            format!("{:+.1}s", sub_delay_secs)
                                        };
                                        if sync_nudge_btn(ui, "sub_sync_reset", &delay_lbl, dt).clicked() {
                                            act_sub_delay = Some(0.0);
                                        }
                                        if sync_nudge_btn(ui, "sub_sync_plus", "+0.5s", dt).clicked() {
                                            act_sub_delay = Some(((sub_delay_secs + 0.5) * 10.0).round() / 10.0);
                                        }
                                    });
                                }
                            });
                        }
                        PlayerDrawer::Stats => {
                            egui::ScrollArea::vertical()
                                .id_salt("drawer_stats_scroll")
                                .max_height(inner_rect.height())
                                .show(ui, |ui| {
                                    render_stream_stats_content(
                                        ui,
                                        &ladder,
                                        &active_source,
                                        stream_info.as_ref(),
                                        preload_info.as_ref(),
                                        preload_started,
                                        auto_upgrade_target.as_ref(),
                                        &snapshot,
                                        tiny_storage_mode,
                                        inner_rect.width(),
                                    );
                                });
                        }
                        PlayerDrawer::None => {}
                    }
                });
            });
    }

    // =========================================================================
    // 4B. SKIP INTRO / SKIP RECAP PILL, NEXT EPISODE CARD, SHORTCUTS OVERLAY
    // =========================================================================
    let active_skip = if !snapshot.idle {
        active_skip_segment(&intro_segments, snapshot.time_pos, snapshot.duration)
    } else {
        None
    };
    let next_card_visible = (next_ep_countdown.is_some()
        && !next_ep_cancelled
        && next_episode.is_some())
        || (post_credits_rating_shown && current_rating.is_none());
    let skip_bottom_lift = if next_card_visible { 188.0 } else { 0.0 };
    if render_skip_intro_pill(&ctx, full_rect, active_skip, skip_bottom_lift, dt) {
        act_skip_intro = true;
    }

    if let Some(rem) = next_ep_countdown
        && !next_ep_cancelled
        && let Some(next_ep) = next_episode.as_ref()
    {
        if let Some(act) = render_next_episode_card(
            &ctx,
            full_rect,
            next_ep,
            rem,
            current_rating,
            dt,
        ) {
            act_next_ep_action = Some(act);
        }
    } else if post_credits_rating_shown
        && current_rating.is_none()
        && let Some(act) = render_post_credits_rating_card(&ctx, full_rect, &item.title, dt)
    {
        act_next_ep_action = Some(act);
    }

    if show_shortcuts && render_shortcuts_overlay(&ctx, full_rect, seek_step_secs) {
        act_toggle_shortcuts = true;
    }

    // =========================================================================
    // 5. APPLY ACTIONS
    // =========================================================================
    if act_back {
        app.close_player(&ctx);
        return;
    }
    if act_toggle_pause {
        if let Some(mpv) = &app.mpv {
            mpv.toggle_pause();
        }
        if let Some(p) = app.player.as_mut() {
            let next_p = !p.snapshot.paused;
            p.snapshot.paused = next_p;
            p.center_flash = Some((
                if next_p { Icon::Pause } else { Icon::Play },
                None,
                Instant::now(),
            ));
            p.last_mouse_move = Instant::now();
        }
    }
    if let Some(delta) = act_seek_rel {
        if let Some(mpv) = &app.mpv {
            mpv.seek_relative(delta);
        }
        if let Some(p) = app.player.as_mut() {
            p.center_flash = Some((
                if delta < 0.0 { Icon::SeekBack } else { Icon::SeekForward },
                Some(format!("{delta:+.0}s")),
                Instant::now(),
            ));
            p.last_mouse_move = Instant::now();
        }
    }
    if let Some(target) = act_seek_abs {
        if let Some(mpv) = &app.mpv {
            mpv.seek_absolute(target);
        }
        if let Some(p) = app.player.as_mut() {
            p.snapshot.time_pos = target;
            p.last_mouse_move = Instant::now();
        }
    }
    if let Some(v) = act_set_vol {
        if let Some(mpv) = &app.mpv {
            mpv.set_volume(v);
        }
        if let Some(p) = app.player.as_mut() {
            p.snapshot.volume = v;
            if v > 0.5 {
                p.snapshot.muted = false;
            }
        }
    }
    if act_toggle_mute
        && let Some(mpv) = &app.mpv {
            mpv.toggle_mute();
        }
    if act_toggle_fs
        && let Some(p) = app.player.as_mut() {
            p.is_fullscreen = !p.is_fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(p.is_fullscreen));
        }
    if let Some(d) = act_drawer
        && let Some(p) = app.player.as_mut() {
            p.drawer = d;
            p.last_mouse_move = Instant::now();
        }
    if let Some((aid, audio_lang)) = act_audio_track {
        if let Some(mpv) = &app.mpv {
            mpv.set_audio_track(aid);
        }
        if let Some(p) = app.player.as_mut() {
            p.needs_audio_apply = false;
            app.store
                .set_remembered_audio_lang(&p.item.media_type, p.item.id, &audio_lang);
        }
    }
    if let Some(ext) = act_auto_ext_sub {
        app.select_external_subtitle(ext, &ctx);
    }
    if let Some(sub_action) = act_sub_choice {
        if let Some(mpv) = &app.mpv {
            mpv.set_sub_delay(0.0);
        }
        if let Some(p) = app.player.as_mut() {
            p.sub_delay_secs = 0.0;
        }
        match sub_action {
            SubAction::Off => {
                if let Some(mpv) = &app.mpv {
                    mpv.set_sub_track(None);
                }
                if let Some(p) = app.player.as_mut() {
                    p.preferred_sub_lang = None;
                    p.active_ext_sub_path = None;
                    p.downloading_sub_lang = None;
                    p.needs_sub_apply = false;
                }
                app.store.settings.last_subtitle_lang = None;
                app.store.save_settings();
            }
            SubAction::External(ext) => {
                app.store.settings.last_subtitle_lang = Some(ext.lang_code.clone());
                app.store.save_settings();
                app.select_external_subtitle(ext, &ctx);
            }
            SubAction::Embedded(tid, lang_code) => {
                if let Some(mpv) = &app.mpv {
                    mpv.set_sub_track(Some(tid));
                }
                if let Some(p) = app.player.as_mut() {
                    p.preferred_sub_lang = Some(lang_code.clone());
                    p.active_ext_sub_path = None;
                    p.downloading_sub_lang = None;
                    p.needs_sub_apply = false;
                }
                app.store.settings.last_subtitle_lang = Some(lang_code);
                app.store.save_settings();
            }
        }
    }
    if let Some(new_delay) = act_sub_delay {
        if let Some(mpv) = &app.mpv {
            mpv.set_sub_delay(new_delay);
        }
        if let Some(p) = app.player.as_mut() {
            p.sub_delay_secs = new_delay;
        }
    }
    if act_pick_ext_audio {
        app.pick_external_audio_file(&ctx);
    }
    if let Some(new_aud_delay) = act_audio_delay {
        app.set_audio_delay(new_aud_delay);
    }
    if act_reset_speed {
        if let Some(mpv) = &app.mpv {
            mpv.set_speed(1.0);
        }
        if let Some(p) = app.player.as_mut() {
            p.snapshot.speed = 1.0;
            p.notice = Some(("Speed: 1.0x".to_owned(), Instant::now()));
        }
    }
    if act_toggle_shortcuts
        && let Some(p) = app.player.as_mut()
    {
        p.show_shortcuts = !p.show_shortcuts;
    }
    if act_toggle_mini_player {
        app.enter_mini_player(&ctx);
        return;
    }
    if act_skip_intro {
        app.skip_active_intro_or_fallback();
    }
    if let Some(ne_act) = act_next_ep_action {
        match ne_act {
            NextEpCardAction::PlayNow => {
                app.advance_next_episode(&ctx);
                return;
            }
            NextEpCardAction::Cancel => {
                if let Some(p) = app.player.as_mut() {
                    p.next_ep_cancelled = true;
                    p.next_ep_countdown = None;
                }
            }
            NextEpCardAction::SetRating(rating) => {
                app.set_media_rating(&item, rating);
            }
            NextEpCardAction::DismissRating => {
                if let Some(p) = app.player.as_mut() {
                    p.post_credits_rating_shown = false;
                }
            }
        }
    }

    // Priority: Hot-swap dubbed release > Stall fallback > Seamless upgrade swap > Start next ladder preload > Manual quality switch
    if let Some((src, resume_at)) = act_hot_swap {
        app.hot_swap_source(src, resume_at, &ctx);
    } else if let Some(resume_at) = act_fallback_ladder {
        app.fallback_ladder_tier(resume_at, &ctx);
    } else if let Some((target, preload)) = act_swap_preloaded {
        app.swap_to_preloaded_stream(target, preload, snapshot.time_pos);
    } else if let Some(target_tier) = act_start_upgrade {
        app.start_ladder_upgrade(target_tier, &ctx);
    } else if let Some(new_q) = act_switch_quality {
        let resume_at = if snapshot.time_pos > 2.0 {
            Some(snapshot.time_pos)
        } else {
            None
        };
        if new_q == PreferredQuality::Auto {
            app.start_auto_playback(item, episode, available_sources, resume_at, &ctx);
        } else if let Some(best) = best_source_for_quality(&available_sources, new_q) {
            app.start_playback(
                item,
                episode,
                best,
                new_q,
                available_sources,
                resume_at,
                &ctx,
            );
        }
    }
}

fn netflix_volume_slider(ui: &mut egui::Ui, volume: f32, osd_alpha: f32, dt: f32) -> Option<f32> {
    let ctx = ui.ctx().clone();
    let (outer, resp) = ui.allocate_exact_size(Vec2::new(104.0, 26.0), egui::Sense::click_and_drag());
    let hot = resp.hovered() || resp.dragged();
    let hot_e = animate_exp_bool(&ctx, egui::Id::new("vol_slider_hot"), hot, 20.0, 16.0, dt);

    let track_h = 4.0 + 1.5 * hot_e;
    let track = Rect::from_center_size(outer.center(), Vec2::new(outer.width(), track_h));
    let frac = (volume / 200.0).clamp(0.0, 1.0);
    let fill_x = track.left() + track.width() * frac;
    let unity_x = track.left() + track.width() * 0.5;

    let painter = ui.painter();
    painter.rect_filled(
        track,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(255, 255, 255, (58.0 * osd_alpha) as u8),
    );
    painter.rect_filled(
        Rect::from_min_max(track.min, Pos2::new(fill_x, track.bottom())),
        CornerRadius::same(3),
        with_alpha(Palette::ACCENT, osd_alpha),
    );
    // Subtle 100% unity gain notch at midpoint
    painter.line_segment(
        [
            Pos2::new(unity_x, track.top() - 2.5),
            Pos2::new(unity_x, track.bottom() + 2.5),
        ],
        Stroke::new(
            1.2_f32,
            Color32::from_rgba_unmultiplied(255, 255, 255, (120.0 * osd_alpha) as u8),
        ),
    );
    painter.circle_filled(
        Pos2::new(fill_x, track.center().y),
        4.5 + 2.0 * hot_e,
        with_alpha(Color32::WHITE, osd_alpha),
    );

    if hot {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos() {
            let new_frac = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
            let mut val = (new_frac * 200.0).round();
            // Gentle magnetic snap to 100% when dragging near center
            if (val - 100.0).abs() <= 3.0 {
                val = 100.0;
            }
            return Some(val);
        }
    None
}

fn popover_row(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    active: bool,
    width: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.015 * press_e));

    let bg = if active {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    } else if hover_e > 0.01 {
        Color32::from_rgba_unmultiplied(255, 255, 255, (18.0 * hover_e) as u8)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(draw_rect, CornerRadius::same(Radius::CONTROL), bg);
    }

    if active {
        let ic_rect = Rect::from_center_size(
            Pos2::new(draw_rect.left() + 14.0, draw_rect.center().y),
            Vec2::splat(13.0),
        );
        paint_icon(painter, ic_rect, Icon::Check, Palette::ACCENT);
    }

    let fg = if active {
        Palette::INK
    } else {
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
    };
    let g = painter.layout_no_wrap(
        label.to_owned(),
        if active { font_bold(13.0) } else { font_regular(13.0) },
        fg,
    );
    painter.galley(
        Pos2::new(draw_rect.left() + 30.0, draw_rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn osd_icon_btn(
    ui: &mut egui::Ui,
    salt: &str,
    icon: Icon,
    size: f32,
    osd_alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let painter = ui.painter();
    if hover_e > 0.01 {
        painter.circle_filled(
            draw_rect.center(),
            draw_rect.width() * 0.48,
            Color32::from_rgba_unmultiplied(255, 255, 255, (28.0 * hover_e * osd_alpha) as u8),
        );
    }
    let ic_sz = (size * 0.50) * scale;
    paint_icon(
        painter,
        Rect::from_center_size(draw_rect.center(), Vec2::splat(ic_sz)),
        icon,
        with_alpha(Palette::INK, osd_alpha),
    );
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn osd_seek_btn(
    ui: &mut egui::Ui,
    salt: &str,
    forward: bool,
    step_secs: u32,
    size: f32,
    osd_alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let painter = ui.painter();
    if hover_e > 0.01 {
        painter.circle_filled(
            draw_rect.center(),
            draw_rect.width() * 0.48,
            Color32::from_rgba_unmultiplied(255, 255, 255, (28.0 * hover_e * osd_alpha) as u8),
        );
    }
    let ic_sz = (size * 0.56) * scale;
    draw_seek_icon(
        painter,
        draw_rect.center(),
        ic_sz,
        forward,
        step_secs,
        with_alpha(Palette::INK, osd_alpha),
    );
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub(crate) fn render_osd_seek_buttons(
    ui: &mut egui::Ui,
    seek_step_secs: u32,
    osd_alpha: f32,
    dt: f32,
) -> Option<f64> {
    let mut delta = None;
    let step = velvet_core::store::sanitize_seek_step_secs(seek_step_secs);
    if osd_seek_btn(ui, "osd_rw", false, step, 42.0, osd_alpha, dt).clicked() {
        delta = Some(-f64::from(step));
    }
    if osd_seek_btn(ui, "osd_ff", true, step, 42.0, osd_alpha, dt).clicked() {
        delta = Some(f64::from(step));
    }
    delta
}

pub(crate) fn format_speed_badge(speed: f64) -> Option<String> {
    if (speed - 1.0).abs() < 0.01 {
        return None;
    }
    let rounded = (speed * 100.0).round() / 100.0;
    if (rounded * 10.0).fract().abs() < 0.05 {
        Some(format!("{rounded:.1}x"))
    } else {
        Some(format!("{rounded:.2}x"))
    }
}

fn osd_speed_badge(
    ui: &mut egui::Ui,
    label: &str,
    osd_alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id("osd_speed_badge");
    let g = ui.painter().layout_no_wrap(
        label.to_owned(),
        font_bold(11.5),
        with_alpha(Palette::INK, osd_alpha),
    );
    let sz = Vec2::new((g.size().x + 16.0).max(40.0), 26.0);
    let (rect, resp) = ui.allocate_exact_size(sz, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * press_e));
    let bg = lerp_color(
        Color32::from_rgba_unmultiplied(229, 9, 20, (44.0 * osd_alpha) as u8),
        Color32::from_rgba_unmultiplied(229, 9, 20, (76.0 * osd_alpha) as u8),
        hover_e,
    );
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(Radius::PILL), bg);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::PILL),
        Stroke::new(1.0_f32, with_alpha(Palette::ACCENT, osd_alpha * 0.85)),
        egui::StrokeKind::Inside,
    );
    painter.galley(draw_rect.center() - g.size() * 0.5, g, Palette::INK);
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn osd_pill_btn(
    ui: &mut egui::Ui,
    salt: &str,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    osd_alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let fg = with_alpha(if active { Color32::BLACK } else { Palette::INK }, osd_alpha);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font_bold(13.0), fg);
    let icon_sz = 15.0_f32;
    let icon_gap = if icon.is_some() { 7.0 } else { 0.0 };
    let content_w = g.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };
    let size = Vec2::new(content_w + 26.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let bg = if active {
        with_alpha(Palette::INK, osd_alpha)
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(255, 255, 255, (20.0 * osd_alpha) as u8),
            Color32::from_rgba_unmultiplied(255, 255, 255, (44.0 * osd_alpha) as u8),
            hover_e,
        )
    };
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(Radius::PILL), bg);

    let mut cx = draw_rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        paint_icon(
            painter,
            Rect::from_center_size(
                Pos2::new(cx + icon_sz * 0.5, draw_rect.center().y),
                Vec2::splat(icon_sz * scale),
            ),
            ic,
            fg,
        );
        cx += icon_sz + icon_gap;
    }
    painter.galley(Pos2::new(cx, draw_rect.center().y - g.size().y * 0.5), g, fg);

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn stat_kv_row(ui: &mut egui::Ui, key: &str, value: &str, val_color: Color32) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(key)
                .font(font_regular(12.5))
                .color(Palette::INK_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(value)
                    .font(font_bold(12.5))
                    .color(val_color),
            );
        });
    });
}

pub(crate) fn format_blocked_tiers(ladder: &QualityLadderState) -> String {
    if ladder.blocked_tiers.is_empty() {
        return "None".to_owned();
    }
    let mut blocked: Vec<QualityTier> = ladder.blocked_tiers.iter().copied().collect();
    blocked.sort();
    blocked
        .into_iter()
        .map(QualityTier::display_label)
        .collect::<Vec<_>>()
        .join(", ")
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stream_stats_content(
    ui: &mut egui::Ui,
    ladder: &QualityLadderState,
    active_source: &StreamSource,
    stream_info: Option<&ActiveStreamInfo>,
    preload_info: Option<&ActiveStreamInfo>,
    preload_started: bool,
    auto_upgrade_target: Option<&StreamSource>,
    snapshot: &PlaybackSnapshot,
    tiny_storage_mode: bool,
    width: f32,
) {
    ui.label(
        egui::RichText::new("Stream Stats")
            .font(font_bold(15.5))
            .color(Palette::INK),
    );
    let sub_hdr = format!("{}  ·  {}", active_source.quality, active_source.provider);
    ui.label(
        egui::RichText::new(sub_hdr)
            .font(font_regular(11.5))
            .color(Palette::INK_MUTED),
    );

    if active_source.is_debrid_cached {
        ui.add_space(8.0);
        let badge_txt = match active_source.debrid_provider {
            Some(prov) => format!("Debrid Cached · {}", prov.display_name()),
            None => "Debrid Cached".to_owned(),
        };
        let badge_g = ui
            .painter()
            .layout_no_wrap(badge_txt, font_bold(11.0), Palette::EMERALD);
        let badge_sz = badge_g.size() + Vec2::new(16.0, 8.0);
        let (badge_rect, _) = ui.allocate_exact_size(badge_sz, egui::Sense::hover());
        ui.painter().rect_filled(
            badge_rect,
            CornerRadius::same(Radius::PILL),
            Color32::from_rgba_unmultiplied(34, 197, 94, 34),
        );
        ui.painter().rect_stroke(
            badge_rect,
            CornerRadius::same(Radius::PILL),
            Stroke::new(1.0_f32, Palette::EMERALD),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .galley(badge_rect.center() - badge_g.size() * 0.5, badge_g, Palette::EMERALD);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new("Zero-disk-cache HTTPS stream (no local torrent storage)")
                .font(font_regular(11.0))
                .color(Palette::INK_SECONDARY),
        );
    }

    ui.add_space(10.0);
    stat_kv_row(ui, "Ladder", &ladder.status_label(), Palette::INK);
    ui.add_space(5.0);
    stat_kv_row(
        ui,
        "Active Tier",
        ladder.current_tier.display_label(),
        Palette::INK,
    );
    ui.add_space(5.0);
    let blocked_str = format_blocked_tiers(ladder);
    let blocked_col = if ladder.blocked_tiers.is_empty() {
        Palette::INK_MUTED
    } else {
        Palette::ACCENT
    };
    stat_kv_row(ui, "Blocked Tiers", &blocked_str, blocked_col);
    ui.add_space(6.0);

    let (speed_str, peers_str, dl_str, pct, file_lbl) = if let Some(info) = stream_info {
        let dl_mb = info.downloaded_bytes as f64 / (1024.0 * 1024.0);
        let tot_gb = info.file_size as f64 / (1024.0 * 1024.0 * 1024.0);
        let dl_fmt = if tot_gb >= 0.1 {
            format!("{dl_mb:.1} MB / {tot_gb:.2} GB ({:.1}%)", info.progress_pct)
        } else {
            format!("{dl_mb:.1} MB")
        };
        (
            format!("{:.2} MB/s", info.download_speed_mbps),
            format!("{} live ({} seeders)", info.peers_live, active_source.seeders),
            dl_fmt,
            (info.progress_pct as f32 / 100.0).clamp(0.0, 1.0),
            info.file_name.clone(),
        )
    } else if active_source.is_debrid_cached {
        let ahead = (snapshot.cache_end - snapshot.time_pos).max(0.0);
        let buf_frac = if snapshot.duration > 1.0 {
            ((snapshot.cache_end / snapshot.duration) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (
            "0.00 MB/s (CDN)".to_owned(),
            "0 live (HTTPS CDN)".to_owned(),
            format!("{ahead:.0}s ahead (in-memory)"),
            buf_frac,
            active_source
                .filename
                .clone()
                .unwrap_or_else(|| active_source.title.clone()),
        )
    } else {
        (
            "Connecting...".to_owned(),
            format!("0 live ({} seeders)", active_source.seeders),
            "0.0 MB".to_owned(),
            0.0_f32,
            active_source
                .filename
                .clone()
                .unwrap_or_else(|| active_source.title.clone()),
        )
    };

    let mut spec_parts: Vec<&str> = vec![active_source.quality.as_str()];
    if let Some(h) = active_source.hdr.as_deref() {
        spec_parts.push(h);
    }
    if let Some(c) = active_source.codec.as_deref() {
        spec_parts.push(c);
    }
    if let Some(a) = active_source.audio.as_deref() {
        spec_parts.push(a);
    }
    let spec_str = spec_parts.join(" · ");

    stat_kv_row(ui, "Download", &speed_str, Palette::INK);
    ui.add_space(5.0);
    stat_kv_row(ui, "Peers", &peers_str, Palette::INK);
    ui.add_space(5.0);
    stat_kv_row(ui, "Buffered", &dl_str, Palette::INK_SECONDARY);
    ui.add_space(6.0);

    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 4.0), egui::Sense::hover());
    ui.painter().rect_filled(
        bar_rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(255, 255, 255, 26),
    );
    if pct > 0.002 {
        ui.painter().rect_filled(
            Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * pct, bar_rect.height())),
            CornerRadius::same(2),
            Palette::ACCENT,
        );
    }

    ui.add_space(8.0);
    stat_kv_row(ui, "Format", &spec_str, Palette::INK_SECONDARY);

    if tiny_storage_mode && !active_source.is_debrid_cached {
        ui.add_space(5.0);
        stat_kv_row(
            ui,
            "Cache Mode",
            "Sliding Window (512 MB–1 GB)",
            Palette::INK_SECONDARY,
        );
    }

    if let Some(target) = auto_upgrade_target {
        ui.add_space(5.0);
        let pre_str = if let Some(pre) = preload_info {
            let mb = pre.downloaded_bytes as f64 / (1024.0 * 1024.0);
            format!(
                "{} · {mb:.1} MB · {:.1} MB/s · {}p",
                target.quality, pre.download_speed_mbps, pre.peers_live
            )
        } else if preload_started {
            format!("Connecting {} peers...", target.quality)
        } else {
            format!("Queued ({})", target.quality)
        };
        stat_kv_row(ui, "Auto Upgrade", &pre_str, Palette::EMERALD);
    }

    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(crate::theme::truncate_chars(&file_lbl, 48))
            .font(font_regular(11.0))
            .color(Palette::INK_MUTED),
    );
}

pub(crate) fn filter_dubbed_releases(sources: &[StreamSource]) -> Vec<&StreamSource> {
    sources
        .iter()
        .filter(|s| s.is_multi_audio || !s.dub_langs.is_empty())
        .collect()
}

pub(crate) fn format_dub_release_chips(src: &StreamSource) -> Vec<String> {
    let mut chips = Vec::new();
    let lower_title = src.title.to_ascii_lowercase();
    if src.is_multi_audio {
        if lower_title.contains("dual") && !lower_title.contains("multi") {
            chips.push("DUAL".to_owned());
        } else {
            chips.push("MULTI".to_owned());
        }
    }
    for lang in &src.dub_langs {
        let up = lang.trim().to_ascii_uppercase();
        if !up.is_empty() && !chips.iter().any(|c| c == &up) {
            chips.push(up);
        }
    }
    if chips.is_empty() {
        chips.push("MULTI".to_owned());
    }
    chips
}

pub(crate) fn render_dubbed_releases_list(
    ui: &mut egui::Ui,
    sources: &[&StreamSource],
    active_hash: &str,
    width: f32,
    dt: f32,
) -> Option<StreamSource> {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let mut selected: Option<StreamSource> = None;

    for (idx, src) in sources.iter().enumerate() {
        let is_active = src.info_hash == active_hash;
        let chips = format_dub_release_chips(src);
        let group = src
            .release_group
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(src.provider.as_str());
        let label = format!(
            "{} · {} · {}",
            src.quality,
            chips.join("/"),
            crate::theme::truncate_chars(group, 14)
        );
        let salt = format!("dub_rel_{idx}_{}", src.info_hash);
        let id = ui.make_persistent_id(&salt);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), egui::Sense::click());
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
        let press_e = if reduced {
            0.0
        } else {
            animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
        };
        let draw_rect =
            Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.015 * press_e));

        let bg = if is_active {
            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else if hover_e > 0.01 {
            Color32::from_rgba_unmultiplied(255, 255, 255, (18.0 * hover_e) as u8)
        } else {
            Color32::TRANSPARENT
        };
        let painter = ui.painter();
        if bg != Color32::TRANSPARENT {
            painter.rect_filled(draw_rect, CornerRadius::same(Radius::CONTROL), bg);
        }
        if is_active {
            let ic_rect = Rect::from_center_size(
                Pos2::new(draw_rect.left() + 14.0, draw_rect.center().y),
                Vec2::splat(13.0),
            );
            paint_icon(painter, ic_rect, Icon::Check, Palette::ACCENT);
        }
        let fg = if is_active {
            Palette::INK
        } else {
            lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
        };
        let g = painter.layout_no_wrap(
            label,
            if is_active { font_bold(12.0) } else { font_regular(12.0) },
            fg,
        );
        painter.galley(
            Pos2::new(draw_rect.left() + 28.0, draw_rect.center().y - g.size().y * 0.5),
            g,
            fg,
        );
        if hovered {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() && !is_active {
            selected = Some((*src).clone());
        }
        ui.add_space(2.0);
    }

    selected
}

pub(crate) fn active_skip_segment(
    segments: &[MediaSegment],
    time_pos_secs: f64,
    duration_secs: f64,
) -> Option<&MediaSegment> {
    let pos_ms = (time_pos_secs.max(0.0) * 1000.0).round() as u64;
    let dur_ms = (duration_secs > 0.0).then(|| (duration_secs * 1000.0).round() as u64);
    segments
        .iter()
        .find(|s| matches!(s.kind, SegmentKind::Intro | SegmentKind::Recap) && s.is_active_at(pos_ms, dur_ms))
}

#[derive(Clone, Copy)]
struct SkipOverlayAnim {
    tween: Tween,
    label: &'static str,
}

pub(crate) fn render_skip_intro_pill(
    ctx: &egui::Context,
    full_rect: Rect,
    active_seg: Option<&MediaSegment>,
    bottom_lift: f32,
    dt: f32,
) -> bool {
    let reduced = is_reduced_motion(ctx);
    let anim_id = egui::Id::new("skip_intro_pill_anim");
    let target_vis = active_seg.is_some();
    let next_label = active_seg
        .map(|s| s.kind.skip_label())
        .unwrap_or("Skip Intro");

    let mut state = ctx.data_mut(|d| {
        d.get_temp::<SkipOverlayAnim>(anim_id)
            .unwrap_or(SkipOverlayAnim {
                tween: Tween::new(0.0, EASE_OUT),
                label: next_label,
            })
    });
    if target_vis {
        state.label = next_label;
    }
    let dur = if target_vis {
        DurationToken::POPOVER_ENTER
    } else {
        DurationToken::POPOVER_EXIT
    };
    state
        .tween
        .retarget(if target_vis { 1.0 } else { 0.0 }, dur, EASE_OUT);
    if state.tween.step(dt, reduced, true) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(anim_id, state));

    let vis = state.tween.value.clamp(0.0, 1.0);
    if vis <= 0.005 {
        return false;
    }

    let mut clicked = false;
    let pill_w = 158.0_f32;
    let pill_h = 40.0_f32;
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * vis };
    let y_shift = if reduced { 0.0 } else { (1.0 - vis) * 6.0 };
    let fixed_pos = Pos2::new(
        (full_rect.right() - OSD_MARGIN - pill_w).max(full_rect.left() + OSD_MARGIN),
        (full_rect.bottom() - 156.0 - bottom_lift - pill_h + y_shift)
            .max(full_rect.top() + OSD_MARGIN),
    );
    let fixed_rect = Rect::from_min_size(fixed_pos, Vec2::new(pill_w, pill_h));

    egui::Area::new(egui::Id::new("player_skip_intro_pill"))
        .fixed_pos(fixed_rect.min)
        .default_size(fixed_rect.size())
        .fade_in(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let id = ui.make_persistent_id("skip_intro_btn");
            let (rect, resp) = ui.allocate_exact_size(fixed_rect.size(), egui::Sense::click());
            let hovered = resp.hovered();
            let pressed = resp.is_pointer_button_down_on();
            let hover_e = animate_exp_bool(ctx, id.with("h"), hovered, 20.0, 16.0, dt);
            let press_e = if reduced {
                0.0
            } else {
                animate_exp_bool(ctx, id.with("p"), pressed, 28.0, 22.0, dt)
            };
            let btn_scale = scale * (1.0 - 0.03 * press_e);
            let draw_rect = Rect::from_center_size(rect.center(), rect.size() * btn_scale);

            let painter = ui.painter();
            paint_elevation_shadow(painter, draw_rect, Radius::PILL, vis * 0.85);
            let bg = lerp_color(
                Color32::from_rgba_unmultiplied(18, 18, 24, (222.0 * vis) as u8),
                Color32::from_rgba_unmultiplied(34, 34, 44, (238.0 * vis) as u8),
                hover_e,
            );
            painter.rect_filled(draw_rect, CornerRadius::same(Radius::PILL), bg);
            painter.rect_stroke(
                draw_rect,
                CornerRadius::same(Radius::PILL),
                Stroke::new(
                    1.0_f32,
                    with_alpha(lerp_color(Palette::BORDER_HOVER, Palette::INK, hover_e * 0.4), vis),
                ),
                egui::StrokeKind::Inside,
            );

            let fg = with_alpha(Palette::INK, vis);
            paint_icon(
                painter,
                Rect::from_center_size(
                    Pos2::new(draw_rect.left() + 18.0, draw_rect.center().y),
                    Vec2::splat(13.0 * btn_scale),
                ),
                Icon::Skip,
                fg,
            );
            let lbl_g = painter.layout_no_wrap(state.label.to_owned(), font_bold(13.0), fg);
            painter.galley(
                Pos2::new(draw_rect.left() + 32.0, draw_rect.center().y - lbl_g.size().y * 0.5),
                lbl_g,
                fg,
            );
            let key_rect = Rect::from_center_size(
                Pos2::new(draw_rect.right() - 20.0, draw_rect.center().y),
                Vec2::new(20.0, 20.0),
            );
            painter.rect_filled(
                key_rect,
                CornerRadius::same(Radius::BADGE),
                Color32::from_rgba_unmultiplied(255, 255, 255, (28.0 * vis) as u8),
            );
            let key_g = painter.layout_no_wrap("S".to_owned(), font_bold(10.5), fg);
            painter.galley(key_rect.center() - key_g.size() * 0.5, key_g, fg);

            if hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if target_vis && resp.clicked() {
                clicked = true;
            }
        });

    clicked
}

fn paint_ring_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    segments: usize,
    stroke: Stroke,
) {
    let segs = segments.max(6);
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let a = start_rad + (end_rad - start_rad) * t;
        pts.push(Pos2::new(
            center.x + radius * a.cos(),
            center.y + radius * a.sin(),
        ));
    }
    painter.add(egui::Shape::line(pts, stroke));
}

pub(crate) fn render_next_episode_card(
    ctx: &egui::Context,
    full_rect: Rect,
    ep: &EpisodeItem,
    rem_secs: f32,
    current_rating: Option<UserRating>,
    dt: f32,
) -> Option<NextEpCardAction> {
    let reduced = is_reduced_motion(ctx);
    let anim_id = egui::Id::new("next_ep_card_enter");
    let mut tween = ctx.data_mut(|d| {
        d.get_temp::<Tween>(anim_id)
            .unwrap_or_else(|| Tween::new(0.0, EASE_OUT))
    });
    tween.retarget(1.0, DurationToken::POPOVER_ENTER, EASE_OUT);
    if tween.step(dt, reduced, true) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(anim_id, tween));

    let vis = tween.value.clamp(0.0, 1.0);
    if vis <= 0.005 {
        return None;
    }

    let card_w = 348.0_f32.min((full_rect.width() - 2.0 * OSD_MARGIN).max(260.0));
    let card_h = 176.0_f32;
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * vis };
    let card_pos = Pos2::new(
        (full_rect.right() - OSD_MARGIN - card_w).max(full_rect.left() + OSD_MARGIN),
        (full_rect.bottom() - 156.0 - card_h).max(full_rect.top() + OSD_MARGIN),
    );
    let card_rect = Rect::from_min_size(card_pos, Vec2::new(card_w, card_h));
    let visual_rect = Rect::from_center_size(card_rect.center(), card_rect.size() * scale);

    let mut action: Option<NextEpCardAction> = None;

    egui::Area::new(egui::Id::new("player_next_episode_card"))
        .fixed_pos(card_rect.min)
        .default_size(card_rect.size())
        .fade_in(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(card_rect.size(), egui::Sense::click());
            let p_paint = ui.painter();
            paint_elevation_shadow(p_paint, visual_rect, Radius::POPOVER, vis);
            p_paint.rect_filled(
                visual_rect,
                CornerRadius::same(Radius::POPOVER),
                Color32::from_rgba_unmultiplied(16, 16, 22, (234.0 * vis) as u8),
            );
            p_paint.rect_stroke(
                visual_rect,
                CornerRadius::same(Radius::POPOVER),
                Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, vis)),
                egui::StrokeKind::Inside,
            );
            let sp = Radius::POPOVER as f32;
            p_paint.line_segment(
                [
                    Pos2::new(visual_rect.left() + sp, visual_rect.top() + 0.5),
                    Pos2::new(visual_rect.right() - sp, visual_rect.top() + 0.5),
                ],
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (30.0 * vis) as u8),
                ),
            );

            let inner = card_rect.shrink(16.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_opacity(vis);
                ui.set_min_size(inner.size());
                ui.set_max_size(inner.size());

                ui.horizontal(|ui| {
                    // 5s linear progress countdown ring (5000ms linear sweep)
                    let (ring_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(42.0), egui::Sense::hover());
                    let ring_c = ring_rect.center();
                    let ring_r = 17.5_f32;
                    let rp = ui.painter();
                    rp.circle_stroke(
                        ring_c,
                        ring_r,
                        Stroke::new(
                            3.0_f32,
                            Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                        ),
                    );
                    let linear_progress = (1.0 - (rem_secs / 5.0)).clamp(0.0, 1.0);
                    if linear_progress > 0.004 {
                        paint_ring_arc(
                            rp,
                            ring_c,
                            ring_r,
                            -PI * 0.5,
                            -PI * 0.5 + linear_progress * TAU,
                            36,
                            Stroke::new(3.0_f32, Palette::ACCENT),
                        );
                    }
                    let count_str = format!("{}", rem_secs.ceil().clamp(1.0, 5.0) as u32);
                    let cg = rp.layout_no_wrap(count_str, font_bold(14.0), Palette::INK);
                    rp.galley(ring_c - cg.size() * 0.5, cg, Palette::INK);

                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("UP NEXT")
                                .font(font_bold(10.5))
                                .color(Palette::INK_MUTED)
                                .extra_letter_spacing(1.2),
                        );
                        let ep_lbl = format!(
                            "S{}:E{} · {}",
                            ep.season_number,
                            ep.episode_number,
                            crate::theme::truncate_chars(&ep.name, 26)
                        );
                        ui.label(
                            egui::RichText::new(ep_lbl)
                                .font(font_bold(14.0))
                                .color(Palette::INK),
                        );
                    });
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if osd_pill_btn(
                        ui,
                        "next_ep_play_now",
                        Some(Icon::Play),
                        "Play Now (N)",
                        true,
                        1.0,
                        dt,
                    )
                    .clicked()
                    {
                        action = Some(NextEpCardAction::PlayNow);
                    }
                    if osd_pill_btn(
                        ui,
                        "next_ep_cancel",
                        None,
                        "Cancel",
                        false,
                        1.0,
                        dt,
                    )
                    .clicked()
                    {
                        action = Some(NextEpCardAction::Cancel);
                    }
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for rating in [
                        UserRating::NotForMe,
                        UserRating::Like,
                        UserRating::Love,
                    ] {
                        let active = current_rating == Some(rating);
                        if player_rating_pill(
                            ui,
                            &format!("next_ep_rate_{}", rating.as_str()),
                            rating,
                            active,
                            dt,
                        )
                        .clicked()
                        {
                            let next = if active { None } else { Some(rating) };
                            action = Some(NextEpCardAction::SetRating(next));
                        }
                    }
                });
            });
        });

    action
}

pub(crate) fn render_post_credits_rating_card(
    ctx: &egui::Context,
    full_rect: Rect,
    title: &str,
    dt: f32,
) -> Option<NextEpCardAction> {
    let reduced = is_reduced_motion(ctx);
    let anim_id = egui::Id::new("post_credits_rating_enter");
    let mut tween = ctx.data_mut(|d| {
        d.get_temp::<Tween>(anim_id)
            .unwrap_or_else(|| Tween::new(0.0, EASE_OUT))
    });
    tween.retarget(1.0, DurationToken::POPOVER_ENTER, EASE_OUT);
    if tween.step(dt, reduced, true) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(anim_id, tween));

    let vis = tween.value.clamp(0.0, 1.0);
    if vis <= 0.005 {
        return None;
    }

    let card_w = 340.0_f32.min((full_rect.width() - 2.0 * OSD_MARGIN).max(260.0));
    let card_h = 98.0_f32;
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * vis };
    let card_pos = Pos2::new(
        (full_rect.right() - OSD_MARGIN - card_w).max(full_rect.left() + OSD_MARGIN),
        (full_rect.bottom() - 156.0 - card_h).max(full_rect.top() + OSD_MARGIN),
    );
    let card_rect = Rect::from_min_size(card_pos, Vec2::new(card_w, card_h));
    let visual_rect = Rect::from_center_size(card_rect.center(), card_rect.size() * scale);

    let mut action: Option<NextEpCardAction> = None;

    egui::Area::new(egui::Id::new("player_post_credits_rating_card"))
        .fixed_pos(card_rect.min)
        .default_size(card_rect.size())
        .fade_in(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let p_paint = ui.painter();
            paint_elevation_shadow(p_paint, visual_rect, Radius::POPOVER, vis);
            p_paint.rect_filled(
                visual_rect,
                CornerRadius::same(Radius::POPOVER),
                Color32::from_rgba_unmultiplied(16, 16, 22, (234.0 * vis) as u8),
            );
            p_paint.rect_stroke(
                visual_rect,
                CornerRadius::same(Radius::POPOVER),
                Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, vis)),
                egui::StrokeKind::Inside,
            );
            let _ = ui.allocate_exact_size(card_rect.size(), egui::Sense::click());
            let inner = card_rect.shrink(14.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_opacity(vis);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Rate {}",
                            crate::theme::truncate_chars(title, 24)
                        ))
                        .font(font_bold(13.5))
                        .color(Palette::INK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if osd_icon_btn(ui, "post_credits_close", Icon::Close, 26.0, 1.0, dt)
                            .clicked()
                        {
                            action = Some(NextEpCardAction::DismissRating);
                        }
                    });
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for rating in [
                        UserRating::NotForMe,
                        UserRating::Like,
                        UserRating::Love,
                    ] {
                        if player_rating_pill(
                            ui,
                            &format!("post_rate_{}", rating.as_str()),
                            rating,
                            false,
                            dt,
                        )
                        .clicked()
                        {
                            action = Some(NextEpCardAction::SetRating(Some(rating)));
                        }
                    }
                });
            });
        });

    action
}

fn player_rating_pill(
    ui: &mut egui::Ui,
    salt: &str,
    rating: UserRating,
    active: bool,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let label = rating.label();
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(11.5), Palette::INK);
    let sz = Vec2::new((g.size().x + 20.0).ceil(), 28.0);
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(sz, egui::Sense::click());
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
        match rating {
            UserRating::Love => (
                Color32::from_rgba_unmultiplied(229, 9, 20, 52),
                Palette::ACCENT,
                Palette::INK,
            ),
            UserRating::Like => (
                Color32::from_rgba_unmultiplied(34, 197, 94, 42),
                Palette::EMERALD,
                Palette::INK,
            ),
            UserRating::NotForMe => (
                Color32::from_rgba_unmultiplied(159, 68, 86, 46),
                Color32::from_rgba_unmultiplied(205, 118, 134, 180),
                Palette::INK,
            ),
        }
    } else {
        (
            lerp_color(
                Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                Color32::from_rgba_unmultiplied(255, 255, 255, 36),
                hov,
            ),
            lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hov),
            lerp_color(Palette::INK_SECONDARY, Palette::INK, hov),
        )
    };

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(Radius::PILL), fill);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::PILL),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    painter.galley(draw_rect.center() - g.size() * 0.5, g, fg);
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub(crate) fn render_shortcuts_overlay(
    ctx: &egui::Context,
    full_rect: Rect,
    seek_step_secs: u32,
) -> bool {
    // Strictly 0 ms zero-animation toggle per MOTION_SPEC.md & QUALITY_GATES.md
    let step = velvet_core::store::sanitize_seek_step_secs(seek_step_secs);
    let mut should_close = false;

    egui::Area::new(egui::Id::new("player_shortcuts_scrim"))
        .fixed_pos(full_rect.min)
        .default_size(full_rect.size())
        .fade_in(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(full_rect.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, 152),
            );
            if resp.clicked() {
                should_close = true;
            }
        });

    let card_w = 680.0_f32.min((full_rect.width() - 2.0 * OSD_MARGIN).max(320.0));
    let card_h = 448.0_f32.min((full_rect.height() - 2.0 * OSD_MARGIN).max(280.0));
    let card_rect = Rect::from_center_size(full_rect.center(), Vec2::new(card_w, card_h));

    egui::Area::new(egui::Id::new("player_shortcuts_modal"))
        .fixed_pos(card_rect.min)
        .default_size(card_rect.size())
        .fade_in(false)
        .constrain(false)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(card_rect.size(), egui::Sense::click());
            let p_paint = ui.painter();
            paint_elevation_shadow(p_paint, card_rect, Radius::MODAL, 1.0);
            p_paint.rect_filled(
                card_rect,
                CornerRadius::same(Radius::MODAL),
                Color32::from_rgba_unmultiplied(16, 16, 22, 240),
            );
            p_paint.rect_stroke(
                card_rect,
                CornerRadius::same(Radius::MODAL),
                Stroke::new(1.0_f32, Palette::BORDER_HOVER),
                egui::StrokeKind::Inside,
            );
            let sp = Radius::MODAL as f32;
            p_paint.line_segment(
                [
                    Pos2::new(card_rect.left() + sp, card_rect.top() + 0.5),
                    Pos2::new(card_rect.right() - sp, card_rect.top() + 0.5),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 32)),
            );

            let inner = card_rect.shrink(24.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_min_size(inner.size());
                ui.set_max_size(inner.size());

                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Keyboard Shortcuts")
                            .font(font_bold(20.0))
                            .color(Palette::INK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (btn_r, btn_resp) =
                            ui.allocate_exact_size(Vec2::splat(30.0), egui::Sense::click());
                        ui.painter().circle_filled(
                            btn_r.center(),
                            15.0,
                            if btn_resp.hovered() {
                                Palette::ELEVATED_HOVER
                            } else {
                                Palette::ELEVATED
                            },
                        );
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(btn_r.center(), Vec2::splat(13.0)),
                            Icon::Close,
                            Palette::INK,
                        );
                        if btn_resp.hovered() {
                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if btn_resp.clicked() {
                            should_close = true;
                        }
                    });
                });
                ui.add_space(16.0);

                let seek_desc = format!("Seek ±{step}s");
                let left_items: [(&str, &str); 8] = [
                    ("Space / K", "Play / Pause"),
                    ("Left / Right / J / L", &seek_desc),
                    ("Shift + Left / Right", "Seek ±30s"),
                    ("0 – 9", "Jump to 0% – 90%"),
                    (", / .", "Frame back / forward (paused)"),
                    ("[ / ] / Backspace", "Speed ±0.25x / Reset 1.0x"),
                    ("S", "Skip Intro / Recap"),
                    ("N", "Next Episode"),
                ];
                let right_items: [(&str, &str); 9] = [
                    ("Up / Down", "Volume ±10%"),
                    ("M", "Mute / Unmute"),
                    ("A", "Cycle Audio Track"),
                    ("C", "Toggle Subtitles"),
                    ("Z / X", "Subtitle Sync ±0.5s"),
                    ("P", "Mini-Player"),
                    ("I", "Stream Stats"),
                    ("F / F11", "Fullscreen"),
                    ("? / Esc", "Shortcuts / Close"),
                ];

                ui.columns(2, |cols| {
                    cols[0].label(
                        egui::RichText::new("PLAYBACK & SEEK")
                            .font(font_bold(10.5))
                            .color(Palette::INK_MUTED)
                            .extra_letter_spacing(1.4),
                    );
                    cols[0].add_space(8.0);
                    for (keys, desc) in left_items {
                        shortcut_row(&mut cols[0], keys, desc);
                        cols[0].add_space(6.0);
                    }

                    cols[1].label(
                        egui::RichText::new("AUDIO, SUBTITLES & VIEW")
                            .font(font_bold(10.5))
                            .color(Palette::INK_MUTED)
                            .extra_letter_spacing(1.4),
                    );
                    cols[1].add_space(8.0);
                    for (keys, desc) in right_items {
                        shortcut_row(&mut cols[1], keys, desc);
                        cols[1].add_space(6.0);
                    }
                });
            });
        });

    should_close
}

fn shortcut_row(ui: &mut egui::Ui, keys: &str, desc: &str) {
    ui.horizontal(|ui| {
        let g = ui
            .painter()
            .layout_no_wrap(keys.to_owned(), font_bold(11.0), Palette::INK);
        let pill_sz = Vec2::new(g.size().x + 14.0, 24.0);
        let (k_rect, _) = ui.allocate_exact_size(pill_sz, egui::Sense::hover());
        ui.painter().rect_filled(
            k_rect,
            CornerRadius::same(Radius::BADGE),
            Color32::from_rgba_unmultiplied(255, 255, 255, 22),
        );
        ui.painter().rect_stroke(
            k_rect,
            CornerRadius::same(Radius::BADGE),
            Stroke::new(1.0_f32, Palette::BORDER),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .galley(k_rect.center() - g.size() * 0.5, g, Palette::INK);
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(desc)
                .font(font_regular(12.5))
                .color(Palette::INK_SECONDARY),
        );
    });
}

fn osd_toggle_icon_btn(
    ui: &mut egui::Ui,
    salt: &str,
    icon: Icon,
    active: bool,
    osd_alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let size = Vec2::splat(36.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let bg = if active {
        with_alpha(Palette::INK, osd_alpha)
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(255, 255, 255, (20.0 * osd_alpha) as u8),
            Color32::from_rgba_unmultiplied(255, 255, 255, (44.0 * osd_alpha) as u8),
            hover_e,
        )
    };
    let fg = with_alpha(if active { Color32::BLACK } else { Palette::INK }, osd_alpha);
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(Radius::PILL), bg);
    paint_icon(
        painter,
        Rect::from_center_size(draw_rect.center(), Vec2::splat(16.0 * scale)),
        icon,
        fg,
    );
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn sync_nudge_btn(ui: &mut egui::Ui, salt: &str, label: &str, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font_bold(11.5), Palette::INK);
    let sz = Vec2::new((g.size().x + 14.0).max(44.0), 26.0);
    let (rect, resp) = ui.allocate_exact_size(sz, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * press_e));
    let bg = lerp_color(
        Color32::from_rgba_unmultiplied(255, 255, 255, 16),
        Color32::from_rgba_unmultiplied(255, 255, 255, 36),
        hover_e,
    );
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(Radius::BADGE), bg);
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same(Radius::BADGE),
        Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e)),
        egui::StrokeKind::Inside,
    );
    painter.galley(draw_rect.center() - g.size() * 0.5, g, Palette::INK);
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use velvet_core::intro::SegmentSource;
    use velvet_core::models::DebridProvider;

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

    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        ctx
    }

    fn test_episode() -> EpisodeItem {
        EpisodeItem {
            episode_number: 2,
            season_number: 1,
            name: "The Kingsroad".to_owned(),
            overview: String::new(),
            still_url: None,
            air_date: None,
            runtime: Some(56),
            rating: 8.6,
        }
    }

    fn test_source(hash: &str, multi: bool, dub_langs: Vec<&str>) -> StreamSource {
        StreamSource {
            id: hash.to_owned(),
            info_hash: hash.to_owned(),
            title: "Show S01E01 1080p MULTI".to_owned(),
            provider: "Torrentio".to_owned(),
            quality: "1080p".to_owned(),
            seeders: 48,
            is_multi_audio: multi,
            dub_langs: dub_langs.into_iter().map(str::to_owned).collect(),
            release_group: Some("FraMeSToR".to_owned()),
            ..StreamSource::default()
        }
    }

    #[test]
    fn osd_seek_buttons_render_active_step_n_and_speed_badge() {
        let ctx = test_ctx();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            ..egui::RawInput::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_osd_seek_buttons(ui, 15, 1.0, 0.016);
                let lbl = format_speed_badge(1.25).expect("1.25x badge");
                let _ = osd_speed_badge(ui, &lbl, 1.0, 0.016);
            });
        });
        let texts = collect_text(&out.shapes);
        assert_eq!(texts.iter().filter(|t| t.as_str() == "15").count(), 2);
        assert!(texts.iter().any(|t| t == "1.25x"));
        assert!(format_speed_badge(1.0).is_none());
    }

    #[test]
    fn shortcuts_overlay_renders_zero_ms_cheatsheet_with_active_step() {
        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        // Complete initial egui::Area sizing pass
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                predicted_dt: 0.0,
                ..egui::RawInput::default()
            },
            |ctx| {
                let _ = render_shortcuts_overlay(ctx, full, 30);
            },
        );
        // Very next frame with dt = 0.0 (0 ms animation) renders full cheatsheet immediately
        let raw = egui::RawInput {
            screen_rect: Some(full),
            predicted_dt: 0.0,
            ..egui::RawInput::default()
        };
        let mut closed = false;
        let out = ctx.run(raw, |ctx| {
            closed = render_shortcuts_overlay(ctx, full, 30);
        });
        assert!(!closed);
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Keyboard Shortcuts"));
        assert!(texts.iter().any(|t| t == "Seek ±30s"));
        assert!(texts.iter().any(|t| t == "Skip Intro / Recap"));
        assert!(texts.iter().any(|t| t == "Mini-Player"));
        assert!(texts.iter().any(|t| t == "Stream Stats"));
    }

    #[test]
    fn skip_intro_pill_detects_active_segment_and_renders_with_reduced_motion_guard() {
        let segs = vec![
            MediaSegment {
                kind: SegmentKind::Recap,
                start_ms: 5_000,
                end_ms: 30_000,
                source: SegmentSource::Chapters,
            },
            MediaSegment {
                kind: SegmentKind::Intro,
                start_ms: 60_000,
                end_ms: 145_000,
                source: SegmentSource::TheIntroDb,
            },
        ];
        let active = active_skip_segment(&segs, 90.0, 2400.0).expect("active intro");
        assert_eq!(active.kind, SegmentKind::Intro);
        assert!(active_skip_segment(&segs, 200.0, 2400.0).is_none());

        let ctx = test_ctx();
        crate::motion::set_reduced_motion(&ctx, true);
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let mut out_shapes = Vec::new();
        for _ in 0..4 {
            let raw = egui::RawInput {
                screen_rect: Some(full),
                predicted_dt: 0.05,
                ..egui::RawInput::default()
            };
            let out = ctx.run(raw, |ctx| {
                let _ = render_skip_intro_pill(ctx, full, Some(active), 0.0, 0.05);
            });
            out_shapes = out.shapes;
        }
        let texts = collect_text(&out_shapes);
        assert!(texts.iter().any(|t| t == "Skip Intro"));
        assert!(texts.iter().any(|t| t == "S"));
    }

    #[test]
    fn next_episode_card_renders_countdown_ring_and_m3_rating_pills_and_handles_clicks() {
        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let ep = test_episode();

        let mut last_out = None;
        for _ in 0..5 {
            let raw = egui::RawInput {
                screen_rect: Some(full),
                predicted_dt: 0.05,
                ..egui::RawInput::default()
            };
            last_out = Some(ctx.run(raw, |ctx| {
                let _ = render_next_episode_card(ctx, full, &ep, 3.6, Some(UserRating::Like), 0.05);
            }));
        }
        let out = last_out.expect("frame output");
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "4"));
        assert!(texts.iter().any(|t| t.contains("S1:E2")));
        assert!(texts.iter().any(|t| t == "Play Now (N)"));
        assert!(texts.iter().any(|t| t == "Cancel"));
        assert!(texts.iter().any(|t| t == "Not for me"));
        assert!(texts.iter().any(|t| t == "I like this"));
        assert!(texts.iter().any(|t| t == "Love this!"));

        // Verify clicking "Love this!" emits SetRating(Some(UserRating::Love))
        let mut love_pos = None;
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.job.text == "Love this!"
            {
                love_pos = Some(t.pos + t.galley.size() * 0.5);
            }
        }
        let pos = love_pos.expect("Love this! label position");
        for pressed in [true, false] {
            let mut raw = egui::RawInput {
                screen_rect: Some(full),
                predicted_dt: 0.05,
                ..egui::RawInput::default()
            };
            raw.events.push(egui::Event::PointerMoved(pos));
            raw.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            let mut got = None;
            let _ = ctx.run(raw, |ctx| {
                got = render_next_episode_card(ctx, full, &ep, 3.5, Some(UserRating::Like), 0.05);
            });
            if !pressed {
                assert_eq!(got, Some(NextEpCardAction::SetRating(Some(UserRating::Love))));
            }
        }
    }

    #[test]
    fn dubbed_releases_list_filters_multi_dub_and_returns_clicked_source() {
        let plain = test_source("hash_plain", false, vec![]);
        let multi_fr = test_source("hash_fr", true, vec!["fr", "es"]);
        let dual_jp = test_source("hash_jp", false, vec!["jp"]);
        let all = [plain, multi_fr, dual_jp];
        let dubbed = filter_dubbed_releases(&all);
        assert_eq!(dubbed.len(), 2);

        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0));
        let raw = egui::RawInput {
            screen_rect: Some(full),
            ..egui::RawInput::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_dubbed_releases_list(ui, &dubbed, "hash_plain", 260.0, 0.016);
            });
        });
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t.contains("MULTI/FR/ES")));
        assert!(texts.iter().any(|t| t.contains("JP")));

        let mut target_pos = None;
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.job.text.contains("MULTI/FR/ES")
            {
                target_pos = Some(t.pos + t.galley.size() * 0.5);
            }
        }
        let pos = target_pos.expect("MULTI row position");
        let mut swapped = None;
        for pressed in [true, false] {
            let mut raw = egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            };
            raw.events.push(egui::Event::PointerMoved(pos));
            raw.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    swapped = render_dubbed_releases_list(ui, &dubbed, "hash_plain", 260.0, 0.016);
                });
            });
        }
        assert_eq!(swapped.expect("clicked source").info_hash, "hash_fr");
    }

    #[test]
    fn stream_stats_shows_ladder_blocked_tiers_and_debrid_zero_cache_notice() {
        let mut ladder = QualityLadderState::new_for_test(
            true,
            Some(25.0),
            true,
            vec![QualityTier::Hd720, QualityTier::Fhd1080, QualityTier::Uhd4k],
            Instant::now(),
        );
        ladder.blocked_tiers.insert(QualityTier::Uhd4k);
        let mut src = test_source("hash_rd", false, vec![]);
        src.quality = "4K".to_owned();
        src.is_debrid_cached = true;
        src.debrid_provider = Some(DebridProvider::RealDebrid);
        src.filename = Some("Dune.Part.Two.2160p.mkv".to_owned());
        let snap = PlaybackSnapshot {
            time_pos: 120.0,
            duration: 3600.0,
            cache_end: 180.0,
            ..PlaybackSnapshot::default()
        };

        let ctx = test_ctx();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0))),
            ..egui::RawInput::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_stream_stats_content(
                    ui,
                    &ladder,
                    &src,
                    None,
                    None,
                    false,
                    None,
                    &snap,
                    true,
                    320.0,
                );
            });
        });
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Debrid Cached · Real-Debrid"));
        assert!(texts.iter().any(|t| t.contains("Zero-disk-cache")));
        assert!(texts.iter().any(|t| t.contains("Auto (Debrid)")));
        assert!(texts.iter().any(|t| t == "4K"));
        assert!(texts.iter().any(|t| t.contains("Dune.Part.Two.2160p.mkv")));
    }
}