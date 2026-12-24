use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::downloads::{
    DownloadKind, DownloadRecord, DownloadStatus, SubtitleSidecar, normalize_media_type,
};
use crate::intro::{
    MediaSegment, SegmentKind, SegmentSource, decode_fingerprint_blob, encode_fingerprint_blob,
};
use crate::models::{HarborSettings, ItemFeatures, MediaItem, SignalEvent, SignalKind, UserRating};
use crate::profiles::{
    AVATAR_PRESETS, CreateProfileInput, DEFAULT_AUDIO_LANG, DEFAULT_AVATAR_COUNT, DEFAULT_UI_LANG,
    MAX_PROFILES, MaturityLevel, PinUpdate, Profile, UpdateProfileInput, hash_pin, verify_pin,
};

pub const DEFAULT_CACHE_MAX_GB: u64 = 10;
pub const DEFAULT_SEEK_STEP_SECS: u32 = 10;
pub const ALLOWED_SEEK_STEPS: [u32; 4] = [5, 10, 15, 30];
pub const VELVET_BACKUP_VERSION: u32 = 1;
const SCHEMA_VERSION: i32 = 6;
const MAX_PRE_MIGRATION_BACKUPS: usize = 3;
const ITEM_FEATURES_TTL_SECS: i64 = 14 * 86_400;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserSettings {
    #[serde(default)]
    pub show_sources_in_detail: bool,
    #[serde(default)]
    pub preferred_quality: PreferredQuality,
    #[serde(default = "default_true")]
    pub hwdec: bool,
    #[serde(default = "default_true")]
    pub auto_play_next: bool,
    #[serde(default)]
    pub last_subtitle_lang: Option<String>,
    #[serde(default)]
    pub reduce_motion: ReduceMotionMode,
    #[serde(default)]
    pub cache_dir: Option<String>,
    #[serde(default = "default_cache_max_gb")]
    pub cache_max_gb: Option<u64>,
    #[serde(
        default = "default_seek_step_secs",
        deserialize_with = "deserialize_seek_step_secs"
    )]
    pub seek_step_secs: u32,
    #[serde(default)]
    pub debrid_provider: Option<String>,
    #[serde(default)]
    pub debrid_api_key: Option<String>,
    #[serde(default)]
    pub tiny_storage_mode: bool,
}

pub fn sanitize_seek_step_secs(secs: u32) -> u32 {
    if ALLOWED_SEEK_STEPS.contains(&secs) {
        secs
    } else {
        DEFAULT_SEEK_STEP_SECS
    }
}

fn default_true() -> bool {
    true
}

fn default_cache_max_gb() -> Option<u64> {
    Some(DEFAULT_CACHE_MAX_GB)
}

fn default_seek_step_secs() -> u32 {
    DEFAULT_SEEK_STEP_SECS
}

fn deserialize_seek_step_secs<'de, D>(deserializer: D) -> std::result::Result<u32, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = u32::deserialize(deserializer)?;
    Ok(sanitize_seek_step_secs(raw))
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
            seek_step_secs: DEFAULT_SEEK_STEP_SECS,
            debrid_provider: None,
            debrid_api_key: None,
            tiny_storage_mode: false,
        }
    }
}

impl UserSettings {
    pub fn effective_cache_max_bytes(&self) -> Option<u64> {
        self.cache_max_gb
            .filter(|&gb| gb > 0)
            .map(|gb| gb.saturating_mul(1024 * 1024 * 1024))
    }

    pub fn sanitized_seek_step_secs(&self) -> u32 {
        sanitize_seek_step_secs(self.seek_step_secs)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceHealth {
    pub key: String,
    pub successes: u64,
    pub stalls: u64,
    pub avg_ttff_ms: f64,
    pub updated_at: u64,
}

impl SourceHealth {
    /// Normalized reliability score in `[-1.0, 1.0]` combining success/stall balance and TTFF.
    pub fn score(&self) -> f64 {
        compute_source_health_score(self.successes, self.stalls, self.avg_ttff_ms)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShowFingerprint {
    pub tmdb_id: u64,
    pub fingerprint: Vec<u32>,
    pub sample_rate: u32,
    pub updated_at: u64,
}

fn compute_source_health_score(successes: u64, stalls: u64, avg_ttff_ms: f64) -> f64 {
    let total = successes + stalls;
    if total == 0 {
        return 0.0;
    }
    let raw_balance = (successes as f64 - stalls as f64) / (total as f64 + 2.0);
    let ttff_bonus = if successes > 0 && avg_ttff_ms.is_finite() && avg_ttff_ms > 0.0 {
        ((2500.0 - avg_ttff_ms) / 5000.0).clamp(-0.2, 0.2)
    } else {
        0.0
    };
    (raw_balance + ttff_bonus).clamp(-1.0, 1.0)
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupRatingEntry {
    pub media_type: String,
    pub media_id: u64,
    pub rating: UserRating,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileBackupData {
    pub profile: Profile,
    #[serde(default)]
    pub settings: UserSettings,
    #[serde(default)]
    pub watchlist: Vec<MediaItem>,
    #[serde(default)]
    pub ratings: Vec<BackupRatingEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VelvetBackup {
    pub version: u32,
    pub exported_at_unix: i64,
    #[serde(default)]
    pub harbor_settings: HarborSettings,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub profile_data: Vec<ProfileBackupData>,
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

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct VelvetStore {
    conn: Arc<Mutex<Connection>>,
    dir: PathBuf,
}

impl VelvetStore {
    pub fn open_in_dir(dir: impl AsRef<Path>) -> Result<Self> {
        let dir = dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create store dir {}", dir.display()))?;
        let db_path = dir.join("velvet.db");
        let mut conn = Connection::open(&db_path)
            .with_context(|| format!("Failed to open SQLite database {}", db_path.display()))?;

        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )
        .context("Failed to configure SQLite PRAGMAs")?;

        migrate_schema(&mut conn, Some(&dir))?;
        migrate_legacy_json_if_present(&mut conn, &dir)?;
        ensure_default_profile(&conn)?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            dir,
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()
            .context("Failed to open in-memory SQLite database")?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .context("Failed to configure in-memory SQLite PRAGMAs")?;
        migrate_schema(&mut conn, None)?;
        ensure_default_profile(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            dir: PathBuf::new(),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Runs `PRAGMA wal_checkpoint(TRUNCATE)` when `truncate == true`, or
    /// `PRAGMA wal_checkpoint(PASSIVE)` otherwise.
    pub fn checkpoint_wal(&self, truncate: bool) -> Result<()> {
        let conn = self.lock_conn();
        checkpoint_wal_conn(&conn, truncate)
    }

    fn lock_conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().expect("VelvetStore mutex poisoned")
    }

    pub fn list_profiles(&self) -> Result<Vec<Profile>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, avatar_id, accent_hex, pin_hash, maturity_level,
                    preferred_ui_lang, preferred_sub_lang, preferred_audio_lang,
                    created_at, updated_at, custom_avatar_path, avatar_bg_hex
             FROM profiles
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], map_profile_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_profile(&self, id: i64) -> Result<Option<Profile>> {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT id, name, avatar_id, accent_hex, pin_hash, maturity_level,
                    preferred_ui_lang, preferred_sub_lang, preferred_audio_lang,
                    created_at, updated_at, custom_avatar_path, avatar_bg_hex
             FROM profiles
             WHERE id = ?1",
            params![id],
            map_profile_row,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn create_profile(&self, input: CreateProfileInput) -> Result<Profile> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            bail!("Profile name cannot be empty");
        }
        let pin_hash = match input.pin.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(pin) => Some(hash_pin(pin)?),
            None => None,
        };
        let avatar_id = input.avatar_id % DEFAULT_AVATAR_COUNT;
        let accent_hex = if input.accent_hex.trim().is_empty() {
            AVATAR_PRESETS[avatar_id as usize]
                .default_accent_hex
                .to_string()
        } else {
            input.accent_hex.trim().to_string()
        };
        let ui_lang = if input.preferred_ui_lang.trim().is_empty() {
            DEFAULT_UI_LANG.to_string()
        } else {
            input.preferred_ui_lang.trim().to_string()
        };
        let audio_lang = if input.preferred_audio_lang.trim().is_empty() {
            DEFAULT_AUDIO_LANG.to_string()
        } else {
            input.preferred_audio_lang.trim().to_string()
        };
        let sub_lang = input
            .preferred_sub_lang
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let mut conn = self.lock_conn();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))?;
        if count as usize >= MAX_PROFILES {
            bail!("Maximum of {MAX_PROFILES} profiles reached");
        }

        let now = now_unix_secs() as i64;
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO profiles (
                name, avatar_id, accent_hex, pin_hash, maturity_level,
                preferred_ui_lang, preferred_sub_lang, preferred_audio_lang,
                created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                name,
                avatar_id as i64,
                accent_hex,
                pin_hash,
                input.maturity_level.as_str(),
                ui_lang,
                sub_lang,
                audio_lang,
                now,
                now
            ],
        )?;
        let id = tx.last_insert_rowid();
        let mut settings = UserSettings::default();
        if sub_lang.is_some() {
            settings.last_subtitle_lang = sub_lang.clone();
        }
        let settings_json = serde_json::to_string(&settings)?;
        tx.execute(
            "INSERT INTO profile_settings (profile_id, settings_json, updated_at)
             VALUES (?1, ?2, ?3)",
            params![id, settings_json, now],
        )?;
        tx.commit()?;

        Ok(Profile {
            id,
            name,
            avatar_id,
            accent_hex,
            has_pin: pin_hash.is_some(),
            maturity_level: input.maturity_level,
            preferred_ui_lang: ui_lang,
            preferred_sub_lang: sub_lang,
            preferred_audio_lang: audio_lang,
            custom_avatar_path: None,
            avatar_bg_hex: None,
            created_at: now as u64,
            updated_at: now as u64,
        })
    }

    pub fn update_profile(&self, id: i64, input: UpdateProfileInput) -> Result<Profile> {
        let name = input.name.trim().to_string();
        if name.is_empty() {
            bail!("Profile name cannot be empty");
        }
        let avatar_id = input.avatar_id % DEFAULT_AVATAR_COUNT;
        let accent_hex = if input.accent_hex.trim().is_empty() {
            AVATAR_PRESETS[avatar_id as usize]
                .default_accent_hex
                .to_string()
        } else {
            input.accent_hex.trim().to_string()
        };
        let ui_lang = if input.preferred_ui_lang.trim().is_empty() {
            DEFAULT_UI_LANG.to_string()
        } else {
            input.preferred_ui_lang.trim().to_string()
        };
        let audio_lang = if input.preferred_audio_lang.trim().is_empty() {
            DEFAULT_AUDIO_LANG.to_string()
        } else {
            input.preferred_audio_lang.trim().to_string()
        };
        let sub_lang = input
            .preferred_sub_lang
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let new_pin_hash_opt = match input.pin_update {
            PinUpdate::Keep => None,
            PinUpdate::Set(pin) => Some(Some(hash_pin(pin.trim())?)),
            PinUpdate::Clear => Some(None),
        };

        let conn = self.lock_conn();
        let now = now_unix_secs() as i64;
        if let Some(pin_hash) = new_pin_hash_opt {
            let changed = conn.execute(
                "UPDATE profiles
                 SET name = ?1, avatar_id = ?2, accent_hex = ?3, pin_hash = ?4,
                     maturity_level = ?5, preferred_ui_lang = ?6, preferred_sub_lang = ?7,
                     preferred_audio_lang = ?8, updated_at = ?9
                 WHERE id = ?10",
                params![
                    name,
                    avatar_id as i64,
                    accent_hex,
                    pin_hash,
                    input.maturity_level.as_str(),
                    ui_lang,
                    sub_lang,
                    audio_lang,
                    now,
                    id
                ],
            )?;
            if changed == 0 {
                bail!("Profile {id} not found");
            }
        } else {
            let changed = conn.execute(
                "UPDATE profiles
                 SET name = ?1, avatar_id = ?2, accent_hex = ?3,
                     maturity_level = ?4, preferred_ui_lang = ?5, preferred_sub_lang = ?6,
                     preferred_audio_lang = ?7, updated_at = ?8
                 WHERE id = ?9",
                params![
                    name,
                    avatar_id as i64,
                    accent_hex,
                    input.maturity_level.as_str(),
                    ui_lang,
                    sub_lang,
                    audio_lang,
                    now,
                    id
                ],
            )?;
            if changed == 0 {
                bail!("Profile {id} not found");
            }
        }

        drop(conn);
        self.get_profile(id)?
            .ok_or_else(|| anyhow::anyhow!("Profile {id} not found after update"))
    }

    pub fn update_profile_avatar(
        &self,
        profile_id: i64,
        avatar_id: u8,
        custom_avatar_path: Option<&str>,
        avatar_bg_hex: Option<&str>,
    ) -> Result<()> {
        let avatar_id = avatar_id % DEFAULT_AVATAR_COUNT;
        let custom_path = custom_avatar_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let bg_hex = avatar_bg_hex
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let now = now_unix_secs() as i64;
        let conn = self.lock_conn();
        let changed = conn.execute(
            "UPDATE profiles
             SET avatar_id = ?1, custom_avatar_path = ?2, avatar_bg_hex = ?3, updated_at = ?4
             WHERE id = ?5",
            params![avatar_id as i64, custom_path, bg_hex, now, profile_id],
        )?;
        if changed == 0 {
            bail!("Profile {profile_id} not found");
        }
        Ok(())
    }

    pub fn delete_profile(&self, id: i64) -> Result<()> {
        let mut conn = self.lock_conn();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))?;
        if count <= 1 {
            bail!("Cannot delete the last remaining profile");
        }
        let tx = conn.transaction()?;
        let changed = tx.execute("DELETE FROM profiles WHERE id = ?1", params![id])?;
        if changed == 0 {
            bail!("Profile {id} not found");
        }
        let active: Option<String> = tx
            .query_row(
                "SELECT value FROM app_state WHERE key = 'active_profile_id'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if active.and_then(|s| s.parse::<i64>().ok()) == Some(id) {
            tx.execute(
                "DELETE FROM app_state WHERE key = 'active_profile_id'",
                [],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('stay_signed_in', '0')",
                [],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn verify_profile_pin(&self, id: i64, pin: &str) -> Result<bool> {
        let conn = self.lock_conn();
        let hash: Option<Option<String>> = conn
            .query_row(
                "SELECT pin_hash FROM profiles WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        match hash {
            None => bail!("Profile {id} not found"),
            Some(None) => Ok(true),
            Some(Some(phc)) => Ok(verify_pin(pin.trim(), &phc)),
        }
    }

    pub fn active_profile_id(&self) -> Result<Option<i64>> {
        let conn = self.lock_conn();
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'active_profile_id'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(val.and_then(|s| s.parse::<i64>().ok()))
    }

    pub fn set_active_profile_id(&self, id: Option<i64>) -> Result<()> {
        let conn = self.lock_conn();
        match id {
            Some(pid) => {
                conn.execute(
                    "INSERT OR REPLACE INTO app_state (key, value) VALUES ('active_profile_id', ?1)",
                    params![pid.to_string()],
                )?;
            }
            None => {
                conn.execute(
                    "DELETE FROM app_state WHERE key = 'active_profile_id'",
                    [],
                )?;
            }
        }
        Ok(())
    }

    pub fn stay_signed_in(&self) -> Result<bool> {
        let conn = self.lock_conn();
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'stay_signed_in'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(matches!(val.as_deref(), Some("1" | "true")))
    }

    pub fn set_stay_signed_in(&self, enabled: bool) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('stay_signed_in', ?1)",
            params![if enabled { "1" } else { "0" }],
        )?;
        Ok(())
    }

    pub fn get_settings(&self, profile_id: i64) -> Result<UserSettings> {
        let conn = self.lock_conn();
        let raw: Option<String> = conn
            .query_row(
                "SELECT settings_json FROM profile_settings WHERE profile_id = ?1",
                params![profile_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw
            .and_then(|s| serde_json::from_str::<UserSettings>(&s).ok())
            .unwrap_or_default())
    }

    pub fn save_settings(&self, profile_id: i64, settings: &UserSettings) -> Result<()> {
        let mut normalized = settings.clone();
        normalized.seek_step_secs = sanitize_seek_step_secs(normalized.seek_step_secs);
        let conn = self.lock_conn();
        let json = serde_json::to_string(&normalized)?;
        let now = now_unix_secs() as i64;
        conn.execute(
            "INSERT OR REPLACE INTO profile_settings (profile_id, settings_json, updated_at)
             VALUES (?1, ?2, ?3)",
            params![profile_id, json, now],
        )?;
        Ok(())
    }

    pub fn load_harbor_settings(&self) -> Result<HarborSettings> {
        let conn = self.lock_conn();
        let raw: Option<String> = conn
            .query_row(
                "SELECT settings_json FROM harbor_settings WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw
            .and_then(|s| serde_json::from_str::<HarborSettings>(&s).ok())
            .unwrap_or_default()
            .sanitized())
    }

    pub fn save_harbor_settings(&self, s: &HarborSettings) -> Result<()> {
        let normalized = s.sanitized();
        let json = serde_json::to_string(&normalized)?;
        let now = now_unix_secs() as i64;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO harbor_settings (id, settings_json, updated_at)
             VALUES (1, ?1, ?2)",
            params![json, now],
        )?;
        Ok(())
    }

    /// One-time migration/seed adding Velvet's built-in HTTP/CDN backends (`v1`), native
    /// `native://` CDN routes (`v2`), and removing retired dead native routes (`v3`)
    /// while preserving user edits, order, and deletions.
    pub fn ensure_builtin_http_backends(&self, harbor: &mut HarborSettings) -> Result<bool> {
        const KEY_V1: &str = "builtin_http_backends_v1";
        const KEY_V2: &str = "builtin_http_backends_v2";
        const KEY_V3: &str = "builtin_http_backends_v3";
        let (v1_seeded, v2_seeded, v3_pruned): (bool, bool, bool) = {
            let conn = self.lock_conn();
            let v1 = conn
                .query_row("SELECT value FROM app_state WHERE key = ?1", [KEY_V1], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .as_deref()
                == Some("1");
            let v2 = conn
                .query_row("SELECT value FROM app_state WHERE key = ?1", [KEY_V2], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .as_deref()
                == Some("1");
            let v3 = conn
                .query_row("SELECT value FROM app_state WHERE key = ?1", [KEY_V3], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .as_deref()
                == Some("1");
            (v1, v2, v3)
        };
        if v1_seeded && v2_seeded && v3_pruned {
            return Ok(false);
        }

        let added = if !v1_seeded {
            let n = crate::http_addon::merge_builtin_http_backends(&mut harbor.http_backends);
            if n > 0 {
                harbor.http_streams_enabled = true;
            }
            n
        } else if !v2_seeded {
            crate::http_addon::merge_builtin_native_backends(&mut harbor.http_backends)
        } else {
            0
        };

        let mut pruned = 0usize;
        if !v3_pruned {
            let before = harbor.http_backends.len();
            harbor.http_backends.retain(|b| {
                let id_removed = crate::native_cdn::REMOVED_NATIVE_BACKEND_IDS
                    .iter()
                    .any(|rid| b.id.eq_ignore_ascii_case(rid));
                let url_low = b.url.trim().trim_end_matches('/').to_ascii_lowercase();
                let url_removed = crate::native_cdn::REMOVED_NATIVE_ROUTE_SLUGS
                    .iter()
                    .any(|slug| url_low == format!("native://{slug}"));
                !id_removed && !url_removed
            });
            pruned = before.saturating_sub(harbor.http_backends.len());
        }

        self.save_harbor_settings(harbor)?;
        let conn = self.lock_conn();
        if !v1_seeded {
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, '1')",
                [KEY_V1],
            )?;
        }
        if !v2_seeded {
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, '1')",
                [KEY_V2],
            )?;
        }
        if !v3_pruned {
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, '1')",
                [KEY_V3],
            )?;
        }
        Ok(added > 0 || pruned > 0)
    }

    pub fn export_backup_json(&self) -> Result<String> {
        let harbor_settings = self.load_harbor_settings()?;
        let profiles = self.list_profiles()?;
        let mut profile_data = Vec::with_capacity(profiles.len());
        for profile in &profiles {
            let settings = self.get_settings(profile.id)?;
            let watchlist = self.get_watchlist(profile.id)?;
            let ratings_map = self.list_ratings(profile.id)?;
            let mut ratings: Vec<BackupRatingEntry> = ratings_map
                .into_iter()
                .map(|((media_type, media_id), rating)| BackupRatingEntry {
                    media_type,
                    media_id,
                    rating,
                })
                .collect();
            ratings.sort_by(|a, b| {
                a.media_type
                    .cmp(&b.media_type)
                    .then_with(|| a.media_id.cmp(&b.media_id))
            });
            profile_data.push(ProfileBackupData {
                profile: profile.clone(),
                settings,
                watchlist,
                ratings,
            });
        }
        let backup = VelvetBackup {
            version: VELVET_BACKUP_VERSION,
            exported_at_unix: now_unix_secs() as i64,
            harbor_settings,
            profiles,
            profile_data,
        };
        serde_json::to_string_pretty(&backup).context("Failed to serialize VelvetBackup JSON")
    }

    pub fn import_backup_json(&self, json: &str) -> Result<usize> {
        let backup: VelvetBackup =
            serde_json::from_str(json).context("Invalid .velvet-backup JSON")?;
        if backup.version == 0 || backup.version > VELVET_BACKUP_VERSION {
            bail!(
                "Unsupported Velvet backup version {} (supported: 1..={})",
                backup.version,
                VELVET_BACKUP_VERSION
            );
        }

        let now = now_unix_secs() as i64;
        let harbor_json = serde_json::to_string(&backup.harbor_settings.sanitized())?;
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;

        tx.execute(
            "INSERT OR REPLACE INTO harbor_settings (id, settings_json, updated_at)
             VALUES (1, ?1, ?2)",
            params![harbor_json, now],
        )?;

        let mut imported_count = 0usize;
        let mut name_to_id: HashMap<String, i64> = HashMap::new();
        {
            let mut stmt = tx.prepare("SELECT id, name FROM profiles")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (id, name) = row?;
                name_to_id.insert(name.to_ascii_lowercase(), id);
            }
        }

        // Collect all unique profiles from `profiles` and `profile_data`
        let mut all_profiles: Vec<Profile> = backup.profiles.clone();
        for pdata in &backup.profile_data {
            if !all_profiles
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&pdata.profile.name))
            {
                all_profiles.push(pdata.profile.clone());
            }
        }

        let mut current_profile_count = name_to_id.len();
        for prof in &all_profiles {
            let trimmed_name = prof.name.trim();
            if trimmed_name.is_empty() {
                continue;
            }
            let key = trimmed_name.to_ascii_lowercase();
            let avatar_id = prof.avatar_id % DEFAULT_AVATAR_COUNT;
            let accent_hex = if prof.accent_hex.trim().is_empty() {
                AVATAR_PRESETS[avatar_id as usize]
                    .default_accent_hex
                    .to_string()
            } else {
                prof.accent_hex.trim().to_string()
            };
            let ui_lang = if prof.preferred_ui_lang.trim().is_empty() {
                DEFAULT_UI_LANG.to_string()
            } else {
                prof.preferred_ui_lang.trim().to_string()
            };
            let audio_lang = if prof.preferred_audio_lang.trim().is_empty() {
                DEFAULT_AUDIO_LANG.to_string()
            } else {
                prof.preferred_audio_lang.trim().to_string()
            };
            let sub_lang = prof
                .preferred_sub_lang
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let custom_avatar = prof
                .custom_avatar_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let bg_hex = prof
                .avatar_bg_hex
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);

            if let Some(&existing_id) = name_to_id.get(&key) {
                tx.execute(
                    "UPDATE profiles
                     SET avatar_id = ?1, accent_hex = ?2, maturity_level = ?3,
                         preferred_ui_lang = ?4, preferred_sub_lang = ?5,
                         preferred_audio_lang = ?6, custom_avatar_path = ?7,
                         avatar_bg_hex = ?8, updated_at = ?9
                     WHERE id = ?10",
                    params![
                        avatar_id as i64,
                        accent_hex,
                        prof.maturity_level.as_str(),
                        ui_lang,
                        sub_lang,
                        audio_lang,
                        custom_avatar,
                        bg_hex,
                        now,
                        existing_id
                    ],
                )?;
                imported_count += 1;
            } else if current_profile_count < MAX_PROFILES {
                tx.execute(
                    "INSERT INTO profiles (
                        name, avatar_id, accent_hex, pin_hash, maturity_level,
                        preferred_ui_lang, preferred_sub_lang, preferred_audio_lang,
                        created_at, updated_at, custom_avatar_path, avatar_bg_hex
                     ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        trimmed_name,
                        avatar_id as i64,
                        accent_hex,
                        prof.maturity_level.as_str(),
                        ui_lang,
                        sub_lang,
                        audio_lang,
                        now,
                        now,
                        custom_avatar,
                        bg_hex
                    ],
                )?;
                let new_id = tx.last_insert_rowid();
                let default_settings_json = serde_json::to_string(&UserSettings::default())?;
                tx.execute(
                    "INSERT OR IGNORE INTO profile_settings (profile_id, settings_json, updated_at)
                     VALUES (?1, ?2, ?3)",
                    params![new_id, default_settings_json, now],
                )?;
                name_to_id.insert(key, new_id);
                current_profile_count += 1;
                imported_count += 1;
            }
        }

        // Restore per-profile settings, watchlist, and ratings non-destructively
        for pdata in &backup.profile_data {
            let key = pdata.profile.name.trim().to_ascii_lowercase();
            let Some(&target_pid) = name_to_id.get(&key) else {
                continue;
            };
            let mut normalized_settings = pdata.settings.clone();
            normalized_settings.seek_step_secs =
                sanitize_seek_step_secs(normalized_settings.seek_step_secs);
            let settings_json = serde_json::to_string(&normalized_settings)?;
            tx.execute(
                "INSERT OR REPLACE INTO profile_settings (profile_id, settings_json, updated_at)
                 VALUES (?1, ?2, ?3)",
                params![target_pid, settings_json, now],
            )?;

            let total_wl = pdata.watchlist.len() as i64;
            for (idx, item) in pdata.watchlist.iter().enumerate() {
                let item_json = serde_json::to_string(item)?;
                let added_at = now.saturating_sub(idx as i64).max(total_wl - idx as i64);
                tx.execute(
                    "INSERT OR REPLACE INTO watchlist (profile_id, media_type, media_id, item_json, added_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![target_pid, item.media_type, item.id as i64, item_json, added_at],
                )?;
                imported_count += 1;
            }

            for entry in &pdata.ratings {
                tx.execute(
                    "INSERT OR REPLACE INTO profile_ratings (
                        profile_id, media_type, media_id, rating, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        target_pid,
                        entry.media_type,
                        entry.media_id as i64,
                        entry.rating.as_str(),
                        now
                    ],
                )?;
                imported_count += 1;
            }
        }

        tx.commit()?;
        Ok(imported_count)
    }

    pub fn get_history(&self, profile_id: i64) -> Result<Vec<HistoryEntry>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT item_json, season, episode, position_secs, duration_secs, updated_at
             FROM watch_history
             WHERE profile_id = ?1
             ORDER BY updated_at DESC
             LIMIT 24",
        )?;
        let rows = stmt.query_map(params![profile_id], |r| {
            let item_json: String = r.get(0)?;
            let season: Option<u32> = r.get(1)?;
            let episode: Option<u32> = r.get(2)?;
            let position_secs: f64 = r.get(3)?;
            let duration_secs: f64 = r.get(4)?;
            let updated_at: i64 = r.get(5)?;
            Ok((
                item_json,
                season,
                episode,
                position_secs,
                duration_secs,
                updated_at.max(0) as u64,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (item_json, season, episode, position_secs, duration_secs, updated_at) = row?;
            if let Ok(item) = serde_json::from_str::<MediaItem>(&item_json) {
                out.push(HistoryEntry {
                    item,
                    season,
                    episode,
                    position_secs,
                    duration_secs,
                    updated_at,
                });
            }
        }
        Ok(out)
    }

    /// Returns the most recently updated TV episode progress row for `tmdb_id` in `watch_history`
    /// (`ORDER BY updated_at DESC LIMIT 1`), enabling TV detail resume to jump straight to the
    /// user's latest watched episode (or advance to the next episode if `>= 90%` watched).
    pub fn latest_show_progress(
        &self,
        profile_id: i64,
        tmdb_id: u64,
    ) -> Result<Option<HistoryEntry>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT item_json, season, episode, position_secs, duration_secs, updated_at
             FROM watch_history
             WHERE profile_id = ?1 AND media_type = 'tv' AND media_id = ?2
             ORDER BY updated_at DESC
             LIMIT 1",
        )?;
        let row = stmt
            .query_row(params![profile_id, tmdb_id as i64], |r| {
                let item_json: String = r.get(0)?;
                let season: Option<u32> = r.get(1)?;
                let episode: Option<u32> = r.get(2)?;
                let position_secs: f64 = r.get(3)?;
                let duration_secs: f64 = r.get(4)?;
                let updated_at: i64 = r.get(5)?;
                Ok((
                    item_json,
                    season,
                    episode,
                    position_secs,
                    duration_secs,
                    updated_at.max(0) as u64,
                ))
            })
            .optional()?;
        let Some((item_json, season, episode, position_secs, duration_secs, updated_at)) = row
        else {
            return Ok(None);
        };
        let item = serde_json::from_str::<MediaItem>(&item_json)?;
        Ok(Some(HistoryEntry {
            item,
            season,
            episode,
            position_secs,
            duration_secs,
            updated_at,
        }))
    }

    pub fn clear_history(&self, profile_id: i64) -> Result<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM watch_history WHERE profile_id = ?1",
            params![profile_id],
        )?;
        tx.execute(
            "DELETE FROM resume_points WHERE profile_id = ?1",
            params![profile_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_history_item(
        &self,
        profile_id: i64,
        media_type: &str,
        media_id: u64,
    ) -> Result<()> {
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM watch_history
             WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
            params![profile_id, media_type, media_id as i64],
        )?;
        let exact_key = format!("{media_type}:{media_id}");
        let episode_prefix = format!("{media_type}:{media_id}:%");
        tx.execute(
            "DELETE FROM resume_points
             WHERE profile_id = ?1 AND (resume_key = ?2 OR resume_key LIKE ?3)",
            params![profile_id, exact_key, episode_prefix],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_watchlist(&self, profile_id: i64) -> Result<Vec<MediaItem>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT item_json FROM watchlist
             WHERE profile_id = ?1
             ORDER BY added_at DESC, rowid DESC",
        )?;
        let rows = stmt.query_map(params![profile_id], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            if let Ok(item) = serde_json::from_str::<MediaItem>(&row?) {
                out.push(item);
            }
        }
        Ok(out)
    }

    pub fn toggle_watchlist(&self, profile_id: i64, item: &MediaItem) -> Result<bool> {
        let conn = self.lock_conn();
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM watchlist WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
                params![profile_id, item.media_type, item.id as i64],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            conn.execute(
                "DELETE FROM watchlist WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
                params![profile_id, item.media_type, item.id as i64],
            )?;
            Ok(false)
        } else {
            let json = serde_json::to_string(item)?;
            let now = now_unix_secs() as i64;
            conn.execute(
                "INSERT OR REPLACE INTO watchlist (profile_id, media_type, media_id, item_json, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![profile_id, item.media_type, item.id as i64, json, now],
            )?;
            Ok(true)
        }
    }

    pub fn clear_watchlist(&self, profile_id: i64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM watchlist WHERE profile_id = ?1",
            params![profile_id],
        )?;
        Ok(())
    }

    pub fn get_resume_map(&self, profile_id: i64) -> Result<HashMap<String, (f64, f64)>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT resume_key, position_secs, duration_secs
             FROM resume_points
             WHERE profile_id = ?1",
        )?;
        let rows = stmt.query_map(params![profile_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, f64>(1)?, r.get::<_, f64>(2)?),
            ))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (k, v) = row?;
            out.insert(k, v);
        }
        Ok(out)
    }

    pub fn record_watch(
        &self,
        profile_id: i64,
        item: &MediaItem,
        season: Option<u32>,
        episode: Option<u32>,
        position_secs: f64,
        duration_secs: f64,
    ) -> Result<()> {
        let key = resume_key(&item.media_type, item.id, season, episode);
        let item_json = serde_json::to_string(item)?;
        let now = now_unix_secs() as i64;

        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;

        let prev_hist_dur: f64 = tx
            .query_row(
                "SELECT duration_secs FROM watch_history
                 WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
                params![profile_id, item.media_type, item.id as i64],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0.0);

        let prev_resume_dur: f64 = tx
            .query_row(
                "SELECT duration_secs FROM resume_points
                 WHERE profile_id = ?1 AND resume_key = ?2",
                params![profile_id, key],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0.0);

        let eff_duration = if duration_secs > 0.0 {
            duration_secs
        } else if prev_resume_dur > 0.0 {
            prev_resume_dur
        } else {
            prev_hist_dur
        };

        if eff_duration > 60.0 && position_secs / eff_duration >= 0.93 {
            tx.execute(
                "DELETE FROM resume_points WHERE profile_id = ?1 AND resume_key = ?2",
                params![profile_id, key],
            )?;
        } else if position_secs > 1.0 {
            tx.execute(
                "INSERT OR REPLACE INTO resume_points (profile_id, resume_key, position_secs, duration_secs, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![profile_id, key, position_secs, eff_duration, now],
            )?;
        }

        tx.execute(
            "INSERT OR REPLACE INTO watch_history (
                profile_id, media_type, media_id, item_json, season, episode,
                position_secs, duration_secs, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                profile_id,
                item.media_type,
                item.id as i64,
                item_json,
                season,
                episode,
                position_secs,
                eff_duration,
                now
            ],
        )?;

        tx.execute(
            "DELETE FROM watch_history
             WHERE profile_id = ?1
               AND rowid NOT IN (
                   SELECT rowid FROM watch_history
                   WHERE profile_id = ?1
                   ORDER BY updated_at DESC
                   LIMIT 24
               )",
            params![profile_id],
        )?;

        tx.commit()?;
        Ok(())
    }

    pub fn get_title_audio_lang(
        &self,
        profile_id: i64,
        media_type: &str,
        media_id: u64,
    ) -> Result<Option<String>> {
        let conn = self.lock_conn();
        conn.query_row(
            "SELECT audio_lang FROM title_audio_prefs
             WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
            params![profile_id, media_type, media_id as i64],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_title_audio_lang(
        &self,
        profile_id: i64,
        media_type: &str,
        media_id: u64,
        audio_lang: &str,
    ) -> Result<()> {
        let conn = self.lock_conn();
        let now = now_unix_secs() as i64;
        conn.execute(
            "INSERT OR REPLACE INTO title_audio_prefs (profile_id, media_type, media_id, audio_lang, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![profile_id, media_type, media_id as i64, audio_lang, now],
        )?;
        Ok(())
    }

    /// Returns `Ok(None)` on cache miss, `Ok(Some(None))` if cached as unknown,
    /// or `Ok(Some(Some(cert)))` if cached with a known certification.
    pub fn get_cached_certification(
        &self,
        media_type: &str,
        media_id: u64,
    ) -> Result<Option<Option<String>>> {
        let conn = self.lock_conn();
        let row: Option<(Option<String>, i64)> = conn
            .query_row(
                "SELECT certification, fetched_at FROM certification_cache
                 WHERE media_type = ?1 AND media_id = ?2",
                params![media_type, media_id as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((cert, fetched_at)) = row else {
            return Ok(None);
        };
        // 30-day TTL for known certifications, 3-day TTL for unknown
        let ttl = if cert.is_some() { 30 * 86_400 } else { 3 * 86_400 };
        let now = now_unix_secs() as i64;
        if now.saturating_sub(fetched_at) > ttl {
            return Ok(None);
        }
        Ok(Some(cert))
    }

    pub fn put_cached_certification(
        &self,
        media_type: &str,
        media_id: u64,
        cert: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        let now = now_unix_secs() as i64;
        conn.execute(
            "INSERT OR REPLACE INTO certification_cache (media_type, media_id, certification, fetched_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![media_type, media_id as i64, cert, now],
        )?;
        Ok(())
    }

    pub fn record_signal(
        &self,
        profile_id: i64,
        media_type: &str,
        media_id: u64,
        kind: SignalKind,
        item: Option<&MediaItem>,
    ) -> Result<()> {
        self.record_signal_at(
            profile_id,
            media_type,
            media_id,
            kind,
            item,
            now_unix_secs(),
        )
    }

    pub fn record_signal_at(
        &self,
        profile_id: i64,
        media_type: &str,
        media_id: u64,
        kind: SignalKind,
        item: Option<&MediaItem>,
        created_at: u64,
    ) -> Result<()> {
        let item_json = item.map(serde_json::to_string).transpose()?;
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO signal_events (
                profile_id, media_type, media_id, signal_kind, weight, item_json, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                profile_id,
                media_type,
                media_id as i64,
                kind.as_str(),
                kind.default_weight(),
                item_json,
                created_at as i64
            ],
        )?;
        if kind == SignalKind::NotInterested {
            tx.execute(
                "INSERT OR REPLACE INTO hidden_items (profile_id, media_type, media_id, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![profile_id, media_type, media_id as i64, created_at as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_signals(&self, profile_id: i64, limit: usize) -> Result<Vec<SignalEvent>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT id, profile_id, media_type, media_id, signal_kind, weight, item_json, created_at
             FROM signal_events
             WHERE profile_id = ?1
             ORDER BY created_at DESC, id DESC
             LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![profile_id, limit as i64], |r| {
            let id: i64 = r.get(0)?;
            let pid: i64 = r.get(1)?;
            let media_type: String = r.get(2)?;
            let media_id: i64 = r.get(3)?;
            let kind_str: String = r.get(4)?;
            let weight: f64 = r.get(5)?;
            let item_json: Option<String> = r.get(6)?;
            let created_at: i64 = r.get(7)?;
            Ok((
                id,
                pid,
                media_type,
                media_id,
                kind_str,
                weight,
                item_json,
                created_at,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, pid, media_type, media_id, kind_str, weight, item_json, created_at) = row?;
            let Some(kind) = SignalKind::from_db_str(&kind_str) else {
                warn!("Skipping unknown signal_kind '{kind_str}' in signal_events id={id}");
                continue;
            };
            let item = match item_json {
                Some(raw) => match serde_json::from_str::<MediaItem>(&raw) {
                    Ok(parsed) => Some(parsed),
                    Err(e) => {
                        warn!("Invalid item_json in signal_events id={id}: {e}");
                        None
                    }
                },
                None => None,
            };
            out.push(SignalEvent {
                id,
                profile_id: pid,
                media_type,
                media_id: media_id.max(0) as u64,
                kind,
                weight,
                item,
                created_at: created_at.max(0) as u64,
            });
        }
        Ok(out)
    }

    pub fn get_rating(
        &self,
        profile_id: i64,
        media_type: &str,
        media_id: u64,
    ) -> Result<Option<UserRating>> {
        let conn = self.lock_conn();
        let raw: Option<String> = conn
            .query_row(
                "SELECT rating FROM profile_ratings
                 WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
                params![profile_id, media_type, media_id as i64],
                |r| r.get(0),
            )
            .optional()?;
        Ok(raw.and_then(|s| UserRating::from_db_str(&s)))
    }

    pub fn list_ratings(&self, profile_id: i64) -> Result<HashMap<(String, u64), UserRating>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT media_type, media_id, rating
             FROM profile_ratings
             WHERE profile_id = ?1",
        )?;
        let rows = stmt.query_map(params![profile_id], |r| {
            let media_type: String = r.get(0)?;
            let media_id: i64 = r.get(1)?;
            let rating_str: String = r.get(2)?;
            Ok((media_type, media_id, rating_str))
        })?;
        let mut out = HashMap::new();
        for row in rows {
            let (media_type, media_id, rating_str) = row?;
            if let Some(rating) = UserRating::from_db_str(&rating_str) {
                out.insert((media_type, media_id.max(0) as u64), rating);
            }
        }
        Ok(out)
    }

    pub fn set_rating(
        &self,
        profile_id: i64,
        item: &MediaItem,
        rating: Option<UserRating>,
    ) -> Result<()> {
        let mut conn = self.lock_conn();
        let now = now_unix_secs() as i64;
        let tx = conn.transaction()?;
        match rating {
            Some(r) => {
                tx.execute(
                    "INSERT OR REPLACE INTO profile_ratings (
                        profile_id, media_type, media_id, rating, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![profile_id, item.media_type, item.id as i64, r.as_str(), now],
                )?;
                let kind = match r {
                    UserRating::NotForMe => SignalKind::NotForMe,
                    UserRating::Like => SignalKind::Like,
                    UserRating::Love => SignalKind::Love,
                };
                let item_json = serde_json::to_string(item)?;
                tx.execute(
                    "INSERT INTO signal_events (
                        profile_id, media_type, media_id, signal_kind, weight, item_json, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        profile_id,
                        item.media_type,
                        item.id as i64,
                        kind.as_str(),
                        kind.default_weight(),
                        item_json,
                        now
                    ],
                )?;
            }
            None => {
                tx.execute(
                    "DELETE FROM profile_ratings
                     WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
                    params![profile_id, item.media_type, item.id as i64],
                )?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn hide_item(&self, profile_id: i64, item: &MediaItem) -> Result<()> {
        self.record_signal(
            profile_id,
            &item.media_type,
            item.id,
            SignalKind::NotInterested,
            Some(item),
        )
    }

    pub fn unhide_item(&self, profile_id: i64, media_type: &str, media_id: u64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "DELETE FROM hidden_items
             WHERE profile_id = ?1 AND media_type = ?2 AND media_id = ?3",
            params![profile_id, media_type, media_id as i64],
        )?;
        Ok(())
    }

    pub fn list_hidden_keys(&self, profile_id: i64) -> Result<HashSet<(String, u64)>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT media_type, media_id
             FROM hidden_items
             WHERE profile_id = ?1",
        )?;
        let rows = stmt.query_map(params![profile_id], |r| {
            let media_type: String = r.get(0)?;
            let media_id: i64 = r.get(1)?;
            Ok((media_type, media_id))
        })?;
        let mut out = HashSet::new();
        for row in rows {
            let (media_type, media_id) = row?;
            out.insert((media_type, media_id.max(0) as u64));
        }
        Ok(out)
    }

    pub fn get_cached_item_features(
        &self,
        media_type: &str,
        media_id: u64,
    ) -> Result<Option<ItemFeatures>> {
        let conn = self.lock_conn();
        let row: Option<(String, i64)> = conn
            .query_row(
                "SELECT features_json, fetched_at FROM item_features
                 WHERE media_type = ?1 AND media_id = ?2",
                params![media_type, media_id as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((features_json, fetched_at)) = row else {
            return Ok(None);
        };
        let now = now_unix_secs() as i64;
        if now.saturating_sub(fetched_at) > ITEM_FEATURES_TTL_SECS {
            return Ok(None);
        }
        match serde_json::from_str::<ItemFeatures>(&features_json) {
            Ok(parsed) => Ok(Some(parsed)),
            Err(e) => {
                warn!("Invalid features_json in item_features ({media_type}:{media_id}): {e}");
                Ok(None)
            }
        }
    }

    pub fn put_cached_item_features(&self, features: &ItemFeatures) -> Result<()> {
        let conn = self.lock_conn();
        let json = serde_json::to_string(features)?;
        let now = now_unix_secs() as i64;
        conn.execute(
            "INSERT OR REPLACE INTO item_features (media_type, media_id, features_json, fetched_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![features.media_type, features.media_id as i64, json, now],
        )?;
        Ok(())
    }

    pub fn is_onboarding_completed(&self, profile_id: i64) -> Result<bool> {
        let conn = self.lock_conn();
        let key = format!("onboarding_done:{profile_id}");
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(val.as_deref() == Some("1"))
    }

    pub fn set_onboarding_completed(&self, profile_id: i64, completed: bool) -> Result<()> {
        let conn = self.lock_conn();
        let key = format!("onboarding_done:{profile_id}");
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES (?1, ?2)",
            params![key, if completed { "1" } else { "0" }],
        )?;
        Ok(())
    }

    pub fn get_imdb_rating(&self, tconst: &str) -> Result<Option<(f64, u64)>> {
        let conn = self.lock_conn();
        let row: Option<(f64, i64)> = conn
            .query_row(
                "SELECT rating, votes FROM imdb_ratings WHERE tconst = ?1",
                params![tconst],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.map(|(rating, votes)| (rating, votes.max(0) as u64)))
    }

    pub fn batch_upsert_imdb_ratings(&self, rows: &[(&str, f64, u64)]) -> Result<usize> {
        if rows.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let mut count = 0usize;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO imdb_ratings (tconst, rating, votes) VALUES (?1, ?2, ?3)",
            )?;
            for &(tconst, rating, votes) in rows {
                stmt.execute(params![tconst, rating, votes as i64])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn imdb_ratings_count(&self) -> Result<u64> {
        let conn = self.lock_conn();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM imdb_ratings", [], |r| r.get(0))?;
        Ok(count.max(0) as u64)
    }

    pub fn imdb_sync_needed(&self, now_unix_secs: u64, ttl_secs: u64) -> Result<bool> {
        let conn = self.lock_conn();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM imdb_ratings", [], |r| r.get(0))?;
        if count <= 0 {
            return Ok(true);
        }
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM app_state WHERE key = 'imdb_ratings_synced_at'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let Some(ts) = val.and_then(|s| s.parse::<u64>().ok()) else {
            return Ok(true);
        };
        Ok(now_unix_secs.saturating_sub(ts) >= ttl_secs)
    }

    pub fn mark_imdb_synced(&self, now_unix_secs: u64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO app_state (key, value) VALUES ('imdb_ratings_synced_at', ?1)",
            params![now_unix_secs.to_string()],
        )?;
        Ok(())
    }

    pub fn record_source_health(
        &self,
        key: &str,
        success: bool,
        ttff_ms: Option<f64>,
    ) -> Result<()> {
        let key = key.trim();
        if key.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let existing: Option<(i64, i64, f64)> = tx
            .query_row(
                "SELECT successes, stalls, avg_ttff_ms FROM source_health WHERE key = ?1",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let (old_succ, old_stalls, old_avg) = existing.unwrap_or((0, 0, 0.0));
        let old_succ = old_succ.max(0) as u64;
        let old_stalls = old_stalls.max(0) as u64;
        let valid_ttff = ttff_ms.filter(|v| v.is_finite() && *v >= 0.0);

        let (new_succ, new_stalls, new_avg) = if success {
            let ns = old_succ + 1;
            let avg = match valid_ttff {
                Some(ms) if old_succ == 0 || old_avg <= 0.0 => ms,
                Some(ms) => ((old_avg * old_succ as f64) + ms) / (ns as f64),
                None => old_avg,
            };
            (ns, old_stalls, avg)
        } else {
            let avg = match valid_ttff {
                Some(ms) if old_avg <= 0.0 => ms,
                _ => old_avg,
            };
            (old_succ, old_stalls + 1, avg)
        };

        let now = now_unix_secs() as i64;
        tx.execute(
            "INSERT OR REPLACE INTO source_health (key, successes, stalls, avg_ttff_ms, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![key, new_succ as i64, new_stalls as i64, new_avg, now],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_source_health(&self) -> Result<Vec<SourceHealth>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT key, successes, stalls, avg_ttff_ms, updated_at
             FROM source_health
             ORDER BY updated_at DESC, key ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let successes: i64 = r.get(1)?;
                let stalls: i64 = r.get(2)?;
                let updated_at: i64 = r.get(4)?;
                Ok(SourceHealth {
                    key: r.get(0)?,
                    successes: successes.max(0) as u64,
                    stalls: stalls.max(0) as u64,
                    avg_ttff_ms: r.get(3)?,
                    updated_at: updated_at.max(0) as u64,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_source_health_scores(&self) -> Result<HashMap<String, f64>> {
        let entries = self.list_source_health()?;
        Ok(entries
            .into_iter()
            .map(|entry| {
                let score = entry.score();
                (entry.key, score)
            })
            .collect())
    }

    pub fn get_show_intros(
        &self,
        tmdb_id: u64,
        season: u32,
        episode: u32,
    ) -> Result<Vec<MediaSegment>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT kind, start_ms, end_ms, source
             FROM show_intros
             WHERE tmdb_id = ?1 AND season = ?2 AND episode = ?3
             ORDER BY start_ms ASC",
        )?;
        let rows = stmt
            .query_map(
                params![tmdb_id as i64, i64::from(season), i64::from(episode)],
                |r| {
                    let kind_raw: String = r.get(0)?;
                    let start_ms: i64 = r.get(1)?;
                    let end_ms: i64 = r.get(2)?;
                    let source_raw: String = r.get(3)?;
                    Ok((kind_raw, start_ms, end_ms, source_raw))
                },
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(rows
            .into_iter()
            .filter_map(|(kind_raw, start_ms, end_ms, source_raw)| {
                let kind = SegmentKind::from_db_str(&kind_raw)?;
                Some(MediaSegment {
                    kind,
                    start_ms: start_ms.max(0) as u64,
                    end_ms: end_ms.max(0) as u64,
                    source: SegmentSource::from_db_str(&source_raw),
                })
            })
            .collect())
    }

    pub fn put_show_intros(
        &self,
        tmdb_id: u64,
        season: u32,
        episode: u32,
        segments: &[MediaSegment],
    ) -> Result<()> {
        if segments.is_empty() {
            return Ok(());
        }
        let mut conn = self.lock_conn();
        let tx = conn.transaction()?;
        let now = now_unix_secs() as i64;
        let mut seen_kinds = HashSet::new();
        {
            let mut stmt = tx.prepare_cached(
                "INSERT OR REPLACE INTO show_intros (
                    tmdb_id, season, episode, kind, start_ms, end_ms, source, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            for seg in segments {
                if !seen_kinds.insert(seg.kind) {
                    continue;
                }
                stmt.execute(params![
                    tmdb_id as i64,
                    i64::from(season),
                    i64::from(episode),
                    seg.kind.as_str(),
                    seg.start_ms as i64,
                    seg.end_ms as i64,
                    seg.source.as_str(),
                    now,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_show_fingerprint(&self, tmdb_id: u64) -> Result<Option<ShowFingerprint>> {
        let conn = self.lock_conn();
        let row: Option<(Vec<u8>, i64, i64)> = conn
            .query_row(
                "SELECT fingerprint_blob, sample_rate, updated_at
                 FROM show_fingerprints
                 WHERE tmdb_id = ?1",
                params![tmdb_id as i64],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match row {
            Some((blob, sample_rate, updated_at)) => {
                let fingerprint = decode_fingerprint_blob(&blob)?;
                Ok(Some(ShowFingerprint {
                    tmdb_id,
                    fingerprint,
                    sample_rate: sample_rate.max(0) as u32,
                    updated_at: updated_at.max(0) as u64,
                }))
            }
            None => Ok(None),
        }
    }

    pub fn put_show_fingerprint(
        &self,
        tmdb_id: u64,
        fingerprint: &[u32],
        sample_rate: u32,
    ) -> Result<()> {
        let blob = encode_fingerprint_blob(fingerprint);
        let now = now_unix_secs() as i64;
        let conn = self.lock_conn();
        conn.execute(
            "INSERT OR REPLACE INTO show_fingerprints (
                tmdb_id, fingerprint_blob, sample_rate, updated_at
             ) VALUES (?1, ?2, ?3, ?4)",
            params![tmdb_id as i64, blob, i64::from(sample_rate), now],
        )?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Offline Downloads (Schema v6, shared across all profiles)
    // -----------------------------------------------------------------------

    pub fn list_downloads(&self) -> Result<Vec<DownloadRecord>> {
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT
                id, tmdb_id, imdb_id, media_type, title, year, season, episode, episode_title,
                source_kind, quality, codec, hdr, audio, provider, release_label,
                source_url, http_headers_json, info_hash, file_idx, trackers_json,
                status, downloaded_bytes, total_bytes, etag, last_modified,
                staging_path, final_path, subtitle_paths_json, poster_path, still_path,
                error_message, retry_count, added_at, completed_at, last_played_at
             FROM downloads
             ORDER BY added_at DESC",
        )?;
        let rows = stmt.query_map([], map_download_row)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_download(&self, rec: &DownloadRecord) -> Result<()> {
        let headers_json = if rec.http_headers.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&rec.http_headers)?)
        };
        let trackers_json = if rec.trackers.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&rec.trackers)?)
        };
        let subs_json = if rec.subtitle_paths.is_empty() {
            None
        } else {
            Some(serde_json::to_string(&rec.subtitle_paths)?)
        };
        let conn = self.lock_conn();
        conn.execute(
            "INSERT INTO downloads (
                id, tmdb_id, imdb_id, media_type, title, year, season, episode, episode_title,
                source_kind, quality, codec, hdr, audio, provider, release_label,
                source_url, http_headers_json, info_hash, file_idx, trackers_json,
                status, downloaded_bytes, total_bytes, etag, last_modified,
                staging_path, final_path, subtitle_paths_json, poster_path, still_path,
                error_message, retry_count, added_at, completed_at, last_played_at
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21,
                ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29, ?30, ?31,
                ?32, ?33, ?34, ?35, ?36
            )
            ON CONFLICT(id) DO UPDATE SET
                tmdb_id = excluded.tmdb_id,
                imdb_id = excluded.imdb_id,
                media_type = excluded.media_type,
                title = excluded.title,
                year = excluded.year,
                season = excluded.season,
                episode = excluded.episode,
                episode_title = excluded.episode_title,
                source_kind = excluded.source_kind,
                quality = excluded.quality,
                codec = excluded.codec,
                hdr = excluded.hdr,
                audio = excluded.audio,
                provider = excluded.provider,
                release_label = excluded.release_label,
                source_url = excluded.source_url,
                http_headers_json = excluded.http_headers_json,
                info_hash = excluded.info_hash,
                file_idx = excluded.file_idx,
                trackers_json = excluded.trackers_json,
                status = excluded.status,
                downloaded_bytes = excluded.downloaded_bytes,
                total_bytes = excluded.total_bytes,
                etag = excluded.etag,
                last_modified = excluded.last_modified,
                staging_path = excluded.staging_path,
                final_path = excluded.final_path,
                subtitle_paths_json = excluded.subtitle_paths_json,
                poster_path = excluded.poster_path,
                still_path = excluded.still_path,
                error_message = excluded.error_message,
                retry_count = excluded.retry_count,
                added_at = excluded.added_at,
                completed_at = excluded.completed_at,
                last_played_at = excluded.last_played_at",
            params![
                rec.id,
                rec.tmdb_id as i64,
                rec.imdb_id,
                rec.media_type,
                rec.title,
                rec.year.map(i64::from),
                rec.season.map(i64::from),
                rec.episode.map(i64::from),
                rec.episode_title,
                rec.source_kind.as_str(),
                rec.quality,
                rec.codec,
                rec.hdr,
                rec.audio,
                rec.provider,
                rec.release_label,
                rec.source_url,
                headers_json,
                rec.info_hash,
                rec.file_idx.map(|i| i as i64),
                trackers_json,
                rec.status.as_str(),
                rec.downloaded_bytes as i64,
                rec.total_bytes.map(|b| b as i64),
                rec.etag,
                rec.last_modified,
                rec.staging_path,
                rec.final_path,
                subs_json,
                rec.poster_path,
                rec.still_path,
                rec.error_message,
                i64::from(rec.retry_count),
                rec.added_at as i64,
                rec.completed_at.map(|t| t as i64),
                rec.last_played_at.map(|t| t as i64),
            ],
        )?;
        Ok(())
    }

    pub fn update_download_progress(
        &self,
        id: &str,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE downloads
             SET downloaded_bytes = ?2,
                 total_bytes = COALESCE(?3, total_bytes),
                 etag = COALESCE(?4, etag),
                 last_modified = COALESCE(?5, last_modified)
             WHERE id = ?1",
            params![
                id,
                downloaded_bytes as i64,
                total_bytes.map(|b| b as i64),
                etag,
                last_modified,
            ],
        )?;
        Ok(())
    }

    pub fn update_download_status(
        &self,
        id: &str,
        status: DownloadStatus,
        error_message: Option<&str>,
        final_path: Option<&str>,
        completed_at: Option<u64>,
    ) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE downloads
             SET status = ?2,
                 error_message = ?3,
                 final_path = COALESCE(?4, final_path),
                 completed_at = COALESCE(?5, completed_at)
             WHERE id = ?1",
            params![
                id,
                status.as_str(),
                error_message,
                final_path,
                completed_at.map(|t| t as i64),
            ],
        )?;
        Ok(())
    }

    pub fn update_download_extras(
        &self,
        id: &str,
        subtitle_paths: &[SubtitleSidecar],
        poster_path: Option<&str>,
        still_path: Option<&str>,
    ) -> Result<()> {
        let subs_json = if subtitle_paths.is_empty() {
            None
        } else {
            Some(serde_json::to_string(subtitle_paths)?)
        };
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE downloads
             SET subtitle_paths_json = ?2,
                 poster_path = COALESCE(?3, poster_path),
                 still_path = COALESCE(?4, still_path)
             WHERE id = ?1",
            params![id, subs_json, poster_path, still_path],
        )?;
        Ok(())
    }

    pub fn mark_download_played(&self, id: &str, played_at: u64) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute(
            "UPDATE downloads SET last_played_at = ?2 WHERE id = ?1",
            params![id, played_at as i64],
        )?;
        Ok(())
    }

    pub fn delete_download_row(&self, id: &str) -> Result<()> {
        let conn = self.lock_conn();
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn find_completed_download(
        &self,
        tmdb_id: u64,
        media_type: &str,
        season: Option<u32>,
        episode: Option<u32>,
    ) -> Result<Option<DownloadRecord>> {
        let mt = normalize_media_type(media_type);
        let conn = self.lock_conn();
        let mut stmt = conn.prepare(
            "SELECT
                id, tmdb_id, imdb_id, media_type, title, year, season, episode, episode_title,
                source_kind, quality, codec, hdr, audio, provider, release_label,
                source_url, http_headers_json, info_hash, file_idx, trackers_json,
                status, downloaded_bytes, total_bytes, etag, last_modified,
                staging_path, final_path, subtitle_paths_json, poster_path, still_path,
                error_message, retry_count, added_at, completed_at, last_played_at
             FROM downloads
             WHERE tmdb_id = ?1
               AND media_type = ?2
               AND status = 'completed'
               AND COALESCE(season, -1) = COALESCE(?3, -1)
               AND COALESCE(episode, -1) = COALESCE(?4, -1)
             LIMIT 1",
        )?;
        let rec = stmt
            .query_row(
                params![
                    tmdb_id as i64,
                    mt,
                    season.map(i64::from),
                    episode.map(i64::from),
                ],
                map_download_row,
            )
            .optional()?;
        Ok(rec)
    }

    /// Normalizes any `queued` or `downloading` rows to `paused` so nothing auto-starts on launch.
    pub fn reset_active_downloads_to_paused(&self) -> Result<usize> {
        let conn = self.lock_conn();
        let updated = conn.execute(
            "UPDATE downloads SET status = 'paused' WHERE status IN ('queued', 'downloading')",
            [],
        )?;
        Ok(updated)
    }
}

fn map_download_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<DownloadRecord> {
    let source_kind_raw: String = r.get(9)?;
    let headers_json: Option<String> = r.get(17)?;
    let trackers_json: Option<String> = r.get(20)?;
    let status_raw: String = r.get(21)?;
    let subs_json: Option<String> = r.get(28)?;

    let http_headers: Vec<(String, String)> = headers_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let trackers: Vec<String> = trackers_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();
    let subtitle_paths: Vec<SubtitleSidecar> = subs_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();

    Ok(DownloadRecord {
        id: r.get(0)?,
        tmdb_id: r.get::<_, i64>(1)?.max(0) as u64,
        imdb_id: r.get(2)?,
        media_type: r.get(3)?,
        title: r.get(4)?,
        year: r.get::<_, Option<i64>>(5)?.map(|v| v.max(0) as u32),
        season: r.get::<_, Option<i64>>(6)?.map(|v| v.max(0) as u32),
        episode: r.get::<_, Option<i64>>(7)?.map(|v| v.max(0) as u32),
        episode_title: r.get(8)?,
        source_kind: DownloadKind::from_str_lossy(&source_kind_raw),
        quality: r.get(10)?,
        codec: r.get(11)?,
        hdr: r.get(12)?,
        audio: r.get(13)?,
        provider: r.get(14)?,
        release_label: r.get(15)?,
        source_url: r.get(16)?,
        http_headers,
        info_hash: r.get(18)?,
        file_idx: r.get::<_, Option<i64>>(19)?.map(|v| v.max(0) as usize),
        trackers,
        status: DownloadStatus::from_str_lossy(&status_raw),
        downloaded_bytes: r.get::<_, i64>(22)?.max(0) as u64,
        total_bytes: r.get::<_, Option<i64>>(23)?.map(|v| v.max(0) as u64),
        etag: r.get(24)?,
        last_modified: r.get(25)?,
        staging_path: r.get(26)?,
        final_path: r.get(27)?,
        subtitle_paths,
        poster_path: r.get(29)?,
        still_path: r.get(30)?,
        error_message: r.get(31)?,
        retry_count: r.get::<_, i64>(32)?.max(0) as u32,
        added_at: r.get::<_, i64>(33)?.max(0) as u64,
        completed_at: r.get::<_, Option<i64>>(34)?.map(|v| v.max(0) as u64),
        last_played_at: r.get::<_, Option<i64>>(35)?.map(|v| v.max(0) as u64),
        file_missing: false,
        speed_bps: 0,
        eta_secs: None,
    })
}

fn map_profile_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Profile> {
    let pin_hash: Option<String> = r.get(4)?;
    let maturity_raw: String = r.get(5)?;
    let avatar_id: i64 = r.get(2)?;
    let created_at: i64 = r.get(9)?;
    let updated_at: i64 = r.get(10)?;
    let custom_avatar_path: Option<String> = r.get(11)?;
    let avatar_bg_hex: Option<String> = r.get(12)?;
    Ok(Profile {
        id: r.get(0)?,
        name: r.get(1)?,
        avatar_id: (avatar_id.clamp(0, (DEFAULT_AVATAR_COUNT - 1) as i64)) as u8,
        accent_hex: r.get(3)?,
        has_pin: pin_hash.is_some(),
        maturity_level: MaturityLevel::from_db_str(&maturity_raw),
        preferred_ui_lang: r.get(6)?,
        preferred_sub_lang: r.get(7)?,
        preferred_audio_lang: r.get(8)?,
        custom_avatar_path,
        avatar_bg_hex,
        created_at: created_at.max(0) as u64,
        updated_at: updated_at.max(0) as u64,
    })
}

fn checkpoint_wal_conn(conn: &Connection, truncate: bool) -> Result<()> {
    let pragma = if truncate {
        "PRAGMA wal_checkpoint(TRUNCATE)"
    } else {
        "PRAGMA wal_checkpoint(PASSIVE)"
    };
    let (busy, _log, _checkpointed): (i32, i32, i32) = conn
        .query_row(pragma, [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .with_context(|| format!("Failed to execute {pragma}"))?;
    if busy != 0 {
        warn!("{pragma} returned busy={busy}; some WAL frames may remain");
    }
    Ok(())
}

impl Drop for VelvetStore {
    fn drop(&mut self) {
        if Arc::strong_count(&self.conn) == 1
            && !self.dir.as_os_str().is_empty()
            && let Ok(conn) = self.conn.lock()
        {
            let _ = checkpoint_wal_conn(&conn, true);
        }
    }
}

fn parse_backup_version(file_name: &str) -> Option<i32> {
    let ver_str = file_name
        .strip_prefix("velvet.db.v")?
        .strip_suffix(".bak")?;
    ver_str.parse::<i32>().ok()
}

fn create_pre_migration_backup(conn: &Connection, dir: &Path, old_ver: i32) -> Result<()> {
    let bak_path = dir.join(format!("velvet.db.v{old_ver}.bak"));
    let tmp_path = dir.join(format!("velvet.db.v{old_ver}.bak.tmp"));
    if tmp_path.exists() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    let tmp_str = tmp_path
        .to_str()
        .context("Pre-migration backup path contains invalid UTF-8")?;
    if let Err(err) = conn.execute("VACUUM INTO ?1", params![tmp_str]) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err).with_context(|| {
            format!(
                "Failed to create pre-migration SQLite backup {}",
                bak_path.display()
            )
        });
    }
    if bak_path.exists() {
        std::fs::remove_file(&bak_path).with_context(|| {
            format!(
                "Failed to replace existing pre-migration backup {}",
                bak_path.display()
            )
        })?;
    }
    std::fs::rename(&tmp_path, &bak_path).with_context(|| {
        format!(
            "Failed to finalize pre-migration backup {}",
            bak_path.display()
        )
    })?;
    info!(
        old_ver,
        backup = %bak_path.display(),
        "Created pre-migration SQLite backup"
    );
    Ok(())
}

fn prune_pre_migration_backups(dir: &Path, keep: usize) -> Result<()> {
    let mut backups: Vec<(SystemTime, i32, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(dir)
        .with_context(|| format!("Failed to scan backups in {}", dir.display()))?
    {
        let Ok(entry) = entry else {
            continue;
        };
        let file_name = entry.file_name();
        let Some(name_str) = file_name.to_str() else {
            continue;
        };
        let Some(ver) = parse_backup_version(name_str) else {
            continue;
        };
        let modified = entry
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(UNIX_EPOCH);
        backups.push((modified, ver, entry.path()));
    }
    backups.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, _, old_path) in backups.into_iter().skip(keep) {
        if let Err(err) = std::fs::remove_file(&old_path) {
            warn!("Failed to prune old backup {}: {err}", old_path.display());
        }
    }
    Ok(())
}

fn migrate_schema(conn: &mut Connection, backup_dir: Option<&Path>) -> Result<()> {
    let current: i32 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if current > SCHEMA_VERSION {
        warn!(
            db_version = current,
            supported_version = SCHEMA_VERSION,
            "Refusing to open database from a newer Velvet schema"
        );
        bail!(
            "Database schema version {current} is newer than supported version {SCHEMA_VERSION}; please update Velvet"
        );
    }
    if current == SCHEMA_VERSION {
        return Ok(());
    }
    if current > 0
        && let Some(dir) = backup_dir
    {
        create_pre_migration_backup(conn, dir, current)?;
        prune_pre_migration_backups(dir, MAX_PRE_MIGRATION_BACKUPS)?;
    }
    let tx = conn.transaction()?;
    if current < 1 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS app_state (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS profiles (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                avatar_id INTEGER NOT NULL DEFAULT 0,
                accent_hex TEXT NOT NULL DEFAULT '#E50914',
                pin_hash TEXT,
                maturity_level TEXT NOT NULL DEFAULT 'Adults',
                preferred_ui_lang TEXT NOT NULL DEFAULT 'en',
                preferred_sub_lang TEXT,
                preferred_audio_lang TEXT NOT NULL DEFAULT 'Original',
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS profile_settings (
                profile_id INTEGER PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
                settings_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS watch_history (
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                item_json TEXT NOT NULL,
                season INTEGER,
                episode INTEGER,
                position_secs REAL NOT NULL,
                duration_secs REAL NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (profile_id, media_type, media_id)
            );
            CREATE INDEX IF NOT EXISTS idx_watch_history_profile_updated
                ON watch_history(profile_id, updated_at DESC);

            CREATE TABLE IF NOT EXISTS watchlist (
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                item_json TEXT NOT NULL,
                added_at INTEGER NOT NULL,
                PRIMARY KEY (profile_id, media_type, media_id)
            );
            CREATE INDEX IF NOT EXISTS idx_watchlist_profile_added
                ON watchlist(profile_id, added_at DESC);

            CREATE TABLE IF NOT EXISTS resume_points (
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                resume_key TEXT NOT NULL,
                position_secs REAL NOT NULL,
                duration_secs REAL NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (profile_id, resume_key)
            );

            CREATE TABLE IF NOT EXISTS title_audio_prefs (
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                audio_lang TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (profile_id, media_type, media_id)
            );

            CREATE TABLE IF NOT EXISTS certification_cache (
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                certification TEXT,
                fetched_at INTEGER NOT NULL,
                PRIMARY KEY (media_type, media_id)
            );",
        )?;
    }
    if current < 2 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS signal_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                signal_kind TEXT NOT NULL,
                weight REAL NOT NULL,
                item_json TEXT,
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_signal_events_profile_created
                ON signal_events(profile_id, created_at DESC);

            CREATE TABLE IF NOT EXISTS item_features (
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                features_json TEXT NOT NULL,
                fetched_at INTEGER NOT NULL,
                PRIMARY KEY (media_type, media_id)
            );

            CREATE TABLE IF NOT EXISTS profile_ratings (
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                rating TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (profile_id, media_type, media_id)
            );

            CREATE TABLE IF NOT EXISTS hidden_items (
                profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                media_type TEXT NOT NULL,
                media_id INTEGER NOT NULL,
                created_at INTEGER NOT NULL,
                PRIMARY KEY (profile_id, media_type, media_id)
            );",
        )?;
    }
    if current < 3 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS imdb_ratings (
                tconst TEXT PRIMARY KEY,
                rating REAL NOT NULL,
                votes INTEGER NOT NULL
            );",
        )?;
    }
    if current < 4 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS source_health (
                key TEXT PRIMARY KEY,
                successes INTEGER NOT NULL,
                stalls INTEGER NOT NULL,
                avg_ttff_ms REAL NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS show_intros (
                tmdb_id INTEGER NOT NULL,
                season INTEGER NOT NULL,
                episode INTEGER NOT NULL,
                kind TEXT NOT NULL,
                start_ms INTEGER NOT NULL,
                end_ms INTEGER NOT NULL,
                source TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (tmdb_id, season, episode, kind)
            );

            CREATE TABLE IF NOT EXISTS show_fingerprints (
                tmdb_id INTEGER PRIMARY KEY,
                fingerprint_blob BLOB NOT NULL,
                sample_rate INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );",
        )?;
    }
    if current < 5 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS harbor_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                settings_json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );",
        )?;
        let existing_cols: HashSet<String> = {
            let mut stmt = tx.prepare("PRAGMA table_info(profiles)")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(1))?;
            rows.collect::<std::result::Result<HashSet<_>, _>>()?
        };
        if !existing_cols.contains("custom_avatar_path") {
            tx.execute("ALTER TABLE profiles ADD COLUMN custom_avatar_path TEXT", [])?;
        }
        if !existing_cols.contains("avatar_bg_hex") {
            tx.execute("ALTER TABLE profiles ADD COLUMN avatar_bg_hex TEXT", [])?;
        }
    }
    if current < 6 {
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS downloads (
                id                  TEXT PRIMARY KEY,
                tmdb_id             INTEGER NOT NULL,
                imdb_id             TEXT,
                media_type          TEXT NOT NULL,
                title               TEXT NOT NULL,
                year                INTEGER,
                season              INTEGER,
                episode             INTEGER,
                episode_title       TEXT,
                source_kind         TEXT NOT NULL,
                quality             TEXT NOT NULL,
                codec               TEXT,
                hdr                 TEXT,
                audio               TEXT,
                provider            TEXT NOT NULL,
                release_label       TEXT,
                source_url          TEXT,
                http_headers_json   TEXT,
                info_hash           TEXT,
                file_idx            INTEGER,
                trackers_json       TEXT,
                status              TEXT NOT NULL,
                downloaded_bytes    INTEGER NOT NULL DEFAULT 0,
                total_bytes         INTEGER,
                etag                TEXT,
                last_modified       TEXT,
                staging_path        TEXT,
                final_path          TEXT,
                subtitle_paths_json TEXT,
                poster_path         TEXT,
                still_path          TEXT,
                error_message       TEXT,
                retry_count         INTEGER NOT NULL DEFAULT 0,
                added_at            INTEGER NOT NULL,
                completed_at        INTEGER,
                last_played_at      INTEGER
            );
            CREATE INDEX IF NOT EXISTS idx_downloads_status ON downloads(status, added_at);
            CREATE INDEX IF NOT EXISTS idx_downloads_tmdb   ON downloads(tmdb_id, media_type, season, episode);",
        )?;
    }
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()?;
    Ok(())
}

fn migrate_legacy_json_if_present(conn: &mut Connection, dir: &Path) -> Result<()> {
    let already_done: Option<String> = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = 'legacy_json_migrated'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if matches!(already_done.as_deref(), Some("1")) {
        return Ok(());
    }

    let legacy_names = ["settings.json", "history.json", "watchlist.json", "resume.json"];
    let present: Vec<PathBuf> = legacy_names
        .iter()
        .map(|name| dir.join(name))
        .filter(|p| p.exists())
        .collect();

    if present.is_empty() {
        return Ok(());
    }

    let settings: UserSettings = std::fs::read_to_string(dir.join("settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let history: Vec<HistoryEntry> = std::fs::read_to_string(dir.join("history.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let watchlist: Vec<MediaItem> = std::fs::read_to_string(dir.join("watchlist.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let resume_map: HashMap<String, (f64, f64)> = std::fs::read_to_string(dir.join("resume.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    let now = now_unix_secs() as i64;
    let tx = conn.transaction()?;

    let profile_id: i64 = match tx
        .query_row("SELECT id FROM profiles ORDER BY id ASC LIMIT 1", [], |r| {
            r.get(0)
        })
        .optional()?
    {
        Some(id) => id,
        None => {
            tx.execute(
                "INSERT INTO profiles (
                    name, avatar_id, accent_hex, pin_hash, maturity_level,
                    preferred_ui_lang, preferred_sub_lang, preferred_audio_lang,
                    created_at, updated_at
                 ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    "Profile 1",
                    0_i64,
                    AVATAR_PRESETS[0].default_accent_hex,
                    MaturityLevel::Adults.as_str(),
                    DEFAULT_UI_LANG,
                    settings.last_subtitle_lang,
                    DEFAULT_AUDIO_LANG,
                    now,
                    now
                ],
            )?;
            tx.last_insert_rowid()
        }
    };

    let settings_json = serde_json::to_string(&settings)?;
    tx.execute(
        "INSERT OR REPLACE INTO profile_settings (profile_id, settings_json, updated_at)
         VALUES (?1, ?2, ?3)",
        params![profile_id, settings_json, now],
    )?;

    for entry in &history {
        if let Ok(item_json) = serde_json::to_string(&entry.item) {
            tx.execute(
                "INSERT OR REPLACE INTO watch_history (
                    profile_id, media_type, media_id, item_json, season, episode,
                    position_secs, duration_secs, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    profile_id,
                    entry.item.media_type,
                    entry.item.id as i64,
                    item_json,
                    entry.season,
                    entry.episode,
                    entry.position_secs,
                    entry.duration_secs,
                    entry.updated_at as i64
                ],
            )?;
        }
    }

    // Preserve watchlist order: earlier items in Vec were added more recently
    let total_wl = watchlist.len() as i64;
    for (idx, item) in watchlist.iter().enumerate() {
        if let Ok(item_json) = serde_json::to_string(item) {
            let added_at = now.saturating_sub(idx as i64).max(total_wl - idx as i64);
            tx.execute(
                "INSERT OR REPLACE INTO watchlist (profile_id, media_type, media_id, item_json, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![profile_id, item.media_type, item.id as i64, item_json, added_at],
            )?;
        }
    }

    for (key, (pos, dur)) in &resume_map {
        tx.execute(
            "INSERT OR REPLACE INTO resume_points (profile_id, resume_key, position_secs, duration_secs, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![profile_id, key, pos, dur, now],
        )?;
    }

    tx.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES ('active_profile_id', ?1)",
        params![profile_id.to_string()],
    )?;
    tx.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES ('legacy_json_migrated', '1')",
        [],
    )?;

    tx.commit()?;

    // Rename legacy JSON files to .bak ONLY after the SQLite transaction commits.
    for path in present {
        let mut bak_name = path.file_name().unwrap_or_default().to_os_string();
        bak_name.push(".bak");
        let bak_path = path.with_file_name(bak_name);
        if let Err(e) = std::fs::rename(&path, &bak_path) {
            warn!(
                src = %path.display(),
                dst = %bak_path.display(),
                error = %e,
                "Failed to rename migrated legacy JSON file to .bak"
            );
        }
    }
    info!(
        profile_id,
        history_count = history.len(),
        watchlist_count = watchlist.len(),
        resume_count = resume_map.len(),
        "Migrated legacy JSON store into SQLite Profile 1"
    );
    Ok(())
}

fn ensure_default_profile(conn: &Connection) -> Result<()> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM profiles", [], |r| r.get(0))?;
    if count > 0 {
        return Ok(());
    }
    let now = now_unix_secs() as i64;
    conn.execute(
        "INSERT INTO profiles (
            name, avatar_id, accent_hex, pin_hash, maturity_level,
            preferred_ui_lang, preferred_sub_lang, preferred_audio_lang,
            created_at, updated_at
         ) VALUES (?1, ?2, ?3, NULL, ?4, ?5, NULL, ?6, ?7, ?8)",
        params![
            "Profile 1",
            0_i64,
            AVATAR_PRESETS[0].default_accent_hex,
            MaturityLevel::Adults.as_str(),
            DEFAULT_UI_LANG,
            DEFAULT_AUDIO_LANG,
            now,
            now
        ],
    )?;
    let id = conn.last_insert_rowid();
    let settings_json = serde_json::to_string(&UserSettings::default())?;
    conn.execute(
        "INSERT INTO profile_settings (profile_id, settings_json, updated_at)
         VALUES (?1, ?2, ?3)",
        params![id, settings_json, now],
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO app_state (key, value) VALUES ('active_profile_id', ?1)",
        params![id.to_string()],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "velvet_store_{tag}_{}_{}",
            std::process::id(),
            now_unix_secs()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_item(id: u64, title: &str) -> MediaItem {
        MediaItem {
            id,
            media_type: "movie".to_string(),
            title: title.to_string(),
            overview: "Test overview".to_string(),
            poster_url: None,
            backdrop_url: None,
            release_date: Some("2024-03-01".to_string()),
            year: Some("2024".to_string()),
            rating: 8.4,
            vote_count: 1000,
            genre_ids: vec![878],
            certification: Some("PG-13".to_string()),
            imdb_rating: None,
            imdb_votes: None,
        }
    }

    #[test]
    fn lossless_legacy_json_migration_into_profile_1() {
        let dir = temp_dir("legacy_mig");
        let item = sample_item(693134, "Dune: Part Two");
        let settings = UserSettings {
            show_sources_in_detail: true,
            preferred_quality: PreferredQuality::Uhd4k,
            hwdec: false,
            auto_play_next: false,
            last_subtitle_lang: Some("id".to_string()),
            reduce_motion: ReduceMotionMode::On,
            cache_dir: Some("D:\\VelvetCache".to_string()),
            cache_max_gb: Some(25),
            ..Default::default()
        };
        let history = vec![HistoryEntry {
            item: item.clone(),
            season: None,
            episode: None,
            position_secs: 1842.5,
            duration_secs: 9960.0,
            updated_at: 1_700_000_000,
        }];
        let watchlist = vec![item.clone()];
        let mut resume = HashMap::new();
        resume.insert(resume_key("movie", 693134, None, None), (1842.5, 9960.0));

        std::fs::write(
            dir.join("settings.json"),
            serde_json::to_string_pretty(&settings).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("history.json"),
            serde_json::to_string_pretty(&history).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("watchlist.json"),
            serde_json::to_string_pretty(&watchlist).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("resume.json"),
            serde_json::to_string_pretty(&resume).unwrap(),
        )
        .unwrap();

        let store = VelvetStore::open_in_dir(&dir).expect("open & migrate");
        let profiles = store.list_profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "Profile 1");
        let p1 = profiles[0].id;

        assert_eq!(store.get_settings(p1).unwrap(), settings);
        let got_hist = store.get_history(p1).unwrap();
        assert_eq!(got_hist.len(), 1);
        assert_eq!(got_hist[0].item.id, 693134);
        assert_eq!(got_hist[0].position_secs, 1842.5);
        assert_eq!(store.get_watchlist(p1).unwrap().len(), 1);
        assert_eq!(
            store
                .get_resume_map(p1)
                .unwrap()
                .get(&resume_key("movie", 693134, None, None)),
            Some(&(1842.5, 9960.0))
        );

        // Legacy JSON files must be renamed to .bak after transaction commit
        for name in ["settings.json", "history.json", "watchlist.json", "resume.json"] {
            assert!(!dir.join(name).exists(), "{name} should be renamed");
            assert!(dir.join(format!("{name}.bak")).exists(), "{name}.bak should exist");
        }

        // Re-opening must be idempotent
        drop(store);
        let reopened = VelvetStore::open_in_dir(&dir).expect("reopen");
        assert_eq!(reopened.list_profiles().unwrap().len(), 1);
        assert_eq!(reopened.get_history(p1).unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn full_isolation_between_profile_a_and_profile_b() {
        let dir = temp_dir("isolation");
        let store = VelvetStore::open_in_dir(&dir).expect("open store");
        let profile_a = store.list_profiles().unwrap()[0].id;
        let profile_b = store
            .create_profile(CreateProfileInput {
                name: "Kids".to_string(),
                avatar_id: 2,
                accent_hex: "#F59E0B".to_string(),
                pin: Some("1357".to_string()),
                maturity_level: MaturityLevel::Kids,
                preferred_ui_lang: "en".to_string(),
                preferred_sub_lang: Some("en".to_string()),
                preferred_audio_lang: "Japanese".to_string(),
            })
            .expect("create profile B")
            .id;

        assert!(store.verify_profile_pin(profile_b, "1357").unwrap());
        assert!(!store.verify_profile_pin(profile_b, "9999").unwrap());

        let dune = sample_item(101, "Dune");
        let spirited = sample_item(202, "Spirited Away");

        store
            .record_watch(profile_a, &dune, None, None, 1200.0, 7200.0)
            .unwrap();
        store.toggle_watchlist(profile_a, &dune).unwrap();
        store
            .set_title_audio_lang(profile_a, "movie", 101, "English")
            .unwrap();
        let mut set_a = store.get_settings(profile_a).unwrap();
        set_a.preferred_quality = PreferredQuality::Uhd4k;
        store.save_settings(profile_a, &set_a).unwrap();

        store
            .record_watch(profile_b, &spirited, None, None, 450.0, 7500.0)
            .unwrap();
        store.toggle_watchlist(profile_b, &spirited).unwrap();
        store
            .set_title_audio_lang(profile_b, "movie", 202, "Japanese")
            .unwrap();
        let mut set_b = store.get_settings(profile_b).unwrap();
        set_b.preferred_quality = PreferredQuality::Fhd1080p;
        store.save_settings(profile_b, &set_b).unwrap();

        // Verify strict isolation
        let hist_a = store.get_history(profile_a).unwrap();
        let hist_b = store.get_history(profile_b).unwrap();
        assert_eq!(hist_a.len(), 1);
        assert_eq!(hist_a[0].item.id, 101);
        assert_eq!(hist_b.len(), 1);
        assert_eq!(hist_b[0].item.id, 202);

        let wl_a = store.get_watchlist(profile_a).unwrap();
        let wl_b = store.get_watchlist(profile_b).unwrap();
        assert_eq!(wl_a.len(), 1);
        assert_eq!(wl_a[0].id, 101);
        assert_eq!(wl_b.len(), 1);
        assert_eq!(wl_b[0].id, 202);

        let res_a = store.get_resume_map(profile_a).unwrap();
        let res_b = store.get_resume_map(profile_b).unwrap();
        assert!(res_a.contains_key(&resume_key("movie", 101, None, None)));
        assert!(!res_a.contains_key(&resume_key("movie", 202, None, None)));
        assert!(res_b.contains_key(&resume_key("movie", 202, None, None)));
        assert!(!res_b.contains_key(&resume_key("movie", 101, None, None)));

        assert_eq!(
            store.get_settings(profile_a).unwrap().preferred_quality,
            PreferredQuality::Uhd4k
        );
        assert_eq!(
            store.get_settings(profile_b).unwrap().preferred_quality,
            PreferredQuality::Fhd1080p
        );
        assert_eq!(
            store.get_title_audio_lang(profile_a, "movie", 101).unwrap().as_deref(),
            Some("English")
        );
        assert_eq!(
            store.get_title_audio_lang(profile_a, "movie", 202).unwrap(),
            None
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_max_five_profiles_and_stay_signed_in() {
        let dir = temp_dir("max5");
        let store = VelvetStore::open_in_dir(&dir).unwrap();
        for idx in 2..=5 {
            store
                .create_profile(CreateProfileInput {
                    name: format!("User {idx}"),
                    avatar_id: (idx - 1) as u8,
                    ..Default::default()
                })
                .expect("create up to 5");
        }
        assert!(
            store
                .create_profile(CreateProfileInput {
                    name: "User 6".to_string(),
                    ..Default::default()
                })
                .is_err()
        );

        assert!(!store.stay_signed_in().unwrap());
        store.set_stay_signed_in(true).unwrap();
        assert!(store.stay_signed_in().unwrap());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn signals_ratings_hidden_and_features_cache_roundtrip() {
        let dir = temp_dir("m3_roundtrip");
        let store = VelvetStore::open_in_dir(&dir).expect("open store");
        let p1 = store.list_profiles().unwrap()[0].id;
        let dune = sample_item(693134, "Dune: Part Two");
        let arrival = sample_item(329865, "Arrival");

        assert!(!store.is_onboarding_completed(p1).unwrap());
        store.set_onboarding_completed(p1, true).unwrap();
        assert!(store.is_onboarding_completed(p1).unwrap());
        store.set_onboarding_completed(p1, false).unwrap();
        assert!(!store.is_onboarding_completed(p1).unwrap());

        store
            .record_signal_at(p1, "movie", dune.id, SignalKind::Completed, Some(&dune), 1_700_000_100)
            .unwrap();
        store
            .record_signal_at(p1, "movie", arrival.id, SignalKind::MyList, Some(&arrival), 1_700_000_200)
            .unwrap();
        let sigs = store.list_signals(p1, 10).unwrap();
        assert_eq!(sigs.len(), 2);
        assert_eq!(sigs[0].media_id, arrival.id);
        assert_eq!(sigs[0].kind, SignalKind::MyList);
        assert_eq!(sigs[0].weight, SignalKind::MyList.default_weight());
        assert_eq!(sigs[1].media_id, dune.id);
        assert_eq!(sigs[1].kind, SignalKind::Completed);
        assert_eq!(store.list_signals(p1, 1).unwrap().len(), 1);

        assert_eq!(store.get_rating(p1, "movie", dune.id).unwrap(), None);
        store.set_rating(p1, &dune, Some(UserRating::Love)).unwrap();
        assert_eq!(
            store.get_rating(p1, "movie", dune.id).unwrap(),
            Some(UserRating::Love)
        );
        let ratings = store.list_ratings(p1).unwrap();
        assert_eq!(ratings.get(&("movie".to_string(), dune.id)), Some(&UserRating::Love));
        let sigs_after_rate = store.list_signals(p1, 10).unwrap();
        assert!(sigs_after_rate.iter().any(|s| s.media_id == dune.id && s.kind == SignalKind::Love));
        store.set_rating(p1, &dune, None).unwrap();
        assert_eq!(store.get_rating(p1, "movie", dune.id).unwrap(), None);
        assert!(store.list_ratings(p1).unwrap().is_empty());

        store.hide_item(p1, &arrival).unwrap();
        let hidden = store.list_hidden_keys(p1).unwrap();
        assert!(hidden.contains(&("movie".to_string(), arrival.id)));
        assert!(
            store
                .list_signals(p1, 10)
                .unwrap()
                .iter()
                .any(|s| s.media_id == arrival.id && s.kind == SignalKind::NotInterested)
        );
        store.unhide_item(p1, "movie", arrival.id).unwrap();
        assert!(store.list_hidden_keys(p1).unwrap().is_empty());

        let features = ItemFeatures {
            media_type: "movie".to_string(),
            media_id: dune.id,
            genre_ids: vec![878, 12],
            keyword_ids: vec![9882],
            top_cast_ids: vec![1190668],
            director_ids: vec![137427],
            original_language: Some("en".to_string()),
            decade: Some(2020),
            runtime_bucket: Some("epic".to_string()),
        };
        store.put_cached_item_features(&features).unwrap();
        let cached = store
            .get_cached_item_features("movie", dune.id)
            .unwrap()
            .expect("features cache hit");
        assert_eq!(cached.genre_ids, vec![878, 12]);
        assert_eq!(cached.director_ids, vec![137427]);

        // Expire cache beyond 14-day TTL
        {
            let conn = store.lock_conn();
            let expired_at = now_unix_secs().saturating_sub(15 * 86_400) as i64;
            conn.execute(
                "UPDATE item_features SET fetched_at = ?1 WHERE media_type = 'movie' AND media_id = ?2",
                params![expired_at, dune.id as i64],
            )
            .unwrap();
        }
        assert!(store.get_cached_item_features("movie", dune.id).unwrap().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profile_signals_and_ratings_are_strictly_isolated() {
        let dir = temp_dir("m3_isolation");
        let store = VelvetStore::open_in_dir(&dir).expect("open store");
        let profile_a = store.list_profiles().unwrap()[0].id;
        let profile_b = store
            .create_profile(CreateProfileInput {
                name: "Profile B".to_string(),
                avatar_id: 1,
                ..Default::default()
            })
            .expect("create profile B")
            .id;

        let dune = sample_item(101, "Dune");
        let spirited = sample_item(202, "Spirited Away");

        store
            .record_signal(profile_a, "movie", dune.id, SignalKind::Completed, Some(&dune))
            .unwrap();
        store.set_rating(profile_a, &dune, Some(UserRating::Love)).unwrap();
        store.hide_item(profile_a, &spirited).unwrap();
        store.set_onboarding_completed(profile_a, true).unwrap();

        store
            .record_signal(profile_b, "movie", spirited.id, SignalKind::Like, Some(&spirited))
            .unwrap();
        store
            .set_rating(profile_b, &spirited, Some(UserRating::Like))
            .unwrap();
        store.hide_item(profile_b, &dune).unwrap();

        assert!(store.is_onboarding_completed(profile_a).unwrap());
        assert!(!store.is_onboarding_completed(profile_b).unwrap());

        assert_eq!(store.get_rating(profile_a, "movie", dune.id).unwrap(), Some(UserRating::Love));
        assert_eq!(store.get_rating(profile_a, "movie", spirited.id).unwrap(), None);
        assert_eq!(store.get_rating(profile_b, "movie", spirited.id).unwrap(), Some(UserRating::Like));
        assert_eq!(store.get_rating(profile_b, "movie", dune.id).unwrap(), None);

        assert_eq!(store.list_ratings(profile_a).unwrap().len(), 1);
        assert_eq!(store.list_ratings(profile_b).unwrap().len(), 1);

        let hidden_a = store.list_hidden_keys(profile_a).unwrap();
        let hidden_b = store.list_hidden_keys(profile_b).unwrap();
        assert!(hidden_a.contains(&("movie".to_string(), spirited.id)));
        assert!(!hidden_a.contains(&("movie".to_string(), dune.id)));
        assert!(hidden_b.contains(&("movie".to_string(), dune.id)));
        assert!(!hidden_b.contains(&("movie".to_string(), spirited.id)));

        let sigs_a = store.list_signals(profile_a, 20).unwrap();
        let sigs_b = store.list_signals(profile_b, 20).unwrap();
        assert!(sigs_a.iter().all(|s| s.profile_id == profile_a));
        assert!(sigs_b.iter().all(|s| s.profile_id == profile_b));
        assert_eq!(sigs_a.len(), 3);
        assert_eq!(sigs_b.len(), 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imdb_ratings_batch_upsert_and_sync_ttl() {
        let store = VelvetStore::open_in_memory().unwrap();
        let now = 1_750_000_000u64;
        let ttl = 7 * 86_400u64;

        assert_eq!(store.imdb_ratings_count().unwrap(), 0);
        assert!(store.imdb_sync_needed(now, ttl).unwrap());

        // Even with a fresh sync timestamp, an empty table still requires sync.
        store.mark_imdb_synced(now).unwrap();
        assert!(store.imdb_sync_needed(now + 10, ttl).unwrap());

        let inserted = store
            .batch_upsert_imdb_ratings(&[
                ("tt0111161", 9.3, 2_900_000),
                ("tt1375666", 8.8, 2_500_000),
            ])
            .unwrap();
        assert_eq!(inserted, 2);
        assert_eq!(store.imdb_ratings_count().unwrap(), 2);
        assert_eq!(
            store.get_imdb_rating("tt0111161").unwrap(),
            Some((9.3, 2_900_000))
        );
        assert_eq!(
            store.get_imdb_rating("tt1375666").unwrap(),
            Some((8.8, 2_500_000))
        );
        assert_eq!(store.get_imdb_rating("tt0000000").unwrap(), None);

        // Re-upserting overwrites existing rating and vote count cleanly.
        store
            .batch_upsert_imdb_ratings(&[("tt1375666", 8.9, 2_600_000)])
            .unwrap();
        assert_eq!(store.imdb_ratings_count().unwrap(), 2);
        assert_eq!(
            store.get_imdb_rating("tt1375666").unwrap(),
            Some((8.9, 2_600_000))
        );

        // Fresh sync within TTL does not need resync; reaching TTL triggers resync.
        store.mark_imdb_synced(now).unwrap();
        assert!(!store.imdb_sync_needed(now + ttl - 1, ttl).unwrap());
        assert!(store.imdb_sync_needed(now + ttl, ttl).unwrap());
    }

    #[test]
    fn schema_v3_migrates_to_v4_preserving_existing_data() {
        let dir = temp_dir("v3_to_v4");
        let db_path = dir.join("velvet.db");

        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE profiles (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    avatar_id INTEGER NOT NULL DEFAULT 0,
                    accent_hex TEXT NOT NULL DEFAULT '#E50914',
                    pin_hash TEXT,
                    maturity_level TEXT NOT NULL DEFAULT 'Adults',
                    preferred_ui_lang TEXT NOT NULL DEFAULT 'en',
                    preferred_sub_lang TEXT,
                    preferred_audio_lang TEXT NOT NULL DEFAULT 'Original',
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE profile_settings (
                    profile_id INTEGER PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
                    settings_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE imdb_ratings (
                    tconst TEXT PRIMARY KEY,
                    rating REAL NOT NULL,
                    votes INTEGER NOT NULL
                 );
                 INSERT INTO profiles (name, created_at, updated_at) VALUES ('Legacy User', 100, 100);
                 INSERT INTO profile_settings (profile_id, settings_json, updated_at)
                    VALUES (1, '{\"hwdec\":false}', 100);
                 INSERT INTO imdb_ratings (tconst, rating, votes) VALUES ('tt0903747', 9.5, 2200000);
                 PRAGMA user_version = 3;",
            )
            .unwrap();
        }

        let store = VelvetStore::open_in_dir(&dir).expect("migrate v3 -> v4");
        {
            let conn = store.lock_conn();
            let ver: i32 = conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(ver, SCHEMA_VERSION);
        }

        let profiles = store.list_profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "Legacy User");
        assert_eq!(
            store.get_imdb_rating("tt0903747").unwrap(),
            Some((9.5, 2_200_000))
        );
        let settings = store.get_settings(profiles[0].id).unwrap();
        assert!(!settings.hwdec);
        assert_eq!(settings.seek_step_secs, DEFAULT_SEEK_STEP_SECS);
        assert!(!settings.tiny_storage_mode);

        // Verify v4 tables are operational after migration.
        store.record_source_health("FLUX", true, Some(950.0)).unwrap();
        assert!(store.list_source_health_scores().unwrap().contains_key("FLUX"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_settings_defaults_backwards_compat_and_seek_step_sanitization() {
        let store = VelvetStore::open_in_memory().unwrap();
        let p1 = store.list_profiles().unwrap()[0].id;

        // Legacy v3 JSON missing all M5 fields deserializes cleanly with defaults.
        let legacy_json = r#"{"show_sources_in_detail":true,"preferred_quality":"Uhd4k","hwdec":false}"#;
        let parsed: UserSettings = serde_json::from_str(legacy_json).unwrap();
        assert!(parsed.show_sources_in_detail);
        assert_eq!(parsed.preferred_quality, PreferredQuality::Uhd4k);
        assert!(!parsed.hwdec);
        assert_eq!(parsed.seek_step_secs, 10);
        assert_eq!(parsed.debrid_provider, None);
        assert_eq!(parsed.debrid_api_key, None);
        assert!(!parsed.tiny_storage_mode);

        // Invalid seek_step_secs sanitizes to 10; allowed values (5, 10, 15, 30) survive.
        let bad_step: UserSettings = serde_json::from_str(r#"{"seek_step_secs":42}"#).unwrap();
        assert_eq!(bad_step.seek_step_secs, 10);
        for step in ALLOWED_SEEK_STEPS {
            let valid: UserSettings =
                serde_json::from_str(&format!(r#"{{"seek_step_secs":{step}}}"#)).unwrap();
            assert_eq!(valid.seek_step_secs, step);
        }

        let to_save = UserSettings {
            seek_step_secs: 99,
            debrid_provider: Some("RealDebrid".to_string()),
            debrid_api_key: Some("rd_secret_key".to_string()),
            tiny_storage_mode: true,
            ..Default::default()
        };
        store.save_settings(p1, &to_save).unwrap();
        let loaded = store.get_settings(p1).unwrap();
        assert_eq!(loaded.seek_step_secs, 10);
        assert_eq!(loaded.debrid_provider.as_deref(), Some("RealDebrid"));
        assert_eq!(loaded.debrid_api_key.as_deref(), Some("rd_secret_key"));
        assert!(loaded.tiny_storage_mode);
    }

    #[test]
    fn source_health_roundtrip_and_scoring() {
        let store = VelvetStore::open_in_memory().unwrap();

        store.record_source_health("NTb", true, Some(800.0)).unwrap();
        store.record_source_health("NTb", true, Some(1200.0)).unwrap();
        store.record_source_health("SLOW", true, Some(4500.0)).unwrap();
        store.record_source_health("BAD", false, None).unwrap();
        store.record_source_health("BAD", false, None).unwrap();

        let entries = store.list_source_health().unwrap();
        let ntb = entries.iter().find(|e| e.key == "NTb").unwrap();
        assert_eq!(ntb.successes, 2);
        assert_eq!(ntb.stalls, 0);
        assert!((ntb.avg_ttff_ms - 1000.0).abs() < 1e-6);

        let scores = store.list_source_health_scores().unwrap();
        assert!(scores["NTb"] > scores["SLOW"]);
        assert!(scores["NTb"] > 0.0);
        assert!(scores["BAD"] < 0.0);
    }

    #[test]
    fn show_intros_and_fingerprints_roundtrip() {
        let store = VelvetStore::open_in_memory().unwrap();
        let segments = vec![
            MediaSegment {
                kind: SegmentKind::Recap,
                start_ms: 0,
                end_ms: 28_500,
                source: SegmentSource::TheIntroDb,
            },
            MediaSegment {
                kind: SegmentKind::Intro,
                start_ms: 92_000,
                end_ms: 181_000,
                source: SegmentSource::Chapters,
            },
            MediaSegment {
                kind: SegmentKind::Credits,
                start_ms: 1_320_000,
                end_ms: 0,
                source: SegmentSource::TheIntroDb,
            },
        ];

        store.put_show_intros(1396, 1, 1, &segments).unwrap();
        let loaded = store.get_show_intros(1396, 1, 1).unwrap();
        assert_eq!(loaded, segments);
        assert!(store.get_show_intros(1396, 1, 2).unwrap().is_empty());

        // Fingerprint blob roundtrip per show
        let fp = vec![0x1234_5678, 0xDEAD_BEEF, 0x0000_0042];
        store.put_show_fingerprint(1396, &fp, 11_025).unwrap();
        let got_fp = store.get_show_fingerprint(1396).unwrap().expect("fp hit");
        assert_eq!(got_fp.tmdb_id, 1396);
        assert_eq!(got_fp.fingerprint, fp);
        assert_eq!(got_fp.sample_rate, 11_025);
        assert!(store.get_show_fingerprint(9999).unwrap().is_none());
    }

    #[test]
    fn harbor_settings_defaults_sanitization_and_roundtrip() {
        let store = VelvetStore::open_in_memory().unwrap();

        // Fresh DB returns canonical HarborSettings defaults
        let defaults = store.load_harbor_settings().unwrap();
        assert_eq!(defaults.play_behavior, "auto_best");
        assert!(defaults.show_skip_button);
        assert!(!defaults.auto_skip_intros);
        assert_eq!(defaults.auto_hide_skip_secs, 10);
        assert_eq!(defaults.default_volume, 100);
        assert_eq!(defaults.sub_font_size, 42);
        assert_eq!(defaults.sub_color, "#FFFFFF");
        assert_eq!(defaults.sub_bg_opacity, 55);
        assert_eq!(defaults.sub_outline_size, 2);
        assert_eq!(defaults.sub_vertical_margin, 36);
        assert!(defaults.exclude_cam_ts);
        assert_eq!(defaults.max_stream_gb, 0.0);
        assert_eq!(defaults.prefer_codec, "auto");
        assert!(defaults.prefer_hdr);
        assert_eq!(defaults.p2p_max_concurrent, 2);
        assert_eq!(defaults.p2p_peer_limit, 64);
        assert_eq!(defaults.surface_theme, "pure_black");
        assert_eq!(defaults.accent_color_hex, "#E50914");
        assert_eq!(defaults.ui_scale_pct, 100);
        assert_eq!(defaults.cache_ttl_hours, 168);
        assert!(!defaults.delete_after_watch);
        assert!(defaults.check_updates_opt_in);

        // Partial legacy JSON deserializes cleanly with #[serde(default)]
        let partial: HarborSettings =
            serde_json::from_str(r#"{"play_behavior":"ask_source","pic_brightness":12}"#).unwrap();
        assert_eq!(partial.play_behavior, "ask_source");
        assert_eq!(partial.pic_brightness, 12);
        assert_eq!(partial.default_volume, 100);
        assert_eq!(partial.cache_ttl_hours, 168);

        // Mutate, clamp out-of-range fields, save, and roundtrip
        let mut custom = HarborSettings {
            play_behavior: "ask_source".to_string(),
            auto_skip_intros: true,
            shader_preset: "anime4k_high".to_string(),
            pic_brightness: 99,
            pic_contrast: -99,
            default_volume: 150,
            sub_bg_opacity: 200,
            sub_outline_size: 9,
            max_stream_gb: 12.5,
            prefer_codec: "hevc".to_string(),
            surface_theme: "harbor_charcoal".to_string(),
            cache_ttl_hours: 24,
            delete_after_watch: true,
            ..Default::default()
        };
        custom
            .shortcut_overrides
            .insert("play_pause".to_string(), "Space".to_string());
        custom
            .shortcut_overrides
            .insert("mute".to_string(), "M".to_string());

        store.save_harbor_settings(&custom).unwrap();
        let loaded = store.load_harbor_settings().unwrap();
        assert_eq!(loaded.play_behavior, "ask_source");
        assert!(loaded.auto_skip_intros);
        assert_eq!(loaded.shader_preset, "anime4k_high");
        assert_eq!(loaded.pic_brightness, 50);
        assert_eq!(loaded.pic_contrast, -50);
        assert_eq!(loaded.default_volume, 150);
        assert_eq!(loaded.sub_bg_opacity, 100);
        assert_eq!(loaded.sub_outline_size, 5);
        assert_eq!(loaded.max_stream_gb, 12.5);
        assert_eq!(loaded.prefer_codec, "hevc");
        assert_eq!(loaded.surface_theme, "cinema_obsidian");
        assert_eq!(loaded.cache_ttl_hours, 24);
        assert!(loaded.delete_after_watch);
        assert_eq!(
            loaded.shortcut_overrides.get("play_pause").map(String::as_str),
            Some("Space")
        );
        assert_eq!(
            loaded.shortcut_overrides.get("mute").map(String::as_str),
            Some("M")
        );

        // Values above 200 clamp to 200
        custom.default_volume = 250;
        store.save_harbor_settings(&custom).unwrap();
        let clamped = store.load_harbor_settings().unwrap();
        assert_eq!(clamped.default_volume, 200);
    }

    #[test]
    fn harbor_settings_http_backends_sqlite_roundtrip_and_legacy_backcompat() {
        let store = VelvetStore::open_in_memory().unwrap();

        // Simulate a legacy SQLite row saved prior to M9 (no http_* keys).
        {
            let conn = store.conn.lock().unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO harbor_settings (id, settings_json, updated_at)
                 VALUES (1, ?1, 100)",
                rusqlite::params![r#"{"play_behavior":"auto_best","prefer_codec":"hevc"}"#],
            )
            .unwrap();
        }
        let legacy = store.load_harbor_settings().unwrap();
        assert_eq!(legacy.prefer_codec, "hevc");
        assert!(!legacy.http_streams_enabled);
        assert!(!legacy.prefer_4k_debrid_over_http);
        assert!(legacy.http_auto_sort_by_latency);
        assert!(legacy.http_backends.is_empty());

        // Save M9 HTTP backend ladder and verify full SQLite JSON roundtrip.
        let m9 = HarborSettings {
            http_streams_enabled: true,
            prefer_4k_debrid_over_http: true,
            http_auto_sort_by_latency: false,
            http_backends: vec![
                crate::models::HttpBackendConfig {
                    id: "b1".to_string(),
                    name: "Nuvio Primary".to_string(),
                    url: "https://nuvio.example.com".to_string(),
                    kind: "Nuvio".to_string(),
                    enabled: true,
                },
                crate::models::HttpBackendConfig {
                    id: "b2".to_string(),
                    name: "AIOStreams Backup".to_string(),
                    url: "https://aiostreams.example.com/cfg".to_string(),
                    kind: "AIOStreams".to_string(),
                    enabled: false,
                },
            ],
            ..Default::default()
        };
        store.save_harbor_settings(&m9).unwrap();

        let loaded = store.load_harbor_settings().unwrap();
        assert!(loaded.http_streams_enabled);
        assert!(loaded.prefer_4k_debrid_over_http);
        assert!(!loaded.http_auto_sort_by_latency);
        assert_eq!(loaded.http_backends, m9.http_backends);

        // ensure_builtin_http_backends seeds missing defaults once without clobbering user entries.
        let mut seeded = HarborSettings::default();
        assert!(store.ensure_builtin_http_backends(&mut seeded).unwrap());
        assert!(seeded.http_streams_enabled);
        assert_eq!(
            seeded.http_backends.len(),
            crate::http_addon::builtin_http_backends().len()
        );
        // Second call respects user edits/removals and does not re-seed.
        seeded.http_backends.remove(0);
        assert!(!store.ensure_builtin_http_backends(&mut seeded).unwrap());

        // v1-seeded DB upgrades to v2 by appending only missing native:// routes without
        // resurrecting deleted v1 Stremio addons.
        let v1_dir = temp_dir("v1_to_v2_native");
        let v1_store = VelvetStore::open_in_dir(&v1_dir).unwrap();
        {
            let conn = v1_store.lock_conn();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('builtin_http_backends_v1', '1')",
                [],
            )
            .unwrap();
        }
        let mut v1_harbor = HarborSettings {
            http_streams_enabled: true,
            http_backends: vec![crate::models::HttpBackendConfig {
                id: "builtin-plaviohd".to_string(),
                name: "PlavioHD".to_string(),
                url: "https://hd.plavio.site/custom".to_string(),
                kind: "Stremio HTTP".to_string(),
                enabled: true,
            }],
            ..Default::default()
        };
        assert!(v1_store.ensure_builtin_http_backends(&mut v1_harbor).unwrap());
        assert_eq!(v1_harbor.http_backends.len(), 1 + 3);
        assert_eq!(v1_harbor.http_backends[0].id, "builtin-plaviohd");
        assert!(v1_harbor.http_backends[1..]
            .iter()
            .all(|b| crate::http_addon::is_native_backend_url(&b.url)));
        // Idempotent on second call.
        assert!(!v1_store.ensure_builtin_http_backends(&mut v1_harbor).unwrap());

        // v2-seeded DB prunes retired bollyflix, soapertv, vixsrc entries once.
        let v2_dir = temp_dir("v2_to_v3_prune");
        let v2_store = VelvetStore::open_in_dir(&v2_dir).unwrap();
        {
            let conn = v2_store.lock_conn();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('builtin_http_backends_v1', '1')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO app_state (key, value) VALUES ('builtin_http_backends_v2', '1')",
                [],
            )
            .unwrap();
        }
        let mut v2_harbor = HarborSettings {
            http_streams_enabled: true,
            http_backends: vec![
                crate::models::HttpBackendConfig {
                    id: "native-4khdhub".to_string(),
                    name: "4KHDHub".to_string(),
                    url: "native://4khdhub".to_string(),
                    kind: "Native CDN".to_string(),
                    enabled: true,
                },
                crate::models::HttpBackendConfig {
                    id: "native-bollyflix".to_string(),
                    name: "BollyFlix".to_string(),
                    url: "native://bollyflix".to_string(),
                    kind: "Native CDN".to_string(),
                    enabled: false,
                },
                crate::models::HttpBackendConfig {
                    id: "native-soapertv".to_string(),
                    name: "SoaperTV".to_string(),
                    url: "native://soapertv".to_string(),
                    kind: "Native CDN".to_string(),
                    enabled: false,
                },
                crate::models::HttpBackendConfig {
                    id: "native-vixsrc".to_string(),
                    name: "VixSrc".to_string(),
                    url: "native://vixsrc".to_string(),
                    kind: "Native CDN".to_string(),
                    enabled: false,
                },
            ],
            ..Default::default()
        };
        assert!(v2_store.ensure_builtin_http_backends(&mut v2_harbor).unwrap());
        assert_eq!(v2_harbor.http_backends.len(), 1);
        assert_eq!(v2_harbor.http_backends[0].id, "native-4khdhub");
        assert!(!v2_store.ensure_builtin_http_backends(&mut v2_harbor).unwrap());
    }

    #[test]
    fn profile_custom_avatar_and_bg_persistence_and_v4_migration() {
        let dir = temp_dir("v4_to_v5_avatar");
        let db_path = dir.join("velvet.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE profiles (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    avatar_id INTEGER NOT NULL DEFAULT 0,
                    accent_hex TEXT NOT NULL DEFAULT '#E50914',
                    pin_hash TEXT,
                    maturity_level TEXT NOT NULL DEFAULT 'Adults',
                    preferred_ui_lang TEXT NOT NULL DEFAULT 'en',
                    preferred_sub_lang TEXT,
                    preferred_audio_lang TEXT NOT NULL DEFAULT 'Original',
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE profile_settings (
                    profile_id INTEGER PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
                    settings_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 INSERT INTO profiles (name, created_at, updated_at) VALUES ('Existing', 100, 100);
                 INSERT INTO profile_settings (profile_id, settings_json, updated_at) VALUES (1, '{}', 100);
                 PRAGMA user_version = 4;",
            )
            .unwrap();
        }

        let store = VelvetStore::open_in_dir(&dir).expect("migrate v4 -> v5");
        let profiles = store.list_profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].custom_avatar_path, None);
        assert_eq!(profiles[0].avatar_bg_hex, None);

        store
            .update_profile_avatar(
                profiles[0].id,
                3,
                Some("D:\\Avatars\\me.png"),
                Some("#1E293B"),
            )
            .unwrap();
        let updated = store.get_profile(profiles[0].id).unwrap().unwrap();
        assert_eq!(updated.avatar_id, 3);
        assert_eq!(
            updated.custom_avatar_path.as_deref(),
            Some("D:\\Avatars\\me.png")
        );
        assert_eq!(updated.avatar_bg_hex.as_deref(), Some("#1E293B"));

        // Clearing custom avatar path persists cleanly
        store
            .update_profile_avatar(profiles[0].id, 1, None, None)
            .unwrap();
        let cleared = store.get_profile(profiles[0].id).unwrap().unwrap();
        assert_eq!(cleared.avatar_id, 1);
        assert_eq!(cleared.custom_avatar_path, None);
        assert_eq!(cleared.avatar_bg_hex, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn velvet_backup_export_import_roundtrip_and_validation() {
        let src = VelvetStore::open_in_memory().unwrap();
        let p1 = src.list_profiles().unwrap()[0].id;
        src.update_profile_avatar(p1, 2, Some("/tmp/p1.png"), Some("#0F172A"))
            .unwrap();

        let p2 = src
            .create_profile(CreateProfileInput {
                name: "Cinema".to_string(),
                avatar_id: 4,
                accent_hex: "#8B5CF6".to_string(),
                ..Default::default()
            })
            .unwrap();
        let movie = sample_item(438631, "Dune");
        src.toggle_watchlist(p2.id, &movie).unwrap();
        src.set_rating(p2.id, &movie, Some(UserRating::Love)).unwrap();

        let harbor = HarborSettings {
            surface_theme: "harbor_charcoal".to_string(),
            cache_ttl_hours: 12,
            prefer_codec: "av1".to_string(),
            ..Default::default()
        };
        src.save_harbor_settings(&harbor).unwrap();

        let json = src.export_backup_json().unwrap();

        // Reject invalid JSON and unsupported versions
        let dst = VelvetStore::open_in_memory().unwrap();
        assert!(dst.import_backup_json("{not json").is_err());
        assert!(
            dst.import_backup_json(r#"{"version":999,"exported_at_unix":0}"#)
                .is_err()
        );

        let count = dst.import_backup_json(&json).unwrap();
        // 2 profiles + 1 watchlist item + 1 rating = 4
        assert_eq!(count, 4);

        let restored_harbor = dst.load_harbor_settings().unwrap();
        assert_eq!(restored_harbor.surface_theme, "cinema_obsidian");
        assert_eq!(restored_harbor.cache_ttl_hours, 12);
        assert_eq!(restored_harbor.prefer_codec, "av1");

        let dst_profiles = dst.list_profiles().unwrap();
        assert_eq!(dst_profiles.len(), 2);
        let rp1 = dst_profiles.iter().find(|p| p.name == "Profile 1").unwrap();
        assert_eq!(rp1.avatar_id, 2);
        assert_eq!(rp1.custom_avatar_path.as_deref(), Some("/tmp/p1.png"));
        assert_eq!(rp1.avatar_bg_hex.as_deref(), Some("#0F172A"));

        let rp2 = dst_profiles.iter().find(|p| p.name == "Cinema").unwrap();
        assert_eq!(rp2.avatar_id, 4);
        let wl = dst.get_watchlist(rp2.id).unwrap();
        assert_eq!(wl.len(), 1);
        assert_eq!(wl[0].id, 438631);
        assert_eq!(
            dst.get_rating(rp2.id, "movie", 438631).unwrap(),
            Some(UserRating::Love)
        );
    }

    #[test]
    fn latest_show_progress_returns_most_recently_watched_episode() {
        let store = VelvetStore::open_in_memory().unwrap();
        let profile_id = store.list_profiles().unwrap()[0].id;
        let mut show = sample_item(1396, "Breaking Bad");
        show.media_type = "tv".to_string();

        assert!(store.latest_show_progress(profile_id, 1396).unwrap().is_none());

        store
            .record_watch(profile_id, &show, Some(1), Some(1), 2800.0, 2900.0)
            .unwrap();
        store
            .record_watch(profile_id, &show, Some(1), Some(2), 2850.0, 2900.0)
            .unwrap();
        store
            .record_watch(profile_id, &show, Some(1), Some(3), 2890.0, 2900.0)
            .unwrap();
        store
            .record_watch(profile_id, &show, Some(1), Some(4), 1245.5, 2900.0)
            .unwrap();

        let latest = store
            .latest_show_progress(profile_id, 1396)
            .unwrap()
            .expect("expected latest show progress");
        assert_eq!(latest.item.id, 1396);
        assert_eq!(latest.season, Some(1));
        assert_eq!(latest.episode, Some(4));
        assert!((latest.position_secs - 1245.5).abs() < 0.01);
        assert!((latest.duration_secs - 2900.0).abs() < 0.01);
        assert!(store.latest_show_progress(profile_id, 99999).unwrap().is_none());
    }

    #[test]
    fn forward_v1_migration_creates_backup_and_prunes_old_baks() {
        let dir = temp_dir("v1_to_v5_bak");
        let db_path = dir.join("velvet.db");

        // Pre-seed 3 existing backups so adding v1.bak exceeds MAX_PRE_MIGRATION_BACKUPS (3).
        std::fs::write(dir.join("velvet.db.v0.bak"), b"old0").unwrap();
        std::fs::write(dir.join("velvet.db.v2.bak"), b"old2").unwrap();
        std::fs::write(dir.join("velvet.db.v3.bak"), b"old3").unwrap();
        // Set v0 older than v2/v3 so v0 is deterministically pruned.
        let older = SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::OpenOptions::new()
            .write(true)
            .open(dir.join("velvet.db.v0.bak"))
            .unwrap()
            .set_modified(older)
            .unwrap();

        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE profiles (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    avatar_id INTEGER NOT NULL DEFAULT 0,
                    accent_hex TEXT NOT NULL DEFAULT '#E50914',
                    pin_hash TEXT,
                    maturity_level TEXT NOT NULL DEFAULT 'Adults',
                    preferred_ui_lang TEXT NOT NULL DEFAULT 'en',
                    preferred_sub_lang TEXT,
                    preferred_audio_lang TEXT NOT NULL DEFAULT 'Original',
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE profile_settings (
                    profile_id INTEGER PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
                    settings_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE watch_history (
                    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                    media_type TEXT NOT NULL,
                    media_id INTEGER NOT NULL,
                    item_json TEXT NOT NULL,
                    season INTEGER,
                    episode INTEGER,
                    position_secs REAL NOT NULL,
                    duration_secs REAL NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (profile_id, media_type, media_id)
                 );
                 CREATE TABLE watchlist (
                    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                    media_type TEXT NOT NULL,
                    media_id INTEGER NOT NULL,
                    item_json TEXT NOT NULL,
                    added_at INTEGER NOT NULL,
                    PRIMARY KEY (profile_id, media_type, media_id)
                 );
                 CREATE TABLE resume_points (
                    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                    resume_key TEXT NOT NULL,
                    position_secs REAL NOT NULL,
                    duration_secs REAL NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (profile_id, resume_key)
                 );
                 CREATE TABLE title_audio_prefs (
                    profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
                    media_type TEXT NOT NULL,
                    media_id INTEGER NOT NULL,
                    audio_lang TEXT NOT NULL,
                    updated_at INTEGER NOT NULL,
                    PRIMARY KEY (profile_id, media_type, media_id)
                 );
                 CREATE TABLE certification_cache (
                    media_type TEXT NOT NULL,
                    media_id INTEGER NOT NULL,
                    certification TEXT,
                    fetched_at INTEGER NOT NULL,
                    PRIMARY KEY (media_type, media_id)
                 );
                 INSERT INTO profiles (name, created_at, updated_at) VALUES ('V1 Pioneer', 50, 50);
                 INSERT INTO profile_settings (profile_id, settings_json, updated_at) VALUES (1, '{}', 50);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        let store = VelvetStore::open_in_dir(&dir).expect("migrate v1 -> v5");
        {
            let conn = store.lock_conn();
            let ver: i32 = conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(ver, SCHEMA_VERSION);
        }

        let profiles = store.list_profiles().unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].name, "V1 Pioneer");

        // Pre-migration backup exists and is a valid v1 SQLite copy.
        let v1_bak = dir.join("velvet.db.v1.bak");
        assert!(v1_bak.exists(), "expected velvet.db.v1.bak to be created");
        assert!(!dir.join("velvet.db.v1.bak.tmp").exists());
        {
            let bak_conn = Connection::open(&v1_bak).unwrap();
            let bak_ver: i32 = bak_conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(bak_ver, 1);
        }

        // Pruned to at most 3 .bak files; oldest (v0) removed.
        let bak_count = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| parse_backup_version(n).is_some())
            })
            .count();
        assert_eq!(bak_count, MAX_PRE_MIGRATION_BACKUPS);
        assert!(!dir.join("velvet.db.v0.bak").exists());

        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn future_schema_version_is_rejected_without_corruption() {
        let dir = temp_dir("future_schema");
        let db_path = dir.join("velvet.db");
        let future_ver = SCHEMA_VERSION + 5;

        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(&format!(
                "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 INSERT INTO app_state (key, value) VALUES ('future_sentinel', 'intact');
                 PRAGMA user_version = {future_ver};"
            ))
            .unwrap();
        }

        let err = match VelvetStore::open_in_dir(&dir) {
            Ok(_) => panic!("future schema version must fail cleanly"),
            Err(err) => err,
        };
        let msg = err.to_string();
        assert!(msg.contains(&future_ver.to_string()), "unexpected error: {msg}");
        assert!(msg.contains(&SCHEMA_VERSION.to_string()));
        assert!(!dir.join(format!("velvet.db.v{future_ver}.bak")).exists());

        // Verify original DB and sentinel remain completely untouched.
        {
            let conn = Connection::open(&db_path).unwrap();
            let ver: i32 = conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(ver, future_ver);
            let sentinel: String = conn
                .query_row(
                    "SELECT value FROM app_state WHERE key = 'future_sentinel'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(sentinel, "intact");
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wal_checkpoint_and_uncheckpointed_crash_reopen_recovery() {
        let dir = temp_dir("wal_crash");
        let crash_dir = temp_dir("wal_crash_recovery");
        let item = sample_item(157336, "Interstellar");

        {
            let store = VelvetStore::open_in_dir(&dir).unwrap();
            let p1 = store.list_profiles().unwrap()[0].id;
            // Disable auto-checkpoint so writes stay in -wal until explicitly checkpointed.
            {
                let conn = store.lock_conn();
                conn.execute_batch("PRAGMA wal_autocheckpoint = 0;").unwrap();
            }

            store.toggle_watchlist(p1, &item).unwrap();
            store
                .record_watch(p1, &item, None, None, 420.5, 10_140.0)
                .unwrap();
            store.set_rating(p1, &item, Some(UserRating::Love)).unwrap();

            // Copy DB + uncheckpointed WAL to simulate abrupt crash before Drop/TRUNCATE.
            let wal_src = dir.join("velvet.db-wal");
            assert!(wal_src.exists() && std::fs::metadata(&wal_src).unwrap().len() > 0);
            std::fs::copy(dir.join("velvet.db"), crash_dir.join("velvet.db")).unwrap();
            std::fs::copy(&wal_src, crash_dir.join("velvet.db-wal")).unwrap();
            let shm_src = dir.join("velvet.db-shm");
            if shm_src.exists() {
                let _ = std::fs::copy(&shm_src, crash_dir.join("velvet.db-shm"));
            }

            // Test PASSIVE then TRUNCATE checkpointing on live store.
            store.checkpoint_wal(false).unwrap();
            store.checkpoint_wal(true).unwrap();
            let wal_len_after = std::fs::metadata(&wal_src).map(|m| m.len()).unwrap_or(0);
            assert_eq!(wal_len_after, 0);
        }

        // Reopen crashed copy (no Drop ran on it) and verify WAL replay preserved all writes.
        let recovered = VelvetStore::open_in_dir(&crash_dir).unwrap();
        let p1 = recovered.list_profiles().unwrap()[0].id;
        assert_eq!(recovered.get_watchlist(p1).unwrap().len(), 1);
        assert_eq!(
            recovered.get_rating(p1, "movie", item.id).unwrap(),
            Some(UserRating::Love)
        );
        let resume = recovered.get_resume_map(p1).unwrap();
        assert_eq!(resume.get("movie:157336:0:0"), Some(&(420.5, 10_140.0)));
        drop(recovered);

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&crash_dir);
    }

    #[test]
    fn remove_history_item_deletes_movie_and_tv_resume_points() {
        let dir = temp_dir("remove_history");
        let store = VelvetStore::open_in_dir(&dir).unwrap();
        let pid = store.list_profiles().unwrap()[0].id;

        let movie = sample_item(475557, "Joker");
        let mut tv = sample_item(256726, "Tantara");
        tv.media_type = "tv".to_string();

        store.record_watch(pid, &movie, None, None, 120.0, 7200.0).unwrap();
        store.record_watch(pid, &tv, Some(1), Some(2), 450.0, 3200.0).unwrap();
        assert_eq!(store.get_history(pid).unwrap().len(), 2);

        store.remove_history_item(pid, "movie", movie.id).unwrap();
        let hist = store.get_history(pid).unwrap();
        assert_eq!(hist.len(), 1);
        assert_eq!(hist[0].item.id, tv.id);
        let resume = store.get_resume_map(pid).unwrap();
        assert!(!resume.contains_key("movie:475557:0:0"));
        assert!(resume.contains_key("tv:256726:1:2"));

        store.remove_history_item(pid, "tv", tv.id).unwrap();
        assert!(store.get_history(pid).unwrap().is_empty());
        assert!(!store.get_resume_map(pid).unwrap().contains_key("tv:256726:1:2"));

        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrate_v5_to_v6_preserves_data_and_downloads_crud_works() {
        let dir = temp_dir("v5_to_v6");
        let db_path = dir.join("velvet.db");
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE profiles (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    name TEXT NOT NULL,
                    avatar_id INTEGER NOT NULL DEFAULT 0,
                    accent_hex TEXT NOT NULL DEFAULT '#E50914',
                    pin_hash TEXT,
                    maturity_level TEXT NOT NULL DEFAULT 'adults',
                    preferred_ui_lang TEXT NOT NULL DEFAULT 'en',
                    preferred_sub_lang TEXT,
                    preferred_audio_lang TEXT NOT NULL DEFAULT 'en',
                    custom_avatar_path TEXT,
                    avatar_bg_hex TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE profile_settings (
                    profile_id INTEGER PRIMARY KEY,
                    settings_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE harbor_settings (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    settings_json TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 INSERT INTO profiles (name, created_at, updated_at) VALUES ('Existing', 10, 10);
                 INSERT INTO profile_settings (profile_id, settings_json, updated_at) VALUES (1, '{}', 10);
                 INSERT INTO harbor_settings (id, settings_json, updated_at) VALUES (1, '{}', 10);
                 PRAGMA user_version = 5;",
            )
            .unwrap();
        }

        let store = VelvetStore::open_in_dir(&dir).expect("migrate v5 -> v6");
        {
            let conn = store.lock_conn();
            let ver: i32 = conn
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            assert_eq!(ver, SCHEMA_VERSION);
            assert_eq!(ver, 6);
        }
        assert_eq!(store.list_profiles().unwrap()[0].name, "Existing");
        let harbor = store.load_harbor_settings().unwrap();
        assert_eq!(harbor.download_max_concurrent, 2);
        assert!(harbor.download_auto_subtitles);
        assert!(!harbor.download_delete_after_watch);

        let rec = DownloadRecord {
            id: "movie:27205".to_string(),
            tmdb_id: 27205,
            imdb_id: Some("tt1375666".to_string()),
            media_type: "movie".to_string(),
            title: "Inception".to_string(),
            year: Some(2010),
            season: None,
            episode: None,
            episode_title: None,
            source_kind: DownloadKind::Http,
            quality: "1080p".to_string(),
            codec: Some("HEVC".to_string()),
            hdr: Some("HDR10".to_string()),
            audio: Some("AAC".to_string()),
            provider: "CDN".to_string(),
            release_label: Some("Inception.2010.1080p".to_string()),
            source_url: Some("https://example.com/a.mkv".to_string()),
            http_headers: vec![("Referer".to_string(), "https://example.com".to_string())],
            info_hash: None,
            file_idx: None,
            trackers: Vec::new(),
            status: DownloadStatus::Downloading,
            downloaded_bytes: 1024,
            total_bytes: Some(4096),
            etag: Some("\"e1\"".to_string()),
            last_modified: None,
            staging_path: Some("/tmp/a.part".to_string()),
            final_path: None,
            subtitle_paths: Vec::new(),
            poster_path: None,
            still_path: None,
            error_message: None,
            retry_count: 0,
            added_at: 100,
            completed_at: None,
            last_played_at: None,
            file_missing: false,
            speed_bps: 0,
            eta_secs: None,
        };
        store.upsert_download(&rec).unwrap();
        assert_eq!(store.list_downloads().unwrap().len(), 1);
        assert_eq!(store.reset_active_downloads_to_paused().unwrap(), 1);
        assert_eq!(store.list_downloads().unwrap()[0].status, DownloadStatus::Paused);

        store
            .update_download_progress(&rec.id, 2048, Some(4096), Some("\"e2\""), None)
            .unwrap();
        let after_prog = store.list_downloads().unwrap();
        assert_eq!(after_prog[0].downloaded_bytes, 2048);
        assert_eq!(after_prog[0].etag.as_deref(), Some("\"e2\""));

        store
            .update_download_status(
                &rec.id,
                DownloadStatus::Completed,
                None,
                Some("/dl/Movies/Inception (2010)/Inception (2010).mkv"),
                Some(200),
            )
            .unwrap();
        let found = store
            .find_completed_download(27205, "movie", None, None)
            .unwrap()
            .expect("completed movie found");
        assert_eq!(found.completed_at, Some(200));

        store.delete_download_row(&rec.id).unwrap();
        assert!(store.list_downloads().unwrap().is_empty());

        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
