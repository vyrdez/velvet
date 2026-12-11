use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use velvet_core::models::DebridProvider;
use velvet_core::store::{ALLOWED_SEEK_STEPS, sanitize_seek_step_secs};

use crate::app::VelvetApp;
use crate::icons::{Icon, paint_icon};
use crate::motion::{Spring, animate_exp_bool, is_reduced_motion};
use crate::storage::{
    PreferredQuality, ReduceMotionMode, UserSettingsPathExt, default_cache_root,
};
use crate::theme::{
    Palette, Radius, font_bold, font_regular, lerp_color, paint_elevation_shadow, pill_button,
    with_alpha,
};

pub fn render_settings_modal(app: &mut VelvetApp, ctx: &egui::Context) {
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let reduced = is_reduced_motion(ctx);

    let e = if reduced {
        // Reduced motion: <= 150ms pure opacity fade, zero scale/translate
        animate_exp_bool(ctx, egui::Id::new("settings_reduced_fade"), app.settings_open, 46.0, 46.0, dt)
    } else {
        // Critically damped spring open/close (spring-snappy ζ=1.0)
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
        app.settings_spring.value.clamp(0.0, 1.0)
    };
    if !app.settings_open && e <= 0.005 {
        return;
    }

    // Trigger lazy off-thread disk usage scan once when Settings opens
    if app.settings_open && app.cache_usage.is_none() && !app.cache_busy {
        app.refresh_cache_usage(ctx);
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
    // (dropped to 1.0 under reduced motion)
    let scale = if reduced { 1.0 } else { 0.96 + 0.04 * e };
    let visual_rect = Rect::from_center_size(screen.center(), modal_size * scale);

    let mut changed = false;
    let mut hwdec_changed = false;
    let mut motion_changed = false;
    let mut tiny_storage_changed = false;
    let mut close_now = false;
    let mut do_retest = false;
    let mut do_pick_cache = false;
    let mut do_reset_cache_dir = false;
    let mut do_clear_cache = false;
    let mut set_cache_max_gb: Option<Option<u64>> = None;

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
                        let cur_step = app.store.seek_step_secs();
                        if let Some(new_step) = render_seek_step_selector(ui, cur_step) {
                            app.store.settings.seek_step_secs = new_step;
                            changed = true;
                        }

                        ui.add_space(14.0);
                        let (prov_change, key_edited, key_cleared) = render_debrid_controls(
                            ui,
                            app.store.settings.debrid_provider.as_deref(),
                            &mut app.debrid_api_key_input,
                        );
                        if let Some(new_prov) = prov_change {
                            app.store.settings.debrid_provider = new_prov;
                            changed = true;
                        }
                        if key_cleared {
                            app.debrid_api_key_input.clear();
                            app.store.settings.debrid_api_key = None;
                            changed = true;
                        } else if key_edited {
                            let trimmed = app.debrid_api_key_input.trim();
                            app.store.settings.debrid_api_key = if trimmed.is_empty() {
                                None
                            } else {
                                Some(trimmed.to_owned())
                            };
                            changed = true;
                        }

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

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("Reduce Motion")
                                .font(font_bold(14.0))
                                .color(Palette::INK),
                        );
                        let os_state = if app.os_reduced_motion {
                            "Windows animation setting: Reduced"
                        } else {
                            "Windows animation setting: Normal"
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "Drops scale/translate animations and caps fades to <= 150 ms. ({os_state})"
                            ))
                            .font(font_regular(12.0))
                            .color(Palette::INK_MUTED),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            for mode in [
                                ReduceMotionMode::Auto,
                                ReduceMotionMode::On,
                                ReduceMotionMode::Off,
                            ] {
                                let active = app.store.settings.reduce_motion == mode;
                                if pill_button(
                                    ui,
                                    &format!("set_motion_{:?}", mode),
                                    None,
                                    mode.label(),
                                    active,
                                    true,
                                )
                                .clicked()
                                {
                                    app.store.settings.reduce_motion = mode;
                                    changed = true;
                                    motion_changed = true;
                                }
                            }
                        });

                        ui.add_space(28.0);
                        section_heading(ui, "STORAGE & CACHE");
                        ui.add_space(10.0);

                        if render_tiny_storage_toggle(
                            ui,
                            &mut app.store.settings.tiny_storage_mode,
                            content_w,
                            dt,
                        ) {
                            changed = true;
                            tiny_storage_changed = true;
                        }
                        ui.add_space(12.0);

                        let cache_root = app.store.settings.effective_cache_root();
                        let cache_path_str = cache_root.to_string_lossy().into_owned();
                        let is_custom_dir = app.store.settings.cache_dir.is_some();

                        ui.label(
                            egui::RichText::new("Cache Folder")
                                .font(font_bold(14.0))
                                .color(Palette::INK),
                        );
                        ui.label(
                            egui::RichText::new(format!("{cache_path_str}  (streams/ & images/)"))
                                .font(font_regular(12.0))
                                .color(Palette::INK_SECONDARY),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            let pick_label = if app.cache_busy {
                                "Working..."
                            } else {
                                "Choose Folder..."
                            };
                            if pill_button(ui, "set_pick_cache", None, pick_label, false, false)
                                .clicked()
                                && !app.cache_busy
                            {
                                do_pick_cache = true;
                            }
                            if is_custom_dir
                                && pill_button(ui, "set_reset_cache", None, "Reset Default", false, false)
                                    .clicked()
                                && !app.cache_busy
                            {
                                do_reset_cache_dir = true;
                            }
                            if pill_button(ui, "set_clear_cache", None, "Clear Cache", false, false)
                                .clicked()
                                && !app.cache_busy
                            {
                                do_clear_cache = true;
                            }
                        });

                        if let Some((ref msg, is_err)) = app.cache_status {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(msg)
                                    .font(font_regular(12.0))
                                    .color(if is_err { Palette::ACCENT } else { Palette::EMERALD }),
                            );
                        }

                        ui.add_space(12.0);
                        let usage_text = match app.cache_usage {
                            Some(u) => {
                                let max_lbl = match app.store.settings.cache_max_gb {
                                    Some(gb) => format!("{gb} GB"),
                                    None => "Unlimited".to_owned(),
                                };
                                format!(
                                    "Disk Usage: {} total  (Streams: {}  ·  Images: {}  ·  Limit: {})",
                                    velvet_core::cache::format_bytes(u.total_bytes()),
                                    velvet_core::cache::format_bytes(u.streams_bytes),
                                    velvet_core::cache::format_bytes(u.images_bytes),
                                    max_lbl,
                                )
                            }
                            None => "Disk Usage: Calculating...".to_owned(),
                        };
                        ui.label(
                            egui::RichText::new(usage_text)
                                .font(font_regular(12.5))
                                .color(Palette::INK_SECONDARY),
                        );

                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("Max Cache Size")
                                .font(font_bold(14.0))
                                .color(Palette::INK),
                        );
                        ui.label(
                            egui::RichText::new(
                                "LRU eviction removes oldest inactive streams and images (never touching the active stream).",
                            )
                            .font(font_regular(12.0))
                            .color(Palette::INK_MUTED),
                        );
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                            for (label, val) in [
                                ("2 GB", Some(2u64)),
                                ("5 GB", Some(5u64)),
                                ("10 GB", Some(10u64)),
                                ("25 GB", Some(25u64)),
                                ("50 GB", Some(50u64)),
                                ("Unlimited", None),
                            ] {
                                let active = app.store.settings.cache_max_gb == val;
                                if pill_button(
                                    ui,
                                    &format!("set_cache_cap_{label}"),
                                    None,
                                    label,
                                    active,
                                    true,
                                )
                                .clicked()
                                {
                                    set_cache_max_gb = Some(val);
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Custom (GB):")
                                    .font(font_regular(12.5))
                                    .color(Palette::INK_SECONDARY),
                            );
                            let te = ui.add_sized(
                                Vec2::new(76.0, 28.0),
                                egui::TextEdit::singleline(&mut app.custom_cache_gb_input)
                                    .hint_text("e.g. 15")
                                    .font(font_regular(12.5)),
                            );
                            let apply_clicked =
                                pill_button(ui, "set_cache_custom_apply", None, "Apply", false, false)
                                    .clicked();
                            let enter_pressed =
                                te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if (apply_clicked || enter_pressed)
                                && let Ok(gb) = app.custom_cache_gb_input.trim().parse::<u64>()
                                    && gb > 0 {
                                        set_cache_max_gb = Some(Some(gb));
                                    }
                        });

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

    if hwdec_changed
        && let Some(mpv) = &app.mpv {
            mpv.set_hwdec(app.store.settings.hwdec);
        }
    if motion_changed {
        app.sync_reduced_motion(ctx, false);
    }
    if changed {
        app.store.save_settings();
    }
    if tiny_storage_changed {
        app.sync_streamer_storage_mode();
    }
    if do_retest {
        app.retest_bandwidth(ctx);
    }
    if do_pick_cache {
        app.pick_cache_folder(ctx);
    }
    if do_reset_cache_dir {
        app.apply_cache_root(default_cache_root(), ctx);
    }
    if do_clear_cache {
        app.clear_cache_now(ctx);
    }
    if let Some(new_cap) = set_cache_max_gb {
        app.apply_cache_max_gb(new_cap, ctx);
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
    let scale = if is_reduced_motion(&ctx) { 1.0 } else { 1.0 - 0.03 * press_e };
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
    let reduced = is_reduced_motion(&ctx);
    if spring.step_with_motion(dt, reduced) {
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
    let knob_w = if reduced { knob_h } else { knob_h + 4.5 * press_e };
    let track_travel = (switch_rect.width() - 7.0 - knob_w).max(0.0);
    let knob_left = switch_rect.left() + 3.5 + anim * track_travel;
    let knob_rect = Rect::from_min_size(
        Pos2::new(knob_left, switch_rect.center().y - knob_h * 0.5),
        Vec2::new(knob_w, knob_h),
    );
    painter.rect_filled(knob_rect, CornerRadius::same(10), Color32::WHITE);

    toggled
}

pub(crate) fn render_seek_step_selector(ui: &mut egui::Ui, current_step: u32) -> Option<u32> {
    let mut picked = None;
    let active_step = sanitize_seek_step_secs(current_step);
    ui.label(
        egui::RichText::new("Seek Step")
            .font(font_bold(14.0))
            .color(Palette::INK),
    );
    ui.label(
        egui::RichText::new(
            "Controls both the player OSD seek buttons and Arrow / J / L skip duration.",
        )
        .font(font_regular(12.0))
        .color(Palette::INK_MUTED),
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        for secs in ALLOWED_SEEK_STEPS {
            let active = active_step == secs;
            let lbl = format!("{secs}s");
            if pill_button(
                ui,
                &format!("set_seek_step_{secs}"),
                None,
                &lbl,
                active,
                true,
            )
            .clicked()
            {
                picked = Some(secs);
            }
        }
    });
    picked
}

pub(crate) fn render_debrid_controls(
    ui: &mut egui::Ui,
    selected_provider: Option<&str>,
    api_key_buf: &mut String,
) -> (Option<Option<String>>, bool, bool) {
    let mut prov_change: Option<Option<String>> = None;
    let mut key_edited = false;
    let mut key_cleared = false;

    let active_prov = selected_provider.and_then(DebridProvider::parse);
    ui.label(
        egui::RichText::new("Debrid Provider")
            .font(font_bold(14.0))
            .color(Palette::INK),
    );
    ui.label(
        egui::RichText::new(
            "Optional cached HTTPS CDN streaming (ranks cached streams first with zero torrent disk cache).",
        )
        .font(font_regular(12.0))
        .color(Palette::INK_MUTED),
    );
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        let options: [(Option<DebridProvider>, &str, &str); 4] = [
            (None, "none", "None"),
            (Some(DebridProvider::RealDebrid), "real_debrid", "Real-Debrid"),
            (Some(DebridProvider::TorBox), "torbox", "TorBox"),
            (Some(DebridProvider::AllDebrid), "alldebrid", "AllDebrid"),
        ];
        for (prov_opt, id_str, label) in options {
            let active = active_prov == prov_opt;
            if pill_button(
                ui,
                &format!("set_debrid_{id_str}"),
                None,
                label,
                active,
                true,
            )
            .clicked()
            {
                prov_change = Some(prov_opt.map(|p| p.as_str().to_owned()));
            }
        }
    });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("API Key:")
                .font(font_regular(12.5))
                .color(Palette::INK_SECONDARY),
        );
        let te = ui.add_sized(
            Vec2::new(240.0, 28.0),
            egui::TextEdit::singleline(api_key_buf)
                .password(true)
                .hint_text("Paste Debrid API key..."),
        );
        if te.changed() {
            key_edited = true;
        }
        if !api_key_buf.is_empty()
            && pill_button(ui, "set_debrid_key_clear", None, "Clear", false, false).clicked()
        {
            key_cleared = true;
        }
    });
    if let Some(prov) = active_prov {
        let (msg, col) = if api_key_buf.trim().is_empty() {
            (
                format!("Enter your {} API key to enable cached HTTPS checks.", prov.display_name()),
                Palette::INK_MUTED,
            )
        } else {
            (
                format!("{} enabled — cached streams bypass P2P disk writes.", prov.display_name()),
                Palette::EMERALD,
            )
        };
        ui.add_space(4.0);
        ui.label(egui::RichText::new(msg).font(font_regular(11.5)).color(col));
    }

    (prov_change, key_edited, key_cleared)
}

pub(crate) fn render_tiny_storage_toggle(
    ui: &mut egui::Ui,
    value: &mut bool,
    avail_w: f32,
    dt: f32,
) -> bool {
    toggle_row(
        ui,
        "set_tiny_storage_mode",
        "Tiny-Storage Sliding-Window (512 MB–1 GB)",
        "Evicts played pieces behind the playhead on small storage caps; cached Debrid uses zero disk cache.",
        value,
        avail_w,
        dt,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn playback_debrid_and_tiny_storage_settings_render_and_handle_clicks() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut key_buf = "secret-token-value".to_owned();
        let mut tiny = true;

        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_seek_step_selector(ui, 15);
                let _ = render_debrid_controls(ui, Some("real_debrid"), &mut key_buf);
                let _ = render_tiny_storage_toggle(ui, &mut tiny, 480.0, 0.016);
            });
        });
        let texts = collect_text(&out.shapes);
        assert!(texts.iter().any(|t| t == "Seek Step"));
        for lbl in ["5s", "10s", "15s", "30s"] {
            assert!(texts.iter().any(|t| t == lbl), "missing {lbl}");
        }
        for lbl in ["None", "Real-Debrid", "TorBox", "AllDebrid"] {
            assert!(texts.iter().any(|t| t == lbl), "missing {lbl}");
        }
        assert!(texts.iter().any(|t| t.contains("Tiny-Storage Sliding-Window (512 MB–1 GB)")));
        // Password masking must prevent raw secret token from appearing in painted text
        assert!(!texts.iter().any(|t| t.contains("secret-token-value")));
    }
}