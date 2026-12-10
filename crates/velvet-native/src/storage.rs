use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use velvet_core::models::MediaItem;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub item: MediaItem,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub updated_at: u64,
}

pub struct LocalStore {
    dir: PathBuf,
    pub history: Vec<HistoryEntry>,
    pub watchlist: Vec<MediaItem>,
}

impl LocalStore {
    pub fn load() -> Self {
        let dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Velvet");
        let _ = std::fs::create_dir_all(&dir);

        let history = std::fs::read_to_string(dir.join("history.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let watchlist = std::fs::read_to_string(dir.join("watchlist.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        Self {
            dir,
            history,
            watchlist,
        }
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

    pub fn record_watch(
        &mut self,
        item: MediaItem,
        season: Option<u32>,
        episode: Option<u32>,
        position_secs: f64,
        duration_secs: f64,
    ) {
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
                duration_secs,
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

    fn save_watchlist(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.watchlist) {
            let _ = std::fs::write(self.dir.join("watchlist.json"), json);
        }
    }
}