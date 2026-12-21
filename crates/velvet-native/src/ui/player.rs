use std::collections::{HashMap, HashSet};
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
enum QualityPopoverAction {
    SelectQuality(PreferredQuality),
    OpenServerChooser,
    SwitchOnline,
}

#[derive(Debug, Clone)]
enum ServerChooserAction {
    Back,
    SetFilter(ServerSourceFilter),
    SelectSource(Box<StreamSource>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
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
    embedded_is_bitmap: bool,
}

use crate::app::{
    EngineEvent, PlayerDrawer, ServerSourceFilter, VelvetApp, available_quality_tiers,
    best_source_for_quality, quality_rank, scoped_sources_for_active,
};
use crate::icons::{Icon, draw_seek_icon, paint_icon};
use crate::images::cover_uv;
use crate::ladder::{QualityLadderState, QualityTier};
use crate::motion::{
    DurationToken, animate_exp_bool, ease_out_quint, exp_decay, is_reduced_motion, progress,
};
use crate::mpv_gl::{
    MediaTrack, PlaybackSnapshot, dedup_audio_tracks, dedup_sub_tracks, normalize_sub_lang,
    pick_initial_audio_track,
};
use crate::storage::PreferredQuality;
use crate::theme::{
    Palette, Radius, font_bold, font_regular, format_time, glass_dropdown_frame,
    glass_dropdown_open_t, glass_dropdown_snap_closed, lerp_color, measure_badge, paint_badge, paint_elevation_shadow,
    paint_focus_ring, paint_glass_dropdown_row, paint_glass_dropdown_trigger,
    paint_vertical_gradient, surface_card_color, surface_elevated_color, surface_scrim_color,
    truncate_chars, with_alpha,
};

const OSD_MARGIN: f32 = 36.0;
const OSD_BOTTOM_H: f32 = 138.0;
const OSD_SCRUB_TOP_INSET: f32 = 26.0;
const OVERLAY_RIGHT_INSET: f32 = 48.0;
const OVERLAY_BOTTOM_BASE: f32 = 136.0;
const OVERLAY_OSD_CLEARANCE: f32 = 28.0;
const SKIP_ABOVE_UP_NEXT_LIFT: f32 = 124.0;
const FROSTED_GLASS_REST_RGBA: (u8, u8, u8, u8) = (32, 32, 38, 148);
const FROSTED_GLASS_HOVER_RGBA: (u8, u8, u8, u8) = (48, 48, 56, 176);
const SKIP_INTRO_REST_RGBA: (u8, u8, u8, u8) = FROSTED_GLASS_REST_RGBA;
const SKIP_INTRO_HOVER_RGBA: (u8, u8, u8, u8) = FROSTED_GLASS_HOVER_RGBA;
const UP_NEXT_CANCEL_REST_RGBA: (u8, u8, u8, u8) = FROSTED_GLASS_REST_RGBA;
const UP_NEXT_CANCEL_HOVER_RGBA: (u8, u8, u8, u8) = FROSTED_GLASS_HOVER_RGBA;

/// Bottom inset for floating right-bottom player overlays (`Skip Intro`, `Up Next`).
/// Sits at `136px` when OSD is hidden and smoothly lifts to `OSD_BOTTOM_H + 28px` (`166px`)
/// when the OSD bar is open so overlays never overlap the scrubber or bottom bar.
#[inline]
pub(crate) fn player_overlay_bottom_offset(osd_alpha: f32) -> f32 {
    let osd_open_offset = OSD_BOTTOM_H + OVERLAY_OSD_CLEARANCE;
    OVERLAY_BOTTOM_BASE + (osd_open_offset - OVERLAY_BOTTOM_BASE) * osd_alpha.clamp(0.0, 1.0)
}

fn player_live_accent(ctx: &egui::Context) -> Color32 {
    ctx.data(|d| d.get_temp::<Color32>(egui::Id::new("velvet_live_accent")))
        .unwrap_or(Color32::WHITE)
}

/// Subtle sRGB-linear translucent white glass fill without egui's `from_rgba_unmultiplied`
/// gamma boost (which turns low alpha like 16–36 into bright grey on dark cinema surfaces).
#[inline]
fn cinema_white_glass(alpha: u8) -> Color32 {
    Color32::from_rgba_premultiplied(alpha, alpha, alpha, alpha)
}

/// Cinema-grade minimal buffering indicator (Apple TV+ / Infuse / Netflix):
/// ultra-faint 2.2px track + smoothly rotating tapered white arc with eased sweep length.
fn paint_cinema_buffering_spinner(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    stroke_w: f32,
    alpha: f32,
    time_secs: f64,
) {
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.005 {
        return;
    }
    // Ultra-faint circular track (nearly invisible)
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(
            stroke_w,
            Color32::from_rgba_unmultiplied(255, 255, 255, (22.0 * alpha).round() as u8),
        ),
    );

    let t = time_secs as f32;
    let base_angle = (t * 1.12) * std::f32::consts::TAU;
    let breathe = 0.5 - 0.5 * (t * 2.0).cos();
    let sweep = (0.42 + 0.56 * breathe) * std::f32::consts::PI;

    let segs: usize = 28;
    let mut prev = Pos2::new(
        center.x + radius * base_angle.cos(),
        center.y + radius * base_angle.sin(),
    );
    for i in 1..=segs {
        let frac = i as f32 / segs as f32;
        let ang = base_angle + sweep * frac;
        let next = Pos2::new(center.x + radius * ang.cos(), center.y + radius * ang.sin());
        let seg_a = (225.0 * alpha * frac.powf(1.35)).round() as u8;
        if seg_a > 0 {
            let seg_w = stroke_w * (0.72 + 0.28 * frac);
            painter.line_segment(
                [prev, next],
                Stroke::new(seg_w, Color32::from_rgba_unmultiplied(255, 255, 255, seg_a)),
            );
        }
        prev = next;
    }
    // Crisp rounded leading cap
    painter.circle_filled(
        prev,
        stroke_w * 0.5,
        Color32::from_rgba_unmultiplied(255, 255, 255, (225.0 * alpha).round() as u8),
    );
}

pub fn render_player(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(&ctx);
    let live_accent = app.accent_color();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_live_accent"), live_accent));
    if let Some(pending_lang) =
        ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::new("velvet_pending_app_language")))
    {
        let normalized = crate::i18n::AppLanguage::from_code(&pending_lang)
            .code()
            .to_owned();
        if app.settings_page.harbor.app_language != normalized {
            app.settings_page.harbor.app_language = normalized;
        }
    }
    let lang = app.app_language().to_owned();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("velvet_live_app_language"), lang.clone()));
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
                        mpv_detail = %mpv.debug_stall_state(),
                        "Player freeze/buffering transition"
                    );
                }

                // Enforce per-title remembered audio choice first, then the title's Original
                // language (`ja` for Japanese, `ko` for Korean, `en` for English, etc.),
                // falling back to profile preference only if no original track exists.
                if p.needs_audio_apply && !snap.idle && !snap.audio_tracks.is_empty() {
                    let remembered = app.store.remembered_audio_lang(&p.item.media_type, p.item.id);
                    let tid = pick_initial_audio_track(
                        &snap.audio_tracks,
                        remembered.as_deref(),
                        p.original_language.as_deref(),
                    )
                    .or_else(|| {
                        if remembered.is_some() {
                            return None;
                        }
                        let has_orig = p.original_language.as_deref().is_some_and(|orig| {
                            dedup_audio_tracks(&snap.audio_tracks, Some(orig))
                                .iter()
                                .any(|o| {
                                    o.variant == crate::mpv_gl::AudioTrackVariant::Main
                                        && o.is_original
                                })
                        });
                        if has_orig {
                            return None;
                        }
                        let prof_pref = app
                            .store
                            .active_profile()
                            .map(|prof| prof.preferred_audio_lang.clone())
                            .filter(|l| {
                                let t = l.trim();
                                !t.is_empty() && !t.eq_ignore_ascii_case("Original")
                            });
                        prof_pref.as_deref().and_then(|pref| {
                            pick_initial_audio_track(&snap.audio_tracks, Some(pref), None)
                        })
                    });
                    if let Some(tid) = tid {
                        mpv.set_audio_track(tid);
                    }
                    p.needs_audio_apply = false;
                }

                // Enforce subtitle preference (Off by default, or carried cleanly across 4K quality switches).
                // Wait until libmpv has opened the stream (!buffering & audio tracks ready) so `sub-add` / `sid`
                // are never dropped during a stream swap, then verify selection in `snap.sub_tracks`.
                if p.needs_sub_apply
                    && !snap.idle
                    && !snap.buffering
                    && snap.duration > 1.0
                    && !snap.audio_tracks.is_empty()
                {
                    let embedded_first = app
                        .settings_page
                        .harbor
                        .subtitle_source_priority
                        .eq_ignore_ascii_case("embedded_first");
                    match p.preferred_sub_lang.as_deref() {
                        None => {
                            mpv.clear_subtitles();
                            p.native_sub_active = false;
                            p.sub_apply_attempts = 0;
                            p.needs_sub_apply = false;
                        }
                        Some(code) => {
                            let active_ext_id = p
                                .active_ext_sub_path
                                .as_ref()
                                .filter(|(_, c, path)| c == code && path.exists())
                                .map(|(id, _, _)| id.clone());
                            let deduped = dedup_sub_tracks(&snap.sub_tracks);
                            let preferred_emb = if embedded_first {
                                let mut matches: Vec<_> = deduped
                                    .iter()
                                    .filter(|o| o.canonical_code == code)
                                    .cloned()
                                    .collect();
                                matches.sort_by_key(|o| (o.is_bitmap, std::cmp::Reverse(o.best_score)));
                                matches.into_iter().next()
                            } else {
                                None
                            };
                            let bitmap_emb = if active_ext_id.is_none() {
                                deduped
                                    .iter()
                                    .find(|o| o.canonical_code == code && o.is_bitmap)
                                    .cloned()
                            } else {
                                None
                            };
                            let text_emb = if active_ext_id.is_none() {
                                deduped
                                    .iter()
                                    .find(|o| {
                                        o.canonical_code == code
                                            && !o.is_bitmap
                                            && o.best_score >= 400
                                    })
                                    .cloned()
                            } else {
                                None
                            };
                            let best_ext = p
                                .external_subs
                                .iter()
                                .filter(|s| s.lang_code == code)
                                .max_by_key(|s| (s.is_synced, s.score))
                                .cloned();

                            if let Some(emb) = preferred_emb {
                                let already_selected = snap
                                    .sub_tracks
                                    .iter()
                                    .any(|t| t.id == emb.best_track_id && t.selected);
                                p.native_sub_active = false;
                                p.native_sub_cues.clear();
                                p.active_ext_sub_path = None;
                                if already_selected {
                                    p.sub_apply_attempts = 0;
                                    p.needs_sub_apply = false;
                                } else {
                                    mpv.set_sub_track(Some(emb.best_track_id));
                                    mpv.set_sub_delay(p.sub_delay_secs);
                                    p.sub_apply_attempts = p.sub_apply_attempts.saturating_add(1);
                                    if p.sub_apply_attempts >= 8 {
                                        p.needs_sub_apply = false;
                                    }
                                }
                            } else if let Some(emb) = bitmap_emb {
                                let already_selected = snap
                                    .sub_tracks
                                    .iter()
                                    .any(|t| t.id == emb.best_track_id && t.selected);
                                p.native_sub_active = false;
                                if already_selected {
                                    p.sub_apply_attempts = 0;
                                    p.needs_sub_apply = false;
                                } else {
                                    mpv.set_sub_track(Some(emb.best_track_id));
                                    mpv.set_sub_delay(0.0);
                                    p.sub_delay_secs = 0.0;
                                    p.sub_apply_attempts = p.sub_apply_attempts.saturating_add(1);
                                    if p.sub_apply_attempts >= 8 {
                                        p.needs_sub_apply = false;
                                    }
                                }
                            } else if let Some((_, ext_code, ext_path)) =
                                p.active_ext_sub_path.as_ref()
                                && ext_code == code
                                && ext_path.exists()
                            {
                                if !p.native_sub_cues.is_empty() {
                                    mpv.clear_subtitles();
                                    p.native_sub_active = true;
                                    p.sub_apply_attempts = 0;
                                    p.needs_sub_apply = false;
                                } else if let Ok(raw) = std::fs::read_to_string(ext_path) {
                                    let cues = velvet_core::subtitles::parse_subtitle_cues(&raw);
                                    if !cues.is_empty() {
                                        mpv.clear_subtitles();
                                        p.native_sub_cues = cues;
                                        p.native_sub_active = true;
                                        p.sub_apply_attempts = 0;
                                        p.needs_sub_apply = false;
                                    }
                                }
                                if p.needs_sub_apply {
                                    let ext_selected = p.sub_apply_attempts > 0
                                        && snap.sub_tracks.iter().any(|t| t.selected);
                                    if ext_selected {
                                        p.sub_apply_attempts = 0;
                                        p.needs_sub_apply = false;
                                    } else {
                                        if p.sub_apply_attempts == 0 || p.sub_apply_attempts % 2 == 1
                                        {
                                            mpv.add_external_sub(&ext_path.to_string_lossy());
                                            mpv.set_sub_delay(p.sub_delay_secs);
                                        }
                                        p.sub_apply_attempts =
                                            p.sub_apply_attempts.saturating_add(1);
                                        if p.sub_apply_attempts >= 8 {
                                            p.needs_sub_apply = false;
                                        }
                                    }
                                }
                            } else if let Some(ext) = best_ext {
                                act_auto_ext_sub = Some(ext);
                                p.needs_sub_apply = false;
                            } else if !p.searching_community_subs && p.downloading_sub_lang.is_none()
                            {
                                if let Some(emb) = text_emb {
                                    let already_selected = snap
                                        .sub_tracks
                                        .iter()
                                        .any(|t| t.id == emb.best_track_id && t.selected);
                                    p.native_sub_active = false;
                                    if already_selected {
                                        p.sub_apply_attempts = 0;
                                        p.needs_sub_apply = false;
                                    } else {
                                        mpv.set_sub_track(Some(emb.best_track_id));
                                        mpv.set_sub_delay(0.0);
                                        p.sub_delay_secs = 0.0;
                                        p.sub_apply_attempts =
                                            p.sub_apply_attempts.saturating_add(1);
                                        if p.sub_apply_attempts >= 8 {
                                            p.needs_sub_apply = false;
                                        }
                                    }
                                } else {
                                    p.sub_apply_attempts = p.sub_apply_attempts.saturating_add(1);
                                    if p.sub_apply_attempts >= 4 {
                                        p.needs_sub_apply = false;
                                    }
                                }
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

        // Poll active stream + background preload torrent stats every 1s (skip direct HTTP/CDN streams)
        if p.last_stats_poll.elapsed() >= Duration::from_secs(1) {
            p.last_stats_poll = Instant::now();
            if let Some(engine) = app.engine.clone() {
                if !p.active_source.is_http_cdn
                    && let Some(info) = p.stream_info.as_ref()
                {
                    let hash = info.info_hash.clone();
                    let tx = app.tx.clone();
                    let eng = engine.clone();
                    app.runtime.spawn(async move {
                        if let Some(stats) = eng.get_stream_stats(&hash).await {
                            let _ = tx.send(EngineEvent::StreamStats(stats));
                        }
                    });
                }
                if p.preload_started
                    && p.ladder.is_auto
                    && !p.ladder.manual_override
                    && let Some(target) = p.auto_upgrade_target.as_ref()
                    && !target.is_http_cdn
                {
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

        #[cfg(target_os = "android")]
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()));
        #[cfg(not(target_os = "android"))]
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        #[cfg(target_os = "android")]
        if ctx.input(|i| i.pointer.any_pressed()) {
            p.last_mouse_move = Instant::now();
        }
        if pointer_pos != p.last_pointer_pos {
            p.last_pointer_pos = pointer_pos;
            p.last_mouse_move = Instant::now();
        }

        let in_controls_zone = pointer_pos
            .map(|pos| pos.y > full_rect.bottom() - 152.0 || pos.y < full_rect.top() + 92.0)
            .unwrap_or(false);

        let osd_hide_ms = u64::from(app.settings_page.harbor.osd_hide_delay_ms.clamp(500, 15000));
        #[cfg(target_os = "android")]
        let should_show_osd = {
            let osd_open_id = egui::Id::new("android_player_osd_open");
            let mut osd_open = ctx.data(|d| d.get_temp::<bool>(osd_open_id).unwrap_or(true));
            if osd_open
                && !p.snapshot.paused
                && p.drawer == PlayerDrawer::None
                && p.last_mouse_move.elapsed() >= Duration::from_millis(osd_hide_ms)
            {
                osd_open = false;
                ctx.data_mut(|d| d.insert_temp(osd_open_id, false));
            }
            osd_open
                || p.snapshot.buffering
                || p.snapshot.idle
                || p.drawer != PlayerDrawer::None
        };
        #[cfg(not(target_os = "android"))]
        let should_show_osd = p.snapshot.paused
            || p.snapshot.buffering
            || p.snapshot.idle
            || p.drawer != PlayerDrawer::None
            || in_controls_zone
            || p.last_mouse_move.elapsed() < Duration::from_millis(osd_hide_ms);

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

    // Adaptive repaint cadence to minimize CPU/GPU battery drain:
    // libmpv's update callback already wakes egui for each decoded video frame.
    let player_repaint_ms = if let Some(p) = app.player.as_ref() {
        let ui_active = p.osd_alpha > 0.01
            || p.buffer_alpha > 0.01
            || p.drawer != PlayerDrawer::None
            || p.resolving_streams;
        if p.snapshot.paused && !ui_active {
            1000
        } else if ui_active {
            80
        } else {
            250
        }
    } else {
        250
    };
    ctx.request_repaint_after(Duration::from_millis(player_repaint_ms));

    let seek_step_secs = app.store.seek_step_secs();
    let tiny_storage_mode = app.store.tiny_storage_mode();
    let sub_style = app.subtitle_render_style();
    let surface_theme = app.surface_theme_key().to_owned();
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::new("velvet_live_surface_theme"),
            surface_theme.clone(),
        )
    });
    let pop_elevated = surface_elevated_color(&surface_theme);
    let pop_card = surface_card_color(&surface_theme);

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
    let active_ext_sub_id = p_ro
        .active_ext_sub_path
        .as_ref()
        .map(|(id, _, _)| id.clone());
    let downloading_sub_lang = p_ro.downloading_sub_lang.clone();
    let tracks_advanced_open = p_ro.tracks_advanced_open;
    let sub_variants_open = p_ro.sub_variants_open;
    let sub_delay_secs = p_ro.sub_delay_secs;
    let audio_delay_secs = p_ro.audio_delay_secs;
    let ladder = p_ro.ladder.clone();
    let original_language = p_ro.original_language.clone();
    let intro_segments = p_ro.intro_segments.clone();
    let next_episode = p_ro.next_episode.clone();
    let next_ep_countdown = p_ro.next_ep_countdown;
    let next_ep_cancelled = p_ro.next_ep_cancelled;
    let show_shortcuts = p_ro.show_shortcuts;
    let native_sub_active = p_ro.native_sub_active;
    let native_sub_cues = if native_sub_active {
        p_ro.native_sub_cues.clone()
    } else {
        Vec::new()
    };
    let server_chooser_open = p_ro.server_chooser_open;
    let server_chooser_filter = p_ro.server_chooser_filter;
    let is_offline = p_ro.is_offline;

    // =========================================================================
    // 1. BUILT-IN FULL-WINDOW LIBMPV VIDEO SURFACE (ZERO SEPARATE WINDOW)
    // =========================================================================
    let painter = ui.painter_at(full_rect);
    painter.rect_filled(full_rect, 0.0, Color32::BLACK);

    if let Some(mpv) = &app.mpv {
        if !snapshot.idle && mpv.texture_id != egui::TextureId::User(0) {
            // Preserve the FBO's true aspect ratio inside `full_rect` so portrait screens
            // or orientation transitions never stretch the video vertically.
            let (fw, fh) = mpv.fbo_size;
            let video_rect = if fw > 0 && fh > 0 && full_rect.width() > 1.0 && full_rect.height() > 1.0 {
                let fbo_aspect = fw as f32 / fh as f32;
                let dst_aspect = full_rect.width() / full_rect.height();
                if (fbo_aspect - dst_aspect).abs() > 0.015 {
                    let (w, h) = if fbo_aspect > dst_aspect {
                        (full_rect.width(), full_rect.width() / fbo_aspect)
                    } else {
                        (full_rect.height() * fbo_aspect, full_rect.height())
                    };
                    Rect::from_center_size(full_rect.center(), Vec2::new(w, h))
                } else {
                    full_rect
                }
            } else {
                full_rect
            };
            painter.image(
                mpv.texture_id,
                video_rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        } else if let Some(url) = item.backdrop_url.as_deref()
            && let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                let uv = cover_uv(size, full_rect.size());
                painter.image(tex, full_rect, uv, with_alpha(Color32::from_gray(82), alpha));
            }
    }

    if native_sub_active {
        let mut effective_sub_style = sub_style.clone();
        if osd_alpha > 0.01 {
            // Smoothly lift native subtitles above the bottom scrubber bar when OSD is visible.
            let osd_clear_margin = OSD_BOTTOM_H + 12.0;
            let lifted = effective_sub_style.bottom_margin.max(osd_clear_margin);
            effective_sub_style.bottom_margin +=
                (lifted - effective_sub_style.bottom_margin) * osd_alpha;
        }
        crate::subtitle_renderer::render_subtitle_overlay(
            &ctx,
            &painter,
            full_rect,
            &native_sub_cues,
            snapshot.time_pos,
            sub_delay_secs,
            &effective_sub_style,
        );
    } else if cfg!(target_os = "android")
        && let Some(mpv) = &app.mpv
        && let Some(text) = mpv.current_sub_text()
        && !text.trim().is_empty()
    {
        // On Android, render embedded text subtitle cues via the native egui overlay
        // so embedded ASS/SRT/WebVTT tracks display cleanly without fontconfig.
        let mut effective_sub_style = sub_style.clone();
        if osd_alpha > 0.01 {
            let osd_clear_margin = OSD_BOTTOM_H + 12.0;
            let lifted = effective_sub_style.bottom_margin.max(osd_clear_margin);
            effective_sub_style.bottom_margin +=
                (lifted - effective_sub_style.bottom_margin) * osd_alpha;
        }
        let live_cue = [velvet_core::subtitles::SubtitleCue {
            start_secs: 0.0,
            end_secs: f64::MAX,
            text,
        }];
        crate::subtitle_renderer::render_subtitle_overlay(
            &ctx,
            &painter,
            full_rect,
            &live_cue,
            0.0,
            0.0,
            &effective_sub_style,
        );
    }

    let server_sidebar_t = server_sidebar_open_t(&ctx, server_chooser_open, dt);
    if server_chooser_open || server_sidebar_t > 0.005 {
        let chooser_action = render_server_chooser_overlay(
            &ctx,
            full_rect,
            &item.title,
            episode.as_ref(),
            &available_sources,
            &active_source,
            server_chooser_filter,
            &surface_theme,
            server_chooser_open,
            server_sidebar_t,
            dt,
        );
        if server_chooser_open {
            if let Some(ext) = act_auto_ext_sub {
                app.select_external_subtitle(ext, &ctx);
            }
            if let Some(sc_act) = chooser_action {
                match sc_act {
                    ServerChooserAction::Back => {
                        if let Some(p) = app.player.as_mut() {
                            p.server_chooser_open = false;
                            p.last_mouse_move = Instant::now();
                        }
                        return;
                    }
                    ServerChooserAction::SetFilter(f) => {
                        if let Some(p) = app.player.as_mut() {
                            p.server_chooser_filter = f;
                        }
                        return;
                    }
                    ServerChooserAction::SelectSource(src) => {
                        if is_same_stream_source(&src, &active_source) {
                            if let Some(p) = app.player.as_mut() {
                                p.server_chooser_open = false;
                                p.last_mouse_move = Instant::now();
                            }
                        } else {
                            app.switch_server_source(*src, &ctx);
                        }
                        return;
                    }
                }
            }
            if let Some(resume_at) = act_fallback_ladder {
                app.fallback_ladder_tier(resume_at, &ctx);
            } else if let Some((target, preload)) = act_swap_preloaded {
                app.swap_to_preloaded_stream(target, preload, snapshot.time_pos);
            } else if let Some(target_tier) = act_start_upgrade {
                app.start_ladder_upgrade(target_tier, &ctx);
            }
            return;
        }
    }

    let center_rect = Rect::from_min_max(
        Pos2::new(full_rect.left(), full_rect.top() + 86.0),
        Pos2::new(full_rect.right(), full_rect.bottom() - 138.0),
    );
    let center_resp = ui.interact(
        center_rect,
        egui::Id::new("player_video_surface"),
        if cfg!(target_os = "android") {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        },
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
    let mut act_set_speed: Option<f64> = None;
    let mut act_toggle_tracks_advanced = false;
    let mut act_toggle_sub_variants = false;
    let mut act_pick_ext_audio = false;
    let mut act_audio_delay: Option<f64> = None;
    let mut act_skip_intro = false;
    let mut act_next_ep_action: Option<NextEpCardAction> = None;
    let mut act_toggle_mini_player = false;
    let mut act_toggle_shortcuts = false;
    let mut act_toggle_source_mode = false;
    let mut act_open_server_chooser = false;
    let mut act_switch_online = false;
    let mut quality_btn_rect: Option<Rect> = None;
    let mut tracks_btn_rect: Option<Rect> = None;
    let mut speed_btn_rect: Option<Rect> = None;
    let mut stats_btn_rect: Option<Rect> = None;

    #[cfg(target_os = "android")]
    let (android_bright_hud, android_vol_hud) = {
        let osd_press_id = egui::Id::new("android_osd_visible_at_press");
        let osd_open_id = egui::Id::new("android_player_osd_open");
        let gesture_id = egui::Id::new("android_player_vert_gesture");
        let bright_flash_id = egui::Id::new("android_player_bright_flash_at");
        let vol_flash_id = egui::Id::new("android_player_vol_flash_at");

        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.data_mut(|d| d.insert_temp(osd_press_id, osd_alpha >= 0.45));
        }

        // Left-half vertical swipe = Brightness; Right-half vertical swipe = Volume
        // Stored tuple: (is_left_brightness: bool, start_pos: Pos2, start_val: f32, active: bool)
        if center_resp.drag_started() {
            if let Some(p) = ctx.input(|i| i.pointer.press_origin().or_else(|| i.pointer.interact_pos())) {
                let is_left = p.x < full_rect.center().x;
                let start_val = if is_left {
                    crate::android_screen_brightness()
                } else if snapshot.muted {
                    0.0_f32
                } else {
                    snapshot.volume as f32
                };
                ctx.data_mut(|d| d.insert_temp(gesture_id, (is_left, p, start_val, false)));
            }
        }
        let mut active_bright_drag = false;
        let mut active_vol_drag = false;
        if center_resp.dragged() {
            if let Some((is_left, start_pos, start_val, mut active)) =
                ctx.data(|d| d.get_temp::<(bool, Pos2, f32, bool)>(gesture_id))
                && let Some(cur) = ctx.input(|i| i.pointer.latest_pos().or_else(|| i.pointer.interact_pos()))
            {
                let delta = cur - start_pos;
                if !active && delta.y.abs() > 10.0 && delta.y.abs() > delta.x.abs() * 1.15 {
                    active = true;
                    ctx.data_mut(|d| d.insert_temp(gesture_id, (is_left, start_pos, start_val, true)));
                }
                if active {
                    let span = (full_rect.height() * 0.62).max(160.0);
                    let frac_delta = -delta.y / span;
                    if is_left {
                        let next_b = (start_val + frac_delta).clamp(0.05, 1.0);
                        crate::set_android_screen_brightness(next_b);
                        ctx.data_mut(|d| d.insert_temp(bright_flash_id, Instant::now()));
                        active_bright_drag = true;
                    } else {
                        let next_v = (start_val + frac_delta * 100.0).clamp(0.0, 150.0);
                        act_set_vol = Some(next_v as f64);
                        ctx.data_mut(|d| d.insert_temp(vol_flash_id, Instant::now()));
                        active_vol_drag = true;
                    }
                    ctx.request_repaint();
                }
            }
        }
        if center_resp.drag_stopped() {
            ctx.data_mut(|d| d.remove::<(bool, Pos2, f32, bool)>(gesture_id));
        }

        // Tap empty screen: first tap brings out UI, tapping empty screen again hides UI (never pauses on bg tap)
        if center_resp.clicked() && !active_bright_drag && !active_vol_drag {
            let was_visible = ctx.data(|d| d.get_temp::<bool>(osd_press_id).unwrap_or(false));
            if drawer != PlayerDrawer::None {
                act_drawer = Some(PlayerDrawer::None);
            } else if was_visible {
                ctx.data_mut(|d| d.insert_temp(osd_open_id, false));
                if let Some(p) = app.player.as_mut() {
                    p.last_mouse_move = Instant::now() - Duration::from_secs(30);
                }
            } else {
                ctx.data_mut(|d| d.insert_temp(osd_open_id, true));
                if let Some(p) = app.player.as_mut() {
                    p.last_mouse_move = Instant::now();
                }
            }
            ctx.request_repaint();
        }

        let b_alpha = if active_bright_drag {
            1.0_f32
        } else if let Some(t) = ctx.data(|d| d.get_temp::<Instant>(bright_flash_id)) {
            let e = t.elapsed().as_secs_f32();
            if e < 1.2 {
                ctx.request_repaint();
                (1.0 - ((e - 0.8).max(0.0) / 0.4)).clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        let v_alpha = if active_vol_drag {
            1.0_f32
        } else if let Some(t) = ctx.data(|d| d.get_temp::<Instant>(vol_flash_id)) {
            let e = t.elapsed().as_secs_f32();
            if e < 1.2 {
                ctx.request_repaint();
                (1.0 - ((e - 0.8).max(0.0) / 0.4)).clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        (b_alpha, v_alpha)
    };
    #[cfg(not(target_os = "android"))]
    let (_android_bright_hud, _android_vol_hud) = (0.0_f32, 0.0_f32);
    #[cfg(not(target_os = "android"))]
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
            Color32::from_rgba_unmultiplied(pop_card.r(), pop_card.g(), pop_card.b(), 232),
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
                    egui::RichText::new(crate::i18n::tr(&lang, "player.playback_unavailable"))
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
        // Cinema-grade minimal buffering indicator (zero heavy ring, zero boxy container)
        paint_cinema_buffering_spinner(
            &painter,
            full_rect.center(),
            22.0_f32,
            2.2_f32,
            buffer_alpha,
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
                Color32::from_rgba_unmultiplied(
                    pop_elevated.r(),
                    pop_elevated.g(),
                    pop_elevated.b(),
                    (198.0 * alpha) as u8,
                ),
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
                Color32::from_rgba_unmultiplied(
                    pop_card.r(),
                    pop_card.g(),
                    pop_card.b(),
                    (232.0 * n_alpha) as u8,
                ),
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
        #[cfg(target_os = "android")]
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(top_content_rect), |ui| {
            // Image 5 Mobile Top Bar: Upper-left Info/Stats button, Top-center Title, Upper-right `×` close
            let row_rect = ui.max_rect();
            ui.horizontal_centered(|ui| {
                if !is_offline {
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
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close_resp =
                        osd_icon_btn(ui, "osd_back", Icon::Close, 42.0, osd_alpha, dt);
                    if close_resp.clicked() {
                        act_back = true;
                    }
                });
            });

            // Centered title + optional episode subtitle
            let title_color = with_alpha(Color32::WHITE, osd_alpha);
            let title_g = ui.painter().layout_no_wrap(item.title.clone(), font_bold(17.0), title_color);
            if let Some(ep) = episode.as_ref() {
                let sub_color = with_alpha(Palette::INK_SECONDARY, osd_alpha);
                let sub_g = ui.painter().layout_no_wrap(
                    format!("S{}:E{}  {}", ep.season_number, ep.episode_number, ep.name),
                    font_regular(12.0),
                    sub_color,
                );
                let total_h = title_g.size().y + 2.0 + sub_g.size().y;
                let top_y = row_rect.center().y - total_h * 0.5;
                ui.painter().galley(
                    Pos2::new(row_rect.center().x - title_g.size().x * 0.5, top_y),
                    title_g,
                    title_color,
                );
                ui.painter().galley(
                    Pos2::new(row_rect.center().x - sub_g.size().x * 0.5, top_y + total_h - sub_g.size().y),
                    sub_g,
                    sub_color,
                );
            } else {
                ui.painter().galley(
                    Pos2::new(
                        row_rect.center().x - title_g.size().x * 0.5,
                        row_rect.center().y - title_g.size().y * 0.5,
                    ),
                    title_g,
                    title_color,
                );
            }
        });
        #[cfg(not(target_os = "android"))]
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(top_content_rect), |ui| {
            ui.horizontal_centered(|ui| {
                let back_resp =
                    osd_icon_btn(ui, "osd_back", Icon::ArrowLeft, 42.0, osd_alpha, dt);
                if back_resp.clicked() {
                    act_back = true;
                }
                let back_rect = back_resp.rect;
                let text_x = back_rect.right() + 16.0;
                let center_y = back_rect.center().y;
                let text_clip = Rect::from_min_max(
                    Pos2::new(text_x, top_rect.top()),
                    Pos2::new(top_content_rect.right().max(text_x), top_rect.bottom()),
                );
                let tp = ui.painter().with_clip_rect(text_clip);
                let title_color = with_alpha(Palette::INK, osd_alpha);
                let title_g = tp.layout_no_wrap(item.title.clone(), font_bold(19.0), title_color);

                if let Some(ep) = episode.as_ref() {
                    let sub_color = with_alpha(Palette::INK_SECONDARY, osd_alpha);
                    let sub_g = tp.layout_no_wrap(
                        format!("S{}:E{}  {}", ep.season_number, ep.episode_number, ep.name),
                        font_regular(13.0),
                        sub_color,
                    );
                    let line_gap = 2.0_f32;
                    let total_h = title_g.size().y + line_gap + sub_g.size().y;
                    let block_top = center_y - total_h * 0.5;
                    let sub_y = block_top + title_g.size().y + line_gap;
                    tp.galley(Pos2::new(text_x, block_top), title_g, title_color);
                    tp.galley(Pos2::new(text_x, sub_y), sub_g, sub_color);
                } else {
                    let title_y = center_y - title_g.size().y * 0.5;
                    tp.galley(Pos2::new(text_x, title_y), title_g, title_color);
                }
            });
        });

        // Image 5 Mobile Center Transport Controls: `↺ 10`, large `⏸`/`▶`, `↻ 10`
        #[cfg(target_os = "android")]
        {
            let center_y = full_rect.center().y;
            let cx = full_rect.center().x;
            let side_offset = (full_rect.width() * 0.22).clamp(96.0, 170.0);

            let rew_rect = Rect::from_center_size(Pos2::new(cx - side_offset, center_y), Vec2::splat(58.0));
            let rew_resp = ui.interact(rew_rect, egui::Id::new("android_center_rew"), egui::Sense::click());
            let rew_prs = animate_exp_bool(&ctx, egui::Id::new("android_center_rew_p"), rew_resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
            let rew_sc = if reduced { 1.0 } else { 1.0 - 0.05 * rew_prs };
            paint_icon(
                &painter,
                Rect::from_center_size(rew_rect.center(), Vec2::splat(40.0 * rew_sc)),
                Icon::SeekBack,
                with_alpha(Color32::WHITE, osd_alpha),
            );
            painter.text(
                rew_rect.center() + Vec2::new(0.0, 2.0),
                egui::Align2::CENTER_CENTER,
                format!("{}", seek_step_secs),
                font_bold(12.0),
                with_alpha(Color32::WHITE, osd_alpha),
            );
            if rew_resp.clicked() {
                act_seek_rel = Some(-(seek_step_secs as f64));
            }

            let pp_rect = Rect::from_center_size(Pos2::new(cx, center_y), Vec2::splat(68.0));
            let pp_resp = ui.interact(pp_rect, egui::Id::new("android_center_pp"), egui::Sense::click());
            let pp_prs = animate_exp_bool(&ctx, egui::Id::new("android_center_pp_p"), pp_resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
            let pp_sc = if reduced { 1.0 } else { 1.0 - 0.05 * pp_prs };
            let pp_icon = if snapshot.paused { Icon::Play } else { Icon::Pause };
            paint_icon(
                &painter,
                Rect::from_center_size(pp_rect.center(), Vec2::splat(46.0 * pp_sc)),
                pp_icon,
                with_alpha(Color32::WHITE, osd_alpha),
            );
            if pp_resp.clicked() {
                act_toggle_pause = true;
            }

            let fwd_rect = Rect::from_center_size(Pos2::new(cx + side_offset, center_y), Vec2::splat(58.0));
            let fwd_resp = ui.interact(fwd_rect, egui::Id::new("android_center_fwd"), egui::Sense::click());
            let fwd_prs = animate_exp_bool(&ctx, egui::Id::new("android_center_fwd_p"), fwd_resp.is_pointer_button_down_on(), 28.0, 22.0, dt);
            let fwd_sc = if reduced { 1.0 } else { 1.0 - 0.05 * fwd_prs };
            paint_icon(
                &painter,
                Rect::from_center_size(fwd_rect.center(), Vec2::splat(40.0 * fwd_sc)),
                Icon::SeekForward,
                with_alpha(Color32::WHITE, osd_alpha),
            );
            painter.text(
                fwd_rect.center() + Vec2::new(0.0, 2.0),
                egui::Align2::CENTER_CENTER,
                format!("{}", seek_step_secs),
                font_bold(12.0),
                with_alpha(Color32::WHITE, osd_alpha),
            );
            if fwd_resp.clicked() {
                act_seek_rel = Some(seek_step_secs as f64);
            }
        }

        let bot_h = OSD_BOTTOM_H;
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
            Pos2::new(
                full_rect.left() + OSD_MARGIN,
                bot_rect.top() + OSD_SCRUB_TOP_INSET + bot_slide,
            ),
            Pos2::new(
                full_rect.right() - OSD_MARGIN - rem_w,
                bot_rect.top() + 56.0 + bot_slide,
            ),
        );
        painter.galley(
            Pos2::new(scrub_outer.right() + 14.0, scrub_outer.center().y - rem_g.size().y * 0.5),
            rem_g,
            Palette::INK_SECONDARY,
        );

        let scrub_hit = if cfg!(target_os = "android") {
            scrub_outer.expand2(Vec2::new(0.0, 10.0))
        } else {
            scrub_outer
        };
        let scrub_resp = ui.interact(
            scrub_hit,
            egui::Id::new("netflix_scrub_bar"),
            egui::Sense::click_and_drag(),
        );
        let scrub_hot = scrub_resp.hovered() || scrub_resp.dragged();

        let scrub_expand = if let Some(p) = app.player.as_mut() {
            p.scrub_spring.target = if scrub_hot { 1.0 } else { 0.0 };
            if p.scrub_spring.step_with_motion(dt, reduced) {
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
        if !is_offline {
            let cache_rect = Rect::from_min_max(
                bar_rect.min,
                Pos2::new(bar_rect.left() + bar_rect.width() * cache_frac, bar_rect.bottom()),
            );
            painter.rect_filled(
                cache_rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(255, 255, 255, (96.0 * osd_alpha) as u8),
            );
        }
        let accent = app.accent_color();
        let played_x = bar_rect.left() + bar_rect.width() * play_frac;
        let played_rect = Rect::from_min_max(bar_rect.min, Pos2::new(played_x, bar_rect.bottom()));
        painter.rect_filled(
            played_rect,
            CornerRadius::same(4),
            with_alpha(accent, osd_alpha),
        );

        if scrub_expand > 0.05 {
            painter.circle_filled(
                Pos2::new(played_x, bar_rect.center().y),
                6.5 * scrub_expand + 2.0,
                with_alpha(accent, osd_alpha),
            );
        }

        if let Some(pos) = scrub_resp.hover_pos().or_else(|| {
            if scrub_resp.clicked() || scrub_resp.dragged() {
                scrub_resp.interact_pointer_pos().or_else(|| {
                    ctx.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()))
                })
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
                    Color32::from_rgba_unmultiplied(
                        pop_card.r(),
                        pop_card.g(),
                        pop_card.b(),
                        (232.0 * tip_a) as u8,
                    ),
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
        #[cfg(target_os = "android")]
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ctrl_rect), |ui| {
            // Image 5 Mobile Bottom Row: centered `Speed (1x)`, `Audio & Subtitles`, `Video Quality`
            let sp_label = format!("Speed ({})", format_speed_pill_label(snapshot.speed));
            let tr_label = crate::i18n::tr(&lang, "player.audio_subtitles");
            let q_label = "Video Quality";
            let col_w = (ctrl_rect.width() / 3.0).max(96.0);
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;

                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, ctrl_rect.height()),
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| {
                        let sp_resp = osd_pill_btn(
                            ui,
                            "osd_speed",
                            Some(Icon::Speed),
                            &sp_label,
                            drawer == PlayerDrawer::Speed || (snapshot.speed - 1.0).abs() >= 0.01,
                            osd_alpha,
                            dt,
                        );
                        speed_btn_rect = Some(sp_resp.rect);
                        if sp_resp.clicked() {
                            act_drawer = Some(if drawer == PlayerDrawer::Speed {
                                PlayerDrawer::None
                            } else {
                                PlayerDrawer::Speed
                            });
                        }
                    },
                );

                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, ctrl_rect.height()),
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| {
                        let t_resp = osd_pill_btn(
                            ui,
                            "osd_tracks",
                            Some(Icon::Captions),
                            tr_label,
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
                    },
                );

                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, ctrl_rect.height()),
                    egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                    |ui| {
                        let q_resp = osd_pill_btn(
                            ui,
                            "osd_quality",
                            Some(Icon::Sliders),
                            q_label,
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
                    },
                );
            });
        });
        #[cfg(not(target_os = "android"))]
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
                if let Some(new_vol) = netflix_volume_slider(ui, cur_vol, accent, osd_alpha, dt) {
                    act_set_vol = Some(new_vol as f64);
                }
                ui.add_space(4.0);
                let vol_color = if cur_vol > 100.5 {
                    accent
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

                // Right side: Fullscreen, Mini-Player, Quality, Audio & Subtitles, Speed, Stats, Shortcuts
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

                    let q_label = if is_offline {
                        active_source.quality.clone()
                    } else if selected_quality == PreferredQuality::Auto {
                        let auto_prefix = crate::i18n::tr(&lang, "player.auto_prefix");
                        if let Some(up) = auto_upgrade_target.as_ref().filter(|_| preload_started) {
                            format!("{auto_prefix}{} -> {}", active_source.quality, up.quality)
                        } else {
                            format!("{auto_prefix}{}", active_source.quality)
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
                        crate::i18n::tr(&lang, "player.audio_subtitles"),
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
                    let sp_label = format_speed_pill_label(snapshot.speed);
                    let sp_resp = osd_pill_btn(
                        ui,
                        "osd_speed",
                        Some(Icon::Speed),
                        &sp_label,
                        drawer == PlayerDrawer::Speed || (snapshot.speed - 1.0).abs() >= 0.01,
                        osd_alpha,
                        dt,
                    );
                    speed_btn_rect = Some(sp_resp.rect);
                    if sp_resp.clicked() {
                        act_drawer = Some(if drawer == PlayerDrawer::Speed {
                            PlayerDrawer::None
                        } else {
                            PlayerDrawer::Speed
                        });
                    }

                    if !is_offline {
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

                    if is_offline {
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(crate::i18n::tr(&lang, "player.offline_badge"))
                                .font(font_regular(12.5))
                                .color(with_alpha(Palette::INK_SECONDARY, osd_alpha)),
                        );
                    } else {
                        let has_cdn = available_sources
                            .iter()
                            .any(|s| s.is_http_cdn && s.direct_url.is_some());
                        let has_p2p = available_sources.iter().any(|s| !s.is_http_cdn);
                        if has_cdn || has_p2p {
                            ui.add_space(4.0);
                            let mode_label = if active_source.is_http_cdn {
                                "CDN"
                            } else {
                                "P2P"
                            };
                            let mode_tip = if active_source.is_http_cdn {
                                if has_p2p {
                                    crate::i18n::tr(&lang, "player.switch_to_p2p")
                                } else {
                                    crate::i18n::tr(&lang, "player.only_cdn_available")
                                }
                            } else if has_cdn {
                                crate::i18n::tr(&lang, "player.switch_to_cdn")
                            } else {
                                crate::i18n::tr(&lang, "player.only_p2p_available")
                            };
                            let mode_resp = osd_pill_btn(
                                ui,
                                "osd_source_mode",
                                None,
                                mode_label,
                                false,
                                osd_alpha,
                                dt,
                            )
                            .on_hover_text(mode_tip);
                            if mode_resp.clicked() {
                                act_toggle_source_mode = true;
                            }
                        }
                    }
                });
            });
        });
    }

    #[cfg(target_os = "android")]
    {
        // Image 5 Left Vertical Brightness Bar (always visible with OSD or during left-half swipe)
        if android_bright_hud > 0.01 {
            let a = android_bright_hud;
            let bar_h = (full_rect.height() * 0.36).clamp(110.0, 190.0);
            let bar_x = full_rect.left() + 34.0;
            let bar_cy = full_rect.center().y;
            let track_top = bar_cy - bar_h * 0.5 + 14.0;
            let track_bot = bar_cy + bar_h * 0.5 + 14.0;
            let track_h = (track_bot - track_top).max(60.0);
            let b_frac = crate::android_screen_brightness().clamp(0.05, 1.0);

            // Sun icon above vertical bar
            let sun_rect = Rect::from_center_size(Pos2::new(bar_x, track_top - 22.0), Vec2::splat(20.0));
            paint_icon(&painter, sun_rect, Icon::Sun, with_alpha(Color32::WHITE, a * 0.95));

            // Background vertical track
            let track_rect = Rect::from_min_max(
                Pos2::new(bar_x - 2.0, track_top),
                Pos2::new(bar_x + 2.0, track_bot),
            );
            painter.rect_filled(
                track_rect,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(255, 255, 255, (72.0 * a) as u8),
            );
            // Filled portion from bottom up
            let fill_top = track_bot - track_h * b_frac;
            let fill_rect = Rect::from_min_max(
                Pos2::new(bar_x - 2.0, fill_top),
                Pos2::new(bar_x + 2.0, track_bot),
            );
            painter.rect_filled(
                fill_rect,
                CornerRadius::same(2),
                with_alpha(Color32::WHITE, a),
            );
            // Thumb dot
            painter.circle_filled(Pos2::new(bar_x, fill_top), 5.5, with_alpha(Color32::WHITE, a));
        }

        // Right Vertical Volume Bar (visible during right-half vertical swipe)
        if android_vol_hud > 0.01 {
            let a = android_vol_hud;
            let bar_h = (full_rect.height() * 0.36).clamp(110.0, 190.0);
            let bar_x = full_rect.right() - 34.0;
            let bar_cy = full_rect.center().y;
            let track_top = bar_cy - bar_h * 0.5 + 14.0;
            let track_bot = bar_cy + bar_h * 0.5 + 14.0;
            let track_h = (track_bot - track_top).max(60.0);
            let cur_vol = if snapshot.muted { 0.0_f32 } else { snapshot.volume as f32 };
            let v_frac = (cur_vol / 150.0).clamp(0.0, 1.0);

            let v_icon = if cur_vol < 1.0 { Icon::VolumeMute } else { Icon::VolumeHigh };
            let icon_rect = Rect::from_center_size(Pos2::new(bar_x, track_top - 22.0), Vec2::splat(20.0));
            paint_icon(&painter, icon_rect, v_icon, with_alpha(Color32::WHITE, a * 0.95));

            let track_rect = Rect::from_min_max(
                Pos2::new(bar_x - 2.0, track_top),
                Pos2::new(bar_x + 2.0, track_bot),
            );
            painter.rect_filled(
                track_rect,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(255, 255, 255, (72.0 * a) as u8),
            );
            let fill_top = track_bot - track_h * v_frac;
            let fill_rect = Rect::from_min_max(
                Pos2::new(bar_x - 2.0, fill_top),
                Pos2::new(bar_x + 2.0, track_bot),
            );
            painter.rect_filled(
                fill_rect,
                CornerRadius::same(2),
                with_alpha(app.accent_color(), a),
            );
            painter.circle_filled(Pos2::new(bar_x, fill_top), 5.5, with_alpha(Color32::WHITE, a));
        }
    }

    if let Some(p) = app.player.as_mut() {
        if quality_btn_rect.is_some() {
            p.quality_btn_rect = quality_btn_rect;
        }
        if tracks_btn_rect.is_some() {
            p.tracks_btn_rect = tracks_btn_rect;
        }
        if speed_btn_rect.is_some() {
            p.speed_btn_rect = speed_btn_rect;
        }
        if stats_btn_rect.is_some() {
            p.stats_btn_rect = stats_btn_rect;
        }
    }

    // =========================================================================
    // 4. ORIGIN-AWARE FLOATING NETFLIX POPOVERS (QUALITY / TRACKS / SPEED / STATS)
    // =========================================================================
    let active_pop = if drawer != PlayerDrawer::None {
        drawer
    } else {
        last_drawer
    };
    if drawer_val > 0.005 && active_pop != PlayerDrawer::None {
        let de = drawer_val;
        let quality_pool = scoped_sources_for_active(&available_sources, active_source.is_http_cdn);
        let tiers_for_size = available_quality_tiers(&quality_pool);
        let (base_w, base_h) = match active_pop {
            PlayerDrawer::Tracks => (
                584.0_f32,
                if tracks_advanced_open {
                    492.0_f32
                } else {
                    408.0_f32
                },
            ),
            PlayerDrawer::Speed => (244.0_f32, 322.0_f32),
            PlayerDrawer::Stats => (384.0_f32, 342.0_f32),
            PlayerDrawer::Quality | PlayerDrawer::None => {
                // Exact symmetric 18px top & bottom padding:
                // 36 (v-pad) + 70 (header + subtitle + spacing) + 36 (Auto)
                // + (if tiers > 0: 21 divider + n*36 rows + (n-1)*6 inter-row gaps)
                let tier_count = tiers_for_size.len();
                let tiers_h = if tier_count == 0 {
                    0.0
                } else {
                    21.0 + (tier_count as f32) * 36.0 + (tier_count.saturating_sub(1) as f32) * 6.0
                };
                let offline_h = if is_offline { 48.0 } else { 0.0 };
                (348.0_f32, (142.0 + tiers_h + offline_h).clamp(184.0, 420.0))
            }
        };
        let pop_w = base_w.min((full_rect.width() - 2.0 * OSD_MARGIN).max(240.0));
        let pop_h = base_h.min((full_rect.height() - 122.0 - 24.0).max(200.0));

        let trigger_rect = app.player.as_ref().and_then(|p| match active_pop {
            PlayerDrawer::Quality => p.quality_btn_rect,
            PlayerDrawer::Tracks => p.tracks_btn_rect,
            PlayerDrawer::Speed => p.speed_btn_rect,
            PlayerDrawer::Stats => p.stats_btn_rect,
            PlayerDrawer::None => None,
        });

        let anchor_right = trigger_rect
            .map(|r| r.right())
            .unwrap_or(full_rect.right() - OSD_MARGIN);
        // Sit cleanly above the scrub bar (scrub top is bottom - 112px)
        let scrub_clearance_y = full_rect.bottom() - 124.0;
        let anchor_bottom = trigger_rect
            .map(|r| (r.top() - 12.0).min(scrub_clearance_y))
            .unwrap_or(scrub_clearance_y);

        let pop_x = (anchor_right - pop_w)
            .clamp(full_rect.left() + OSD_MARGIN, full_rect.right() - pop_w - OSD_MARGIN);
        let y_shift = if reduced { 0.0 } else { (1.0 - de) * 8.0 };
        let pop_y = (anchor_bottom - pop_h + y_shift)
            .clamp(full_rect.top() + OSD_MARGIN, full_rect.bottom() - pop_h - OSD_MARGIN);
        let pop_rect = Rect::from_min_size(Pos2::new(pop_x, pop_y), Vec2::new(pop_w, pop_h));

        // Origin-aware visual shell scale (0.95 -> 1.0 from bottom-right trigger; 1.0 under reduced motion)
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
            .fade_in(false)
            .show(&ctx, |ui| {
                let p_paint = ui.painter();
                paint_elevation_shadow(p_paint, visual_rect, Radius::MODAL, de);
                p_paint.rect_filled(
                    visual_rect,
                    CornerRadius::same(Radius::MODAL),
                    Color32::from_rgba_unmultiplied(
                        pop_elevated.r(),
                        pop_elevated.g(),
                        pop_elevated.b(),
                        (238.0 * de).round() as u8,
                    ),
                );

                let inner_rect = pop_rect.shrink2(Vec2::new(20.0, 18.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                    ui.set_clip_rect(visual_rect.shrink(2.0));
                    ui.set_opacity(de);
                    ui.set_min_size(inner_rect.size());
                    ui.set_max_size(inner_rect.size());

                    match active_pop {
                        PlayerDrawer::Quality => {
                            let auto_up = auto_upgrade_target
                                .as_ref()
                                .filter(|_| preload_started)
                                .map(|s| s.quality.as_str());
                            if let Some(q_act) = render_quality_popover_body(
                                ui,
                                selected_quality,
                                &active_source.quality,
                                auto_up,
                                &tiers_for_size,
                                &lang,
                                dt,
                                is_offline,
                            ) {
                                match q_act {
                                    QualityPopoverAction::SelectQuality(new_q) => {
                                        if new_q != selected_quality {
                                            act_switch_quality = Some(new_q);
                                        }
                                        act_drawer = Some(PlayerDrawer::None);
                                    }
                                    QualityPopoverAction::OpenServerChooser => {
                                        act_open_server_chooser = true;
                                        act_drawer = Some(PlayerDrawer::None);
                                    }
                                    QualityPopoverAction::SwitchOnline => {
                                        act_switch_online = true;
                                        act_drawer = Some(PlayerDrawer::None);
                                    }
                                }
                            }
                        }
                        PlayerDrawer::Speed => {
                            if let Some(new_spd) =
                                render_speed_popover_body(ui, snapshot.speed, dt)
                            {
                                act_set_speed = Some(new_spd);
                                act_drawer = Some(PlayerDrawer::None);
                            }
                        }
                        PlayerDrawer::Tracks => {
                            let effective_country = app
                                .settings_page
                                .harbor
                                .country_override
                                .as_deref()
                                .or(app.detected_country_code.as_deref());
                            let allowed_sub_langs =
                                velvet_core::models::effective_subtitle_list_languages(
                                    app.settings_page.harbor.subtitle_list_languages.as_deref(),
                                    effective_country,
                                );
                            let tracks_out = render_tracks_popover_body_filtered(
                                ui,
                                &snapshot.audio_tracks,
                                &snapshot.sub_tracks,
                                &external_subs,
                                Some(&allowed_sub_langs),
                                original_language.as_deref(),
                                preferred_sub_lang.as_deref(),
                                active_ext_sub_id.as_deref(),
                                downloading_sub_lang.as_deref(),
                                tracks_advanced_open,
                                sub_variants_open,
                                audio_delay_secs,
                                sub_delay_secs,
                                inner_rect,
                                dt,
                            );
                            if let Some(aud) = tracks_out.audio_pick {
                                act_audio_track = Some(aud);
                            }
                            if let Some(sub) = tracks_out.sub_choice {
                                act_sub_choice = Some(sub);
                            }
                            if let Some(ad) = tracks_out.audio_delay {
                                act_audio_delay = Some(ad);
                            }
                            if let Some(sd) = tracks_out.sub_delay {
                                act_sub_delay = Some(sd);
                            }
                            if tracks_out.toggle_advanced {
                                act_toggle_tracks_advanced = true;
                            }
                            if tracks_out.toggle_sub_variants {
                                act_toggle_sub_variants = true;
                            }
                            if tracks_out.pick_ext_audio {
                                act_pick_ext_audio = true;
                            }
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
                                        &lang,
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
    let show_skip_btn = app.settings_page.harbor.show_skip_button;
    let auto_hide_skip_secs = app.settings_page.harbor.auto_hide_skip_secs;
    let raw_active_skip = if show_skip_btn && !snapshot.idle {
        active_skip_segment(&intro_segments, snapshot.time_pos, snapshot.duration)
    } else {
        None
    };
    let active_skip = if let Some(seg) = raw_active_skip {
        let mut visible = true;
        if let Some(p) = app.player.as_mut() {
            let shown_at = match p.skip_pill_shown_at {
                Some((start_ms, at)) if start_ms == seg.start_ms => at,
                _ => {
                    let now = Instant::now();
                    p.skip_pill_shown_at = Some((seg.start_ms, now));
                    now
                }
            };
            if auto_hide_skip_secs > 0
                && osd_alpha < 0.1
                && shown_at.elapsed() >= Duration::from_secs(u64::from(auto_hide_skip_secs))
            {
                visible = false;
            }
        }
        visible.then_some(seg)
    } else {
        if let Some(p) = app.player.as_mut() {
            p.skip_pill_shown_at = None;
        }
        None
    };
    let next_card_visible =
        next_ep_countdown.is_some() && !next_ep_cancelled && next_episode.is_some();
    let skip_bottom_lift = if next_card_visible {
        SKIP_ABOVE_UP_NEXT_LIFT
    } else {
        0.0
    };
    if render_skip_intro_pill(
        &ctx,
        full_rect,
        active_skip,
        skip_bottom_lift,
        osd_alpha,
        dt,
    ) {
        act_skip_intro = true;
    }

    if let Some(rem) = next_ep_countdown
        && !next_ep_cancelled
        && let Some(next_ep) = next_episode.as_ref()
        && let Some(act) = render_next_episode_card(&ctx, full_rect, next_ep, rem, osd_alpha, dt)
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
                if next_p {
                    Some(crate::i18n::tr(&lang, "player.paused").to_owned())
                } else {
                    None
                },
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
    if act_open_server_chooser
        && let Some(p) = app.player.as_mut()
    {
        p.server_chooser_open = true;
        p.drawer = PlayerDrawer::None;
        p.last_mouse_move = Instant::now();
    }
    if act_switch_online {
        app.switch_offline_to_online(&ctx);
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
    app.poll_smart_subtitle_fallback(&ctx);
    if let Some(sub_action) = act_sub_choice {
        if let Some(mpv) = &app.mpv {
            mpv.set_sub_delay(0.0);
        }
        if let Some(p) = app.player.as_mut() {
            p.sub_delay_secs = 0.0;
        }
        match sub_action {
            SubAction::Off => {
                app.disable_subtitles();
            }
            SubAction::External(ext) => {
                let cached_match = app.player.as_ref().and_then(|p| {
                    let (cached_id, _, cached_path) = p.active_ext_sub_path.as_ref()?;
                    (cached_id == &ext.id && cached_path.exists()).then(|| cached_path.clone())
                });
                if let Some(cached_path) = cached_match
                    && let Ok(raw) = std::fs::read_to_string(&cached_path)
                    && !velvet_core::subtitles::parse_subtitle_cues(&raw).is_empty()
                {
                    app.activate_native_subtitle_cues(ext.id, ext.lang_code, cached_path, &raw);
                } else {
                    app.store.settings.last_subtitle_lang = Some(ext.lang_code.clone());
                    app.store.save_settings();
                    app.select_external_subtitle(ext, &ctx);
                }
            }
            SubAction::Embedded(tid, lang_code) => {
                app.select_embedded_subtitle(tid, lang_code);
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
    if act_toggle_tracks_advanced
        && let Some(p) = app.player.as_mut()
    {
        p.tracks_advanced_open = !p.tracks_advanced_open;
    }
    if act_toggle_sub_variants
        && let Some(p) = app.player.as_mut()
    {
        p.sub_variants_open = !p.sub_variants_open;
    }
    if act_pick_ext_audio {
        app.pick_external_audio_file(&ctx);
    }
    if let Some(new_aud_delay) = act_audio_delay {
        app.set_audio_delay(new_aud_delay);
    }
    if let Some(new_speed) = act_set_speed {
        if let Some(mpv) = &app.mpv {
            mpv.set_speed(new_speed);
        }
        if let Some(p) = app.player.as_mut() {
            p.snapshot.speed = new_speed;
            p.notice = Some((
                format!(
                    "{}{}",
                    crate::i18n::tr(&lang, "player.speed_label"),
                    format_speed_pill_label(new_speed)
                ),
                Instant::now(),
            ));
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

    // Priority: Stall fallback > Seamless upgrade swap > Start next ladder preload > CDN/P2P mode switch > Manual quality switch
    if let Some(resume_at) = act_fallback_ladder {
        app.fallback_ladder_tier(resume_at, &ctx);
    } else if let Some((target, preload)) = act_swap_preloaded {
        let cur_pos = app
            .player
            .as_ref()
            .map(|p| p.snapshot.time_pos.max(p.last_valid_time_pos))
            .unwrap_or(snapshot.time_pos);
        app.swap_to_preloaded_stream(target, preload, cur_pos);
    } else if let Some(target_tier) = act_start_upgrade {
        app.start_ladder_upgrade(target_tier, &ctx);
    } else if act_toggle_source_mode {
        let cur_pos = app
            .player
            .as_ref()
            .map(|p| p.snapshot.time_pos.max(p.last_valid_time_pos))
            .unwrap_or(snapshot.time_pos);
        let resume_at = (cur_pos > 2.0).then_some(cur_pos);
        app.switch_source_mode(!active_source.is_http_cdn, resume_at, &ctx);
    } else if let Some(new_q) = act_switch_quality {
        let cur_pos = app
            .player
            .as_ref()
            .map(|p| p.snapshot.time_pos.max(p.last_valid_time_pos))
            .unwrap_or(snapshot.time_pos);
        let resume_at = if cur_pos > 2.0 {
            Some(cur_pos)
        } else {
            None
        };
        let quality_pool = scoped_sources_for_active(&available_sources, active_source.is_http_cdn);
        if new_q == PreferredQuality::Auto {
            app.start_auto_playback_scoped(
                item,
                episode,
                available_sources.clone(),
                &quality_pool,
                resume_at,
                &ctx,
            );
        } else if let Some(best) = best_source_for_quality(&quality_pool, new_q) {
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

fn netflix_volume_slider(
    ui: &mut egui::Ui,
    volume: f32,
    accent: Color32,
    osd_alpha: f32,
    dt: f32,
) -> Option<f32> {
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
        with_alpha(accent, osd_alpha),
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

fn netflix_option_row(
    ui: &mut egui::Ui,
    salt: &str,
    primary: &str,
    right_hint: Option<&str>,
    active: bool,
    width: f32,
    dt: f32,
) -> egui::Response {
    netflix_option_row_with_badge(ui, salt, primary, None, right_hint, active, width, dt)
}

#[allow(clippy::too_many_arguments)]
fn netflix_option_row_with_badge(
    ui: &mut egui::Ui,
    salt: &str,
    primary: &str,
    pill_badge: Option<(&str, Color32, Color32)>,
    right_hint: Option<&str>,
    active: bool,
    width: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 36.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 22.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 30.0, 22.0, dt)
    };

    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.015 * press_e));

    let accent = player_live_accent(&ctx);
    let bg = if active {
        cinema_white_glass(20)
    } else if hover_e > 0.01 {
        cinema_white_glass((10.0 * hover_e).round() as u8)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(draw_rect, CornerRadius::same(6), bg);
    }
    if active {
        // Unified single-accent cinema checkmark (zero vertical left strip, zero border)
        let ic_rect = Rect::from_center_size(
            Pos2::new(draw_rect.left() + 16.0, draw_rect.center().y),
            Vec2::splat(12.5),
        );
        paint_icon(painter, ic_rect, Icon::Check, accent);
    }

    let left_pad = 30.0_f32;
    let badge_extra_w = pill_badge
        .map(|(txt, _, _)| measure_badge(painter, txt).x + 8.0)
        .unwrap_or(0.0);
    let hint_fg = if active {
        Palette::INK_SECONDARY
    } else {
        lerp_color(Palette::INK_MUTED, Palette::INK_SECONDARY, hover_e)
    };
    let mut right_reserved = 10.0_f32;
    if let Some(hint) = right_hint.filter(|h| !h.trim().is_empty()) {
        let max_hint_w =
            (draw_rect.right() - 10.0 - (draw_rect.left() + 104.0 + badge_extra_w)).max(44.0);
        let hint_font = font_regular(11.5);
        let mut hint_disp = hint.to_owned();
        let mut hg = painter.layout_no_wrap(hint_disp.clone(), hint_font.clone(), hint_fg);
        if hg.size().x > max_hint_w {
            let char_budget = ((hint_disp.chars().count() as f32)
                * (max_hint_w / hg.size().x.max(1.0)))
            .floor()
            .max(4.0) as usize;
            let mut cut = char_budget.min(hint_disp.chars().count());
            while cut > 3 {
                hint_disp = truncate_chars(hint, cut);
                hg = painter.layout_no_wrap(hint_disp, hint_font.clone(), hint_fg);
                if hg.size().x <= max_hint_w {
                    break;
                }
                cut = cut.saturating_sub(2);
            }
        }
        let hw = hg.size().x.min(max_hint_w);
        let hint_x = (draw_rect.right() - 10.0 - hw).max(draw_rect.left() + 104.0 + badge_extra_w);
        let hint_clip = Rect::from_min_max(
            Pos2::new(hint_x, draw_rect.top()),
            Pos2::new(draw_rect.right() - 8.0, draw_rect.bottom()),
        );
        painter.with_clip_rect(hint_clip).galley(
            Pos2::new(hint_x, draw_rect.center().y - hg.size().y * 0.5),
            hg,
            hint_fg,
        );
        right_reserved = (draw_rect.right() - hint_x) + 10.0;
    }

    let max_primary_w = (draw_rect.width() - left_pad - badge_extra_w - right_reserved).max(40.0);
    let fg = if active {
        Color32::WHITE
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(255, 255, 255, 190),
            Color32::WHITE,
            hover_e,
        )
    };
    let font = if active { font_bold(13.0) } else { font_regular(13.0) };
    let mut disp = primary.to_owned();
    let mut g = painter.layout_no_wrap(disp.clone(), font.clone(), fg);
    if g.size().x > max_primary_w {
        let char_budget = ((disp.chars().count() as f32) * (max_primary_w / g.size().x.max(1.0)))
            .floor()
            .max(4.0) as usize;
        let mut cut = char_budget.min(disp.chars().count());
        while cut > 3 {
            disp = truncate_chars(primary, cut);
            g = painter.layout_no_wrap(disp, font.clone(), fg);
            if g.size().x <= max_primary_w {
                break;
            }
            cut -= 2;
        }
    }
    let primary_w = g.size().x;
    let text_clip = Rect::from_min_max(
        Pos2::new(draw_rect.left() + left_pad, draw_rect.top()),
        Pos2::new(draw_rect.right() - right_reserved + 2.0, draw_rect.bottom()),
    );
    painter.with_clip_rect(text_clip).galley(
        Pos2::new(draw_rect.left() + left_pad, draw_rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );
    if let Some((badge_txt, badge_fg, badge_bg)) = pill_badge {
        let badge_sz = measure_badge(painter, badge_txt);
        let badge_x = draw_rect.left() + left_pad + primary_w + 8.0;
        let badge_y = draw_rect.center().y - badge_sz.y * 0.5;
        paint_badge(painter, Pos2::new(badge_x, badge_y), badge_txt, badge_fg, badge_bg, None);
    }

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

struct TracksPopoverOutput {
    audio_pick: Option<(i64, String)>,
    sub_choice: Option<SubAction>,
    audio_delay: Option<f64>,
    sub_delay: Option<f64>,
    toggle_advanced: bool,
    toggle_sub_variants: bool,
    pick_ext_audio: bool,
}

fn format_sub_codec_badge(codec: Option<&str>) -> Option<&'static str> {
    match codec.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("ass" | "ssa") => Some("ASS"),
        Some("subrip" | "srt") => Some("SRT"),
        Some("webvtt" | "vtt") => Some("VTT"),
        Some("hdmv_pgs_subtitle" | "pgs") => Some("PGS"),
        Some("dvd_subtitle" | "vobsub") => Some("VOB"),
        Some("mov_text") => Some("TX3G"),
        _ => None,
    }
}

fn format_sub_provider(provider: &str) -> String {
    if provider.eq_ignore_ascii_case("opensubtitles-v3") {
        "OpenSubtitles v3".to_owned()
    } else {
        provider.to_owned()
    }
}

#[allow(clippy::too_many_arguments)]
fn render_sub_variant_card(
    ui: &mut egui::Ui,
    salt: &str,
    primary: &str,
    badge: Option<&str>,
    source_line: &str,
    active: bool,
    width: f32,
    dt: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 52.0), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hov = animate_exp_bool(
        ui.ctx(),
        ui.id().with(salt).with("hov"),
        resp.hovered(),
        20.0,
        14.0,
        dt,
    );
    let fill = if active {
        lerp_color(
            Color32::from_rgba_unmultiplied(30, 30, 38, 238),
            Color32::from_rgba_unmultiplied(40, 40, 50, 245),
            hov,
        )
    } else {
        cinema_white_glass((14.0 * hov).round() as u8)
    };
    if fill.a() > 0 {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(10), fill);
    }

    let left_x = rect.left() + 12.0;
    let right_limit = if active {
        rect.right() - 28.0
    } else {
        rect.right() - 12.0
    };
    let primary_font = if active {
        font_bold(13.5)
    } else {
        font_regular(13.5)
    };
    let primary_g = ui
        .painter()
        .layout_no_wrap(primary.to_owned(), primary_font, Palette::INK);
    let primary_w = primary_g.size().x;
    ui.painter()
        .galley(Pos2::new(left_x, rect.top() + 9.0), primary_g, Palette::INK);

    if let Some(b) = badge {
        let bx = left_x + primary_w + 8.0;
        let bg_text = ui.painter().layout_no_wrap(
            b.to_owned(),
            font_regular(9.5),
            Palette::INK_SECONDARY,
        );
        let pill_w = bg_text.size().x + 12.0;
        let pill_h = 17.0;
        if bx + pill_w <= right_limit {
            let pill_rect = Rect::from_min_size(
                Pos2::new(bx, rect.top() + 9.5),
                Vec2::new(pill_w, pill_h),
            );
            ui.painter()
                .rect_filled(pill_rect, CornerRadius::same(4), cinema_white_glass(8));
            ui.painter().rect_stroke(
                pill_rect,
                CornerRadius::same(4),
                Stroke::new(1.0_f32, cinema_white_glass(34)),
                egui::StrokeKind::Inside,
            );
            ui.painter().galley(
                Pos2::new(
                    pill_rect.left() + 6.0,
                    pill_rect.center().y - bg_text.size().y * 0.5,
                ),
                bg_text,
                Palette::INK_SECONDARY,
            );
        }
    }

    let avail_w = (right_limit - left_x).max(60.0);
    let src_font = font_regular(11.0);
    let mut clipped_src = source_line.to_owned();
    let mut src_g = ui
        .painter()
        .layout_no_wrap(clipped_src.clone(), src_font.clone(), Palette::INK_MUTED);
    if src_g.size().x > avail_w {
        let total_chars = source_line.chars().count();
        let mut lo = 6usize.min(total_chars);
        let mut hi = total_chars;
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            let cand_s = truncate_chars(source_line, mid);
            let g = ui
                .painter()
                .layout_no_wrap(cand_s, src_font.clone(), Palette::INK_MUTED);
            if g.size().x <= avail_w {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        clipped_src = truncate_chars(source_line, lo);
        src_g = ui
            .painter()
            .layout_no_wrap(clipped_src, src_font, Palette::INK_MUTED);
    }
    ui.painter()
        .galley(Pos2::new(left_x, rect.top() + 29.5), src_g, Palette::INK_MUTED);

    if active {
        ui.painter().circle_filled(
            Pos2::new(rect.right() - 14.0, rect.center().y),
            3.5,
            Color32::from_rgb(34, 197, 94),
        );
    }

    resp
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn render_tracks_popover_body(
    ui: &mut egui::Ui,
    audio_tracks: &[MediaTrack],
    sub_tracks: &[MediaTrack],
    external_subs: &[ExternalSubtitle],
    original_language: Option<&str>,
    preferred_sub_lang: Option<&str>,
    active_ext_sub_id: Option<&str>,
    downloading_sub_lang: Option<&str>,
    advanced_open: bool,
    sub_variants_open: bool,
    audio_delay_secs: f64,
    sub_delay_secs: f64,
    inner_rect: Rect,
    dt: f32,
) -> TracksPopoverOutput {
    render_tracks_popover_body_filtered(
        ui,
        audio_tracks,
        sub_tracks,
        external_subs,
        None,
        original_language,
        preferred_sub_lang,
        active_ext_sub_id,
        downloading_sub_lang,
        advanced_open,
        sub_variants_open,
        audio_delay_secs,
        sub_delay_secs,
        inner_rect,
        dt,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_tracks_popover_body_filtered(
    ui: &mut egui::Ui,
    audio_tracks: &[MediaTrack],
    sub_tracks: &[MediaTrack],
    external_subs: &[ExternalSubtitle],
    allowed_sub_langs: Option<&[String]>,
    original_language: Option<&str>,
    preferred_sub_lang: Option<&str>,
    active_ext_sub_id: Option<&str>,
    downloading_sub_lang: Option<&str>,
    advanced_open: bool,
    sub_variants_open: bool,
    audio_delay_secs: f64,
    sub_delay_secs: f64,
    inner_rect: Rect,
    dt: f32,
) -> TracksPopoverOutput {
    let mut out = TracksPopoverOutput {
        audio_pick: None,
        sub_choice: None,
        audio_delay: None,
        sub_delay: None,
        toggle_advanced: false,
        toggle_sub_variants: false,
        pick_ext_audio: false,
    };

    let mut lang_candidates: Vec<&ExternalSubtitle> = preferred_sub_lang
        .map(|lang| {
            external_subs
                .iter()
                .filter(|s| s.lang_code == lang)
                .collect()
        })
        .unwrap_or_default();
    lang_candidates.sort_by(|a, b| {
        b.is_synced
            .cmp(&a.is_synced)
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| a.hearing_impaired.cmp(&b.hearing_impaired))
            .then_with(|| a.id.cmp(&b.id))
    });
    lang_candidates.truncate(5);

    let emb_lang_tracks: Vec<&MediaTrack> = preferred_sub_lang
        .map(|lang| {
            sub_tracks
                .iter()
                .filter(|t| normalize_sub_lang(t.lang.as_deref(), t.title.as_deref()).0 == lang)
                .collect()
        })
        .unwrap_or_default();
    let total_variants = emb_lang_tracks.len() + lang_candidates.len();
    let variants_active =
        sub_variants_open && preferred_sub_lang.is_some() && total_variants > 0;

    let footer_h = if advanced_open { 106.0 } else { 36.0 };
    let cols_h = (inner_rect.height() - footer_h - 10.0).max(160.0);
    let col_gap = 28.0_f32;
    let col_w = ((inner_rect.width() - col_gap) * 0.5).floor();
    let list_h = (cols_h - 34.0).max(120.0);

    let cols_rect = Rect::from_min_size(inner_rect.min, Vec2::new(inner_rect.width(), cols_h));
    let left_rect = Rect::from_min_size(cols_rect.min, Vec2::new(col_w, cols_h));
    let right_rect = Rect::from_min_size(
        Pos2::new(cols_rect.right() - col_w, cols_rect.top()),
        Vec2::new(col_w, cols_h),
    );

    // Ultra-subtle 1px vertical hairline separating Audio & Subtitles columns
    let div_x = cols_rect.center().x;
    ui.painter().line_segment(
        [
            Pos2::new(div_x, cols_rect.top() + 2.0),
            Pos2::new(div_x, cols_rect.bottom() - 4.0),
        ],
        Stroke::new(1.0_f32, cinema_white_glass(14)),
    );

    let tracks_lang = ui
        .ctx()
        .data(|d| d.get_temp::<String>(egui::Id::new("velvet_live_app_language")))
        .unwrap_or_else(|| "en".to_owned());
    let clean_audio = dedup_audio_tracks(audio_tracks, original_language);
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left_rect), |ui| {
        ui.set_min_size(left_rect.size());
        ui.set_max_size(left_rect.size());
        ui.label(
            egui::RichText::new(crate::i18n::tr(&tracks_lang, "player.audio_heading"))
                .font(font_bold(15.0))
                .color(Palette::INK),
        );
        ui.add_space(10.0);
        let _ = egui::ScrollArea::vertical()
            .id_salt("drawer_audio")
            .max_height(list_h)
            .show(ui, |ui| {
                if clean_audio.is_empty() {
                    ui.label(
                        egui::RichText::new(crate::i18n::tr(&tracks_lang, "player.original_audio"))
                            .font(font_regular(13.0))
                            .color(Palette::INK_MUTED),
                    );
                }
                for opt in &clean_audio {
                    let hint = (!opt.spec_hint.is_empty()).then_some(opt.spec_hint.as_str());
                    if netflix_option_row(
                        ui,
                        &format!("pop_aud_{}", opt.best_track_id),
                        &opt.display_label,
                        hint,
                        opt.is_selected,
                        col_w,
                        dt,
                    )
                    .clicked()
                    {
                        out.audio_pick = Some((opt.best_track_id, opt.pref_value.clone()));
                    }
                    ui.add_space(2.0);
                }
            });
    });

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right_rect), |ui| {
        ui.set_min_size(right_rect.size());
        ui.set_max_size(right_rect.size());

        let (hdr_rect, hdr_resp) = ui.allocate_exact_size(
            Vec2::new(col_w, 24.0),
            if variants_active {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            },
        );
        if variants_active {
            if hdr_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(
                    hdr_rect.expand2(Vec2::new(6.0, 2.0)),
                    CornerRadius::same(7),
                    cinema_white_glass(14),
                );
            }
            paint_icon(
                ui.painter(),
                Rect::from_center_size(
                    Pos2::new(hdr_rect.left() + 6.0, hdr_rect.center().y),
                    Vec2::splat(13.0),
                ),
                Icon::ChevronLeft,
                Palette::INK_SECONDARY,
            );
            let title_g = ui.painter().layout_no_wrap(
                format!(
                    "{} {}",
                    crate::i18n::tr(&tracks_lang, "player.subtitles_heading"),
                    crate::i18n::tr(&tracks_lang, "player.sub_variants")
                ),
                font_bold(14.5),
                Palette::INK,
            );
            ui.painter().galley(
                Pos2::new(
                    hdr_rect.left() + 18.0,
                    hdr_rect.center().y - title_g.size().y * 0.5,
                ),
                title_g,
                Palette::INK,
            );
            if hdr_resp.clicked() {
                out.toggle_sub_variants = true;
            }
        } else {
            let title_g = ui.painter().layout_no_wrap(
                crate::i18n::tr(&tracks_lang, "player.subtitles_heading").to_owned(),
                font_bold(15.0),
                Palette::INK,
            );
            ui.painter().galley(
                Pos2::new(
                    hdr_rect.left(),
                    hdr_rect.center().y - title_g.size().y * 0.5,
                ),
                title_g,
                Palette::INK,
            );
            if preferred_sub_lang.is_some() && total_variants > 0 {
                let var_lbl = crate::i18n::tr(&tracks_lang, "player.sub_variants");
                let pill_label = if total_variants > 1 {
                    format!("{var_lbl} · {total_variants}")
                } else {
                    var_lbl.to_owned()
                };
                let pill_g = ui.painter().layout_no_wrap(
                    pill_label,
                    font_regular(11.0),
                    Palette::INK_SECONDARY,
                );
                let pill_w = pill_g.size().x + 16.0;
                let pill_rect = Rect::from_min_size(
                    Pos2::new(hdr_rect.right() - pill_w, hdr_rect.center().y - 11.0),
                    Vec2::new(pill_w, 22.0),
                );
                let pill_resp = ui.interact(
                    pill_rect,
                    ui.id().with("sub_variants_toggle"),
                    egui::Sense::click(),
                );
                if pill_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().rect_filled(
                    pill_rect,
                    CornerRadius::same(11),
                    cinema_white_glass(if pill_resp.hovered() { 26 } else { 14 }),
                );
                ui.painter().galley(
                    Pos2::new(
                        pill_rect.center().x - pill_g.size().x * 0.5,
                        pill_rect.center().y - pill_g.size().y * 0.5,
                    ),
                    pill_g,
                    Palette::INK_SECONDARY,
                );
                if pill_resp.clicked() {
                    out.toggle_sub_variants = true;
                }
            }
        }
        ui.add_space(10.0);

        if variants_active {
            let lang_code = preferred_sub_lang.unwrap_or("en");
            let _ = egui::ScrollArea::vertical()
                .id_salt("drawer_sub_variants")
                .max_height(list_h)
                .show(ui, |ui| {
                    for emb in &emb_lang_tracks {
                        let (_, lang_name) =
                            normalize_sub_lang(emb.lang.as_deref(), emb.title.as_deref());
                        let badge = format_sub_codec_badge(emb.codec.as_deref()).or(
                            if emb.hearing_impaired {
                                Some("SDH")
                            } else if emb.forced {
                                Some(crate::i18n::tr(&tracks_lang, "player.sub_forced"))
                            } else {
                                None
                            },
                        );
                        let emb_lbl = crate::i18n::tr(&tracks_lang, "player.sub_embedded");
                        let source_line = match emb.title.as_deref().map(str::trim) {
                            Some(t) if !t.is_empty() && !t.eq_ignore_ascii_case(lang_name) => {
                                format!("{emb_lbl} · {t}")
                            }
                            _ => emb_lbl.to_owned(),
                        };
                        let is_active = active_ext_sub_id.is_none() && emb.selected;
                        if render_sub_variant_card(
                            ui,
                            &format!("sub_var_emb_{}", emb.id),
                            lang_name,
                            badge,
                            &source_line,
                            is_active,
                            col_w,
                            dt,
                        )
                        .clicked()
                        {
                            out.sub_choice =
                                Some(SubAction::Embedded(emb.id, lang_code.to_owned()));
                        }
                        ui.add_space(6.0);
                    }
                    for cand in &lang_candidates {
                        let badge = if cand.is_synced {
                            Some(crate::i18n::tr(&tracks_lang, "player.sub_synced"))
                        } else if cand.hearing_impaired {
                            Some("SDH")
                        } else {
                            None
                        };
                        let provider_lbl = format_sub_provider(&cand.provider);
                        let source_line = match cand.release_name.as_deref().map(str::trim) {
                            Some(rel) if !rel.is_empty() => format!("{rel} · {provider_lbl}"),
                            _ => provider_lbl,
                        };
                        let is_active = active_ext_sub_id == Some(cand.id.as_str());
                        if render_sub_variant_card(
                            ui,
                            &format!("sub_var_ext_{}", cand.id),
                            &cand.display_name,
                            badge,
                            &source_line,
                            is_active,
                            col_w,
                            dt,
                        )
                        .clicked()
                        {
                            out.sub_choice = Some(SubAction::External((*cand).clone()));
                        }
                        ui.add_space(6.0);
                    }
                });
        } else {
            let embedded_subs = dedup_sub_tracks(sub_tracks);
            let mut merged_map: HashMap<String, MergedSubOption> = HashMap::new();
            for ext in external_subs {
                merged_map
                    .entry(ext.lang_code.clone())
                    .and_modify(|m| {
                        let take_new = m
                            .ext
                            .as_ref()
                            .is_none_or(|cur| {
                                (ext.is_synced, ext.score) > (cur.is_synced, cur.score)
                            });
                        if take_new {
                            m.ext = Some(ext.clone());
                        }
                    })
                    .or_insert_with(|| MergedSubOption {
                        code: ext.lang_code.clone(),
                        display_name: ext.display_name.clone(),
                        ext: Some(ext.clone()),
                        embedded_id: None,
                        embedded_is_bitmap: false,
                    });
            }
            for emb in &embedded_subs {
                merged_map
                    .entry(emb.canonical_code.to_owned())
                    .and_modify(|m| {
                        m.embedded_id = Some(emb.best_track_id);
                        m.embedded_is_bitmap = emb.is_bitmap;
                    })
                    .or_insert_with(|| MergedSubOption {
                        code: emb.canonical_code.to_owned(),
                        display_name: emb.display_name.to_owned(),
                        ext: None,
                        embedded_id: Some(emb.best_track_id),
                        embedded_is_bitmap: emb.is_bitmap,
                    });
            }
            let mut merged_subs: Vec<MergedSubOption> = merged_map
                .into_values()
                .filter(|opt| {
                    let is_active = preferred_sub_lang
                        .is_some_and(|p| p.eq_ignore_ascii_case(&opt.code));
                    is_active
                        || allowed_sub_langs.is_none_or(|allowed| {
                            allowed
                                .iter()
                                .any(|code| code.eq_ignore_ascii_case(&opt.code))
                        })
                })
                .collect();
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

            let _ = egui::ScrollArea::vertical()
                .id_salt("drawer_subs")
                .max_height(list_h)
                .show(ui, |ui| {
                    let is_off = preferred_sub_lang.is_none();
                    if netflix_option_row(
                        ui,
                        "pop_sub_off",
                        crate::i18n::tr(&tracks_lang, "player.sub_off"),
                        None,
                        is_off,
                        col_w,
                        dt,
                    )
                    .clicked()
                    {
                        out.sub_choice = Some(SubAction::Off);
                    }
                    ui.add_space(2.0);
                    for opt in &merged_subs {
                        let is_sel = preferred_sub_lang == Some(opt.code.as_str());
                        let is_dl = downloading_sub_lang == Some(opt.code.as_str());
                        let hint = if is_dl {
                            Some(crate::i18n::tr(&tracks_lang, "player.sub_loading"))
                        } else {
                            None
                        };
                        if netflix_option_row(
                            ui,
                            &format!("pop_sub_{}", opt.code),
                            &opt.display_name,
                            hint,
                            is_sel,
                            col_w,
                            dt,
                        )
                        .clicked()
                        {
                            if opt.embedded_is_bitmap {
                                if let Some(tid) = opt.embedded_id {
                                    out.sub_choice =
                                        Some(SubAction::Embedded(tid, opt.code.clone()));
                                }
                            } else if let Some(ext) = opt.ext.clone() {
                                out.sub_choice = Some(SubAction::External(ext));
                            } else if let Some(tid) = opt.embedded_id {
                                out.sub_choice = Some(SubAction::Embedded(tid, opt.code.clone()));
                            }
                        }
                        ui.add_space(2.0);
                    }
                });
        }
    });

    // Clean collapsible footer disclosure for Timing & Audio (separated from Subtitle Variants)
    let footer_rect = Rect::from_min_max(
        Pos2::new(inner_rect.left(), inner_rect.bottom() - footer_h),
        inner_rect.max,
    );
    ui.painter().line_segment(
        [footer_rect.min, Pos2::new(footer_rect.right(), footer_rect.top())],
        Stroke::new(1.0_f32, cinema_white_glass(14)),
    );

    let mut status_badges: Vec<String> = Vec::new();
    if audio_delay_secs.abs() >= 0.05 {
        status_badges.push(format!("Audio {:+.1}s", audio_delay_secs));
    }
    if sub_delay_secs.abs() >= 0.05 && preferred_sub_lang.is_some() {
        status_badges.push(format!("Sub {:+.1}s", sub_delay_secs));
    }
    let summary = status_badges.join(" · ");

    ui.allocate_new_ui(
        egui::UiBuilder::new().max_rect(footer_rect.shrink2(Vec2::new(0.0, 4.0))),
        |ui| {
            let toggle_rect = Rect::from_min_size(
                Pos2::new(footer_rect.left(), footer_rect.top() + 5.0),
                Vec2::new(footer_rect.width(), 28.0),
            );
            let t_resp = ui.allocate_rect(toggle_rect, egui::Sense::click());
            let t_hov = t_resp.hovered();
            if t_hov {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                ui.painter().rect_filled(
                    toggle_rect,
                    CornerRadius::same(6),
                    cinema_white_glass(12),
                );
            }
            let chevron_ic = if advanced_open {
                Icon::ChevronDown
            } else {
                Icon::ChevronRight
            };
            let fg = if t_hov || advanced_open {
                Palette::INK_SECONDARY
            } else {
                Palette::INK_MUTED
            };
            paint_icon(
                ui.painter(),
                Rect::from_center_size(
                    Pos2::new(toggle_rect.left() + 10.0, toggle_rect.center().y),
                    Vec2::splat(11.0),
                ),
                chevron_ic,
                fg,
            );
            let lbl_g = ui.painter().layout_no_wrap(
                crate::i18n::tr(&tracks_lang, "player.timing_and_audio").to_owned(),
                font_regular(12.0),
                fg,
            );
            ui.painter().galley(
                Pos2::new(
                    toggle_rect.left() + 22.0,
                    toggle_rect.center().y - lbl_g.size().y * 0.5,
                ),
                lbl_g,
                fg,
            );
            if !summary.is_empty() {
                let sg = ui
                    .painter()
                    .layout_no_wrap(summary, font_bold(11.0), Palette::INK_SECONDARY);
                ui.painter().galley(
                    Pos2::new(
                        toggle_rect.right() - sg.size().x - 8.0,
                        toggle_rect.center().y - sg.size().y * 0.5,
                    ),
                    sg,
                    Palette::INK_SECONDARY,
                );
            }
            if t_resp.clicked() {
                out.toggle_advanced = true;
            }

            if advanced_open {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(72.0, 26.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(crate::i18n::tr(
                                    &tracks_lang,
                                    "player.audio_sync",
                                ))
                                .font(font_regular(12.0))
                                .color(Palette::INK_MUTED),
                            );
                        },
                    );
                    if sync_nudge_btn(ui, "aud_sync_minus", "-0.5s", 12, 26, false, dt).clicked() {
                        out.audio_delay = Some(((audio_delay_secs - 0.5) * 10.0).round() / 10.0);
                    }
                    let a_nonzero = audio_delay_secs.abs() >= 0.05;
                    let a_lbl = if a_nonzero {
                        format!("{:+.1}s", audio_delay_secs)
                    } else {
                        "0.0s".to_owned()
                    };
                    if sync_nudge_btn(
                        ui,
                        "aud_sync_reset",
                        &a_lbl,
                        if a_nonzero { 18 } else { 6 },
                        if a_nonzero { 28 } else { 18 },
                        !a_nonzero,
                        dt,
                    )
                    .clicked()
                    {
                        out.audio_delay = Some(0.0);
                    }
                    if sync_nudge_btn(ui, "aud_sync_plus", "+0.5s", 12, 26, false, dt).clicked() {
                        out.audio_delay = Some(((audio_delay_secs + 0.5) * 10.0).round() / 10.0);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if sync_nudge_btn(
                            ui,
                            "ext_audio_pick",
                            crate::i18n::tr(&tracks_lang, "player.load_audio_file"),
                            14,
                            28,
                            false,
                            dt,
                        )
                        .clicked()
                        {
                            out.pick_ext_audio = true;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(72.0, 26.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(crate::i18n::tr(
                                    &tracks_lang,
                                    "player.sub_sync",
                                ))
                                .font(font_regular(12.0))
                                .color(Palette::INK_MUTED),
                            );
                        },
                    );
                    if sync_nudge_btn(ui, "sub_sync_minus", "-0.5s", 12, 26, false, dt).clicked() {
                        out.sub_delay = Some(((sub_delay_secs - 0.5) * 10.0).round() / 10.0);
                    }
                    let s_nonzero = sub_delay_secs.abs() >= 0.05;
                    let s_lbl = if s_nonzero {
                        format!("{:+.1}s", sub_delay_secs)
                    } else {
                        "0.0s".to_owned()
                    };
                    if sync_nudge_btn(
                        ui,
                        "sub_sync_reset",
                        &s_lbl,
                        if s_nonzero { 18 } else { 6 },
                        if s_nonzero { 28 } else { 18 },
                        !s_nonzero,
                        dt,
                    )
                    .clicked()
                    {
                        out.sub_delay = Some(0.0);
                    }
                    if sync_nudge_btn(ui, "sub_sync_plus", "+0.5s", 12, 26, false, dt).clicked() {
                        out.sub_delay = Some(((sub_delay_secs + 0.5) * 10.0).round() / 10.0);
                    }
                });
            }
        },
    );

    out
}

#[allow(clippy::too_many_arguments)]
fn render_quality_popover_body(
    ui: &mut egui::Ui,
    selected_quality: PreferredQuality,
    active_quality_label: &str,
    auto_upgrading_to: Option<&str>,
    tiers: &[(PreferredQuality, StreamSource)],
    lang: &str,
    dt: f32,
    is_offline: bool,
) -> Option<QualityPopoverAction> {
    let mut picked: Option<QualityPopoverAction> = None;
    ui.spacing_mut().item_spacing.y = 4.0;
    let width = ui.available_width();

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(crate::i18n::tr(lang, "player.video_quality"))
                .font(font_bold(15.5))
                .color(Palette::INK),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn_id = ui.make_persistent_id("quality_open_server_chooser");
            let reduced = is_reduced_motion(ui.ctx());
            let (btn_rect, btn_resp) =
                ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
            let hovered = btn_resp.hovered();
            let pressed = btn_resp.is_pointer_button_down_on();
            let hover_e = animate_exp_bool(ui.ctx(), btn_id.with("h"), hovered, 20.0, 16.0, dt);
            let press_e = if reduced {
                0.0
            } else {
                animate_exp_bool(ui.ctx(), btn_id.with("p"), pressed, 28.0, 22.0, dt)
            };
            let scale = 1.0 - 0.03 * press_e;
            let draw_rect = Rect::from_center_size(btn_rect.center(), btn_rect.size() * scale);
            let bg_a = (12.0 + 18.0 * hover_e).round() as u8;
            ui.painter().circle_filled(
                draw_rect.center(),
                draw_rect.width() * 0.5,
                cinema_white_glass(bg_a),
            );
            let fg = lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e);
            paint_icon(
                ui.painter(),
                Rect::from_center_size(draw_rect.center(), Vec2::splat(15.0 * scale)),
                Icon::ArrowRight,
                fg,
            );
            if btn_resp.has_focus() {
                paint_focus_ring(
                    ui.painter(),
                    draw_rect,
                    draw_rect.width() * 0.5,
                    player_live_accent(ui.ctx()),
                );
            }
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if btn_resp
                .on_hover_text(crate::i18n::tr(lang, "player.all_servers_tooltip"))
                .clicked()
            {
                picked = Some(QualityPopoverAction::OpenServerChooser);
            }
        });
    });
    ui.add_space(2.0);
    ui.label(
        egui::RichText::new(crate::i18n::tr(lang, "player.quality_auto_desc"))
            .font(font_regular(11.5))
            .color(Palette::INK_MUTED),
    );
    ui.add_space(12.0);

    let is_auto = selected_quality == PreferredQuality::Auto;
    let auto_hint = match auto_upgrading_to {
        Some(up) => format!("{active_quality_label} -> {up}"),
        None => active_quality_label.to_owned(),
    };
    let auto_label = crate::i18n::tr(lang, "player.auto_prefix")
        .trim_end_matches(['·', ' '])
        .to_owned();
    if netflix_option_row(
        ui,
        "pop_q_auto",
        &auto_label,
        Some(auto_hint.as_str()),
        is_auto,
        width,
        dt,
    )
    .clicked()
    {
        picked = Some(QualityPopoverAction::SelectQuality(PreferredQuality::Auto));
    }

    if !tiers.is_empty() {
        ui.add_space(6.0);
        let (_, div) = ui.allocate_space(Vec2::new(width, 1.0));
        ui.painter().line_segment(
            [div.left_center(), div.right_center()],
            Stroke::new(1.0_f32, cinema_white_glass(14)),
        );
        ui.add_space(6.0);
    }

    for (idx, (tier, best)) in tiers.iter().enumerate() {
        let is_cur = selected_quality == *tier;
        let tier_title = match tier {
            PreferredQuality::Uhd4k => "4K",
            PreferredQuality::Qhd1440p => "1440p",
            PreferredQuality::Fhd1080p => "1080p",
            PreferredQuality::Hd720p => "720p",
            PreferredQuality::Auto => "Auto",
        };
        let mut hints: Vec<String> = Vec::with_capacity(2);
        if let Some(h) = best.hdr.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            hints.push(h.to_owned());
        } else if let Some(c) = best
            .codec
            .as_deref()
            .filter(|c| matches!(*c, "HEVC" | "AV1"))
        {
            hints.push(c.to_owned());
        } else if let Some(a) = best
            .audio
            .as_deref()
            .filter(|a| matches!(*a, "Atmos" | "TrueHD" | "DTS"))
        {
            hints.push(a.to_owned());
        }
        if best.is_http_cdn
            && let Some(backend) = best
                .http_backend_name
                .as_deref()
                .map(str::trim)
                .filter(|n| !n.is_empty())
        {
            hints.push(truncate_chars(backend, 16));
        }
        if hints.is_empty() {
            let fallback = match tier {
                PreferredQuality::Uhd4k => "2160p",
                PreferredQuality::Qhd1440p => "QHD",
                PreferredQuality::Fhd1080p => "Full HD",
                PreferredQuality::Hd720p => "HD",
                PreferredQuality::Auto => "",
            };
            if !fallback.is_empty() {
                hints.push(fallback.to_owned());
            }
        }
        let hint_str = hints.join(" · ");
        if netflix_option_row(
            ui,
            &format!("pop_q_{:?}", tier),
            tier_title,
            (!hint_str.is_empty()).then_some(hint_str.as_str()),
            is_cur,
            width,
            dt,
        )
        .clicked()
        {
            picked = Some(QualityPopoverAction::SelectQuality(*tier));
        }
        if idx + 1 < tiers.len() {
            ui.add_space(2.0);
        }
    }

    if is_offline {
        ui.add_space(8.0);
        let (sep_r, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), egui::Sense::hover());
        ui.painter().rect_filled(sep_r, 0.0, cinema_white_glass(24));
        ui.add_space(6.0);
        let label = crate::i18n::tr(lang, "player.switch_online");
        if netflix_option_row(
            ui,
            "pop_switch_online",
            label,
            Some(crate::i18n::tr(lang, "player.offline_badge")),
            false,
            width,
            dt,
        )
        .clicked()
        {
            picked = Some(QualityPopoverAction::SwitchOnline);
        }
    }

    picked
}

fn render_speed_popover_body(ui: &mut egui::Ui, current_speed: f64, dt: f32) -> Option<f64> {
    let mut picked: Option<f64> = None;
    let lang = ui
        .ctx()
        .data(|d| d.get_temp::<String>(egui::Id::new("velvet_live_app_language")))
        .unwrap_or_else(|| "en".to_owned());
    ui.spacing_mut().item_spacing.y = 4.0;
    let width = ui.available_width();

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(crate::i18n::tr(&lang, "player.playback_speed"))
                .font(font_bold(15.5))
                .color(Palette::INK),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new("[ / ]")
                    .font(font_regular(11.5))
                    .color(Palette::INK_MUTED),
            );
        });
    });
    ui.add_space(10.0);

    let normal_lbl = crate::i18n::tr(&lang, "player.speed_normal");
    let presets: [(f64, &str, Option<&str>); 6] = [
        (0.5, "0.5x", None),
        (0.75, "0.75x", None),
        (1.0, "1.0x", Some(normal_lbl)),
        (1.25, "1.25x", None),
        (1.5, "1.5x", None),
        (2.0, "2.0x", None),
    ];

    for (idx, &(spd, lbl, hint)) in presets.iter().enumerate() {
        let active = (current_speed - spd).abs() < 0.02;
        if netflix_option_row(
            ui,
            &format!("pop_spd_{lbl}"),
            lbl,
            hint,
            active,
            width,
            dt,
        )
        .clicked()
        {
            picked = Some(spd);
        }
        if idx + 1 < presets.len() {
            ui.add_space(2.0);
        }
    }

    picked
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
    let fill_a = (14.0 * hover_e * osd_alpha).round() as u8;
    if fill_a > 0 {
        painter.rect_filled(
            draw_rect,
            CornerRadius::same(crate::theme::BTN_RADIUS as u8),
            cinema_white_glass(fill_a),
        );
    }
    let ic_sz = (size * 0.50) * scale;
    let fg_a = ((225.0 + 30.0 * hover_e) * osd_alpha).round() as u8;
    paint_icon(
        painter,
        Rect::from_center_size(draw_rect.center(), Vec2::splat(ic_sz)),
        icon,
        Color32::from_rgba_unmultiplied(255, 255, 255, fg_a),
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

pub(crate) fn format_speed_pill_label(speed: f64) -> String {
    let rounded = (speed * 100.0).round() / 100.0;
    if (rounded - 1.0).abs() < 0.02 {
        "1x".to_owned()
    } else if (rounded * 10.0).fract().abs() < 0.05 {
        format!("{rounded:.1}x")
    } else {
        format!("{rounded:.2}x")
    }
}

#[allow(dead_code)]
pub(crate) fn format_speed_badge(speed: f64) -> Option<String> {
    if (speed - 1.0).abs() < 0.01 {
        return None;
    }
    Some(format_speed_pill_label(speed))
}

#[allow(dead_code)]
fn osd_speed_badge(
    ui: &mut egui::Ui,
    label: &str,
    osd_alpha: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id("osd_speed_badge");
    let sz_probe = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(11.5), Color32::WHITE);
    let sz = Vec2::new((sz_probe.size().x + 16.0).max(40.0), 26.0);
    let (rect, resp) = ui.allocate_exact_size(sz, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };
    let accent = player_live_accent(&ctx);
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * press_e));
    let fill_a = (14.0 * hover_e * osd_alpha).round() as u8;
    let painter = ui.painter();
    let btn_cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    if fill_a > 0 {
        painter.rect_filled(draw_rect, btn_cr, cinema_white_glass(fill_a));
    }
    let fg = with_alpha(accent, osd_alpha);
    let g = painter.layout_no_wrap(label.to_owned(), font_bold(11.5), fg);
    painter.galley(draw_rect.center() - g.size() * 0.5, g, fg);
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
    let active_e = animate_exp_bool(&ctx, id.with("act"), active, 22.0, 16.0, dt);
    let probe_g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(12.5), Color32::WHITE);
    let icon_sz = 14.5_f32;
    let icon_gap = if icon.is_some() { 7.0 } else { 0.0 };
    let content_w = probe_g.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };
    let size = Vec2::new(content_w + 26.0, 34.0);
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
    let fill_a = ((14.0 * hover_e).max(24.0 * active_e) * osd_alpha).round() as u8;
    let fg_a = ((225.0 + 30.0 * hover_e.max(active_e)) * osd_alpha).round() as u8;
    let base_fg = Color32::from_rgba_unmultiplied(255, 255, 255, fg_a);
    let fg = lerp_color(base_fg, with_alpha(player_live_accent(&ctx), osd_alpha), active_e);

    let painter = ui.painter();
    let btn_cr = CornerRadius::same(crate::theme::BTN_RADIUS as u8);
    if fill_a > 0 {
        painter.rect_filled(draw_rect, btn_cr, cinema_white_glass(fill_a));
    }

    let g = painter.layout_no_wrap(label.to_owned(), font_bold(12.5), fg);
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
    lang: &str,
    width: f32,
) {
    ui.label(
        egui::RichText::new(crate::i18n::tr(lang, "player.stream_stats"))
            .font(font_bold(15.5))
            .color(Palette::INK),
    );
    let provider_label = if active_source.is_http_cdn {
        active_source
            .http_backend_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(&active_source.provider)
    } else {
        &active_source.provider
    };
    let sub_hdr = format!("{}  ·  {}", active_source.quality, provider_label);
    ui.label(
        egui::RichText::new(sub_hdr)
            .font(font_regular(11.5))
            .color(Palette::INK_MUTED),
    );

    if active_source.is_http_cdn {
        ui.add_space(8.0);
        let cdn_fg = Color32::from_rgb(110, 231, 183);
        let cdn_bg = Color32::from_rgba_unmultiplied(16, 185, 129, 36);
        let cdn_badge_txt = crate::i18n::tr(lang, "stream.cdn_badge");
        let direct_cdn_txt = crate::i18n::tr(lang, "stream.direct_cdn");
        let desc_txt = match active_source
            .http_backend_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
        {
            Some(backend) => format!("{direct_cdn_txt} · {backend}"),
            None => direct_cdn_txt.to_owned(),
        };
        ui.horizontal(|ui| {
            let badge_sz = measure_badge(ui.painter(), cdn_badge_txt);
            let (badge_rect, _) = ui.allocate_exact_size(badge_sz, egui::Sense::hover());
            paint_badge(
                ui.painter(),
                badge_rect.min,
                cdn_badge_txt,
                cdn_fg,
                cdn_bg,
                None,
            );
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(desc_txt)
                    .font(font_bold(11.5))
                    .color(cdn_fg),
            );
        });
    } else if active_source.is_debrid_cached {
        ui.add_space(8.0);
        let cached_lbl = crate::i18n::tr(lang, "player.stats_debrid_cached");
        let badge_txt = match active_source.debrid_provider {
            Some(prov) => format!("{cached_lbl} · {}", prov.display_name()),
            None => cached_lbl.to_owned(),
        };
        let badge_g = ui
            .painter()
            .layout_no_wrap(badge_txt, font_bold(11.0), Palette::EMERALD);
        let badge_sz = badge_g.size() + Vec2::new(16.0, 8.0);
        let (badge_rect, _) = ui.allocate_exact_size(badge_sz, egui::Sense::hover());
        ui.painter().rect_filled(
            badge_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(34, 197, 94, 24),
        );
        ui.painter()
            .galley(badge_rect.center() - badge_g.size() * 0.5, badge_g, Palette::EMERALD);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(crate::i18n::tr(lang, "player.stats_zero_disk_cache"))
                .font(font_regular(11.0))
                .color(Palette::INK_SECONDARY),
        );
    }

    ui.add_space(10.0);
    let ladder_raw = ladder.status_label();
    let ladder_localized = ladder_raw
        .replace(
            "Auto (Debrid)",
            crate::i18n::tr(lang, "player.stats_auto_debrid"),
        )
        .replace(" (max)", crate::i18n::tr(lang, "player.stats_max_suffix"));
    stat_kv_row(
        ui,
        crate::i18n::tr(lang, "player.stats_ladder"),
        &ladder_localized,
        Palette::INK,
    );
    ui.add_space(5.0);
    stat_kv_row(
        ui,
        crate::i18n::tr(lang, "player.stats_active_tier"),
        ladder.current_tier.display_label(),
        Palette::INK,
    );
    ui.add_space(5.0);
    let blocked_str = if ladder.blocked_tiers.is_empty() {
        crate::i18n::tr(lang, "player.stats_none").to_owned()
    } else {
        format_blocked_tiers(ladder)
    };
    let blocked_col = if ladder.blocked_tiers.is_empty() {
        Palette::INK_MUTED
    } else {
        player_live_accent(ui.ctx())
    };
    stat_kv_row(
        ui,
        crate::i18n::tr(lang, "player.stats_blocked_tiers"),
        &blocked_str,
        blocked_col,
    );
    ui.add_space(6.0);

    let ahead_suffix = crate::i18n::tr(lang, "player.stats_ahead_in_memory");
    let (speed_str, peers_opt, dl_str, pct, file_lbl) = if active_source.is_http_cdn {
        let ahead = (snapshot.cache_end - snapshot.time_pos).max(0.0);
        let buf_frac = if snapshot.duration > 1.0 {
            ((snapshot.cache_end / snapshot.duration) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (
            crate::i18n::tr(lang, "stream.direct_cdn").to_owned(),
            None,
            format!("{ahead:.0}s {ahead_suffix}"),
            buf_frac,
            active_source
                .filename
                .clone()
                .unwrap_or_else(|| active_source.title.clone()),
        )
    } else if let Some(info) = stream_info {
        let dl_mb = info.downloaded_bytes as f64 / (1024.0 * 1024.0);
        let tot_gb = info.file_size as f64 / (1024.0 * 1024.0 * 1024.0);
        let dl_fmt = if tot_gb >= 0.1 {
            format!("{dl_mb:.1} MB / {tot_gb:.2} GB ({:.1}%)", info.progress_pct)
        } else {
            format!("{dl_mb:.1} MB")
        };
        (
            format!("{:.2} MB/s", info.download_speed_mbps),
            Some(format!(
                "{} {} ({} {})",
                info.peers_live,
                crate::i18n::tr(lang, "player.stats_live_seeders"),
                active_source.seeders,
                crate::i18n::tr(lang, "player.stats_seeders")
            )),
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
            Some(format!(
                "0 {} (HTTPS CDN)",
                crate::i18n::tr(lang, "player.stats_live_seeders")
            )),
            format!("{ahead:.0}s {ahead_suffix}"),
            buf_frac,
            active_source
                .filename
                .clone()
                .unwrap_or_else(|| active_source.title.clone()),
        )
    } else {
        (
            crate::i18n::tr(lang, "player.stats_connecting").to_owned(),
            Some(format!(
                "0 {} ({} {})",
                crate::i18n::tr(lang, "player.stats_live_seeders"),
                active_source.seeders,
                crate::i18n::tr(lang, "player.stats_seeders")
            )),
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

    if active_source.is_http_cdn {
        stat_kv_row(
            ui,
            crate::i18n::tr(lang, "player.stats_source"),
            provider_label,
            Color32::from_rgb(110, 231, 183),
        );
        ui.add_space(5.0);
    } else {
        stat_kv_row(
            ui,
            crate::i18n::tr(lang, "player.stats_download"),
            &speed_str,
            Palette::INK,
        );
        ui.add_space(5.0);
    }
    if let Some(peers_str) = peers_opt.as_deref() {
        stat_kv_row(
            ui,
            crate::i18n::tr(lang, "player.stats_peers"),
            peers_str,
            Palette::INK,
        );
        ui.add_space(5.0);
    }
    stat_kv_row(
        ui,
        crate::i18n::tr(lang, "player.stats_buffered"),
        &dl_str,
        Palette::INK_SECONDARY,
    );
    ui.add_space(6.0);

    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(width, 4.0), egui::Sense::hover());
    ui.painter().rect_filled(
        bar_rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(255, 255, 255, 26),
    );
    if pct > 0.002 {
        let accent = player_live_accent(ui.ctx());
        ui.painter().rect_filled(
            Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * pct, bar_rect.height())),
            CornerRadius::same(2),
            accent,
        );
    }

    ui.add_space(8.0);
    stat_kv_row(
        ui,
        crate::i18n::tr(lang, "player.stats_format"),
        &spec_str,
        Palette::INK_SECONDARY,
    );

    if tiny_storage_mode && !active_source.is_debrid_cached && !active_source.is_http_cdn {
        ui.add_space(5.0);
        stat_kv_row(
            ui,
            crate::i18n::tr(lang, "player.stats_cache_mode"),
            crate::i18n::tr(lang, "player.stats_sliding_window"),
            Palette::INK_SECONDARY,
        );
    }

    if let Some(target) = auto_upgrade_target {
        ui.add_space(5.0);
        let pre_str = if target.is_http_cdn {
            format!("{} · {}", target.quality, crate::i18n::tr(lang, "stream.cdn_badge"))
        } else if let Some(pre) = preload_info {
            let mb = pre.downloaded_bytes as f64 / (1024.0 * 1024.0);
            format!(
                "{} · {mb:.1} MB · {:.1} MB/s · {}p",
                target.quality, pre.download_speed_mbps, pre.peers_live
            )
        } else if preload_started {
            format!(
                "{} ({})",
                crate::i18n::tr(lang, "player.stats_connecting"),
                target.quality
            )
        } else {
            format!(
                "{} ({})",
                crate::i18n::tr(lang, "player.stats_queued"),
                target.quality
            )
        };
        stat_kv_row(
            ui,
            crate::i18n::tr(lang, "player.stats_auto_upgrade"),
            &pre_str,
            Palette::EMERALD,
        );
    }

    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(crate::theme::truncate_chars(&file_lbl, 48))
            .font(font_regular(11.0))
            .color(Palette::INK_MUTED),
    );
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
    raw_t: f32,
    label: &'static str,
}

pub(crate) fn render_skip_intro_pill(
    ctx: &egui::Context,
    _full_rect: Rect,
    active_seg: Option<&MediaSegment>,
    bottom_lift: f32,
    osd_alpha: f32,
    dt: f32,
) -> bool {
    let reduced = is_reduced_motion(ctx);
    let anim_id = egui::Id::new("skip_intro_pill_anim_v2");
    let target_vis = active_seg.is_some();
    let lang = ctx
        .data(|d| d.get_temp::<String>(egui::Id::new("velvet_live_app_language")))
        .unwrap_or_else(|| "en".to_owned());
    let next_label = match active_seg {
        Some(s) if s.kind.skip_label() == "Skip Intro" => {
            crate::i18n::tr(&lang, "player.skip_intro")
        }
        Some(s) => s.kind.skip_label(),
        None => crate::i18n::tr(&lang, "player.skip_intro"),
    };

    let mut state = ctx.data_mut(|d| {
        d.get_temp::<SkipOverlayAnim>(anim_id)
            .unwrap_or(SkipOverlayAnim {
                raw_t: 0.0,
                label: next_label,
            })
    });
    if target_vis {
        state.label = next_label;
    }
    if reduced {
        state.raw_t = if target_vis { 1.0 } else { 0.0 };
    } else if target_vis {
        state.raw_t = (state.raw_t + (dt.max(0.0) / 0.20)).clamp(0.0, 1.0);
        if state.raw_t < 1.0 {
            ctx.request_repaint();
        }
    } else {
        state.raw_t = (state.raw_t - (dt.max(0.0) / 0.16)).clamp(0.0, 1.0);
        if state.raw_t > 0.0 {
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(anim_id, state));

    let vis = if reduced {
        state.raw_t
    } else {
        ease_out_quint(state.raw_t)
    };
    if vis <= 0.005 {
        return false;
    }

    let mut clicked = false;
    let y_shift = if reduced { 0.0 } else { (1.0 - vis) * 6.0 };
    let bottom_offset = player_overlay_bottom_offset(osd_alpha) + bottom_lift;

    egui::Area::new(egui::Id::new("player_skip_intro_pill"))
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            Vec2::new(-OVERLAY_RIGHT_INSET, -bottom_offset + y_shift),
        )
        .fade_in(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let id = ui.make_persistent_id("skip_intro_btn");
            let lbl_probe = ui.painter().layout_no_wrap(
                state.label.to_owned(),
                font_bold(13.5),
                Color32::WHITE,
            );
            let key_probe =
                ui.painter()
                    .layout_no_wrap("S".to_owned(), font_regular(11.0), Color32::WHITE);
            let icon_sz = 14.0_f32;
            let pad_l = 16.0_f32;
            let icon_gap = 8.0_f32;
            let key_gap = 10.0_f32;
            let pad_r = 14.0_f32;
            let pill_w = (pad_l + icon_sz + icon_gap + lbl_probe.size().x + key_gap + key_probe.size().x + pad_r).ceil();
            let pill_h = 38.0_f32;

            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(pill_w, pill_h), egui::Sense::click());
            let hovered = resp.hovered();
            let pressed = resp.is_pointer_button_down_on();
            let hover_e = if reduced {
                if hovered { 1.0 } else { 0.0 }
            } else {
                animate_exp_bool(ctx, id.with("h"), hovered, 20.0, 16.0, dt)
            };
            let press_e = if reduced {
                if pressed { 1.0 } else { 0.0 }
            } else {
                animate_exp_bool(ctx, id.with("p"), pressed, 28.0, 22.0, dt)
            };
            let btn_scale = 1.0 - 0.03 * press_e;
            let draw_rect = Rect::from_center_size(rect.center(), rect.size() * btn_scale);
            let cr = CornerRadius::same(8);
            let painter = ui.painter();

            // Dual-edge frosted glass border: subtle outer dark hairline so pill silhouette stays visible on #FFFFFF
            let outer_a = (56.0 * vis).round().clamp(0.0, 255.0) as u8;
            painter.rect_stroke(
                draw_rect.expand(0.5),
                CornerRadius::same(9),
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, outer_a)),
                egui::StrokeKind::Outside,
            );

            // Airy translucent frosted smoked glass: rgba(32,32,38,148) rest -> rgba(48,48,56,176) hover
            let (rr, rg, rb, ra) = SKIP_INTRO_REST_RGBA;
            let (hr, hg, hb, ha) = SKIP_INTRO_HOVER_RGBA;
            let bg_r = (rr as f32 + (hr as f32 - rr as f32) * hover_e)
                .round()
                .clamp(0.0, 255.0) as u8;
            let bg_g = (rg as f32 + (hg as f32 - rg as f32) * hover_e)
                .round()
                .clamp(0.0, 255.0) as u8;
            let bg_b = (rb as f32 + (hb as f32 - rb as f32) * hover_e)
                .round()
                .clamp(0.0, 255.0) as u8;
            let bg_a = ((ra as f32 + (ha as f32 - ra as f32) * hover_e) * vis)
                .round()
                .clamp(0.0, 255.0) as u8;
            painter.rect_filled(
                draw_rect,
                cr,
                Color32::from_rgba_unmultiplied(bg_r, bg_g, bg_b, bg_a),
            );

            // Crisp 1px frosted specular rim: rgba(255,255,255,72) rest -> rgba(255,255,255,118) hover
            let rim_a = ((72.0 + 46.0 * hover_e) * vis).round().clamp(0.0, 255.0) as u8;
            painter.rect_stroke(
                draw_rect,
                cr,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, rim_a)),
                egui::StrokeKind::Inside,
            );

            let fg_a = (255.0 * vis).round().clamp(0.0, 255.0) as u8;
            let fg = Color32::from_rgba_unmultiplied(255, 255, 255, fg_a);
            let hint_a = ((185.0 + 40.0 * hover_e) * vis).round().clamp(0.0, 255.0) as u8;
            let hint_fg = Color32::from_rgba_unmultiplied(255, 255, 255, hint_a);
            let text_shadow =
                Color32::from_rgba_unmultiplied(0, 0, 0, (165.0 * vis).round().clamp(0.0, 255.0) as u8);
            let shadow_off = Vec2::new(0.0, 1.0);

            let icon_x = draw_rect.left() + pad_l * btn_scale + (icon_sz * 0.5) * btn_scale;
            let icon_rect = Rect::from_center_size(
                Pos2::new(icon_x, draw_rect.center().y),
                Vec2::splat(icon_sz * btn_scale),
            );
            paint_icon(painter, icon_rect.translate(shadow_off), Icon::Skip, text_shadow);
            paint_icon(painter, icon_rect, Icon::Skip, fg);

            let lbl_x = draw_rect.left() + (pad_l + icon_sz + icon_gap) * btn_scale;
            let lbl_shadow_g =
                painter.layout_no_wrap(state.label.to_owned(), font_bold(13.5), text_shadow);
            let lbl_pos = Pos2::new(lbl_x, draw_rect.center().y - lbl_shadow_g.size().y * 0.5);
            painter.galley(lbl_pos + shadow_off, lbl_shadow_g, text_shadow);
            let lbl_g = painter.layout_no_wrap(state.label.to_owned(), font_bold(13.5), fg);
            painter.galley(lbl_pos, lbl_g, fg);

            let key_shadow_g =
                painter.layout_no_wrap("S".to_owned(), font_regular(11.0), text_shadow);
            let key_x = draw_rect.right() - pad_r * btn_scale - key_shadow_g.size().x;
            let key_pos = Pos2::new(key_x, draw_rect.center().y - key_shadow_g.size().y * 0.5);
            painter.galley(key_pos + shadow_off, key_shadow_g, text_shadow);
            let key_g = painter.layout_no_wrap("S".to_owned(), font_regular(11.0), hint_fg);
            painter.galley(key_pos, key_g, hint_fg);

            if resp.has_focus() {
                paint_focus_ring(painter, draw_rect, 8.0, player_live_accent(ctx));
            }
            if hovered {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if target_vis && resp.clicked() {
                clicked = true;
            }
        });

    clicked
}

/// Soft multi-stop transparent-to-dark corner gradient scrim (bottom-right) using a shared-vertex
/// 2D `Mesh` — zero hard edges, zero alpha seams, zero opaque card box.
fn paint_up_next_corner_scrim(painter: &egui::Painter, rect: Rect, vis: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 || vis <= 0.005 {
        return;
    }
    const COLS: usize = 12;
    const ROWS: usize = 10;
    let mut mesh = egui::epaint::Mesh::default();
    let white_uv = egui::epaint::WHITE_UV;

    for r in 0..=ROWS {
        let v = r as f32 / ROWS as f32;
        let sy = v * v * (3.0 - 2.0 * v);
        let y = rect.top() + rect.height() * v;
        for c in 0..=COLS {
            let u = c as f32 / COLS as f32;
            let sx = u * u * (3.0 - 2.0 * u);
            let x = rect.left() + rect.width() * u;
            let weight = (sx * sy).powf(0.75);
            let alpha = (215.0 * weight * vis).round().clamp(0.0, 255.0) as u8;
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(x, y),
                uv: white_uv,
                color: Color32::from_rgba_unmultiplied(8, 8, 12, alpha),
            });
        }
    }

    let stride = (COLS + 1) as u32;
    for r in 0..ROWS as u32 {
        for c in 0..COLS as u32 {
            let i0 = r * stride + c;
            let i1 = i0 + 1;
            let i2 = i0 + stride;
            let i3 = i2 + 1;
            mesh.add_triangle(i0, i1, i2);
            mesh.add_triangle(i1, i3, i2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Netflix-style primary "Next Episode" button with a smooth left-to-right linear white
/// countdown progress fill, dual-pass contrast ink, and tactile `scale(0.97)` press feedback.
fn up_next_primary_btn(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    linear_progress: f32,
    vis: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);

    let probe_g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.5), Color32::WHITE);
    let icon_sz = 14.0_f32;
    let icon_gap = 8.0_f32;
    let content_w = icon_sz + icon_gap + probe_g.size().x;
    let size = Vec2::new((content_w + 36.0).ceil().max(156.0), 38.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();

    let hover_e = if reduced {
        if hovered { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt)
    };
    let press_e = if reduced {
        if pressed { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let cr = CornerRadius::same(8);
    let painter = ui.painter();

    // Dual-edge frosted glass border: subtle outer dark hairline so pill silhouette stays visible on #FFFFFF
    let outer_a = (56.0 * vis).round().clamp(0.0, 255.0) as u8;
    painter.rect_stroke(
        draw_rect.expand(0.5),
        CornerRadius::same(9),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, outer_a)),
        egui::StrokeKind::Outside,
    );
    // Airy translucent frosted smoked glass unfilled base: rgba(32,32,38,148) rest -> rgba(48,48,56,176) hover
    let (rr, rg, rb, ra) = FROSTED_GLASS_REST_RGBA;
    let (hr, hg, hb, ha) = FROSTED_GLASS_HOVER_RGBA;
    let base_r = (rr as f32 + (hr as f32 - rr as f32) * hover_e)
        .round()
        .clamp(0.0, 255.0) as u8;
    let base_g = (rg as f32 + (hg as f32 - rg as f32) * hover_e)
        .round()
        .clamp(0.0, 255.0) as u8;
    let base_b = (rb as f32 + (hb as f32 - rb as f32) * hover_e)
        .round()
        .clamp(0.0, 255.0) as u8;
    let base_a = ((ra as f32 + (ha as f32 - ra as f32) * hover_e) * vis)
        .round()
        .clamp(0.0, 255.0) as u8;
    painter.rect_filled(
        draw_rect,
        cr,
        Color32::from_rgba_unmultiplied(base_r, base_g, base_b, base_a),
    );

    // Smooth linear white countdown progress sweep (left -> right), clipped cleanly to rounded bounds
    let prog = linear_progress.clamp(0.0, 1.0);
    let split_x = draw_rect.left() + draw_rect.width() * prog;
    let filled_clip = Rect::from_min_max(draw_rect.min, Pos2::new(split_x, draw_rect.bottom()));
    let unfilled_clip = Rect::from_min_max(Pos2::new(split_x, draw_rect.top()), draw_rect.max);

    if prog > 0.002 {
        let sweep_alpha = ((238.0 + 17.0 * hover_e) * vis).round().clamp(0.0, 255.0) as u8;
        let sweep_fill = Color32::from_rgba_unmultiplied(255, 255, 255, sweep_alpha);
        painter
            .with_clip_rect(filled_clip)
            .rect_filled(draw_rect, cr, sweep_fill);
    }

    // Paint icon + label with automatic high-contrast inversion across the sweep boundary
    let dark_ink =
        Color32::from_rgba_unmultiplied(12, 12, 16, (255.0 * vis).round().clamp(0.0, 255.0) as u8);
    let light_ink = Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * vis).round().clamp(0.0, 255.0) as u8);
    let text_shadow =
        Color32::from_rgba_unmultiplied(0, 0, 0, (165.0 * vis).round().clamp(0.0, 255.0) as u8);
    let shadow_off = Vec2::new(0.0, 1.0);
    let cx = draw_rect.center().x - content_w * 0.5;
    let icon_rect = Rect::from_center_size(
        Pos2::new(cx + icon_sz * 0.5, draw_rect.center().y),
        Vec2::splat(icon_sz * scale),
    );
    let text_pos = Pos2::new(
        cx + icon_sz + icon_gap,
        draw_rect.center().y - probe_g.size().y * 0.5,
    );

    if prog < 0.998 {
        let p_unfilled = painter.with_clip_rect(unfilled_clip);
        paint_icon(&p_unfilled, icon_rect.translate(shadow_off), Icon::Play, text_shadow);
        let gs = p_unfilled.layout_no_wrap(label.to_owned(), font_bold(13.5), text_shadow);
        p_unfilled.galley(text_pos + shadow_off, gs, text_shadow);
        paint_icon(&p_unfilled, icon_rect, Icon::Play, light_ink);
        let g = p_unfilled.layout_no_wrap(label.to_owned(), font_bold(13.5), light_ink);
        p_unfilled.galley(text_pos, g, light_ink);
    }
    if prog > 0.002 {
        let p_filled = painter.with_clip_rect(filled_clip);
        paint_icon(&p_filled, icon_rect, Icon::Play, dark_ink);
        let g = p_filled.layout_no_wrap(label.to_owned(), font_bold(13.5), dark_ink);
        p_filled.galley(text_pos, g, dark_ink);
    }

    // Crisp 1px frosted specular rim: rgba(255,255,255,72) rest -> rgba(255,255,255,118) hover
    let rim_a = ((72.0 + 46.0 * hover_e) * vis).round().clamp(0.0, 255.0) as u8;
    painter.rect_stroke(
        draw_rect,
        cr,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, rim_a)),
        egui::StrokeKind::Inside,
    );

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, 8.0, player_live_accent(&ctx));
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Clean borderless cinema ghost button for Up Next secondary action (`Cancel`).
fn up_next_ghost_btn(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    vis: f32,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);

    let probe_g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(13.0), Color32::WHITE);
    let size = Vec2::new((probe_g.size().x + 32.0).ceil().max(84.0), 38.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();

    let hover_e = if reduced {
        if hovered { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt)
    };
    let press_e = if reduced {
        if pressed { 1.0 } else { 0.0 }
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };

    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let cr = CornerRadius::same(8);
    let painter = ui.painter();

    // Dual-edge frosted glass border: subtle outer dark hairline so pill silhouette stays visible on #FFFFFF
    let outer_a = (56.0 * vis).round().clamp(0.0, 255.0) as u8;
    painter.rect_stroke(
        draw_rect.expand(0.5),
        CornerRadius::same(9),
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, outer_a)),
        egui::StrokeKind::Outside,
    );
    // Airy translucent frosted smoked glass: rgba(32,32,38,148) rest -> rgba(48,48,56,176) hover
    let (rr, rg, rb, ra) = UP_NEXT_CANCEL_REST_RGBA;
    let (hr, hg, hb, ha) = UP_NEXT_CANCEL_HOVER_RGBA;
    let bg_r = (rr as f32 + (hr as f32 - rr as f32) * hover_e)
        .round()
        .clamp(0.0, 255.0) as u8;
    let bg_g = (rg as f32 + (hg as f32 - rg as f32) * hover_e)
        .round()
        .clamp(0.0, 255.0) as u8;
    let bg_b = (rb as f32 + (hb as f32 - rb as f32) * hover_e)
        .round()
        .clamp(0.0, 255.0) as u8;
    let bg_a = ((ra as f32 + (ha as f32 - ra as f32) * hover_e) * vis)
        .round()
        .clamp(0.0, 255.0) as u8;
    painter.rect_filled(
        draw_rect,
        cr,
        Color32::from_rgba_unmultiplied(bg_r, bg_g, bg_b, bg_a),
    );
    // Crisp 1px frosted specular rim: rgba(255,255,255,72) rest -> rgba(255,255,255,118) hover
    let rim_a = ((72.0 + 46.0 * hover_e) * vis).round().clamp(0.0, 255.0) as u8;
    painter.rect_stroke(
        draw_rect,
        cr,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, rim_a)),
        egui::StrokeKind::Inside,
    );

    let fg_a = ((245.0 + 10.0 * hover_e) * vis).round().clamp(0.0, 255.0) as u8;
    let fg = Color32::from_rgba_unmultiplied(255, 255, 255, fg_a);
    let text_shadow =
        Color32::from_rgba_unmultiplied(0, 0, 0, (165.0 * vis).round().clamp(0.0, 255.0) as u8);
    let shadow_off = Vec2::new(0.0, 1.0);
    let gs = painter.layout_no_wrap(label.to_owned(), font_bold(13.0), text_shadow);
    let text_pos = draw_rect.center() - gs.size() * 0.5;
    painter.galley(text_pos + shadow_off, gs, text_shadow);
    let g = painter.layout_no_wrap(label.to_owned(), font_bold(13.0), fg);
    painter.galley(text_pos, g, fg);

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, 8.0, player_live_accent(&ctx));
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

pub(crate) fn render_next_episode_card(
    ctx: &egui::Context,
    full_rect: Rect,
    ep: &EpisodeItem,
    rem_secs: f32,
    osd_alpha: f32,
    dt: f32,
) -> Option<NextEpCardAction> {
    let reduced = is_reduced_motion(ctx);
    let anim_id = egui::Id::new("next_ep_card_enter_v2");
    let frame_nr = ctx.cumulative_pass_nr();
    let mut raw_t = ctx.data_mut(|d| {
        let (prev_t, prev_frame) = d.get_temp::<(f32, u64)>(anim_id).unwrap_or((0.0, 0));
        if frame_nr.saturating_sub(prev_frame) > 1 {
            0.0_f32
        } else {
            prev_t
        }
    });
    if reduced {
        raw_t = 1.0;
    } else {
        raw_t = (raw_t + (dt.max(0.0) / 0.22)).clamp(0.0, 1.0);
        if raw_t < 1.0 {
            ctx.request_repaint();
        }
    }
    ctx.data_mut(|d| d.insert_temp(anim_id, (raw_t, frame_nr)));

    let vis = if reduced { 1.0 } else { ease_out_quint(raw_t) };
    if vis <= 0.005 {
        return None;
    }
    let translate_y = if reduced { 0.0 } else { (1.0 - vis) * 8.0 };
    let bottom_offset = player_overlay_bottom_offset(osd_alpha);

    // Soft transparent-to-dark bottom-right corner gradient scrim painted directly onto a
    // strictly non-interactive overlay layer so every pixel outside the compact buttons passes
    // clicks straight through to the video/scrubber.
    let scrim_w = 480.0_f32.min(full_rect.width());
    let scrim_h = (280.0 + (bottom_offset - OVERLAY_BOTTOM_BASE)).min(full_rect.height());
    let scrim_rect = Rect::from_min_max(
        Pos2::new(
            (full_rect.right() - scrim_w).max(full_rect.left()),
            (full_rect.bottom() - scrim_h).max(full_rect.top()),
        ),
        full_rect.max,
    );
    let scrim_painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Middle,
        egui::Id::new("player_next_episode_scrim"),
    ));
    paint_up_next_corner_scrim(&scrim_painter, scrim_rect, vis);

    let mut action: Option<NextEpCardAction> = None;
    let linear_progress = (1.0 - (rem_secs / 5.0)).clamp(0.0, 1.0);
    let countdown_secs = rem_secs.ceil().clamp(1.0, 5.0) as u32;

    let ep_lbl = format!(
        "S{}:E{} · {}",
        ep.season_number,
        ep.episode_number,
        crate::theme::truncate_chars(&ep.name, 30)
    );
    let countdown_lbl = format!("in {}s", countdown_secs);

    egui::Area::new(egui::Id::new("player_next_episode_card"))
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            Vec2::new(-OVERLAY_RIGHT_INSET, -bottom_offset + translate_y),
        )
        .fade_in(false)
        .constrain(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_opacity(vis);

            let lang = ctx
                .data(|d| d.get_temp::<String>(egui::Id::new("velvet_live_app_language")))
                .unwrap_or_else(|| "en".to_owned());
            let up_next_lbl = crate::i18n::tr(&lang, "player.up_next").to_uppercase();
            let next_ep_lbl = crate::i18n::tr(&lang, "player.next_episode");
            let cancel_lbl = crate::i18n::tr(&lang, "player.cancel");

            // Compute exact compact width so the interactive Area hugs ONLY the text & buttons
            // and stays cleanly inset from the right edge without expanding to egui's default Area width.
            let title_w = ui
                .painter()
                .layout_no_wrap(ep_lbl.clone(), font_bold(17.0), Color32::WHITE)
                .size()
                .x;
            let next_btn_lbl_w = ui
                .painter()
                .layout_no_wrap(next_ep_lbl.to_owned(), font_bold(13.5), Color32::WHITE)
                .size()
                .x;
            let cancel_btn_lbl_w = ui
                .painter()
                .layout_no_wrap(cancel_lbl.to_owned(), font_bold(13.0), Color32::WHITE)
                .size()
                .x;
            let next_btn_w = (14.0 + 8.0 + next_btn_lbl_w + 36.0).ceil().max(156.0);
            let cancel_btn_w = (cancel_btn_lbl_w + 32.0).ceil().max(84.0);
            let buttons_w = next_btn_w + 10.0 + cancel_btn_w;
            let compact_w = title_w
                .max(buttons_w)
                .ceil()
                .min((full_rect.width() - 2.0 * OVERLAY_RIGHT_INSET).max(250.0));
            ui.set_max_width(compact_w);

            let text_shadow = Color32::from_rgba_unmultiplied(
                0,
                0,
                0,
                (200.0 * vis).round().clamp(0.0, 255.0) as u8,
            );
            let shadow_off = Vec2::new(0.0, 1.0);

            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;

                // Eyebrow line: right-aligned tracked uppercase "UP NEXT · in Xs" with 1px dark drop shadow
                let (eyebrow_rect, _) =
                    ui.allocate_exact_size(Vec2::new(compact_w, 16.0), egui::Sense::hover());
                {
                    let p = ui.painter();
                    let cd_color = Color32::from_rgba_unmultiplied(255, 255, 255, 196);
                    let dot_color = Color32::from_rgba_unmultiplied(255, 255, 255, 152);
                    let up_color = Color32::from_rgba_unmultiplied(255, 255, 255, 224);

                    let cd_g = p.layout_no_wrap(countdown_lbl.clone(), font_regular(11.5), cd_color);
                    let cd_sh =
                        p.layout_no_wrap(countdown_lbl.clone(), font_regular(11.5), text_shadow);
                    let dot_g = p.layout_no_wrap("·".to_owned(), font_regular(11.5), dot_color);
                    let dot_sh = p.layout_no_wrap("·".to_owned(), font_regular(11.5), text_shadow);

                    let mut up_job = egui::text::LayoutJob::default();
                    up_job.append(
                        &up_next_lbl,
                        0.0,
                        egui::TextFormat {
                            font_id: font_bold(11.0),
                            color: up_color,
                            extra_letter_spacing: 1.6,
                            ..Default::default()
                        },
                    );
                    let mut up_sh_job = egui::text::LayoutJob::default();
                    up_sh_job.append(
                        &up_next_lbl,
                        0.0,
                        egui::TextFormat {
                            font_id: font_bold(11.0),
                            color: text_shadow,
                            extra_letter_spacing: 1.6,
                            ..Default::default()
                        },
                    );
                    let up_g = p.layout_job(up_job);
                    let up_sh = p.layout_job(up_sh_job);

                    let gap = 6.0_f32;
                    let cy = eyebrow_rect.center().y;
                    let cd_x = eyebrow_rect.right() - cd_g.size().x;
                    let dot_x = cd_x - gap - dot_g.size().x;
                    let up_x = dot_x - gap - up_g.size().x;

                    let cd_pos = Pos2::new(cd_x, cy - cd_g.size().y * 0.5);
                    let dot_pos = Pos2::new(dot_x, cy - dot_g.size().y * 0.5);
                    let up_pos = Pos2::new(up_x, cy - up_g.size().y * 0.5);

                    p.galley(up_pos + shadow_off, up_sh, text_shadow);
                    p.galley(up_pos, up_g, up_color);
                    p.galley(dot_pos + shadow_off, dot_sh, text_shadow);
                    p.galley(dot_pos, dot_g, dot_color);
                    p.galley(cd_pos + shadow_off, cd_sh, text_shadow);
                    p.galley(cd_pos, cd_g, cd_color);
                }

                ui.add_space(4.0);
                // Episode title with crisp 1px dark drop shadow
                let (title_rect, _) =
                    ui.allocate_exact_size(Vec2::new(compact_w, 22.0), egui::Sense::hover());
                {
                    let p = ui.painter();
                    let title_g = p.layout_no_wrap(ep_lbl.clone(), font_bold(17.0), Color32::WHITE);
                    let title_sh =
                        p.layout_no_wrap(ep_lbl.clone(), font_bold(17.0), text_shadow);
                    let title_pos = Pos2::new(
                        title_rect.right() - title_g.size().x,
                        title_rect.center().y - title_g.size().y * 0.5,
                    );
                    p.galley(title_pos + shadow_off, title_sh, text_shadow);
                    p.galley(title_pos, title_g, Color32::WHITE);
                }

                ui.add_space(12.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(compact_w, 38.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if up_next_ghost_btn(ui, "next_ep_cancel", cancel_lbl, vis, dt).clicked() {
                            action = Some(NextEpCardAction::Cancel);
                        }
                        if up_next_primary_btn(
                            ui,
                            "next_ep_play_now",
                            next_ep_lbl,
                            linear_progress,
                            vis,
                            dt,
                        )
                        .clicked()
                        {
                            action = Some(NextEpCardAction::PlayNow);
                        }
                    },
                );
            });
        });

    action
}

pub(crate) fn render_shortcuts_overlay(
    ctx: &egui::Context,
    full_rect: Rect,
    seek_step_secs: u32,
) -> bool {
    // Strictly 0 ms zero-animation toggle per MOTION_SPEC.md & QUALITY_GATES.md
    let step = velvet_core::store::sanitize_seek_step_secs(seek_step_secs);
    let mut should_close = false;

    let surface_theme = ctx
        .data(|d| d.get_temp::<String>(egui::Id::new("velvet_live_surface_theme")))
        .unwrap_or_else(|| "pure_black".to_owned());
    let scrim_col = surface_scrim_color(&surface_theme);
    let modal_bg = surface_elevated_color(&surface_theme);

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
                Color32::from_rgba_unmultiplied(scrim_col.r(), scrim_col.g(), scrim_col.b(), 168),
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
                Color32::from_rgba_unmultiplied(modal_bg.r(), modal_bg.g(), modal_bg.b(), 240),
            );

            let inner = card_rect.shrink(24.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_min_size(inner.size());
                ui.set_max_size(inner.size());

                let sc_lang = ctx
                    .data(|d| d.get_temp::<String>(egui::Id::new("velvet_live_app_language")))
                    .unwrap_or_else(|| "en".to_owned());
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(crate::i18n::tr(&sc_lang, "player.shortcuts_title"))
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
                                cinema_white_glass(26)
                            } else {
                                cinema_white_glass(12)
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

                let seek_desc = format!(
                    "{}{step}s",
                    crate::i18n::tr(&sc_lang, "player.shortcut_seek_prefix")
                );
                let left_items: [(&str, &str); 8] = [
                    (
                        "Space / K",
                        crate::i18n::tr(&sc_lang, "player.shortcut_play_pause"),
                    ),
                    ("Left / Right / J / L", &seek_desc),
                    (
                        "Shift + Left / Right",
                        crate::i18n::tr(&sc_lang, "player.shortcut_seek_30"),
                    ),
                    (
                        "0 – 9",
                        crate::i18n::tr(&sc_lang, "player.shortcut_jump_pct"),
                    ),
                    (
                        ", / .",
                        crate::i18n::tr(&sc_lang, "player.shortcut_frame_step"),
                    ),
                    (
                        "[ / ] / Backspace",
                        crate::i18n::tr(&sc_lang, "player.shortcut_speed"),
                    ),
                    (
                        "S",
                        crate::i18n::tr(&sc_lang, "player.shortcut_skip_intro"),
                    ),
                    ("N", crate::i18n::tr(&sc_lang, "player.shortcut_next_ep")),
                ];
                let right_items: [(&str, &str); 9] = [
                    (
                        "Up / Down",
                        crate::i18n::tr(&sc_lang, "player.shortcut_volume"),
                    ),
                    ("M", crate::i18n::tr(&sc_lang, "player.shortcut_mute")),
                    (
                        "A",
                        crate::i18n::tr(&sc_lang, "player.shortcut_cycle_audio"),
                    ),
                    (
                        "C",
                        crate::i18n::tr(&sc_lang, "player.shortcut_toggle_subs"),
                    ),
                    (
                        "Z / X",
                        crate::i18n::tr(&sc_lang, "player.shortcut_sub_sync"),
                    ),
                    (
                        "P",
                        crate::i18n::tr(&sc_lang, "player.shortcut_mini_player"),
                    ),
                    ("I", crate::i18n::tr(&sc_lang, "player.shortcut_stats")),
                    (
                        "F / F11",
                        crate::i18n::tr(&sc_lang, "player.shortcut_fullscreen"),
                    ),
                    (
                        "? / Esc",
                        crate::i18n::tr(&sc_lang, "player.shortcut_close"),
                    ),
                ];

                ui.columns(2, |cols| {
                    cols[0].label(
                        egui::RichText::new(crate::i18n::tr(
                            &sc_lang,
                            "player.shortcuts_group_playback",
                        ))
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
                        egui::RichText::new(crate::i18n::tr(
                            &sc_lang,
                            "player.shortcuts_group_audio_view",
                        ))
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
            CornerRadius::same(6),
            cinema_white_glass(14),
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
    let active_e = animate_exp_bool(&ctx, id.with("act"), active, 22.0, 16.0, dt);
    let size = Vec2::splat(34.0);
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
    let fill_a = ((14.0 * hover_e).max(24.0 * active_e) * osd_alpha).round() as u8;
    let fg_a = ((225.0 + 30.0 * hover_e.max(active_e)) * osd_alpha).round() as u8;
    let base_fg = Color32::from_rgba_unmultiplied(255, 255, 255, fg_a);
    let fg = lerp_color(base_fg, with_alpha(player_live_accent(&ctx), osd_alpha), active_e);
    let painter = ui.painter();
    if fill_a > 0 {
        painter.rect_filled(
            draw_rect,
            CornerRadius::same(crate::theme::BTN_RADIUS as u8),
            cinema_white_glass(fill_a),
        );
    }
    paint_icon(
        painter,
        Rect::from_center_size(draw_rect.center(), Vec2::splat(15.5 * scale)),
        icon,
        fg,
    );
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn sync_nudge_btn(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    rest_alpha: u8,
    hover_alpha: u8,
    quiet: bool,
    dt: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(salt);
    let probe = ui.painter().layout_no_wrap(
        label.to_owned(),
        font_regular(12.0),
        Color32::from_rgba_unmultiplied(235, 235, 240, 235),
    );
    let sz = Vec2::new((probe.size().x + 16.0).max(46.0), 26.0);
    let (rect, resp) = ui.allocate_exact_size(sz, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.025 * press_e));
    let alpha = ((rest_alpha as f32) + ((hover_alpha as f32) - (rest_alpha as f32)) * hover_e)
        .round()
        .clamp(0.0, 255.0) as u8;
    let painter = ui.painter();
    if alpha > 0 {
        painter.rect_filled(draw_rect, CornerRadius::same(6), cinema_white_glass(alpha));
    }
    let rest_fg = if quiet {
        Palette::INK_SECONDARY
    } else {
        Color32::from_rgba_unmultiplied(235, 235, 240, 235)
    };
    let fg = lerp_color(rest_fg, Color32::WHITE, hover_e);
    let g = painter.layout_no_wrap(label.to_owned(), font_regular(12.0), fg);
    painter.galley(draw_rect.center() - g.size() * 0.5, g, fg);
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn server_quality_group_label(q: &str) -> &'static str {
    match q.trim() {
        "4K" | "2160p" => "4K",
        "1440p" | "2K" => "1440p",
        "1080p" => "1080p",
        "720p" => "720p",
        _ => "SD",
    }
}

fn filter_and_sort_server_sources(
    sources: &[StreamSource],
    filter: ServerSourceFilter,
) -> Vec<StreamSource> {
    let mut out: Vec<StreamSource> = sources
        .iter()
        .filter(|s| filter.matches(s))
        .cloned()
        .collect();
    out.sort_by(|a, b| {
        let qa = quality_rank(server_quality_group_label(&a.quality));
        let qb = quality_rank(server_quality_group_label(&b.quality));
        let na = velvet_core::native_cdn::is_native_cdn_source(a);
        let nb = velvet_core::native_cdn::is_native_cdn_source(b);
        qb.cmp(&qa)
            .then_with(|| b.is_http_cdn.cmp(&a.is_http_cdn))
            .then_with(|| nb.cmp(&na))
            .then_with(|| b.is_debrid_cached.cmp(&a.is_debrid_cached))
            .then_with(|| b.score.cmp(&a.score))
            .then_with(|| b.seeders.cmp(&a.seeders))
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

fn is_same_stream_source(a: &StreamSource, b: &StreamSource) -> bool {
    if !a.id.is_empty() && !b.id.is_empty() && a.id == b.id {
        return true;
    }
    if !a.info_hash.trim().is_empty()
        && !b.info_hash.trim().is_empty()
        && a.info_hash.eq_ignore_ascii_case(&b.info_hash)
        && (a.file_idx == b.file_idx || a.file_idx.is_none() || b.file_idx.is_none())
    {
        return true;
    }
    if let (Some(ua), Some(ub)) = (a.direct_url.as_deref(), b.direct_url.as_deref())
        && !ua.trim().is_empty()
        && ua.trim() == ub.trim()
    {
        return true;
    }
    false
}

fn format_source_size(src: &StreamSource) -> Option<String> {
    if let Some(lbl) = src
        .size_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "-")
    {
        return Some(lbl.to_owned());
    }
    let bytes = src.size_bytes?;
    if bytes == 0 {
        return None;
    }
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        Some(format!("{gb:.2} GB"))
    } else {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        Some(format!("{mb:.0} MB"))
    }
}

fn server_source_host_label(src: &StreamSource) -> String {
    if src.is_http_cdn {
        src.http_backend_name
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(&src.provider)
            .to_owned()
    } else if src.is_debrid_cached {
        match src.debrid_provider {
            Some(prov) => format!("{} · {}", prov.display_name(), src.provider),
            None => format!("Debrid · {}", src.provider),
        }
    } else {
        src.provider.clone()
    }
}

#[derive(Clone, Copy)]
struct ServerSidebarAnimState {
    raw_t: f32,
    last_frame: u64,
}

fn server_sidebar_open_t(ctx: &egui::Context, open: bool, dt: f32) -> f32 {
    let anim_id = egui::Id::new("player_server_sidebar_anim");
    let frame = ctx.cumulative_pass_nr();
    if is_reduced_motion(ctx) {
        let raw_t = if open { 1.0 } else { 0.0 };
        ctx.data_mut(|d| {
            d.insert_temp(
                anim_id,
                ServerSidebarAnimState {
                    raw_t,
                    last_frame: frame,
                },
            );
        });
        return raw_t;
    }

    let prev = ctx
        .data(|d| d.get_temp::<ServerSidebarAnimState>(anim_id))
        .map(|s| {
            if frame > s.last_frame.saturating_add(1) {
                0.0
            } else {
                s.raw_t
            }
        })
        .unwrap_or(0.0);

    let dt_clamped = dt.clamp(0.001, 0.05);
    let target = if open { 1.0 } else { 0.0 };
    let next = if open {
        (prev + dt_clamped / 0.20).min(1.0)
    } else {
        (prev - dt_clamped / 0.16).max(0.0)
    };
    ctx.data_mut(|d| {
        d.insert_temp(
            anim_id,
            ServerSidebarAnimState {
                raw_t: next,
                last_frame: frame,
            },
        );
    });
    if (next - target).abs() > 0.001 {
        ctx.request_repaint();
    }
    if open {
        ease_out_quint(next)
    } else {
        1.0 - ease_out_quint(1.0 - next)
    }
}

fn server_sidebar_snap_closed(ctx: &egui::Context) {
    let anim_id = egui::Id::new("player_server_sidebar_anim");
    let frame = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(
            anim_id,
            ServerSidebarAnimState {
                raw_t: 0.0,
                last_frame: frame,
            },
        );
    });
}

fn server_resolution_group_color(grp: &str) -> Color32 {
    match grp {
        "4K" => Color32::from_rgb(181, 140, 146),     // #b58c92 muted rose
        "1440p" => Color32::from_rgb(168, 156, 184),  // muted lavender
        "1080p" => Color32::from_rgb(150, 165, 186),  // #96a5ba muted silver-blue
        "720p" => Color32::from_rgb(139, 149, 165),   // #8b95a5 muted slate
        _ => Color32::from_rgb(124, 132, 146),
    }
}

fn server_resolution_logo_color(grp: &str) -> Color32 {
    match grp {
        "4K" => Color32::from_rgb(197, 140, 147),     // #c58c93 muted rose
        "1440p" => Color32::from_rgb(176, 162, 194),  // muted lavender
        "1080p" => Color32::from_rgb(154, 169, 190),  // #9aa9be muted silver-blue
        "720p" => Color32::from_rgb(140, 150, 166),   // #8c96a6 muted slate
        _ => Color32::from_rgb(125, 133, 148),
    }
}

fn server_sidebar_close_btn(ui: &mut egui::Ui, accent: Color32, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id("server_sidebar_close_btn");
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::click());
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
    let rest_bg = Color32::from_rgba_unmultiplied(26, 28, 33, 188); // #1a1c21 semi-transparent
    let hov_bg = Color32::from_rgba_unmultiplied(36, 39, 46, 222); // #24272e subtle hover
    let bg = lerp_color(rest_bg, hov_bg, hover_e);
    let border = Color32::from_rgba_unmultiplied(255, 255, 255, (15.0 + 18.0 * hover_e).round() as u8);
    let painter = ui.painter();
    painter.circle(
        draw_rect.center(),
        draw_rect.width() * 0.5,
        bg,
        Stroke::new(1.0_f32, border),
    );
    let fg = lerp_color(Color32::from_rgb(155, 161, 173), Color32::WHITE, hover_e);
    paint_icon(
        painter,
        Rect::from_center_size(draw_rect.center(), Vec2::splat(14.0 * scale)),
        Icon::Close,
        fg,
    );
    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, draw_rect.width() * 0.5, accent);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text("Close (Esc)")
}

fn render_server_group_header(
    ui: &mut egui::Ui,
    grp: &str,
    count: usize,
    collapsed: bool,
    width: f32,
    dt: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(("server_group_header", grp));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), egui::Sense::click());
    let hovered = resp.hovered();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let painter = ui.painter();

    let tier_col = server_resolution_group_color(grp);
    let label_col = lerp_color(tier_col, Color32::from_rgb(236, 238, 242), 0.14 * hover_e);
    let tier_g = painter.layout_no_wrap(grp.to_owned(), font_bold(12.5), label_col);
    let tier_y = rect.center().y - tier_g.size().y * 0.5;
    let count_x = rect.left() + 2.0 + tier_g.size().x + 8.0;
    painter.galley(Pos2::new(rect.left() + 2.0, tier_y), tier_g, label_col);

    let hdr_lang = ctx
        .data(|d| d.get_temp::<String>(egui::Id::new("velvet_live_app_language")))
        .unwrap_or_else(|| "en".to_owned());
    let count_text = format!(
        "{} {}",
        count,
        crate::i18n::tr(
            &hdr_lang,
            if count == 1 {
                "player.server_singular"
            } else {
                "player.server_plural"
            }
        )
    );
    let count_col = Color32::from_rgb(82, 87, 97); // #525761
    let count_g = painter.layout_no_wrap(count_text, font_regular(12.0), count_col);
    let count_y = rect.center().y - count_g.size().y * 0.5;
    painter.galley(Pos2::new(count_x, count_y), count_g, count_col);

    let chev_col = lerp_color(
        Color32::from_rgb(95, 101, 112), // #5f6570
        Color32::from_rgb(155, 161, 173),
        hover_e,
    );
    paint_icon(
        painter,
        Rect::from_center_size(
            Pos2::new(rect.right() - 8.0, rect.center().y),
            Vec2::splat(12.0),
        ),
        if collapsed {
            Icon::ChevronRight
        } else {
            Icon::ChevronDown
        },
        chev_col,
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

fn layout_hdr_typographic(painter: &egui::Painter, raw_hdr: &str) -> std::sync::Arc<egui::Galley> {
    let hdr_gold = Color32::from_rgb(185, 169, 134); // #b9a986 muted warm gold
    let slash_col = Color32::from_rgb(109, 100, 85); // #6d6455
    let mut job = egui::text::LayoutJob::default();
    let trimmed = raw_hdr.trim();
    if let Some((lhs, rhs)) = trimmed
        .split_once(" / ")
        .or_else(|| trimmed.split_once(" + "))
        .or_else(|| trimmed.split_once('/'))
    {
        job.append(
            lhs.trim(),
            0.0,
            egui::TextFormat {
                font_id: font_bold(10.5),
                color: hdr_gold,
                ..Default::default()
            },
        );
        job.append(
            " / ",
            0.0,
            egui::TextFormat {
                font_id: font_regular(10.5),
                color: slash_col,
                ..Default::default()
            },
        );
        job.append(
            rhs.trim(),
            0.0,
            egui::TextFormat {
                font_id: font_bold(10.5),
                color: hdr_gold,
                ..Default::default()
            },
        );
    } else {
        job.append(
            trimmed,
            0.0,
            egui::TextFormat {
                font_id: font_bold(10.5),
                color: hdr_gold,
                ..Default::default()
            },
        );
    }
    painter.layout_job(job)
}

fn render_server_chooser_card(
    ui: &mut egui::Ui,
    idx: usize,
    src: &StreamSource,
    is_active: bool,
    width: f32,
    dt: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let accent = player_live_accent(&ctx);
    let reduced = is_reduced_motion(&ctx);
    let id = ui.make_persistent_id(("server_chooser_card", idx, &src.id));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 94.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 20.0, 16.0, dt);
    let press_e = if reduced {
        0.0
    } else {
        animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt)
    };
    let scale = 1.0 - 0.015 * press_e; // scale(0.985) press feedback
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let painter = ui.painter();

    // Semi-transparent minimalist card surface & hairline border
    let rest_bg = Color32::from_rgba_unmultiplied(23, 25, 30, 168); // #17191e @ 168
    let hover_bg = Color32::from_rgba_unmultiplied(29, 32, 39, 205); // #1d2027 @ 205
    let active_bg = Color32::from_rgba_unmultiplied(31, 35, 44, 218); // #1f232c @ 218
    let bg = if is_active {
        lerp_color(active_bg, Color32::from_rgba_unmultiplied(35, 40, 50, 228), hover_e)
    } else {
        lerp_color(rest_bg, hover_bg, hover_e)
    };
    painter.rect_filled(draw_rect, CornerRadius::same(14), bg);

    // Generous internal padding: 16px vertical x 18px horizontal
    let pad_x = 18.0_f32;
    let pad_y = 16.0_f32;
    let left_x = draw_rect.left() + pad_x;
    let right_icon_reserve = 36.0_f32;
    let content_right_x = (draw_rect.right() - right_icon_reserve).max(left_x + 80.0);
    let text_max_w = (content_right_x - left_x).max(80.0);

    // Row 1 — Boxless typographic logos (NO background boxes/pills!)
    let row1_y = draw_rect.top() + pad_y;
    let mut x = left_x;
    let q_lbl = server_quality_group_label(&src.quality);
    let q_col = server_resolution_logo_color(q_lbl);
    let res_g = painter.layout_no_wrap(q_lbl.to_owned(), font_bold(11.0), q_col);
    let row1_h = res_g.size().y;
    let row1_mid_y = row1_y + row1_h * 0.5;
    let res_w = res_g.size().x;
    painter.galley(Pos2::new(x, row1_y), res_g, q_col);
    x += res_w + 9.0;

    if let Some(hdr) = src.hdr.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let hdr_g = layout_hdr_typographic(painter, hdr);
        let hdr_w = hdr_g.size().x;
        let hdr_y = row1_mid_y - hdr_g.size().y * 0.5;
        if x + hdr_w <= content_right_x {
            painter.galley(Pos2::new(x, hdr_y), hdr_g, Color32::WHITE);
            x += hdr_w + 9.0;
        }
    }

    // Thin 1px x 9px vertical hairline divider
    if x + 10.0 < content_right_x {
        painter.line_segment(
            [Pos2::new(x, row1_mid_y - 4.5), Pos2::new(x, row1_mid_y + 4.5)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
        );
        x += 10.0;
    }

    // Plain muted feature text (e.g. CDN · HEVC · MULTI)
    let mut feat_parts: Vec<&str> = Vec::with_capacity(3);
    if src.is_http_cdn {
        feat_parts.push("CDN");
    } else if src.is_debrid_cached {
        feat_parts.push("Debrid");
    } else {
        feat_parts.push("P2P");
    }
    if let Some(codec) = src
        .codec
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        feat_parts.push(codec);
    }
    if src.is_multi_audio || !src.dub_langs.is_empty() {
        feat_parts.push("MULTI");
    }
    let feat_str = feat_parts.join(" · ");
    let feat_rem_w = (content_right_x - x).max(0.0);
    if feat_rem_w > 18.0 {
        let feat_col = Color32::from_rgb(95, 101, 112); // #5f6570
        let max_feat_chars = ((feat_rem_w / 6.2).floor() as usize).clamp(6, 48);
        let feat_g = painter.layout_no_wrap(
            truncate_chars(&feat_str, max_feat_chars),
            font_regular(11.0),
            feat_col,
        );
        let feat_clip = Rect::from_min_max(
            Pos2::new(x, row1_y - 2.0),
            Pos2::new(content_right_x, row1_y + row1_h + 4.0),
        );
        painter.with_clip_rect(feat_clip).galley(
            Pos2::new(x, row1_mid_y - feat_g.size().y * 0.5),
            feat_g,
            feat_col,
        );
    }

    // Row 2 — Filename / Title (single-line truncated with ellipsis in #eceef2)
    let row2_y = row1_y + row1_h + 8.0;
    let raw_label = src
        .filename
        .as_deref()
        .unwrap_or(&src.title)
        .lines()
        .next()
        .unwrap_or(&src.title);
    let title_col = Color32::from_rgb(236, 238, 242); // #eceef2
    let max_title_chars = ((text_max_w / 7.3).floor() as usize).clamp(16, 56);
    let title_g = painter.layout_no_wrap(
        truncate_chars(raw_label, max_title_chars),
        font_bold(13.5),
        title_col,
    );
    let title_h = title_g.size().y;
    let title_clip = Rect::from_min_max(
        Pos2::new(left_x, row2_y - 1.0),
        Pos2::new(content_right_x, row2_y + title_h + 2.0),
    );
    painter
        .with_clip_rect(title_clip)
        .galley(Pos2::new(left_x, row2_y), title_g, title_col);

    // Row 3 — Muted Bottom Metadata (Audio in sage #869990 · Size #858b97 · Seeders/Provider)
    let row3_y = row2_y + title_h + 6.0;
    let audio_col = Color32::from_rgb(134, 153, 144); // #869990 muted sage
    let size_col = Color32::from_rgb(133, 139, 151); // #858b97
    let seeders_col = Color32::from_rgb(140, 147, 160); // #8c93a0
    let provider_col = Color32::from_rgb(157, 163, 175); // #9da3af
    let dot_col = Color32::from_rgb(69, 74, 83); // #454a53

    let mut meta_segments: Vec<(String, Color32)> = Vec::with_capacity(4);
    if let Some(audio) = src
        .audio
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        meta_segments.push((audio.to_owned(), audio_col));
    }
    if let Some(sz) = format_source_size(src) {
        meta_segments.push((sz, size_col));
    }
    if !src.is_http_cdn && !src.is_debrid_cached {
        meta_segments.push((format!("{} seeders", src.seeders), seeders_col));
    }
    let host_lbl = server_source_host_label(src);
    if !host_lbl.trim().is_empty() {
        meta_segments.push((host_lbl, provider_col));
    }

    let max_meta_chars = ((text_max_w / 6.3).floor() as usize).clamp(20, 62);
    let mut used_chars = 0usize;
    let mut meta_job = egui::text::LayoutJob::default();
    for (seg_idx, (seg_txt, seg_col)) in meta_segments.into_iter().enumerate() {
        let sep_len = if seg_idx > 0 { 3 } else { 0 };
        if used_chars + sep_len >= max_meta_chars {
            break;
        }
        if seg_idx > 0 {
            meta_job.append(
                " · ",
                0.0,
                egui::TextFormat {
                    font_id: font_regular(12.0),
                    color: dot_col,
                    ..Default::default()
                },
            );
            used_chars += sep_len;
        }
        let rem = max_meta_chars.saturating_sub(used_chars);
        let display_seg = truncate_chars(&seg_txt, rem.max(4));
        used_chars += display_seg.chars().count();
        meta_job.append(
            &display_seg,
            0.0,
            egui::TextFormat {
                font_id: font_regular(12.0),
                color: seg_col,
                ..Default::default()
            },
        );
    }
    let meta_g = painter.layout_job(meta_job);
    let meta_clip = Rect::from_min_max(
        Pos2::new(left_x, row3_y - 1.0),
        Pos2::new(content_right_x, draw_rect.bottom() - 4.0),
    );
    painter
        .with_clip_rect(meta_clip)
        .galley(Pos2::new(left_x, row3_y), meta_g, Color32::WHITE);

    // Subtle right play/chevron triangle
    let icon_col = if is_active {
        Color32::from_rgb(193, 202, 216) // #c1cad8
    } else {
        lerp_color(
            Color32::from_rgb(74, 80, 90),   // #4a505a
            Color32::from_rgb(155, 161, 173), // #9ba1ad
            hover_e,
        )
    };
    let icon_shift = if reduced { 0.0 } else { 2.0 * hover_e };
    paint_icon(
        painter,
        Rect::from_center_size(
            Pos2::new(draw_rect.right() - 20.0 + icon_shift, draw_rect.center().y),
            Vec2::splat(10.5),
        ),
        Icon::Play,
        icon_col,
    );

    if resp.has_focus() {
        paint_focus_ring(painter, draw_rect, 14.0, accent);
    }
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}

#[allow(clippy::too_many_arguments)]
fn render_server_chooser_overlay(
    ctx: &egui::Context,
    full_rect: Rect,
    title: &str,
    episode: Option<&EpisodeItem>,
    available_sources: &[StreamSource],
    active_source: &StreamSource,
    filter: ServerSourceFilter,
    _surface_theme: &str,
    is_open: bool,
    open_t: f32,
    dt: f32,
) -> Option<ServerChooserAction> {
    let t = open_t.clamp(0.0, 1.0);
    if t <= 0.005 {
        return None;
    }

    let mut action: Option<ServerChooserAction> = None;
    let accent = player_live_accent(ctx);
    let reduced = is_reduced_motion(ctx);

    let dd_open_id = egui::Id::new("player_server_filter_dd_open");
    let dd_anim_id = egui::Id::new("player_server_filter_dd_anim");
    let collapsed_id = egui::Id::new("player_server_collapsed_groups");
    let mut dd_open = if is_open {
        ctx.data(|d| d.get_temp::<bool>(dd_open_id)).unwrap_or(false)
    } else {
        false
    };
    let dd_was_open = dd_open;
    let mut collapsed_groups = ctx
        .data(|d| d.get_temp::<HashSet<String>>(collapsed_id))
        .unwrap_or_default();

    if is_open && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        if dd_open {
            dd_open = false;
            glass_dropdown_snap_closed(ctx, dd_anim_id);
        } else {
            server_sidebar_snap_closed(ctx);
            action = Some(ServerChooserAction::Back);
        }
    }

    let all_count = available_sources.len();
    let cdn_count = available_sources
        .iter()
        .filter(|s| ServerSourceFilter::Cdn.matches(s))
        .count();
    let debrid_count = available_sources
        .iter()
        .filter(|s| ServerSourceFilter::Debrid.matches(s))
        .count();
    let p2p_count = available_sources
        .iter()
        .filter(|s| ServerSourceFilter::P2p.matches(s))
        .count();

    let filtered = filter_and_sort_server_sources(available_sources, filter);
    let sidebar_w = 432.0_f32.min((full_rect.width() - 28.0).max(260.0));
    let sidebar_h = (full_rect.height() - 28.0).max(200.0);
    let slide_x = if reduced { 0.0 } else { 28.0 * (1.0 - t) };
    let sidebar_rect = Rect::from_min_size(
        Pos2::new(
            full_rect.right() - 14.0 - sidebar_w + slide_x,
            full_rect.top() + 14.0,
        ),
        Vec2::new(sidebar_w, sidebar_h),
    );

    let mut trigger_rect: Option<Rect> = None;
    let mut scrim_clicked = false;

    egui::Area::new(egui::Id::new("player_server_chooser"))
        .fixed_pos(full_rect.min)
        .default_size(full_rect.size())
        .fade_in(false)
        .constrain(false)
        .interactable(is_open)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let scrim_sense = if is_open {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let (bg_rect, bg_resp) = ui.allocate_exact_size(full_rect.size(), scrim_sense);
            ui.painter().rect_filled(
                bg_rect,
                0.0,
                Color32::from_black_alpha((48.0 * t).round().clamp(0.0, 255.0) as u8),
            );
            if is_open
                && bg_resp.clicked()
                && !bg_resp
                    .interact_pointer_pos()
                    .is_some_and(|p| sidebar_rect.contains(p))
            {
                scrim_clicked = true;
            }

            let panel_frame = egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(
                    17,
                    18,
                    21,
                    (176.0 * t).round().clamp(0.0, 255.0) as u8,
                ))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::ZERO)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 14],
                    blur: 36,
                    spread: 0,
                    color: Color32::from_black_alpha((128.0 * t).round().clamp(0.0, 255.0) as u8),
                });

            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(sidebar_rect), |ui| {
                ui.set_min_size(sidebar_rect.size());
                ui.set_max_size(sidebar_rect.size());
                ui.multiply_opacity(t);

                panel_frame.show(ui, |ui| {
                    ui.set_width(sidebar_w);
                    ui.set_min_height(sidebar_h);
                    ui.spacing_mut().item_spacing.y = 0.0;

                    let inner_w = (sidebar_w - 44.0).max(200.0);

                    // Header: padding 20px 22px 12px
                    egui::Frame::NONE
                        .inner_margin(egui::Margin {
                            left: 22,
                            right: 22,
                            top: 20,
                            bottom: 12,
                        })
                        .show(ui, |ui| {
                            ui.set_width(inner_w);
                            let sub_text = match episode {
                                Some(ep) => {
                                    format!("{title} · S{}:E{}", ep.season_number, ep.episode_number)
                                }
                                None => title.to_owned(),
                            };
                            let max_sub_chars =
                                (((inner_w - 48.0) / 6.7).floor() as usize).clamp(18, 48);

                            let sb_lang = ctx
                                .data(|d| {
                                    d.get_temp::<String>(egui::Id::new("velvet_live_app_language"))
                                })
                                .unwrap_or_else(|| "en".to_owned());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(crate::i18n::tr(
                                            &sb_lang,
                                            "player.servers_title",
                                        ))
                                        .font(font_bold(19.0))
                                        .color(Color32::from_rgb(236, 238, 242)),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new(truncate_chars(
                                            &sub_text,
                                            max_sub_chars,
                                        ))
                                        .font(font_regular(13.0))
                                        .color(Color32::from_rgb(139, 145, 157)),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::TOP),
                                    |ui| {
                                        if server_sidebar_close_btn(ui, accent, dt).clicked() {
                                            dd_open = false;
                                            action = Some(ServerChooserAction::Back);
                                        }
                                    },
                                );
                            });
                        });

                    // Filter row: padding 4px 22px 14px
                    egui::Frame::NONE
                        .inner_margin(egui::Margin {
                            left: 22,
                            right: 22,
                            top: 4,
                            bottom: 14,
                        })
                        .show(ui, |ui| {
                            ui.set_width(inner_w);
                            let sb_lang = ctx
                                .data(|d| {
                                    d.get_temp::<String>(egui::Id::new("velvet_live_app_language"))
                                })
                                .unwrap_or_else(|| "en".to_owned());
                            let active_filter_label = match filter {
                                ServerSourceFilter::All => format!(
                                    "{} ({all_count})",
                                    crate::i18n::tr(&sb_lang, "player.server_filter_all")
                                ),
                                ServerSourceFilter::Cdn => format!("CDN ({cdn_count})"),
                                ServerSourceFilter::Debrid => format!("Debrid ({debrid_count})"),
                                ServerSourceFilter::P2p => format!("P2P ({p2p_count})"),
                            };
                            ui.horizontal(|ui| {
                                let dd_resp = paint_glass_dropdown_trigger(
                                    ui,
                                    ui.make_persistent_id("server_sidebar_filter_trigger"),
                                    &active_filter_label,
                                    dd_open,
                                    144.0,
                                );
                                trigger_rect = Some(dd_resp.rect);
                                if dd_resp.clicked() {
                                    dd_open = !dd_open;
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} {}",
                                                filtered.len(),
                                                crate::i18n::tr(
                                                    &sb_lang,
                                                    if filtered.len() == 1 {
                                                        "player.source_singular"
                                                    } else {
                                                        "player.source_plural"
                                                    }
                                                )
                                            ))
                                            .font(font_regular(12.5))
                                            .color(Color32::from_rgb(103, 109, 120)),
                                        );
                                    },
                                );
                            });
                        });

                    // Bottom 1px subtle divider rgba(255,255,255,0.06)
                    let (_, div_rect) = ui.allocate_space(Vec2::new(sidebar_w, 1.0));
                    ui.painter().line_segment(
                        [div_rect.left_center(), div_rect.right_center()],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 15)),
                    );

                    let scroll_h = ui.available_height().max(100.0);
                    crate::theme::with_floating_cinema_scrollbar(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("server_chooser_scroll")
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                egui::Frame::NONE
                                    .inner_margin(egui::Margin {
                                        left: 22,
                                        right: 22,
                                        top: 14,
                                        bottom: 22,
                                    })
                                    .show(ui, |ui| {
                                    let list_w = ui.available_width();
                                    if filtered.is_empty() {
                                        let empty_rect = Rect::from_min_size(
                                            ui.cursor().min,
                                            Vec2::new(list_w, 98.0),
                                        );
                                        ui.allocate_space(empty_rect.size());
                                        ui.painter().rect_filled(
                                            empty_rect,
                                            CornerRadius::same(14),
                                            Color32::from_rgba_unmultiplied(23, 25, 30, 168),
                                        );
                                        ui.allocate_new_ui(
                                            egui::UiBuilder::new()
                                                .max_rect(empty_rect.shrink(14.0)),
                                            |ui| {
                                                ui.vertical_centered(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "No {} servers available.",
                                                            filter.label()
                                                        ))
                                                        .font(font_bold(13.0))
                                                        .color(Color32::from_rgb(139, 145, 157)),
                                                    );
                                                    if filter != ServerSourceFilter::All {
                                                        ui.add_space(10.0);
                                                        let btn_id = ui.make_persistent_id(
                                                            "server_chooser_show_all",
                                                        );
                                                        let (brect, bresp) = ui
                                                            .allocate_exact_size(
                                                                Vec2::new(136.0, 28.0),
                                                                egui::Sense::click(),
                                                            );
                                                        let bhov = animate_exp_bool(
                                                            ctx,
                                                            btn_id.with("h"),
                                                            bresp.hovered(),
                                                            20.0,
                                                            16.0,
                                                            dt,
                                                        );
                                                        let bprs = if reduced {
                                                            0.0
                                                        } else {
                                                            animate_exp_bool(
                                                                ctx,
                                                                btn_id.with("p"),
                                                                bresp.is_pointer_button_down_on(),
                                                                28.0,
                                                                22.0,
                                                                dt,
                                                            )
                                                        };
                                                        let bdraw = Rect::from_center_size(
                                                            brect.center(),
                                                            brect.size() * (1.0 - 0.03 * bprs),
                                                        );
                                                        ui.painter().rect_filled(
                                                            bdraw,
                                                            CornerRadius::same(8),
                                                            with_alpha(accent, 0.22 + 0.10 * bhov),
                                                        );
                                                        let chooser_lang = ctx
                                                            .data(|d| {
                                                                d.get_temp::<String>(egui::Id::new(
                                                                    "velvet_live_app_language",
                                                                ))
                                                            })
                                                            .unwrap_or_else(|| "en".to_owned());
                                                        let bg = ui.painter().layout_no_wrap(
                                                            crate::i18n::tr(
                                                                &chooser_lang,
                                                                "player.show_all_servers",
                                                            )
                                                            .to_owned(),
                                                            font_bold(12.0),
                                                            Palette::INK,
                                                        );
                                                        ui.painter().galley(
                                                            bdraw.center() - bg.size() * 0.5,
                                                            bg,
                                                            Palette::INK,
                                                        );
                                                        if bresp.hovered() {
                                                            ctx.set_cursor_icon(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                        }
                                                        if bresp.clicked() {
                                                            action = Some(
                                                                ServerChooserAction::SetFilter(
                                                                    ServerSourceFilter::All,
                                                                ),
                                                            );
                                                        }
                                                    }
                                                });
                                            },
                                        );
                                        return;
                                    }

                                    let mut current_group: Option<&'static str> = None;
                                    for (idx, src) in filtered.iter().enumerate() {
                                        let grp = server_quality_group_label(&src.quality);
                                        if current_group != Some(grp) {
                                            if current_group.is_some() {
                                                ui.add_space(6.0);
                                            }
                                            current_group = Some(grp);
                                            let grp_count = filtered
                                                .iter()
                                                .filter(|s| {
                                                    server_quality_group_label(&s.quality) == grp
                                                })
                                                .count();
                                            let is_collapsed = collapsed_groups.contains(grp);
                                            if render_server_group_header(
                                                ui,
                                                grp,
                                                grp_count,
                                                is_collapsed,
                                                list_w,
                                                dt,
                                            ) {
                                                if is_collapsed {
                                                    collapsed_groups.remove(grp);
                                                } else {
                                                    collapsed_groups.insert(grp.to_owned());
                                                }
                                            }
                                            ui.add_space(if collapsed_groups.contains(grp) {
                                                4.0
                                            } else {
                                                8.0
                                            });
                                        }

                                        if collapsed_groups.contains(grp) {
                                            continue;
                                        }

                                        let is_active = is_same_stream_source(src, active_source);
                                        if render_server_chooser_card(
                                            ui,
                                            idx,
                                            src,
                                            is_active,
                                            list_w,
                                            dt,
                                        ) {
                                            dd_open = false;
                                            action = Some(ServerChooserAction::SelectSource(
                                                Box::new(src.clone()),
                                            ));
                                        }
                                        ui.add_space(12.0);
                                    }
                                });
                            });
                    });
                });
            });
        });

    let dd_t = glass_dropdown_open_t(ctx, dd_anim_id, dd_open && is_open);
    let mut menu_rect: Option<Rect> = None;
    if dd_t > 0.005
        && let Some(trect) = trigger_rect
    {
        let menu_w = trect.width().max(196.0);
        let slide_y = if reduced { 0.0 } else { -4.0 * (1.0 - dd_t) };
        let menu_pos = Pos2::new(trect.left(), trect.bottom() + 6.0 + slide_y);
        let area_resp = egui::Area::new(egui::Id::new("player_server_filter_dd_menu"))
            .fixed_pos(menu_pos)
            .fade_in(false)
            .constrain(true)
            .interactable(dd_open && is_open)
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                ui.multiply_opacity(dd_t * t);
                glass_dropdown_frame(ctx, dd_t).show(ui, |ui| {
                    ui.set_width(menu_w);
                    let options = [
                        (ServerSourceFilter::All, "All", all_count),
                        (ServerSourceFilter::Cdn, "CDN", cdn_count),
                        (ServerSourceFilter::Debrid, "Debrid", debrid_count),
                        (ServerSourceFilter::P2p, "P2P", p2p_count),
                    ];
                    for (kind, label, count) in options {
                        let count_str = count.to_string();
                        if paint_glass_dropdown_row(ui, label, filter == kind, Some(&count_str))
                            .clicked()
                        {
                            action = Some(ServerChooserAction::SetFilter(kind));
                            dd_open = false;
                        }
                    }
                });
            });
        menu_rect = Some(area_resp.response.rect);
    }

    // Outside click resolution: close dropdown first without dismissing the sidebar
    if dd_was_open && dd_open {
        let clicked_outside = ctx.input(|i| {
            i.pointer.primary_clicked()
                && i.pointer.interact_pos().is_some_and(|p| {
                    !trigger_rect.is_some_and(|r| r.contains(p))
                        && !menu_rect.is_some_and(|r| r.contains(p))
                })
        });
        if clicked_outside {
            dd_open = false;
        }
    } else if scrim_clicked && !dd_was_open && action.is_none() {
        action = Some(ServerChooserAction::Back);
    }

    ctx.data_mut(|d| {
        d.insert_temp(dd_open_id, dd_open && is_open && action.is_none());
        d.insert_temp(collapsed_id, collapsed_groups);
    });

    action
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
                let _ = render_skip_intro_pill(ctx, full, Some(active), 0.0, 1.0, 0.05);
            });
            out_shapes = out.shapes;
        }
        let texts = collect_text(&out_shapes);
        assert!(texts.iter().any(|t| t == "Skip Intro"));
        assert!(texts.iter().any(|t| t == "S"));

        // Verify clicking the redesigned cinema glass Skip Intro button triggers skip
        let mut skip_pos = None;
        for cs in &out_shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.job.text == "Skip Intro"
            {
                skip_pos = Some(t.pos + t.galley.size() * 0.5);
            }
        }
        let pos = skip_pos.expect("Skip Intro label position");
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
            let mut clicked = false;
            let _ = ctx.run(raw, |ctx| {
                clicked = render_skip_intro_pill(ctx, full, Some(active), 0.0, 1.0, 0.05);
            });
            if !pressed {
                assert!(clicked, "clicking Skip Intro button should return true");
            }
        }
    }

    #[test]
    fn next_episode_card_renders_clean_right_aligned_overlay_with_click_through_scrim() {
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
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = ui.interact(
                        full,
                        egui::Id::new("test_bg_video"),
                        egui::Sense::click(),
                    );
                });
                let _ = render_next_episode_card(ctx, full, &ep, 3.6, 1.0, 0.05);
            }));
        }
        let out = last_out.expect("frame output");
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "UP NEXT"));
        assert!(texts.iter().any(|t| t == "in 4s"));
        assert!(texts.iter().any(|t| t.contains("S1:E2")));
        assert!(texts.iter().any(|t| t == "Next Episode"));
        assert!(texts.iter().any(|t| t == "Cancel"));
        // Rating chips must not appear in Up Next
        assert!(!texts.iter().any(|t| t == "Not for me"));
        assert!(!texts.iter().any(|t| t == "I like this"));
        assert!(!texts.iter().any(|t| t == "Love this!"));

        // Verify right-aligned placement cleanly inset from right edge and well above OSD bar
        let mut next_ep_pos = None;
        let mut cancel_pos = None;
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape {
                if t.galley.job.text == "Next Episode" {
                    next_ep_pos = Some(t.pos + t.galley.size() * 0.5);
                } else if t.galley.job.text == "Cancel" {
                    cancel_pos = Some(t.pos + t.galley.size() * 0.5);
                }
            }
        }
        let next_pos = next_ep_pos.expect("Next Episode label position");
        let cancel_pt = cancel_pos.expect("Cancel label position");
        assert!(
            cancel_pt.x > full.right() - 160.0 && cancel_pt.x < full.right() - 44.0,
            "Cancel button should sit cleanly inset from right edge, got x={}",
            cancel_pt.x
        );
        assert!(
            cancel_pt.y < full.bottom() - OSD_BOTTOM_H - 24.0,
            "Up Next buttons should sit cleanly above OSD bar, got y={}",
            cancel_pt.y
        );

        // Verify clicking in the scrim region outside the compact buttons passes through to background
        let scrim_click_pos = Pos2::new(full.right() - 410.0, full.bottom() - 200.0);
        for pressed in [true, false] {
            let mut raw = egui::RawInput {
                screen_rect: Some(full),
                predicted_dt: 0.05,
                ..egui::RawInput::default()
            };
            raw.events.push(egui::Event::PointerMoved(scrim_click_pos));
            raw.events.push(egui::Event::PointerButton {
                pos: scrim_click_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            let mut bg_clicked = false;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let resp = ui.interact(
                        full,
                        egui::Id::new("test_bg_video"),
                        egui::Sense::click(),
                    );
                    bg_clicked = resp.clicked();
                });
                let _ = render_next_episode_card(ctx, full, &ep, 3.5, 1.0, 0.05);
            });
            if !pressed {
                assert!(
                    bg_clicked,
                    "click on corner scrim outside Up Next controls must pass through"
                );
            }
        }

        // Verify clicking "Next Episode" emits PlayNow
        for pressed in [true, false] {
            let mut raw = egui::RawInput {
                screen_rect: Some(full),
                predicted_dt: 0.05,
                ..egui::RawInput::default()
            };
            raw.events.push(egui::Event::PointerMoved(next_pos));
            raw.events.push(egui::Event::PointerButton {
                pos: next_pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            let mut got = None;
            let _ = ctx.run(raw, |ctx| {
                got = render_next_episode_card(ctx, full, &ep, 3.5, 1.0, 0.05);
            });
            if !pressed {
                assert_eq!(got, Some(NextEpCardAction::PlayNow));
            }
        }

        // Verify clicking "Cancel" emits Cancel
        for pressed in [true, false] {
            let mut raw = egui::RawInput {
                screen_rect: Some(full),
                predicted_dt: 0.05,
                ..egui::RawInput::default()
            };
            raw.events.push(egui::Event::PointerMoved(cancel_pt));
            raw.events.push(egui::Event::PointerButton {
                pos: cancel_pt,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            let mut got = None;
            let _ = ctx.run(raw, |ctx| {
                got = render_next_episode_card(ctx, full, &ep, 3.4, 1.0, 0.05);
            });
            if !pressed {
                assert_eq!(got, Some(NextEpCardAction::Cancel));
            }
        }
    }

    #[test]
    fn skip_intro_and_next_episode_clear_osd_and_meet_wcag_aa_on_pure_white() {
        fn srgb_to_linear(channel: f64) -> f64 {
            let c = channel / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        fn relative_luminance(r: f64, g: f64, b: f64) -> f64 {
            0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b)
        }
        fn contrast_over_white_against_white_text(rgba: (u8, u8, u8, u8)) -> f64 {
            let a = rgba.3 as f64 / 255.0;
            let comp_r = rgba.0 as f64 * a + 255.0 * (1.0 - a);
            let comp_g = rgba.1 as f64 * a + 255.0 * (1.0 - a);
            let comp_b = rgba.2 as f64 * a + 255.0 * (1.0 - a);
            let l_bg = relative_luminance(comp_r, comp_g, comp_b);
            let l_fg = relative_luminance(255.0, 255.0, 255.0);
            (l_fg + 0.05) / (l_bg + 0.05)
        }

        // 1. Translucent frosted glass check (alpha <= 155 => >= 39% transparent, never opaque obsidian)
        //    + WCAG contrast (>= 3.8:1 bare fill + 1px dark text shadow) over pure #FFFFFF white background
        assert!(
            SKIP_INTRO_REST_RGBA.3 <= 155,
            "Skip Intro rest fill must remain genuinely translucent (alpha <= 155), got {}",
            SKIP_INTRO_REST_RGBA.3
        );
        assert!(
            UP_NEXT_CANCEL_REST_RGBA.3 <= 155,
            "Up Next Cancel rest fill must remain genuinely translucent (alpha <= 155), got {}",
            UP_NEXT_CANCEL_REST_RGBA.3
        );
        assert!(
            FROSTED_GLASS_REST_RGBA.3 <= 155,
            "Frosted glass base must remain genuinely translucent (alpha <= 155), got {}",
            FROSTED_GLASS_REST_RGBA.3
        );
        let skip_contrast = contrast_over_white_against_white_text(SKIP_INTRO_REST_RGBA);
        assert!(
            skip_contrast >= 3.8,
            "Skip Intro rest fill over pure white must achieve >= 3.8:1 bare contrast (plus 1px dark shadow), got {skip_contrast:.2}:1"
        );
        let cancel_contrast = contrast_over_white_against_white_text(UP_NEXT_CANCEL_REST_RGBA);
        assert!(
            cancel_contrast >= 3.8,
            "Up Next Cancel rest fill over pure white must achieve >= 3.8:1 bare contrast (plus 1px dark shadow), got {cancel_contrast:.2}:1"
        );

        // 2. Geometry check on 1280x720 viewport with OSD visible (osd_alpha = 1.0)
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let osd_top = full.bottom() - OSD_BOTTOM_H;
        let scrub_top = osd_top + OSD_SCRUB_TOP_INSET;
        let ep = test_episode();
        let seg = MediaSegment {
            kind: SegmentKind::Intro,
            start_ms: 10_000,
            end_ms: 95_000,
            source: SegmentSource::TheIntroDb,
        };

        // 2a. Skip Intro alone with OSD visible
        let ctx_skip = test_ctx();
        crate::motion::set_reduced_motion(&ctx_skip, true);
        for _ in 0..4 {
            let _ = ctx_skip.run(
                egui::RawInput {
                    screen_rect: Some(full),
                    predicted_dt: 0.016,
                    ..egui::RawInput::default()
                },
                |ctx| {
                    let _ = render_skip_intro_pill(ctx, full, Some(&seg), 0.0, 1.0, 0.016);
                },
            );
        }
        let skip_rect = ctx_skip
            .memory(|m| m.area_rect(egui::Id::new("player_skip_intro_pill")))
            .expect("Skip Intro area rect");
        assert!(
            skip_rect.max.y <= osd_top - 24.0,
            "Skip Intro max.y ({}) must be >= 24px above OSD top ({osd_top})",
            skip_rect.max.y
        );
        assert!(
            skip_rect.max.y <= scrub_top - 24.0,
            "Skip Intro max.y ({}) must be >= 24px above scrubber top ({scrub_top})",
            skip_rect.max.y
        );
        assert!(
            full.max.x - skip_rect.max.x >= 44.0,
            "Skip Intro right inset ({}) must be >= 44px",
            full.max.x - skip_rect.max.x
        );

        // 2b. Next Episode card + lifted Skip Intro simultaneously with OSD visible
        let ctx_both = test_ctx();
        crate::motion::set_reduced_motion(&ctx_both, true);
        for _ in 0..4 {
            let _ = ctx_both.run(
                egui::RawInput {
                    screen_rect: Some(full),
                    predicted_dt: 0.016,
                    ..egui::RawInput::default()
                },
                |ctx| {
                    let _ = render_skip_intro_pill(
                        ctx,
                        full,
                        Some(&seg),
                        SKIP_ABOVE_UP_NEXT_LIFT,
                        1.0,
                        0.016,
                    );
                    let _ = render_next_episode_card(ctx, full, &ep, 3.0, 1.0, 0.016);
                },
            );
        }
        let next_ep_rect = ctx_both
            .memory(|m| m.area_rect(egui::Id::new("player_next_episode_card")))
            .expect("Next Episode area rect");
        let skip_lifted_rect = ctx_both
            .memory(|m| m.area_rect(egui::Id::new("player_skip_intro_pill")))
            .expect("Lifted Skip Intro area rect");
        assert!(
            next_ep_rect.max.y <= osd_top - 24.0,
            "Next Episode max.y ({}) must be >= 24px above OSD top ({osd_top})",
            next_ep_rect.max.y
        );
        assert!(
            next_ep_rect.max.y <= scrub_top - 24.0,
            "Next Episode max.y ({}) must be >= 24px above scrubber top ({scrub_top})",
            next_ep_rect.max.y
        );
        assert!(
            full.max.x - next_ep_rect.max.x >= 44.0,
            "Next Episode right inset ({}) must be >= 44px",
            full.max.x - next_ep_rect.max.x
        );
        assert!(
            skip_lifted_rect.max.y <= next_ep_rect.min.y - 20.0,
            "Lifted Skip Intro max.y ({}) must sit cleanly above Next Episode min.y ({})",
            skip_lifted_rect.max.y,
            next_ep_rect.min.y
        );
    }

    #[test]
    fn tracks_popover_renders_clean_language_only_audio_and_disclosure_footer() {
        let audio_tracks = vec![
            MediaTrack {
                id: 1,
                kind: "audio".into(),
                lang: Some("kor".into()),
                codec: Some("eac3".into()),
                channels: Some("5.1".into()),
                selected: true,
                ..Default::default()
            },
            MediaTrack {
                id: 2,
                kind: "audio".into(),
                lang: Some("eng".into()),
                codec: Some("eac3".into()),
                channels: Some("5.1".into()),
                ..Default::default()
            },
        ];
        let sub_tracks = vec![MediaTrack {
            id: 10,
            kind: "sub".into(),
            lang: Some("eng".into()),
            codec: Some("subrip".into()),
            ..Default::default()
        }];

        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 500.0));
        let inner = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(544.0, 372.0));
        let raw = egui::RawInput {
            screen_rect: Some(full),
            ..egui::RawInput::default()
        };
        let out = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_tracks_popover_body(
                    ui,
                    &audio_tracks,
                    &sub_tracks,
                    &[],
                    Some("ko"),
                    None,
                    None,
                    None,
                    false,
                    false,
                    0.0,
                    0.0,
                    inner,
                    0.016,
                );
            });
        });
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Audio"));
        assert!(texts.iter().any(|t| t == "Subtitles"));
        assert!(texts.iter().any(|t| t == "Korean [Original]"));
        assert!(texts.iter().any(|t| t == "English"));
        assert!(texts.iter().any(|t| t == "5.1"));
        assert!(texts.iter().any(|t| t == "Timing & Audio"));
        // Raw torrent release tags & collapsed sync buttons never appear in collapsed default view
        assert!(!texts.iter().any(|t| t.contains("Dubbed Releases")));
        assert!(!texts.iter().any(|t| t == "Load Audio File..."));

        // Verify clicking English selects embedded audio track without returning any hot-swap action
        let mut eng_pos = None;
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.job.text == "English"
                && t.pos.x < inner.center().x
            {
                eng_pos = Some(t.pos + t.galley.size() * 0.5);
            }
        }
        let pos = eng_pos.expect("English audio row pos");
        let mut audio_pick = None;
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
                    let res = render_tracks_popover_body(
                        ui,
                        &audio_tracks,
                        &sub_tracks,
                        &[],
                        Some("ko"),
                        None,
                        None,
                        None,
                        false,
                        false,
                        0.0,
                        0.0,
                        inner,
                        0.016,
                    );
                    if !pressed {
                        audio_pick = res.audio_pick;
                    }
                });
            });
        }
        assert_eq!(audio_pick, Some((2, "English".to_owned())));
    }

    #[test]
    fn choosing_subtitle_automatically_selects_best_synced_community_candidate() {
        let external = vec![
            ExternalSubtitle {
                id: "os_hdtv".into(),
                provider: "opensubtitles-v3".into(),
                lang_code: "en".into(),
                display_name: "English".into(),
                url: "https://example.com/hdtv.srt".into(),
                score: 700,
                release_name: Some("Show.S01E01.HDTV-LOL".into()),
                fps_milli: None,
                is_synced: false,
                hearing_impaired: false,
            },
            ExternalSubtitle {
                id: "wz_synced".into(),
                provider: "wyzie-subdl".into(),
                lang_code: "en".into(),
                display_name: "English".into(),
                url: "https://example.com/nf_synced.srt".into(),
                score: 680,
                release_name: Some("Show.S01E01.2160p.NF.WEB-DL-FLUX".into()),
                fps_milli: Some(23976),
                is_synced: true,
                hearing_impaired: false,
            },
        ];
        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(660.0, 500.0));
        let inner = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(544.0, 372.0));
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = render_tracks_popover_body(
                        ui,
                        &[],
                        &[],
                        &external,
                        None,
                        None,
                        None,
                        None,
                        false,
                        false,
                        0.0,
                        0.0,
                        inner,
                        0.016,
                    );
                });
            },
        );
        let texts = collect_text(&out.shapes);
        assert!(!texts.iter().any(|t| t == "Search Community"));
        assert!(!texts.iter().any(|t| t.contains("HDTV-LOL")));

        let mut eng_pos = None;
        for cs in &out.shapes {
            if let egui::Shape::Text(t) = &cs.shape
                && t.galley.job.text == "English"
            {
                eng_pos = Some(t.pos + t.galley.size() * 0.5);
            }
        }
        let pos = eng_pos.expect("English subtitle row pos");
        let mut chosen = None;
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
                    let res = render_tracks_popover_body(
                        ui,
                        &[],
                        &[],
                        &external,
                        None,
                        None,
                        None,
                        None,
                        false,
                        false,
                        0.0,
                        0.0,
                        inner,
                        0.016,
                    );
                    if !pressed {
                        chosen = res.sub_choice;
                    }
                });
            });
        }
        match chosen {
            Some(SubAction::External(sub)) => assert_eq!(sub.id, "wz_synced"),
            _ => panic!("Expected best synced external subtitle"),
        }

        // Subtitle Variants right-column toggle cleanly separates release cards from Timing & Audio
        let embedded_eng = [MediaTrack {
            id: 7,
            kind: "sub".into(),
            title: None,
            lang: Some("eng".into()),
            selected: false,
            codec: Some("ass".into()),
            ..Default::default()
        }];
        let expanded_inner = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(544.0, 368.0));
        let exp_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(660.0, 480.0))),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = render_tracks_popover_body(
                        ui,
                        &[],
                        &embedded_eng,
                        &external,
                        None,
                        Some("en"),
                        Some("wz_synced"),
                        None,
                        false,
                        true,
                        0.0,
                        0.0,
                        expanded_inner,
                        0.016,
                    );
                });
            },
        );
        let exp_texts = collect_text(&exp_out.shapes);
        assert!(exp_texts.iter().any(|t| t == "Subtitles Variants"));
        assert!(exp_texts.iter().any(|t| t == "ASS"));
        assert!(exp_texts.iter().any(|t| t == "Embedded"));
        assert!(exp_texts.iter().any(|t| t == "Synced"));
        assert!(exp_texts.iter().any(|t| t.contains("HDTV-LOL")));
        assert!(exp_texts.iter().any(|t| t.contains("NF.WEB-DL-FLUX")));
    }

    #[test]
    fn quality_and_speed_popovers_return_selected_preset_and_hints() {
        let mut s4k = test_source("h4k", true, vec!["EN", "KO"]);
        s4k.quality = "4K".to_owned();
        s4k.hdr = Some("DV + HDR".to_owned());
        s4k.codec = Some("HEVC".to_owned());
        s4k.audio = Some("Atmos".to_owned());
        let mut s1080 = test_source("h1080", true, vec!["EN", "KO"]);
        s1080.quality = "1080p".to_owned();
        s1080.hdr = Some("HDR".to_owned());
        s1080.codec = Some("HEVC".to_owned());
        let tiers = vec![
            (PreferredQuality::Uhd4k, s4k),
            (PreferredQuality::Fhd1080p, s1080),
        ];

        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0));
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_max_width(288.0);
                    let _ = render_quality_popover_body(
                        ui,
                        PreferredQuality::Auto,
                        "1080p",
                        Some("4K"),
                        &tiers,
                        "en",
                        0.016,
                        false,
                    );
                });
            },
        );
        let q_texts = collect_text(&out.shapes);
        assert!(q_texts.iter().any(|t| t == "Auto"));
        assert!(q_texts.iter().any(|t| t == "1080p -> 4K"));
        assert!(q_texts.iter().any(|t| t == "4K"));
        assert!(q_texts.iter().any(|t| t == "DV + HDR"));

        let sp_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_max_width(204.0);
                    let _ = render_speed_popover_body(ui, 1.0, 0.016);
                });
            },
        );
        let sp_texts = collect_text(&sp_out.shapes);
        assert!(sp_texts.iter().any(|t| t == "Playback Speed"));
        assert!(sp_texts.iter().any(|t| t == "Normal"));
        assert!(sp_texts.iter().any(|t| t == "1.25x"));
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
                    "en",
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

    #[test]
    fn quality_popover_and_stream_stats_show_cdn_badge_and_omit_p2p_peers() {
        let mut cdn_src = test_source("cdn_hash", false, vec![]);
        cdn_src.quality = "1080p".to_owned();
        cdn_src.hdr = Some("HDR".to_owned());
        cdn_src.seeders = 0;
        cdn_src.is_http_cdn = true;
        cdn_src.http_backend_name = Some("Nuvio Cloud".to_owned());
        cdn_src.filename = Some("Interstellar.1080p.mp4".to_owned());

        let tiers = vec![(PreferredQuality::Fhd1080p, cdn_src.clone())];
        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(420.0, 420.0));
        let q_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_max_width(320.0);
                    let _ = render_quality_popover_body(
                        ui,
                        PreferredQuality::Fhd1080p,
                        "1080p",
                        None,
                        &tiers,
                        "en",
                        0.016,
                        false,
                    );
                });
            },
        );
        let q_texts = collect_text(&q_out.shapes);
        assert!(!q_texts.iter().any(|t| t == "CDN"));
        assert!(q_texts.iter().any(|t| t.contains("Nuvio Cloud")));
        assert!(!q_texts.iter().any(|t| t.contains("seed")));

        let ladder = QualityLadderState::new_for_test(
            false,
            Some(40.0),
            false,
            vec![QualityTier::Fhd1080],
            Instant::now(),
        );
        let snap = PlaybackSnapshot {
            time_pos: 60.0,
            duration: 3600.0,
            cache_end: 120.0,
            ..PlaybackSnapshot::default()
        };
        let stats_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    render_stream_stats_content(
                        ui,
                        &ladder,
                        &cdn_src,
                        None,
                        None,
                        false,
                        None,
                        &snap,
                        true,
                        "en",
                        320.0,
                    );
                });
            },
        );
        let stats_texts = collect_text(&stats_out.shapes);
        assert!(stats_texts.iter().any(|t| t == "CDN"));
        assert!(stats_texts.iter().any(|t| t.contains("Direct CDN Stream")));
        assert!(stats_texts.iter().any(|t| t.contains("Nuvio Cloud")));
        assert!(!stats_texts.iter().any(|t| t == "Peers"));
        assert!(!stats_texts.iter().any(|t| t.contains("seeders")));
        assert!(!stats_texts.iter().any(|t| t == "Cache Mode"));
    }

    #[test]
    fn quality_popover_arrow_opens_server_chooser_and_filter_sorts_across_tiers() {
        let mut s_4k_debrid = test_source("hash_4k_deb", true, vec!["en", "ja"]);
        s_4k_debrid.quality = "4K".to_owned();
        s_4k_debrid.hdr = Some("DV + HDR".to_owned());
        s_4k_debrid.codec = Some("HEVC".to_owned());
        s_4k_debrid.audio = Some("Atmos".to_owned());
        s_4k_debrid.size_label = Some("24.8 GB".to_owned());
        s_4k_debrid.is_debrid_cached = true;
        s_4k_debrid.debrid_provider = Some(DebridProvider::RealDebrid);

        let mut s_1440_p2p = test_source("hash_1440_p2p", false, vec![]);
        s_1440_p2p.quality = "1440p".to_owned();
        s_1440_p2p.seeders = 72;
        s_1440_p2p.size_label = Some("9.2 GB".to_owned());

        let mut s_1080_cdn = test_source("hash_1080_cdn", false, vec![]);
        s_1080_cdn.quality = "1080p".to_owned();
        s_1080_cdn.is_http_cdn = true;
        s_1080_cdn.http_backend_name = Some("Nuvio Cloud".to_owned());
        s_1080_cdn.direct_url = Some("https://cdn.example.invalid/1080.mp4".to_owned());

        let mut s_720_p2p = test_source("hash_720_p2p", false, vec![]);
        s_720_p2p.quality = "720p".to_owned();
        s_720_p2p.seeders = 15;

        let mut s_sd_p2p = test_source("hash_sd_p2p", false, vec![]);
        s_sd_p2p.quality = "SD".to_owned();
        s_sd_p2p.seeders = 4;

        let all_sources = vec![
            s_sd_p2p.clone(),
            s_1080_cdn.clone(),
            s_4k_debrid.clone(),
            s_720_p2p.clone(),
            s_1440_p2p.clone(),
        ];

        // Verify ServerSourceFilter + quality ordering (4K -> 1440p -> 1080p -> 720p -> SD)
        let sorted_all = filter_and_sort_server_sources(&all_sources, ServerSourceFilter::All);
        let qualities: Vec<&str> = sorted_all.iter().map(|s| s.quality.as_str()).collect();
        assert_eq!(qualities, vec!["4K", "1440p", "1080p", "720p", "SD"]);

        let cdn_only = filter_and_sort_server_sources(&all_sources, ServerSourceFilter::Cdn);
        assert_eq!(cdn_only.len(), 1);
        assert_eq!(cdn_only[0].id, "hash_1080_cdn");

        let debrid_only = filter_and_sort_server_sources(&all_sources, ServerSourceFilter::Debrid);
        assert_eq!(debrid_only.len(), 1);
        assert_eq!(debrid_only[0].id, "hash_4k_deb");

        let p2p_only = filter_and_sort_server_sources(&all_sources, ServerSourceFilter::P2p);
        assert_eq!(p2p_only.len(), 3);
        assert_eq!(
            p2p_only.iter().map(|s| s.quality.as_str()).collect::<Vec<_>>(),
            vec!["1440p", "720p", "SD"]
        );

        // Verify Quality popover top-right vector `Icon::ArrowRight` button opens Server Chooser (no ASCII `->`)
        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let tiers = vec![(PreferredQuality::Uhd4k, s_4k_debrid.clone())];
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_max_width(308.0);
                    let _ = render_quality_popover_body(
                        ui,
                        PreferredQuality::Auto,
                        "4K",
                        None,
                        &tiers,
                        "en",
                        0.016,
                        false,
                    );
                });
            },
        );
        let q_texts = collect_text(&out.shapes);
        assert!(!q_texts.iter().any(|t| t == "->"));
        fn find_circle_center(shapes: &[egui::epaint::ClippedShape]) -> Option<Pos2> {
            fn walk(shape: &egui::Shape) -> Option<Pos2> {
                match shape {
                    egui::Shape::Circle(c) if c.radius >= 10.0 && c.radius <= 18.0 => {
                        Some(c.center)
                    }
                    egui::Shape::Vec(v) => v.iter().find_map(walk),
                    _ => None,
                }
            }
            shapes.iter().find_map(|cs| walk(&cs.shape))
        }
        let click_pos = find_circle_center(&out.shapes)
            .expect("circular vector arrow button in Quality popover header");
        let mut q_action = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                events: vec![
                    egui::Event::PointerMoved(click_pos),
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: click_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.set_max_width(308.0);
                    q_action = render_quality_popover_body(
                        ui,
                        PreferredQuality::Auto,
                        "4K",
                        None,
                        &tiers,
                        "en",
                        0.016,
                        false,
                    );
                });
            },
        );
        assert_eq!(q_action, Some(QualityPopoverAction::OpenServerChooser));

        // Verify Server Chooser renders floating right-docked glass sidebar with frosted dropdown & no ASCII `<-`
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                let _ = render_server_chooser_overlay(
                    ctx,
                    full,
                    "Dune: Part Two",
                    None,
                    &all_sources,
                    &s_4k_debrid,
                    ServerSourceFilter::All,
                    "pure_black",
                    true,
                    1.0,
                    0.016,
                );
            },
        );
        let chooser_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                let _ = render_server_chooser_overlay(
                    ctx,
                    full,
                    "Dune: Part Two",
                    None,
                    &all_sources,
                    &s_4k_debrid,
                    ServerSourceFilter::All,
                    "pure_black",
                    true,
                    1.0,
                    0.016,
                );
            },
        );
        let sc_texts = collect_text(&chooser_out.shapes);
        assert!(!sc_texts.iter().any(|t| t.contains("<-")));
        assert!(sc_texts.iter().any(|t| t == "Servers"));
        assert!(sc_texts.iter().any(|t| t == "All (5)"));
        assert!(sc_texts.iter().any(|t| t.contains("HEVC")));
        assert!(sc_texts.iter().any(|t| t == "DV / HDR"));
        assert!(sc_texts.iter().any(|t| t.contains("Atmos")));
        assert!(sc_texts.iter().any(|t| t.contains("MULTI")));
        assert!(sc_texts.iter().any(|t| t.contains("24.8 GB")));
        assert!(sc_texts.iter().any(|t| t.contains("72 seeders")));
        assert!(sc_texts.iter().any(|t| t.contains("Nuvio Cloud")));

        // Verify clicking a resolution group header collapses its cards
        let hdr_pos = chooser_out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.job.text == "1 server" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                egui::Shape::Vec(v) => v.iter().find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.job.text == "1 server" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                }),
                _ => None,
            })
            .expect("4K group header");
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                events: vec![
                    egui::Event::PointerMoved(hdr_pos),
                    egui::Event::PointerButton {
                        pos: hdr_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: hdr_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..egui::RawInput::default()
            },
            |ctx| {
                let _ = render_server_chooser_overlay(
                    ctx,
                    full,
                    "Dune: Part Two",
                    None,
                    &all_sources,
                    &s_4k_debrid,
                    ServerSourceFilter::All,
                    "pure_black",
                    true,
                    1.0,
                    0.016,
                );
            },
        );
        let collapsed_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                let _ = render_server_chooser_overlay(
                    ctx,
                    full,
                    "Dune: Part Two",
                    None,
                    &all_sources,
                    &s_4k_debrid,
                    ServerSourceFilter::All,
                    "pure_black",
                    true,
                    1.0,
                    0.016,
                );
            },
        );
        let collapsed_texts = collect_text(&collapsed_out.shapes);
        assert!(collapsed_texts.iter().any(|t| t == "4K"));
        assert!(!collapsed_texts.iter().any(|t| t.contains("24.8 GB")));
    }

    #[test]
    fn tracks_popover_prefers_external_text_and_overlay_renders_native_cues() {
        let ctx = test_ctx();
        let full = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let sub_tracks = vec![
            MediaTrack {
                id: 1,
                kind: "sub".into(),
                lang: Some("eng".to_owned()),
                title: Some("English SRT".to_owned()),
                codec: Some("subrip".to_owned()),
                default: true,
                ..Default::default()
            },
            MediaTrack {
                id: 2,
                kind: "sub".into(),
                lang: Some("jpn".to_owned()),
                title: Some("Japanese PGS".to_owned()),
                codec: Some("hdmv_pgs_subtitle".to_owned()),
                ..Default::default()
            },
        ];
        let ext_subs = vec![
            ExternalSubtitle {
                id: "ext_en_1".to_owned(),
                lang_code: "en".to_owned(),
                display_name: "English".to_owned(),
                url: "https://subs.example.invalid/en.srt".to_owned(),
                provider: "OpenSubtitles".to_owned(),
                release_name: None,
                fps_milli: None,
                is_synced: true,
                hearing_impaired: false,
                score: 100,
            },
            ExternalSubtitle {
                id: "ext_ja_1".to_owned(),
                lang_code: "ja".to_owned(),
                display_name: "Japanese".to_owned(),
                url: "https://subs.example.invalid/ja.srt".to_owned(),
                provider: "OpenSubtitles".to_owned(),
                release_name: None,
                fps_milli: None,
                is_synced: false,
                hearing_impaired: false,
                score: 50,
            },
        ];
        let inner = Rect::from_min_size(Pos2::ZERO, Vec2::new(544.0, 372.0));
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let _ = render_tracks_popover_body(
                        ui,
                        &[],
                        &sub_tracks,
                        &ext_subs,
                        Some("en"),
                        None,
                        None,
                        None,
                        false,
                        false,
                        0.0,
                        0.0,
                        inner,
                        0.016,
                    );
                });
            },
        );
        let en_pos = out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.job.text == "English" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                egui::Shape::Vec(v) => v.iter().find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.job.text == "English" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                }),
                _ => None,
            })
            .expect("English row");
        let mut tracks_out = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                events: vec![
                    egui::Event::PointerMoved(en_pos),
                    egui::Event::PointerButton {
                        pos: en_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: en_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    tracks_out = Some(render_tracks_popover_body(
                        ui,
                        &[],
                        &sub_tracks,
                        &ext_subs,
                        Some("en"),
                        None,
                        None,
                        None,
                        false,
                        false,
                        0.0,
                        0.0,
                        inner,
                        0.016,
                    ));
                });
            },
        );
        assert!(matches!(
            tracks_out.and_then(|o| o.sub_choice),
            Some(SubAction::External(ref ext)) if ext.id == "ext_en_1"
        ));

        // Bitmap PGS track routes to SubAction::Embedded even when an external sub exists
        let ja_pos = out
            .shapes
            .iter()
            .find_map(|cs| match &cs.shape {
                egui::Shape::Text(t) if t.galley.job.text == "Japanese" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                egui::Shape::Vec(v) => v.iter().find_map(|s| match s {
                    egui::Shape::Text(t) if t.galley.job.text == "Japanese" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                }),
                _ => None,
            })
            .expect("Japanese row");
        let mut ja_out = None;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                events: vec![
                    egui::Event::PointerMoved(ja_pos),
                    egui::Event::PointerButton {
                        pos: ja_pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: ja_pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ja_out = Some(render_tracks_popover_body(
                        ui,
                        &[],
                        &sub_tracks,
                        &ext_subs,
                        Some("en"),
                        None,
                        None,
                        None,
                        false,
                        false,
                        0.0,
                        0.0,
                        inner,
                        0.016,
                    ));
                });
            },
        );
        assert!(matches!(
            ja_out.and_then(|o| o.sub_choice),
            Some(SubAction::Embedded(2, ref code)) if code == "ja"
        ));

        // Verify native subtitle overlay renders active cues over viewport
        let cues = vec![velvet_core::subtitles::SubtitleCue {
            start_secs: 10.0,
            end_secs: 14.0,
            text: "Zero-buffer native subtitle".to_owned(),
        }];
        let sub_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(full),
                ..egui::RawInput::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let painter = ui.painter_at(full);
                    crate::subtitle_renderer::render_subtitle_overlay(
                        ctx,
                        &painter,
                        full,
                        &cues,
                        12.0,
                        0.0,
                        &crate::subtitle_renderer::SubtitleRenderStyle::default(),
                    );
                });
            },
        );
        let sub_texts = collect_text(&sub_out.shapes);
        assert!(sub_texts.iter().any(|t| t == "Zero-buffer native subtitle"));
    }
}