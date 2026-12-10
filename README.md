# Velvet

OLED-dark, Rust-powered cinema streaming app built for **Windows PC** (Tauri v2 + native `mpv` 4K HDR) and **Sony BRAVIA XR-55A80J Google TV** (standalone Android TV `.apk`).

## Project Structure
- `crates/velvet-core` — Shared pure-Rust engine (TMDB v3, Torrentio 4K HDR scorer, `librqbit` BitTorrent HTTP Range streamer).
- `crates/velvet-server` — Standalone Axum REST + Range streaming server for dev QA and optional LAN mode.
- `apps/desktop` — Tauri v2 + React 19 + Tailwind v4 Windows desktop app with native `mpv` 4K HDR launcher.
- `apps/tv` — Standalone Android TV / Google TV app (Jetpack Compose for TV + Media3 ExoPlayer 4K HDR) targeting Sony BRAVIA XR-55A80J (`arm64-v8a`).
- `docs/essentials/` — Full engineering documentation suite (`AGENTS.md`, `ARCHITECTURE.md`, `CODE_STYLE.md`, `DESIGN_SYSTEM.md`, `PRD.md`, `README.md`, `SECURITY.md`, `STATE.md`).

## Quick Start (PC)
```powershell
# 1. Configure .env with TMDB_API_KEY=...
# 2. Run desktop app in dev mode
cd D:\AI\velvet\apps\desktop
npm run tauri dev

# Or build the Windows desktop .exe
npm run tauri build
```
