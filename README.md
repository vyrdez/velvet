<div align="center">

# Velvet

**An OLED-dark, pure-Rust 4K HDR cinema app for Windows.**

[![Release](https://img.shields.io/github/v/release/vyrdez/velvet?style=flat-square&color=e50914&label=Release)](https://github.com/vyrdez/velvet/releases/latest)
[![Platform](https://img.shields.io/badge/Platform-Windows%20x64-151519?style=flat-square)](https://github.com/vyrdez/velvet/releases/latest)
[![Rust](https://img.shields.io/badge/Built%20with-Rust-151519?style=flat-square)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-151519?style=flat-square)](LICENSE)

[Download v1.0.0](https://github.com/vyrdez/velvet/releases/latest) · [Features](#features) · [Shortcuts](#keyboard-shortcuts) · [Build from Source](#building-from-source) · [License](LICENSE)

</div>

---

## Install (Windows)

Choose either the one-click installer or the portable archive from the [**Latest Release (v1.0.0)**](https://github.com/vyrdez/velvet/releases/latest):

- **Installer (Recommended):** Download **`VelvetSetup.exe`** and run it.
- **Portable:** Download **`Velvet-1.0.0-win64-portable.zip`**, extract all files to a folder (keep `Velvet.exe`, `libmpv-2.dll`, `yt-dlp.exe`, and `assets/` together), and launch **`Velvet.exe`**.

> Everything works out of the box. You can optionally add your own TMDB API key or connect **Real-Debrid / TorBox / AllDebrid** in **Settings**.

---

## Features

| | |
|---|---|
| **Built-In 4K HDR Player** | Pure-Rust GPU interface with embedded `libmpv` playback, `bt.2446a` HDR tone mapping, `Anime4K` & cinema upscaling shaders, `0–200%` volume boost, and a draggable Mini-Player. |
| **Instant CDN & P2P Streaming** | Built-in HTTP/CDN backends alongside Torrentio P2P and optional Debrid resolution. Starts fast and steps smoothly from `720p -> 1080p -> 2K -> 4K` with automatic slow-server failover. |
| **Subtitles & Audio** | Release-matched community subtitles (`OpenSubtitles v3`, `Gestdown`, `Wyzie`), live font/alignment/edge styling, `-0.5s / +0.5s` sync nudges, clean audio track deduplication, and `Skip Intro / Recap`. |
| **Profiles & Discovery** | Up to 5 local profiles with optional PIN locks, `Kids` / `Adults` filtering, 56 Studio avatars, on-device recommendations, local IMDb ratings, 14-genre & regional browsing, 7 UI languages, and a `Ctrl+K` Command Palette. |

---

## Keyboard Shortcuts

| Key | Action | Key | Action |
|---|---|---|---|
| `Ctrl+K` | Command Palette | `Space` / `K` | Play / Pause |
| `Left` / `Right` | Seek backward / forward | `Up` / `Down` | Volume (`0–200%`) |
| `C` / `A` | Cycle subtitle / audio track | `Z` / `X` | Subtitle sync (`-0.5s / +0.5s`) |
| `S` | Skip Intro / Recap | `N` | Play Next Episode |
| `P` / `F` | Mini-Player / Fullscreen | `?` | All Shortcuts overlay |

---

## Building from Source

<details>
<summary>Windows developer setup & workspace layout</summary>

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

### Project Structure
- [`crates/velvet-core`](crates/velvet-core) — Pure-Rust engine (TMDB v3, IMDb TSV sync, SQLite store, recommendations, HTTP/CDN & Torrentio resolvers, Debrid, subtitles, `librqbit` HTTP Range streamer).
- [`crates/velvet-native`](crates/velvet-native) — Native Windows desktop app (`eframe`/`glow`, embedded `libmpv` FBO renderer, shaders, Studio avatars).
- [`crates/velvet-setup`](crates/velvet-setup) — Native Windows installer (`VelvetSetup.exe`).
- [`crates/velvet-server`](crates/velvet-server) — Standalone Axum REST + Range streaming server for headless/LAN development.
- [`packaging/windows`](packaging/windows) — Portable bundle builder and Inno Setup (`velvet.iss`) scripts.
- [`apps/tv`](apps/tv) — Standalone Android TV / Google TV client (Phase 2, WIP).

</details>
