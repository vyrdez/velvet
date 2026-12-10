use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use velvet_core::models::MediaItem;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[derive(Default)]
pub enum PreferredQuality {
    #[default]
    Auto,
    Uhd4k,
    Qhd1440p,
    Fhd1080p,
    Hd720p,
}


impl PreferredQuality {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (Best)",
            Self::Uhd4k => "4K",
            Self::Qhd1440p => "1440p",
            Self::Fhd1080p => "1080p",
            Self::Hd720p => "720p",
        }
    }

    pub fn quality_key(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Uhd4k => Some("4K"),
            Self::Qhd1440p => Some("1440p"),
            Self::Fhd1080p => Some("1080p"),
            Self::Hd720p => Some("720p"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ReduceMotionMode {
    #[default]
    Auto,
    On,
    Off,
}

impl ReduceMotionMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto (System)",
            Self::On => "On",
            Self::Off => "Off",
        }
    }

    pub fn is_reduced(self, os_prefers_reduced: bool) -> bool {
        match self {
            Self::Auto => os_prefers_reduced,
            Self::On => true,
            Self::Off => false,
        }
    }
}

pub const DEFAULT_CACHE_MAX_GB: u64 = 10;

pub fn default_cache_root() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSettings {
    /// Hide server/source list on the Detail page by default for a clean 1:1 Netflix UI.
    #[serde(default)]
    pub show_sources_in_detail: bool,
    #[serde(default)]
    pub preferred_quality: PreferredQuality,
    #[serde(default = "default_true")]
    pub hwdec: bool,
    #[serde(default = "default_true")]
    pub auto_play_next: bool,
    /// Automatically remembered last chosen subtitle language code (e.g. "en", "id"), or None for Off.
    #[serde(default)]
    pub last_subtitle_lang: Option<String>,
    /// Reduced-motion preference (Auto follows Windows SPI_GETCLIENTAREAANIMATION).
    #[serde(default)]
    pub reduce_motion: ReduceMotionMode,
    /// Custom device-wide cache root folder (None -> %LOCALAPPDATA%\Velvet).
    #[serde(default)]
    pub cache_dir: Option<String>,
    /// Maximum total cache size in GB (None = Unlimited, default Some(10)).
    #[serde(default = "default_cache_max_gb")]
    pub cache_max_gb: Option<u64>,
}

fn default_true() -> bool {
    true
}

fn default_cache_max_gb() -> Option<u64> {
    Some(DEFAULT_CACHE_MAX_GB)
}

impl UserSettings {
    pub fn effective_cache_root(&self) -> PathBuf {
        self.cache_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_cache_root)
    }

    pub fn effective_cache_max_bytes(&self) -> Option<u64> {
        self.cache_max_gb
            .filter(|&gb| gb > 0)
            .map(|gb| gb.saturating_mul(1024 * 1024 * 1024))
    }
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            show_sources_in_detail: false,
            preferred_quality: PreferredQuality::Auto,
            hwdec: true,
            auto_play_next: true,
            last_subtitle_lang: None,
            reduce_motion: ReduceMotionMode::Auto,
            cache_dir: None,
            cache_max_gb: Some(DEFAULT_CACHE_MAX_GB),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub item: MediaItem,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub updated_at: u64,
}

pub fn resume_key(media_type: &str, id: u64, season: Option<u32>, episode: Option<u32>) -> String {
    format!(
        "{}:{}:{}:{}",
        media_type,
        id,
        season.unwrap_or(0),
        episode.unwrap_or(0)
    )
}

pub struct LocalStore {
    dir: PathBuf,
    pub history: Vec<HistoryEntry>,
    pub watchlist: Vec<MediaItem>,
    pub settings: UserSettings,
    pub resume_map: HashMap<String, (f64, f64)>,
}

impl LocalStore {
    pub fn load() -> Self {
        let dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Velvet");
        Self::load_from_dir(dir)
    }

    pub fn load_from_dir(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);

        let history = std::fs::read_to_string(dir.join("history.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let watchlist = std::fs::read_to_string(dir.join("watchlist.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let settings = std::fs::read_to_string(dir.join("settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let resume_map = std::fs::read_to_string(dir.join("resume.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Self {
            dir,
            history,
            watchlist,
            settings,
            resume_map,
        }
    }

    pub fn save_settings(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.settings) {
            let _ = std::fs::write(self.dir.join("settings.json"), json);
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.resume_map.clear();
        self.save_history();
        self.save_resume();
    }

    pub fn clear_watchlist(&mut self) {
        self.watchlist.clear();
        self.save_watchlist();
    }

    pub fn is_in_watchlist(&self, media_type: &str, id: u64) -> bool {
        self.watchlist
            .iter()
            .any(|m| m.id == id && m.media_type == media_type)
    }

    pub fn toggle_watchlist(&mut self, item: MediaItem) -> bool {
        if let Some(idx) = self
            .watchlist
            .iter()
            .position(|m| m.id == item.id && m.media_type == item.media_type)
        {
            self.watchlist.remove(idx);
            self.save_watchlist();
            false
        } else {
            self.watchlist.insert(0, item);
            self.save_watchlist();
            true
        }
    }

    pub fn resume_position(
        &self,
        media_type: &str,
        id: u64,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Option<f64> {
        let key = resume_key(media_type, id, season, episode);
        let &(pos, dur) = self.resume_map.get(&key)?;
        if pos >= 10.0 && (dur <= 60.0 || (pos / dur) < 0.93) {
            Some(pos)
        } else {
            None
        }
    }

    pub fn record_watch(
        &mut self,
        item: MediaItem,
        season: Option<u32>,
        episode: Option<u32>,
        position_secs: f64,
        duration_secs: f64,
    ) {
        let key = resume_key(&item.media_type, item.id, season, episode);

        let prev_hist_dur = self
            .history
            .iter()
            .find(|h| h.item.id == item.id && h.item.media_type == item.media_type)
            .map(|h| h.duration_secs)
            .unwrap_or(0.0);
        let prev_resume_dur = self.resume_map.get(&key).map(|(_, d)| *d).unwrap_or(0.0);
        let eff_duration = if duration_secs > 0.0 {
            duration_secs
        } else if prev_resume_dur > 0.0 {
            prev_resume_dur
        } else {
            prev_hist_dur
        };

        // Update resume_map
        if eff_duration > 60.0 && position_secs / eff_duration >= 0.93 {
            self.resume_map.remove(&key);
        } else if position_secs > 1.0 {
            self.resume_map.insert(key, (position_secs, eff_duration));
        }
        self.save_resume();

        // Update history (preserving existing duration_secs if incoming <= 0.0)
        self.history
            .retain(|h| !(h.item.id == item.id && h.item.media_type == item.media_type));
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.history.insert(
            0,
            HistoryEntry {
                item,
                season,
                episode,
                position_secs,
                duration_secs: eff_duration,
                updated_at: now,
            },
        );
        self.history.truncate(24);
        self.save_history();
    }

    fn save_history(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.history) {
            let _ = std::fs::write(self.dir.join("history.json"), json);
        }
    }

    fn save_resume(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.resume_map) {
            let _ = std::fs::write(self.dir.join("resume.json"), json);
        }
    }

    fn save_watchlist(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.watchlist) {
            let _ = std::fs::write(self.dir.join("watchlist.json"), json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item() -> MediaItem {
        MediaItem {
            id: 693134,
            media_type: "movie".to_string(),
            title: "Dune: Part Two".to_string(),
            overview: String::new(),
            poster_url: None,
            backdrop_url: None,
            release_date: None,
            year: Some("2024".to_string()),
            rating: 8.3,
            vote_count: 5000,
            genre_ids: vec![],
        }
    }

    #[test]
    fn resume_saves_restores_and_resets_at_completion() {
        let dir = std::env::temp_dir().join(format!(
            "velvet_resume_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let item = sample_item();
        {
            let mut store = LocalStore::load_from_dir(dir.clone());
            assert_eq!(store.resume_position("movie", 693134, None, None), None);

            // Save halfway progress (42m 15s of 2h 46m = 9960s)
            store.record_watch(item.clone(), None, None, 2535.0, 9960.0);
            assert_eq!(store.resume_position("movie", 693134, None, None), Some(2535.0));

            // Calling record_watch with 0.0 pos & 0.0 dur on re-start must NOT wipe resume or duration
            store.record_watch(item.clone(), None, None, 0.0, 0.0);
            assert_eq!(store.resume_position("movie", 693134, None, None), Some(2535.0));
            assert_eq!(store.history[0].duration_secs, 9960.0);
        }

        // Reload from disk and verify persistence
        {
            let mut reloaded = LocalStore::load_from_dir(dir.clone());
            assert_eq!(reloaded.resume_position("movie", 693134, None, None), Some(2535.0));

            // Mark >= 93% completed -> resume entry cleared
            reloaded.record_watch(item.clone(), None, None, 9300.0, 9960.0);
            assert_eq!(reloaded.resume_position("movie", 693134, None, None), None);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}