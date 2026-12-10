use std::collections::HashMap;
use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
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
    handle: Arc<ManagedTorrent>,
}

pub struct StreamEngine {
    session: Arc<Session>,
    active: Arc<RwLock<HashMap<String, TrackedTorrent>>>,
    order: Arc<RwLock<Vec<String>>>,
    base_url: String,
    cache_dir: PathBuf,
    max_streams_bytes: Arc<AtomicU64>,
    shutdown_tx: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>>,
}

impl StreamEngine {
    pub async fn start(cache_dir: PathBuf, preferred_port: u16) -> Result<Arc<Self>> {
        std::fs::create_dir_all(&cache_dir)
            .with_context(|| format!("Failed to create cache dir {}", cache_dir.display()))?;

        let opts = SessionOptions {
            persistence: None,
            concurrent_init_limit: Some(4),
            connect: Some(librqbit::ConnectionOptions {
                peer_opts: Some(librqbit::PeerConnectionOptions {
                    connect_timeout: Some(Duration::from_secs(5)),
                    read_write_timeout: Some(Duration::from_secs(12)),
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

    /// Enforces max_streams_bytes via LRU eviction of inactive entries in cache_dir.
    pub async fn enforce_cache_limit(&self) -> u64 {
        let cap = self.max_streams_bytes.load(Ordering::Relaxed);
        if cap == 0 {
            return 0;
        }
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

        // Return existing active torrent if already prepared
        {
            let map = self.active.read().await;
            if let Some(existing) = map.get(&hash)
                && (requested_file_idx.is_none() || requested_file_idx == Some(existing.file_idx))
            {
                return Ok(self.build_stream_info(existing));
            }
        }

        // Evict oldest torrents if > 1 already active (keep max 2 concurrent)
        {
            let mut ord = self.order.write().await;
            while ord.len() >= 2 {
                let oldest = ord.remove(0);
                if let Some(removed) = self.active.write().await.remove(&oldest) {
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
            handle,
        };
        let info = self.build_stream_info(&tracked);

        self.active.write().await.insert(hash.clone(), tracked);
        let mut ord = self.order.write().await;
        if !ord.contains(&hash) {
            ord.push(hash);
        }
        drop(ord);

        let _ = self.enforce_cache_limit().await;

        Ok(info)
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
        let hash = info_hash.trim().to_lowercase();
        let target = {
            let map = self.active.read().await;
            map.get(&hash).map(|t| {
                (
                    Arc::clone(&t.handle),
                    requested_file_idx.unwrap_or(t.file_idx),
                    t.file_size,
                )
            })
        };
        if let Some((handle, file_idx, file_size)) = target {
            warm_torrent_ranges(handle, file_idx, file_size, byte_offset, ahead_bytes, 1024 * 1024).await;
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
    headers: HeaderMap,
) -> Response {
    let hash = info_hash.trim().to_lowercase();
    let (handle, file_idx, file_name, file_size) = {
        let map = engine.active.read().await;
        match map.get(&hash) {
            Some(t) => (
                Arc::clone(&t.handle),
                query.file_idx.unwrap_or(t.file_idx),
                t.file_name.clone(),
                t.file_size,
            ),
            None => return (StatusCode::NOT_FOUND, "Stream not initialized").into_response(),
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
    let timed_stream = futures::stream::unfold((reader_stream, false), |(mut rs, errored)| async move {
        if errored {
            return None;
        }
        match tokio::time::timeout(Duration::from_secs(20), rs.next()).await {
            Ok(Some(Ok(bytes))) => Some((Ok(bytes), (rs, false))),
            Ok(Some(Err(e))) => Some((Err(e), (rs, true))),
            Ok(None) => None,
            Err(_) => Some((
                Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "torrent piece read timeout",
                )),
                (rs, true),
            )),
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

async fn warm_torrent_ranges(
    handle: Arc<ManagedTorrent>,
    file_idx: usize,
    file_size: u64,
    byte_offset: u64,
    ahead_bytes: u64,
    tail_bytes: u64,
) {
    if file_size == 0 {
        return;
    }
    let Ok(mut stream) = handle.stream(file_idx).await else {
        return;
    };

    async fn read_chunk(
        s: &mut (impl tokio::io::AsyncRead + Unpin),
        mut remaining: u64,
        timeout_secs: u64,
    ) -> bool {
        let mut buf = vec![0u8; 256 * 1024];
        let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
        while remaining > 0 {
            let now = tokio::time::Instant::now();
            if now >= deadline {
                return false;
            }
            let want = (remaining as usize).min(buf.len());
            match tokio::time::timeout(deadline - now, s.read(&mut buf[..want])).await {
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => remaining = remaining.saturating_sub(n as u64),
                _ => return false,
            }
        }
        true
    }

    // 1. Container header (first 2 MB)
    let head = (2 * 1024 * 1024u64).min(file_size);
    let _ = read_chunk(&mut stream, head, 8).await;

    // 2. Container EOF seek index (MKV Cues / MP4 moov at end)
    if file_size > head + tail_bytes && tail_bytes > 0 {
        let tail_start = file_size.saturating_sub(tail_bytes);
        if stream.seek(SeekFrom::Start(tail_start)).await.is_ok() {
            let _ = read_chunk(&mut stream, tail_bytes, 6).await;
        }
    }

    // 3. Target playback seek offset (for near-seamless 4K mid-movie swaps)
    if byte_offset > head && byte_offset < file_size && ahead_bytes > 0 {
        let want = ahead_bytes.min(file_size.saturating_sub(byte_offset));
        if stream.seek(SeekFrom::Start(byte_offset)).await.is_ok() {
            let _ = read_chunk(&mut stream, want, 12).await;
        }
    }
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
    let mut magnet = format!("magnet:?xt=urn:btih:{info_hash}");
    let mut seen = std::collections::HashSet::new();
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
