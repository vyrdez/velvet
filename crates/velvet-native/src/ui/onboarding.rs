//! M3 Taste Onboarding UI — Full-bleed OLED-dark poster picker for building a profile's
//! initial taste vector before entering the personalized Home feed.
//!
//! Strictly decoupled from `VelvetApp`: `render_onboarding` operates on
//! `(&mut OnboardingState, &mut ImageCache, &mut egui::Ui)` and returns an `OnboardingAction`.

use std::collections::HashSet;
use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use velvet_core::models::MediaItem;

use crate::icons::{Icon, paint_icon};
use crate::images::ImageCache;
use crate::motion::{animate_exp_bool, ease_out_quint, is_reduced_motion, stagger_progress};
use crate::theme::{
    LayoutScale, Palette, Radius, Space, cinema_button, font_bold, font_regular, lerp_color,
    padded_section, paint_elevation_shadow, paint_rounded_image, paint_skeleton_rect,
    paint_vertical_gradient_rounded, truncate_chars, with_alpha,
};

const ONBOARDING_BG: Color32 = Color32::from_rgb(8, 8, 11); // #08080B
const MIN_SELECTIONS: usize = 3;
const STAGGER_STEP_SECS: f32 = 0.045; // 45ms stagger, capped at 8 items in `stagger_progress`
const ENTRANCE_DURATION_SECS: f32 = 0.24; // 240ms ease_out_quint
const REDUCED_ENTRANCE_SECS: f32 = 0.14; // <= 140ms opacity-only under reduced motion
const BOTTOM_BAR_HEIGHT: f32 = 80.0;
const SKELETON_COUNT: usize = 18;

/// Persistent UI state for the M3 taste onboarding poster-selection screen.
pub struct OnboardingState {
    pub profile_id: i64,
    pub profile_name: String,
    pub catalog: Vec<MediaItem>,
    pub loading: bool,
    pub selected: HashSet<(String, u64)>,
    pub entered_at: Instant,
}

impl OnboardingState {
    pub fn new(profile_id: i64, profile_name: String, catalog: Vec<MediaItem>) -> Self {
        let loading = catalog.is_empty();
        Self {
            profile_id,
            profile_name,
            catalog,
            loading,
            selected: HashSet::new(),
            entered_at: Instant::now(),
        }
    }
}

/// Action emitted by `render_onboarding` back to the host application.
#[derive(Debug, Clone)]
pub enum OnboardingAction {
    None,
    /// User selected at least 3 titles and clicked Continue.
    Completed(Vec<MediaItem>),
    /// User clicked "Skip for now".
    Skipped,
}

/// Renders the full-bleed taste onboarding screen with header, responsive 2:3 poster grid,
/// and frosted sticky bottom action bar.
pub fn render_onboarding(
    state: &mut OnboardingState,
    images: &mut ImageCache,
    ui: &mut egui::Ui,
) -> OnboardingAction {
    let ctx = ui.ctx().clone();
    let reduced = is_reduced_motion(&ctx);
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let elapsed = state.entered_at.elapsed().as_secs_f32();

    // Idle repaint discipline: drive entrance frames only until the last staggered item settles.
    let entrance_total = if reduced {
        REDUCED_ENTRANCE_SECS
    } else {
        8.0 * STAGGER_STEP_SECS + ENTRANCE_DURATION_SECS
    };
    if elapsed < entrance_total {
        ctx.request_repaint();
    }

    let full_rect = ui.available_rect_before_wrap();
    let full_w = full_rect.width().max(320.0);
    let layout = LayoutScale::for_viewport(full_w);

    // Full-bleed OLED-dark canvas
    ui.painter()
        .rect_filled(full_rect, CornerRadius::ZERO, ONBOARDING_BG);

    let bar_rect = Rect::from_min_max(
        Pos2::new(full_rect.left(), (full_rect.bottom() - BOTTOM_BAR_HEIGHT).max(full_rect.top())),
        full_rect.max,
    );

    // Header entrance (index 0)
    let hdr_t = if reduced {
        (elapsed / REDUCED_ENTRANCE_SECS).clamp(0.0, 1.0)
    } else {
        ease_out_quint((elapsed / ENTRANCE_DURATION_SECS).clamp(0.0, 1.0))
    };

    ui.add_space(Space::XL);

    // Top Header
    padded_section(ui, layout.gutter_x, |ui, _content_w| {
        let wordmark_color = with_alpha(Palette::ACCENT, hdr_t);
        let title_color = with_alpha(Palette::INK, hdr_t);
        let subtitle_color = with_alpha(Palette::INK_SECONDARY, hdr_t);

        ui.label(
            egui::RichText::new("VELVET")
                .font(font_bold(15.0))
                .color(wordmark_color)
                .extra_letter_spacing(3.2),
        );
        ui.add_space(Space::SM);

        let title_size = if full_w >= 1680.0 { 36.0 } else { 30.0 };
        ui.label(
            egui::RichText::new("Pick 3+ you love")
                .font(font_bold(title_size))
                .color(title_color),
        );
        ui.add_space(Space::XS);

        let subtitle = format!(
            "Tailoring Velvet for {} \u{2014} we'll build your home feed from these.",
            state.profile_name
        );
        ui.label(
            egui::RichText::new(subtitle)
                .font(font_regular(layout.body_size))
                .color(subtitle_color),
        );
    });

    ui.add_space(Space::LG);

    // Scrollable responsive poster grid (fills area above the sticky bottom bar)
    let scroll_h = (bar_rect.top() - ui.cursor().top()).max(160.0);
    egui::ScrollArea::vertical()
        .id_salt(("velvet_onboarding_grid", state.profile_id))
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            padded_section(ui, layout.gutter_x, |ui, content_w| {
                let gap = Space::MD;
                let cols = grid_columns(content_w);
                let card_w = ((content_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32)
                    .max(110.0);
                let card_h = card_w * 1.5; // 2:3 poster aspect ratio
                let card_size = Vec2::new(card_w, card_h);

                if state.loading {
                    render_skeleton_grid(ui, cols, gap, card_size);
                } else if state.catalog.is_empty() {
                    ui.add_space(Space::XL);
                    ui.label(
                        egui::RichText::new("No titles available right now. You can skip and start browsing.")
                            .font(font_regular(layout.body_size))
                            .color(Palette::INK_SECONDARY),
                    );
                } else {
                    for (row_idx, chunk) in state.catalog.chunks(cols).enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (col_idx, item) in chunk.iter().enumerate() {
                                let item_idx = row_idx * cols + col_idx;
                                let key = (item.media_type.clone(), item.id);
                                let is_selected = state.selected.contains(&key);

                                if render_poster_card(
                                    ui,
                                    images,
                                    item,
                                    item_idx,
                                    card_size,
                                    is_selected,
                                    elapsed,
                                    dt,
                                    reduced,
                                ) {
                                    if is_selected {
                                        state.selected.remove(&key);
                                    } else {
                                        state.selected.insert(key);
                                    }
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                }

                // Breathing room so the final row clears the frosted bottom bar comfortably
                ui.add_space(Space::LG);
            });
        });

    // Sticky frosted bottom bar
    render_sticky_bottom_bar(ui, bar_rect, layout.gutter_x, state, dt, reduced)
}

/// Computes responsive column count in `[5, 7]` based on available content width.
fn grid_columns(content_w: f32) -> usize {
    if content_w >= 1520.0 {
        7
    } else if content_w >= 1180.0 {
        6
    } else {
        5
    }
}

fn render_skeleton_grid(ui: &mut egui::Ui, cols: usize, gap: f32, card_size: Vec2) {
    let rows = SKELETON_COUNT.div_ceil(cols);
    for r in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in 0..cols {
                if r * cols + c >= SKELETON_COUNT {
                    break;
                }
                let (rect, _) = ui.allocate_exact_size(card_size, Sense::hover());
                paint_skeleton_rect(ui, rect, Radius::CARD);
            }
        });
        ui.add_space(gap);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_poster_card(
    ui: &mut egui::Ui,
    images: &mut ImageCache,
    item: &MediaItem,
    index: usize,
    card_size: Vec2,
    selected: bool,
    elapsed: f32,
    dt: f32,
    reduced: bool,
) -> bool {
    let ctx = ui.ctx().clone();
    let (alloc_rect, response) = ui.allocate_exact_size(card_size, Sense::click());

    // Skip expensive painting when scrolled outside the clip rect
    if !ui.is_rect_visible(alloc_rect.expand(16.0)) {
        return response.clicked();
    }

    let id = ui.make_persistent_id(("onboarding_card", &item.media_type, item.id));
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    // Staggered entrance: 45ms stagger capped at 8 via `stagger_progress`, 240ms ease_out_quint.
    // Under reduced motion: <= 140ms opacity-only with zero translation/scale.
    let (enter_alpha, enter_dy) = if reduced {
        let a = (elapsed / REDUCED_ENTRANCE_SECS).clamp(0.0, 1.0);
        (a, 0.0_f32)
    } else {
        let raw = stagger_progress(elapsed, index, STAGGER_STEP_SECS, ENTRANCE_DURATION_SECS);
        let eased = ease_out_quint(raw);
        (eased, (1.0 - eased) * 14.0)
    };

    // Interruptible hover (~160ms settle), press compression (0.97), and selection state
    let hover_e = animate_exp_bool(&ctx, id.with("hover"), hovered, 24.0, 20.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("press"), pressed, 32.0, 24.0, dt);
    let sel_e = animate_exp_bool(&ctx, id.with("sel"), selected, 24.0, 20.0, dt);

    // Zero layout reflow: compute scaled visual_rect inside fixed alloc_rect.
    // Hover lifts 1.0 -> 1.035; press compresses toward 0.97; reduced motion stays at 1.0.
    let scale = if reduced {
        1.0
    } else {
        let hover_scale = 1.0 + 0.035 * hover_e;
        let press_scale = 1.0 - 0.03 * press_e;
        (hover_scale * press_scale).clamp(0.95, 1.05)
    };

    let center = alloc_rect.center() + Vec2::new(0.0, enter_dy);
    let visual_rect = Rect::from_center_size(center, alloc_rect.size() * scale);
    let cr = CornerRadius::same(Radius::CARD);
    let painter = ui.painter();

    // Soft elevation shadow when hovered or selected (skip transform shadow under reduced motion)
    let shadow_alpha = ((hover_e * 0.75).max(sel_e * 0.45)) * enter_alpha;
    if shadow_alpha > 0.01 {
        paint_elevation_shadow(painter, visual_rect, Radius::CARD, shadow_alpha);
    }

    // Subtle outer crimson glow when selected
    if sel_e > 0.01 {
        let glow_rect = visual_rect.expand(3.0);
        painter.rect_stroke(
            glow_rect,
            CornerRadius::same(Radius::CARD.saturating_add(2)),
            Stroke::new(2.5_f32, with_alpha(Palette::ACCENT, 0.28 * sel_e * enter_alpha)),
            StrokeKind::Outside,
        );
    }

    // Card poster image or skeleton placeholder while decoding
    let mut painted_poster = false;
    if let Some(url) = item.poster_url.as_deref() {
        if let Some((tex, tex_size, img_alpha)) = images.get_or_load(&ctx, url) {
            let uv = cover_uv(tex_size, visual_rect.size());
            let tint = with_alpha(Color32::WHITE, img_alpha * enter_alpha);
            painter.rect_filled(visual_rect, cr, with_alpha(Palette::SURFACE, enter_alpha));
            paint_rounded_image(ui, visual_rect, tex, uv, cr, tint);
            painted_poster = true;
        } else {
            paint_skeleton_rect(ui, visual_rect, Radius::CARD);
        }
    } else {
        painter.rect_filled(visual_rect, cr, with_alpha(Palette::SURFACE, enter_alpha));
    }

    // Bottom scrim + title label for legibility on hover, selection, or fallback
    let scrim_strength = if painted_poster {
        (0.72 + 0.16 * hover_e.max(sel_e)) * enter_alpha
    } else {
        0.85 * enter_alpha
    };
    let scrim_h = (visual_rect.height() * 0.42).clamp(64.0, 124.0);
    let scrim_rect = Rect::from_min_max(
        Pos2::new(visual_rect.left(), visual_rect.bottom() - scrim_h),
        visual_rect.max,
    );
    paint_vertical_gradient_rounded(
        painter,
        scrim_rect,
        Color32::TRANSPARENT,
        Color32::from_rgba_unmultiplied(8, 8, 11, (230.0 * scrim_strength) as u8),
        10,
        Radius::CARD,
    );

    let max_title_chars = ((visual_rect.width() / 7.5) as usize).clamp(14, 28);
    let title_str = truncate_chars(&item.title, max_title_chars);
    let title_galley = painter.layout_no_wrap(
        title_str,
        font_bold(12.5),
        with_alpha(Palette::INK, enter_alpha),
    );
    let meta_str = item.year.as_deref().unwrap_or("");
    let meta_galley = if !meta_str.is_empty() {
        Some(painter.layout_no_wrap(
            meta_str.to_owned(),
            font_regular(11.0),
            with_alpha(Palette::INK_SECONDARY, enter_alpha),
        ))
    } else {
        None
    };

    let pad_x = 10.0;
    let pad_bottom = 10.0;
    let meta_h = meta_galley.as_ref().map_or(0.0, |g| g.size().y + 2.0);
    let title_pos = Pos2::new(
        visual_rect.left() + pad_x,
        visual_rect.bottom() - pad_bottom - meta_h - title_galley.size().y,
    );
    painter.galley(title_pos, title_galley, with_alpha(Palette::INK, enter_alpha));
    if let Some(mg) = meta_galley {
        let meta_pos = Pos2::new(
            visual_rect.left() + pad_x,
            visual_rect.bottom() - pad_bottom - mg.size().y,
        );
        painter.galley(meta_pos, mg, with_alpha(Palette::INK_SECONDARY, enter_alpha));
    }

    // Border: crisp 2.5px crimson when selected, otherwise subtle hover highlight
    if sel_e > 0.01 {
        let border_w = 1.0 + 1.5 * sel_e; // reaches 2.5px when selected
        let border_col = lerp_color(
            lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e),
            Palette::ACCENT,
            sel_e,
        );
        painter.rect_stroke(
            visual_rect,
            cr,
            Stroke::new(border_w, with_alpha(border_col, enter_alpha)),
            StrokeKind::Inside,
        );
    } else {
        let border_col = lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e);
        let stroke_w = if hover_e > 0.05 { 1.5_f32 } else { 1.0_f32 };
        painter.rect_stroke(
            visual_rect,
            cr,
            Stroke::new(stroke_w, with_alpha(border_col, enter_alpha)),
            StrokeKind::Inside,
        );
    }

    // Top-right circular crimson badge with Icon::Check when selected (never scale(0))
    if sel_e > 0.01 {
        let badge_scale = if reduced { 1.0 } else { 0.85 + 0.15 * sel_e };
        let badge_r = 13.0 * badge_scale;
        let badge_center = Pos2::new(visual_rect.right() - 18.0, visual_rect.top() + 18.0);
        let badge_alpha = sel_e * enter_alpha;

        painter.circle_filled(
            badge_center,
            badge_r,
            with_alpha(Palette::ACCENT, badge_alpha),
        );
        painter.circle_stroke(
            badge_center,
            badge_r,
            Stroke::new(1.5_f32, with_alpha(Color32::WHITE, 0.85 * badge_alpha)),
        );
        let icon_rect = Rect::from_center_size(badge_center, Vec2::splat(13.0 * badge_scale));
        paint_icon(
            painter,
            icon_rect,
            Icon::Check,
            with_alpha(Color32::WHITE, badge_alpha),
        );
    }

    response.clicked()
}

fn render_sticky_bottom_bar(
    ui: &mut egui::Ui,
    bar_rect: Rect,
    gutter_x: f32,
    state: &OnboardingState,
    dt: f32,
    reduced: bool,
) -> OnboardingAction {
    let painter = ui.painter();
    // Frosted glass bar background + 1px top border
    painter.rect_filled(bar_rect, CornerRadius::ZERO, Palette::GLASS_BG);
    painter.line_segment(
        [
            Pos2::new(bar_rect.left(), bar_rect.top() + 0.5),
            Pos2::new(bar_rect.right(), bar_rect.top() + 0.5),
        ],
        Stroke::new(1.0_f32, Palette::BORDER_HOVER),
    );

    let count = state.selected.len();
    let ready = count >= MIN_SELECTIONS;
    let mut action = OnboardingAction::None;

    let inner_rect = Rect::from_min_max(
        Pos2::new(bar_rect.left() + gutter_x, bar_rect.top()),
        Pos2::new(bar_rect.right() - gutter_x, bar_rect.bottom()),
    );

    ui.scope_builder(egui::UiBuilder::new().max_rect(inner_rect), |ui| {
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            // Left: live counter badge
            paint_counter_badge(ui, count, ready);

            // Right: Skip for now + Continue
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = Space::MD;

                if crimson_continue_button(ui, "onboarding_continue", "Continue", ready, dt, reduced)
                    .clicked()
                    && ready
                {
                    let selected_items: Vec<MediaItem> = state
                        .catalog
                        .iter()
                        .filter(|item| {
                            state
                                .selected
                                .contains(&(item.media_type.clone(), item.id))
                        })
                        .cloned()
                        .collect();
                    action = OnboardingAction::Completed(selected_items);
                }

                if cinema_button(
                    ui,
                    "onboarding_skip",
                    None,
                    "Skip for now",
                    false,
                    Vec2::new(124.0, 42.0),
                )
                .clicked()
                {
                    action = OnboardingAction::Skipped;
                }
            });
        });
    });

    action
}

fn paint_counter_badge(ui: &mut egui::Ui, count: usize, ready: bool) {
    let text = if ready {
        "Ready to personalize".to_owned()
    } else {
        format!("{count} of {MIN_SELECTIONS} selected")
    };

    let fg = if ready {
        Palette::EMERALD
    } else {
        Palette::INK_SECONDARY
    };
    let bg = if ready {
        Color32::from_rgba_unmultiplied(34, 197, 94, 28)
    } else {
        Palette::ELEVATED
    };
    let border = if ready {
        Color32::from_rgba_unmultiplied(34, 197, 94, 110)
    } else {
        Palette::BORDER_HOVER
    };

    let galley = ui
        .painter()
        .layout_no_wrap(text, font_bold(13.0), fg);
    let icon_w = if ready { 18.0 } else { 14.0 };
    let size = Vec2::new(galley.size().x + icon_w + 28.0, 34.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());

    let painter = ui.painter();
    let cr = CornerRadius::same(Radius::PILL);
    painter.rect_filled(rect, cr, bg);
    painter.rect_stroke(rect, cr, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    let left_x = rect.left() + 12.0;
    if ready {
        let ic_rect = Rect::from_center_size(
            Pos2::new(left_x + 6.0, rect.center().y),
            Vec2::splat(13.0),
        );
        paint_icon(painter, ic_rect, Icon::Check, Palette::EMERALD);
    } else {
        painter.circle_filled(
            Pos2::new(left_x + 4.0, rect.center().y),
            3.5,
            Palette::ACCENT,
        );
    }

    let text_pos = Pos2::new(
        left_x + icon_w,
        rect.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, fg);
}

/// Primary crimson CTA button (`Palette::ACCENT`) with interruptible `0.97` press compression
/// and disabled muted state when fewer than 3 titles are selected.
fn crimson_continue_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    enabled: bool,
    dt: f32,
    reduced: bool,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let id = ui.make_persistent_id(id_salt);
    let fg = if enabled {
        Color32::WHITE
    } else {
        Palette::INK_MUTED
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_bold(14.5), fg);
    let size = Vec2::new((galley.size().x + 48.0).max(136.0), 42.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let hover_e = animate_exp_bool(&ctx, id.with("hover"), hovered, 22.0, 18.0, dt);
    let press_e = animate_exp_bool(&ctx, id.with("press"), pressed, 30.0, 22.0, dt);

    let scale = if reduced || !enabled {
        1.0
    } else {
        1.0 - 0.03 * press_e
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if enabled {
        lerp_color(Palette::ACCENT, Palette::ACCENT_HOVER, hover_e)
    } else {
        Palette::ELEVATED
    };

    let painter = ui.painter();
    let cr = CornerRadius::same(Radius::CONTROL);
    painter.rect_filled(draw_rect, cr, bg);
    if !enabled {
        painter.rect_stroke(draw_rect, cr, Stroke::new(1.0_f32, Palette::BORDER), StrokeKind::Inside);
    }

    let text_pos = draw_rect.center() - galley.size() * 0.5;
    painter.galley(text_pos, galley, fg);

    if hovered {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Center-crop UV rectangle preserving aspect ratio (CSS `object-fit: cover`).
fn cover_uv(tex_size: Vec2, dst_size: Vec2) -> Rect {
    if tex_size.x <= 0.0 || tex_size.y <= 0.0 || dst_size.x <= 0.0 || dst_size.y <= 0.0 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let tex_aspect = tex_size.x / tex_size.y;
    let dst_aspect = dst_size.x / dst_size.y;
    if tex_aspect > dst_aspect {
        let keep_w = (dst_aspect / tex_aspect).clamp(0.0, 1.0);
        let pad = (1.0 - keep_w) * 0.5;
        Rect::from_min_max(Pos2::new(pad, 0.0), Pos2::new(1.0 - pad, 1.0))
    } else {
        let keep_h = (tex_aspect / dst_aspect).clamp(0.0, 1.0);
        let pad = (1.0 - keep_h) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, pad), Pos2::new(1.0, 1.0 - pad))
    }
}
