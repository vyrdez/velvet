use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use crate::app::VelvetApp;
use crate::icons::{Icon, paint_icon};
use crate::motion::{Spring, animate_exp_bool};
use crate::storage::PreferredQuality;
use crate::theme::{
    Palette, Radius, font_bold, font_regular, lerp_color, paint_elevation_shadow, pill_button,
    with_alpha,
};

pub fn render_settings_modal(app: &mut VelvetApp, ctx: &egui::Context) {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

    // Critically damped spring open/close (420/41 open, 560/47.3 close — zero inverted ease-in exit!)
    if app.settings_open {
        app.settings_spring.stiffness = 420.0;
        app.settings_spring.damping = 41.0;
        app.settings_spring.target = 1.0;
    } else {
        app.settings_spring.stiffness = 560.0;
        app.settings_spring.damping = 47.3;
        app.settings_spring.target = 0.0;
    }

    if app.settings_spring.step(dt) {
        ctx.request_repaint();
    }

    let e = app.settings_spring.value.clamp(0.0, 1.0);
    if !app.settings_open && e <= 0.005 {
        return;
    }

    let screen = ctx.screen_rect();

    // Backdrop scrim
    egui::Area::new(egui::Id::new("settings_scrim"))
        .fixed_pos(screen.min)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                rect,
                0.0,
                Color32::from_rgba_unmultiplied(0, 0, 0, (178.0 * e) as u8),
            );
            if resp.clicked() && app.settings_open {
                app.settings_open = false;
            }
        });

    // Fixed layout dimensions (NEVER animate min_size/max_size — zero text reflow jitter!)
    let modal_w = 560.0_f32.min(screen.width() - 48.0).max(360.0);
    let modal_h = 600.0_f32.min(screen.height() - 64.0).max(380.0);
    let modal_size = Vec2::new(modal_w, modal_h);
    let fixed_rect = Rect::from_center_size(screen.center(), modal_size);

    // Visual frame scales subtly 0.96 -> 1.0 around screen center while content keeps fixed width
    let scale = 0.96 + 0.04 * e;
    let visual_rect = Rect::from_center_size(screen.center(), modal_size * scale);

    let mut changed = false;
    let mut hwdec_changed = false;
    let mut close_now = false;
    let mut do_retest = false;

    egui::Area::new(egui::Id::new("settings_modal_card"))
        .fixed_pos(fixed_rect.min)
        .order(egui::Order::Tooltip)
        .show(ctx, |ui| {
            let bg_painter = ui.painter();
            paint_elevation_shadow(bg_painter, visual_rect, Radius::MODAL, e);
            bg_painter.rect_filled(
                visual_rect,
                CornerRadius::same(Radius::MODAL),
                with_alpha(Palette::SURFACE, e),
            );
            bg_painter.rect_stroke(
                visual_rect,
                CornerRadius::same(Radius::MODAL),
                Stroke::new(1.0_f32, with_alpha(Palette::BORDER_HOVER, e)),
                egui::StrokeKind::Inside,
            );
            // Subtle 1px top specular highlight
            let spec_pad = Radius::MODAL as f32;
            bg_painter.line_segment(
                [
                    Pos2::new(visual_rect.left() + spec_pad, visual_rect.top() + 0.5),
                    Pos2::new(visual_rect.right() - spec_pad, visual_rect.top() + 0.5),
                ],
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (30.0 * e) as u8),
                ),
            );

            let inner_rect = fixed_rect.shrink(28.0);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
                ui.set_opacity(e);
                ui.set_min_size(inner_rect.size());
                ui.set_max_size(inner_rect.size());

                // Header
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Settings")
                            .font(font_bold(24.0))
                            .color(Palette::INK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if close_circle_button(ui, "settings_close_btn", dt).clicked() {
                            close_now = true;
                        }
                    });
                });

                ui.add_space(18.0);
                egui::ScrollArea::vertical()
                    .id_salt("settings_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let content_w = ui.available_width();

                        section_heading(ui, "PLAYBACK");
                        ui.add_space(10.0);

                        ui.label(
                            egui::RichText::new("Default Stream Quality")
                                .font(font_bold(14.0))
                                .color(Palette::INK),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Velvet automatically selects the healthiest server matching your preferred tier.",
                            )
                            .font(font_regular(12.5))
                            .color(Palette::INK_MUTED),
                        );
                        ui.add_space(10.0);

                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            for q in [
                                PreferredQuality::Auto,
                                PreferredQuality::Uhd4k,
                                PreferredQuality::Qhd1440p,
                                PreferredQuality::Fhd1080p,
                                PreferredQuality::Hd720p,
                            ] {
                                let active = app.store.settings.preferred_quality == q;
                                if pill_button(
                                    ui,
                                    &format!("set_q_{:?}", q),
                                    None,
                                    q.label(),
                                    active,
                                    true,
                                )
                                .clicked()
                                {
                                    app.store.settings.preferred_quality = q;
                                    changed = true;
                                }
                            }
                        });

                        ui.add_space(14.0);
                        if toggle_row(
                            ui,
                            "set_hwdec",
                            "Hardware Video Decoding",
                            "Use GPU decoding inside the built-in libmpv engine for smooth 4K HDR.",
                            &mut app.store.settings.hwdec,
                            content_w,
                            dt,
                        ) {
                            changed = true;
                            hwdec_changed = true;
                        }

                        ui.add_space(4.0);
                        if toggle_row(
                            ui,
                            "set_autonext",
                            "Auto-Play Next Episode",
                            "Automatically queue the next episode when watching a series.",
                            &mut app.store.settings.auto_play_next,
                            content_w,
                            dt,
                        ) {
                            changed = true;
                        }

                        ui.add_space(28.0);
                        section_heading(ui, "INTERFACE");
                        ui.add_space(10.0);

                        if toggle_row(
                            ui,
                            "set_show_sources",
                            "Show Server Selector on Detail Page",
                            "Off by default for a clean Netflix-style detail page. Turn on to pick individual servers manually.",
                            &mut app.store.settings.show_sources_in_detail,
                            content_w,
                            dt,
                        ) {
                            changed = true;
                        }

                        ui.add_space(28.0);
                        section_heading(ui, "ENGINE & LIBRARY");
                        ui.add_space(10.0);

                        let engine_ok = app.mpv.is_some();
                        ui.horizontal(|ui| {
                            let dot_color = if engine_ok { Palette::EMERALD } else { Palette::ACCENT };
                            let (drect, _) = ui.allocate_exact_size(Vec2::new(10.0, 18.0), egui::Sense::hover());
                            ui.painter().circle_filled(drect.center(), 4.5, dot_color);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(if engine_ok {
                                        "Built-in Player: Embedded libmpv OpenGL Active"
                                    } else {
                                        "Built-in Player: libmpv-2.dll not loaded"
                                    })
                                    .font(font_regular(13.0))
                                    .color(Palette::INK_SECONDARY),
                                )
                                .wrap(),
                            );
                        });

                        ui.add_space(8.0);

                        // Network Speed row: clean left-wrapped text + right-aligned Re-test button (112px reserve, 10px vertical padding)
                        let bw_text = if app.bandwidth_checking {
                            "Checking download speed...".to_owned()
                        } else if let Some(mbps) = app.bandwidth_mbps {
                            let start_tier = if mbps >= 25.0 { "1080p" } else { "720p" };
                            format!(
                                "{:.1} Mbps  ·  Auto fast-starts {} and preloads 4K",
                                mbps, start_tier
                            )
                        } else {
                            "Offline / Unknown  ·  Auto fast-starts 720p and preloads 4K".to_owned()
                        };

                        let btn_reserve = 112.0_f32;
                        let left_w = (content_w - btn_reserve).max(160.0);
                        let title_g = ui.painter().layout(
                            "Network Speed".to_owned(),
                            font_bold(13.5),
                            Palette::INK,
                            left_w,
                        );
                        let sub_g = ui.painter().layout(
                            bw_text,
                            font_regular(12.0),
                            Palette::INK_MUTED,
                            left_w,
                        );
                        let text_h = title_g.size().y + 3.0 + sub_g.size().y;
                        let row_h = (text_h + 20.0).max(52.0);
                        let (row_rect, _) =
                            ui.allocate_exact_size(Vec2::new(content_w, row_h), egui::Sense::hover());

                        let text_top = row_rect.center().y - text_h * 0.5;
                        ui.painter()
                            .galley(Pos2::new(row_rect.left(), text_top), title_g.clone(), Palette::INK);
                        ui.painter().galley(
                            Pos2::new(row_rect.left(), text_top + title_g.size().y + 3.0),
                            sub_g,
                            Palette::INK_MUTED,
                        );

                        if !app.bandwidth_checking {
                            let btn_rect = Rect::from_min_size(
                                Pos2::new(row_rect.right() - 102.0, row_rect.center().y - 16.0),
                                Vec2::new(102.0, 32.0),
                            );
                            let mut btn_ui = ui.new_child(egui::UiBuilder::new().max_rect(btn_rect));
                            if pill_button(
                                &mut btn_ui,
                                "settings_retest_bw",
                                Some(Icon::Refresh),
                                "Re-test",
                                false,
                                false,
                            )
                            .clicked()
                            {
                                do_retest = true;
                            }
                        }

                        ui.add_space(16.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                            let h_count = app.store.history.len();
                            let w_count = app.store.watchlist.len();
                            if pill_button(
                                ui,
                                "settings_clear_history",
                                None,
                                &format!("Clear Continue Watching ({h_count})"),
                                false,
                                false,
                            )
                            .clicked()
                            {
                                app.store.clear_history();
                            }
                            if pill_button(
                                ui,
                                "settings_clear_watchlist",
                                None,
                                &format!("Clear My List ({w_count})"),
                                false,
                                false,
                            )
                            .clicked()
                            {
                                app.store.clear_watchlist();
                            }
                        });
                        ui.add_space(12.0);
                    });
            });
        });

    if hwdec_changed {
        if let Some(mpv) = &app.mpv {
            mpv.set_hwdec(app.store.settings.hwdec);
        }
    }
    if changed {
        app.store.save_settings();
    }
    if do_retest {
        app.retest_bandwidth(ctx);
    }
    if close_now {
        app.settings_open = false;
    }
}

fn close_circle_button(ui: &mut egui::Ui, salt: &str, dt: f32) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(salt);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("h"), hovered, 18.0, 14.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("p"), pressed, 28.0, 22.0, dt);
    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let painter = ui.painter();
    painter.circle_filled(
        draw_rect.center(),
        draw_rect.width() * 0.5,
        lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, hover_e),
    );
    painter.circle_stroke(
        draw_rect.center(),
        draw_rect.width() * 0.5,
        Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e)),
    );
    let ic_rect = Rect::from_center_size(draw_rect.center(), Vec2::splat(14.0 * scale));
    paint_icon(
        painter,
        ic_rect,
        Icon::Close,
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e),
    );

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

fn section_heading(ui: &mut egui::Ui, label: &str) {
    ui.label(
        egui::RichText::new(label)
            .font(font_bold(11.0))
            .color(Palette::INK_MUTED)
            .extra_letter_spacing(1.8),
    );
}

fn toggle_row(
    ui: &mut egui::Ui,
    id_salt: &str,
    title: &str,
    subtitle: &str,
    value: &mut bool,
    avail_w: f32,
    dt: f32,
) -> bool {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let left_w = (avail_w - 64.0).max(160.0);

    let title_g = ui.painter().layout(title.to_owned(), font_bold(14.0), Palette::INK, left_w);
    let sub_g = ui.painter().layout(
        subtitle.to_owned(),
        font_regular(12.0),
        Palette::INK_MUTED,
        left_w,
    );
    let text_h = title_g.size().y + 3.0 + sub_g.size().y;
    let row_h = (text_h + 20.0).max(52.0);

    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, row_h), egui::Sense::hover());

    // Left-aligned wrapped title & subtitle
    let text_top = row_rect.center().y - text_h * 0.5;
    ui.painter()
        .galley(Pos2::new(row_rect.left(), text_top), title_g.clone(), Palette::INK);
    ui.painter().galley(
        Pos2::new(row_rect.left(), text_top + title_g.size().y + 3.0),
        sub_g,
        Palette::INK_MUTED,
    );

    // Vertically centered critically-damped spring toggle switch flush right (500 / 44.7, ζ = 1.0)
    let switch_rect = Rect::from_min_size(
        Pos2::new(row_rect.right() - 48.0, row_rect.center().y - 13.0),
        Vec2::new(48.0, 26.0),
    );
    let resp = ui.interact(switch_rect, id.with("sw"), egui::Sense::click());
    let mut toggled = false;
    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *value = !*value;
        toggled = true;
    }

    let spring_id = id.with("spring");
    let target = if *value { 1.0_f32 } else { 0.0_f32 };
    let mut spring = ctx.data_mut(|d| {
        d.get_temp::<Spring>(spring_id)
            .unwrap_or_else(|| Spring::new(target, 500.0, 44.7))
    });
    spring.stiffness = 500.0;
    spring.damping = 44.7;
    spring.target = target;
    if spring.step(dt) {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(spring_id, spring));

    let anim = spring.value.clamp(0.0, 1.0);
    let pressed = resp.is_pointer_button_down_on();
    let press_e = animate_exp_bool(&ctx, id.with("press"), pressed, 28.0, 22.0, dt);

    let bg = lerp_color(Palette::ELEVATED_HOVER, Palette::ACCENT, anim);
    let painter = ui.painter();
    painter.rect_filled(switch_rect, CornerRadius::same(13), bg);
    painter.rect_stroke(
        switch_rect,
        CornerRadius::same(13),
        Stroke::new(1.0_f32, Palette::BORDER),
        egui::StrokeKind::Inside,
    );

    // Tactile horizontal knob stretch on press
    let knob_h = 19.0_f32;
    let knob_w = knob_h + 4.5 * press_e;
    let track_travel = (switch_rect.width() - 7.0 - knob_w).max(0.0);
    let knob_left = switch_rect.left() + 3.5 + anim * track_travel;
    let knob_rect = Rect::from_min_size(
        Pos2::new(knob_left, switch_rect.center().y - knob_h * 0.5),
        Vec2::new(knob_w, knob_h),
    );
    painter.rect_filled(knob_rect, CornerRadius::same(10), Color32::WHITE);

    toggled
}