use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, TextFormat, Vec2,
};
use velvet_core::subtitles::SubtitleCue;

/// Visual configuration for the native egui subtitle overlay.
#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub struct SubtitleRenderStyle {
    pub font_size: f32,
    pub font_scale: f32,
    pub text_color: Color32,
    pub bg_opacity: f32,
    pub outline_width: f32,
    pub outline_color: Color32,
    pub bottom_margin: f32,
    pub max_width_fraction: f32,
    pub padding: Vec2,
    pub corner_radius: f32,
    /// Font style preset: `"sans"`, `"serif"`, `"mono"`, `"rounded"`, or `"bold_sans"`.
    pub font_style: String,
    /// Horizontal alignment: `"left"`, `"center"`, or `"right"`.
    pub alignment: String,
    /// Edge/shadow preset: `"none"`, `"outline"`, `"drop_shadow"`, `"raised"`, or `"depressed"`.
    pub edge_style: String,
}

impl Default for SubtitleRenderStyle {
    fn default() -> Self {
        Self {
            font_size: 28.0,
            font_scale: 1.0,
            text_color: Color32::WHITE,
            bg_opacity: 0.68,
            outline_width: 1.5,
            outline_color: Color32::from_black_alpha(220),
            bottom_margin: 96.0,
            max_width_fraction: 0.78,
            padding: Vec2::new(16.0, 8.0),
            corner_radius: 8.0,
            font_style: "sans".to_string(),
            alignment: "center".to_string(),
            edge_style: "outline".to_string(),
        }
    }
}

/// Returns all non-empty subtitle cues active at `playback_secs - delay_secs`.
pub fn active_cues_at(
    cues: &[SubtitleCue],
    playback_secs: f64,
    delay_secs: f64,
) -> Vec<&SubtitleCue> {
    let effective_t = playback_secs - delay_secs;
    if !effective_t.is_finite() {
        return Vec::new();
    }

    cues.iter()
        .filter(|cue| {
            cue.start_secs <= effective_t
                && effective_t < cue.end_secs
                && !cue.text.trim().is_empty()
        })
        .collect()
}

/// Renders active subtitle cues centered above the bottom player bar inside `viewport`.
#[allow(dead_code)]
pub fn render_subtitle_overlay(
    _ctx: &egui::Context,
    painter: &egui::Painter,
    viewport: Rect,
    cues: &[SubtitleCue],
    playback_secs: f64,
    delay_secs: f64,
    style: &SubtitleRenderStyle,
) {
    if viewport.width() <= 0.0 || viewport.height() <= 0.0 {
        return;
    }

    let active = active_cues_at(cues, playback_secs, delay_secs);
    if active.is_empty() {
        return;
    }

    let combined_text = active
        .iter()
        .map(|cue| cue.text.trim())
        .collect::<Vec<_>>()
        .join("\n");

    let effective_font_size = (style.font_size * style.font_scale).clamp(12.0, 72.0);
    let font_id = match style.font_style.as_str() {
        "mono" => FontId::new(effective_font_size, FontFamily::Monospace),
        "bold_sans" => FontId::new(effective_font_size, FontFamily::Name("Bold".into())),
        _ => FontId::proportional(effective_font_size),
    };
    let max_text_width =
        (viewport.width() * style.max_width_fraction.clamp(0.2, 0.95) - style.padding.x * 2.0)
            .max(80.0);

    let halign = match style.alignment.as_str() {
        "left" => Align::LEFT,
        "right" => Align::RIGHT,
        _ => Align::Center,
    };

    let layout_with_color = |color: Color32| {
        let mut job = egui::text::LayoutJob::single_section(
            combined_text.clone(),
            TextFormat {
                font_id: font_id.clone(),
                color,
                ..Default::default()
            },
        );
        job.halign = halign;
        job.wrap.max_width = max_text_width;
        painter.layout_job(job)
    };

    let text_galley = layout_with_color(style.text_color);
    let text_size = text_galley.size();
    let pill_size = text_size + style.padding * 2.0;

    let h_margin = 48.0_f32.min(viewport.width() * 0.1);
    let pill_x = match style.alignment.as_str() {
        "left" => viewport.left() + h_margin,
        "right" => (viewport.right() - h_margin - pill_size.x).max(viewport.left() + h_margin),
        _ => viewport.center().x - pill_size.x * 0.5,
    };
    let bottom_y =
        (viewport.bottom() - style.bottom_margin.max(0.0)).max(viewport.top() + pill_size.y);
    let pill_rect = Rect::from_min_size(Pos2::new(pill_x, bottom_y - pill_size.y), pill_size);

    let bg_alpha = (style.bg_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    if bg_alpha > 0 {
        painter.rect_filled(
            pill_rect,
            CornerRadius::same(style.corner_radius.clamp(0.0, 32.0).round() as u8),
            Color32::from_black_alpha(bg_alpha),
        );
    }

    let text_pos = pill_rect.min + style.padding;
    match style.edge_style.as_str() {
        "none" => {}
        "drop_shadow" => {
            let far_shadow = Color32::from_black_alpha(165);
            let near_shadow = Color32::from_black_alpha(210);
            painter.galley(
                text_pos + Vec2::new(2.0, 2.5),
                layout_with_color(far_shadow),
                far_shadow,
            );
            painter.galley(
                text_pos + Vec2::new(1.0, 1.5),
                layout_with_color(near_shadow),
                near_shadow,
            );
        }
        "raised" => {
            let highlight = Color32::from_white_alpha(140);
            let shadow = Color32::from_black_alpha(210);
            painter.galley(
                text_pos + Vec2::new(-1.0, -1.0),
                layout_with_color(highlight),
                highlight,
            );
            painter.galley(
                text_pos + Vec2::new(1.5, 1.5),
                layout_with_color(shadow),
                shadow,
            );
        }
        "depressed" => {
            let shadow = Color32::from_black_alpha(210);
            let highlight = Color32::from_white_alpha(140);
            painter.galley(
                text_pos + Vec2::new(-1.5, -1.5),
                layout_with_color(shadow),
                shadow,
            );
            painter.galley(
                text_pos + Vec2::new(1.0, 1.0),
                layout_with_color(highlight),
                highlight,
            );
        }
        _ => {
            if style.outline_width > 0.0 {
                let outline_galley = layout_with_color(style.outline_color);
                let d = style.outline_width;
                let diag = d * std::f32::consts::FRAC_1_SQRT_2;
                for offset in [
                    Vec2::new(-d, 0.0),
                    Vec2::new(d, 0.0),
                    Vec2::new(0.0, -d),
                    Vec2::new(0.0, d),
                    Vec2::new(-diag, -diag),
                    Vec2::new(diag, -diag),
                    Vec2::new(-diag, diag),
                    Vec2::new(diag, diag),
                ] {
                    painter.galley(
                        text_pos + offset,
                        outline_galley.clone(),
                        style.outline_color,
                    );
                }
            }
        }
    }

    painter.galley(text_pos, text_galley, style.text_color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cues() -> Vec<SubtitleCue> {
        vec![
            SubtitleCue {
                start_secs: 1.0,
                end_secs: 4.0,
                text: "First line".to_string(),
            },
            SubtitleCue {
                start_secs: 3.0,
                end_secs: 6.0,
                text: "Overlapping line".to_string(),
            },
            SubtitleCue {
                start_secs: 7.0,
                end_secs: 9.0,
                text: "   ".to_string(),
            },
        ]
    }

    #[test]
    fn active_cues_respects_boundaries_and_empty_text() {
        let cues = sample_cues();

        assert!(active_cues_at(&cues, 0.99, 0.0).is_empty());
        assert_eq!(active_cues_at(&cues, 1.0, 0.0).len(), 1);
        assert_eq!(active_cues_at(&cues, 3.5, 0.0).len(), 2);
        assert_eq!(active_cues_at(&cues, 4.0, 0.0).len(), 1);
        assert!(active_cues_at(&cues, 6.0, 0.0).is_empty());
        assert!(active_cues_at(&cues, 8.0, 0.0).is_empty());
    }

    #[test]
    fn active_cues_honors_delay_secs() {
        let cues = sample_cues();

        // delay_secs = +2.0 shifts subtitles later, so playback_secs = 3.0 -> effective_t = 1.0
        let active = active_cues_at(&cues, 3.0, 2.0);
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].text, "First line");

        // delay_secs = -1.0 shifts subtitles earlier, so playback_secs = 2.0 -> effective_t = 3.0
        let active_early = active_cues_at(&cues, 2.0, -1.0);
        assert_eq!(active_early.len(), 2);
    }

    #[test]
    fn active_cues_handles_non_finite_time() {
        let cues = sample_cues();
        assert!(active_cues_at(&cues, f64::NAN, 0.0).is_empty());
        assert!(active_cues_at(&cues, f64::INFINITY, 0.0).is_empty());
    }
}
