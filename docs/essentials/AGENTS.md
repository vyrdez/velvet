# Agent Guidelines & Engineering Protocols - Velvet

## 1. Overview
This document defines the operating rules, architectural invariants, verification workflow, and documentation maintenance protocol for AI agents and automated tools working in the **Velvet** repository (`D:\AI\velvet`).

Velvet is a Rust-powered OLED dark cinema streaming application built for:
1. **Windows PC (`apps/desktop`)**: Tauri v2 + React + Tailwind v4 + native `mpv` 4K HDR playback.
2. **Sony BRAVIA XR-55A80J (`apps/tv`, Phase 2)**: Standalone Android TV / Google TV `.apk` (Jetpack Compose for TV + native 4K HDR/Dolby Vision playback + embedded `velvet-core`).

## 2. Documentation Maintenance Contract
Whenever an architectural decision, dependency, API contract, visual token, security boundary, or phase milestone changes, update the matching file in `docs/essentials/` in the same session:
- `STATE.md`: Current phase, completed milestones, active blockers, verified build/test results, and next steps.
- `ARCHITECTURE.md`: Crate boundaries, data flow, streaming pipeline, and cross-platform integration.
- `DESIGN_SYSTEM.md`: Colors, glassmorphism tokens, typography, spacing, and D-pad focus rules.
- `PRD.md`: Scope, target platforms, user journeys, and acceptance criteria.
- `CODE_STYLE.md`: Rust, TypeScript/React, and Kotlin/Compose standards.
- `SECURITY.md`: Secret handling (`.env`), loopback/LAN binding, and threat model.

## 3. Engineering & Verification Protocols
1. **Single Source of Truth in `velvet-core`**: All TMDB metadata, Torrentio/addon resolution, stream scoring, and `librqbit` HTTP Range streaming live exclusively in `crates/velvet-core`. Never duplicate business logic in TypeScript or Kotlin.
2. **Compile & Check Before Reporting**:
   - Rust: `cargo check --workspace` (and `cargo test --workspace` when tests exist).
   - Desktop UI: `npm run build` (`tsc -b && vite build`) in `apps/desktop`.
3. **Visual QA with `agent-browser`**:
   - Use `agent-browser` (Chrome for Testing) against the local Vite + `velvet-server` dev stack to inspect layout, glassmorphism blur, contrast, overflow, and responsive grids before declaring UI work complete.
4. **Secret Hygiene**: Never commit or echo `TMDB_API_KEY` or `.env` files.
