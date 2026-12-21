use std::f32::consts::{PI, TAU};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use eframe::egui::epaint::PathShape;

use crate::theme::font_bold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Icon {
    Play,
    Pause,
    Rewind10,
    Forward10,
    SeekBack,
    SeekForward,
    MiniPlayer,
    Skip,
    Shortcuts,
    VolumeHigh,
    VolumeMute,
    Maximize,
    Minimize,
    Settings,
    Info,
    Check,
    Plus,
    Close,
    ArrowLeft,
    ArrowRight,
    Search,
    Captions,
    Sliders,
    Refresh,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    ChevronDown,
    GripLines,
    Speed,
    Lock,
    User,
    Edit,
    Trash,
    LogOut,
    Menu,
    Home,
    DownloadCircle,
    Sun,
}

/// Paints crisp geometric vector icons centered inside `rect`.
pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let sw = (s * 0.105).clamp(1.4_f32, 2.6_f32);
    let stroke = Stroke::new(sw, color);

    match icon {
        Icon::Play => {
            let r = s * 0.36;
            let pts = vec![
                Pos2::new(c.x - r * 0.62, c.y - r * 0.88),
                Pos2::new(c.x + r * 0.96, c.y),
                Pos2::new(c.x - r * 0.62, c.y + r * 0.88),
            ];
            painter.add(PathShape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Pause => {
            let bw = (s * 0.20).max(2.6);
            let bh = s * 0.64;
            let gap = s * 0.14;
            let left = Rect::from_center_size(Pos2::new(c.x - gap - bw * 0.5, c.y), Vec2::new(bw, bh));
            let right = Rect::from_center_size(Pos2::new(c.x + gap + bw * 0.5, c.y), Vec2::new(bw, bh));
            painter.rect_filled(left, CornerRadius::same(1), color);
            painter.rect_filled(right, CornerRadius::same(1), color);
        }
        Icon::Rewind10 | Icon::SeekBack => {
            draw_seek_icon(painter, c, s, false, 10, color);
        }
        Icon::Forward10 | Icon::SeekForward => {
            draw_seek_icon(painter, c, s, true, 10, color);
        }
        Icon::MiniPlayer => {
            let outer = Rect::from_center_size(c, Vec2::new(s * 0.80, s * 0.60));
            painter.rect_stroke(outer, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            let pip = Rect::from_min_max(
                Pos2::new(outer.center().x + s * 0.02, outer.center().y - s * 0.02),
                Pos2::new(outer.right() - s * 0.09, outer.bottom() - s * 0.09),
            );
            painter.rect_filled(pip, CornerRadius::same(1), color);
        }
        Icon::Skip => {
            let r = s * 0.34;
            let pts = vec![
                Pos2::new(c.x - r * 0.85, c.y - r * 0.80),
                Pos2::new(c.x + r * 0.38, c.y),
                Pos2::new(c.x - r * 0.85, c.y + r * 0.80),
            ];
            painter.add(PathShape::convex_polygon(pts, color, Stroke::NONE));
            let bar_x = c.x + r * 0.64;
            painter.line_segment(
                [Pos2::new(bar_x, c.y - r * 0.78), Pos2::new(bar_x, c.y + r * 0.78)],
                Stroke::new((sw * 1.15).clamp(1.6_f32, 3.0_f32), color),
            );
        }
        Icon::Shortcuts => {
            let box_r = Rect::from_center_size(c, Vec2::new(s * 0.78, s * 0.74));
            painter.rect_stroke(box_r, CornerRadius::same(4), stroke, egui::StrokeKind::Middle);
            let g = painter.layout_no_wrap("?".to_owned(), font_bold((s * 0.50).max(9.0)), color);
            painter.galley(c - g.size() * 0.5, g, color);
        }
        Icon::VolumeHigh => {
            paint_speaker_body(painter, c, s, color);
            paint_arc(painter, Pos2::new(c.x + s * 0.04, c.y), s * 0.24, -0.34 * PI, 0.34 * PI, 12, stroke);
            paint_arc(painter, Pos2::new(c.x + s * 0.04, c.y), s * 0.39, -0.38 * PI, 0.38 * PI, 14, stroke);
        }
        Icon::VolumeMute => {
            paint_speaker_body(painter, c, s, color);
            let xc = Pos2::new(c.x + s * 0.26, c.y);
            let d = s * 0.14;
            painter.line_segment([Pos2::new(xc.x - d, xc.y - d), Pos2::new(xc.x + d, xc.y + d)], stroke);
            painter.line_segment([Pos2::new(xc.x + d, xc.y - d), Pos2::new(xc.x - d, xc.y + d)], stroke);
        }
        Icon::Maximize => {
            let r = s * 0.35;
            let len = s * 0.22;
            // Top-left
            painter.line_segment([Pos2::new(c.x - r, c.y - r + len), Pos2::new(c.x - r, c.y - r)], stroke);
            painter.line_segment([Pos2::new(c.x - r, c.y - r), Pos2::new(c.x - r + len, c.y - r)], stroke);
            // Top-right
            painter.line_segment([Pos2::new(c.x + r - len, c.y - r), Pos2::new(c.x + r, c.y - r)], stroke);
            painter.line_segment([Pos2::new(c.x + r, c.y - r), Pos2::new(c.x + r, c.y - r + len)], stroke);
            // Bottom-left
            painter.line_segment([Pos2::new(c.x - r, c.y + r - len), Pos2::new(c.x - r, c.y + r)], stroke);
            painter.line_segment([Pos2::new(c.x - r, c.y + r), Pos2::new(c.x - r + len, c.y + r)], stroke);
            // Bottom-right
            painter.line_segment([Pos2::new(c.x + r - len, c.y + r), Pos2::new(c.x + r, c.y + r)], stroke);
            painter.line_segment([Pos2::new(c.x + r, c.y + r), Pos2::new(c.x + r, c.y + r - len)], stroke);
        }
        Icon::Minimize => {
            let r = s * 0.14;
            let len = s * 0.22;
            // Top-left inward corner
            painter.line_segment([Pos2::new(c.x - r - len, c.y - r), Pos2::new(c.x - r, c.y - r)], stroke);
            painter.line_segment([Pos2::new(c.x - r, c.y - r), Pos2::new(c.x - r, c.y - r - len)], stroke);
            // Top-right inward corner
            painter.line_segment([Pos2::new(c.x + r + len, c.y - r), Pos2::new(c.x + r, c.y - r)], stroke);
            painter.line_segment([Pos2::new(c.x + r, c.y - r), Pos2::new(c.x + r, c.y - r - len)], stroke);
            // Bottom-left inward corner
            painter.line_segment([Pos2::new(c.x - r - len, c.y + r), Pos2::new(c.x - r, c.y + r)], stroke);
            painter.line_segment([Pos2::new(c.x - r, c.y + r), Pos2::new(c.x - r, c.y + r + len)], stroke);
            // Bottom-right inward corner
            painter.line_segment([Pos2::new(c.x + r + len, c.y + r), Pos2::new(c.x + r, c.y + r)], stroke);
            painter.line_segment([Pos2::new(c.x + r, c.y + r), Pos2::new(c.x + r, c.y + r + len)], stroke);
        }
        Icon::Settings => {
            let outer_r = s * 0.36;
            let inner_r = s * 0.14;
            let teeth = 8;
            let tooth_stroke = Stroke::new((sw * 1.15).clamp(1.6_f32, 3.0_f32), color);
            for i in 0..teeth {
                let ang = (i as f32) * TAU / (teeth as f32);
                let p0 = Pos2::new(c.x + (outer_r * 0.72) * ang.cos(), c.y + (outer_r * 0.72) * ang.sin());
                let p1 = Pos2::new(c.x + (outer_r * 1.06) * ang.cos(), c.y + (outer_r * 1.06) * ang.sin());
                painter.line_segment([p0, p1], tooth_stroke);
            }
            painter.circle_stroke(c, outer_r * 0.74, stroke);
            painter.circle_stroke(c, inner_r, Stroke::new(sw * 0.85, color));
        }
        Icon::Info => {
            let r = s * 0.40;
            painter.circle_stroke(c, r, stroke);
            painter.circle_filled(Pos2::new(c.x, c.y - r * 0.42), (sw * 0.65).max(1.2), color);
            painter.line_segment(
                [Pos2::new(c.x, c.y - r * 0.06), Pos2::new(c.x, c.y + r * 0.48)],
                Stroke::new((sw * 1.05).clamp(1.5_f32, 2.8_f32), color),
            );
        }
        Icon::Check => {
            let p0 = Pos2::new(c.x - s * 0.30, c.y + s * 0.02);
            let p1 = Pos2::new(c.x - s * 0.08, c.y + s * 0.26);
            let p2 = Pos2::new(c.x + s * 0.34, c.y - s * 0.24);
            painter.add(PathShape::line(vec![p0, p1, p2], Stroke::new(sw * 1.1, color)));
        }
        Icon::Plus => {
            let r = s * 0.34;
            painter.line_segment([Pos2::new(c.x - r, c.y), Pos2::new(c.x + r, c.y)], stroke);
            painter.line_segment([Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r)], stroke);
        }
        Icon::Close => {
            let r = s * 0.28;
            painter.line_segment([Pos2::new(c.x - r, c.y - r), Pos2::new(c.x + r, c.y + r)], stroke);
            painter.line_segment([Pos2::new(c.x + r, c.y - r), Pos2::new(c.x - r, c.y + r)], stroke);
        }
        Icon::ArrowLeft => {
            let r = s * 0.34;
            let tip = Pos2::new(c.x - r, c.y);
            painter.line_segment([tip, Pos2::new(c.x + r, c.y)], stroke);
            painter.line_segment([tip, Pos2::new(c.x - r * 0.12, c.y - r * 0.78)], stroke);
            painter.line_segment([tip, Pos2::new(c.x - r * 0.12, c.y + r * 0.78)], stroke);
        }
        Icon::ArrowRight => {
            let r = s * 0.34;
            let tip = Pos2::new(c.x + r, c.y);
            painter.line_segment([Pos2::new(c.x - r, c.y), tip], stroke);
            painter.line_segment([tip, Pos2::new(c.x + r * 0.12, c.y - r * 0.78)], stroke);
            painter.line_segment([tip, Pos2::new(c.x + r * 0.12, c.y + r * 0.78)], stroke);
        }
        Icon::Search => {
            let glass_c = Pos2::new(c.x - s * 0.08, c.y - s * 0.08);
            let r = s * 0.27;
            painter.circle_stroke(glass_c, r, stroke);
            let h0 = Pos2::new(glass_c.x + r * 0.72, glass_c.y + r * 0.72);
            let h1 = Pos2::new(c.x + s * 0.36, c.y + s * 0.36);
            painter.line_segment([h0, h1], Stroke::new(sw * 1.15, color));
        }
        Icon::Captions => {
            let box_r = Rect::from_center_size(c, Vec2::new(s * 0.80, s * 0.58));
            painter.rect_stroke(box_r, CornerRadius::same(3), stroke, egui::StrokeKind::Middle);
            let ly1 = c.y - s * 0.07;
            let ly2 = c.y + s * 0.10;
            painter.line_segment([Pos2::new(box_r.left() + s * 0.14, ly1), Pos2::new(box_r.left() + s * 0.36, ly1)], Stroke::new(sw * 0.9, color));
            painter.line_segment([Pos2::new(box_r.left() + s * 0.44, ly1), Pos2::new(box_r.right() - s * 0.14, ly1)], Stroke::new(sw * 0.9, color));
            painter.line_segment([Pos2::new(box_r.left() + s * 0.14, ly2), Pos2::new(box_r.left() + s * 0.50, ly2)], Stroke::new(sw * 0.9, color));
            painter.line_segment([Pos2::new(box_r.left() + s * 0.58, ly2), Pos2::new(box_r.right() - s * 0.14, ly2)], Stroke::new(sw * 0.9, color));
        }
        Icon::Sliders => {
            let x0 = c.x - s * 0.36;
            let x1 = c.x + s * 0.36;
            let ys = [c.y - s * 0.24, c.y, c.y + s * 0.24];
            let knobs = [c.x - s * 0.12, c.x + s * 0.16, c.x - s * 0.04];
            let kr = (s * 0.10).max(2.0);
            for i in 0..3 {
                painter.line_segment([Pos2::new(x0, ys[i]), Pos2::new(x1, ys[i])], Stroke::new(sw * 0.85, color));
                painter.circle_filled(Pos2::new(knobs[i], ys[i]), kr, color);
            }
        }
        Icon::Refresh => {
            let r = s * 0.34;
            let start = -0.35 * PI;
            let end = 1.38 * PI;
            paint_arc(painter, c, r, start, end, 20, stroke);
            let tip = Pos2::new(c.x + r * start.cos(), c.y + r * start.sin());
            let a1 = tip + Vec2::new(s * 0.06, -s * 0.17);
            let a2 = tip + Vec2::new(-s * 0.16, -s * 0.02);
            painter.line_segment([tip, a1], stroke);
            painter.line_segment([tip, a2], stroke);
        }
        Icon::ChevronLeft => {
            let dx = s * 0.18;
            let dy = s * 0.34;
            let pts = vec![
                Pos2::new(c.x + dx, c.y - dy),
                Pos2::new(c.x - dx, c.y),
                Pos2::new(c.x + dx, c.y + dy),
            ];
            painter.add(PathShape::line(pts, Stroke::new((sw * 1.15).clamp(1.6_f32, 3.0_f32), color)));
        }
        Icon::ChevronRight => {
            let dx = s * 0.18;
            let dy = s * 0.34;
            let pts = vec![
                Pos2::new(c.x - dx, c.y - dy),
                Pos2::new(c.x + dx, c.y),
                Pos2::new(c.x - dx, c.y + dy),
            ];
            painter.add(PathShape::line(pts, Stroke::new((sw * 1.15).clamp(1.6_f32, 3.0_f32), color)));
        }
        Icon::ChevronUp => {
            let dx = s * 0.34;
            let dy = s * 0.18;
            let pts = vec![
                Pos2::new(c.x - dx, c.y + dy),
                Pos2::new(c.x, c.y - dy),
                Pos2::new(c.x + dx, c.y + dy),
            ];
            painter.add(PathShape::line(pts, Stroke::new((sw * 1.25).clamp(1.8_f32, 3.0_f32), color)));
        }
        Icon::ChevronDown => {
            let dx = s * 0.34;
            let dy = s * 0.18;
            let pts = vec![
                Pos2::new(c.x - dx, c.y - dy),
                Pos2::new(c.x, c.y + dy),
                Pos2::new(c.x + dx, c.y - dy),
            ];
            painter.add(PathShape::line(pts, Stroke::new((sw * 1.25).clamp(1.8_f32, 3.0_f32), color)));
        }
        Icon::GripLines => {
            let half_w = s * 0.34;
            let dy = s * 0.24;
            let grip_stroke = Stroke::new((sw * 1.1).clamp(1.6_f32, 2.4_f32), color);
            for offset in [-dy, 0.0, dy] {
                painter.line_segment(
                    [
                        Pos2::new(c.x - half_w, c.y + offset),
                        Pos2::new(c.x + half_w, c.y + offset),
                    ],
                    grip_stroke,
                );
            }
        }
        Icon::Speed => {
            // Minimal cinema speedometer dial arc + angled needle
            let dc = Pos2::new(c.x, c.y + s * 0.08);
            let r = s * 0.36;
            paint_arc(painter, dc, r, PI, TAU, 18, stroke);
            painter.circle_filled(dc, (sw * 0.85).max(1.6), color);
            let tip = Pos2::new(dc.x + r * 0.62, dc.y - r * 0.58);
            painter.line_segment([dc, tip], stroke);
        }
        Icon::Lock => {
            let body = Rect::from_center_size(
                Pos2::new(c.x, c.y + s * 0.14),
                Vec2::new(s * 0.62, s * 0.46),
            );
            painter.rect_stroke(body, CornerRadius::same(2), stroke, egui::StrokeKind::Middle);
            let shackle_r = s * 0.19;
            let shackle_c = Pos2::new(c.x, c.y - s * 0.17);
            paint_arc(painter, shackle_c, shackle_r, PI, TAU, 16, stroke);
            painter.line_segment(
                [
                    Pos2::new(shackle_c.x - shackle_r, shackle_c.y),
                    Pos2::new(shackle_c.x - shackle_r, body.top()),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(shackle_c.x + shackle_r, shackle_c.y),
                    Pos2::new(shackle_c.x + shackle_r, body.top()),
                ],
                stroke,
            );
            painter.circle_filled(body.center(), (sw * 0.7).max(1.3), color);
        }
        Icon::User => {
            painter.circle_stroke(Pos2::new(c.x, c.y - s * 0.18), s * 0.17, stroke);
            paint_arc(
                painter,
                Pos2::new(c.x, c.y + s * 0.36),
                s * 0.34,
                1.08 * PI,
                1.92 * PI,
                18,
                stroke,
            );
        }
        Icon::Edit => {
            let tip = Pos2::new(c.x - s * 0.34, c.y + s * 0.34);
            let u = Vec2::new(1.0, -1.0).normalized();
            let n = Vec2::new(1.0, 1.0).normalized();
            let hw = s * 0.11;
            let tip_base = tip + u * (s * 0.22);
            let top = tip + u * (s * 0.92);
            let pts = vec![
                tip,
                tip_base - n * hw,
                top - n * hw,
                top + n * hw,
                tip_base + n * hw,
            ];
            painter.add(PathShape::closed_line(pts, stroke));
            let band = tip + u * (s * 0.74);
            painter.line_segment([band - n * hw, band + n * hw], Stroke::new(sw * 0.85, color));
        }
        Icon::Trash => {
            let lid_y = c.y - s * 0.22;
            painter.line_segment(
                [Pos2::new(c.x - s * 0.34, lid_y), Pos2::new(c.x + s * 0.34, lid_y)],
                stroke,
            );
            painter.add(PathShape::line(
                vec![
                    Pos2::new(c.x - s * 0.13, lid_y),
                    Pos2::new(c.x - s * 0.13, c.y - s * 0.35),
                    Pos2::new(c.x + s * 0.13, c.y - s * 0.35),
                    Pos2::new(c.x + s * 0.13, lid_y),
                ],
                stroke,
            ));
            painter.add(PathShape::line(
                vec![
                    Pos2::new(c.x - s * 0.26, lid_y),
                    Pos2::new(c.x - s * 0.21, c.y + s * 0.35),
                    Pos2::new(c.x + s * 0.21, c.y + s * 0.35),
                    Pos2::new(c.x + s * 0.26, lid_y),
                ],
                stroke,
            ));
            let rib_stroke = Stroke::new(sw * 0.85, color);
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.08, c.y - s * 0.08),
                    Pos2::new(c.x - s * 0.07, c.y + s * 0.22),
                ],
                rib_stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + s * 0.08, c.y - s * 0.08),
                    Pos2::new(c.x + s * 0.07, c.y + s * 0.22),
                ],
                rib_stroke,
            );
        }
        Icon::LogOut => {
            painter.add(PathShape::line(
                vec![
                    Pos2::new(c.x - s * 0.02, c.y - s * 0.34),
                    Pos2::new(c.x - s * 0.34, c.y - s * 0.34),
                    Pos2::new(c.x - s * 0.34, c.y + s * 0.34),
                    Pos2::new(c.x - s * 0.02, c.y + s * 0.34),
                ],
                stroke,
            ));
            let tip = Pos2::new(c.x + s * 0.36, c.y);
            painter.line_segment([Pos2::new(c.x - s * 0.12, c.y), tip], stroke);
            painter.add(PathShape::line(
                vec![
                    Pos2::new(c.x + s * 0.16, c.y - s * 0.19),
                    tip,
                    Pos2::new(c.x + s * 0.16, c.y + s * 0.19),
                ],
                stroke,
            ));
        }
        Icon::Menu => {
            let x0 = c.x - s * 0.34;
            let x1 = c.x + s * 0.34;
            let bar_stroke = Stroke::new((sw * 1.05).max(1.8), color);
            for dy in [-0.25_f32, 0.0, 0.25] {
                let y = c.y + s * dy;
                painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], bar_stroke);
            }
        }
        Icon::Home => {
            // Crisp Netflix-style house silhouette
            let roof = vec![
                Pos2::new(c.x, c.y - s * 0.38),
                Pos2::new(c.x + s * 0.40, c.y - s * 0.02),
                Pos2::new(c.x - s * 0.40, c.y - s * 0.02),
            ];
            painter.add(PathShape::convex_polygon(roof, color, Stroke::NONE));
            let left_wall = Rect::from_min_max(
                Pos2::new(c.x - s * 0.28, c.y - s * 0.04),
                Pos2::new(c.x - s * 0.08, c.y + s * 0.36),
            );
            let right_wall = Rect::from_min_max(
                Pos2::new(c.x + s * 0.08, c.y - s * 0.04),
                Pos2::new(c.x + s * 0.28, c.y + s * 0.36),
            );
            let lintel = Rect::from_min_max(
                Pos2::new(c.x - s * 0.28, c.y - s * 0.04),
                Pos2::new(c.x + s * 0.28, c.y + s * 0.10),
            );
            painter.rect_filled(left_wall, 1.0, color);
            painter.rect_filled(right_wall, 1.0, color);
            painter.rect_filled(lintel, 1.0, color);
        }
        Icon::DownloadCircle => {
            let r = s * 0.38;
            painter.circle_stroke(c, r, stroke);
            let y0 = c.y - s * 0.18;
            let y1 = c.y + s * 0.16;
            painter.line_segment([Pos2::new(c.x, y0), Pos2::new(c.x, y1)], stroke);
            painter.add(PathShape::line(
                vec![
                    Pos2::new(c.x - s * 0.14, c.y + s * 0.03),
                    Pos2::new(c.x, y1),
                    Pos2::new(c.x + s * 0.14, c.y + s * 0.03),
                ],
                stroke,
            ));
        }
        Icon::Sun => {
            let r = s * 0.18;
            painter.circle_stroke(c, r, stroke);
            let r_in = s * 0.28;
            let r_out = s * 0.40;
            for i in 0..8 {
                let a = (i as f32) * (TAU / 8.0);
                painter.line_segment(
                    [
                        Pos2::new(c.x + r_in * a.cos(), c.y + r_in * a.sin()),
                        Pos2::new(c.x + r_out * a.cos(), c.y + r_out * a.sin()),
                    ],
                    stroke,
                );
            }
        }
    }
}

fn paint_speaker_body(painter: &egui::Painter, c: Pos2, s: f32, color: Color32) {
    let pts = vec![
        Pos2::new(c.x - s * 0.38, c.y - s * 0.14),
        Pos2::new(c.x - s * 0.18, c.y - s * 0.14),
        Pos2::new(c.x + s * 0.04, c.y - s * 0.34),
        Pos2::new(c.x + s * 0.04, c.y + s * 0.34),
        Pos2::new(c.x - s * 0.18, c.y + s * 0.14),
        Pos2::new(c.x - s * 0.38, c.y + s * 0.14),
    ];
    painter.add(PathShape::convex_polygon(pts, color, Stroke::NONE));
}

fn paint_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    segments: usize,
    stroke: Stroke,
) {
    let segs = segments.max(4);
    let mut pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let t = i as f32 / segs as f32;
        let a = start_rad + (end_rad - start_rad) * t;
        pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    painter.add(PathShape::line(pts, stroke));
}

/// Fast 1.25 rev/s Netflix-red sweeping arc spinner on a subtle dark track ring.
pub fn paint_spinner(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    stroke_w: f32,
    color: Color32,
    time_secs: f64,
) {
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(stroke_w, Color32::from_rgba_unmultiplied(255, 255, 255, 24)),
    );
    let angle = ((time_secs * 1.25) as f32) * TAU;
    let sweep = 1.42 * PI;
    paint_arc(painter, center, radius, angle, angle + sweep, 28, Stroke::new(stroke_w, color));
}

/// Netflix-style circular seek arrow with active `step_secs` (`5`, `10`, `15`, `30`) centered inside.
pub fn draw_seek_icon(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    forward: bool,
    step_secs: u32,
    color: Color32,
) {
    let sw = (size * 0.105).clamp(1.4_f32, 2.6_f32);
    let r = size * 0.40;
    if forward {
        let start = -0.55 * PI;
        let end = -2.32 * PI;
        paint_arc(painter, center, r, start, end, 22, Stroke::new(sw * 0.9, color));
        let tip = Pos2::new(center.x + r * start.cos(), center.y + r * start.sin());
        let a1 = tip + Vec2::new(size * 0.18, size * 0.04);
        let a2 = tip + Vec2::new(-size * 0.04, -size * 0.15);
        let a3 = tip + Vec2::new(-size * 0.06, size * 0.13);
        painter.add(PathShape::convex_polygon(vec![a1, a2, a3], color, Stroke::NONE));
    } else {
        let start = -0.45 * PI;
        let end = 1.32 * PI;
        paint_arc(painter, center, r, start, end, 22, Stroke::new(sw * 0.9, color));
        let tip = Pos2::new(center.x + r * start.cos(), center.y + r * start.sin());
        let a1 = tip + Vec2::new(-size * 0.18, size * 0.04);
        let a2 = tip + Vec2::new(size * 0.04, -size * 0.15);
        let a3 = tip + Vec2::new(size * 0.06, size * 0.13);
        painter.add(PathShape::convex_polygon(vec![a1, a2, a3], color, Stroke::NONE));
    }
    let g = painter.layout_no_wrap(step_secs.to_string(), font_bold((size * 0.36).max(8.5)), color);
    painter.galley(center - g.size() * 0.5 + Vec2::new(0.0, size * 0.04), g, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_seek_icon_and_new_icons_paint_shapes() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let p = ui.painter();
                draw_seek_icon(p, Pos2::new(40.0, 40.0), 32.0, false, 15, Color32::WHITE);
                draw_seek_icon(p, Pos2::new(90.0, 40.0), 32.0, true, 30, Color32::WHITE);
                for (i, icon) in [
                    Icon::SeekBack,
                    Icon::SeekForward,
                    Icon::MiniPlayer,
                    Icon::Skip,
                    Icon::Shortcuts,
                    Icon::ChevronDown,
                    Icon::Speed,
                    Icon::Menu,
                ]
                .into_iter()
                .enumerate()
                {
                    let rect = Rect::from_center_size(Pos2::new(40.0 + i as f32 * 40.0, 90.0), Vec2::splat(24.0));
                    paint_icon(p, rect, icon, Color32::WHITE);
                }
            });
        });
        assert!(!out.shapes.is_empty());
    }
}