# Velvet

OLED-dark, Rust-powered cinema streaming app built for **Windows PC** (Tauri v2 + native `mpv` 4K HDR) and **Android TV / Google TV** (standalone `.apk`).

## Project Structure
- `crates/velvet-core` — Shared pure-Rust engine (TMDB v3, Torrentio 4K HDR scorer, `librqbit` BitTorrent HTTP Range streamer).
- `crates/velvet-server` — Standalone Axum REST + Range streaming server for dev QA and optional LAN mode.
- `apps/desktop` — Tauri v2 + React 19 + Tailwind v4 Windows desktop app with native `mpv` 4K HDR launcher.
- `apps/tv` — Standalone Android TV / Google TV app (Jetpack Compose for TV + Media3 ExoPlayer 4K HDR, `arm64-v8a`).
