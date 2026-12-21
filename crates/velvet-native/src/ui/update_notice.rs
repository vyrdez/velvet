//! Bottom-right update notification card (shown when a newer GitHub Release exists).
//!
//! Three states share one card so the layout never jumps:
//! available -> downloading (inline progress) -> ready to restart.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke, Vec2};

use crate::icons::{Icon, paint_icon};
use crate::motion::{ease_out_quint, is_reduced_motion};
use crate::theme::{Palette, font_bold, font_regular, with_alpha};
use crate::ui::settings::SettingsAction;
use crate::app::VelvetApp;

const CARD_W: f32 = 340.0;
const CARD_MARGIN: f32 = 24.0;
const CARD_BG: Color32 = Color32::from_rgb(20, 21, 26);
const CARD_BORDER: Color32 = Color32::from_rgb(40, 41, 49);
const BTN_BG_HOVER: Color32 = Color32::from_rgb(255, 255, 255);
const BTN_BG: Color32 = Color32::from_rgb(238, 238, 242);

/// Outcome of a single frame of the notification card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateNoticeAction {
    None,
    StartDownload,
    RestartNow,
    Dismiss,
}

/// First meaningful line of the release notes, trimmed to a single readable sentence.
fn headline_note(notes: Option<&str>) -> Option<String> {
    let line = notes?
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?
        .to_owned();
    Some(line)
}

fn filled_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font = font_bold(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, Color32::BLACK);
    let size = Vec2::new(galley.size().x + 28.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if resp.hovered() { BTN_BG_HOVER } else { BTN_BG };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font_bold(12.5),
        Color32::from_rgb(10, 10, 12),
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn text_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font = font_regular(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Palette::INK_SECONDARY);
    let size = Vec2::new(galley.size().x + 20.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let color = if resp.hovered() {
        Palette::INK
    } else {
        Palette::INK_SECONDARY
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, color);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Renders the notification when an update is available and not dismissed for this tag.
pub fn render_update_notice(app: &mut VelvetApp, ctx: &egui::Context) -> UpdateNoticeAction {
    let Some(tag) = app.settings_page.update_latest_tag.clone() else {
        return UpdateNoticeAction::None;
    };
    if app.update_notice_dismissed_tag.as_deref() == Some(tag.as_str())
        && !app.settings_page.update_downloading
    {
        return UpdateNoticeAction::None;
    }

    let reduced = is_reduced_motion(ctx);
    let appear_id = egui::Id::new("update_notice_appear");
    let raw = ctx.animate_value_with_time(appear_id, 1.0, if reduced { 0.0 } else { 0.28 });
    let t = ease_out_quint(raw);
    if raw < 1.0 {
        ctx.request_repaint();
    }

    let downloading = app.settings_page.update_downloading;
    let ready = app.settings_page.update_ready_to_restart;
    let progress = app.settings_page.update_progress.clone();
    let note = headline_note(app.settings_page.update_notes.as_deref());
    let current = env!("CARGO_PKG_VERSION");
    let accent = app.accent_color();
    let mut action = UpdateNoticeAction::None;

    let slide = (1.0 - t) * 14.0;
    egui::Area::new(egui::Id::new("update_notice_card"))
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-CARD_MARGIN, -CARD_MARGIN + slide))
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_opacity(t);
            let frame = egui::Frame::new()
                .fill(CARD_BG)
                .stroke(Stroke::new(1.0_f32, CARD_BORDER))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(egui::Margin::symmetric(18, 16))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 10],
                    blur: 32,
                    spread: 0,
                    color: Color32::from_black_alpha(150),
                });
            frame.show(ui, |ui| {
                ui.set_width(CARD_W - 36.0);

                // Header: title + dismiss
                ui.horizontal(|ui| {
                    let title = if ready {
                        "Update ready"
                    } else if downloading {
                        "Downloading update"
                    } else {
                        "Update available"
                    };
                    ui.label(
                        egui::RichText::new(title)
                            .font(font_bold(14.0))
                            .color(Palette::INK),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !downloading {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                            let col = if resp.hovered() {
                                Palette::INK
                            } else {
                                Palette::INK_MUTED
                            };
                            paint_icon(
                                ui.painter(),
                                Rect::from_center_size(rect.center(), Vec2::splat(12.0)),
                                Icon::Close,
                                col,
                            );
                            if resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                action = UpdateNoticeAction::Dismiss;
                            }
                        }
                    });
                });

                ui.add_space(2.0);
                ui.label(
                    egui::RichText::new(format!("Velvet {tag}  \u{00B7}  you have v{current}"))
                        .font(font_regular(12.0))
                        .color(Palette::INK_MUTED),
                );

                if !downloading && !ready
                    && let Some(line) = note
                {
                    ui.add_space(10.0);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(line)
                                .font(font_regular(12.5))
                                .color(Palette::INK_SECONDARY),
                        )
                        .wrap(),
                    );
                }

                if downloading {
                    ui.add_space(12.0);
                    let (frac, label) = match progress.as_ref() {
                        Some(p) => {
                            let tot = p.total_bytes.max(1) as f32;
                            let f = (p.downloaded_bytes as f32 / tot).clamp(0.0, 1.0);
                            let done = p.downloaded_bytes as f64 / (1024.0 * 1024.0);
                            let total = p.total_bytes as f64 / (1024.0 * 1024.0);
                            (f, format!("{done:.1} / {total:.1} MB"))
                        }
                        None => (
                            0.04,
                            crate::i18n::tr(app.app_language(), "update.preparing").to_owned(),
                        ),
                    };
                    let (bar, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 3.0), Sense::hover());
                    ui.painter()
                        .rect_filled(bar, CornerRadius::same(2), with_alpha(Palette::INK, 0.10));
                    let fill = Rect::from_min_size(
                        bar.min,
                        Vec2::new((bar.width() * frac).max(4.0), bar.height()),
                    );
                    ui.painter().rect_filled(fill, CornerRadius::same(2), accent);
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(label)
                            .font(FontId::monospace(11.5))
                            .color(Palette::INK_MUTED),
                    );
                } else {
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 0.0);
                        if ready {
                            if filled_button(
                                ui,
                                crate::i18n::tr(app.app_language(), "update.restart_now"),
                            )
                            .clicked()
                            {
                                action = UpdateNoticeAction::RestartNow;
                            }
                            if text_button(
                                ui,
                                crate::i18n::tr(app.app_language(), "update.later"),
                            )
                            .clicked()
                            {
                                action = UpdateNoticeAction::Dismiss;
                            }
                        } else {
                            if filled_button(
                                ui,
                                crate::i18n::tr(app.app_language(), "update.update_now"),
                            )
                            .clicked()
                            {
                                action = UpdateNoticeAction::StartDownload;
                            }
                            if text_button(
                                ui,
                                crate::i18n::tr(app.app_language(), "update.later"),
                            )
                            .clicked()
                            {
                                action = UpdateNoticeAction::Dismiss;
                            }
                        }
                    });
                }
            });
        });

    match action {
        UpdateNoticeAction::StartDownload => {
            app.settings_page.push_action(SettingsAction::DownloadUpdateNow);
            ctx.request_repaint();
        }
        UpdateNoticeAction::RestartNow => {
            app.settings_page
                .push_action(SettingsAction::ApplyUpdateAndRestart);
            ctx.request_repaint();
        }
        UpdateNoticeAction::Dismiss => {
            app.update_notice_dismissed_tag = Some(tag);
            ctx.animate_value_with_time(appear_id, 0.0, 0.0);
            ctx.request_repaint();
        }
        UpdateNoticeAction::None => {}
    }
    action
}
