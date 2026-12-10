# Technical Architecture Specification - Velvet

## 1. High-Level Architecture

Velvet uses a **shared pure-Rust core** (`velvet-core`) that powers every platform target without Node.js or Docker runtime dependencies:

```
┌────────────────────────────────────────────────────────────────────┐
│                        Presentation Clients                        │
├─────────────────────────────────┬──────────────────────────────────┤
│   Windows PC (apps/desktop)     │  Sony XR-55A80J TV (apps/tv)     │
│   Tauri v2 + React + Tailwind   │  Jetpack Compose for TV (.apk)   │
│   Player: Native mpv (4K HDR)   │  Player: Media3 ExoPlayer / mpv  │
└────────────────┬────────────────┴─────────────────┬────────────────┘
                 │ Tauri IPC / Local HTTP           │ UniFFI / Local HTTP
┌────────────────▼──────────────────────────────────▼────────────────┐
│                      crates/velvet-core (Rust)                     │
│  • tmdb.rs      — TMDB v3 metadata, search, details, seasons/eps   │
│  • torrentio.rs — Torrentio resolver + 4K HDR/seeder scoring       │
│  • streamer.rs  — librqbit P2P engine + Axum HTTP Range server     │
│  • models.rs    — Unified camelCase serde domain contracts         │
└────────────────┬───────────────────────────────────────────────────┘
                 │
┌────────────────▼───────────────────────────────────────────────────┐
│                    crates/velvet-server (Rust)                     │
│  Standalone Axum REST + Stream server (dev QA + optional LAN mode) │
└────────────────────────────────────────────────────────────────────┘
```

## 2. Crate & Directory Responsibilities
- `crates/velvet-core`: Platform-agnostic library crate. Owns `VelvetEngine`, `TmdbClient`, `TorrentioClient`, and `StreamEngine` (`librqbit` + Axum `/stream/{info_hash}`).
- `crates/velvet-server`: Lightweight executable wrapping `velvet-core` on `0.0.0.0:47900` (API) and `127.0.0.1:47910` (Range stream) for local dev, `agent-browser` QA, and optional LAN streaming.
- `apps/desktop`: Tauri v2 Windows desktop app (`src/` React + Tailwind v4 UI, `src-tauri/` Rust host + native `mpv` launcher).
- `apps/tv` *(Phase 2)*: Standalone Android TV `.apk` targeting Sony BRAVIA XR-55A80J (`aarch64-linux-android`).

## 3. Streaming Pipeline (Zero Transcoding)
1. User selects a movie or episode → `velvet-core` resolves the IMDb ID via TMDB `/external_ids`.
2. `TorrentioClient` fetches streams from `torrentio.strem.fun`, parses resolution (`4K`/`1080p`/`720p`), HDR (`DV + HDR`, `HDR10+`, `HDR`), codec (`HEVC`, `AV1`, `H.264`), audio (`Atmos`, `TrueHD`, `DTS`, `DDP 5.1`, `AAC`), size, and seeders, and ranks them by a P2P-aware 4K HDR score.
3. `StreamEngine` adds the magnet to `librqbit`, waits for metadata, restricts download to the single target video file (`update_only_files`), and exposes `http://127.0.0.1:<port>/stream/{info_hash}?file_idx=N` with full `206 Partial Content` HTTP Range seeking.
4. Active torrents are capped at 2 concurrent sessions; older sessions are automatically evicted and deleted from the temp cache (`%TEMP%/velvet-cache`).
5. Desktop launches native `mpv` with hardware decoding (`--hwdec=auto-safe`) for native 4K HDR/HEVC/MKV/Dolby playback (falling back to HTML5 `<video>` if `mpv` is not installed).
