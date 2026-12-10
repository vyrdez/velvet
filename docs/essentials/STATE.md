# Project State & Milestone Tracker - Velvet

**Last Updated:** 2026-12-09
**Workspace Root:** `D:\AI\velvet`
**Current Phase:** Desktop Release Binary Built (Focusing on Desktop Polish & QA)

## 1. Completed & Verified
- [x] Installed `agent-browser` (`v0.45.0`) + Chrome for Testing (`159.0.8154.59`) for live visual QA.
- [x] Extracted OLED dark design tokens & stylesheet into `design-ref/`.
- [x] Copied `TMDB_API_KEY` into `D:\AI\velvet\.env` and added `.gitignore` + root `README.md`.
- [x] Built & verified `crates/velvet-core` & `crates/velvet-server` (`cargo check` & `cargo build -p velvet-server` passed: 0 errors, 0 warnings).
- [x] Built & verified `apps/desktop` React 19 + Vite + Tailwind v4 OLED glass UI (`tsc -b && vite build` passed).
- [x] Upgraded `apps/desktop` UI with Continue Watching history (`velvet.history.v1`), DetailModal quality filters (`All`, `4K`, `1080p`, `HDR`), Cast & More Like This rows, `SettingsModal` (`velvet.settings.v1` + MPV status), and `Escape` / `/` keyboard shortcuts (`npm run build` passed).
- [x] Built & verified `apps/desktop/src-tauri` Tauri v2 Windows host + `mpv.rs` 4K HDR launcher + app icons (`cargo check` passed: 0 errors, 0 warnings).
- [x] Installed `mpv` (`v0.42.0-3-g902818753`, `libplacebo v7.387.0`) at `tools/mpv/mpv.exe` (`119.06 MB`) for native 4K HDR/HEVC/MKV desktop playback.
- [x] Built & verified optimized release Windows binary: `apps/desktop/src-tauri/target/release/velvet-desktop.exe` (`22.00 MB`, `23,067,648` bytes).
- [x] Ran live end-to-end visual & functional QA via `agent-browser` (`design-ref/qa/01-home.png`, `02-detail-streams.png`): HTTP 200 on backend & frontend, 0 console/runtime errors, 24 Torrentio streams resolved.
- [x] Fixed `HDRip` false-positive HDR badge and filename-first resolution detection in `crates/velvet-core/src/torrentio.rs` based on QA findings.
- [x] Installed Android API 35 (`platforms;android-35`, `build-tools;35.0.0`) and NDK r27c (`ndk;27.2.12479018`).
- [x] Built & verified Sony BRAVIA XR-55A80J Android TV debug APK: `apps/tv/app/build/outputs/apk/debug/app-debug.apk` (`19.13 MB`, `BUILD SUCCESSFUL`).
- [x] Created & synced `docs/essentials/` (`AGENTS.md`, `ARCHITECTURE.md`, `CODE_STYLE.md`, `DESIGN_SYSTEM.md`, `PRD.md`, `README.md`, `SECURITY.md`, `STATE.md`).

## 2. Next Steps (Desktop First)
- [ ] Smoke-test launching `velvet-desktop.exe` directly and verify native `mpv` handoff + upgraded Desktop UI (`SettingsModal`, Continue Watching, stream filters).
- [ ] Package Windows NSIS/MSI installer (`npm run tauri build` in `apps/desktop`) if an installer bundle is desired.
- [ ] Add subtitle support (OpenSubtitles / embedded track selector) and in-app playback polish.
- [ ] (Phase 2 — TV) Cross-compile `velvet-core` JNI library (`aarch64-linux-android` via `cargo-ndk`) into `apps/tv/app/src/main/jniLibs/arm64-v8a/libvelvet_core.so` for 100% standalone on-TV P2P playback without LAN server.
- [ ] (Phase 2 — TV) Sideload `app-debug.apk` onto Sony BRAVIA XR-55A80J via ADB over Wi-Fi or USB.
