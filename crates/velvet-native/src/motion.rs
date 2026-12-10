//! Emil Kowalski motion curves & substepped spring physics for native 60/120fps animations.

use eframe::egui;

/// Strong ease-out approximating `cubic-bezier(0.23, 1, 0.32, 1)`.
#[inline]
pub fn ease_out_quint(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(5)
}

/// Smooth drawer/popover curve approximating `cubic-bezier(0.32, 0.72, 0, 1)`.
#[inline]
#[allow(dead_code)]
pub fn ease_drawer(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(4)
}

/// Smooth symmetric ease-in-out cubic for continuous transitions.
#[inline]
#[allow(dead_code)]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

#[inline]
pub fn progress(elapsed_secs: f32, duration_secs: f32) -> f32 {
    if duration_secs <= 0.0 {
        1.0
    } else {
        (elapsed_secs / duration_secs).clamp(0.0, 1.0)
    }
}

/// Staggered entrance progress (35ms/item by default, capped at 8 items so long rows stay snappy).
#[inline]
pub fn stagger_progress(elapsed_secs: f32, index: usize, stagger_secs: f32, duration_secs: f32) -> f32 {
    let delay = (index.min(8) as f32) * stagger_secs;
    progress(elapsed_secs - delay, duration_secs)
}

/// Frame-rate independent exponential decay smoothing.
#[inline]
pub fn exp_decay(current: f32, target: f32, lambda: f32, dt: f32) -> f32 {
    current + (target - current) * (1.0 - (-lambda * dt).exp())
}

/// Interruptible exponential-decay boolean animation stored in `ctx.data_mut`.
/// Both enter and exit start fast and ease out smoothly (eliminating inverted ease-in exits).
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
    let speed = if active { speed_in } else { speed_out };
    val = exp_decay(val, target, speed, dt);
    if (target - val).abs() < 0.002 {
        val = target;
    } else {
        ctx.request_repaint();
    }
    ctx.data_mut(|d| d.insert_temp(id, val));
    val
}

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

    /// Apple-style spring parameterized by `response` (seconds) and `damping_ratio` (1.0 = critically damped).
    #[allow(dead_code)]
    pub fn from_response(initial: f32, response: f32, damping_ratio: f32) -> Self {
        let r = response.max(0.01);
        let omega = std::f32::consts::TAU / r;
        let stiffness = omega * omega;
        let damping = 4.0 * std::f32::consts::PI * damping_ratio / r;
        Self::new(initial, stiffness, damping)
    }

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
}