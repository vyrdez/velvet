use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect, Stroke,
    Vec2,
};

use crate::icons::{Icon, paint_icon};
use crate::motion::ease_out_quint;

/// Netflix-inspired Obsidian OLED palette — zero violet/purple slop.
pub struct Palette;

impl Palette {
    pub const CANVAS: Color32 = Color32::from_rgb(10, 10, 13);           // #0A0A0D
    pub const SURFACE: Color32 = Color32::from_rgb(20, 20, 24);          // #141418
    pub const ELEVATED: Color32 = Color32::from_rgb(28, 28, 34);         // #1C1C22
    pub const ELEVATED_HOVER: Color32 = Color32::from_rgb(38, 38, 46);   // #26262E

    pub const INK: Color32 = Color32::from_rgb(245, 245, 247);           // #F5F5F7
    pub const INK_SECONDARY: Color32 = Color32::from_rgb(168, 168, 179); // #A8A8B3
    pub const INK_MUTED: Color32 = Color32::from_rgb(113, 113, 122);     // #71717A

    /// Disciplined Netflix Cinema Red — primary scrub bar, active indicator, live accents only.
    pub const ACCENT: Color32 = Color32::from_rgb(229, 9, 20);           // #E50914
    #[allow(dead_code)]
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(246, 18, 29);    // #F6121D

    pub const GOLD: Color32 = Color32::from_rgb(245, 197, 24);           // #F5C518
    pub const EMERALD: Color32 = Color32::from_rgb(34, 197, 94);         // #22C55E
    pub const BORDER: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 22);
    pub const BORDER_HOVER: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 64);
    pub const GLASS_BG: Color32 = Color32::from_rgba_premultiplied(16, 16, 20, 228);
}

pub fn install_fonts_and_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let regular_candidates = [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in regular_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("velvet_sans".to_owned(), FontData::from_owned(bytes).into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "velvet_sans".to_owned());
            break;
        }
    }

    let bold_candidates = [
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\SegUIVar.ttf",
    ];
    let mut bold_family: Vec<String> = Vec::new();
    for path in bold_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("velvet_bold".to_owned(), FontData::from_owned(bytes).into());
            bold_family.push("velvet_bold".to_owned());
            break;
        }
    }
    // Append egui's default proportional fallback fonts after velvet_bold
    if let Some(prop) = fonts.families.get(&FontFamily::Proportional) {
        for f in prop {
            if !bold_family.contains(f) {
                bold_family.push(f.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("Bold".into()), bold_family);

    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = Palette::CANVAS;
    style.visuals.window_fill = Palette::SURFACE;
    style.visuals.extreme_bg_color = Palette::CANVAS;
    style.visuals.faint_bg_color = Palette::SURFACE;
    style.visuals.override_text_color = Some(Palette::INK);
    style.visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Palette::INK_SECONDARY);
    style.visuals.widgets.inactive.bg_fill = Palette::ELEVATED;
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    style.visuals.widgets.hovered.bg_fill = Palette::ELEVATED_HOVER;
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    style.visuals.widgets.active.bg_fill = Palette::ACCENT;
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(229, 9, 20, 90);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, Palette::ACCENT);
    style.spacing.scroll = egui::style::ScrollStyle::floating();
    style.animation_time = 0.16;
    ctx.set_style(style);
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bold".into()))
}

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Safe UTF-8 character-boundary truncation (never panics on multi-byte characters).
pub fn truncate_chars(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let taken: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        let trimmed = taken.trim_end();
        format!("{trimmed}...")
    } else {
        taken
    }
}

/// Paints a texture inside `rect` with true rounded corners and custom UV cropping.
pub fn paint_rounded_image(
    ui: &egui::Ui,
    rect: Rect,
    tex: egui::TextureId,
    uv: Rect,
    corner_radius: CornerRadius,
    tint: Color32,
) {
    egui::Image::new(egui::load::SizedTexture::new(tex, rect.size()))
        .uv(uv)
        .corner_radius(corner_radius)
        .tint(tint)
        .paint_at(ui, rect);
}

pub fn paint_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    top: Color32,
    bottom: Color32,
    steps: usize,
) {
    let steps = steps.max(2);
    let h = rect.height() / steps as f32;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let color = lerp_color(top, bottom, t);
        let y0 = rect.top() + i as f32 * h;
        let y1 = if i + 1 == steps { rect.bottom() } else { y0 + h + 0.5 };
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), y0), Pos2::new(rect.right(), y1)),
            0.0,
            color,
        );
    }
}

pub fn paint_horizontal_gradient(
    painter: &egui::Painter,
    rect: Rect,
    left: Color32,
    right: Color32,
    steps: usize,
) {
    let steps = steps.max(2);
    let w = rect.width() / steps as f32;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let color = lerp_color(left, right, t);
        let x0 = rect.left() + i as f32 * w;
        let x1 = if i + 1 == steps { rect.right() } else { x0 + w + 0.5 };
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x0, rect.top()), Pos2::new(x1, rect.bottom())),
            0.0,
            color,
        );
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8;
    let al = (a.a() as f32 + (b.a() as f32 - a.a() as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, bl, al)
}

pub fn with_alpha(c: Color32, alpha: f32) -> Color32 {
    let a = ((c.a() as f32) * alpha.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

/// Emil Kowalski pressable button with optional crisp vector icon and `ease_out_quint` `scale(0.97)` press feedback.
pub fn cinema_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    primary: bool,
    min_size: Vec2,
) -> egui::Response {
    let id = ui.make_persistent_id(id_salt);
    let fg = if primary { Color32::BLACK } else { Palette::INK };
    let font_sz = if min_size.y >= 42.0 { 15.0 } else { 13.5 };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font_bold(font_sz), fg);
    let icon_sz = if min_size.y >= 42.0 { 17.0 } else { 15.0 };
    let icon_gap = if icon.is_some() && !label.is_empty() { 9.0 } else { 0.0 };
    let content_w = galley.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };

    let size = Vec2::new(
        (content_w + 36.0).max(min_size.x),
        min_size.y.max(34.0),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    let press_e = ease_out_quint(ui.ctx().animate_bool_with_time(id.with("press"), pressed, 0.11));
    let hover_e = ease_out_quint(ui.ctx().animate_bool_with_time(id.with("hover"), hovered, 0.15));

    let scale = 1.0 - 0.03 * press_e;
    let scaled_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if primary {
        lerp_color(
            Color32::from_rgb(245, 245, 247),
            Color32::from_rgb(212, 212, 220),
            hover_e * 0.65 + press_e * 0.35,
        )
    } else {
        lerp_color(
            Color32::from_rgba_unmultiplied(44, 44, 52, 220),
            Color32::from_rgba_unmultiplied(68, 68, 80, 238),
            hover_e,
        )
    };

    let painter = ui.painter();
    painter.rect_filled(scaled_rect, CornerRadius::same(6), bg);
    if !primary {
        painter.rect_stroke(
            scaled_rect,
            CornerRadius::same(6),
            Stroke::new(
                1.0_f32,
                lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e),
            ),
            egui::StrokeKind::Inside,
        );
    }

    let start_x = scaled_rect.center().x - content_w * 0.5;
    let mut cursor_x = start_x;
    if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(
            Pos2::new(cursor_x + icon_sz * 0.5, scaled_rect.center().y),
            Vec2::splat(icon_sz * scale),
        );
        paint_icon(painter, ic_rect, ic, fg);
        cursor_x += icon_sz + icon_gap;
    }
    if !label.is_empty() {
        let text_pos = Pos2::new(cursor_x, scaled_rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, fg);
    }

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Reusable pressable pill button (`scale(0.97)` on press) for filters, seasons, settings options, and actions.
pub fn pill_button(
    ui: &mut egui::Ui,
    id_salt: &str,
    icon: Option<Icon>,
    label: &str,
    active: bool,
    accent_active: bool,
) -> egui::Response {
    let id = ui.make_persistent_id(id_salt);
    let fg = if active {
        if accent_active { Color32::WHITE } else { Color32::BLACK }
    } else {
        Palette::INK_SECONDARY
    };
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        if active { font_bold(12.5) } else { font_regular(12.5) },
        fg,
    );
    let icon_sz = 14.0_f32;
    let icon_gap = if icon.is_some() && !label.is_empty() { 6.0 } else { 0.0 };
    let content_w = galley.size().x + if icon.is_some() { icon_sz + icon_gap } else { 0.0 };
    let size = Vec2::new((content_w + 26.0).max(52.0), 32.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());

    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let press_e = ease_out_quint(ui.ctx().animate_bool_with_time(id.with("p"), pressed, 0.10));
    let hover_e = ease_out_quint(ui.ctx().animate_bool_with_time(id.with("h"), hovered, 0.14));

    let scale = 1.0 - 0.03 * press_e;
    let draw_rect = Rect::from_center_size(rect.center(), rect.size() * scale);

    let bg = if active {
        if accent_active { Palette::ACCENT } else { Palette::INK }
    } else {
        lerp_color(Palette::ELEVATED, Palette::ELEVATED_HOVER, hover_e)
    };
    let draw_fg = if active {
        fg
    } else {
        lerp_color(Palette::INK_SECONDARY, Palette::INK, hover_e)
    };

    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(16), bg);
    if !active {
        painter.rect_stroke(
            draw_rect,
            CornerRadius::same(16),
            Stroke::new(1.0_f32, lerp_color(Palette::BORDER, Palette::BORDER_HOVER, hover_e)),
            egui::StrokeKind::Inside,
        );
    }

    let mut cx = draw_rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let ic_rect = Rect::from_center_size(
            Pos2::new(cx + icon_sz * 0.5, draw_rect.center().y),
            Vec2::splat(icon_sz * scale),
        );
        paint_icon(painter, ic_rect, ic, draw_fg);
        cx += icon_sz + icon_gap;
    }
    if !label.is_empty() {
        let text_pos = Pos2::new(cx, draw_rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, draw_fg);
    }

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// Compact pill badge (4K, HDR, DV, Atmos, Seeders).
pub fn paint_badge(
    painter: &egui::Painter,
    pos: Pos2,
    text: &str,
    fg: Color32,
    bg: Color32,
    border: Option<Color32>,
) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), font_bold(11.0), fg);
    let pad = Vec2::new(8.0, 3.0);
    let size = galley.size() + pad * 2.0;
    let rect = Rect::from_min_size(pos, size);
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    if let Some(b) = border {
        painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0_f32, b), egui::StrokeKind::Inside);
    }
    painter.galley(pos + pad, galley, fg);
    size.x
}

pub fn format_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".to_owned();
    }
    let total = secs.floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}