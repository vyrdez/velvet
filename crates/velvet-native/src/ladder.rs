use std::collections::HashSet;
use std::time::{Duration, Instant};

use velvet_core::models::StreamSource;

use crate::storage::PreferredQuality;

pub const STARTUP_WINDOW_SECS: u64 = 75;
pub const STEP_UP_STABILITY_SECS: u64 = 60;
pub const STALL_WATCHDOG_ARM_SECS: u64 = 90;
pub const STALL_TRIGGER_SECS: f64 = 6.0;
pub const SLOW_BANDWIDTH_THRESHOLD_MBPS: f32 = 15.0;

/// Ordered playback quality tiers supported by the stepped Auto-Quality ladder (`720p -> 1080p -> 2K -> 4K`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QualityTier {
    Hd720 = 1,
    Fhd1080 = 2,
    Qhd1440 = 3,
    Uhd4k = 4,
}

impl QualityTier {
    pub const ALL_ASC: [Self; 4] = [
        Self::Hd720,
        Self::Fhd1080,
        Self::Qhd1440,
        Self::Uhd4k,
    ];

    pub const ALL_DESC: [Self; 4] = [
        Self::Uhd4k,
        Self::Qhd1440,
        Self::Fhd1080,
        Self::Hd720,
    ];

    pub fn as_quality_str(self) -> &'static str {
        match self {
            Self::Hd720 => "720p",
            Self::Fhd1080 => "1080p",
            Self::Qhd1440 => "1440p",
            Self::Uhd4k => "4K",
        }
    }

    pub fn display_label(self) -> &'static str {
        match self {
            Self::Hd720 => "720p",
            Self::Fhd1080 => "1080p",
            Self::Qhd1440 => "2K (1440p)",
            Self::Uhd4k => "4K",
        }
    }

    pub fn from_quality_str(raw: &str) -> Option<Self> {
        let norm = raw.trim().to_ascii_lowercase();
        match norm.as_str() {
            "720p" | "hd" | "720" => Some(Self::Hd720),
            "1080p" | "fhd" | "1080" => Some(Self::Fhd1080),
            "1440p" | "2k" | "qhd" | "1440" => Some(Self::Qhd1440),
            "4k" | "2160p" | "uhd" | "2160" => Some(Self::Uhd4k),
            _ => None,
        }
    }

    pub fn from_preferred(pref: PreferredQuality) -> Option<Self> {
        match pref {
            PreferredQuality::Auto => None,
            PreferredQuality::Hd720p => Some(Self::Hd720),
            PreferredQuality::Fhd1080p => Some(Self::Fhd1080),
            PreferredQuality::Qhd1440p => Some(Self::Qhd1440),
            PreferredQuality::Uhd4k => Some(Self::Uhd4k),
        }
    }

    #[allow(dead_code)]
    pub fn to_preferred(self) -> PreferredQuality {
        match self {
            Self::Hd720 => PreferredQuality::Hd720p,
            Self::Fhd1080 => PreferredQuality::Fhd1080p,
            Self::Qhd1440 => PreferredQuality::Qhd1440p,
            Self::Uhd4k => PreferredQuality::Uhd4k,
        }
    }

    #[allow(dead_code)]
    pub fn next_higher(self) -> Option<Self> {
        match self {
            Self::Hd720 => Some(Self::Fhd1080),
            Self::Fhd1080 => Some(Self::Qhd1440),
            Self::Qhd1440 => Some(Self::Uhd4k),
            Self::Uhd4k => None,
        }
    }

    #[allow(dead_code)]
    pub fn next_lower(self) -> Option<Self> {
        match self {
            Self::Uhd4k => Some(Self::Qhd1440),
            Self::Qhd1440 => Some(Self::Fhd1080),
            Self::Fhd1080 => Some(Self::Hd720),
            Self::Hd720 => None,
        }
    }
}

/// Extracts unique available tiers sorted ascending (`720p -> 1080p -> 2K -> 4K`).
pub fn collect_available_tiers(streams: &[StreamSource]) -> Vec<QualityTier> {
    let mut present = Vec::new();
    for tier in QualityTier::ALL_ASC {
        let key = tier.as_quality_str();
        if streams.iter().any(|s| s.quality == key) {
            present.push(tier);
        }
    }
    present
}

pub fn is_slow_bandwidth(bandwidth_mbps: Option<f32>) -> bool {
    bandwidth_mbps.is_some_and(|mbps| mbps < SLOW_BANDWIDTH_THRESHOLD_MBPS)
}

/// State machine implementing ADR-17 Stepped Auto-Quality Ladder (`720p -> 1080p -> 2K -> 4K`)
/// with a 75s starter startup window, 60s intermediate step stability, and 90s-armed per-tier
/// stall fallback (`4K -> 2K -> 1080p -> 720p`) with session anti-ping-pong tier blocking.
#[derive(Debug, Clone)]
pub struct QualityLadderState {
    pub is_auto: bool,
    pub is_debrid_direct: bool,
    pub starter_tier: QualityTier,
    pub current_tier: QualityTier,
    pub available_tiers: Vec<QualityTier>,
    pub blocked_tiers: HashSet<QualityTier>,
    pub max_auto_tier: Option<QualityTier>,
    pub manual_override: bool,
    pub on_starter_tier: bool,
    pub first_frame_at: Option<Instant>,
    pub tier_entered_at: Option<Instant>,
    pub stall_started_at: Option<Instant>,
}

impl QualityLadderState {
    /// Chooses the starter tier for a playback session based on bandwidth and cached Debrid availability.
    pub fn choose_starter_tier(
        bandwidth_mbps: Option<f32>,
        is_debrid_cached: bool,
        available_tiers: &[QualityTier],
    ) -> QualityTier {
        let slow = is_slow_bandwidth(bandwidth_mbps);
        if is_debrid_cached && !slow {
            for tier in QualityTier::ALL_DESC {
                if available_tiers.contains(&tier) {
                    return tier;
                }
            }
            return QualityTier::Uhd4k;
        }

        let order: [QualityTier; 4] = if slow {
            [
                QualityTier::Hd720,
                QualityTier::Fhd1080,
                QualityTier::Qhd1440,
                QualityTier::Uhd4k,
            ]
        } else {
            [
                QualityTier::Fhd1080,
                QualityTier::Hd720,
                QualityTier::Qhd1440,
                QualityTier::Uhd4k,
            ]
        };

        for tier in order {
            if available_tiers.contains(&tier) {
                return tier;
            }
        }
        if slow {
            QualityTier::Hd720
        } else {
            QualityTier::Fhd1080
        }
    }

    pub fn from_sources(
        selected_quality: PreferredQuality,
        bandwidth_mbps: Option<f32>,
        streams: &[StreamSource],
        active_source: &StreamSource,
    ) -> Self {
        let mut available = collect_available_tiers(streams);
        let active_tier = QualityTier::from_quality_str(&active_source.quality)
            .or_else(|| QualityTier::from_preferred(selected_quality))
            .unwrap_or_else(|| {
                Self::choose_starter_tier(
                    bandwidth_mbps,
                    active_source.is_debrid_cached,
                    &available,
                )
            });
        if !available.contains(&active_tier) {
            available.push(active_tier);
            available.sort();
        }
        let is_auto = selected_quality == PreferredQuality::Auto;
        Self {
            is_auto,
            is_debrid_direct: active_source.is_debrid_cached || active_source.direct_url.is_some(),
            starter_tier: active_tier,
            current_tier: active_tier,
            available_tiers: available,
            blocked_tiers: HashSet::new(),
            max_auto_tier: None,
            manual_override: !is_auto,
            on_starter_tier: true,
            first_frame_at: None,
            tier_entered_at: None,
            stall_started_at: None,
        }
    }

    #[cfg(test)]
    pub fn new_for_test(
        is_auto: bool,
        bandwidth_mbps: Option<f32>,
        is_debrid_cached: bool,
        available_tiers: Vec<QualityTier>,
        now: Instant,
    ) -> Self {
        let mut available = available_tiers;
        available.sort();
        available.dedup();
        let starter = Self::choose_starter_tier(bandwidth_mbps, is_debrid_cached, &available);
        if !available.contains(&starter) {
            available.push(starter);
            available.sort();
        }
        Self {
            is_auto,
            is_debrid_direct: is_debrid_cached,
            starter_tier: starter,
            current_tier: starter,
            available_tiers: available,
            blocked_tiers: HashSet::new(),
            max_auto_tier: None,
            manual_override: !is_auto,
            on_starter_tier: true,
            first_frame_at: Some(now),
            tier_entered_at: Some(now),
            stall_started_at: None,
        }
    }

    pub fn on_first_frame(&mut self, now: Instant) {
        if self.first_frame_at.is_none() {
            self.first_frame_at = Some(now);
        }
        if self.tier_entered_at.is_none() {
            self.tier_entered_at = Some(now);
        }
    }

    pub fn required_upgrade_wait(&self) -> Duration {
        if self.on_starter_tier {
            Duration::from_secs(STARTUP_WINDOW_SECS)
        } else {
            Duration::from_secs(STEP_UP_STABILITY_SECS)
        }
    }

    /// Returns the next higher available non-blocked tier (`720p -> 1080p -> 2K -> 4K`),
    /// skipping any missing tiers.
    pub fn next_upgrade_tier(&self) -> Option<QualityTier> {
        if !self.is_auto || self.manual_override {
            return None;
        }
        self.available_tiers
            .iter()
            .copied()
            .find(|&tier| {
                tier > self.current_tier
                    && !self.blocked_tiers.contains(&tier)
                    && self.max_auto_tier.is_none_or(|cap| tier <= cap)
            })
    }

    /// Returns the next lower available tier (`4K -> 2K -> 1080p -> 720p`), skipping missing tiers.
    pub fn next_fallback_tier(&self) -> Option<QualityTier> {
        self.available_tiers
            .iter()
            .rev()
            .copied()
            .find(|&tier| tier < self.current_tier && !self.blocked_tiers.contains(&tier))
            .or_else(|| {
                self.available_tiers
                    .iter()
                    .rev()
                    .copied()
                    .find(|&tier| tier < self.current_tier)
            })
    }

    pub fn can_fallback(&self) -> bool {
        self.is_auto && !self.manual_override && self.next_fallback_tier().is_some()
    }

    /// Checks whether the starter 75s startup window or intermediate 60s stability window has elapsed
    /// and playback is healthy enough to start preloading the next tier.
    pub fn ready_for_upgrade(&self, now: Instant, is_actively_playing: bool) -> Option<QualityTier> {
        if !is_actively_playing {
            return None;
        }
        let target = self.next_upgrade_tier()?;
        let entered = self.tier_entered_at?;
        if now.saturating_duration_since(entered) >= self.required_upgrade_wait() {
            Some(target)
        } else {
            None
        }
    }

    pub fn mark_tier_switched(&mut self, tier: QualityTier, now: Instant) {
        self.current_tier = tier;
        self.on_starter_tier = false;
        self.tier_entered_at = Some(now);
        self.stall_started_at = None;
        if self.first_frame_at.is_none() {
            self.first_frame_at = Some(now);
        }
        if !self.available_tiers.contains(&tier) {
            self.available_tiers.push(tier);
            self.available_tiers.sort();
        }
    }

    /// Arms the per-tier stall watchdog 90s after entering the active tier.
    pub fn watchdog_armed(&self, now: Instant) -> bool {
        if !self.is_auto || self.manual_override || !self.can_fallback() {
            return false;
        }
        self.tier_entered_at
            .is_some_and(|entered| now.saturating_duration_since(entered) >= Duration::from_secs(STALL_WATCHDOG_ARM_SECS))
    }

    /// Evaluates continuous stall state once the 90s per-tier watchdog is armed.
    /// When a stall lasts `>= 6.0s`, drops one tier (`4K -> 2K -> 1080p -> 720p`),
    /// blocks the stalled tier for the session, and returns `Some(lower_tier)`.
    #[allow(dead_code)]
    pub fn evaluate_stall(&mut self, is_stalled: bool, now: Instant) -> Option<QualityTier> {
        if !self.watchdog_armed(now) {
            self.stall_started_at = None;
            return None;
        }
        if !is_stalled {
            self.stall_started_at = None;
            return None;
        }
        let started = *self.stall_started_at.get_or_insert(now);
        if now.saturating_duration_since(started).as_secs_f64() >= STALL_TRIGGER_SECS {
            self.fallback_on_stall(now)
        } else {
            None
        }
    }

    /// Immediately drops one tier and blocks the stalled tier for the session.
    pub fn fallback_on_stall(&mut self, now: Instant) -> Option<QualityTier> {
        let stalled = self.current_tier;
        self.blocked_tiers.insert(stalled);
        self.stall_started_at = None;
        let next = self.next_fallback_tier()?;
        self.current_tier = next;
        self.on_starter_tier = false;
        self.tier_entered_at = Some(now);
        self.max_auto_tier = Some(next);
        Some(next)
    }

    /// Caps automatic quality upgrades at `tier` (never raising an existing lower cap).
    pub fn cap_auto_tier(&mut self, tier: QualityTier) {
        self.max_auto_tier = Some(self.max_auto_tier.map_or(tier, |prev| prev.min(tier)));
    }

    /// Manual quality selection overrides session tier blocks and exits Auto stepping.
    pub fn select_manual_tier(&mut self, tier: QualityTier, now: Instant) {
        self.blocked_tiers.remove(&tier);
        if let Some(cap) = self.max_auto_tier
            && tier > cap
        {
            self.max_auto_tier = None;
        }
        self.is_auto = false;
        self.manual_override = true;
        self.current_tier = tier;
        self.on_starter_tier = false;
        self.tier_entered_at = Some(now);
        self.stall_started_at = None;
    }

    /// Re-enables Auto ladder mode, clearing manual override and prior blocks.
    #[allow(dead_code)]
    pub fn select_auto_mode(&mut self, tier: QualityTier, now: Instant) {
        self.blocked_tiers.clear();
        self.max_auto_tier = None;
        self.is_auto = true;
        self.manual_override = false;
        self.starter_tier = tier;
        self.current_tier = tier;
        self.on_starter_tier = true;
        self.tier_entered_at = Some(now);
        self.stall_started_at = None;
    }

    /// Concise live ladder status for the Player **Stream Stats** popover.
    pub fn status_label(&self) -> String {
        self.status_label_at(Instant::now())
    }

    pub fn status_label_at(&self, now: Instant) -> String {
        let cur = self.current_tier.display_label();
        if !self.is_auto || self.manual_override {
            return format!("Manual · {cur}");
        }

        let mode_prefix = if self.is_debrid_direct {
            "Auto (Debrid)"
        } else {
            "Auto"
        };

        if let Some(next) = self.next_upgrade_tier() {
            let wait = self.required_upgrade_wait();
            let remaining = self
                .tier_entered_at
                .map(|t| wait.saturating_sub(now.saturating_duration_since(t)).as_secs())
                .unwrap_or(wait.as_secs());
            if remaining == 0 {
                format!("{mode_prefix} · {cur} -> {} ready", next.display_label())
            } else if self.on_starter_tier {
                format!("{mode_prefix} · {cur} (startup {remaining}s -> {})", next.display_label())
            } else {
                format!("{mode_prefix} · {cur} ({remaining}s -> {})", next.display_label())
            }
        } else if !self.blocked_tiers.is_empty() {
            let mut blocked: Vec<QualityTier> = self.blocked_tiers.iter().copied().collect();
            blocked.sort();
            let names: Vec<&str> = blocked.into_iter().map(QualityTier::as_quality_str).collect();
            format!("{mode_prefix} · {cur} (blocked: {})", names.join(", "))
        } else {
            format!("{mode_prefix} · {cur} (max)")
        }
    }
}

/// Returns the maximum Auto Quality tier appropriate for a display's physical pixel dimensions.
pub fn max_tier_for_screen_pixels(width_px: u32, height_px: u32) -> QualityTier {
    if width_px >= 3200 || height_px >= 1800 {
        QualityTier::Uhd4k
    } else if width_px >= 2200 || height_px >= 1200 {
        QualityTier::Qhd1440
    } else {
        QualityTier::Fhd1080
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_tier_respects_15mbps_and_debrid_cached() {
        let all = vec![
            QualityTier::Hd720,
            QualityTier::Fhd1080,
            QualityTier::Qhd1440,
            QualityTier::Uhd4k,
        ];

        assert_eq!(
            QualityLadderState::choose_starter_tier(Some(10.0), false, &all),
            QualityTier::Hd720
        );
        assert_eq!(
            QualityLadderState::choose_starter_tier(Some(14.9), false, &all),
            QualityTier::Hd720
        );
        assert_eq!(
            QualityLadderState::choose_starter_tier(Some(15.0), false, &all),
            QualityTier::Fhd1080
        );
        assert_eq!(
            QualityLadderState::choose_starter_tier(None, false, &all),
            QualityTier::Fhd1080
        );

        // Cached Debrid starts directly at 4K when bandwidth >= 15 Mbps (or falls back when slow)
        assert_eq!(
            QualityLadderState::choose_starter_tier(Some(15.0), true, &all),
            QualityTier::Uhd4k
        );
        assert_eq!(
            QualityLadderState::choose_starter_tier(Some(50.0), true, &all),
            QualityTier::Uhd4k
        );
        assert_eq!(
            QualityLadderState::choose_starter_tier(Some(8.0), true, &all),
            QualityTier::Hd720
        );
    }

    #[test]
    fn stepped_upgrade_preserves_75s_startup_and_60s_intermediate_steps() {
        let t0 = Instant::now();
        let all = vec![
            QualityTier::Hd720,
            QualityTier::Fhd1080,
            QualityTier::Qhd1440,
            QualityTier::Uhd4k,
        ];
        let mut ladder = QualityLadderState::new_for_test(true, Some(10.0), false, all, t0);
        assert_eq!(ladder.current_tier, QualityTier::Hd720);

        // 75s exclusive startup window on starter tier
        assert_eq!(ladder.ready_for_upgrade(t0 + Duration::from_secs(74), true), None);
        assert_eq!(
            ladder.ready_for_upgrade(t0 + Duration::from_secs(75), false),
            None
        );
        assert_eq!(
            ladder.ready_for_upgrade(t0 + Duration::from_secs(75), true),
            Some(QualityTier::Fhd1080)
        );

        // Step 1: 720p -> 1080p
        let t1 = t0 + Duration::from_secs(90);
        ladder.mark_tier_switched(QualityTier::Fhd1080, t1);
        assert_eq!(ladder.ready_for_upgrade(t1 + Duration::from_secs(59), true), None);
        assert_eq!(
            ladder.ready_for_upgrade(t1 + Duration::from_secs(60), true),
            Some(QualityTier::Qhd1440)
        );

        // Step 2: 1080p -> 2K (1440p)
        let t2 = t1 + Duration::from_secs(70);
        ladder.mark_tier_switched(QualityTier::Qhd1440, t2);
        assert_eq!(ladder.ready_for_upgrade(t2 + Duration::from_secs(59), true), None);
        assert_eq!(
            ladder.ready_for_upgrade(t2 + Duration::from_secs(60), true),
            Some(QualityTier::Uhd4k)
        );

        // Step 3: 2K -> 4K (top)
        let t3 = t2 + Duration::from_secs(70);
        ladder.mark_tier_switched(QualityTier::Uhd4k, t3);
        assert_eq!(ladder.ready_for_upgrade(t3 + Duration::from_secs(120), true), None);
    }

    #[test]
    fn stepped_upgrade_skips_missing_tiers() {
        let t0 = Instant::now();
        let tiers = vec![QualityTier::Hd720, QualityTier::Uhd4k];
        let mut ladder = QualityLadderState::new_for_test(true, Some(12.0), false, tiers, t0);
        assert_eq!(
            ladder.ready_for_upgrade(t0 + Duration::from_secs(75), true),
            Some(QualityTier::Uhd4k)
        );

        let tiers_no_1080 = vec![QualityTier::Hd720, QualityTier::Qhd1440, QualityTier::Uhd4k];
        ladder = QualityLadderState::new_for_test(true, Some(12.0), false, tiers_no_1080, t0);
        assert_eq!(
            ladder.ready_for_upgrade(t0 + Duration::from_secs(75), true),
            Some(QualityTier::Qhd1440)
        );
    }

    #[test]
    fn stall_watchdog_arms_at_90s_falls_back_one_tier_and_blocks_ping_pong() {
        let t0 = Instant::now();
        let all = vec![
            QualityTier::Hd720,
            QualityTier::Fhd1080,
            QualityTier::Qhd1440,
            QualityTier::Uhd4k,
        ];
        let mut ladder = QualityLadderState::new_for_test(true, Some(50.0), true, all, t0);
        assert_eq!(ladder.current_tier, QualityTier::Uhd4k);

        // Before 90s: stall does not drop tier
        assert!(!ladder.watchdog_armed(t0 + Duration::from_secs(89)));
        assert_eq!(ladder.evaluate_stall(true, t0 + Duration::from_secs(80)), None);
        assert_eq!(ladder.evaluate_stall(true, t0 + Duration::from_secs(89)), None);

        // Armed at 90s: <6s stall does not drop; >=6s drops 4K -> 2K and blocks 4K
        let t_arm = t0 + Duration::from_secs(90);
        assert!(ladder.watchdog_armed(t_arm));
        assert_eq!(ladder.evaluate_stall(true, t_arm), None);
        assert_eq!(
            ladder.evaluate_stall(true, t_arm + Duration::from_secs_f64(5.9)),
            None
        );
        assert_eq!(
            ladder.evaluate_stall(true, t_arm + Duration::from_secs_f64(6.0)),
            Some(QualityTier::Qhd1440)
        );
        assert!(ladder.blocked_tiers.contains(&QualityTier::Uhd4k));
        // Anti-ping-pong: 4K is blocked so no upgrade back to 4K
        assert_eq!(ladder.next_upgrade_tier(), None);

        // Next tier (2K) also has its own 90s watchdog arming window
        let t2 = t_arm + Duration::from_secs(6);
        assert!(!ladder.watchdog_armed(t2 + Duration::from_secs(60)));
        let t2_arm = t2 + Duration::from_secs(90);
        assert_eq!(ladder.evaluate_stall(true, t2_arm), None);
        assert_eq!(
            ladder.evaluate_stall(true, t2_arm + Duration::from_secs(6)),
            Some(QualityTier::Fhd1080)
        );
        assert!(ladder.blocked_tiers.contains(&QualityTier::Qhd1440));

        // 1080p -> 720p
        let t3 = t2_arm + Duration::from_secs(6) + Duration::from_secs(90);
        assert_eq!(ladder.evaluate_stall(true, t3), None);
        assert_eq!(
            ladder.evaluate_stall(true, t3 + Duration::from_secs(6)),
            Some(QualityTier::Hd720)
        );
        assert!(ladder.blocked_tiers.contains(&QualityTier::Fhd1080));
        assert!(!ladder.can_fallback());
    }

    #[test]
    fn manual_quality_selection_overrides_blocks_and_formats_status_label() {
        let t0 = Instant::now();
        let all = vec![
            QualityTier::Hd720,
            QualityTier::Fhd1080,
            QualityTier::Qhd1440,
            QualityTier::Uhd4k,
        ];
        let mut ladder = QualityLadderState::new_for_test(true, Some(10.0), false, all, t0);
        assert!(ladder.status_label_at(t0).contains("720p"));
        assert!(ladder.status_label_at(t0).contains("startup 75s -> 1080p"));

        ladder.mark_tier_switched(QualityTier::Uhd4k, t0 + Duration::from_secs(200));
        let t_stall = t0 + Duration::from_secs(290);
        assert_eq!(ladder.fallback_on_stall(t_stall), Some(QualityTier::Qhd1440));
        assert!(ladder.blocked_tiers.contains(&QualityTier::Uhd4k));
        let blocked_label = ladder.status_label_at(t_stall);
        assert!(blocked_label.contains("2K (1440p)"));
        assert!(blocked_label.contains("blocked: 4K"));

        // Manual override clears the blocked tier and prevents auto stepping
        ladder.select_manual_tier(QualityTier::Uhd4k, t_stall + Duration::from_secs(5));
        assert!(!ladder.blocked_tiers.contains(&QualityTier::Uhd4k));
        assert_eq!(ladder.current_tier, QualityTier::Uhd4k);
        assert!(ladder.manual_override);
        assert_eq!(ladder.next_upgrade_tier(), None);
        assert_eq!(ladder.status_label_at(t_stall + Duration::from_secs(5)), "Manual · 4K");
    }

    #[test]
    fn cap_auto_tier_blocks_upgrades_above_cap_until_manual_higher_selection() {
        let t0 = Instant::now();
        let all = vec![
            QualityTier::Hd720,
            QualityTier::Fhd1080,
            QualityTier::Qhd1440,
            QualityTier::Uhd4k,
        ];
        let mut ladder = QualityLadderState::new_for_test(true, Some(10.0), false, all, t0);
        assert_eq!(ladder.current_tier, QualityTier::Hd720);

        ladder.cap_auto_tier(QualityTier::Fhd1080);
        assert_eq!(ladder.max_auto_tier, Some(QualityTier::Fhd1080));
        // Calling cap_auto_tier with a higher tier must not raise an existing lower cap
        ladder.cap_auto_tier(QualityTier::Uhd4k);
        assert_eq!(ladder.max_auto_tier, Some(QualityTier::Fhd1080));

        // 720p -> 1080p is within cap
        assert_eq!(
            ladder.ready_for_upgrade(t0 + Duration::from_secs(75), true),
            Some(QualityTier::Fhd1080)
        );

        let t1 = t0 + Duration::from_secs(80);
        ladder.mark_tier_switched(QualityTier::Fhd1080, t1);
        assert_eq!(ladder.next_upgrade_tier(), None);
        assert_eq!(
            ladder.ready_for_upgrade(t1 + Duration::from_secs(120), true),
            None
        );

        // Selecting a tier higher than the cap manually clears max_auto_tier
        ladder.select_manual_tier(QualityTier::Uhd4k, t1 + Duration::from_secs(125));
        assert_eq!(ladder.max_auto_tier, None);
        assert_eq!(ladder.current_tier, QualityTier::Uhd4k);
        assert!(ladder.manual_override);
    }

    #[test]
    fn screen_resolution_caps_auto_quality_tier() {
        assert_eq!(max_tier_for_screen_pixels(1920, 1080), QualityTier::Fhd1080);
        assert_eq!(max_tier_for_screen_pixels(1366, 768), QualityTier::Fhd1080);
        assert_eq!(max_tier_for_screen_pixels(2560, 1440), QualityTier::Qhd1440);
        assert_eq!(max_tier_for_screen_pixels(3840, 2160), QualityTier::Uhd4k);
    }
}
