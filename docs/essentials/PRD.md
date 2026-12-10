# Product Requirements Document (PRD) - Velvet

## 1. Product Overview
**Velvet** is a personal, native Rust-powered cinema streaming application combining an OLED dark UI with free, zero-Debrid 4K HDR Torrentio P2P playback via `librqbit` and native hardware players.

## 2. Target Platforms
1. **Windows PC (`velvet-desktop`)**: Native Tauri v2 `.exe` with embedded `velvet-core` and native `mpv` playback for 4K HDR, HEVC, MKV, Dolby, and DTS.
2. **Sony BRAVIA XR-55A80J (`velvet-tv`, Phase 2)**: Standalone Android TV / Google TV `.apk` with full Sony remote D-pad navigation, Jetpack Compose for TV UI, embedded `velvet-core` (`librqbit`), and native 4K HDR / Dolby Vision playback.

## 3. Core User Journeys
- **Browse & Discover**: Instant home feed with a full-bleed hero spotlight and horizontal rails (Trending Today, Now Playing, Trending Series, Top Rated Movies/Series).
- **Search**: Fast debounced multi-search across movies and TV shows.
- **Watchlist**: Local Saved library persisted on-device.
- **1-Click Best 4K Play**: Clicking "Watch Now" or "Play Best" automatically resolves Torrentio streams, picks the highest-scored 4K HDR / high-seeder release, starts `librqbit`, and launches native `mpv`.
- **Manual Stream Picker**: View all resolved streams with quality (`4K`/`1080p`/`720p`), HDR (`DV`, `HDR10+`, `HDR`), codec, audio, file size, and seeder badges.
- **TV Series Support**: Season selector + episode list with per-episode Torrentio resolution.

## 4. Phased Delivery
- **Phase 1 (Current)**: Rust workspace (`velvet-core`, `velvet-server`), Tauri v2 Windows desktop app (`apps/desktop`), native `mpv` launcher, and `agent-browser` visual QA.
- **Phase 2 (Next)**: Cross-compile `velvet-core` for `aarch64-linux-android` and build the standalone Android TV `.apk` for the Sony XR-55A80J.
