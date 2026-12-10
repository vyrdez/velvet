use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::{ActiveStreamInfo, StreamSource};

use crate::app::{
    EngineEvent, PlayerDrawer, VelvetApp, available_quality_tiers, best_source_for_quality,
};
use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::images::cover_uv;
use crate::motion::{ease_drawer, ease_out_quint, exp_decay, progress};
use crate::storage::PreferredQuality;
use crate::theme::{
    Palette, font_bold, font_regular, format_time, lerp_color, paint_vertical_gradient, with_alpha,
};

pub fn render_player(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let mut act_swap_preloaded: Option<(StreamSource, ActiveStreamInfo)> = None;

    if let Some(p) = app.player.as_mut() {
        if p.last_poll.elapsed() >= Duration::from_millis(100) {
            p.last_poll = Instant::now();
            let include_tracks =
                p.drawer == PlayerDrawer::Tracks || p.snapshot.audio_tracks.is_empty();
            if let Some(mpv) = &app.mpv {
                let mut snap = mpv.snapshot(include_tracks);
                if !include_tracks {
                    snap.audio_tracks = p.snapshot.audio_tracks.clone();
                    snap.sub_tracks = p.snapshot.sub_tracks.clone();
                }
                // Backup seek if mpv started before seeking to exact timestamp
                if let Some(seek_to) = p.pending_seek_secs {
                    if snap.duration > 5.0 && !snap.idle {
                        if (snap.time_pos - seek_to).abs() > 3.0 {
                            mpv.seek_absolute(seek_to);
                        }
                        p.pending_seek_secs = None;
                    }
                }

                // Background 4K Pre-Loading for Seamless Auto Upgrade (<2s buffering)
                if p.selected_quality == PreferredQuality::Auto {
                    if let Some(target) = p.auto_upgrade_target.clone() {
                        // 1. As soon as starter stream is playing, start preloading 4K in the background
                        if !p.preload_started && !snap.idle && !snap.buffering && snap.duration > 5.0 {
                            p.preload_started = true;
                            if let Some(engine) = app.engine.clone() {
                                let tx = app.tx.clone();
                                let ctx_c = ctx.clone();
                                let hash = target.info_hash.clone();
                                let file_idx = target.file_idx;
                                let trackers = target.trackers.clone();
                                app.runtime.spawn(async move {
                                    if let Ok(info) =
                                        engine.start_stream(&hash, file_idx, &trackers).await
                                    {
                                        let _ = tx.send(EngineEvent::PreloadReady(info));
                                        ctx_c.request_repaint();
                                    }
                                });
                            }
                        }

                        // 2. Only swap once 4K stream is genuinely hot & buffered AND user is actively watching
                        if let Some(preload) = p.preload_info.as_ref() {
                            let is_hot = preload.downloaded_bytes >= 8 * 1024 * 1024
                                || (preload.progress_pct >= 0.5
                                    && preload.peers_live >= 2
                                    && preload.download_speed_mbps >= 1.5);
                            let actively_watching = !snap.paused
                                && !snap.buffering
                                && !snap.idle
                                && snap.duration > 10.0;
                            if is_hot && actively_watching {
                                act_swap_preloaded = Some((target, preload.clone()));
                            }
                        }
                    }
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
                if p.preload_started {
                    if let Some(target) = p.auto_upgrade_target.as_ref() {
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
        }

        if p.last_history_save.elapsed() >= Duration::from_secs(10) && p.snapshot.duration > 10.0 {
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
        let speed = if target_alpha > p.osd_alpha { 10.0 } else { 4.8 };
        p.osd_alpha = exp_decay(p.osd_alpha, target_alpha, speed, dt);
        if (target_alpha - p.osd_alpha).abs() < 0.005 {
            p.osd_alpha = target_alpha;
        } else {
            ctx.request_repaint();
        }

        // Smooth origin-aware popover animation (170ms enter / 120ms exit)
        if p.drawer != PlayerDrawer::None {
            p.last_drawer = p.drawer;
            if p.drawer_anim < 1.0 {
                p.drawer_anim = (p.drawer_anim + dt / 0.17).min(1.0);
                ctx.request_repaint();
            }
        } else if p.drawer_anim > 0.0 {
            p.drawer_anim = (p.drawer_anim - dt / 0.12).max(0.0);
            ctx.request_repaint();
        }
    }

    ctx.request_repaint_after(Duration::from_millis(50));

    let Some(p_ro) = app.player.as_ref() else {
        return;
    };

    let osd_alpha = p_ro.osd_alpha;
    let snapshot = p_ro.snapshot.clone();
    let active_source = p_ro.active_source.clone();
    let selected_quality = p_ro.selected_quality;
    let available_sources = p_ro.available_sources.clone();
    let stream_info = p_ro.stream_info.clone();
    let stream_error = p_ro.stream_error.clone();
    let auto_upgrade_target = p_ro.auto_upgrade_target.clone();
    let item = p_ro.item.clone();
    let episode = p_ro.episode.clone();
    let drawer = p_ro.drawer;
    let last_drawer = p_ro.last_drawer;
    let drawer_anim = p_ro.drawer_anim;
    let center_flash = p_ro.center_flash;
    let is_fullscreen = p_ro.is_fullscreen;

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
        } else if let Some(url) = item.backdrop_url.as_deref() {
            if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                let uv = cover_uv(size, full_rect.size());
                painter.image(tex, full_rect, uv, with_alpha(Color32::from_gray(82), alpha));
            }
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
    let mut act_audio_track: Option<i64> = None;
    let mut act_sub_track: Option<Option<i64>> = None;
    let mut act_switch_quality: Option<PreferredQuality> = None;
    let mut quality_btn_rect: Option<Rect> = None;
    let mut tracks_btn_rect: Option<Rect> = None;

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
        painter.rect_filled(box_rect, CornerRadius::same(12), Palette::GLASS_BG);
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, Palette::BORDER_HOVER),
            egui::StrokeKind::Inside,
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
    } else if snapshot.buffering || snapshot.idle {
        let box_rect = Rect::from_center_size(full_rect.center(), Vec2::new(310.0, 102.0));
        painter.rect_filled(box_rect, CornerRadius::same(12), Palette::GLASS_BG);
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, Palette::BORDER),
            egui::StrokeKind::Inside,
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(box_rect.shrink(16.0)), |ui| {
            ui.vertical_centered(|ui| {
                let (srect, _) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::hover());
                paint_spinner(
                    ui.painter(),
                    srect.center(),
                    13.5,
                    2.8_f32,
                    Palette::ACCENT,
                    ctx.input(|i| i.time),
                );
                ctx.request_repaint();
                ui.add_space(10.0);
                let status = if let Some(info) = stream_info.as_ref() {
                    format!(
                        "{}  ·  {:.1} MB/s  ·  {} peers",
                        active_source.quality, info.download_speed_mbps, info.peers_live
                    )
                } else {
                    format!("Loading {} stream...", active_source.quality)
                };
                ui.label(
                    egui::RichText::new(status)
                        .font(font_bold(13.0))
                        .color(Palette::INK),
                );
            });
        });
    } else if let Some((icon, sub_label, flashed_at)) = center_flash {
        // Snappy 280ms vector icon center flash
        let fp = progress(flashed_at.elapsed().as_secs_f32(), 0.28);
        if fp < 1.0 {
            ctx.request_repaint();
            let fe = ease_out_quint(fp);
            let alpha = 1.0 - fe;
            let r = 34.0 + 8.0 * fe;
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
            paint_icon(
                &painter,
                Rect::from_center_size(ic_center, Vec2::splat(26.0)),
                icon,
                with_alpha(Palette::INK, alpha),
            );
            if let Some(txt) = sub_label {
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

    // =========================================================================
    // 3. 1:1 NETFLIX AUTO-HIDING OSD (TOP BAR + BOTTOM DOCK)
    // =========================================================================
    if osd_alpha > 0.01 {
        let top_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 104.0));
        paint_vertical_gradient(
            &painter,
            top_rect,
            Color32::from_rgba_unmultiplied(8, 8, 10, (225.0 * osd_alpha) as u8),
            Color32::from_rgba_unmultiplied(8, 8, 10, 0),
            16,
        );

        ui.allocate_new_ui(
            egui::UiBuilder::new().max_rect(top_rect.shrink2(Vec2::new(32.0, 20.0))),
            |ui| {
                ui.horizontal_centered(|ui| {
                    if osd_icon_btn(ui, "osd_back", Icon::ArrowLeft, 42.0, osd_alpha).clicked() {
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
            },
        );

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
            Pos2::new(full_rect.left() + 36.0, bot_rect.top() + 26.0),
            Pos2::new(full_rect.right() - 36.0 - rem_w, bot_rect.top() + 56.0),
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
                let tip_text = format_time(hover_secs);
                let tip_g = painter.layout_no_wrap(tip_text, font_bold(12.5), Palette::INK);
                let tip_size = tip_g.size() + Vec2::new(16.0, 8.0);
                let tip_x = pos.x.clamp(
                    bar_rect.left() + tip_size.x * 0.5,
                    bar_rect.right() - tip_size.x * 0.5,
                );
                let tip_rect = Rect::from_center_size(
                    Pos2::new(tip_x, bar_rect.top() - 22.0),
                    tip_size,
                );
                painter.rect_filled(tip_rect, CornerRadius::same(6), Palette::GLASS_BG);
                painter.rect_stroke(
                    tip_rect,
                    CornerRadius::same(6),
                    Stroke::new(1.0_f32, Palette::BORDER_HOVER),
                    egui::StrokeKind::Inside,
                );
                painter.galley(tip_rect.center() - tip_g.size() * 0.5, tip_g, Palette::INK);
            }
            if scrub_resp.clicked() || scrub_resp.dragged() {
                act_seek_abs = Some(hover_secs);
            }
        }

        // Bottom Transport Controls Row
        let ctrl_rect = Rect::from_min_max(
            Pos2::new(full_rect.left() + 36.0, bot_rect.top() + 64.0),
            Pos2::new(full_rect.right() - 36.0, bot_rect.bottom() - 20.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ctrl_rect), |ui| {
            ui.horizontal_centered(|ui| {
                let pp_icon = if snapshot.paused { Icon::Play } else { Icon::Pause };
                if osd_icon_btn(ui, "osd_pp", pp_icon, 44.0, osd_alpha).clicked() {
                    act_toggle_pause = true;
                }
                ui.add_space(6.0);
                if osd_icon_btn(ui, "osd_rw", Icon::Rewind10, 42.0, osd_alpha).clicked() {
                    act_seek_rel = Some(-10.0);
                }
                ui.add_space(4.0);
                if osd_icon_btn(ui, "osd_ff", Icon::Forward10, 42.0, osd_alpha).clicked() {
                    act_seek_rel = Some(10.0);
                }
                ui.add_space(10.0);
                let vol_icon = if snapshot.muted || snapshot.volume < 1.0 {
                    Icon::VolumeMute
                } else {
                    Icon::VolumeHigh
                };
                if osd_icon_btn(ui, "osd_mute", vol_icon, 40.0, osd_alpha).clicked() {
                    act_toggle_mute = true;
                }
                ui.add_space(4.0);

                // Custom Netflix-style volume slider matching the red scrub bar
                let cur_vol = if snapshot.muted { 0.0 } else { snapshot.volume as f32 };
                if let Some(new_vol) = netflix_volume_slider(ui, cur_vol, osd_alpha) {
                    act_set_vol = Some(new_vol as f64);
                }

                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new(format_time(snapshot.time_pos))
                        .font(font_regular(13.0))
                        .color(with_alpha(Palette::INK_SECONDARY, osd_alpha)),
                );

                // Right side: Fullscreen, Quality, Audio & Subtitles
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let fs_icon = if is_fullscreen { Icon::Minimize } else { Icon::Maximize };
                    if osd_icon_btn(ui, "osd_fs", fs_icon, 42.0, osd_alpha).clicked() {
                        act_toggle_fs = true;
                    }
                    ui.add_space(8.0);

                    let q_label = if selected_quality == PreferredQuality::Auto {
                        if let Some(up) = auto_upgrade_target.as_ref() {
                            format!("Auto ({} · Preloading {})", active_source.quality, up.quality)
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
                    );
                    tracks_btn_rect = Some(t_resp.rect);
                    if t_resp.clicked() {
                        act_drawer = Some(if drawer == PlayerDrawer::Tracks {
                            PlayerDrawer::None
                        } else {
                            PlayerDrawer::Tracks
                        });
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
    }

    // =========================================================================
    // 4. ORIGIN-AWARE FLOATING NETFLIX POPOVERS (QUALITY OR AUDIO/SUBTITLES)
    // =========================================================================
    let active_pop = if drawer != PlayerDrawer::None {
        drawer
    } else {
        last_drawer
    };
    if drawer_anim > 0.01 && active_pop != PlayerDrawer::None {
        let de = ease_drawer(drawer_anim);
        let pop_w = if active_pop == PlayerDrawer::Tracks { 460.0 } else { 300.0 };
        let pop_h = if active_pop == PlayerDrawer::Tracks { 312.0 } else { 276.0 };

        let trigger_rect = app.player.as_ref().and_then(|p| match active_pop {
            PlayerDrawer::Quality => p.quality_btn_rect,
            PlayerDrawer::Tracks => p.tracks_btn_rect,
            PlayerDrawer::None => None,
        });

        let anchor_right = trigger_rect
            .map(|r| r.right())
            .unwrap_or(full_rect.right() - 36.0);
        let anchor_bottom = trigger_rect
            .map(|r| r.top() - 12.0)
            .unwrap_or(full_rect.bottom() - 96.0);

        let pop_x = (anchor_right - pop_w)
            .clamp(full_rect.left() + 20.0, full_rect.right() - pop_w - 20.0);
        let pop_y = (anchor_bottom - pop_h + (1.0 - de) * 8.0)
            .clamp(full_rect.top() + 20.0, full_rect.bottom() - pop_h - 20.0);
        let pop_rect = Rect::from_min_size(Pos2::new(pop_x, pop_y), Vec2::new(pop_w, pop_h));

        // Origin-aware visual shell scale (0.94 -> 1.0 from bottom-right anchor)
        let scale = 0.94 + 0.06 * de;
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
                ui.painter().rect_filled(
                    visual_rect,
                    CornerRadius::same(10),
                    Color32::from_rgba_unmultiplied(18, 18, 22, (246.0 * de) as u8),
                );
                ui.painter().rect_stroke(
                    visual_rect,
                    CornerRadius::same(10),
                    Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, de)),
                    egui::StrokeKind::Inside,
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
                            if popover_row(ui, "pop_q_auto", &auto_lbl, is_auto, inner_rect.width())
                                .clicked()
                                && !is_auto
                            {
                                act_switch_quality = Some(PreferredQuality::Auto);
                            }

                            ui.add_space(4.0);
                            let tiers = available_quality_tiers(&available_sources);
                            for (tier, best) in tiers {
                                let is_cur = selected_quality == tier;
                                let spec = best
                                    .hdr
                                    .as_deref()
                                    .map(|h| format!(" · {h}"))
                                    .unwrap_or_default();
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
                            ui.columns(2, |cols| {
                                cols[0].label(
                                    egui::RichText::new("Audio")
                                        .font(font_bold(15.0))
                                        .color(Palette::INK),
                                );
                                cols[0].add_space(10.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("drawer_audio")
                                    .max_height(234.0)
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
                                            )
                                            .clicked()
                                            {
                                                act_audio_track = Some(t.id);
                                            }
                                            ui.add_space(2.0);
                                        }
                                    });

                                cols[1].label(
                                    egui::RichText::new("Subtitles")
                                        .font(font_bold(15.0))
                                        .color(Palette::INK),
                                );
                                cols[1].add_space(10.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("drawer_subs")
                                    .max_height(234.0)
                                    .show(&mut cols[1], |ui| {
                                        let any_sub =
                                            snapshot.sub_tracks.iter().any(|t| t.selected);
                                        if popover_row(ui, "pop_sub_off", "Off", !any_sub, col_w)
                                            .clicked()
                                        {
                                            act_sub_track = Some(None);
                                        }
                                        ui.add_space(2.0);
                                        for t in &snapshot.sub_tracks {
                                            if popover_row(
                                                ui,
                                                &format!("pop_sub_{}", t.id),
                                                &t.display_label(),
                                                t.selected,
                                                col_w,
                                            )
                                            .clicked()
                                            {
                                                act_sub_track = Some(Some(t.id));
                                            }
                                            ui.add_space(2.0);
                                        }
                                    });
                            });
                        }
                        PlayerDrawer::None => {}
                    }
                });
            });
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
                if delta < 0.0 { Icon::Rewind10 } else { Icon::Forward10 },
                if delta < 0.0 { Some("-10s") } else { Some("+10s") },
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
    if act_toggle_mute {
        if let Some(mpv) = &app.mpv {
            mpv.toggle_mute();
        }
    }
    if act_toggle_fs {
        if let Some(p) = app.player.as_mut() {
            p.is_fullscreen = !p.is_fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(p.is_fullscreen));
        }
    }
    if let Some(d) = act_drawer {
        if let Some(p) = app.player.as_mut() {
            p.drawer = d;
            p.last_mouse_move = Instant::now();
        }
    }
    if let Some(aid) = act_audio_track {
        if let Some(mpv) = &app.mpv {
            mpv.set_audio_track(aid);
        }
    }
    if let Some(sid) = act_sub_track {
        if let Some(mpv) = &app.mpv {
            mpv.set_sub_track(sid);
        }
    }

    // Seamless instant swap to already-buffered 4K stream
    if let Some((target, preload)) = act_swap_preloaded {
        app.swap_to_preloaded_stream(target, preload, snapshot.time_pos);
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

fn netflix_volume_slider(ui: &mut egui::Ui, volume: f32, osd_alpha: f32) -> Option<f32> {
    let ctx = ui.ctx().clone();
    let (outer, resp) = ui.allocate_exact_size(Vec2::new(92.0, 26.0), egui::Sense::click_and_drag());
    let hot = resp.hovered() || resp.dragged();
    let hot_e = ease_out_quint(ctx.animate_bool_with_time(
        egui::Id::new("vol_slider_hot"),
        hot,
        0.12,
    ));

    let track_h = 4.0 + 1.5 * hot_e;
    let track = Rect::from_center_size(outer.center(), Vec2::new(outer.width(), track_h));
    let frac = (volume / 100.0).clamp(0.0, 1.0);
    let fill_x = track.left() + track.width() * frac;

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
    painter.circle_filled(
        Pos2::new(fill_x, track.center().y),
        4.5 + 2.0 * hot_e,
        with_alpha(Color32::WHITE, osd_alpha),
    );

    if hot {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let new_frac = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
            return Some(new_frac * 100.0);
        }
    }
    None
}

fn popover_row(
    ui: &mut egui::Ui,
    salt: &str,
    label: &str,
    active: bool,
    width: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), egui::Sense::click());
    let hovered = resp.hovered();
    let hover_e = ease_out_quint(ctx.animate_bool_with_time(id.with("h"), hovered, 0.12));

    let bg = if active {
        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
    } else if hover_e > 0.01 {
        Color32::from_rgba_unmultiplied(255, 255, 255, (18.0 * hover_e) as u8)
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(6), bg);
    }

    if active {
        let ic_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 14.0, rect.center().y),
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
    painter.galley(Pos2::new(rect.left() + 30.0, rect.center().y - g.size().y * 0.5), g, fg);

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
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = ease_out_quint(ctx.animate_bool_with_time(id.with("h"), hovered, 0.12));
    let press_e = ease_out_quint(ctx.animate_bool_with_time(id.with("p"), pressed, 0.09));

    let scale = 1.0 - 0.06 * press_e;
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

fn osd_pill_btn(
    ui: &mut egui::Ui,
    salt: &str,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    osd_alpha: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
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
    let hover_e = ease_out_quint(ctx.animate_bool_with_time(id.with("h"), hovered, 0.12));
    let press_e = ease_out_quint(ctx.animate_bool_with_time(id.with("p"), pressed, 0.09));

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
    painter.rect_filled(draw_rect, CornerRadius::same(6), bg);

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