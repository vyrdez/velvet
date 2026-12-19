//! Motion engine v2 — exact `MOTION_SPEC.md` cubic-bezier tokens, critically damped springs,
//! interruptible tweens, stagger helper, shared-element rect/texture morph, and OS/in-app
//! reduced-motion service.

use std::time::Instant;

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Vec2};

/// Exact cubic-bezier easing curve `cubic-bezier(x1, y1, x2, y2)` with Newton-Raphson + bisection solver.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezier {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezier {
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    #[inline]
    fn sample_axis(p1: f32, p2: f32, u: f32) -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
    }

    #[inline]
    fn sample_axis_deriv(p1: f32, p2: f32, u: f32) -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * p1 + 6.0 * inv * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
    }

    /// Evaluates `y(x)` for `x in [0, 1]`.
    pub fn sample(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }

        // Fast Newton-Raphson pass
        let mut u = x;
        for _ in 0..6 {
            let err = Self::sample_axis(self.x1, self.x2, u) - x;
            if err.abs() < 1e-5 {
                return Self::sample_axis(self.y1, self.y2, u).clamp(0.0, 1.0);
            }
            let d = Self::sample_axis_deriv(self.x1, self.x2, u);
            if d.abs() < 1e-6 {
                break;
            }
            u = (u - err / d).clamp(0.0, 1.0);
        }

        // Guaranteed monotonic bisection fallback
        let mut lo = 0.0_f32;
        let mut hi = 1.0_f32;
        u = x;
        for _ in 0..16 {
            let cx = Self::sample_axis(self.x1, self.x2, u);
            let err = cx - x;
            if err.abs() < 1e-5 {
                break;
            }
            if err < 0.0 {
                lo = u;
            } else {
                hi = u;
            }
            u = 0.5 * (lo + hi);
        }
        Self::sample_axis(self.y1, self.y2, u).clamp(0.0, 1.0)
    }
}

/// `MOTION_SPEC.md` curve tokens (never `ease-in` on UI).
pub const EASE_OUT: CubicBezier = CubicBezier::new(0.23, 1.0, 0.32, 1.0);
pub const EASE_IN_OUT: CubicBezier = CubicBezier::new(0.77, 0.0, 0.175, 1.0);
pub const EASE_DRAWER: CubicBezier = CubicBezier::new(0.32, 0.72, 0.0, 1.0);

/// `MOTION_SPEC.md` duration tokens (seconds).
#[allow(dead_code)]
pub struct DurationToken;

#[allow(dead_code)]
impl DurationToken {
    pub const PRESS_ENTER: f32 = 0.12;
    pub const PRESS_EXIT: f32 = 0.09;
    pub const POPOVER_ENTER: f32 = 0.16;
    pub const POPOVER_EXIT: f32 = 0.12;
    pub const CARD_HOVER_ENTER: f32 = 0.18;
    pub const CARD_HOVER_EXIT: f32 = 0.14;
    pub const MORPH_ENTER: f32 = 0.28;
    pub const MORPH_EXIT: f32 = 0.20;
    pub const STAGGER_STEP: f32 = 0.035;
    pub const IMAGE_FADE: f32 = 0.18;
    pub const IMAGE_FADE_REDUCED: f32 = 0.10;
    pub const SKELETON_SHIMMER: f32 = 1.20;
    pub const REDUCED_MAX_FADE: f32 = 0.15;
}

/// Primary UI ease-out: exact `cubic-bezier(0.23, 1, 0.32, 1)`.
#[inline]
pub fn ease_out_quint(t: f32) -> f32 {
    EASE_OUT.sample(t)
}

/// Drawer/sheet ease-out: exact `cubic-bezier(0.32, 0.72, 0, 1)`.
#[inline]
#[allow(dead_code)]
pub fn ease_drawer(t: f32) -> f32 {
    EASE_DRAWER.sample(t)
}

/// Symmetric ease-in-out for on-screen morphs: exact `cubic-bezier(0.77, 0, 0.175, 1)`.
#[inline]
#[allow(dead_code)]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    EASE_IN_OUT.sample(t)
}

#[inline]
pub fn progress(elapsed_secs: f32, duration_secs: f32) -> f32 {
    if duration_secs <= 0.0 {
        1.0
    } else {
        (elapsed_secs / duration_secs).clamp(0.0, 1.0)
    }
}

/// Staggered entrance progress (30–80ms/item, capped at 8 items so long rows stay snappy).
#[inline]
pub fn stagger_progress(elapsed_secs: f32, index: usize, stagger_secs: f32, duration_secs: f32) -> f32 {
    let clamped_stagger = stagger_secs.clamp(0.03, 0.08);
    let delay = (index.min(8) as f32) * clamped_stagger;
    progress(elapsed_secs - delay, duration_secs)
}

/// Frame-rate independent exponential decay smoothing.
#[inline]
pub fn exp_decay(current: f32, target: f32, lambda: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-lambda * dt).exp())
}

// =============================================================================
// REDUCED MOTION SERVICE (Windows SPI_GETCLIENTAREAANIMATION + in-app override)
// =============================================================================

const REDUCED_MOTION_CTX_KEY: &str = "velvet_reduced_motion_active";

/// Queries Windows `SPI_GETCLIENTAREAANIMATION` (`0x1042`).
/// Returns `true` when the OS requests reduced motion (client area animations disabled).
#[cfg(windows)]
pub fn os_prefers_reduced_motion() -> bool {
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            ui_action: u32,
            ui_param: u32,
            pv_param: *mut i32,
            f_win_ini: u32,
        ) -> i32;
    }
    let mut enabled: i32 = 1;
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut enabled, 0) };
    ok != 0 && enabled == 0
}

#[cfg(target_os = "linux")]
pub fn os_prefers_reduced_motion() -> bool {
    static CACHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHED.get_or_init(|| {
        if std::env::var("GTK_ENABLE_ANIMATIONS").ok().as_deref() == Some("0") {
            return true;
        }
        match std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
        {
            Ok(out) if out.status.success() => {
                String::from_utf8_lossy(&out.stdout).trim() == "false"
            }
            _ => false,
        }
    })
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn os_prefers_reduced_motion() -> bool {
    false
}

/// Stores the resolved reduced-motion flag inside `egui::Context` temp memory so every widget
/// automatically drops scale/translate motion and caps fades to `<= 150ms`.
pub fn set_reduced_motion(ctx: &egui::Context, active: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(REDUCED_MOTION_CTX_KEY), active));
}

/// Reads the resolved reduced-motion flag from `egui::Context`.
#[inline]
pub fn is_reduced_motion(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::new(REDUCED_MOTION_CTX_KEY)).unwrap_or(false))
}

/// Returns effective fade duration in seconds, capped to `<= 150ms` when reduced motion is active.
#[inline]
pub fn fade_duration(normal_secs: f32, reduced_motion: bool) -> f32 {
    if reduced_motion {
        normal_secs.min(DurationToken::REDUCED_MAX_FADE)
    } else {
        normal_secs
    }
}

/// Interruptible exponential-decay boolean animation stored in `ctx.data_mut`.
/// Tight `< 0.001` settle snap guarantees zero idle repaint drift.
/// Under reduced motion, runs at a fast `<= 150ms` fade cadence.
pub fn animate_exp_bool(
    ctx: &egui::Context,
    id: egui::Id,
    active: bool,
    speed_in: f32,
    speed_out: f32,
    dt: f32,
) -> f32 {
    let target = if active { 1.0_f32 } else { 0.0_f32 };
    let mut val = ctx.data_mut(|d| d.get_temp::<f32>(id).unwrap_or(target));
    let reduced = is_reduced_motion(ctx);
    let speed = if reduced {
        speed_in.max(speed_out).max(46.0) // settles within ~150ms
    } else if active {
        speed_in
    } else {
        speed_out
    };
    val = exp_decay(val, target, speed, dt);
    if (target - val).abs() < 0.001 {
        val = target;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, val));
    val
}

// =============================================================================
// CRITICALLY DAMPED SPRING (`< 0.001` settle snap)
// =============================================================================

/// Interruptible damped spring using substepped semi-implicit Euler (`max_substep = 1/120s`).
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
        }
    }

    /// `spring-snappy` from `MOTION_SPEC.md`: critically damped `ζ = 1.0, ω = 24` (`k = 576, c = 48`).
    #[allow(dead_code)]
    pub fn snappy(initial: f32) -> Self {
        Self::from_omega_zeta(initial, 24.0, 1.0)
    }

    /// `spring-gentle` from `MOTION_SPEC.md`: critically damped `ζ = 1.0, ω = 16` (`k = 256, c = 32`).
    #[allow(dead_code)]
    pub fn gentle(initial: f32) -> Self {
        Self::from_omega_zeta(initial, 16.0, 1.0)
    }

    /// Critically/custom damped spring from natural frequency `omega` and damping ratio `zeta`.
    pub fn from_omega_zeta(initial: f32, omega: f32, zeta: f32) -> Self {
        let w = omega.max(1.0);
        let z = zeta.max(0.1);
        Self::new(initial, w * w, 2.0 * z * w)
    }

    /// Apple-style spring parameterized by `response` (seconds) and `damping_ratio` (1.0 = critically damped).
    #[allow(dead_code)]
    pub fn from_response(initial: f32, response: f32, damping_ratio: f32) -> Self {
        let r = response.max(0.01);
        let omega = std::f32::consts::TAU / r;
        let stiffness = omega * omega;
        let damping = 4.0 * std::f32::consts::PI * damping_ratio / r;
        Self::new(initial, stiffness, damping)
    }

    /// Steps the spring forward by `dt`. Returns `true` while still in motion (`false` once settled `< 0.001`).
    pub fn step(&mut self, dt: f32) -> bool {
        let mut remaining = dt.clamp(0.0, 0.05);
        let max_substep = 1.0_f32 / 120.0;
        while remaining > 0.0 {
            let step_dt = remaining.min(max_substep);
            let force = -self.stiffness * (self.value - self.target);
            let damp = -self.damping * self.velocity;
            let accel = force + damp;
            self.velocity += accel * step_dt;
            self.value += self.velocity * step_dt;
            remaining -= step_dt;
        }

        let settled = (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.001;
        if settled {
            self.value = self.target;
            self.velocity = 0.0;
        }
        !settled
    }

    /// Reduced-motion-aware spring step: when `reduced_motion` is true, snaps immediately to `target`
    /// so scale/translate springs settle in 0 frames with zero extra repaints.
    #[allow(dead_code)]
    pub fn step_with_motion(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            let changed = (self.value - self.target).abs() >= 0.001 || self.velocity.abs() >= 0.001;
            self.value = self.target;
            self.velocity = 0.0;
            let _ = changed;
            return false;
        }
        self.step(dt)
    }
}

// =============================================================================
// INTERRUPTIBLE CUBIC-BEZIER TWEEN
// =============================================================================

/// Interruptible cubic-bezier tween that seamlessly retargets from its current value.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub value: f32,
    pub elapsed: f32,
    pub duration: f32,
    pub curve: CubicBezier,
}

#[allow(dead_code)]
impl Tween {
    pub fn new(initial: f32, curve: CubicBezier) -> Self {
        Self {
            from: initial,
            to: initial,
            value: initial,
            elapsed: 0.0,
            duration: 0.0,
            curve,
        }
    }

    pub fn retarget(&mut self, new_target: f32, duration_secs: f32, curve: CubicBezier) {
        if (self.to - new_target).abs() < 0.0005 {
            return;
        }
        self.from = self.value;
        self.to = new_target;
        self.elapsed = 0.0;
        self.duration = duration_secs.max(0.0);
        self.curve = curve;
    }

    /// Advances the tween. If `is_opacity_fade` is false and `reduced_motion` is true, snaps immediately.
    /// If `is_opacity_fade` is true and `reduced_motion` is true, caps duration to `<= 150ms`.
    pub fn step(&mut self, dt: f32, reduced_motion: bool, is_opacity_fade: bool) -> bool {
        if (self.value - self.to).abs() < 0.001 && self.elapsed >= self.duration {
            self.value = self.to;
            return false;
        }
        if reduced_motion && !is_opacity_fade {
            self.value = self.to;
            self.elapsed = self.duration;
            return false;
        }
        let eff_dur = if reduced_motion {
            self.duration.min(DurationToken::REDUCED_MAX_FADE)
        } else {
            self.duration
        };
        if eff_dur <= 0.0 {
            self.value = self.to;
            return false;
        }
        self.elapsed = (self.elapsed + dt.clamp(0.0, 0.05)).min(eff_dur);
        let t = (self.elapsed / eff_dur).clamp(0.0, 1.0);
        let eased = self.curve.sample(t);
        self.value = self.from + (self.to - self.from) * eased;
        if t >= 1.0 || (self.value - self.to).abs() < 0.001 {
            self.value = self.to;
            false
        } else {
            true
        }
    }
}

// =============================================================================
// SHARED-ELEMENT RECT / TEXTURE MORPH PRIMITIVE
// =============================================================================

/// Interpolates two `Rect`s smoothly by `t in [0, 1]`.
#[inline]
pub fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let t = t.clamp(0.0, 1.0);
    Rect::from_min_max(
        Pos2::new(
            a.min.x + (b.min.x - a.min.x) * t,
            a.min.y + (b.min.y - a.min.y) * t,
        ),
        Pos2::new(
            a.max.x + (b.max.x - a.max.x) * t,
            a.max.y + (b.max.y - a.max.y) * t,
        ),
    )
}

/// Shared-element card -> Detail hero rect/texture morph overlay (`280ms ease-out`,
/// or `<= 150ms` pure opacity fade with zero rect translation/scale under reduced motion).
#[derive(Debug, Clone)]
pub struct SharedElementMorph {
    pub from_rect: Rect,
    pub image_url: Option<String>,
    pub corner_radius_from: f32,
    pub started_at: Instant,
    pub duration_secs: f32,
}

impl SharedElementMorph {
    pub fn new(from_rect: Rect, image_url: Option<String>, corner_radius_from: f32) -> Self {
        Self {
            from_rect,
            image_url,
            corner_radius_from,
            started_at: Instant::now(),
            duration_secs: DurationToken::MORPH_ENTER,
        }
    }

    /// Evaluates current morph rect, corner radius, and overlay alpha (`0.0` once finished).
    /// Returns `None` once the morph has settled (`p >= 1.0`).
    pub fn evaluate(&self, target_rect: Rect, reduced_motion: bool) -> Option<(Rect, u8, f32)> {
        let eff_dur = fade_duration(self.duration_secs, reduced_motion);
        let p = progress(self.started_at.elapsed().as_secs_f32(), eff_dur);
        if p >= 1.0 {
            return None;
        }
        let eased = EASE_OUT.sample(p);
        if reduced_motion {
            // Reduced motion: zero translate/scale, quick <= 150ms crossfade at target rect
            let alpha = (1.0 - eased).clamp(0.0, 1.0);
            return Some((target_rect, 0, alpha));
        }
        let rect = lerp_rect(self.from_rect, target_rect, eased);
        let radius = (self.corner_radius_from * (1.0 - eased)).round().clamp(0.0, 255.0) as u8;
        // Stay solid through first 55% of travel, then dissolve cleanly into the live Detail hero
        let fade_out = if p < 0.55 {
            1.0
        } else {
            1.0 - EASE_OUT.sample((p - 0.55) / 0.45)
        };
        Some((rect, radius, fade_out.clamp(0.0, 1.0)))
    }

    /// Paints the morph overlay if active. Returns `true` while still animating (caller should repaint).
    pub fn paint(
        &self,
        ui: &egui::Ui,
        target_rect: Rect,
        tex: Option<(egui::TextureId, Vec2)>,
        reduced_motion: bool,
    ) -> bool {
        let Some((rect, radius, alpha)) = self.evaluate(target_rect, reduced_motion) else {
            return false;
        };
        if alpha <= 0.005 {
            return false;
        }
        let tint = Color32::WHITE.gamma_multiply(alpha);
        if let Some((tex_id, img_size)) = tex {
            let uv = crate::images::cover_uv(img_size, rect.size());
            crate::theme::paint_rounded_image(ui, rect, tex_id, uv, CornerRadius::same(radius), tint);
        } else {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(radius),
                crate::theme::Palette::ELEVATED.gamma_multiply(alpha),
            );
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_bezier_boundaries_and_monotonicity() {
        for curve in [EASE_OUT, EASE_IN_OUT, EASE_DRAWER] {
            assert_eq!(curve.sample(0.0), 0.0);
            assert_eq!(curve.sample(1.0), 1.0);
            let mut prev = 0.0_f32;
            for i in 1..=20 {
                let x = i as f32 / 20.0;
                let y = curve.sample(x);
                assert!(y >= prev - 1e-4, "curve must be monotonic at x={x}: {y} < {prev}");
                prev = y;
            }
        }
        // ease-out starts fast: at x=0.25, y should already be well past 0.5
        assert!(EASE_OUT.sample(0.25) > 0.65);
        // ease-in-out (0.77, 0, 0.175, 1) hits y=0.5 at u=0.5 (x=0.479375) with slow ends and fast middle
        assert!((EASE_IN_OUT.sample(0.479375) - 0.5).abs() < 0.005);
        assert!(EASE_IN_OUT.sample(0.25) < 0.15);
        assert!(EASE_IN_OUT.sample(0.75) > 0.85);
    }

    #[test]
    fn springs_settle_cleanly_within_epsilon_and_no_overshoot() {
        for mut sp in [Spring::snappy(0.0), Spring::gentle(0.0)] {
            sp.target = 1.0;
            let mut max_val = 0.0_f32;
            let mut active = true;
            for _ in 0..120 {
                active = sp.step(1.0 / 60.0);
                max_val = max_val.max(sp.value);
                if !active {
                    break;
                }
            }
            assert!(!active, "critically damped spring must settle within 2s");
            assert_eq!(sp.value, 1.0);
            assert_eq!(sp.velocity, 0.0);
            assert!(max_val <= 1.005, "critically damped spring must not overshoot (got {max_val})");
        }
    }

    #[test]
    fn reduced_motion_snaps_spring_and_caps_fade_duration() {
        let mut sp = Spring::snappy(0.0);
        sp.target = 1.0;
        assert!(!sp.step_with_motion(1.0 / 60.0, true));
        assert_eq!(sp.value, 1.0);
        assert_eq!(sp.velocity, 0.0);

        assert!(fade_duration(0.28, true) <= 0.15);
        assert_eq!(fade_duration(0.10, true), 0.10);
        assert_eq!(fade_duration(0.28, false), 0.28);
    }

    #[test]
    fn tween_retargets_interruptibly() {
        let mut tw = Tween::new(0.0, EASE_OUT);
        tw.retarget(1.0, 0.20, EASE_OUT);
        assert!(tw.step(0.08, false, true));
        let mid = tw.value;
        assert!(mid > 0.3 && mid < 1.0);
        // Interrupt mid-flight back to 0.0
        tw.retarget(0.0, 0.15, EASE_OUT);
        assert_eq!(tw.from, mid);
        for _ in 0..20 {
            tw.step(0.016, false, true);
        }
        assert_eq!(tw.value, 0.0);
    }

    #[test]
    fn stagger_caps_at_8_items() {
        let p8 = stagger_progress(0.30, 8, 0.035, 0.20);
        let p20 = stagger_progress(0.30, 20, 0.035, 0.20);
        assert_eq!(p8, p20);
    }

    #[test]
    fn shared_element_morph_drops_translate_under_reduced_motion() {
        let from = Rect::from_min_size(Pos2::new(100.0, 400.0), Vec2::new(168.0, 252.0));
        let to = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440.0, 560.0));
        let morph = SharedElementMorph::new(from, None, 10.0);
        let (rect, radius, alpha) = morph.evaluate(to, true).expect("active morph");
        assert_eq!(rect, to, "reduced motion must not translate or scale rect");
        assert_eq!(radius, 0);
        assert!(alpha > 0.0 && alpha <= 1.0);
    }
}