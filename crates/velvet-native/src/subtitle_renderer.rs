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
    ctx: &egui::Context,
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

    let raw_font_size = style.font_size * style.font_scale;
    let effective_font_size = if raw_font_size.is_finite() {
        raw_font_size.clamp(12.0, 72.0)
    } else {
        28.0
    };
    let bold_family = FontFamily::Name("Bold".into());
    let has_bold_family = ctx.fonts(|f| f.families().contains(&bold_family));
    let (font_id, italics, extra_letter_spacing) = match style.font_style.as_str() {
        "mono" => (
            FontId::new(effective_font_size, FontFamily::Monospace),
            false,
            0.0_f32,
        ),
        "bold_sans" => (
            FontId::new(
                effective_font_size,
                if has_bold_family {
                    bold_family
                } else {
                    FontFamily::Proportional
                },
            ),
            false,
            0.0_f32,
        ),
        "serif" => (FontId::proportional(effective_font_size), true, 0.2_f32),
        "rounded" => (
            FontId::proportional((effective_font_size * 1.04).clamp(12.0, 72.0)),
            false,
            0.45_f32,
        ),
        _ => (FontId::proportional(effective_font_size), false, 0.0_f32),
    };
    let padding = Vec2::new(style.padding.x.max(0.0), style.padding.y.max(0.0));
    let max_text_width =
        (viewport.width() * style.max_width_fraction.clamp(0.2, 0.95) - padding.x * 2.0).max(80.0);

    let halign = match style.alignment.as_str() {
        "left" => Align::LEFT,
        "right" => Align::RIGHT,
        _ => Align::Center,
    };

    let text_color = if style.text_color.a() == 0 {
        Color32::WHITE
    } else {
        style.text_color
    };

    let layout_with_color = |color: Color32| {
        let mut job = egui::text::LayoutJob::single_section(
            combined_text.clone(),
            TextFormat {
                font_id: font_id.clone(),
                color,
                italics,
                extra_letter_spacing,
                ..Default::default()
            },
        );
        job.halign = halign;
        job.wrap.max_width = max_text_width;
        painter.layout_job(job)
    };

    let text_galley = layout_with_color(text_color);
    let text_size = text_galley.size();
    let pill_size = text_size + padding * 2.0;

    // Always keep the subtitle pill horizontally centered on screen; only the lines
    // inside the pill follow `job.halign` (left / center / right).
    let min_pill_x = viewport.left() + 16.0;
    let max_pill_x = viewport.right() - 16.0 - pill_size.x;
    let pill_x = if max_pill_x >= min_pill_x {
        (viewport.center().x - pill_size.x * 0.5).clamp(min_pill_x, max_pill_x)
    } else {
        viewport.center().x - pill_size.x * 0.5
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

    // Compensate for egui's galley-local origin (`min.x == -w/2` for Center, `-w` for RIGHT)
    // so the painted text rect always sits pixel-accurately inside `pill_rect`.
    let text_pos = pill_rect.min + padding - text_galley.rect.min.to_vec2();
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
            if style.outline_width.is_finite() && style.outline_width > 0.0 {
                let outline_galley = layout_with_color(style.outline_color);
                let d = style.outline_width.clamp(0.0, 12.0);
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

    painter.galley(text_pos, text_galley, text_color);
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

    fn collect_overlay_geometry(
        shapes: &[egui::epaint::ClippedShape],
    ) -> (Vec<Rect>, Vec<(Rect, String)>) {
        fn visit(
            shape: &egui::Shape,
            rects: &mut Vec<Rect>,
            texts: &mut Vec<(Rect, String)>,
        ) {
            match shape {
                egui::Shape::Rect(r) => rects.push(r.rect),
                egui::Shape::Text(t) => {
                    let painted = t.galley.rect.translate(t.pos.to_vec2());
                    texts.push((painted, t.galley.text().to_owned()));
                }
                egui::Shape::Vec(v) => {
                    for s in v {
                        visit(s, rects, texts);
                    }
                }
                _ => {}
            }
        }

        let mut rects = Vec::new();
        let mut texts = Vec::new();
        for cs in shapes {
            visit(&cs.shape, &mut rects, &mut texts);
        }
        (rects, texts)
    }

    #[test]
    fn render_subtitle_overlay_centers_pill_and_keeps_galley_inside_across_all_variants() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let cues = vec![
            SubtitleCue {
                start_secs: 0.0,
                end_secs: 5.0,
                text: "First subtitle line".to_string(),
            },
            SubtitleCue {
                start_secs: 0.0,
                end_secs: 5.0,
                text: "Second longer subtitle line for alignment check".to_string(),
            },
        ];

        let font_styles = ["sans", "serif", "mono", "rounded", "bold_sans"];
        let alignments = ["left", "center", "right"];
        let edge_styles = ["none", "outline", "drop_shadow", "raised", "depressed"];

        for font_style in font_styles {
            for alignment in alignments {
                for edge_style in edge_styles {
                    let style = SubtitleRenderStyle {
                        font_style: font_style.to_string(),
                        alignment: alignment.to_string(),
                        edge_style: edge_style.to_string(),
                        ..SubtitleRenderStyle::default()
                    };

                    let out = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(viewport),
                            ..Default::default()
                        },
                        |ctx| {
                            let painter = ctx.layer_painter(egui::LayerId::new(
                                egui::Order::Foreground,
                                egui::Id::new("subtitle_overlay_test"),
                            ));
                            render_subtitle_overlay(
                                ctx, &painter, viewport, &cues, 1.0, 0.0, &style,
                            );
                        },
                    );

                    let (rects, texts) = collect_overlay_geometry(&out.shapes);
                    assert_eq!(
                        rects.len(),
                        1,
                        "expected exactly 1 pill rect for ({font_style}, {alignment}, {edge_style})"
                    );
                    let pill_rect = rects[0];
                    assert!(
                        (pill_rect.center().x - viewport.center().x).abs() <= 1.0,
                        "pill_rect not centered for ({font_style}, {alignment}, {edge_style}): pill_center={} viewport_center={}",
                        pill_rect.center().x,
                        viewport.center().x
                    );

                    let (painted_rect, painted_text) = texts.last().expect(
                        "expected painted foreground subtitle galley",
                    );
                    assert!(
                        painted_text.contains("First subtitle line"),
                        "missing subtitle text for ({font_style}, {alignment}, {edge_style})"
                    );
                    assert!(
                        painted_rect.width() > 0.0 && painted_rect.height() > 0.0,
                        "empty painted galley for ({font_style}, {alignment}, {edge_style})"
                    );
                    assert!(
                        painted_rect.left() >= pill_rect.left()
                            && painted_rect.right() <= pill_rect.right()
                            && painted_rect.top() >= pill_rect.top()
                            && painted_rect.bottom() <= pill_rect.bottom(),
                        "painted galley {painted_rect:?} escaped pill_rect {pill_rect:?} for ({font_style}, {alignment}, {edge_style})"
                    );
                }
            }
        }
    }

    #[test]
    fn render_subtitle_overlay_handles_zero_bg_opacity_and_zero_alpha_text() {
        let ctx = egui::Context::default();
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0));
        let cues = vec![SubtitleCue {
            start_secs: 0.0,
            end_secs: 5.0,
            text: "Visible even with transparent background".to_string(),
        }];
        let style = SubtitleRenderStyle {
            bg_opacity: 0.0,
            text_color: Color32::TRANSPARENT,
            font_style: "bold_sans".to_string(),
            alignment: "right".to_string(),
            edge_style: "depressed".to_string(),
            ..SubtitleRenderStyle::default()
        };

        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(viewport),
                ..Default::default()
            },
            |ctx| {
                let painter = ctx.layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::new("subtitle_overlay_edge_test"),
                ));
                render_subtitle_overlay(ctx, &painter, viewport, &cues, 1.0, 0.0, &style);
            },
        );

        let (rects, texts) = collect_overlay_geometry(&out.shapes);
        assert!(rects.is_empty(), "bg_opacity=0 should not paint a backdrop pill");
        let (painted_rect, _) = texts.last().expect("foreground subtitle galley must still paint");
        assert!(
            (painted_rect.center().x - viewport.center().x).abs() <= 1.0,
            "transparent-bg subtitle must remain centered: painted_center={} viewport_center={}",
            painted_rect.center().x,
            viewport.center().x
        );
    }
}
