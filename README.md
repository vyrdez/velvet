# Velvet

An OLED-dark, pure-Rust cinema desktop app for **Windows** built with [`eframe`/`egui`](https://github.com/emilk/egui), an embedded `libmpv` OpenGL (`GL_SRGB8_ALPHA8`) video surface, local SQLite personalization, and zero browser runtime dependencies.

## Features

- **Native GPU UI + Built-In `libmpv` Player** — Single-window `eframe`/`glow` UI rendering video directly into an OpenGL FBO (`bt.2446a` HDR tone mapping, `Anime4K` / cinema GLSL shader presets, `0–200%` volume boost, draggable `360x202` Mini-Player).
- **Streaming & Auto-Quality** — Torrentio + optional **Real-Debrid / TorBox / AllDebrid** HTTPS resolution, pre-warmed resume playback, stepped `720p -> 1080p -> 2K -> 4K` quality ladder with automatic slow-server failover and stall watchdog.
- **Audio & Subtitle Suite** — Clean multilingual track deduplication, automatic release-matched synced community subtitles (`OpenSubtitles v3`, `Gestdown`, `Wyzie`), right-column **Subtitles Variants** hot-swap cards, and `-0.5s / +0.5s` sync nudges.
- **Multi-Profile Personalization & Discovery** — Up to 5 local profiles (`argon2` PIN locks, 2-tier `Kids` / `Adults` maturity filtering, 56 Studio avatars), pure on-device IDF/MMR recommendation engine, local SQLite IMDb ratings, `Ctrl+K` fuzzy command palette, and genre browse with infinite scroll.
- **Anime & Multi-Season Support** — Cinemeta multi-season alignment for split-cour shows alongside `Anime4K` GLSL shaders.

## Quick Start (Windows Portable)

1. Download **`Velvet-0.1.0-win64-portable.zip`** from the [Latest Release](https://github.com/vyrdez/velvet/releases/latest).
2. Extract the entire archive to a folder (keep `Velvet.exe`, `libmpv-2.dll`, `yt-dlp.exe`, and `assets/` together).
3. Launch **`Velvet.exe`**.

> You can optionally override the built-in TMDB key or configure Real-Debrid / TorBox / AllDebrid inside **Settings**.

## Building from Source (Windows)

### Prerequisites
- Rust stable toolchain (`1.85+`, Edition `2024`)
- Runtime files placed alongside the binary (or inside `dist/`): `libmpv-2.dll`, `yt-dlp.exe`, and `assets/shaders/`
- A [TMDB v3 API key](https://www.themoviedb.org/settings/api)

```powershell
Copy-Item .env.example .env
# Edit .env and set TMDB_API_KEY=<your_key>

cargo test --workspace
cargo build --release -p velvet-native
```

To generate a portable bundle (`dist\Velvet-<version>-win64-portable.zip` + `SHA256SUMS.txt`):

```powershell
Copy-Item -Force target\release\velvet.exe dist\Velvet.exe
powershell -NoProfile -ExecutionPolicy Bypass -File packaging\windows\build_installer.ps1
```

## Project Structure

- [`crates/velvet-core`](crates/velvet-core) — Pure-Rust engine (TMDB v3 + Cinemeta alignment, IMDb TSV sync, SQLite store, recommendations, Torrentio, Debrid, subtitles, `librqbit` HTTP Range streamer, updater).
- [`crates/velvet-native`](crates/velvet-native) — Native Windows desktop app (`eframe`/`glow`, embedded `libmpv` FBO renderer, Harbor UI, shaders, Studio avatars).
- [`crates/velvet-server`](crates/velvet-server) — Standalone Axum REST + Range streaming server for headless/LAN development.
- [`packaging/windows`](packaging/windows) — Portable bundle builder and Inno Setup (`velvet.iss`) packaging scripts.
- [`apps/tv`](apps/tv) — Standalone Android TV / Google TV client (Phase 2, WIP).

## Key Shortcuts

| Key | Action |
|---|---|
| `Ctrl+K` | Global Command Palette |
| `Space` / `K` | Play / Pause |
| `Left` / `Right` | Seek backward / forward |
| `C` / `A` | Cycle subtitle / audio track |
| `S` | Skip Intro / Recap |
| `N` | Play Next Episode |
| `P` / `F` | Mini-Player / Fullscreen |
| `?` | Keyboard Shortcuts overlay |
