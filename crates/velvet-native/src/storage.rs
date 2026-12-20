use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use tracing::warn;
use velvet_core::debrid::{DebridConfig, DebridProvider};
use velvet_core::intro::MediaSegment;
use velvet_core::models::MediaItem;

pub use velvet_core::models::{HarborSettings, SignalKind, UserRating};
pub use velvet_core::profiles::{
    CreateProfileInput, MaturityLevel, Profile, UpdateProfileInput,
};
pub use velvet_core::store::{
    HistoryEntry, PreferredQuality, ReduceMotionMode, ShowFingerprint, UserSettings, VelvetStore,
    resume_key,
};

pub const TINY_STORAGE_SLIDING_WINDOW_BYTES: u64 = 768 * 1024 * 1024;

#[cfg(target_os = "android")]
static ANDROID_DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
#[cfg(target_os = "android")]
static ANDROID_CACHE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(target_os = "android")]
pub fn set_android_dirs(data_dir: PathBuf, cache_dir: PathBuf) {
    let _ = ANDROID_DATA_DIR.set(data_dir);
    let _ = ANDROID_CACHE_DIR.set(cache_dir);
}

pub fn velvet_data_dir() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(d) = ANDROID_DATA_DIR.get() {
        return d.clone();
    }
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
}

pub fn default_cache_root() -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(d) = ANDROID_CACHE_DIR.get() {
        return d.clone();
    }
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
}

pub trait UserSettingsPathExt {
    fn effective_cache_root(&self) -> PathBuf;
}

impl UserSettingsPathExt for UserSettings {
    fn effective_cache_root(&self) -> PathBuf {
        self.cache_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(default_cache_root)
    }
}

pub fn effective_download_root(harbor: &HarborSettings) -> PathBuf {
    harbor
        .download_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(velvet_core::downloads::default_download_root)
}

pub fn open_folder_in_os(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(windows)]
    if let Err(e) = std::process::Command::new("explorer").arg(path).spawn() {
        warn!(dir = %path.display(), error = %e, "Failed to open folder in Explorer");
    }
    #[cfg(target_os = "linux")]
    if let Err(e) = std::process::Command::new("xdg-open").arg(path).spawn() {
        warn!(dir = %path.display(), error = %e, "Failed to open folder with xdg-open");
    }
    #[cfg(target_os = "macos")]
    if let Err(e) = std::process::Command::new("open").arg(path).spawn() {
        warn!(dir = %path.display(), error = %e, "Failed to open folder with open");
    }
    #[cfg(target_os = "android")]
    let _ = path;
}

pub fn reveal_file_in_os(path: &Path) {
    #[cfg(windows)]
    {
        if path.exists() {
            if let Err(e) = std::process::Command::new("explorer")
                .arg(format!("/select,{}", path.display()))
                .spawn()
            {
                warn!(file = %path.display(), error = %e, "Failed to reveal file in Explorer");
            }
        } else if let Some(parent) = path.parent() {
            open_folder_in_os(parent);
        }
    }
    #[cfg(target_os = "macos")]
    {
        if path.exists() {
            if let Err(e) = std::process::Command::new("open")
                .arg("-R")
                .arg(path)
                .spawn()
            {
                warn!(file = %path.display(), error = %e, "Failed to reveal file with open -R");
            }
        } else if let Some(parent) = path.parent() {
            open_folder_in_os(parent);
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(parent) = path.parent() {
            open_folder_in_os(parent);
        }
    }
    #[cfg(target_os = "android")]
    let _ = path;
}

pub struct LocalStore {
    pub store: VelvetStore,
    pub data_dir: PathBuf,
    pub profiles: Vec<Profile>,
    pub active_profile_id: Option<i64>,
    pub stay_signed_in: bool,
    pub history: Vec<HistoryEntry>,
    pub watchlist: Vec<MediaItem>,
    pub settings: UserSettings,
    pub resume_map: HashMap<String, (f64, f64)>,
}

impl LocalStore {
    pub fn load() -> Self {
        let dir = velvet_data_dir();
        Self::load_from_dir(dir)
    }

    pub fn load_from_dir(dir: PathBuf) -> Self {
        let mut resolved_dir = dir.clone();
        let store = match VelvetStore::open_in_dir(&dir) {
            Ok(s) => s,
            Err(e) => {
                warn!(
                    dir = %dir.display(),
                    error = %e,
                    "Failed to open VelvetStore in requested directory; falling back to temp dir"
                );
                let fallback = std::env::temp_dir().join("Velvet");
                resolved_dir = fallback.clone();
                VelvetStore::open_in_dir(&fallback)
                    .expect("Failed to open fallback VelvetStore in temp directory")
            }
        };

        let profiles = store.list_profiles().unwrap_or_default();
        let stay_signed_in = store.stay_signed_in().unwrap_or(false);
        let persisted_active = store.active_profile_id().ok().flatten();
        let active_profile_id = persisted_active
            .filter(|id| profiles.iter().any(|p| p.id == *id))
            .or_else(|| profiles.first().map(|p| p.id));

        let mut local = Self {
            store,
            data_dir: resolved_dir,
            profiles,
            active_profile_id,
            stay_signed_in,
            history: Vec::new(),
            watchlist: Vec::new(),
            settings: UserSettings::default(),
            resume_map: HashMap::new(),
        };
        local.reload_active_profile_data();
        local
    }

    fn reload_active_profile_data(&mut self) {
        let Some(pid) = self.active_profile_id else {
            self.history.clear();
            self.watchlist.clear();
            self.settings = UserSettings::default();
            self.resume_map.clear();
            return;
        };
        self.history = self.store.get_history(pid).unwrap_or_default();
        self.watchlist = self.store.get_watchlist(pid).unwrap_or_default();
        self.settings = self.store.get_settings(pid).unwrap_or_default();
        self.resume_map = self.store.get_resume_map(pid).unwrap_or_default();
    }

    pub fn active_profile(&self) -> Option<&Profile> {
        let id = self.active_profile_id?;
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn active_maturity(&self) -> MaturityLevel {
        self.active_profile()
            .map(|p| p.maturity_level)
            .unwrap_or(MaturityLevel::Adults)
    }

    pub fn should_skip_picker_on_launch(&self) -> bool {
        self.stay_signed_in && self.active_profile().is_some()
    }

    pub fn select_profile(&mut self, profile_id: i64) -> Result<()> {
        if !self.profiles.iter().any(|p| p.id == profile_id) {
            bail!("Profile {profile_id} not found");
        }
        self.store.set_active_profile_id(Some(profile_id))?;
        self.active_profile_id = Some(profile_id);
        self.history = self.store.get_history(profile_id)?;
        self.watchlist = self.store.get_watchlist(profile_id)?;
        self.settings = self.store.get_settings(profile_id)?;
        self.resume_map = self.store.get_resume_map(profile_id)?;
        Ok(())
    }

    pub fn verify_profile_pin(&self, profile_id: i64, pin: &str) -> Result<bool> {
        self.store.verify_profile_pin(profile_id, pin)
    }

    pub fn set_stay_signed_in(&mut self, enabled: bool) {
        self.stay_signed_in = enabled;
        if let Err(e) = self.store.set_stay_signed_in(enabled) {
            warn!(error = %e, enabled, "Failed to persist stay_signed_in");
        }
    }

    pub fn sign_out(&mut self) {
        self.set_stay_signed_in(false);
    }

    pub fn create_profile(&mut self, input: CreateProfileInput) -> Result<Profile> {
        let profile = self.store.create_profile(input)?;
        self.profiles = self.store.list_profiles()?;
        Ok(profile)
    }

    pub fn update_profile(&mut self, id: i64, input: UpdateProfileInput) -> Result<Profile> {
        let profile = self.store.update_profile(id, input)?;
        self.profiles = self.store.list_profiles()?;
        Ok(profile)
    }

    #[allow(dead_code)]
    pub fn update_profile_avatar(
        &mut self,
        profile_id: i64,
        avatar_id: u8,
        custom_avatar_path: Option<&str>,
        avatar_bg_hex: Option<&str>,
    ) -> Result<()> {
        self.store
            .update_profile_avatar(profile_id, avatar_id, custom_avatar_path, avatar_bg_hex)?;
        self.profiles = self.store.list_profiles()?;
        Ok(())
    }

    pub fn delete_profile(&mut self, id: i64) -> Result<()> {
        self.store.delete_profile(id)?;
        self.profiles = self.store.list_profiles()?;
        if self.active_profile_id == Some(id) {
            self.stay_signed_in = self.store.stay_signed_in().unwrap_or(false);
            self.active_profile_id = self.profiles.first().map(|p| p.id);
            self.reload_active_profile_data();
        }
        Ok(())
    }

    pub fn remembered_audio_lang(&self, media_type: &str, id: u64) -> Option<String> {
        let pid = self.active_profile_id?;
        self.store
            .get_title_audio_lang(pid, media_type, id)
            .ok()
            .flatten()
    }

    pub fn set_remembered_audio_lang(&self, media_type: &str, id: u64, lang: &str) {
        let Some(pid) = self.active_profile_id else {
            return;
        };
        if let Err(e) = self.store.set_title_audio_lang(pid, media_type, id, lang) {
            warn!(
                error = %e,
                profile_id = pid,
                media_type,
                id,
                lang,
                "Failed to persist title audio language"
            );
        }
    }

    pub fn save_settings(&self) {
        let Some(pid) = self.active_profile_id else {
            return;
        };
        if let Err(e) = self.store.save_settings(pid, &self.settings) {
            warn!(error = %e, profile_id = pid, "Failed to save profile settings");
        }
    }

    #[allow(dead_code)]
    pub fn load_harbor_settings(&self) -> Result<HarborSettings> {
        self.store.load_harbor_settings()
    }

    #[allow(dead_code)]
    pub fn save_harbor_settings(&self, s: &HarborSettings) -> Result<()> {
        self.store.save_harbor_settings(s)
    }

    pub fn ensure_builtin_http_backends(&self, s: &mut HarborSettings) -> Result<bool> {
        self.store.ensure_builtin_http_backends(s)
    }

    #[allow(dead_code)]
    pub fn export_backup_json(&self) -> Result<String> {
        self.store.export_backup_json()
    }

    #[allow(dead_code)]
    pub fn import_backup_json(&mut self, json: &str) -> Result<usize> {
        let imported = self.store.import_backup_json(json)?;
        self.profiles = self.store.list_profiles()?;
        self.stay_signed_in = self.store.stay_signed_in().unwrap_or(false);
        let persisted_active = self.store.active_profile_id().ok().flatten();
        self.active_profile_id = persisted_active
            .filter(|id| self.profiles.iter().any(|p| p.id == *id))
            .or_else(|| self.profiles.first().map(|p| p.id));
        self.reload_active_profile_data();
        Ok(imported)
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.resume_map.clear();
        if let Some(pid) = self.active_profile_id
            && let Err(e) = self.store.clear_history(pid)
        {
            warn!(error = %e, profile_id = pid, "Failed to clear watch history");
        }
    }

    pub fn remove_history_item(&mut self, media_type: &str, media_id: u64) {
        self.history
            .retain(|h| !(h.item.media_type == media_type && h.item.id == media_id));
        let exact_key = format!("{media_type}:{media_id}");
        let episode_prefix = format!("{media_type}:{media_id}:");
        self.resume_map
            .retain(|k, _| k != &exact_key && !k.starts_with(&episode_prefix));
        if let Some(pid) = self.active_profile_id
            && let Err(e) = self.store.remove_history_item(pid, media_type, media_id)
        {
            warn!(error = %e, profile_id = pid, "Failed to remove watch history item");
        }
    }

    pub fn clear_watchlist(&mut self) {
        self.watchlist.clear();
        if let Some(pid) = self.active_profile_id
            && let Err(e) = self.store.clear_watchlist(pid)
        {
            warn!(error = %e, profile_id = pid, "Failed to clear watchlist");
        }
    }

    pub fn is_in_watchlist(&self, media_type: &str, id: u64) -> bool {
        self.watchlist
            .iter()
            .any(|m| m.id == id && m.media_type == media_type)
    }

    pub fn toggle_watchlist(&mut self, item: MediaItem) -> bool {
        if let Some(pid) = self.active_profile_id {
            match self.store.toggle_watchlist(pid, &item) {
                Ok(added) => {
                    if added {
                        self.record_signal(
                            &item.media_type,
                            item.id,
                            SignalKind::MyList,
                            Some(&item),
                        );
                    }
                    if let Ok(wl) = self.store.get_watchlist(pid) {
                        self.watchlist = wl;
                    } else if added {
                        self.watchlist
                            .retain(|m| !(m.id == item.id && m.media_type == item.media_type));
                        self.watchlist.insert(0, item);
                    } else {
                        self.watchlist
                            .retain(|m| !(m.id == item.id && m.media_type == item.media_type));
                    }
                    return added;
                }
                Err(e) => {
                    warn!(error = %e, profile_id = pid, "Failed to toggle watchlist");
                }
            }
        }

        if let Some(idx) = self
            .watchlist
            .iter()
            .position(|m| m.id == item.id && m.media_type == item.media_type)
        {
            self.watchlist.remove(idx);
            false
        } else {
            self.watchlist.insert(0, item);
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
        if let Some(pid) = self.active_profile_id {
            if let Err(e) = self.store.record_watch(
                pid,
                &item,
                season,
                episode,
                position_secs,
                duration_secs,
            ) {
                warn!(error = %e, profile_id = pid, "Failed to record watch");
            } else {
                if let Ok(hist) = self.store.get_history(pid) {
                    self.history = hist;
                }
                if let Ok(rmap) = self.store.get_resume_map(pid) {
                    self.resume_map = rmap;
                }
                return;
            }
        }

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

        if eff_duration > 60.0 && position_secs / eff_duration >= 0.93 {
            self.resume_map.remove(&key);
        } else if position_secs > 1.0 {
            self.resume_map.insert(key, (position_secs, eff_duration));
        }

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
    }

    pub fn store_clone(&self) -> VelvetStore {
        self.store.clone()
    }

    #[allow(dead_code)]
    pub fn db_dir(&self) -> &Path {
        self.store.dir()
    }

    pub fn record_signal(
        &self,
        media_type: &str,
        media_id: u64,
        kind: SignalKind,
        item: Option<&MediaItem>,
    ) {
        let Some(pid) = self.active_profile_id else {
            return;
        };
        if let Err(e) = self
            .store
            .record_signal(pid, media_type, media_id, kind, item)
        {
            warn!(
                error = %e,
                profile_id = pid,
                media_type,
                media_id,
                ?kind,
                "Failed to record signal"
            );
        }
    }

    pub fn record_playback_signal(
        &self,
        item: &MediaItem,
        position_secs: f64,
        duration_secs: f64,
    ) {
        if duration_secs <= 0.0 {
            return;
        }
        let pct = position_secs / duration_secs;
        let kind = if pct >= 0.90 {
            Some(SignalKind::Completed)
        } else if pct >= 0.50 {
            Some(SignalKind::Partial)
        } else if position_secs > 30.0 && position_secs < 600.0 && duration_secs >= 1200.0 {
            Some(SignalKind::Abandoned)
        } else {
            None
        };
        if let Some(kind) = kind {
            self.record_signal(&item.media_type, item.id, kind, Some(item));
        }
    }

    pub fn get_rating(&self, media_type: &str, media_id: u64) -> Option<UserRating> {
        let pid = self.active_profile_id?;
        self.store
            .get_rating(pid, media_type, media_id)
            .ok()
            .flatten()
    }

    pub fn set_rating(&self, item: &MediaItem, rating: Option<UserRating>) {
        let Some(pid) = self.active_profile_id else {
            return;
        };
        if let Err(e) = self.store.set_rating(pid, item, rating) {
            warn!(
                error = %e,
                profile_id = pid,
                media_type = %item.media_type,
                media_id = item.id,
                "Failed to persist rating"
            );
        }
    }

    pub fn hide_item(&self, item: &MediaItem) {
        let Some(pid) = self.active_profile_id else {
            return;
        };
        if let Err(e) = self.store.hide_item(pid, item) {
            warn!(
                error = %e,
                profile_id = pid,
                media_type = %item.media_type,
                media_id = item.id,
                "Failed to hide item"
            );
        }
    }

    pub fn list_hidden_keys(&self) -> HashSet<(String, u64)> {
        let Some(pid) = self.active_profile_id else {
            return HashSet::new();
        };
        self.store.list_hidden_keys(pid).unwrap_or_default()
    }

    pub fn is_onboarding_completed(&self, profile_id: i64) -> bool {
        self.store
            .is_onboarding_completed(profile_id)
            .unwrap_or(false)
    }

    pub fn set_onboarding_completed(&self, profile_id: i64, completed: bool) {
        if let Err(e) = self.store.set_onboarding_completed(profile_id, completed) {
            warn!(
                error = %e,
                profile_id,
                completed,
                "Failed to persist onboarding completion"
            );
        }
    }

    pub fn debrid_config(&self) -> Option<DebridConfig> {
        let provider = self
            .settings
            .debrid_provider
            .as_deref()
            .and_then(DebridProvider::parse)?;
        let api_key = self.settings.debrid_api_key.as_deref()?.trim();
        if api_key.is_empty() {
            return None;
        }
        Some(DebridConfig::new(provider, api_key))
    }

    pub fn seek_step_secs(&self) -> u32 {
        self.settings.sanitized_seek_step_secs()
    }

    pub fn tiny_storage_mode(&self) -> bool {
        self.settings.tiny_storage_mode
    }

    pub fn tiny_storage_sliding_window_bytes(&self) -> Option<u64> {
        self.settings
            .tiny_storage_mode
            .then_some(TINY_STORAGE_SLIDING_WINDOW_BYTES)
    }

    pub fn effective_audio_lang(&self, media_type: &str, id: u64) -> Option<String> {
        self.remembered_audio_lang(media_type, id).or_else(|| {
            self.active_profile()
                .map(|prof| prof.preferred_audio_lang.clone())
                .filter(|lang| {
                    let trimmed = lang.trim();
                    !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("Original")
                })
        })
    }

    pub fn record_source_health(&self, key: &str, success: bool, ttff_ms: Option<f64>) {
        if let Err(e) = self.store.record_source_health(key, success, ttff_ms) {
            warn!(error = %e, key, success, "Failed to record source health");
        }
    }

    pub fn list_source_health_scores(&self) -> HashMap<String, f64> {
        self.store.list_source_health_scores().unwrap_or_default()
    }

    pub fn get_show_intros(&self, tmdb_id: u64, season: u32, episode: u32) -> Vec<MediaSegment> {
        self.store
            .get_show_intros(tmdb_id, season, episode)
            .unwrap_or_default()
    }

    #[allow(dead_code)]
    pub fn put_show_intros(
        &self,
        tmdb_id: u64,
        season: u32,
        episode: u32,
        segments: &[MediaSegment],
    ) {
        if let Err(e) = self
            .store
            .put_show_intros(tmdb_id, season, episode, segments)
        {
            warn!(
                error = %e,
                tmdb_id,
                season,
                episode,
                "Failed to cache show intros"
            );
        }
    }

    #[allow(dead_code)]
    pub fn get_show_fingerprint(&self, tmdb_id: u64) -> Option<ShowFingerprint> {
        self.store.get_show_fingerprint(tmdb_id).ok().flatten()
    }

    fn home_feed_cache_filename(app_lang: &str) -> String {
        let code = app_lang
            .trim()
            .split(['-', '_'])
            .next()
            .unwrap_or("en")
            .to_ascii_lowercase();
        let safe = if code.is_empty() { "en" } else { code.as_str() };
        format!("home_feed_cache_{safe}.json")
    }

    pub fn load_cached_home_feed(&self, app_lang: &str) -> Option<velvet_core::models::HomeFeed> {
        let fname = Self::home_feed_cache_filename(app_lang);
        let path = self.data_dir.join(&fname);
        let bytes = std::fs::read(&path).ok().or_else(|| {
            if fname == "home_feed_cache_en.json" {
                std::fs::read(self.data_dir.join("home_feed_cache.json")).ok()
            } else {
                None
            }
        })?;
        let feed: velvet_core::models::HomeFeed = serde_json::from_slice(&bytes).ok()?;
        if feed.featured.is_empty() && feed.trending_all.is_empty() && feed.trending_movies.is_empty()
        {
            return None;
        }
        Some(feed)
    }

    pub fn save_home_feed_cache_async(
        &self,
        runtime: &tokio::runtime::Handle,
        feed: velvet_core::models::HomeFeed,
        app_lang: &str,
    ) {
        let dir = self.data_dir.clone();
        let fname = Self::home_feed_cache_filename(app_lang);
        runtime.spawn_blocking(move || {
            let _ = std::fs::create_dir_all(&dir);
            let final_path = dir.join(&fname);
            let tmp_path = dir.join(format!("{fname}.tmp"));
            if let Ok(json) = serde_json::to_vec(&feed)
                && std::fs::write(&tmp_path, json).is_ok()
            {
                let _ = std::fs::rename(&tmp_path, &final_path);
            }
        });
    }

    #[allow(dead_code)]
    pub fn put_show_fingerprint(&self, tmdb_id: u64, fingerprint: &[u32], sample_rate: u32) {
        if let Err(e) = self
            .store
            .put_show_fingerprint(tmdb_id, fingerprint, sample_rate)
        {
            warn!(
                error = %e,
                tmdb_id,
                "Failed to persist show fingerprint"
            );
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
            certification: None,
            imdb_rating: None,
            imdb_votes: None,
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

    #[test]
    fn m5_settings_health_intros_and_fingerprint_helpers_roundtrip() {
        use velvet_core::intro::{SegmentKind, SegmentSource};

        let dir = std::env::temp_dir().join(format!(
            "velvet_m5_storage_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        {
            let mut store = LocalStore::load_from_dir(dir.clone());
            assert_eq!(store.seek_step_secs(), 10);
            assert!(!store.tiny_storage_mode());
            assert_eq!(store.tiny_storage_sliding_window_bytes(), None);
            assert!(store.debrid_config().is_none());

            store.settings.seek_step_secs = 15;
            store.settings.tiny_storage_mode = true;
            store.settings.debrid_provider = Some("Real-Debrid".to_string());
            store.settings.debrid_api_key = Some("rd_secret_key".to_string());
            store.save_settings();

            assert_eq!(store.seek_step_secs(), 15);
            assert!(store.tiny_storage_mode());
            assert_eq!(
                store.tiny_storage_sliding_window_bytes(),
                Some(TINY_STORAGE_SLIDING_WINDOW_BYTES)
            );
            let cfg = store.debrid_config().expect("debrid config");
            assert_eq!(cfg.provider, DebridProvider::RealDebrid);
            assert_eq!(cfg.api_key, "rd_secret_key");

            store.record_source_health("group:flux", true, Some(650.0));
            let scores = store.list_source_health_scores();
            assert!(scores.contains_key("group:flux"));

            let segs = vec![MediaSegment {
                kind: SegmentKind::Intro,
                start_ms: 12_000,
                end_ms: 92_000,
                source: SegmentSource::TheIntroDb,
            }];
            store.put_show_intros(1396, 1, 1, &segs);
            assert_eq!(store.get_show_intros(1396, 1, 1), segs);

            let fp = vec![101u32, 202, 303];
            store.put_show_fingerprint(1396, &fp, 11_025);
            let got = store.get_show_fingerprint(1396).expect("fingerprint cached");
            assert_eq!(got.fingerprint, fp);
            assert_eq!(got.sample_rate, 11_025);

            let feed = velvet_core::models::HomeFeed {
                hero: Some(sample_item()),
                featured: vec![sample_item()],
                trending_all: vec![sample_item()],
                ..Default::default()
            };
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio rt");
            store.save_home_feed_cache_async(rt.handle(), feed, "en");
            for _ in 0..30 {
                if store.load_cached_home_feed("en").is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let cached = store
                .load_cached_home_feed("en")
                .expect("home_feed_cache loaded");
            assert_eq!(cached.featured.len(), 1);
            assert_eq!(cached.featured[0].id, 693134);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}