use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use crate::app::{EngineEvent, PlayerDrawer, VelvetApp};
use crate::images::cover_uv;
use crate::motion::{ease_drawer, ease_out_quint, progress};
use crate::theme::{
    Palette, font_bold, font_regular, format_time, lerp_color, paint_badge,
    paint_vertical_gradient, with_alpha,
};

pub fn render_player(app: &mut VelvetApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let full_rect = ui.available_rect_before_wrap();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

    // Poll libmpv state at ~10Hz and P2P torrent stats at ~1Hz
    if let Some(p) = app.player.as_mut() {
        if p.last_poll.elapsed() >= Duration::from_millis(100) {
            p.last_poll = Instant::now();
            let include_tracks = p.drawer == PlayerDrawer::Tracks || p.snapshot.audio_tracks.is_empty();
            if let Some(mpv) = &app.mpv {
                let mut snap = mpv.snapshot(include_tracks);
                if !include_tracks {
                    snap.audio_tracks = p.snapshot.audio_tracks.clone();
                    snap.sub_tracks = p.snapshot.sub_tracks.clone();
                }
                p.snapshot = snap;
            }
        }

        if p.last_stats_poll.elapsed() >= Duration::from_secs(1) {
            p.last_stats_poll = Instant::now();
            if let (Some(engine), Some(info)) = (app.engine.clone(), p.stream_info.as_ref()) {
                let hash = info.info_hash.clone();
                let tx = app.tx.clone();
                app.runtime.spawn(async move {
                    if let Some(stats) = engine.get_stream_stats(&hash).await {
                        let _ = tx.send(EngineEvent::StreamStats(stats));
                    }
                });
            }
        }

        // Persist playback position every 10s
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

        // Detect mouse movement to reveal Netflix OSD immediately
        let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
        if pointer_pos != p.last_pointer_pos {
            p.last_pointer_pos = pointer_pos;
            p.last_mouse_move = Instant::now();
        }

        let in_controls_zone = pointer_pos
            .map(|pos| pos.y > full_rect.bottom() - 150.0 || pos.y < full_rect.top() + 92.0)
            .unwrap_or(false);

        let should_show_osd = p.snapshot.paused
            || p.snapshot.buffering
            || p.snapshot.idle
            || p.drawer != PlayerDrawer::None
            || in_controls_zone
            || p.last_mouse_move.elapsed() < Duration::from_millis(2800);

        let target_alpha = if should_show_osd { 1.0 } else { 0.0 };
        let speed = if target_alpha > p.osd_alpha { 10.0 } else { 4.8 };
        p.osd_alpha += (target_alpha - p.osd_alpha) * (1.0 - (-speed * dt).exp());
        if (target_alpha - p.osd_alpha).abs() < 0.005 {
            p.osd_alpha = target_alpha;
        } else {
            ctx.request_repaint();
        }
    }

    // Request periodic repaint during playback for smooth timecode & OSD countdown
    ctx.request_repaint_after(Duration::from_millis(50));

    let Some(p_ro) = app.player.as_ref() else {
        return;
    };

    let osd_alpha = p_ro.osd_alpha;
    let snapshot = p_ro.snapshot.clone();
    let active_source = p_ro.active_source.clone();
    let available_sources = p_ro.available_sources.clone();
    let stream_info = p_ro.stream_info.clone();
    let stream_error = p_ro.stream_error.clone();
    let item = p_ro.item.clone();
    let episode = p_ro.episode.clone();
    let drawer = p_ro.drawer;
    let drawer_opened_at = p_ro.drawer_opened_at;
    let center_flash = p_ro.center_flash;
    let is_fullscreen = p_ro.is_fullscreen;

    // =========================================================================
    // 1. EMBEDDED FULL-WINDOW LIBMPV VIDEO SURFACE (ZERO SEPARATE WINDOW)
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
            // Dimmed cinema backdrop while connecting/buffering first frame
            if let Some((tex, size, alpha)) = app.images.get_or_load(&ctx, url) {
                let uv = cover_uv(size, full_rect.size());
                painter.image(tex, full_rect, uv, with_alpha(Color32::from_gray(90), alpha));
            }
        }
    }

    // Center clickable surface (single click toggles play/pause, double click toggles fullscreen)
    let center_rect = Rect::from_min_max(
        Pos2::new(full_rect.left(), full_rect.top() + 86.0),
        Pos2::new(full_rect.right(), full_rect.bottom() - 134.0),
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
    let mut act_switch_source: Option<velvet_core::models::StreamSource> = None;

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
    // 2. BUFFERING / ERROR CENTER INDICATOR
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
        let box_rect = Rect::from_center_size(full_rect.center(), Vec2::new(320.0, 104.0));
        painter.rect_filled(box_rect, CornerRadius::same(12), Palette::GLASS_BG);
        painter.rect_stroke(
            box_rect,
            CornerRadius::same(12),
            Stroke::new(1.0_f32, Palette::BORDER),
            egui::StrokeKind::Inside,
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(box_rect.shrink(16.0)), |ui| {
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.add_space(10.0);
                let status = if let Some(info) = stream_info.as_ref() {
                    format!(
                        "{:.1} MB/s  ·  {} peers  ·  {:.0}%",
                        info.download_speed_mbps, info.peers_live, info.progress_pct
                    )
                } else {
                    "Connecting to peers...".to_owned()
                };
                ui.label(
                    egui::RichText::new(status)
                        .font(font_bold(13.5))
                        .color(Palette::INK),
                );
            });
        });
    } else if let Some((glyph, flashed_at)) = center_flash {
        let fp = progress(flashed_at.elapsed().as_secs_f32(), 0.45);
        if fp < 1.0 {
            ctx.request_repaint();
            let alpha = 1.0 - ease_out_quint(fp);
            let r = 34.0 + 10.0 * ease_out_quint(fp);
            painter.circle_filled(
                full_rect.center(),
                r,
                Color32::from_rgba_unmultiplied(12, 12, 16, (190.0 * alpha) as u8),
            );
            let g = painter.layout_no_wrap(
                glyph.to_owned(),
                font_bold(22.0),
                with_alpha(Palette::INK, alpha),
            );
            painter.galley(full_rect.center() - g.size() * 0.5, g, Palette::INK);
        }
    }

    // =========================================================================
    // 3. AUTO-HIDING NETFLIX NOW PLAYING OSD (TOP BAR + BOTTOM DOCK)
    // =========================================================================
    if osd_alpha > 0.01 {
        // Top cinema gradient
        let top_rect = Rect::from_min_size(full_rect.min, Vec2::new(full_rect.width(), 108.0));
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
                    if osd_icon_btn(ui, "osd_back", "←", 40.0, osd_alpha).clicked() {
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
                                    "S{:02} E{:02}  ·  {}",
                                    ep.season_number, ep.episode_number, ep.name
                                ))
                                .font(font_regular(13.0))
                                .color(with_alpha(Palette::INK_SECONDARY, osd_alpha)),
                            );
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if let Some(info) = stream_info.as_ref() {
                            let speed = format!(
                                "{:.1} MB/s · {}p",
                                info.download_speed_mbps, info.peers_live
                            );
                            let p = ui.cursor().min;
                            let w = paint_badge(
                                ui.painter(),
                                Pos2::new(p.x - 110.0, p.y - 10.0),
                                &speed,
                                with_alpha(Palette::EMERALD, osd_alpha),
                                Color32::from_rgba_unmultiplied(20, 20, 24, (200.0 * osd_alpha) as u8),
                                Some(with_alpha(Palette::BORDER, osd_alpha)),
                            );
                            ui.allocate_space(Vec2::new(w + 8.0, 20.0));
                        }

                        let mut spec = active_source.quality.clone();
                        if let Some(hdr) = active_source.hdr.as_deref() {
                            spec.push_str(" · ");
                            spec.push_str(hdr);
                        }
                        if let Some(aud) = active_source.audio.as_deref() {
                            spec.push_str(" · ");
                            spec.push_str(aud);
                        }
                        ui.label(
                            egui::RichText::new(spec)
                                .font(font_bold(12.5))
                                .color(with_alpha(Palette::INK_SECONDARY, osd_alpha)),
                        );
                    });
                });
            },
        );

        // Bottom cinema gradient dock
        let bot_h = 136.0;
        let bot_rect = Rect::from_min_max(
            Pos2::new(full_rect.left(), full_rect.bottom() - bot_h),
            full_rect.max,
        );
        paint_vertical_gradient(
            &painter,
            bot_rect,
            Color32::from_rgba_unmultiplied(8, 8, 10, 0),
            Color32::from_rgba_unmultiplied(8, 8, 10, (242.0 * osd_alpha) as u8),
            20,
        );

        // Interactive Netflix Red Scrub Bar with Spring Hover Expansion
        let scrub_outer = Rect::from_min_max(
            Pos2::new(full_rect.left() + 36.0, bot_rect.top() + 26.0),
            Pos2::new(full_rect.right() - 36.0, bot_rect.top() + 56.0),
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
        let dur = snapshot.duration.max(1.0);
        let play_frac = (snapshot.time_pos / dur).clamp(0.0, 1.0) as f32;
        let cache_frac = (snapshot.cache_end / dur).clamp(play_frac as f64, 1.0) as f32;

        // Track background
        painter.rect_filled(
            bar_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(255, 255, 255, (54.0 * osd_alpha) as u8),
        );
        // Buffered cache fill
        let cache_rect = Rect::from_min_max(
            bar_rect.min,
            Pos2::new(bar_rect.left() + bar_rect.width() * cache_frac, bar_rect.bottom()),
        );
        painter.rect_filled(
            cache_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(255, 255, 255, (96.0 * osd_alpha) as u8),
        );
        // Netflix Red played progress
        let played_x = bar_rect.left() + bar_rect.width() * play_frac;
        let played_rect = Rect::from_min_max(bar_rect.min, Pos2::new(played_x, bar_rect.bottom()));
        painter.rect_filled(
            played_rect,
            CornerRadius::same(4),
            with_alpha(Palette::ACCENT, osd_alpha),
        );

        // Glowing thumb on hover/drag
        if scrub_expand > 0.05 {
            painter.circle_filled(
                Pos2::new(played_x, bar_rect.center().y),
                6.5 * scrub_expand + 2.0,
                with_alpha(Palette::ACCENT, osd_alpha),
            );
        }

        // Hover timestamp preview tooltip + click/drag seek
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
                let tip_x = pos.x.clamp(bar_rect.left() + tip_size.x * 0.5, bar_rect.right() - tip_size.x * 0.5);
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
            Pos2::new(full_rect.left() + 36.0, bot_rect.top() + 62.0),
            Pos2::new(full_rect.right() - 36.0, bot_rect.bottom() - 20.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ctrl_rect), |ui| {
            ui.horizontal_centered(|ui| {
                let pp_glyph = if snapshot.paused { "▶" } else { "⏸" };
                if osd_icon_btn(ui, "osd_pp", pp_glyph, 44.0, osd_alpha).clicked() {
                    act_toggle_pause = true;
                }
                ui.add_space(6.0);
                if osd_icon_btn(ui, "osd_rw", "↺10", 42.0, osd_alpha).clicked() {
                    act_seek_rel = Some(-10.0);
                }
                ui.add_space(4.0);
                if osd_icon_btn(ui, "osd_ff", "↻10", 42.0, osd_alpha).clicked() {
                    act_seek_rel = Some(10.0);
                }
                ui.add_space(10.0);
                let vol_glyph = if snapshot.muted || snapshot.volume < 1.0 { "🔇" } else { "🔊" };
                if osd_icon_btn(ui, "osd_mute", vol_glyph, 40.0, osd_alpha).clicked() {
                    act_toggle_mute = true;
                }

                let mut vol = snapshot.volume as f32;
                let vol_slider = ui.add_sized(
                    Vec2::new(96.0, 22.0),
                    egui::Slider::new(&mut vol, 0.0..=100.0).show_value(false),
                );
                if vol_slider.changed() {
                    act_set_vol = Some(vol as f64);
                }

                ui.add_space(16.0);
                let time_str = format!(
                    "{}  /  {}",
                    format_time(snapshot.time_pos),
                    format_time(snapshot.duration)
                );
                ui.label(
                    egui::RichText::new(time_str)
                        .font(font_regular(13.5))
                        .color(with_alpha(Palette::INK_SECONDARY, osd_alpha)),
                );

                // Right side: Fullscreen, Sources, Audio & Subtitles
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let fs_glyph = if is_fullscreen { "🗗" } else { "⛶" };
                    if osd_icon_btn(ui, "osd_fs", fs_glyph, 42.0, osd_alpha).clicked() {
                        act_toggle_fs = true;
                    }
                    ui.add_space(8.0);
                    if osd_pill_btn(
                        ui,
                        "osd_sources",
                        "Sources",
                        drawer == PlayerDrawer::Sources,
                        osd_alpha,
                    )
                    .clicked()
                    {
                        act_drawer = Some(if drawer == PlayerDrawer::Sources {
                            PlayerDrawer::None
                        } else {
                            PlayerDrawer::Sources
                        });
                    }
                    ui.add_space(8.0);
                    if osd_pill_btn(
                        ui,
                        "osd_tracks",
                        "Audio & Subtitles",
                        drawer == PlayerDrawer::Tracks,
                        osd_alpha,
                    )
                    .clicked()
                    {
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

    // =========================================================================
    // 4. FLOATING NETFLIX POPOVER DRAWERS (AUDIO/SUBTITLES OR SOURCES)
    // =========================================================================
    if drawer != PlayerDrawer::None {
        let dp = progress(drawer_opened_at.elapsed().as_secs_f32(), 0.17);
        if dp < 1.0 {
            ctx.request_repaint();
        }
        let de = ease_drawer(dp);
        let pop_w = if drawer == PlayerDrawer::Tracks { 460.0 } else { 440.0 };
        let pop_h = 310.0;
        let anchor = Pos2::new(
            full_rect.right() - pop_w - 36.0,
            full_rect.bottom() - pop_h - 92.0 + (1.0 - de) * 10.0,
        );
        let pop_rect = Rect::from_min_size(anchor, Vec2::new(pop_w, pop_h));

        egui::Area::new(egui::Id::new("player_drawer_popover"))
            .fixed_pos(pop_rect.min)
            .order(egui::Order::Foreground)
            .show(&ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(18, 18, 22, (246.0 * de) as u8))
                    .corner_radius(CornerRadius::same(10))
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_HOVER))
                    .inner_margin(egui::Margin::same(18))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(pop_w - 36.0, pop_h - 36.0));
                        match drawer {
                            PlayerDrawer::Tracks => {
                                ui.columns(2, |cols| {
                                    cols[0].label(
                                        egui::RichText::new("Audio")
                                            .font(font_bold(15.0))
                                            .color(Palette::INK),
                                    );
                                    cols[0].add_space(10.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("drawer_audio")
                                        .max_height(230.0)
                                        .show(&mut cols[0], |ui| {
                                            if snapshot.audio_tracks.is_empty() {
                                                ui.label(
                                                    egui::RichText::new("Default audio track")
                                                        .font(font_regular(13.0))
                                                        .color(Palette::INK_MUTED),
                                                );
                                            }
                                            for t in &snapshot.audio_tracks {
                                                let lbl = if t.selected {
                                                    format!("✓  {}", t.display_label())
                                                } else {
                                                    t.display_label()
                                                };
                                                if ui
                                                    .selectable_label(t.selected, egui::RichText::new(lbl).font(font_regular(13.0)))
                                                    .clicked()
                                                {
                                                    act_audio_track = Some(t.id);
                                                }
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
                                        .max_height(230.0)
                                        .show(&mut cols[1], |ui| {
                                            let any_sub = snapshot.sub_tracks.iter().any(|t| t.selected);
                                            if ui
                                                .selectable_label(
                                                    !any_sub,
                                                    egui::RichText::new(if !any_sub { "✓  Off" } else { "Off" })
                                                        .font(font_regular(13.0)),
                                                )
                                                .clicked()
                                            {
                                                act_sub_track = Some(None);
                                            }
                                            for t in &snapshot.sub_tracks {
                                                let lbl = if t.selected {
                                                    format!("✓  {}", t.display_label())
                                                } else {
                                                    t.display_label()
                                                };
                                                if ui
                                                    .selectable_label(t.selected, egui::RichText::new(lbl).font(font_regular(13.0)))
                                                    .clicked()
                                                {
                                                    act_sub_track = Some(Some(t.id));
                                                }
                                            }
                                        });
                                });
                            }
                            PlayerDrawer::Sources => {
                                ui.label(
                                    egui::RichText::new("Switch Source")
                                        .font(font_bold(15.0))
                                        .color(Palette::INK),
                                );
                                ui.add_space(10.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("drawer_sources")
                                    .max_height(235.0)
                                    .show(ui, |ui| {
                                        for src in available_sources.iter().take(12) {
                                            let is_cur = src.id == active_source.id;
                                            let size = src.size_label.as_deref().unwrap_or("—");
                                            let hdr = src.hdr.as_deref().unwrap_or("");
                                            let lbl = format!(
                                                "{}{} {}  ·  {}  ·  {} peers",
                                                if is_cur { "✓ " } else { "" },
                                                src.quality,
                                                hdr,
                                                size,
                                                src.seeders
                                            );
                                            if ui
                                                .selectable_label(is_cur, egui::RichText::new(lbl).font(font_regular(13.0)))
                                                .clicked()
                                                && !is_cur
                                            {
                                                act_switch_source = Some(src.clone());
                                            }
                                        }
                                    });
                            }
                            PlayerDrawer::None => {}
                        }
                    });
            });
    }

    // Apply player actions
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
            p.center_flash = Some((if next_p { "⏸" } else { "▶" }, Instant::now()));
            p.last_mouse_move = Instant::now();
        }
    }
    if let Some(delta) = act_seek_rel {
        if let Some(mpv) = &app.mpv {
            mpv.seek_relative(delta);
        }
        if let Some(p) = app.player.as_mut() {
            p.center_flash = Some((if delta < 0.0 { "↺ 10s" } else { "↻ 10s" }, Instant::now()));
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
            p.drawer_opened_at = Instant::now();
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
    if let Some(new_src) = act_switch_source {
        app.start_playback(item, episode, new_src, available_sources, &ctx);
    }
}

fn osd_icon_btn(
    ui: &mut egui::Ui,
    salt: &str,
    glyph: &str,
    size: f32,
    osd_alpha: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_t = ctx.animate_bool_with_time(id.with("h"), hovered, 0.12);
    let press_t = ctx.animate_bool_with_time(id.with("p"), pressed, 0.09);

    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.06 * press_t));
    let painter = ui.painter();
    if hover_t > 0.01 {
        painter.circle_filled(
            draw_rect.center(),
            draw_rect.width() * 0.48,
            Color32::from_rgba_unmultiplied(255, 255, 255, (28.0 * hover_t * osd_alpha) as u8),
        );
    }
    let g = painter.layout_no_wrap(
        glyph.to_owned(),
        font_bold(if glyph.len() > 2 { 13.0 } else { 18.0 }),
        with_alpha(Palette::INK, osd_alpha),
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
    label: &str,
    active: bool,
    osd_alpha: f32,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let g = ui.painter().layout_no_wrap(
        label.to_owned(),
        font_bold(13.0),
        with_alpha(if active { Color32::BLACK } else { Palette::INK }, osd_alpha),
    );
    let size = Vec2::new(g.size().x + 26.0, 36.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_t = ctx.animate_bool_with_time(id.with("h"), hovered, 0.12);
    let press_t = ctx.animate_bool_with_time(id.with("p"), pressed, 0.09);

    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * press_t));
    let bg = if active {
        with_alpha(Palette::INK, osd_alpha)
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(255, 255, 255, (20.0 * osd_alpha) as u8),
            Color32::from_rgba_unmultiplied(255, 255, 255, (44.0 * osd_alpha) as u8),
            hover_t,
        )
    };
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(6), bg);
    painter.galley(draw_rect.center() - g.size() * 0.5, g, Palette::INK);
    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}