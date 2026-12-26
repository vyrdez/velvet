use std::collections::HashMap;
use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use futures::StreamExt;

use anyhow::{Context, Result};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use librqbit::api::TorrentIdOrHash;
use librqbit::{AddTorrent, AddTorrentOptions, AddTorrentResponse, ManagedTorrent, Session, SessionOptions};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio::sync::RwLock;
use tokio_util::io::ReaderStream;
use tower_http::cors::CorsLayer;
use tracing::{info, warn};

use crate::models::ActiveStreamInfo;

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

struct TrackedTorrent {
    id: usize,
    info_hash: String,
    file_idx: usize,
    file_name: String,
    file_size: u64,
    extra_trackers: Vec<String>,
    handle: Arc<ManagedTorrent>,
    playhead_offset: Arc<AtomicU64>,
    evicted_up_to: Arc<AtomicU64>,
    paused_by_window: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    warm_cancelled: Arc<AtomicBool>,
    evict_lock: Arc<tokio::sync::Mutex<()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlidingWindowPlan {
    pub header_keep_end: u64,
    pub tail_keep_start: u64,
    pub behind_keep_start: u64,
    pub evict_range: Option<(u64, u64)>,
}

pub struct StreamEngine {
    session: Arc<Session>,
    active: Arc<RwLock<HashMap<String, TrackedTorrent>>>,
    order: Arc<RwLock<Vec<String>>>,
    base_url: String,
    cache_dir: PathBuf,
    max_streams_bytes: Arc<AtomicU64>,
    sliding_window_bytes: Arc<AtomicU64>,
    shutdown_tx: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

impl StreamEngine {
    pub async fn start(cache_dir: PathBuf, preferred_port: u16) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&cache_dir)
            .with_context(|| format!("Failed to create cache dir {}", cache_dir.display()))?;

        let opts = SessionOptions {
            persistence: None,
            #[cfg(target_os = "android")]
            dht: Some(librqbit::DhtSessionConfig {
                bootstrap_addrs: None,
                port: None,
                persistence: None,
            }),
            #[cfg(target_os = "android")]
            disable_local_service_discovery: true,
            concurrent_init_limit: Some(4),
            connect: Some(librqbit::ConnectionOptions {
                peer_opts: Some(librqbit::PeerConnectionOptions {
                    connect_timeout: Some(Duration::from_secs(3)),
                    read_write_timeout: Some(Duration::from_secs(8)),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };

        let session = Session::new_with_opts(cache_dir.clone(), opts)
            .await
            .context("Failed to initialize librqbit session")?;

        let active: Arc<RwLock<HashMap<String, TrackedTorrent>>> = Arc::new(RwLock::new(HashMap::new()));
        let order: Arc<RwLock<Vec<String>>> = Arc::new(RwLock::new(Vec::new()));

        let listener = match tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], preferred_port))).await {
            Ok(l) => l,
            Err(_) => tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?,
        };
        let addr = listener.local_addr()?;
        let base_url = format!("http://127.0.0.1:{}", addr.port());

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();

        let engine = Arc::new(Self {
            session,
            active,
            order,
            base_url,
            cache_dir,
            max_streams_bytes: Arc::new(AtomicU64::new(0)),
            sliding_window_bytes: Arc::new(AtomicU64::new(0)),
            shutdown_tx: std::sync::Mutex::new(Some(shutdown_tx)),
        });

        let router = Router::new()
            .route("/stream/{info_hash}", get(handle_stream))
            .layer(CorsLayer::permissive())
            .with_state(Arc::clone(&engine));

        tokio::spawn(async move {
            info!("Velvet stream server listening on http://{addr}");
            let server = axum::serve(listener, router).with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            });
            if let Err(e) = server.await {
                warn!("Velvet stream server exited: {e}");
            }
        });

        Ok(engine)
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn cache_dir(&self) -> &std::path::Path {
        &self.cache_dir
    }

    /// Sets the max byte budget for the streams/ folder (None = unlimited).
    pub fn set_max_streams_bytes(&self, max_bytes: Option<u64>) {
        self.max_streams_bytes
            .store(max_bytes.unwrap_or(0), Ordering::Relaxed);
    }

    /// Enables or disables tiny-storage sliding-window mode (typical `512 MB–1 GB` caps).
    /// When enabled, behind-playhead byte windows are evicted as sparse holes on disk while
    /// preserving the container header, EOF seek index, and an active rewind margin.
    pub fn set_sliding_window_bytes(&self, bytes: Option<u64>) {
        self.sliding_window_bytes
            .store(bytes.unwrap_or(0), Ordering::Relaxed);
    }

    pub fn sliding_window_bytes(&self) -> Option<u64> {
        let v = self.sliding_window_bytes.load(Ordering::Relaxed);
        (v > 0).then_some(v)
    }

    /// Returns `false` for direct HTTPS CDN URLs (e.g. Debrid) which bypass local torrent disk cache.
    pub fn requires_disk_cache(stream_url: &str) -> bool {
        let low = stream_url.trim().to_ascii_lowercase();
        if low.starts_with("https://") {
            return false;
        }
        if low.starts_with("http://127.0.0.1") || low.starts_with("http://localhost") {
            return true;
        }
        !low.starts_with("http://")
    }

    pub async fn has_active_streams(&self) -> bool {
        !self.active.read().await.is_empty()
    }

    /// Returns substrings (info hashes and file/top-folder names) identifying currently active streams
    /// so LRU eviction and Clear Cache never touch an active stream.
    pub async fn active_protected_substrings(&self) -> Vec<String> {
        let map = self.active.read().await;
        let mut out = Vec::with_capacity(map.len() * 2);
        for (hash, t) in map.iter() {
            out.push(hash.clone());
            if let Some(first_comp) = std::path::Path::new(&t.file_name)
                .components()
                .next()
                .and_then(|c| c.as_os_str().to_str())
                && !first_comp.is_empty()
            {
                out.push(first_comp.to_owned());
            }
            if !t.file_name.is_empty() {
                out.push(t.file_name.clone());
            }
        }
        out
    }

    /// Enforces max_streams_bytes (or sliding_window_bytes if tighter) via LRU eviction of
    /// inactive entries in cache_dir. Active streams are handled by sliding-window eviction.
    pub async fn enforce_cache_limit(&self) -> u64 {
        let max_cap = self.max_streams_bytes.load(Ordering::Relaxed);
        let win_cap = self.sliding_window_bytes.load(Ordering::Relaxed);
        let cap = match (max_cap, win_cap) {
            (0, 0) => return 0,
            (0, w) => w,
            (m, 0) => m,
            (m, w) => m.min(w),
        };
        let protected = self.active_protected_substrings().await;
        let dir = self.cache_dir.clone();
        tokio::task::spawn_blocking(move || crate::cache::evict_lru_entries(&dir, cap, &protected))
            .await
            .unwrap_or(0)
    }

    pub async fn prepare_stream(
        &self,
        info_hash: &str,
        requested_file_idx: Option<usize>,
        extra_trackers: &[String],
    ) -> Result<ActiveStreamInfo> {
        let hash = info_hash.trim().to_lowercase();
        if hash.len() != 40 {
            anyhow::bail!("Invalid info_hash length");
        }

        // Return existing active torrent if already prepared (and refresh MRU order)
        {
            let map = self.active.read().await;
            if let Some(existing) = map.get(&hash)
                && (requested_file_idx.is_none() || requested_file_idx == Some(existing.file_idx))
            {
                let info = self.build_stream_info(existing);
                drop(map);
                let mut ord = self.order.write().await;
                ord.retain(|h| h != &hash);
                ord.push(hash);
                return Ok(info);
            }
        }

        // Evict oldest torrents when >= 4 concurrent (active stream + 4K upgrade +
        // next-ep/home prewarm never clobber an active stream).
        {
            let mut ord = self.order.write().await;
            while ord.len() >= 4 {
                let oldest = ord.remove(0);
                if let Some(removed) = self.active.write().await.remove(&oldest) {
                    tracing::warn!(evicted_hash = %oldest, new_hash = %hash, "StreamEngine evicting oldest active torrent");
                    removed.cancelled.store(true, Ordering::Relaxed);
                    removed.warm_cancelled.store(true, Ordering::Relaxed);
                    let _ = self
                        .session
                        .delete(TorrentIdOrHash::Id(removed.id), true)
                        .await;
                }
            }
        }

        let magnet = build_magnet(&hash, extra_trackers);
        let add_opts = AddTorrentOptions {
            overwrite: true,
            ..Default::default()
        };

        let resp = self
            .session
            .add_torrent(AddTorrent::from_url(&magnet), Some(add_opts))
            .await
            .context("Failed to add magnet to librqbit")?;

        let (id, handle) = match resp {
            AddTorrentResponse::Added(id, handle) | AddTorrentResponse::AlreadyManaged(id, handle) => (id, handle),
            AddTorrentResponse::ListOnly(_) => anyhow::bail!("Torrent returned ListOnly unexpectedly"),
        };

        // Wait for metadata so we know files & sizes
        handle
            .wait_until_initialized()
            .await
            .context("Timed out waiting for torrent metadata")?;

        let (file_idx, file_name, file_size) = handle.with_metadata(|meta| {
            let files: Vec<(usize, String, u64)> = meta
                .file_infos
                .iter()
                .enumerate()
                .map(|(i, f)| (i, f.relative_filename.to_string_lossy().to_string(), f.len))
                .collect();

            if let Some(idx) = requested_file_idx
                && let Some((_, name, len)) = files.get(idx)
            {
                return (idx, name.clone(), *len);
            }

            // Pick largest video file
            files
                .iter()
                .filter(|(_, name, _)| is_video_file(name))
                .max_by_key(|(_, _, len)| *len)
                .or_else(|| files.iter().max_by_key(|(_, _, len)| *len))
                .cloned()
                .unwrap_or((0, "video.mkv".to_string(), 0))
        })?;

        // Restrict download to only the target video file
        let _ = self.session.update_only_files(&handle, &std::collections::HashSet::from([file_idx])).await;

        let tracked = TrackedTorrent {
            id,
            info_hash: hash.clone(),
            file_idx,
            file_name,
            file_size,
            extra_trackers: extra_trackers.to_vec(),
            handle,
            playhead_offset: Arc::new(AtomicU64::new(0)),
            evicted_up_to: Arc::new(AtomicU64::new(0)),
            paused_by_window: Arc::new(AtomicBool::new(false)),
            cancelled: Arc::new(AtomicBool::new(false)),
            warm_cancelled: Arc::new(AtomicBool::new(false)),
            evict_lock: Arc::new(tokio::sync::Mutex::new(())),
        };
        let info = self.build_stream_info(&tracked);

        tracing::info!(info_hash = %hash, file_name = %info.file_name, file_size = info.file_size, "StreamEngine registered active torrent");
        self.active.write().await.insert(hash.clone(), tracked);
        let mut ord = self.order.write().await;
        if !ord.contains(&hash) {
            ord.push(hash);
        }
        drop(ord);

        // Enforce disk cache limit asynchronously so stream startup/resume never blocks on disk I/O.
        let max_cap = self.max_streams_bytes.load(Ordering::Relaxed);
        let win_cap = self.sliding_window_bytes.load(Ordering::Relaxed);
        let cap = match (max_cap, win_cap) {
            (0, 0) => 0,
            (0, w) => w,
            (m, 0) => m,
            (m, w) => m.min(w),
        };
        if cap > 0 {
            let protected = self.active_protected_substrings().await;
            let dir = self.cache_dir.clone();
            tokio::spawn(async move {
                let _ = tokio::task::spawn_blocking(move || {
                    crate::cache::evict_lru_entries(&dir, cap, &protected)
                })
                .await;
            });
        }

        Ok(info)
    }

    /// Immediately cancels any speculative background `warm_stream` / `warm_stream_range`
    /// tasks for `info_hash` while keeping the torrent and active mpv playback streams alive.
    pub async fn cancel_warming(&self, info_hash: &str) {
        let hash = info_hash.trim().to_lowercase();
        let map = self.active.read().await;
        if let Some(t) = map.get(&hash) {
            t.warm_cancelled.store(true, Ordering::Relaxed);
        }
    }

    /// Prioritizes sequential pieces at the container header, EOF seek index, and `byte_offset`
    /// so a 4K preload has the exact seek-point GOP cached before mpv swaps to it.
    pub async fn warm_stream(
        &self,
        info_hash: &str,
        requested_file_idx: Option<usize>,
        byte_offset: u64,
        ahead_bytes: u64,
    ) {
        let _ = self
            .warm_stream_range(
                info_hash,
                requested_file_idx,
                2 * 1024 * 1024,
                2 * 1024 * 1024,
                byte_offset,
                ahead_bytes,
            )
            .await;
    }

    /// Fine-grained range warmer for predictive Hero pre-warm and 80%-progress next-episode warming.
    /// Respects tiny-storage `sliding_window_bytes` caps when active.
    pub async fn warm_stream_range(
        &self,
        info_hash: &str,
        requested_file_idx: Option<usize>,
        header_bytes: u64,
        tail_bytes: u64,
        byte_offset: u64,
        ahead_bytes: u64,
    ) -> bool {
        let hash = info_hash.trim().to_lowercase();
        let target = {
            let map = self.active.read().await;
            map.get(&hash).map(|t| {
                (
                    Arc::clone(&t.handle),
                    requested_file_idx.unwrap_or(t.file_idx),
                    t.file_size,
                    Arc::clone(&t.cancelled),
                    Arc::clone(&t.warm_cancelled),
                )
            })
        };
        let Some((handle, file_idx, file_size, cancelled, warm_cancelled)) = target else {
            return false;
        };

        let (eff_head, eff_tail, eff_ahead) = match self.sliding_window_bytes() {
            Some(cap) => {
                let budget = (cap / 2).max(1024 * 1024);
                let h = header_bytes.min(budget / 4);
                let t = tail_bytes.min(budget / 8);
                let a = ahead_bytes.min(budget.saturating_sub(h + t));
                (h, t, a)
            }
            None => (header_bytes, tail_bytes, ahead_bytes),
        };

        warm_torrent_ranges(
            handle,
            file_idx,
            file_size,
            eff_head,
            eff_tail,
            byte_offset,
            eff_ahead,
            cancelled,
            warm_cancelled,
        )
        .await;
        true
    }

    pub async fn playhead_offset(&self, info_hash: &str) -> Option<u64> {
        let hash = info_hash.trim().to_lowercase();
        self.active
            .read()
            .await
            .get(&hash)
            .map(|t| t.playhead_offset.load(Ordering::Relaxed))
    }

    async fn reset_evicted_stream(&self, info_hash: &str, seek_start: u64) -> Result<TrackedTorrent> {
        let (old_id, file_idx, extra_trackers) = {
            let mut map = self.active.write().await;
            let removed = map.remove(info_hash).context("Stream not active")?;
            (removed.id, removed.file_idx, removed.extra_trackers)
        };
        let _ = self.session.delete(TorrentIdOrHash::Id(old_id), true).await;
        let _ = self
            .prepare_stream(info_hash, Some(file_idx), &extra_trackers)
            .await?;

        let map = self.active.read().await;
        let t = map.get(info_hash).context("Re-prepared stream missing")?;
        t.playhead_offset.store(seek_start, Ordering::Relaxed);
        Ok(TrackedTorrent {
            id: t.id,
            info_hash: t.info_hash.clone(),
            file_idx: t.file_idx,
            file_name: t.file_name.clone(),
            file_size: t.file_size,
            extra_trackers: t.extra_trackers.clone(),
            handle: Arc::clone(&t.handle),
            playhead_offset: Arc::clone(&t.playhead_offset),
            evicted_up_to: Arc::clone(&t.evicted_up_to),
            paused_by_window: Arc::clone(&t.paused_by_window),
            cancelled: Arc::clone(&t.cancelled),
            warm_cancelled: Arc::clone(&t.warm_cancelled),
            evict_lock: Arc::clone(&t.evict_lock),
        })
    }

    async fn maintain_sliding_window(&self, info_hash: &str) {
        let Some(window_bytes) = self.sliding_window_bytes() else {
            return;
        };

        let snapshot = {
            let map = self.active.read().await;
            map.get(info_hash).map(|t| {
                (
                    Arc::clone(&t.handle),
                    t.file_name.clone(),
                    t.file_size,
                    Arc::clone(&t.playhead_offset),
                    Arc::clone(&t.evicted_up_to),
                    Arc::clone(&t.paused_by_window),
                    Arc::clone(&t.evict_lock),
                )
            })
        };
        let Some((handle, file_name, file_size, playhead_atom, evicted_atom, paused_atom, lock)) = snapshot
        else {
            return;
        };

        let Ok(_guard) = lock.try_lock() else {
            return;
        };

        let playhead = playhead_atom.load(Ordering::Relaxed);
        let prev_evicted = evicted_atom.load(Ordering::Relaxed);
        let plan = compute_sliding_window_plan(file_size, playhead, window_bytes, prev_evicted);
        let file_path = self.cache_dir.join(&file_name);

        if let Some((evict_start, evict_end)) = plan.evict_range {
            let path_clone = file_path.clone();
            let punched = tokio::task::spawn_blocking(move || {
                punch_sparse_hole(&path_clone, evict_start, evict_end - evict_start)
            })
            .await;
            if matches!(punched, Ok(Ok(()))) {
                evicted_atom.store(evict_end, Ordering::Relaxed);
            }
        }

        // Check actual sparse allocation on disk and throttle ahead-fill if paused far below frontier.
        let alloc_bytes = tokio::task::spawn_blocking(move || allocated_file_bytes(&file_path))
            .await
            .ok()
            .and_then(|r| r.ok())
            .unwrap_or(0);

        let head_room = (window_bytes / 16).clamp(16 * 1024 * 1024, 64 * 1024 * 1024);
        let was_paused = paused_atom.load(Ordering::Relaxed);
        if alloc_bytes > window_bytes.saturating_add(head_room) && !was_paused {
            if self.session.pause(&handle).await.is_ok() {
                paused_atom.store(true, Ordering::Relaxed);
            }
        } else if was_paused && alloc_bytes <= (window_bytes * 85) / 100
            && self.session.unpause(&handle).await.is_ok()
        {
            paused_atom.store(false, Ordering::Relaxed);
        }
    }

    pub async fn get_stats(&self, info_hash: &str) -> Option<ActiveStreamInfo> {
        let hash = info_hash.trim().to_lowercase();
        let map = self.active.read().await;
        map.get(&hash).map(|t| self.build_stream_info(t))
    }

    pub async fn stop_stream(&self, info_hash: &str) -> Result<()> {
        let hash = info_hash.trim().to_lowercase();
        self.order.write().await.retain(|h| h != &hash);
        if let Some(removed) = self.active.write().await.remove(&hash) {
            tracing::info!(info_hash = %hash, "StreamEngine stopping active torrent");
            removed.cancelled.store(true, Ordering::Relaxed);
            removed.warm_cancelled.store(true, Ordering::Relaxed);
            let _ = self
                .session
                .delete(TorrentIdOrHash::Id(removed.id), true)
                .await;
        }
        let _ = self.enforce_cache_limit().await;
        Ok(())
    }

    pub async fn stop_all(&self) {
        let hashes: Vec<String> = self.active.read().await.keys().cloned().collect();
        for h in hashes {
            let _ = self.stop_stream(&h).await;
        }
    }

    /// Cleanly stops all torrents, shuts down the `librqbit` session (releasing DHT/TCP/UDP sockets),
    /// and signals the local Axum HTTP Range server to exit so a fresh `StreamEngine` can bind cleanly.
    pub async fn shutdown(&self) {
        self.stop_all().await;
        self.session.stop().await;
        if let Ok(mut guard) = self.shutdown_tx.lock()
            && let Some(tx) = guard.take()
        {
            let _ = tx.send(());
        }
    }

    fn build_stream_info(&self, t: &TrackedTorrent) -> ActiveStreamInfo {
        let stats = t.handle.stats();
        let downloaded = stats.progress_bytes;
        let total = if t.file_size > 0 { t.file_size } else { stats.total_bytes };
        let progress_pct = if total > 0 {
            (downloaded as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let (speed_mbps, peers_live) = match &stats.live {
            Some(live) => (
                live.download_speed.mbps,
                live.snapshot.peer_stats.live as usize,
            ),
            None => (0.0, 0),
        };
        let stream_url = format!("{}/stream/{}?file_idx={}", self.base_url, t.info_hash, t.file_idx);

        ActiveStreamInfo {
            info_hash: t.info_hash.clone(),
            file_idx: t.file_idx,
            file_name: t.file_name.clone(),
            file_size: t.file_size,
            stream_url,
            downloaded_bytes: downloaded,
            download_speed_mbps: speed_mbps,
            peers_live,
            progress_pct,
            state: format!("{:?}", stats.state),
        }
    }
}

#[derive(Deserialize)]
struct StreamQuery {
    file_idx: Option<usize>,
}

async fn handle_stream(
    State(engine): State<Arc<StreamEngine>>,
    Path(info_hash): Path<String>,
    Query(query): Query<StreamQuery>,
    method: axum::http::Method,
    headers: HeaderMap,
) -> Response {
    let hash = info_hash.trim().to_lowercase();
    let (mut handle, mut file_idx, file_name, file_size, playhead_atom, evicted_up_to, paused_atom, warm_cancelled, cancelled) = {
        let map = engine.active.read().await;
        match map.get(&hash) {
            Some(t) => (
                Arc::clone(&t.handle),
                query.file_idx.unwrap_or(t.file_idx),
                t.file_name.clone(),
                t.file_size,
                Arc::clone(&t.playhead_offset),
                t.evicted_up_to.load(Ordering::Relaxed),
                Arc::clone(&t.paused_by_window),
                Arc::clone(&t.warm_cancelled),
                Arc::clone(&t.cancelled),
            ),
            None => {
                let active_keys: Vec<String> = map.keys().cloned().collect();
                tracing::warn!(requested_hash = %hash, active_keys = ?active_keys, method = %method, "Stream HTTP 404: stream not initialized");
                return (StatusCode::NOT_FOUND, "Stream not initialized").into_response();
            }
        }
    };

    if file_size == 0 {
        return (StatusCode::INTERNAL_SERVER_ERROR, "Unknown file size").into_response();
    }

    let range_header = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (start, end, is_partial) = match parse_range(range_header, file_size) {
        Some((s, e, p)) => (s, e, p),
        None => {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{file_size}"))],
            )
                .into_response();
        }
    };

    let content_len = end - start + 1;

    // Fast-path HEAD probes: return Content-Length & Accept-Ranges immediately without opening
    // a librqbit FileStream at offset 0 (which would pollute piece prioritization during resume).
    if method == axum::http::Method::HEAD {
        let content_type = guess_mime(&file_name);
        let mut resp_headers = HeaderMap::new();
        resp_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
        resp_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        if let Ok(v) = HeaderValue::from_str(&content_len.to_string()) {
            resp_headers.insert(header::CONTENT_LENGTH, v);
        }
        if is_partial {
            if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{end}/{file_size}")) {
                resp_headers.insert(header::CONTENT_RANGE, v);
            }
            return (StatusCode::PARTIAL_CONTENT, resp_headers).into_response();
        }
        return (StatusCode::OK, resp_headers).into_response();
    }

    // Cancel any speculative background warm_stream_range immediately when mpv issues a real GET
    // so peer bandwidth and librqbit's piece queue go 100% to mpv's exact Range offset.
    warm_cancelled.store(true, Ordering::Relaxed);

    let mut playhead_atom = playhead_atom;

    if let Some(window_bytes) = engine.sliding_window_bytes() {
        if paused_atom.load(Ordering::Relaxed)
            && engine.session.unpause(&handle).await.is_ok()
        {
            paused_atom.store(false, Ordering::Relaxed);
        }

        let header_keep = sliding_header_keep_bytes(file_size, window_bytes);
        if evicted_up_to > header_keep && start >= header_keep && start < evicted_up_to {
            // User sought far backwards into an already-evicted sparse hole: reset torrent cleanly.
            match engine.reset_evicted_stream(&hash, start).await {
                Ok(refreshed) => {
                    handle = refreshed.handle;
                    file_idx = query.file_idx.unwrap_or(refreshed.file_idx);
                    playhead_atom = refreshed.playhead_offset;
                }
                Err(e) => {
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        format!("Stream seek re-init error: {e}"),
                    )
                        .into_response();
                }
            }
        } else if should_update_playhead(file_size, playhead_atom.load(Ordering::Relaxed), start, content_len) {
            playhead_atom.store(start, Ordering::Relaxed);
        }
    } else {
        let cur = playhead_atom.load(Ordering::Relaxed);
        if should_update_playhead(file_size, cur, start, content_len) {
            playhead_atom.store(start, Ordering::Relaxed);
        }
    }

    let mut file_stream = match handle.stream(file_idx).await {
        Ok(s) => s,
        Err(e) => return (StatusCode::INTERNAL_SERVER_ERROR, format!("Stream error: {e}")).into_response(),
    };

    if start > 0
        && let Err(e) = file_stream.seek(SeekFrom::Start(start)).await
    {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("Seek error: {e}")).into_response();
    }

    let limited = file_stream.take(content_len);
    let reader_stream = ReaderStream::with_capacity(limited, 512 * 1024);
    let track_progress = should_update_playhead(file_size, playhead_atom.load(Ordering::Relaxed), start, content_len);
    struct StreamReadState<R> {
        rs: R,
        errored: bool,
        cursor: u64,
        since_maintain: u64,
        playhead_atom: Arc<AtomicU64>,
        cancelled: Arc<AtomicBool>,
        engine_bg: Arc<StreamEngine>,
        hash_bg: String,
    }
    let init_state = StreamReadState {
        rs: reader_stream,
        errored: false,
        cursor: start,
        since_maintain: 0,
        playhead_atom,
        cancelled,
        engine_bg: Arc::clone(&engine),
        hash_bg: hash.clone(),
    };
    let timed_stream = futures::stream::unfold(init_state, move |mut st| async move {
        if st.errored || st.cancelled.load(Ordering::Relaxed) {
            return None;
        }
        match tokio::time::timeout(Duration::from_secs(25), st.rs.next()).await {
            Ok(Some(Ok(bytes))) => {
                let n = bytes.len() as u64;
                st.cursor = st.cursor.saturating_add(n);
                st.since_maintain = st.since_maintain.saturating_add(n);
                if track_progress {
                    st.playhead_atom.store(st.cursor, Ordering::Relaxed);
                    if st.since_maintain >= 8 * 1024 * 1024
                        && st.engine_bg.sliding_window_bytes().is_some()
                    {
                        st.since_maintain = 0;
                        let eng = Arc::clone(&st.engine_bg);
                        let h = st.hash_bg.clone();
                        tokio::spawn(async move {
                            eng.maintain_sliding_window(&h).await;
                        });
                    }
                }
                Some((Ok(bytes), st))
            }
            Ok(Some(Err(e))) => {
                st.errored = true;
                Some((Err(e), st))
            }
            Ok(None) => None,
            Err(_) => {
                st.errored = true;
                Some((
                    Err(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        "torrent piece read timeout",
                    )),
                    st,
                ))
            }
        }
    });
    let body = Body::from_stream(timed_stream);

    let content_type = guess_mime(&file_name);
    let mut resp_headers = HeaderMap::new();
    resp_headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    resp_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if let Ok(v) = HeaderValue::from_str(&content_len.to_string()) {
        resp_headers.insert(header::CONTENT_LENGTH, v);
    }

    if is_partial {
        if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{end}/{file_size}")) {
            resp_headers.insert(header::CONTENT_RANGE, v);
        }
        (StatusCode::PARTIAL_CONTENT, resp_headers, body).into_response()
    } else {
        (StatusCode::OK, resp_headers, body).into_response()
    }
}

#[allow(clippy::too_many_arguments)]
async fn warm_torrent_ranges(
    handle: Arc<ManagedTorrent>,
    file_idx: usize,
    file_size: u64,
    header_bytes: u64,
    tail_bytes: u64,
    byte_offset: u64,
    ahead_bytes: u64,
    cancelled: Arc<AtomicBool>,
    warm_cancelled: Arc<AtomicBool>,
) {
    let is_stopped = || cancelled.load(Ordering::Relaxed) || warm_cancelled.load(Ordering::Relaxed);
    if file_size == 0 || is_stopped() {
        return;
    }

    async fn read_range_from_handle(
        handle: Arc<ManagedTorrent>,
        file_idx: usize,
        offset: u64,
        mut remaining: u64,
        timeout_secs: u64,
        cancelled: Arc<AtomicBool>,
        warm_cancelled: Arc<AtomicBool>,
    ) {
        let is_stopped =
            || cancelled.load(Ordering::Relaxed) || warm_cancelled.load(Ordering::Relaxed);
        if remaining == 0 || is_stopped() {
            return;
        }
        let Ok(mut s) = handle.stream(file_idx).await else {
            return;
        };
        if is_stopped() {
            return;
        }
        if offset > 0 && s.seek(SeekFrom::Start(offset)).await.is_err() {
            return;
        }
        let mut buf = vec![0u8; 256 * 1024];
        let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
        while remaining > 0 {
            if is_stopped() {
                return;
            }
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return;
            }
            let step_timeout = (deadline - now).min(Duration::from_millis(300));
            let want = (remaining as usize).min(buf.len());
            match tokio::time::timeout(step_timeout, s.read(&mut buf[..want])).await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => remaining = remaining.saturating_sub(n as u64),
                Ok(Err(_)) => return,
                Err(_) => {
                    if is_stopped() || tokio::time::Instant::now() >= deadline {
                        return;
                    }
                }
            }
        }
    }

    // Prioritize container header (256 KB+) and EOF seek index (2 MB for MKV Cues / MP4 moov)
    // FIRST so mpv can immediately parse Cues and jump directly to a 1-hour resume offset,
    // and only then warm the estimated resume byte offset if warming has not been cancelled.
    let head = header_bytes.min(file_size);
    let tail_range = if file_size > head + tail_bytes && tail_bytes > 0 {
        Some((file_size.saturating_sub(tail_bytes), tail_bytes))
    } else {
        None
    };
    let target_range = if ahead_bytes > 0 && byte_offset < file_size {
        let start = byte_offset.max(head);
        let end = byte_offset.saturating_add(ahead_bytes).min(file_size);
        if end > start {
            Some((start, end - start))
        } else {
            None
        }
    } else {
        None
    };

    let head_fut = async {
        if head > 0 {
            read_range_from_handle(
                Arc::clone(&handle),
                file_idx,
                0,
                head,
                5,
                Arc::clone(&cancelled),
                Arc::clone(&warm_cancelled),
            )
            .await;
        }
    };
    let tail_fut = async {
        if let Some((tail_start, tail_len)) = tail_range {
            read_range_from_handle(
                Arc::clone(&handle),
                file_idx,
                tail_start,
                tail_len,
                6,
                Arc::clone(&cancelled),
                Arc::clone(&warm_cancelled),
            )
            .await;
        }
    };

    tokio::join!(head_fut, tail_fut);

    if is_stopped() {
        return;
    }

    if let Some((off, want)) = target_range {
        read_range_from_handle(
            Arc::clone(&handle),
            file_idx,
            off,
            want,
            8,
            Arc::clone(&cancelled),
            Arc::clone(&warm_cancelled),
        )
        .await;
    }
}

fn sliding_header_keep_bytes(file_size: u64, window_bytes: u64) -> u64 {
    (8 * 1024 * 1024).min(window_bytes / 8).min(file_size)
}

/// Distinguishes container EOF index probes (last <= 16 MB) from real playback seeks.
pub fn should_update_playhead(
    file_size: u64,
    current_playhead: u64,
    range_start: u64,
    content_len: u64,
) -> bool {
    if file_size == 0 {
        return false;
    }
    let tail_probe_zone = (16 * 1024 * 1024u64).min(file_size / 20);
    let is_eof_probe = range_start >= file_size.saturating_sub(tail_probe_zone)
        && current_playhead < file_size / 2
        && content_len <= tail_probe_zone;
    !is_eof_probe
}

/// Computes which behind-playhead byte range may be punched as a sparse hole while keeping
/// the container header, EOF seek index, and an active rewind margin intact.
pub fn compute_sliding_window_plan(
    file_size: u64,
    playhead: u64,
    window_bytes: u64,
    prev_evicted_up_to: u64,
) -> SlidingWindowPlan {
    let header_keep_end = sliding_header_keep_bytes(file_size, window_bytes);
    let tail_keep_bytes = (4 * 1024 * 1024)
        .min(window_bytes / 16)
        .min(file_size / 20);
    let tail_keep_start = file_size.saturating_sub(tail_keep_bytes);
    let behind_keep_bytes = (window_bytes / 4).min(128 * 1024 * 1024);
    let behind_keep_start = playhead.saturating_sub(behind_keep_bytes);

    let evict_start = prev_evicted_up_to.max(header_keep_end);
    let raw_end = behind_keep_start.min(tail_keep_start);
    let align_step: u64 = if window_bytes >= 64 * 1024 * 1024 {
        4 * 1024 * 1024
    } else {
        64 * 1024
    };
    let aligned_end = (raw_end / align_step) * align_step;
    let evict_range = (aligned_end >= evict_start.saturating_add(align_step))
        .then_some((evict_start, aligned_end));

    SlidingWindowPlan {
        header_keep_end,
        tail_keep_start,
        behind_keep_start,
        evict_range,
    }
}

#[cfg(windows)]
pub fn punch_sparse_hole(path: &std::path::Path, offset: u64, len: u64) -> std::io::Result<()> {
    use std::fs::OpenOptions;
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct FileZeroDataInformation {
        file_offset: i64,
        beyond_final_zero: i64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn DeviceIoControl(
            h_device: *mut core::ffi::c_void,
            dw_io_control_code: u32,
            lp_in_buffer: *const core::ffi::c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut core::ffi::c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }

    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
    const FSCTL_SET_ZERO_DATA: u32 = 0x0009_80C8;

    if len == 0 {
        return Ok(());
    }
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let handle = file.as_raw_handle();
    let mut returned: u32 = 0;

    unsafe {
        let _ = DeviceIoControl(
            handle,
            FSCTL_SET_SPARSE,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        );
        let info = FileZeroDataInformation {
            file_offset: offset as i64,
            beyond_final_zero: offset.saturating_add(len) as i64,
        };
        let ok = DeviceIoControl(
            handle,
            FSCTL_SET_ZERO_DATA,
            (&info as *const FileZeroDataInformation).cast(),
            std::mem::size_of::<FileZeroDataInformation>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        );
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn punch_sparse_hole(path: &std::path::Path, offset: u64, len: u64) -> std::io::Result<()> {
    use std::fs::OpenOptions;
    use std::os::unix::io::AsRawFd;

    if len == 0 {
        return Ok(());
    }
    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let rc = unsafe {
        libc::fallocate(
            file.as_raw_fd(),
            libc::FALLOC_FL_PUNCH_HOLE | libc::FALLOC_FL_KEEP_SIZE,
            offset as libc::off_t,
            len as libc::off_t,
        )
    };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        if matches!(err.raw_os_error(), Some(libc::EOPNOTSUPP) | Some(libc::ENOSYS)) {
            return Ok(());
        }
        return Err(err);
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
pub fn punch_sparse_hole(_path: &std::path::Path, _offset: u64, _len: u64) -> std::io::Result<()> {
    Ok(())
}

#[cfg(windows)]
pub fn allocated_file_bytes(path: &std::path::Path) -> std::io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCompressedFileSizeW(lp_file_name: *const u16, lp_file_size_high: *mut u32) -> u32;
    }

    const INVALID_FILE_SIZE: u32 = u32::MAX;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut high: u32 = 0;
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    if low == INVALID_FILE_SIZE {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error().unwrap_or(0) != 0 {
            return Err(err);
        }
    }
    Ok(((high as u64) << 32) | (low as u64))
}

#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn allocated_file_bytes(path: &std::path::Path) -> std::io::Result<u64> {
    use std::os::unix::fs::MetadataExt;
    Ok(std::fs::metadata(path)?.blocks().saturating_mul(512))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "android")))]
pub fn allocated_file_bytes(path: &std::path::Path) -> std::io::Result<u64> {
    Ok(std::fs::metadata(path)?.len())
}

fn parse_range(range: Option<&str>, total: u64) -> Option<(u64, u64, bool)> {
    let Some(raw) = range else {
        return Some((0, total - 1, false));
    };
    let spec = raw.strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (s_str, e_str) = first.split_once('-')?;

    if s_str.is_empty() {
        let suffix: u64 = e_str.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1, true));
    }

    let start: u64 = s_str.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if e_str.is_empty() {
        total - 1
    } else {
        e_str.parse::<u64>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end, true))
}

fn build_magnet(info_hash: &str, extra_trackers: &[String]) -> String {
    build_magnet_with_options(info_hash, extra_trackers, !cfg!(target_os = "android"))
}

fn build_magnet_with_options(
    info_hash: &str,
    extra_trackers: &[String],
    allow_https: bool,
) -> String {
    let mut magnet = format!("magnet:?xt=urn:btih:{info_hash}");
    let mut seen = std::collections::HashSet::new();
    let allow_tracker = |tr: &str| {
        allow_https || !tr.trim_start().to_ascii_lowercase().starts_with("https://")
    };
    for tr in DEFAULT_TRACKERS {
        if allow_tracker(tr) && seen.insert(*tr) {
            magnet.push_str("&tr=");
            magnet.push_str(&urlencoding::encode(tr));
        }
    }
    for tr in extra_trackers.iter().take(20) {
        let trimmed = tr.trim();
        if !trimmed.is_empty() && allow_tracker(trimmed) && seen.insert(trimmed) {
            magnet.push_str("&tr=");
            magnet.push_str(&urlencoding::encode(trimmed));
        }
    }
    magnet
}

fn is_video_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".mkv", ".mp4", ".webm", ".avi", ".mov", ".m4v", ".ts"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn guess_mime(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if lower.ends_with(".mp4") || lower.ends_with(".m4v") {
        "video/mp4"
    } else if lower.ends_with(".webm") {
        "video/webm"
    } else if lower.ends_with(".mkv") {
        "video/x-matroska"
    } else if lower.ends_with(".ts") {
        "video/mp2t"
    } else {
        "application/octet-stream"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliding_window_plan_preserves_header_tail_and_rewind_margin() {
        let file_size = 10 * 1024 * 1024 * 1024u64; // 10 GiB
        let window = 512 * 1024 * 1024u64; // 512 MiB tiny-storage cap

        // Early playback: nothing behind header+rewind margin yet
        let early = compute_sliding_window_plan(file_size, 64 * 1024 * 1024, window, 0);
        assert_eq!(early.header_keep_end, 8 * 1024 * 1024);
        assert_eq!(early.evict_range, None);

        // Mid-movie at 600 MiB: keep [0..8MiB) header, [472MiB..600MiB+) active, [EOF-4MiB..EOF) tail
        let mid = compute_sliding_window_plan(file_size, 600 * 1024 * 1024, window, 0);
        assert_eq!(
            mid.evict_range,
            Some((8 * 1024 * 1024, 472 * 1024 * 1024))
        );
        assert_eq!(mid.tail_keep_start, file_size - 4 * 1024 * 1024);
    }

    #[test]
    fn eof_probe_does_not_jump_playhead_to_end() {
        let file_size = 4 * 1024 * 1024 * 1024u64;
        assert!(!should_update_playhead(
            file_size,
            2 * 1024 * 1024,
            file_size - 1024 * 1024,
            1024 * 1024
        ));
        assert!(should_update_playhead(
            file_size,
            2 * 1024 * 1024,
            file_size / 2,
            256 * 1024
        ));
    }

    #[test]
    fn build_magnet_strips_https_trackers_when_disallowed() {
        let hash = "224bf45881252643dfc2e71abc7b2660a21c68c4";
        let extras = vec![
            "https://tracker.bt4g.com:443/announce".to_string(),
            "http://tracker.files.fm:6969/announce".to_string(),
            "udp://example.com:80/announce".to_string(),
        ];
        let android_magnet = build_magnet_with_options(hash, &extras, false);
        assert!(!android_magnet.contains("https%3A%2F%2F"));
        assert!(android_magnet.contains("http%3A%2F%2Ftracker.opentrackr.org"));
        assert!(android_magnet.contains("http%3A%2F%2Ftracker.files.fm"));
        assert!(android_magnet.contains("udp%3A%2F%2Fexample.com"));

        let desktop_magnet = build_magnet_with_options(hash, &extras, true);
        assert!(desktop_magnet.contains("https%3A%2F%2Ftracker.tamersunion.org"));
        assert!(desktop_magnet.contains("https%3A%2F%2Ftracker.bt4g.com"));
    }

    #[test]
    fn debrid_https_urls_bypass_disk_cache_requirement() {
        assert!(!StreamEngine::requires_disk_cache(
            "https://cdn.real-debrid.com/d/abc/movie.mkv"
        ));
        assert!(StreamEngine::requires_disk_cache(
            "http://127.0.0.1:48000/stream/dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c?file_idx=0"
        ));
    }

    #[test]
    fn sparse_hole_punch_frees_behind_playhead_while_keeping_header_and_active_intact() {
        use std::io::{Read, Seek, Write};

        let path = std::env::temp_dir().join(format!(
            "velvet_sparse_window_test_{}.bin",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);

        let total = 32 * 1024 * 1024u64;
        let header_keep = 2 * 1024 * 1024u64;
        let evict_len = 24 * 1024 * 1024u64;
        {
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .truncate(true)
                .read(true)
                .write(true)
                .open(&path)
                .unwrap();
            let block = vec![0x5Au8; 1024 * 1024];
            for _ in 0..32 {
                f.write_all(&block).unwrap();
            }
            f.flush().unwrap();
        }
        assert_eq!(std::fs::metadata(&path).unwrap().len(), total);

        punch_sparse_hole(&path, header_keep, evict_len).unwrap();

        #[cfg(windows)]
        {
            let alloc = allocated_file_bytes(&path).unwrap();
            assert!(
                alloc < total / 2,
                "Expected sparse allocation ({alloc}) << logical size ({total})"
            );
        }

        #[cfg(target_os = "linux")]
        {
            let alloc = allocated_file_bytes(&path).unwrap();
            if alloc < total {
                assert!(
                    alloc < total / 2,
                    "Expected sparse allocation ({alloc}) << logical size ({total})"
                );
            }
        }

        // Verify header & active tail bytes remain 0x5A while punched hole reads 0
        let mut f = std::fs::File::open(&path).unwrap();
        let mut buf = [0u8; 4096];
        f.read_exact(&mut buf).unwrap();
        assert!(buf.iter().all(|&b| b == 0x5A));

        f.seek(SeekFrom::Start(header_keep + 1024 * 1024)).unwrap();
        f.read_exact(&mut buf).unwrap();
        assert!(buf.iter().all(|&b| b == 0));

        f.seek(SeekFrom::Start(header_keep + evict_len + 1024)).unwrap();
        f.read_exact(&mut buf).unwrap();
        assert!(buf.iter().all(|&b| b == 0x5A));

        drop(f);
        let _ = std::fs::remove_file(&path);
    }
}
