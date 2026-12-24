use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use librqbit::api::TorrentIdOrHash;
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session, SessionOptions};
use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderMap, HeaderName, HeaderValue, IF_RANGE, LAST_MODIFIED, RANGE};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Mutex, Notify, RwLock, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

use crate::cache::available_disk_space_bytes;
use crate::store::VelvetStore;
use crate::subtitles::SubtitleClient;

/// Minimum free disk space required on the download target volume (2 GiB).
pub const MIN_FREE_SPACE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const STAGING_DIR_NAME: &str = ".velvet-staging";
const META_DIR_NAME: &str = ".velvet-meta";
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(250);
const P2P_POLL_INTERVAL: Duration = Duration::from_millis(500);
const MAX_SEGMENT_CHARS: usize = 120;
const KNOWN_VIDEO_EXTS: &[&str] = &["mkv", "mp4", "webm", "avi", "mov", "m4v", "ts"];

const DEFAULT_TRACKERS: &[&str] = &[
    "udp://tracker.opentrackr.org:1337/announce",
    "udp://open.demonii.com:1337/announce",
    "udp://open.stealth.si:80/announce",
    "udp://tracker.torrent.eu.org:451/announce",
    "udp://exodus.desync.com:6969/announce",
    "udp://tracker.dler.org:6969/announce",
    "udp://tracker.bittor.pw:1337/announce",
    "udp://explodie.org:6969/announce",
    "udp://tracker.tiny-vps.com:6969/announce",
    "udp://tracker.moeking.me:6969/announce",
    "udp://p4p.arenabg.com:1337/announce",
    "udp://tracker.theoks.net:6969/announce",
    "udp://retracker01-msk-virt.corbina.net:80/announce",
    "http://tracker.opentrackr.org:1337/announce",
    "https://tracker.tamersunion.org:443/announce",
    "https://tracker.gbitt.info:443/announce",
];

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

pub type DownloadId = String;

pub type RefreshUrlFn = Arc<
    dyn Fn(DownloadRecord) -> Pin<Box<dyn Future<Output = Option<(String, Vec<(String, String)>)>> + Send>>
        + Send
        + Sync,
>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadKind {
    Http,
    Debrid,
    P2p,
}

impl DownloadKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Debrid => "debrid",
            Self::P2p => "p2p",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "debrid" => Self::Debrid,
            "p2p" | "torrent" => Self::P2p,
            _ => Self::Http,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Http => "CDN",
            Self::Debrid => "Debrid",
            Self::P2p => "P2P",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadStatus {
    Queued,
    Downloading,
    Paused,
    Completed,
    Failed,
}

impl DownloadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Downloading => "downloading",
            Self::Paused => "paused",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "queued" => Self::Queued,
            "downloading" => Self::Downloading,
            "paused" => Self::Paused,
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => Self::Paused,
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Queued | Self::Downloading)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubtitleSidecar {
    pub lang: String,
    pub label: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadRecord {
    pub id: DownloadId,
    pub tmdb_id: u64,
    pub imdb_id: Option<String>,
    /// `"movie"` | `"tv"` | `"anime"`
    pub media_type: String,
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
    pub source_kind: DownloadKind,
    pub quality: String,
    pub codec: Option<String>,
    pub hdr: Option<String>,
    pub audio: Option<String>,
    pub provider: String,
    pub release_label: Option<String>,
    pub source_url: Option<String>,
    #[serde(default)]
    pub http_headers: Vec<(String, String)>,
    pub info_hash: Option<String>,
    pub file_idx: Option<usize>,
    #[serde(default)]
    pub trackers: Vec<String>,
    pub status: DownloadStatus,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub staging_path: Option<String>,
    pub final_path: Option<String>,
    #[serde(default)]
    pub subtitle_paths: Vec<SubtitleSidecar>,
    pub poster_path: Option<String>,
    pub still_path: Option<String>,
    pub error_message: Option<String>,
    pub retry_count: u32,
    pub added_at: u64,
    pub completed_at: Option<u64>,
    pub last_played_at: Option<u64>,
    /// Runtime-verified flag set when a `Completed` row's `final_path` is absent on disk.
    #[serde(default)]
    pub file_missing: bool,
    /// Ephemeral live transfer speed (bytes/sec), not persisted to SQLite.
    #[serde(skip)]
    pub speed_bps: u64,
    /// Ephemeral estimated seconds remaining, not persisted to SQLite.
    #[serde(skip)]
    pub eta_secs: Option<u64>,
}

impl DownloadRecord {
    pub fn progress_fraction(&self) -> f32 {
        match self.status {
            DownloadStatus::Completed => 1.0,
            _ => match self.total_bytes {
                Some(total) if total > 0 => (self.downloaded_bytes as f64 / total as f64).clamp(0.0, 1.0) as f32,
                _ => 0.0,
            },
        }
    }

    pub fn has_playable_file(&self) -> bool {
        self.status == DownloadStatus::Completed
            && !self.file_missing
            && self
                .final_path
                .as_deref()
                .is_some_and(|p| Path::new(p).exists())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadProgress {
    pub id: DownloadId,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub eta_secs: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub tmdb_id: u64,
    pub imdb_id: Option<String>,
    /// `"movie"` | `"tv"` | `"anime"`
    pub media_type: String,
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub episode_title: Option<String>,
    pub source_kind: DownloadKind,
    pub quality: String,
    pub codec: Option<String>,
    pub hdr: Option<String>,
    pub audio: Option<String>,
    pub provider: String,
    pub release_label: Option<String>,
    pub source_url: Option<String>,
    pub http_headers: Vec<(String, String)>,
    pub info_hash: Option<String>,
    pub file_idx: Option<usize>,
    pub trackers: Vec<String>,
    pub expected_bytes: Option<u64>,
    pub container_ext: Option<String>,
    pub poster_url: Option<String>,
    pub still_url: Option<String>,
    pub preferred_sub_langs: Vec<String>,
    pub auto_subtitles: bool,
}

impl DownloadRequest {
    pub fn deterministic_id(&self) -> DownloadId {
        make_download_id(self.tmdb_id, &self.media_type, self.season, self.episode)
    }

    pub fn media_key(&self) -> String {
        let mt = normalize_media_type(&self.media_type);
        format!("{mt}-{}", self.tmdb_id)
    }
}

#[derive(Debug, Clone)]
pub enum DownloadEvent {
    Added(DownloadRecord),
    Progress(DownloadProgress),
    Completed(DownloadRecord),
    Failed {
        id: DownloadId,
        error: String,
    },
    StateChanged {
        id: DownloadId,
        status: DownloadStatus,
        error: Option<String>,
    },
    Removed {
        id: DownloadId,
    },
}

pub fn normalize_media_type(raw: &str) -> &'static str {
    match raw.trim().to_ascii_lowercase().as_str() {
        "movie" | "film" => "movie",
        "anime" => "anime",
        _ => "tv",
    }
}

pub fn make_download_id(
    tmdb_id: u64,
    media_type: &str,
    season: Option<u32>,
    episode: Option<u32>,
) -> DownloadId {
    let mt = normalize_media_type(media_type);
    if mt == "movie" || (season.is_none() && episode.is_none()) {
        format!("movie:{tmdb_id}")
    } else {
        let s = season.unwrap_or(1);
        let e = episode.unwrap_or(1);
        format!("tv:{tmdb_id}:s{s:02}e{e:02}")
    }
}

/// Returns true if `url` points to an HLS playlist (`.m3u8`, ignoring query/fragment).
pub fn is_hls_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return false;
    }
    let without_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let path_part = without_frag.split('?').next().unwrap_or(without_frag);
    path_part.to_ascii_lowercase().ends_with(".m3u8")
}

/// Returns true if an HTTP `Content-Type` header indicates an HLS manifest.
pub fn is_hls_content_type(content_type: &str) -> bool {
    let lower = content_type.to_ascii_lowercase();
    lower.contains("application/vnd.apple.mpegurl") || lower.contains("application/x-mpegurl")
}

/// Default cross-platform download root: `~/Downloads/Velvet` (with fallbacks).
pub fn default_download_root() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::video_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Velvet")
}

/// Sanitizes a single path segment for Windows & Linux filesystems.
///
/// - Strips `<>:"/\|?*` and ASCII control chars.
/// - Collapses whitespace runs to single spaces and trims trailing dots/spaces.
/// - Prefixes Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`).
/// - Caps length at 120 UTF-8 characters (preserving known file extensions when present).
pub fn sanitize_path_segment(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut last_was_space = false;
    for ch in raw.chars() {
        let forbidden = ch.is_control()
            || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*');
        if forbidden {
            continue;
        }
        if ch.is_whitespace() {
            if !last_was_space && !cleaned.is_empty() {
                cleaned.push(' ');
                last_was_space = true;
            }
        } else {
            cleaned.push(ch);
            last_was_space = false;
        }
    }

    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        return "Untitled".to_string();
    }

    // Preserve extension if the segment looks like "<stem>.<ext>" with a short ASCII ext.
    let (stem, ext_with_dot) = split_filename_ext(trimmed);
    let stem_clean = stem.trim().trim_end_matches(['.', ' ']);
    let stem_safe = if stem_clean.is_empty() {
        "Untitled"
    } else {
        stem_clean
    };

    let stem_upper = stem_safe.to_ascii_uppercase();
    let needs_prefix = WINDOWS_RESERVED_NAMES.iter().any(|r| *r == stem_upper);
    let mut final_stem = if needs_prefix {
        format!("_{stem_safe}")
    } else {
        stem_safe.to_string()
    };

    let ext_chars = ext_with_dot.map(|e| e.chars().count()).unwrap_or(0);
    let max_stem_chars = MAX_SEGMENT_CHARS.saturating_sub(ext_chars).max(1);
    if final_stem.chars().count() > max_stem_chars {
        final_stem = final_stem
            .chars()
            .take(max_stem_chars)
            .collect::<String>()
            .trim_end_matches(['.', ' '])
            .to_string();
        if final_stem.is_empty() {
            final_stem = "Untitled".to_string();
        }
    }

    match ext_with_dot {
        Some(ext) => format!("{final_stem}{ext}"),
        None => final_stem,
    }
}

fn split_filename_ext(name: &str) -> (&str, Option<&str>) {
    if let Some(dot_idx) = name.rfind('.')
        && dot_idx > 0
    {
        let ext = &name[dot_idx + 1..];
        if (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return (&name[..dot_idx], Some(&name[dot_idx..]));
        }
    }
    (name, None)
}

fn normalize_video_ext(raw: &str) -> String {
    let cleaned = raw
        .trim()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    if KNOWN_VIDEO_EXTS.contains(&cleaned.as_str()) {
        cleaned
    } else {
        "mkv".to_string()
    }
}

fn infer_ext_from_url(url: &str) -> Option<String> {
    let path = url.split('#').next()?.split('?').next()?;
    let dot = path.rfind('.')?;
    let ext = path[dot + 1..].to_ascii_lowercase();
    if KNOWN_VIDEO_EXTS.contains(&ext.as_str()) {
        Some(ext)
    } else {
        None
    }
}

fn infer_subtitle_ext(url: &str, content: &str) -> &'static str {
    let path = url.split('#').next().unwrap_or(url).split('?').next().unwrap_or(url);
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".vtt") || content.trim_start().starts_with("WEBVTT") {
        "vtt"
    } else if lower.ends_with(".ass") || content.contains("[Script Info]") {
        "ass"
    } else if lower.ends_with(".ssa") {
        "ssa"
    } else {
        "srt"
    }
}

/// Computes the media-library relative path for a movie, show, or anime episode:
/// - Movie: `Movies/<Title (Year)>/<Title (Year)>.<ext>`
/// - Show:  `Shows/<Title (Year)>/Season 01/<Title> - S01E01.<ext>`
/// - Anime: `Anime/<Title (Year)>/Season 01/<Title> - S01E01.<ext>`
pub fn media_library_rel_path(req: &DownloadRequest, ext: &str) -> PathBuf {
    let safe_ext = normalize_video_ext(ext);
    let mt = normalize_media_type(&req.media_type);
    let title_part = sanitize_path_segment(&req.title);
    let folder_title = match req.year {
        Some(y) if y > 1800 => sanitize_path_segment(&format!("{title_part} ({y})")),
        _ => title_part.clone(),
    };

    if mt == "movie" {
        let filename = sanitize_path_segment(&format!("{folder_title}.{safe_ext}"));
        PathBuf::from("Movies").join(folder_title).join(filename)
    } else {
        let bucket = if mt == "anime" { "Anime" } else { "Shows" };
        let s = req.season.unwrap_or(1);
        let e = req.episode.unwrap_or(1);
        let season_dir = format!("Season {s:02}");
        let filename = sanitize_path_segment(&format!("{title_part} - S{s:02}E{e:02}.{safe_ext}"));
        PathBuf::from(bucket)
            .join(folder_title)
            .join(season_dir)
            .join(filename)
    }
}

/// Computes the sidecar subtitle path next to a video relative path: `<stem>.<lang>.<ext>`.
pub fn subtitle_sidecar_rel_path(video_rel: &Path, lang: &str, ext: &str) -> PathBuf {
    let parent = video_rel.parent().unwrap_or_else(|| Path::new(""));
    let stem = video_rel
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("video");
    let safe_lang: String = lang
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let lang_tag = if safe_lang.is_empty() {
        "und"
    } else {
        safe_lang.as_str()
    };
    let safe_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let ext_tag = if matches!(safe_ext.as_str(), "srt" | "vtt" | "ass" | "ssa") {
        safe_ext.as_str()
    } else {
        "srt"
    };
    parent.join(format!("{stem}.{lang_tag}.{ext_tag}"))
}

/// Ensures at least `MIN_FREE_SPACE_BYTES` (2 GiB) remain free on `root`'s volume
/// after accounting for `expected_bytes` (when known).
pub fn min_free_space_guard(root: &Path, expected_bytes: Option<u64>) -> Result<()> {
    let probe = find_existing_ancestor(root);
    let free = available_disk_space_bytes(&probe)?;
    min_free_space_guard_with_free(free, expected_bytes)
}

fn min_free_space_guard_with_free(free_bytes: u64, expected_bytes: Option<u64>) -> Result<()> {
    let needed = expected_bytes
        .unwrap_or(0)
        .saturating_add(MIN_FREE_SPACE_BYTES);
    if free_bytes < needed {
        let free_gb = free_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let need_gb = needed as f64 / (1024.0 * 1024.0 * 1024.0);
        bail!(
            "Insufficient disk space: {free_gb:.1} GB free, need at least {need_gb:.1} GB (keeping 2.0 GB reserve)"
        );
    }
    Ok(())
}

fn find_existing_ancestor(path: &Path) -> PathBuf {
    let mut cur = path;
    while !cur.exists() {
        match cur.parent() {
            Some(p) if !p.as_os_str().is_empty() => cur = p,
            _ => return PathBuf::from("."),
        }
    }
    cur.to_path_buf()
}

/// Recursively sums regular file sizes under `path` (best-effort, 0 if missing).
pub fn dir_size_bytes(path: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(path) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in rd.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&entry.path()));
        }
    }
    total
}

/// Moves `src` to `dst`, preferring atomic rename and falling back to copy+delete across volumes.
pub fn move_file_cross_device(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Create parent dir {}", parent.display()))?;
    }
    match std::fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            // Cross-device move fallback (EXDEV on Linux / ERROR_NOT_SAME_DEVICE on Windows).
            std::fs::copy(src, dst).with_context(|| {
                format!(
                    "Failed to move {} -> {} (rename: {rename_err})",
                    src.display(),
                    dst.display()
                )
            })?;
            let _ = std::fs::remove_file(src);
            Ok(())
        }
    }
}

/// Removes empty parent directories of `file_path` walking upward until `stop_root` (exclusive).
pub fn prune_empty_parents(file_path: &Path, stop_root: &Path) {
    let stop_canon = std::fs::canonicalize(stop_root).ok();
    let mut cur = file_path.parent();
    while let Some(dir) = cur {
        if dir == stop_root {
            break;
        }
        if let Some(ref sc) = stop_canon
            && std::fs::canonicalize(dir).ok().as_ref() == Some(sc)
        {
            break;
        }
        let is_empty = std::fs::read_dir(dir)
            .map(|mut rd| rd.next().is_none())
            .unwrap_or(false);
        if !is_empty {
            break;
        }
        if std::fs::remove_dir(dir).is_err() {
            break;
        }
        cur = dir.parent();
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn build_magnet(info_hash: &str, extra_trackers: &[String]) -> String {
    let mut magnet = format!("magnet:?xt=urn:btih:{info_hash}");
    let mut seen = HashSet::new();
    for tr in DEFAULT_TRACKERS {
        if seen.insert(*tr) {
            magnet.push_str("&tr=");
            magnet.push_str(&urlencoding::encode(tr));
        }
    }
    for tr in extra_trackers.iter().take(20) {
        let trimmed = tr.trim();
        if !trimmed.is_empty() && seen.insert(trimmed) {
            magnet.push_str("&tr=");
            magnet.push_str(&urlencoding::encode(trimmed));
        }
    }
    magnet
}

fn is_video_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    KNOWN_VIDEO_EXTS
        .iter()
        .any(|ext| lower.ends_with(&format!(".{ext}")))
}

fn staging_key_for_id(id: &str) -> String {
    sanitize_path_segment(&id.replace(':', "_"))
}

fn parse_total_from_content_range(val: &str) -> Option<u64> {
    // Format: "bytes 100-199/500" or "bytes */500"
    let (_, total_str) = val.rsplit_once('/')?;
    let trimmed = total_str.trim();
    if trimmed == "*" {
        return None;
    }
    trimmed.parse::<u64>().ok()
}

fn build_extra_headers(pairs: &[(String, String)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (k, v) in pairs {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.trim().as_bytes()),
            HeaderValue::from_str(v.trim()),
        ) {
            map.insert(name, val);
        }
    }
    map
}

fn req_from_record(rec: &DownloadRecord) -> DownloadRequest {
    DownloadRequest {
        tmdb_id: rec.tmdb_id,
        imdb_id: rec.imdb_id.clone(),
        media_type: rec.media_type.clone(),
        title: rec.title.clone(),
        year: rec.year,
        season: rec.season,
        episode: rec.episode,
        episode_title: rec.episode_title.clone(),
        source_kind: rec.source_kind,
        quality: rec.quality.clone(),
        codec: rec.codec.clone(),
        hdr: rec.hdr.clone(),
        audio: rec.audio.clone(),
        provider: rec.provider.clone(),
        release_label: rec.release_label.clone(),
        source_url: rec.source_url.clone(),
        http_headers: rec.http_headers.clone(),
        info_hash: rec.info_hash.clone(),
        file_idx: rec.file_idx,
        trackers: rec.trackers.clone(),
        expected_bytes: rec.total_bytes,
        container_ext: rec
            .final_path
            .as_deref()
            .and_then(|p| Path::new(p).extension().and_then(|e| e.to_str()))
            .map(ToOwned::to_owned)
            .or_else(|| rec.source_url.as_deref().and_then(infer_ext_from_url)),
        poster_url: None,
        still_url: None,
        preferred_sub_langs: Vec::new(),
        auto_subtitles: false,
    }
}

struct ActiveWorker {
    cancel: CancellationToken,
    p2p_torrent_id: Option<usize>,
}

struct P2pSessionSlot {
    root: PathBuf,
    session: Arc<Session>,
}

struct PendingExtras {
    poster_url: Option<String>,
    still_url: Option<String>,
    preferred_sub_langs: Vec<String>,
    auto_subtitles: bool,
    container_ext: Option<String>,
}

/// Manages offline HTTP/Debrid/P2P downloads completely isolated from `StreamEngine`.
pub struct DownloadManager {
    store: Arc<VelvetStore>,
    root: StdMutex<PathBuf>,
    max_concurrent: AtomicU32,
    event_tx: mpsc::UnboundedSender<DownloadEvent>,
    http: reqwest::Client,
    subtitles: Option<SubtitleClient>,
    records: RwLock<HashMap<DownloadId, DownloadRecord>>,
    active: Mutex<HashMap<DownloadId, ActiveWorker>>,
    pending_extras: StdMutex<HashMap<DownloadId, PendingExtras>>,
    p2p_session: Mutex<Option<P2pSessionSlot>>,
    refresh_url_fn: StdMutex<Option<RefreshUrlFn>>,
    schedule_notify: Notify,
    shutdown: CancellationToken,
}

impl DownloadManager {
    /// Initializes a `DownloadManager`, normalizes any previously `queued`/`downloading`
    /// rows to `paused` (nothing auto-starts on launch), verifies completed files exist on disk,
    /// and spawns the background bounded-concurrency scheduler.
    pub fn start(
        store: Arc<VelvetStore>,
        root: PathBuf,
        max_concurrent: u32,
        event_tx: mpsc::UnboundedSender<DownloadEvent>,
    ) -> Arc<Self> {
        let clamped = max_concurrent.clamp(1, 4);
        if let Err(err) = store.reset_active_downloads_to_paused() {
            warn!("Failed to normalize active downloads to paused on startup: {err}");
        }

        let mut initial_map = HashMap::new();
        if let Ok(rows) = store.list_downloads() {
            for mut rec in rows {
                if rec.status == DownloadStatus::Completed {
                    rec.file_missing = rec
                        .final_path
                        .as_deref()
                        .map(|p| !Path::new(p).exists())
                        .unwrap_or(true);
                }
                initial_map.insert(rec.id.clone(), rec);
            }
        }

        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .user_agent("Velvet/1.0")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let manager = Arc::new(Self {
            store,
            root: StdMutex::new(root),
            max_concurrent: AtomicU32::new(clamped),
            event_tx,
            http,
            subtitles: SubtitleClient::new().ok(),
            records: RwLock::new(initial_map),
            active: Mutex::new(HashMap::new()),
            pending_extras: StdMutex::new(HashMap::new()),
            p2p_session: Mutex::new(None),
            refresh_url_fn: StdMutex::new(None),
            schedule_notify: Notify::new(),
            shutdown: CancellationToken::new(),
        });

        let sched = Arc::clone(&manager);
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                sched.scheduler_loop().await;
            });
        }

        manager
    }

    pub fn root(&self) -> PathBuf {
        self.root.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn max_concurrent(&self) -> u32 {
        self.max_concurrent.load(Ordering::Relaxed)
    }

    pub fn set_max_concurrent(&self, max: u32) {
        self.max_concurrent.store(max.clamp(1, 4), Ordering::Relaxed);
        self.schedule_notify.notify_one();
    }

    /// Updates the download root for subsequent downloads.
    /// Callers should pause active downloads before changing root.
    pub fn set_root(&self, new_root: PathBuf) {
        *self.root.lock().unwrap_or_else(|e| e.into_inner()) = new_root;
    }

    /// Registers an optional callback invoked once when an HTTP/Debrid download encounters
    /// 401/403/404/410 so expired signed URLs can be refreshed seamlessly.
    pub fn set_refresh_url_handler<F, Fut>(&self, handler: F)
    where
        F: Fn(DownloadRecord) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Option<(String, Vec<(String, String)>)>> + Send + 'static,
    {
        let boxed: RefreshUrlFn = Arc::new(move |rec| Box::pin(handler(rec)));
        *self.refresh_url_fn.lock().unwrap_or_else(|e| e.into_inner()) = Some(boxed);
    }

    pub async fn list_records(&self) -> Vec<DownloadRecord> {
        let map = self.records.read().await;
        let mut out: Vec<DownloadRecord> = map.values().cloned().collect();
        out.sort_by_key(|r| (r.status != DownloadStatus::Downloading, r.status != DownloadStatus::Queued, std::cmp::Reverse(r.added_at)));
        out
    }

    pub async fn get_record(&self, id: &str) -> Option<DownloadRecord> {
        self.records.read().await.get(id).cloned()
    }

    pub async fn verify_completed_files(&self) -> Vec<DownloadRecord> {
        let mut map = self.records.write().await;
        let mut changed = Vec::new();
        for rec in map.values_mut() {
            if rec.status == DownloadStatus::Completed {
                let missing = rec
                    .final_path
                    .as_deref()
                    .map(|p| !Path::new(p).exists())
                    .unwrap_or(true);
                if rec.file_missing != missing {
                    rec.file_missing = missing;
                    changed.push(rec.clone());
                }
            }
        }
        changed
    }

    pub async fn enqueue(&self, req: DownloadRequest) -> Result<DownloadRecord> {
        if matches!(req.source_kind, DownloadKind::Http | DownloadKind::Debrid) {
            let url = req
                .source_url
                .as_deref()
                .filter(|u| !u.trim().is_empty())
                .context("HTTP/Debrid download requires a source URL")?;
            if is_hls_url(url) {
                bail!("HLS (.m3u8) sources are stream-only and cannot be downloaded");
            }
        } else if req.info_hash.as_deref().is_none_or(|h| h.trim().is_empty()) {
            bail!("P2P download requires an info_hash");
        }

        let root = self.root();
        std::fs::create_dir_all(root.join(STAGING_DIR_NAME))
            .with_context(|| format!("Create staging dir under {}", root.display()))?;
        min_free_space_guard(&root, req.expected_bytes)?;

        let id = req.deterministic_id();
        let stage_key = staging_key_for_id(&id);
        let staging_path = if req.source_kind == DownloadKind::P2p {
            root.join(STAGING_DIR_NAME).join(&stage_key)
        } else {
            root.join(STAGING_DIR_NAME).join(format!("{stage_key}.part"))
        };

        let existing_completed_missing = {
            let map = self.records.read().await;
            map.get(&id).is_some_and(|r| {
                r.status == DownloadStatus::Completed && !r.file_missing
            })
        };
        if existing_completed_missing {
            bail!("This title is already downloaded");
        }

        let record = DownloadRecord {
            id: id.clone(),
            tmdb_id: req.tmdb_id,
            imdb_id: req.imdb_id.clone(),
            media_type: normalize_media_type(&req.media_type).to_string(),
            title: req.title.clone(),
            year: req.year,
            season: req.season,
            episode: req.episode,
            episode_title: req.episode_title.clone(),
            source_kind: req.source_kind,
            quality: req.quality.clone(),
            codec: req.codec.clone(),
            hdr: req.hdr.clone(),
            audio: req.audio.clone(),
            provider: req.provider.clone(),
            release_label: req.release_label.clone(),
            source_url: req.source_url.clone(),
            http_headers: req.http_headers.clone(),
            info_hash: req.info_hash.as_deref().map(|h| h.trim().to_ascii_lowercase()),
            file_idx: req.file_idx,
            trackers: req.trackers.clone(),
            status: DownloadStatus::Queued,
            downloaded_bytes: 0,
            total_bytes: req.expected_bytes,
            etag: None,
            last_modified: None,
            staging_path: Some(staging_path.to_string_lossy().into_owned()),
            final_path: None,
            subtitle_paths: Vec::new(),
            poster_path: None,
            still_path: None,
            error_message: None,
            retry_count: 0,
            added_at: now_unix_secs(),
            completed_at: None,
            last_played_at: None,
            file_missing: false,
            speed_bps: 0,
            eta_secs: None,
        };

        self.store.upsert_download(&record)?;
        self.pending_extras
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                id.clone(),
                PendingExtras {
                    poster_url: req.poster_url.clone(),
                    still_url: req.still_url.clone(),
                    preferred_sub_langs: req.preferred_sub_langs.clone(),
                    auto_subtitles: req.auto_subtitles,
                    container_ext: req.container_ext.clone(),
                },
            );
        self.records.write().await.insert(id.clone(), record.clone());
        let _ = self.event_tx.send(DownloadEvent::Added(record.clone()));
        self.schedule_notify.notify_one();
        Ok(record)
    }

    pub async fn pause(&self, id: &str) -> Result<()> {
        if let Some(worker) = self.active.lock().await.remove(id) {
            worker.cancel.cancel();
            if let Some(tid) = worker.p2p_torrent_id {
                self.pause_p2p_torrent(tid).await;
            }
        }
        let mut map = self.records.write().await;
        if let Some(rec) = map.get_mut(id)
            && rec.status != DownloadStatus::Completed
        {
            rec.status = DownloadStatus::Paused;
            rec.speed_bps = 0;
            rec.eta_secs = None;
            self.store
                .update_download_status(id, DownloadStatus::Paused, None, None, None)?;
            let _ = self.event_tx.send(DownloadEvent::StateChanged {
                id: id.to_string(),
                status: DownloadStatus::Paused,
                error: None,
            });
        }
        self.schedule_notify.notify_one();
        Ok(())
    }

    pub async fn resume(&self, id: &str) -> Result<()> {
        let mut map = self.records.write().await;
        if let Some(rec) = map.get_mut(id)
            && matches!(rec.status, DownloadStatus::Paused | DownloadStatus::Failed)
        {
            rec.status = DownloadStatus::Queued;
            rec.error_message = None;
            self.store
                .update_download_status(id, DownloadStatus::Queued, None, None, None)?;
            let _ = self.event_tx.send(DownloadEvent::StateChanged {
                id: id.to_string(),
                status: DownloadStatus::Queued,
                error: None,
            });
        }
        drop(map);
        self.schedule_notify.notify_one();
        Ok(())
    }

    pub async fn pause_all(&self) -> Result<usize> {
        let ids: Vec<String> = {
            let map = self.records.read().await;
            map.values()
                .filter(|r| r.status.is_active())
                .map(|r| r.id.clone())
                .collect()
        };
        let count = ids.len();
        for id in ids {
            let _ = self.pause(&id).await;
        }
        Ok(count)
    }

    pub async fn resume_all(&self) -> Result<usize> {
        let ids: Vec<String> = {
            let map = self.records.read().await;
            map.values()
                .filter(|r| r.status == DownloadStatus::Paused)
                .map(|r| r.id.clone())
                .collect()
        };
        let count = ids.len();
        for id in ids {
            let _ = self.resume(&id).await;
        }
        Ok(count)
    }

    pub async fn retry(&self, id: &str) -> Result<()> {
        let mut map = self.records.write().await;
        if let Some(rec) = map.get_mut(id) {
            rec.status = DownloadStatus::Queued;
            rec.error_message = None;
            rec.retry_count = rec.retry_count.saturating_add(1);
            rec.file_missing = false;
            self.store.upsert_download(rec)?;
            let _ = self.event_tx.send(DownloadEvent::StateChanged {
                id: id.to_string(),
                status: DownloadStatus::Queued,
                error: None,
            });
        }
        drop(map);
        self.schedule_notify.notify_one();
        Ok(())
    }

    pub async fn mark_played(&self, id: &str) -> Result<()> {
        let ts = now_unix_secs();
        self.store.mark_download_played(id, ts)?;
        if let Some(rec) = self.records.write().await.get_mut(id) {
            rec.last_played_at = Some(ts);
        }
        Ok(())
    }

    pub async fn remove_download(&self, id: &str, delete_files: bool) -> Result<()> {
        if let Some(worker) = self.active.lock().await.remove(id) {
            worker.cancel.cancel();
            if let Some(tid) = worker.p2p_torrent_id {
                self.delete_p2p_torrent(tid, true).await;
            }
        }

        let removed = self.records.write().await.remove(id);
        self.pending_extras
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id);
        self.store.delete_download_row(id)?;

        let root = self.root();
        if let Some(rec) = removed {
            if let Some(staging) = rec.staging_path.as_deref() {
                let sp = Path::new(staging);
                if sp.is_dir() {
                    let _ = std::fs::remove_dir_all(sp);
                } else if sp.exists() {
                    let _ = std::fs::remove_file(sp);
                }
            }
            if delete_files {
                if let Some(fp) = rec.final_path.as_deref() {
                    let p = Path::new(fp);
                    if p.exists() {
                        let _ = std::fs::remove_file(p);
                    }
                    prune_empty_parents(p, &root);
                }
                for sub in &rec.subtitle_paths {
                    let sp = Path::new(&sub.path);
                    if sp.exists() {
                        let _ = std::fs::remove_file(sp);
                    }
                }
                if let Some(still) = rec.still_path.as_deref() {
                    let p = Path::new(still);
                    if p.exists() {
                        let _ = std::fs::remove_file(p);
                    }
                }
                // Remove cached poster only if no other download shares this media key.
                if let Some(poster) = rec.poster_path.as_deref() {
                    let still_used = self
                        .records
                        .read()
                        .await
                        .values()
                        .any(|other| other.poster_path.as_deref() == Some(poster));
                    if !still_used {
                        let p = Path::new(poster);
                        if p.exists() {
                            let _ = std::fs::remove_file(p);
                        }
                    }
                }
            }
        }

        let _ = self.event_tx.send(DownloadEvent::Removed { id: id.to_string() });
        self.schedule_notify.notify_one();
        Ok(())
    }

    pub async fn shutdown(&self) {
        self.shutdown.cancel();
        let workers: Vec<(String, ActiveWorker)> = self.active.lock().await.drain().collect();
        for (_, w) in workers {
            w.cancel.cancel();
            if let Some(tid) = w.p2p_torrent_id {
                self.pause_p2p_torrent(tid).await;
            }
        }
        if let Some(slot) = self.p2p_session.lock().await.take() {
            slot.session.stop().await;
        }
    }

    async fn scheduler_loop(self: Arc<Self>) {
        loop {
            self.start_eligible_downloads().await;
            tokio::select! {
                _ = self.shutdown.cancelled() => break,
                _ = self.schedule_notify.notified() => {}
            }
        }
    }

    async fn start_eligible_downloads(self: &Arc<Self>) {
        let limit = self.max_concurrent.load(Ordering::Relaxed) as usize;
        loop {
            let active_count = self.active.lock().await.len();
            if active_count >= limit {
                break;
            }
            let next_rec = {
                let map = self.records.read().await;
                let active_guard = self.active.lock().await;
                map.values()
                    .filter(|r| r.status == DownloadStatus::Queued && !active_guard.contains_key(&r.id))
                    .min_by_key(|r| r.added_at)
                    .cloned()
            };
            let Some(mut rec) = next_rec else {
                break;
            };

            let cancel = CancellationToken::new();
            rec.status = DownloadStatus::Downloading;
            rec.error_message = None;
            if let Err(err) = self
                .store
                .update_download_status(&rec.id, DownloadStatus::Downloading, None, None, None)
            {
                warn!(id = %rec.id, "Failed to persist downloading state: {err}");
            }
            self.records.write().await.insert(rec.id.clone(), rec.clone());
            self.active.lock().await.insert(
                rec.id.clone(),
                ActiveWorker {
                    cancel: cancel.clone(),
                    p2p_torrent_id: None,
                },
            );
            let _ = self.event_tx.send(DownloadEvent::StateChanged {
                id: rec.id.clone(),
                status: DownloadStatus::Downloading,
                error: None,
            });

            let mgr = Arc::clone(self);
            tokio::spawn(async move {
                mgr.run_worker(rec, cancel).await;
            });
        }
    }

    async fn run_worker(self: Arc<Self>, rec: DownloadRecord, cancel: CancellationToken) {
        let id = rec.id.clone();
        let res = match rec.source_kind {
            DownloadKind::Http | DownloadKind::Debrid => self.run_http_download(rec, cancel.clone()).await,
            DownloadKind::P2p => self.run_p2p_download(rec, cancel.clone()).await,
        };

        self.active.lock().await.remove(&id);

        match res {
            Ok(Some(completed)) => {
                self.records
                    .write()
                    .await
                    .insert(completed.id.clone(), completed.clone());
                let _ = self.event_tx.send(DownloadEvent::Completed(completed));
            }
            Ok(None) => {
                // Cancelled/paused by user — state already updated by pause/remove.
            }
            Err(err) => {
                if !cancel.is_cancelled() {
                    let msg = err.to_string();
                    warn!(id = %id, error = %msg, "Download failed");
                    let _ = self.store.update_download_status(
                        &id,
                        DownloadStatus::Failed,
                        Some(&msg),
                        None,
                        None,
                    );
                    if let Some(r) = self.records.write().await.get_mut(&id) {
                        r.status = DownloadStatus::Failed;
                        r.error_message = Some(msg.clone());
                        r.speed_bps = 0;
                        r.eta_secs = None;
                    }
                    let _ = self.event_tx.send(DownloadEvent::Failed { id, error: msg });
                }
            }
        }
        self.schedule_notify.notify_one();
    }

    async fn run_http_download(
        &self,
        mut rec: DownloadRecord,
        cancel: CancellationToken,
    ) -> Result<Option<DownloadRecord>> {
        let root = self.root();
        let staging_path = rec
            .staging_path
            .as_deref()
            .map(PathBuf::from)
            .unwrap_or_else(|| root.join(STAGING_DIR_NAME).join(format!("{}.part", staging_key_for_id(&rec.id))));
        if let Some(parent) = staging_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let mut url = rec
            .source_url
            .clone()
            .context("Missing source URL for HTTP/Debrid download")?;
        if is_hls_url(&url) {
            bail!("HLS (.m3u8) sources are stream-only and cannot be downloaded");
        }

        let mut tried_refresh = false;
        let resp = loop {
            let existing_len = std::fs::metadata(&staging_path).map(|m| m.len()).unwrap_or(0);
            let mut req = self.http.get(&url).headers(build_extra_headers(&rec.http_headers));
            if existing_len > 0 {
                req = req.header(RANGE, format!("bytes={existing_len}-"));
                if let Some(etag) = rec.etag.as_deref() {
                    req = req.header(IF_RANGE, etag);
                }
            }
            let r = tokio::select! {
                _ = cancel.cancelled() => return Ok(None),
                res = req.send() => res.with_context(|| format!("GET {url}"))?,
            };
            let status = r.status();
            if matches!(status.as_u16(), 401 | 403 | 404 | 410) && !tried_refresh {
                tried_refresh = true;
                let hook = self
                    .refresh_url_fn
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone();
                if let Some(refresh) = hook
                    && let Some((fresh_url, fresh_headers)) = refresh(rec.clone()).await
                {
                    url = fresh_url.clone();
                    rec.source_url = Some(fresh_url);
                    rec.http_headers = fresh_headers;
                    let _ = self.store.upsert_download(&rec);
                    continue;
                }
            }
            if !status.is_success() {
                bail!("HTTP download failed with status {status}");
            }
            break r;
        };

        if let Some(ct) = resp.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok())
            && is_hls_content_type(ct)
        {
            bail!("HLS manifest response ({ct}) is stream-only and cannot be downloaded");
        }

        let etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);
        let last_modified = resp
            .headers()
            .get(LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(ToOwned::to_owned);

        let existing_len = std::fs::metadata(&staging_path).map(|m| m.len()).unwrap_or(0);
        let is_partial = resp.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        let (mut downloaded, total_bytes, append) = if is_partial && existing_len > 0 {
            let total = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .and_then(parse_total_from_content_range)
                .or_else(|| resp.content_length().map(|len| existing_len + len))
                .or(rec.total_bytes);
            (existing_len, total, true)
        } else {
            let total = resp.content_length().or(rec.total_bytes);
            (0u64, total, false)
        };

        if let Some(total) = total_bytes {
            let remaining = total.saturating_sub(downloaded);
            min_free_space_guard(&root, Some(remaining))?;
        }

        rec.etag = etag.or(rec.etag);
        rec.last_modified = last_modified.or(rec.last_modified);
        rec.total_bytes = total_bytes;
        rec.downloaded_bytes = downloaded;
        let _ = self.store.update_download_progress(
            &rec.id,
            downloaded,
            total_bytes,
            rec.etag.as_deref(),
            rec.last_modified.as_deref(),
        );

        let file = tokio::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .append(append)
            .truncate(!append)
            .open(&staging_path)
            .await
            .with_context(|| format!("Open staging file {}", staging_path.display()))?;
        let mut writer = tokio::io::BufWriter::with_capacity(256 * 1024, file);

        let mut resp = resp;
        let mut last_emit = Instant::now();
        let mut window_bytes = 0u64;

        loop {
            let chunk_opt = tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = writer.flush().await;
                    let _ = self.store.update_download_progress(
                        &rec.id,
                        downloaded,
                        total_bytes,
                        rec.etag.as_deref(),
                        rec.last_modified.as_deref(),
                    );
                    return Ok(None);
                }
                next = resp.chunk() => next.context("Stream read error")?,
            };
            let Some(chunk) = chunk_opt else {
                break;
            };
            writer.write_all(&chunk).await.context("Write staging chunk")?;
            let n = chunk.len() as u64;
            downloaded = downloaded.saturating_add(n);
            window_bytes = window_bytes.saturating_add(n);

            if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
                let elapsed_s = last_emit.elapsed().as_secs_f64().max(0.001);
                let speed_bps = (window_bytes as f64 / elapsed_s) as u64;
                let eta_secs = total_bytes
                    .and_then(|t| (speed_bps > 0).then(|| t.saturating_sub(downloaded) / speed_bps));
                last_emit = Instant::now();
                window_bytes = 0;

                rec.downloaded_bytes = downloaded;
                rec.speed_bps = speed_bps;
                rec.eta_secs = eta_secs;
                let _ = self.store.update_download_progress(
                    &rec.id,
                    downloaded,
                    total_bytes,
                    rec.etag.as_deref(),
                    rec.last_modified.as_deref(),
                );
                if let Some(r) = self.records.write().await.get_mut(&rec.id) {
                    r.downloaded_bytes = downloaded;
                    r.total_bytes = total_bytes;
                    r.speed_bps = speed_bps;
                    r.eta_secs = eta_secs;
                }
                let _ = self.event_tx.send(DownloadEvent::Progress(DownloadProgress {
                    id: rec.id.clone(),
                    downloaded_bytes: downloaded,
                    total_bytes,
                    speed_bps,
                    eta_secs,
                }));
            }
        }
        writer.flush().await.context("Flush staging file")?;
        drop(writer);

        if let Some(total) = total_bytes
            && downloaded < total
        {
            bail!("Download ended prematurely ({downloaded}/{total} bytes)");
        }

        let extras = self
            .pending_extras
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&rec.id);
        let ext = extras
            .as_ref()
            .and_then(|e| e.container_ext.clone())
            .or_else(|| infer_ext_from_url(&url))
            .unwrap_or_else(|| "mkv".to_string());
        let req_meta = req_from_record(&rec);
        let rel_path = media_library_rel_path(&req_meta, &ext);
        let final_path = root.join(&rel_path);

        move_file_cross_device(&staging_path, &final_path)?;

        rec.status = DownloadStatus::Completed;
        rec.downloaded_bytes = downloaded;
        rec.total_bytes = Some(downloaded);
        rec.staging_path = None;
        rec.final_path = Some(final_path.to_string_lossy().into_owned());
        rec.completed_at = Some(now_unix_secs());
        rec.file_missing = false;
        rec.speed_bps = 0;
        rec.eta_secs = None;
        rec.error_message = None;

        self.attach_extras(&mut rec, &root, &rel_path, extras).await;
        self.store.upsert_download(&rec)?;
        info!(id = %rec.id, path = %final_path.display(), bytes = downloaded, "HTTP download completed");
        Ok(Some(rec))
    }

    async fn get_or_init_p2p_session(&self, root: &Path) -> Result<Arc<Session>> {
        let staging_root = root.join(STAGING_DIR_NAME);
        std::fs::create_dir_all(&staging_root)?;
        let mut guard = self.p2p_session.lock().await;
        if let Some(slot) = guard.as_ref()
            && slot.root == staging_root
        {
            return Ok(Arc::clone(&slot.session));
        }
        if let Some(old) = guard.take() {
            old.session.stop().await;
        }
        let opts = SessionOptions {
            persistence: None,
            // Use an ephemeral DHT port without persistence so the isolated download session
            // never collides with StreamEngine's persisted DHT port or file on Windows/Linux/Android.
            dht: Some(librqbit::DhtSessionConfig {
                bootstrap_addrs: None,
                port: None,
                persistence: None,
            }),
            disable_local_service_discovery: true,
            concurrent_init_limit: Some(4),
            connect: Some(librqbit::ConnectionOptions {
                peer_opts: Some(librqbit::PeerConnectionOptions {
                    connect_timeout: Some(Duration::from_secs(4)),
                    read_write_timeout: Some(Duration::from_secs(10)),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let session = Session::new_with_opts(staging_root.clone(), opts)
            .await
            .map_err(|e| {
                tracing::error!(error = %format!("{e:#}"), root = %staging_root.display(), "Failed to initialize isolated P2P download session");
                anyhow::anyhow!("Failed to initialize isolated P2P download session: {e:#}")
            })?;
        *guard = Some(P2pSessionSlot {
            root: staging_root,
            session: Arc::clone(&session),
        });
        Ok(session)
    }

    async fn pause_p2p_torrent(&self, tid: usize) {
        if let Some(slot) = self.p2p_session.lock().await.as_ref()
            && let Some(handle) = slot.session.get(TorrentIdOrHash::Id(tid))
        {
            let _ = slot.session.pause(&handle).await;
        }
    }

    async fn delete_p2p_torrent(&self, tid: usize, delete_files: bool) {
        if let Some(slot) = self.p2p_session.lock().await.as_ref() {
            let _ = slot
                .session
                .delete(TorrentIdOrHash::Id(tid), delete_files)
                .await;
        }
    }

    async fn run_p2p_download(
        &self,
        mut rec: DownloadRecord,
        cancel: CancellationToken,
    ) -> Result<Option<DownloadRecord>> {
        let root = self.root();
        let info_hash = rec
            .info_hash
            .as_deref()
            .filter(|h| !h.trim().is_empty())
            .context("Missing info_hash for P2P download")?
            .to_ascii_lowercase();

        let stage_key = staging_key_for_id(&rec.id);
        let item_stage_dir = root.join(STAGING_DIR_NAME).join(&stage_key);
        std::fs::create_dir_all(&item_stage_dir)?;
        rec.staging_path = Some(item_stage_dir.to_string_lossy().into_owned());

        let session = self.get_or_init_p2p_session(&root).await?;
        let magnet = build_magnet(&info_hash, &rec.trackers);
        let add_opts = AddTorrentOptions {
            overwrite: true,
            output_folder: Some(item_stage_dir.to_string_lossy().into_owned()),
            ..Default::default()
        };

        let resp = tokio::select! {
            _ = cancel.cancelled() => return Ok(None),
            r = session.add_torrent(AddTorrent::from_url(&magnet), Some(add_opts)) => {
                r.context("Failed to add P2P download torrent")?
            }
        };
        let (tid, handle): (usize, Arc<ManagedTorrent>) = match resp {
            AddTorrentResponse::Added(id, h) | AddTorrentResponse::AlreadyManaged(id, h) => (id, h),
            AddTorrentResponse::ListOnly(_) => bail!("P2P torrent returned ListOnly unexpectedly"),
        };

        if let Some(w) = self.active.lock().await.get_mut(&rec.id) {
            w.p2p_torrent_id = Some(tid);
        }

        tokio::select! {
            _ = cancel.cancelled() => {
                let _ = session.pause(&handle).await;
                return Ok(None);
            }
            r = handle.wait_until_initialized() => {
                r.context("Timed out waiting for torrent metadata")?;
            }
        }

        let (file_idx, file_rel_name, file_size) = handle.with_metadata(|meta| {
            let files: Vec<(usize, String, u64)> = meta
                .file_infos
                .iter()
                .enumerate()
                .map(|(i, f)| (i, f.relative_filename.to_string_lossy().to_string(), f.len))
                .collect();

            if let Some(idx) = rec.file_idx
                && let Some((_, name, len)) = files.get(idx)
            {
                return (idx, name.clone(), *len);
            }
            files
                .iter()
                .filter(|(_, name, _)| is_video_file_name(name))
                .max_by_key(|(_, _, len)| *len)
                .or_else(|| files.iter().max_by_key(|(_, _, len)| *len))
                .cloned()
                .unwrap_or((0, "video.mkv".to_string(), 0))
        })?;

        if file_size > 0
            && let Err(err) = min_free_space_guard(&root, Some(file_size))
        {
            let _ = session.delete(TorrentIdOrHash::Id(tid), true).await;
            let _ = std::fs::remove_dir_all(&item_stage_dir);
            return Err(err);
        }

        let _ = session
            .update_only_files(&handle, &HashSet::from([file_idx]))
            .await;

        rec.file_idx = Some(file_idx);
        rec.total_bytes = Some(file_size);
        let _ = self.store.upsert_download(&rec);

        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    let _ = session.pause(&handle).await;
                    return Ok(None);
                }
                _ = tokio::time::sleep(P2P_POLL_INTERVAL) => {}
            }

            let stats = handle.stats();
            let downloaded = stats.progress_bytes;
            let total = if file_size > 0 {
                file_size
            } else {
                stats.total_bytes
            };
            let speed_bps = stats
                .live
                .as_ref()
                .map(|l| (l.download_speed.mbps * 1024.0 * 1024.0 / 8.0) as u64)
                .unwrap_or(0);
            let eta_secs = (total > 0 && speed_bps > 0)
                .then(|| total.saturating_sub(downloaded) / speed_bps);

            rec.downloaded_bytes = downloaded;
            rec.total_bytes = (total > 0).then_some(total);
            rec.speed_bps = speed_bps;
            rec.eta_secs = eta_secs;

            let _ = self.store.update_download_progress(
                &rec.id,
                downloaded,
                rec.total_bytes,
                None,
                None,
            );
            if let Some(r) = self.records.write().await.get_mut(&rec.id) {
                r.downloaded_bytes = downloaded;
                r.total_bytes = rec.total_bytes;
                r.speed_bps = speed_bps;
                r.eta_secs = eta_secs;
            }
            let _ = self.event_tx.send(DownloadEvent::Progress(DownloadProgress {
                id: rec.id.clone(),
                downloaded_bytes: downloaded,
                total_bytes: rec.total_bytes,
                speed_bps,
                eta_secs,
            }));

            if stats.finished || (total > 0 && downloaded >= total) {
                break;
            }
        }

        // Stop seeding immediately: move completed video file out BEFORE removing torrent.
        let src_file = item_stage_dir.join(&file_rel_name);
        if !src_file.exists() {
            let _ = session.delete(TorrentIdOrHash::Id(tid), false).await;
            bail!(
                "Completed P2P file missing from staging path {}",
                src_file.display()
            );
        }

        let extras = self
            .pending_extras
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&rec.id);
        let ext = Path::new(&file_rel_name)
            .extension()
            .and_then(|e| e.to_str())
            .map(ToOwned::to_owned)
            .or_else(|| extras.as_ref().and_then(|e| e.container_ext.clone()))
            .unwrap_or_else(|| "mkv".to_string());
        let req_meta = req_from_record(&rec);
        let rel_path = media_library_rel_path(&req_meta, &ext);
        let final_path = root.join(&rel_path);

        move_file_cross_device(&src_file, &final_path)?;

        // Remove torrent from session without deleting the moved library file.
        let _ = session.delete(TorrentIdOrHash::Id(tid), false).await;
        let _ = std::fs::remove_dir_all(&item_stage_dir);

        let final_size = std::fs::metadata(&final_path)
            .map(|m| m.len())
            .unwrap_or(rec.downloaded_bytes);
        rec.status = DownloadStatus::Completed;
        rec.downloaded_bytes = final_size;
        rec.total_bytes = Some(final_size);
        rec.staging_path = None;
        rec.final_path = Some(final_path.to_string_lossy().into_owned());
        rec.completed_at = Some(now_unix_secs());
        rec.file_missing = false;
        rec.speed_bps = 0;
        rec.eta_secs = None;
        rec.error_message = None;

        self.attach_extras(&mut rec, &root, &rel_path, extras).await;
        self.store.upsert_download(&rec)?;
        info!(id = %rec.id, path = %final_path.display(), bytes = final_size, "P2P download completed (seeding stopped)");
        Ok(Some(rec))
    }

    async fn attach_extras(
        &self,
        rec: &mut DownloadRecord,
        root: &Path,
        video_rel: &Path,
        extras: Option<PendingExtras>,
    ) {
        let Some(extras) = extras else {
            return;
        };

        // 1. Offline artwork into <root>/.velvet-meta/ (non-fatal).
        let meta_dir = root.join(META_DIR_NAME);
        let mt = normalize_media_type(&rec.media_type);
        let media_key = format!("{mt}-{}", rec.tmdb_id);
        if let Some(url) = extras.poster_url.as_deref()
            && !url.trim().is_empty()
        {
            let dest = meta_dir.join(format!("{media_key}-poster.jpg"));
            if dest.exists() || self.download_small_asset(url, &dest).await.is_ok() {
                rec.poster_path = Some(dest.to_string_lossy().into_owned());
            }
        }
        if let Some(url) = extras.still_url.as_deref()
            && !url.trim().is_empty()
        {
            let name = match (rec.season, rec.episode) {
                (Some(s), Some(e)) => format!("{media_key}-s{s:02}e{e:02}.jpg"),
                _ => format!("{media_key}-still.jpg"),
            };
            let dest = meta_dir.join(name);
            if dest.exists() || self.download_small_asset(url, &dest).await.is_ok() {
                rec.still_path = Some(dest.to_string_lossy().into_owned());
            }
        }

        // 2. Sidecar .srt subtitles for preferred language(s) (non-fatal).
        if extras.auto_subtitles
            && !extras.preferred_sub_langs.is_empty()
            && let Some(sub_client) = self.subtitles.as_ref()
            && let Some(imdb_id) = rec.imdb_id.as_deref().filter(|s| !s.trim().is_empty())
        {
            let sub_media_type = if mt == "movie" { "movie" } else { "tv" };
            let candidates = sub_client
                .fetch_subtitles(
                    sub_media_type,
                    imdb_id,
                    rec.tmdb_id,
                    &rec.title,
                    rec.season,
                    rec.episode,
                    rec.release_label.as_deref(),
                )
                .await;

            for wanted in &extras.preferred_sub_langs {
                let wanted_lc = wanted.trim().to_ascii_lowercase();
                if wanted_lc.is_empty() {
                    continue;
                }
                if let Some(best) = candidates.iter().find(|c| {
                    let code = c.lang_code.trim().to_ascii_lowercase();
                    code == wanted_lc || code.starts_with(&format!("{wanted_lc}-"))
                }) && let Ok(content) = sub_client.download_subtitle(&best.url).await
                {
                    let save_ext = infer_subtitle_ext(&best.url, &content);
                    let sub_rel = subtitle_sidecar_rel_path(video_rel, &wanted_lc, save_ext);
                    let sub_abs = root.join(sub_rel);
                    if let Some(parent) = sub_abs.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if std::fs::write(&sub_abs, content.as_bytes()).is_ok() {
                        rec.subtitle_paths.push(SubtitleSidecar {
                            lang: wanted_lc,
                            label: best.display_name.clone(),
                            path: sub_abs.to_string_lossy().into_owned(),
                        });
                    }
                }
            }
        }
    }

    async fn download_small_asset(&self, url: &str, dest: &Path) -> Result<()> {
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let resp = self
            .http
            .get(url)
            .timeout(Duration::from_secs(12))
            .send()
            .await?;
        if !resp.status().is_success() {
            bail!("Asset HTTP {}", resp.status());
        }
        let bytes = resp.bytes().await?;
        std::fs::write(dest, &bytes)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::http::{HeaderMap as AxumHeaders, StatusCode, header};
    use axum::response::Response;
    use axum::routing::get;
    use std::sync::atomic::AtomicUsize;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "velvet_dl_{tag}_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_req(media_type: &str, season: Option<u32>, episode: Option<u32>) -> DownloadRequest {
        DownloadRequest {
            tmdb_id: 27205,
            imdb_id: Some("tt1375666".to_string()),
            media_type: media_type.to_string(),
            title: "Inception".to_string(),
            year: Some(2010),
            season,
            episode,
            episode_title: None,
            source_kind: DownloadKind::Http,
            quality: "1080p".to_string(),
            codec: Some("H264".to_string()),
            hdr: None,
            audio: Some("AAC".to_string()),
            provider: "MockCDN".to_string(),
            release_label: Some("Inception.2010.1080p".to_string()),
            source_url: Some("https://example.com/inception.mkv".to_string()),
            http_headers: Vec::new(),
            info_hash: None,
            file_idx: None,
            trackers: Vec::new(),
            expected_bytes: None,
            container_ext: None,
            poster_url: None,
            still_url: None,
            preferred_sub_langs: Vec::new(),
            auto_subtitles: false,
        }
    }

    #[test]
    fn sanitize_path_segment_handles_windows_rules_unicode_and_cap() {
        assert_eq!(sanitize_path_segment("CON"), "_CON");
        assert_eq!(sanitize_path_segment("nul.mkv"), "_nul.mkv");
        assert_eq!(sanitize_path_segment("LPT1"), "_LPT1");
        assert_eq!(
            sanitize_path_segment("A<b>: \"Test\" / \\ | ? * ... "),
            "Ab Test"
        );
        assert_eq!(
            sanitize_path_segment("葬送のフリーレン Beyond Journey's End"),
            "葬送のフリーレン Beyond Journey's End"
        );
        assert_eq!(sanitize_path_segment("   ...   "), "Untitled");

        let long_name = format!("{}.mkv", "A".repeat(200));
        let capped = sanitize_path_segment(&long_name);
        assert!(capped.chars().count() <= MAX_SEGMENT_CHARS);
        assert!(capped.ends_with(".mkv"));
    }

    #[test]
    fn media_library_rel_path_and_sidecars_match_spec() {
        let movie = sample_req("movie", None, None);
        let movie_rel = media_library_rel_path(&movie, "mkv");
        assert_eq!(
            movie_rel,
            PathBuf::from("Movies")
                .join("Inception (2010)")
                .join("Inception (2010).mkv")
        );
        assert_eq!(
            subtitle_sidecar_rel_path(&movie_rel, "en", "srt"),
            PathBuf::from("Movies")
                .join("Inception (2010)")
                .join("Inception (2010).en.srt")
        );

        let mut show = sample_req("tv", Some(1), Some(3));
        show.title = "Severance".to_string();
        show.year = Some(2022);
        assert_eq!(
            media_library_rel_path(&show, ".mp4"),
            PathBuf::from("Shows")
                .join("Severance (2022)")
                .join("Season 01")
                .join("Severance - S01E03.mp4")
        );

        let mut anime = sample_req("anime", Some(2), Some(11));
        anime.title = "Frieren: Beyond Journey's End".to_string();
        anime.year = Some(2023);
        assert_eq!(
            media_library_rel_path(&anime, "unknown_ext"),
            PathBuf::from("Anime")
                .join("Frieren Beyond Journey's End (2023)")
                .join("Season 02")
                .join("Frieren Beyond Journey's End - S02E11.mkv")
        );
    }

    #[test]
    fn is_hls_url_detects_m3u8_with_query_strings() {
        assert!(is_hls_url("https://cdn.example.com/master.m3u8"));
        assert!(is_hls_url("https://cdn.example.com/index.M3U8?token=abc&exp=123"));
        assert!(is_hls_url("https://cdn.example.com/live.m3u8#frag"));
        assert!(!is_hls_url("https://cdn.example.com/movie.mkv?sig=m3u8"));
        assert!(!is_hls_url("https://cdn.example.com/movie.mp4"));
        assert!(is_hls_content_type("application/vnd.apple.mpegurl; charset=utf-8"));
        assert!(is_hls_content_type("application/x-mpegURL"));
        assert!(!is_hls_content_type("video/x-matroska"));
    }

    #[test]
    fn free_space_guard_enforces_two_gb_reserve() {
        let two_gb = MIN_FREE_SPACE_BYTES;
        assert!(min_free_space_guard_with_free(two_gb, None).is_ok());
        assert!(min_free_space_guard_with_free(two_gb - 1, None).is_err());
        assert!(min_free_space_guard_with_free(two_gb + 500, Some(500)).is_ok());
        assert!(min_free_space_guard_with_free(two_gb + 499, Some(500)).is_err());
    }

    #[tokio::test]
    async fn http_range_resume_206_and_200_restart_and_atomic_move() {
        let payload: Arc<Vec<u8>> = Arc::new((0..65_536u32).map(|i| (i % 251) as u8).collect());
        let seen_range = Arc::new(AtomicUsize::new(0));
        let force_200 = Arc::new(std::sync::atomic::AtomicBool::new(false));

        let payload_c = Arc::clone(&payload);
        let seen_c = Arc::clone(&seen_range);
        let force_c = Arc::clone(&force_200);

        let app = Router::new().route(
            "/video.mkv",
            get(move |headers: AxumHeaders| {
                let data = Arc::clone(&payload_c);
                let seen = Arc::clone(&seen_c);
                let f200 = Arc::clone(&force_c);
                async move {
                    if !f200.load(Ordering::Relaxed)
                        && let Some(r) = headers.get(header::RANGE).and_then(|v| v.to_str().ok())
                        && let Some(rest) = r.strip_prefix("bytes=")
                        && let Some(start_str) = rest.split('-').next()
                        && let Ok(start) = start_str.parse::<usize>()
                        && start < data.len()
                    {
                        seen.fetch_add(1, Ordering::Relaxed);
                        let slice = data[start..].to_vec();
                        let end = data.len() - 1;
                        return Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{}", data.len()))
                            .header(header::CONTENT_LENGTH, slice.len())
                            .header(header::ETAG, "\"v1\"")
                            .body(Body::from(slice))
                            .unwrap();
                    }
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, data.len())
                        .header(header::ETAG, "\"v2\"")
                        .body(Body::from((*data).clone()))
                        .unwrap()
                }
            }),
        );

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let dir = temp_dir("http_resume");
        let store_dir = dir.join("store");
        let dl_root = dir.join("downloads");
        std::fs::create_dir_all(&store_dir).unwrap();
        std::fs::create_dir_all(&dl_root).unwrap();

        let store = Arc::new(VelvetStore::open_in_dir(&store_dir).unwrap());
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mgr = DownloadManager::start(Arc::clone(&store), dl_root.clone(), 2, tx);

        // Pre-seed a partial .part file to verify HTTP 206 resume.
        let mut req1 = sample_req("movie", None, None);
        req1.source_url = Some(format!("http://{addr}/video.mkv"));
        let id1 = req1.deterministic_id();
        let stage1 = dl_root
            .join(STAGING_DIR_NAME)
            .join(format!("{}.part", staging_key_for_id(&id1)));
        std::fs::create_dir_all(stage1.parent().unwrap()).unwrap();
        std::fs::write(&stage1, &payload[..20_000]).unwrap();

        mgr.enqueue(req1).await.unwrap();
        let completed1 = loop {
            match tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap() {
                DownloadEvent::Completed(rec) => break rec,
                DownloadEvent::Failed { error, .. } => panic!("download 1 failed: {error}"),
                _ => {}
            }
        };
        assert_eq!(seen_range.load(Ordering::Relaxed), 1);
        let final1 = PathBuf::from(completed1.final_path.as_deref().unwrap());
        assert!(final1.exists());
        assert!(!stage1.exists());
        assert_eq!(std::fs::read(&final1).unwrap(), *payload);

        // Now test server ignoring Range (200 OK restart) overwrites stale .part cleanly.
        force_200.store(true, Ordering::Relaxed);
        let mut req2 = sample_req("tv", Some(1), Some(1));
        req2.source_url = Some(format!("http://{addr}/video.mkv"));
        let id2 = req2.deterministic_id();
        let stage2 = dl_root
            .join(STAGING_DIR_NAME)
            .join(format!("{}.part", staging_key_for_id(&id2)));
        std::fs::write(&stage2, vec![9u8; 5_000]).unwrap();

        mgr.enqueue(req2).await.unwrap();
        let completed2 = loop {
            match tokio::time::timeout(Duration::from_secs(5), rx.recv()).await.unwrap().unwrap() {
                DownloadEvent::Completed(rec) => break rec,
                DownloadEvent::Failed { error, .. } => panic!("download 2 failed: {error}"),
                _ => {}
            }
        };
        let final2 = PathBuf::from(completed2.final_path.as_deref().unwrap());
        assert_eq!(std::fs::read(&final2).unwrap(), *payload);

        // Remove with delete_files prunes empty Season 01 / Title parent dirs safely.
        mgr.remove_download(&id2, true).await.unwrap();
        assert!(!final2.exists());
        assert!(!final2.parent().unwrap().exists());
        assert!(dl_root.exists());

        mgr.shutdown().await;
        server.abort();
        drop(store);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn p2p_staging_is_isolated_from_stream_cache() {
        let dir = temp_dir("p2p_iso");
        let store_dir = dir.join("store");
        let dl_root = dir.join("downloads");
        let stream_cache = dir.join("streams");
        std::fs::create_dir_all(&store_dir).unwrap();
        std::fs::create_dir_all(&dl_root).unwrap();
        std::fs::create_dir_all(&stream_cache).unwrap();

        let store = Arc::new(VelvetStore::open_in_dir(&store_dir).unwrap());
        let (tx, _rx) = mpsc::unbounded_channel();
        let mgr = DownloadManager::start(store, dl_root.clone(), 2, tx);

        let mut req = sample_req("movie", None, None);
        req.source_kind = DownloadKind::P2p;
        req.source_url = None;
        req.info_hash = Some("0123456789abcdef0123456789abcdef01234567".to_string());
        // Pause manager immediately by setting concurrency wouldn't block first spawn,
        // so verify staging path isolation directly via enqueue + immediate pause.
        let rec = mgr.enqueue(req).await.unwrap();
        mgr.pause(&rec.id).await.unwrap();

        let staging = PathBuf::from(rec.staging_path.unwrap());
        assert!(staging.starts_with(dl_root.join(STAGING_DIR_NAME)));
        assert!(!staging.starts_with(&stream_cache));

        mgr.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn isolated_p2p_session_coexists_with_stream_engine() {
        let dir = temp_dir("p2p_coexist");
        let store_dir = dir.join("store");
        let dl_root = dir.join("downloads");
        let stream_cache = dir.join("streams");
        std::fs::create_dir_all(&store_dir).unwrap();
        std::fs::create_dir_all(&dl_root).unwrap();
        std::fs::create_dir_all(&stream_cache).unwrap();

        let stream_engine = crate::streamer::StreamEngine::start(stream_cache, 0)
            .await
            .expect("StreamEngine should start");
        let store = Arc::new(VelvetStore::open_in_dir(&store_dir).unwrap());
        let (tx, _rx) = mpsc::unbounded_channel();
        let mgr = DownloadManager::start(store, dl_root.clone(), 2, tx);

        let dl_session = mgr.get_or_init_p2p_session(&dl_root).await;
        assert!(
            dl_session.is_ok(),
            "isolated P2P session failed alongside StreamEngine: {:?}",
            dl_session.err()
        );

        mgr.shutdown().await;
        stream_engine.shutdown().await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
