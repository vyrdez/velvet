#![allow(dead_code)]

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use crate::icons::{Icon, paint_icon, paint_spinner};
use crate::motion::{Spring, exp_decay, is_reduced_motion};
use crate::theme::{
    HARBOR_HAIRLINE, Palette, Radius, Space, font_bold, paint_elevation_shadow,
    paint_rounded_image, truncate_chars, with_alpha,
};

pub const MINI_PLAYER_WIDTH: f32 = 360.0;
pub const MINI_PLAYER_HEIGHT: f32 = 202.0;
pub const MINI_PLAYER_MARGIN: f32 = Space::LG;
pub const MINI_PLAYER_TOP_MARGIN: f32 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MiniCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiniPlayerAction {
    Expand,
    TogglePause,
    Close,
}

#[derive(Debug, Clone)]
pub struct MiniPlayerState {
    pub active: bool,
    pub corner: MiniCorner,
    pub dragging: bool,
    pub drag_offset: Vec2,
    pub x_spring: Spring,
    pub y_spring: Spring,
    pub initialized: bool,
    pub hover_t: f32,
    pub last_viewport: Rect,
}

impl Default for MiniPlayerState {
    fn default() -> Self {
        Self {
            active: false,
            corner: MiniCorner::BottomRight,
            dragging: false,
            drag_offset: Vec2::ZERO,
            x_spring: Spring::snappy(0.0),
            y_spring: Spring::snappy(0.0),
            initialized: false,
            hover_t: 0.0,
            last_viewport: Rect::NOTHING,
        }
    }
}

impl MiniPlayerState {
    pub fn open(&mut self, viewport: Rect) {
        self.active = true;
        self.dragging = false;
        self.hover_t = 0.0;
        if viewport.is_positive() {
            let origin = Self::corner_origin(self.corner, viewport);
            self.x_spring = Spring::snappy(origin.x);
            self.y_spring = Spring::snappy(origin.y);
            self.last_viewport = viewport;
            self.initialized = true;
        } else {
            self.initialized = false;
        }
    }

    pub fn close(&mut self) {
        self.active = false;
        self.dragging = false;
        self.initialized = false;
        self.hover_t = 0.0;
    }

    pub fn corner_origin(corner: MiniCorner, viewport: Rect) -> Pos2 {
        let left = viewport.left() + MINI_PLAYER_MARGIN;
        let right = (viewport.right() - MINI_PLAYER_MARGIN - MINI_PLAYER_WIDTH).max(left);
        let max_top_space = (viewport.height() - MINI_PLAYER_HEIGHT - MINI_PLAYER_MARGIN)
            .max(MINI_PLAYER_MARGIN);
        let top_margin = MINI_PLAYER_TOP_MARGIN.min(max_top_space);
        let top = viewport.top() + top_margin;
        let bottom = (viewport.bottom() - MINI_PLAYER_MARGIN - MINI_PLAYER_HEIGHT).max(top);

        match corner {
            MiniCorner::TopLeft => Pos2::new(left, top),
            MiniCorner::TopRight => Pos2::new(right, top),
            MiniCorner::BottomLeft => Pos2::new(left, bottom),
            MiniCorner::BottomRight => Pos2::new(right, bottom),
        }
    }

    pub fn nearest_corner(center: Pos2, viewport: Rect) -> MiniCorner {
        let mid = viewport.center();
        match (center.x < mid.x, center.y < mid.y) {
            (true, true) => MiniCorner::TopLeft,
            (false, true) => MiniCorner::TopRight,
            (true, false) => MiniCorner::BottomLeft,
            (false, false) => MiniCorner::BottomRight,
        }
    }

    pub fn snap_to_corner(&mut self, corner: MiniCorner, viewport: Rect, reduced_motion: bool) {
        self.corner = corner;
        let origin = Self::corner_origin(corner, viewport);
        self.x_spring.target = origin.x;
        self.y_spring.target = origin.y;
        if reduced_motion {
            self.x_spring.step_with_motion(0.0, true);
            self.y_spring.step_with_motion(0.0, true);
        }
    }

    fn clamp_origin(pos: Pos2, viewport: Rect) -> Pos2 {
        let min_x = viewport.left() + Space::SM;
        let max_x = (viewport.right() - MINI_PLAYER_WIDTH - Space::SM).max(min_x);
        let min_y = viewport.top() + Space::SM;
        let max_y = (viewport.bottom() - MINI_PLAYER_HEIGHT - Space::SM).max(min_y);
        Pos2::new(pos.x.clamp(min_x, max_x), pos.y.clamp(min_y, max_y))
    }
}

/// Renders the floating draggable `360x202` 16:9 in-window Mini-Player with critically damped
/// `Spring::snappy` corner-snapping (instant when `is_reduced_motion(ctx)`).
pub fn render_mini_player(
    ctx: &egui::Context,
    state: &mut MiniPlayerState,
    fbo_texture: Option<(egui::TextureId, [i32; 2])>,
    title: &str,
    paused: bool,
    buffering: bool,
    progress: f32,
) -> Option<MiniPlayerAction> {
    if !state.active {
        return None;
    }

    let viewport = ctx.screen_rect();
    if !viewport.is_positive() {
        return None;
    }

    let reduced = is_reduced_motion(ctx);
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

    if !state.initialized {
        state.open(viewport);
    } else if !state.dragging && state.last_viewport != viewport {
        state.last_viewport = viewport;
        state.snap_to_corner(state.corner, viewport, reduced);
    }

    if !state.dragging {
        let moving_x = state.x_spring.step_with_motion(dt, reduced);
        let moving_y = state.y_spring.step_with_motion(dt, reduced);
        if moving_x || moving_y {
            ctx.request_repaint();
        }
    }

    let origin = MiniPlayerState::clamp_origin(
        Pos2::new(state.x_spring.value, state.y_spring.value),
        viewport,
    );
    let card_size = Vec2::new(MINI_PLAYER_WIDTH, MINI_PLAYER_HEIGHT);
    let card_rect = Rect::from_min_size(origin, card_size);

    let pointer_hover = ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| card_rect.contains(p)));
    let hover_target = if cfg!(target_os = "android") || pointer_hover || state.dragging {
        1.0
    } else {
        0.0
    };
    let lambda = if reduced { 28.0 } else { 18.0 };
    state.hover_t = exp_decay(state.hover_t, hover_target, lambda, dt);
    if (state.hover_t - hover_target).abs() > 0.01 {
        ctx.request_repaint();
    } else {
        state.hover_t = hover_target;
    }

    let mut action: Option<MiniPlayerAction> = None;

    egui::Area::new(egui::Id::new("velvet_mini_player"))
        .order(egui::Order::Foreground)
        .movable(false)
        .sense(egui::Sense::hover())
        .fade_in(false)
        .constrain(false)
        .default_size(card_size)
        .fixed_pos(card_rect.min)
        .show(ctx, |ui| {
            let local_rect = Rect::from_min_size(ui.cursor().min, card_size);
            let btn_size = Vec2::splat(if cfg!(target_os = "android") { 38.0 } else { 28.0 });
            let close_rect = Rect::from_min_size(
                Pos2::new(
                    local_rect.right() - Space::SM - btn_size.x,
                    local_rect.top() + Space::SM,
                ),
                btn_size,
            );
            let expand_rect = Rect::from_min_size(
                Pos2::new(close_rect.left() - Space::XS - btn_size.x, local_rect.top() + Space::SM),
                btn_size,
            );
            let pp_rect = Rect::from_center_size(
                local_rect.center(),
                Vec2::splat(if cfg!(target_os = "android") { 48.0 } else { 40.0 }),
            );

            let over_btn = !state.dragging
                && state.hover_t > 0.02
                && ctx.input(|i| {
                    i.pointer.latest_pos().is_some_and(|p| {
                        expand_rect.contains(p) || close_rect.contains(p) || pp_rect.contains(p)
                    })
                });
            let bg_sense = if over_btn {
                egui::Sense::hover()
            } else {
                egui::Sense::click_and_drag()
            };
            let (rect, drag_resp) = ui.allocate_exact_size(card_size, bg_sense);
            let painter = ui.painter();

            paint_elevation_shadow(painter, rect, Radius::CARD, 0.92);
            painter.rect_filled(rect, CornerRadius::same(Radius::CARD), Palette::CANVAS);

            if let Some((tex, _size)) = fbo_texture {
                paint_rounded_image(
                    ui,
                    rect,
                    tex,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    CornerRadius::same(Radius::CARD),
                    Color32::WHITE,
                );
            }

    let live_accent = ctx
        .data(|d| d.get_temp::<Color32>(egui::Id::new("velvet_live_accent")))
        .unwrap_or(Palette::ACCENT);

    if buffering {
                paint_spinner(
                    painter,
                    rect.center(),
                    16.0,
                    2.4,
                    live_accent,
                    ctx.input(|i| i.time),
                );
                ctx.request_repaint();
            }

            let prog = progress.clamp(0.0, 1.0);
            if prog > 0.001 {
                let bar_h = 2.5;
                let bar_bg = Rect::from_min_max(
                    Pos2::new(rect.left() + 6.0, rect.bottom() - bar_h - 1.0),
                    Pos2::new(rect.right() - 6.0, rect.bottom() - 1.0),
                );
                painter.rect_filled(
                    bar_bg,
                    CornerRadius::same(1),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 42),
                );
                let fill_w = bar_bg.width() * prog;
                let bar_fg = Rect::from_min_size(bar_bg.min, Vec2::new(fill_w, bar_h));
                painter.rect_filled(bar_fg, CornerRadius::same(1), live_accent);
            }

            let hover_active = state.hover_t > 0.2_f32;
            let border_color = if state.dragging || hover_active {
                Color32::from_rgba_unmultiplied(255, 255, 255, 56)
            } else {
                HARBOR_HAIRLINE
            };
            painter.rect_stroke(
                rect,
                CornerRadius::same(Radius::CARD),
                Stroke::new(1.0_f32, border_color),
                egui::StrokeKind::Inside,
            );

            let mut button_hit = false;
            if state.hover_t > 0.02 {
                let alpha = state.hover_t.clamp(0.0, 1.0);
                let top_cap = Rect::from_min_size(rect.min, Vec2::new(rect.width(), Radius::CARD as f32 + 26.0));
                let fade_tail = Rect::from_min_size(
                    Pos2::new(rect.left(), top_cap.bottom()),
                    Vec2::new(rect.width(), 22.0),
                );
                let scrim_top = with_alpha(Color32::from_rgba_unmultiplied(8, 8, 11, 185), alpha);
                painter.rect_filled(
                    top_cap,
                    CornerRadius {
                        nw: Radius::CARD,
                        ne: Radius::CARD,
                        sw: 0,
                        se: 0,
                    },
                    scrim_top,
                );
                crate::theme::paint_vertical_gradient(
                    painter,
                    fade_tail,
                    scrim_top,
                    Color32::TRANSPARENT,
                    4,
                );

                if !title.trim().is_empty() {
                    let title_text = truncate_chars(title.trim(), 26);
                    painter.text(
                        Pos2::new(rect.left() + Space::SM + 4.0, rect.top() + Space::SM + 5.0),
                        egui::Align2::LEFT_TOP,
                        title_text,
                        font_bold(12.5),
                        with_alpha(Palette::INK, alpha),
                    );
                }

                if mini_icon_btn(ui, "mini_expand", expand_rect, Icon::Maximize, alpha, reduced)
                    .clicked()
                {
                    action = Some(MiniPlayerAction::Expand);
                    button_hit = true;
                }
                if mini_icon_btn(ui, "mini_close", close_rect, Icon::Close, alpha, reduced).clicked()
                {
                    action = Some(MiniPlayerAction::Close);
                    button_hit = true;
                }
                let pp_icon = if paused { Icon::Play } else { Icon::Pause };
                if mini_icon_btn(ui, "mini_play_pause", pp_rect, pp_icon, alpha, reduced).clicked() {
                    action = Some(MiniPlayerAction::TogglePause);
                    button_hit = true;
                }
            }

            if !button_hit && (drag_resp.double_clicked() || (cfg!(target_os = "android") && drag_resp.clicked())) {
                action = Some(MiniPlayerAction::Expand);
            }

            if !button_hit && drag_resp.drag_started() {
                if let Some(p) = ctx
                    .input(|i| i.pointer.press_origin().or_else(|| i.pointer.interact_pos()))
                {
                    let off = p - rect.min;
                    state.drag_offset = Vec2::new(
                        off.x.clamp(0.0, MINI_PLAYER_WIDTH),
                        off.y.clamp(0.0, MINI_PLAYER_HEIGHT),
                    );
                } else {
                    state.drag_offset = card_size * 0.5;
                }
                state.dragging = true;
            }

            if state.dragging {
                let primary_down = ctx.input(|i| i.pointer.primary_down());
                if primary_down && !drag_resp.drag_stopped() {
                    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
                    if let Some(p) = ctx.input(|i| i.pointer.latest_pos()) {
                        let clamped = MiniPlayerState::clamp_origin(p - state.drag_offset, viewport);
                        state.x_spring.value = clamped.x;
                        state.x_spring.target = clamped.x;
                        state.x_spring.velocity = 0.0;
                        state.y_spring.value = clamped.y;
                        state.y_spring.target = clamped.y;
                        state.y_spring.velocity = 0.0;
                    }
                } else {
                    state.dragging = false;
                    let cur_center = Pos2::new(
                        state.x_spring.value + MINI_PLAYER_WIDTH * 0.5,
                        state.y_spring.value + MINI_PLAYER_HEIGHT * 0.5,
                    );
                    let target_corner = MiniPlayerState::nearest_corner(cur_center, viewport);
                    state.snap_to_corner(target_corner, viewport, reduced);
                    if !reduced {
                        ctx.request_repaint();
                    }
                }
            } else if !button_hit && drag_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Grab);
            }
        });

    action
}

fn mini_icon_btn(
    ui: &mut egui::Ui,
    id_salt: &str,
    rect: Rect,
    icon: Icon,
    alpha: f32,
    reduced: bool,
) -> egui::Response {
    let resp = ui.interact(rect, egui::Id::new(id_salt), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let scale = if !reduced && resp.is_pointer_button_down_on() {
        0.97_f32
    } else {
        1.0_f32
    };
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let bg_alpha = if resp.hovered() { 215 } else { 155 };
    let painter = ui.painter();
    painter.rect_filled(
        draw_rect,
        CornerRadius::same((draw_rect.height() * 0.5).round() as u8),
        with_alpha(Color32::from_rgba_unmultiplied(16, 16, 22, bg_alpha), alpha),
    );
    painter.rect_stroke(
        draw_rect,
        CornerRadius::same((draw_rect.height() * 0.5).round() as u8),
        Stroke::new(
            1.0_f32,
            with_alpha(Color32::from_rgba_unmultiplied(255, 255, 255, 36), alpha),
        ),
        egui::StrokeKind::Inside,
    );
    paint_icon(
        painter,
        draw_rect.shrink(draw_rect.width() * 0.24),
        icon,
        with_alpha(Palette::INK, alpha),
    );
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::set_reduced_motion;

    fn viewport_1080p() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1920.0, 1080.0))
    }

    fn pointer_input(pos: Pos2, pressed: bool, dt: f32) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(viewport_1080p()),
            predicted_dt: dt,
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn hidden_mini_player_emits_zero_shapes_and_renders_when_active() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let mut state = MiniPlayerState::default();

        let hidden_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(viewport_1080p()),
                ..Default::default()
            },
            |ctx| {
                let act = render_mini_player(ctx, &mut state, None, "Blade Runner 2049", false, false, 0.35);
                assert!(act.is_none());
            },
        );
        assert!(hidden_out.shapes.is_empty(), "inactive mini-player must emit zero shapes");

        state.open(viewport_1080p());
        let visible_out = ctx.run(
            egui::RawInput {
                screen_rect: Some(viewport_1080p()),
                ..Default::default()
            },
            |ctx| {
                let _ = render_mini_player(
                    ctx,
                    &mut state,
                    Some((egui::TextureId::User(1), [1920, 1080])),
                    "Blade Runner 2049",
                    false,
                    false,
                    0.35,
                );
            },
        );
        assert!(!visible_out.shapes.is_empty(), "active mini-player must render frame");
        let expected = MiniPlayerState::corner_origin(MiniCorner::BottomRight, viewport_1080p());
        assert!((state.x_spring.value - expected.x).abs() < 0.1);
        assert!((state.y_spring.value - expected.y).abs() < 0.1);
    }

    #[test]
    fn hover_controls_dispatch_expand_toggle_pause_and_close() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        set_reduced_motion(&ctx, true);

        let mut state = MiniPlayerState::default();
        state.open(viewport_1080p());
        // Complete initial egui::Area sizing pass
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(viewport_1080p()),
                predicted_dt: 0.016,
                ..Default::default()
            },
            |ctx| {
                let _ = render_mini_player(ctx, &mut state, None, "Dune", true, false, 0.5);
            },
        );
        let origin = MiniPlayerState::corner_origin(MiniCorner::BottomRight, viewport_1080p());
        let card = Rect::from_min_size(origin, Vec2::new(MINI_PLAYER_WIDTH, MINI_PLAYER_HEIGHT));

        let close_center = Pos2::new(card.right() - Space::SM - 14.0, card.top() + Space::SM + 14.0);
        let expand_center = Pos2::new(close_center.x - Space::XS - 28.0, close_center.y);
        let play_center = card.center();

        for (pt, expected) in [
            (expand_center, MiniPlayerAction::Expand),
            (play_center, MiniPlayerAction::TogglePause),
            (close_center, MiniPlayerAction::Close),
        ] {
            // Frame 1: pointer hovers over card -> hover controls reveal and register widget rects
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(viewport_1080p()),
                    predicted_dt: 0.016,
                    events: vec![egui::Event::PointerMoved(pt)],
                    ..Default::default()
                },
                |ctx| {
                    let _ = render_mini_player(ctx, &mut state, None, "Dune", true, false, 0.5);
                },
            );
            // Frame 2-3: press and release on revealed hover control
            let mut got = None;
            let _ = ctx.run(pointer_input(pt, true, 0.016), |ctx| {
                got = render_mini_player(ctx, &mut state, None, "Dune", true, false, 0.5);
            });
            let _ = ctx.run(pointer_input(pt, false, 0.016), |ctx| {
                if got.is_none() {
                    got = render_mini_player(ctx, &mut state, None, "Dune", true, false, 0.5);
                }
            });
            assert_eq!(got, Some(expected), "expected {expected:?} at {pt:?}");
        }
    }

    #[test]
    fn pointer_drag_and_release_snaps_to_nearest_corner() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let vp = viewport_1080p();
        let mut state = MiniPlayerState::default();
        state.open(vp);

        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(vp),
                predicted_dt: 0.016,
                ..Default::default()
            },
            |ctx| {
                let _ = render_mini_player(ctx, &mut state, None, "Dune", false, false, 0.25);
            },
        );

        let origin = MiniPlayerState::corner_origin(MiniCorner::BottomRight, vp);
        let grab_pt = Pos2::new(origin.x + 32.0, origin.y + MINI_PLAYER_HEIGHT - 24.0);
        let dest_pt = Pos2::new(140.0, 160.0);

        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(vp),
                predicted_dt: 0.016,
                events: vec![egui::Event::PointerMoved(grab_pt)],
                ..Default::default()
            },
            |ctx| {
                let _ = render_mini_player(ctx, &mut state, None, "Dune", false, false, 0.25);
            },
        );
        let _ = ctx.run(pointer_input(grab_pt, true, 0.016), |ctx| {
            let _ = render_mini_player(ctx, &mut state, None, "Dune", false, false, 0.25);
        });
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(vp),
                predicted_dt: 0.016,
                events: vec![egui::Event::PointerMoved(dest_pt)],
                ..Default::default()
            },
            |ctx| {
                let _ = render_mini_player(ctx, &mut state, None, "Dune", false, false, 0.25);
            },
        );
        assert!(state.dragging, "mini-player should be actively dragging");

        let _ = ctx.run(pointer_input(dest_pt, false, 0.016), |ctx| {
            let _ = render_mini_player(ctx, &mut state, None, "Dune", false, false, 0.25);
        });
        assert!(!state.dragging);
        assert_eq!(state.corner, MiniCorner::TopLeft);
    }

    #[test]
    fn corner_snap_uses_spring_and_snaps_instantly_when_reduced_motion() {
        let vp = viewport_1080p();
        let mut state = MiniPlayerState::default();
        state.open(vp);

        // Dragged near top-left quadrant -> nearest_corner selects TopLeft
        let tl_drop = Pos2::new(260.0, 200.0);
        let picked = MiniPlayerState::nearest_corner(tl_drop, vp);
        assert_eq!(picked, MiniCorner::TopLeft);

        state.x_spring.value = tl_drop.x - MINI_PLAYER_WIDTH * 0.5;
        state.y_spring.value = tl_drop.y - MINI_PLAYER_HEIGHT * 0.5;
        state.snap_to_corner(picked, vp, false);
        let target = MiniPlayerState::corner_origin(MiniCorner::TopLeft, vp);
        assert!((state.x_spring.target - target.x).abs() < 0.01);
        assert!((state.x_spring.value - target.x).abs() > 1.0, "spring should animate when reduced_motion=false");

        for _ in 0..90 {
            state.x_spring.step(1.0 / 60.0);
            state.y_spring.step(1.0 / 60.0);
        }
        assert!((state.x_spring.value - target.x).abs() < 0.01);
        assert!((state.y_spring.value - target.y).abs() < 0.01);

        // Instant snap when reduced_motion is enabled via Context
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        set_reduced_motion(&ctx, true);
        state.x_spring.value = 600.0;
        state.y_spring.value = 500.0;
        state.snap_to_corner(MiniCorner::TopRight, vp, is_reduced_motion(&ctx));
        let tr = MiniPlayerState::corner_origin(MiniCorner::TopRight, vp);
        assert_eq!(state.x_spring.value, tr.x);
        assert_eq!(state.y_spring.value, tr.y);
    }
}
