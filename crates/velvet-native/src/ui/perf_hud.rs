use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use crate::app::VelvetApp;
use crate::telemetry::{MetricEvent, now_unix_ms, process_rss_mb, record_metric};
use crate::theme::{Palette, Radius, font_bold, font_regular, with_alpha};

const SAMPLE_CAP: usize = 240;
const AGG_WINDOW_SECS: f32 = 5.0;
const RAM_SAMPLE_SECS: u64 = 10;

pub struct PerfHud {
    pub visible: bool,
    samples_ms: [f32; SAMPLE_CAP],
    sample_idx: usize,
    sample_count: usize,

    // 5-second aggregation window (no heap allocations)
    agg_started_at: Instant,
    agg_count: usize,
    agg_buf: [f32; SAMPLE_CAP],

    // Repaint rate & RAM RSS cache (sampled once per second when visible)
    repaint_window_start: Instant,
    repaint_window_frames: u32,
    repaint_rate_hz: f32,
    last_rss_sample_at: Instant,
    cached_rss_mb: Option<f64>,
    last_ram_metric_at: Instant,
}

impl Default for PerfHud {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            visible: false,
            samples_ms: [0.0; SAMPLE_CAP],
            sample_idx: 0,
            sample_count: 0,
            agg_started_at: now,
            agg_count: 0,
            agg_buf: [0.0; SAMPLE_CAP],
            repaint_window_start: now,
            repaint_window_frames: 0,
            repaint_rate_hz: 0.0,
            last_rss_sample_at: now - Duration::from_secs(10),
            cached_rss_mb: None,
            last_ram_metric_at: now,
        }
    }
}

impl PerfHud {
    pub fn toggle(&mut self) {
        self.visible = !self.visible;
        if self.visible {
            self.cached_rss_mb = process_rss_mb();
            self.last_rss_sample_at = Instant::now();
        }
    }

    /// Records one UI frame duration with zero heap allocations.
    pub fn record_frame(&mut self, frame_ms: f32) {
        let clamped = frame_ms.clamp(0.0, 1000.0);
        self.samples_ms[self.sample_idx] = clamped;
        self.sample_idx = (self.sample_idx + 1) % SAMPLE_CAP;
        if self.sample_count < SAMPLE_CAP {
            self.sample_count += 1;
        }

        if self.agg_count < SAMPLE_CAP {
            self.agg_buf[self.agg_count] = clamped;
            self.agg_count += 1;
        }

        self.repaint_window_frames = self.repaint_window_frames.saturating_add(1);
        let rp_elapsed = self.repaint_window_start.elapsed().as_secs_f32();
        if rp_elapsed >= 1.0 {
            self.repaint_rate_hz = self.repaint_window_frames as f32 / rp_elapsed;
            self.repaint_window_frames = 0;
            self.repaint_window_start = Instant::now();
        }

        let agg_elapsed = self.agg_started_at.elapsed().as_secs_f32();
        if agg_elapsed >= AGG_WINDOW_SECS && self.agg_count > 0 {
            let (p50, p95, p99) = compute_percentiles(&mut self.agg_buf[..self.agg_count]);
            record_metric(&MetricEvent::Frame {
                ts_ms: now_unix_ms(),
                window_secs: agg_elapsed,
                count: self.agg_count as u32,
                p50_ms: p50,
                p95_ms: p95,
                p99_ms: p99,
            });
            self.agg_count = 0;
            self.agg_started_at = Instant::now();
        }

        if self.last_ram_metric_at.elapsed() >= Duration::from_secs(RAM_SAMPLE_SECS) {
            self.last_ram_metric_at = Instant::now();
            if let Some(rss_bytes) = crate::telemetry::process_rss_bytes() {
                record_metric(&MetricEvent::RamRss {
                    ts_ms: now_unix_ms(),
                    rss_bytes,
                    rss_mb: rss_bytes as f64 / (1024.0 * 1024.0),
                });
            }
        }
    }

    pub fn end_frame(&mut self, frame_ms: f32) {
        self.record_frame(frame_ms);
    }

    fn current_percentiles(&self) -> (f32, f32, f32) {
        if self.sample_count == 0 {
            return (0.0, 0.0, 0.0);
        }
        let mut scratch = [0.0_f32; SAMPLE_CAP];
        let n = self.sample_count;
        scratch[..n].copy_from_slice(&self.samples_ms[..n]);
        compute_percentiles(&mut scratch[..n])
    }
}

pub fn compute_percentiles(slice: &mut [f32]) -> (f32, f32, f32) {
    if slice.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    slice.sort_by(|a, b| a.total_cmp(b));
    let n = slice.len();
    let idx = |pct: f32| -> usize {
        (((n - 1) as f32) * pct).round().clamp(0.0, (n - 1) as f32) as usize
    };
    (slice[idx(0.50)], slice[idx(0.95)], slice[idx(0.99)])
}

pub fn render_perf_hud(app: &mut VelvetApp, ctx: &egui::Context) {
    let stream_summary = app.player.as_ref().map(|p| {
        let (peers, mbps) = p
            .stream_info
            .as_ref()
            .map(|info| (info.peers_live, info.download_speed_mbps))
            .unwrap_or((0, 0.0));
        (peers, mbps, p.ttff_ms)
    });
    app.perf_hud.render_overlay(ctx, stream_summary);
}

impl PerfHud {
    pub fn render_overlay(
        &mut self,
        ctx: &egui::Context,
        stream_summary: Option<(usize, f64, Option<u64>)>,
    ) {
        if !self.visible {
            return;
        }

        ctx.request_repaint_after(Duration::from_secs(1));

        if self.last_rss_sample_at.elapsed() >= Duration::from_secs(1) {
            self.cached_rss_mb = process_rss_mb();
            self.last_rss_sample_at = Instant::now();
        }

        let (p50, _p95, p99) = self.current_percentiles();
        let repaint_hz = self.repaint_rate_hz;
        let rss_mb = self.cached_rss_mb;

        egui::Area::new(egui::Id::new("velvet_perf_hud"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-16.0, 16.0))
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(with_alpha(Palette::SURFACE, 0.91))
                    .stroke(Stroke::new(1.0_f32, Palette::BORDER_HOVER))
                    .corner_radius(CornerRadius::same(Radius::CONTROL))
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(276.0);

                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("PERF HUD")
                                    .font(font_bold(11.5))
                                    .color(Palette::INK),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new("Ctrl+Shift+P")
                                        .font(font_regular(10.5))
                                        .color(Palette::INK_MUTED),
                                );
                            });
                        });

                        ui.add_space(6.0);

                        let p99_color = if p99 <= 16.6 {
                            Palette::EMERALD
                        } else if p99 <= 33.3 {
                            Palette::GOLD
                        } else {
                            Palette::ACCENT
                        };

                        ui.horizontal(|ui| {
                            metric_cell(ui, "p50", &format!("{p50:.1} ms"), Palette::INK);
                            ui.add_space(10.0);
                            metric_cell(ui, "p99", &format!("{p99:.1} ms"), p99_color);
                            ui.add_space(10.0);
                            metric_cell(
                                ui,
                                "Repaint",
                                &format!("{repaint_hz:.0}/s"),
                                Palette::INK_SECONDARY,
                            );
                            ui.add_space(10.0);
                            let rss_str = rss_mb
                                .map(|m| format!("{m:.0} MB"))
                                .unwrap_or_else(|| "--".to_owned());
                            metric_cell(ui, "RAM", &rss_str, Palette::INK);
                        });

                        ui.add_space(6.0);

                        let (graph_rect, _) =
                            ui.allocate_exact_size(Vec2::new(252.0, 56.0), egui::Sense::hover());
                        paint_frame_graph(ui.painter(), graph_rect, self);

                        if let Some((peers, mbps, ttff_ms)) = stream_summary {
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                metric_cell(ui, "Peers", &format!("{peers}"), Palette::INK);
                                ui.add_space(14.0);
                                metric_cell(
                                    ui,
                                    "Speed",
                                    &format!("{mbps:.2} MB/s"),
                                    Palette::EMERALD,
                                );
                                ui.add_space(14.0);
                                let ttff_str = ttff_ms
                                    .map(|ms| format!("{ms} ms"))
                                    .unwrap_or_else(|| "--".to_owned());
                                metric_cell(ui, "TTFF", &ttff_str, Palette::INK);
                            });
                        }
                    });
            });
    }
}

fn metric_cell(ui: &mut egui::Ui, label: &str, value: &str, value_color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(
            egui::RichText::new(label)
                .font(font_regular(10.0))
                .color(Palette::INK_MUTED),
        );
        ui.label(
            egui::RichText::new(value)
                .font(font_bold(11.5))
                .color(value_color),
        );
    });
}

fn paint_frame_graph(painter: &egui::Painter, rect: Rect, hud: &PerfHud) {
    painter.rect_filled(rect, CornerRadius::same(4), Palette::CANVAS);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0_f32, Palette::BORDER),
        egui::StrokeKind::Inside,
    );

    let max_ms = 33.3_f32;
    let y_for_ms = |ms: f32| -> f32 {
        let t = (ms / max_ms).clamp(0.0, 1.0);
        rect.bottom() - t * rect.height()
    };

    // 16.6ms (60Hz) budget reference line
    let y_60 = y_for_ms(16.6);
    painter.line_segment(
        [Pos2::new(rect.left(), y_60), Pos2::new(rect.right(), y_60)],
        Stroke::new(1.0_f32, with_alpha(Palette::GOLD, 0.45)),
    );

    let n = hud.sample_count;
    if n == 0 {
        return;
    }

    let step_x = rect.width() / SAMPLE_CAP as f32;
    let start_offset = SAMPLE_CAP - n;
    for i in 0..n {
        let ring_idx = if n < SAMPLE_CAP {
            i
        } else {
            (hud.sample_idx + i) % SAMPLE_CAP
        };
        let ms = hud.samples_ms[ring_idx];
        let x = rect.left() + (start_offset + i) as f32 * step_x;
        let top_y = y_for_ms(ms);
        let color = if ms <= 16.6 {
            Palette::EMERALD
        } else if ms <= 25.0 {
            Palette::GOLD
        } else {
            Palette::ACCENT
        };
        painter.line_segment(
            [Pos2::new(x, rect.bottom() - 1.0), Pos2::new(x, top_y)],
            Stroke::new(step_x.max(1.0), color),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_percentiles_orders_and_indexes_correctly() {
        let mut samples = [12.0_f32, 4.0, 20.0, 8.0, 16.0];
        let (p50, p95, p99) = compute_percentiles(&mut samples);
        assert!((p50 - 12.0).abs() < f32::EPSILON);
        assert!((p95 - 20.0).abs() < f32::EPSILON);
        assert!((p99 - 20.0).abs() < f32::EPSILON);
    }

    #[test]
    fn ring_buffer_caps_at_sample_cap_and_clamps() {
        let mut hud = PerfHud::default();
        assert!(!hud.visible);
        for i in 0..(SAMPLE_CAP + 40) {
            hud.record_frame(i as f32 * 0.5);
        }
        assert_eq!(hud.sample_count, SAMPLE_CAP);
        assert_eq!(hud.sample_idx, 40);
        let (p50, _, p99) = hud.current_percentiles();
        assert!(p50 > 0.0 && p99 >= p50);
    }

    #[test]
    fn overlay_emits_zero_shapes_when_hidden_and_renders_when_visible() {
        let mut hud = PerfHud::default();
        hud.end_frame(4.2);
        let ctx = egui::Context::default();
        crate::theme::install_fonts_and_style(&ctx);

        let hidden_out = ctx.run(egui::RawInput::default(), |ctx| {
            hud.render_overlay(ctx, Some((18, 4.25, Some(910))));
        });
        assert!(hidden_out.shapes.is_empty(), "hidden HUD must emit no shapes");

        hud.toggle();
        assert!(hud.visible);
        let visible_out = ctx.run(egui::RawInput::default(), |ctx| {
            hud.render_overlay(ctx, Some((18, 4.25, Some(910))));
        });
        assert!(
            !visible_out.shapes.is_empty(),
            "visible HUD should paint overlay frame, labels, and graph"
        );
    }
}
