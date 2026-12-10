# Code Style & Engineering Standards - Velvet

## 1. Core Principles
Write minimal, idiomatic, strongly typed code with strict separation between the shared Rust domain core (`velvet-core`) and UI clients.

## 2. Rust (`crates/*`, `apps/desktop/src-tauri`)
- **Edition**: Rust 2024.
- **Formatting & Lints**: Follow `rustfmt` defaults and keep `cargo check` / `cargo clippy` warning-free.
- **Error Handling**: Use `anyhow::Result` with `.context(...)` for application boundaries; never `.unwrap()` on network, filesystem, or user input.
- **Async & Concurrency**: Use Tokio async I/O (`tokio::try_join!` for independent TMDB calls); never block Tokio worker threads with synchronous I/O.
- **Serialization**: All API models use `#[serde(rename_all = "camelCase")]` so Rust, TypeScript, and Kotlin share one exact JSON schema.

## 3. TypeScript & React (`apps/desktop/src`)
- **Strict TypeScript**: `strict: true` in `tsconfig.json`; zero `any` types in API or component props.
- **Component Scope**: Keep components focused and composable (`Navbar`, `HeroBanner`, `MediaRow`, `MediaCard`, `DetailModal`, `PlayerOverlay`).
- **API Abstraction**: All backend calls go through `src/api.ts` (transparently bridging Tauri `invoke` and HTTP `/api/*` dev mode).
- **Accessibility & Focus**: Every interactive button/card must have clear `:focus-visible` styling to support keyboard and remote navigation.

## 4. Kotlin & Jetpack Compose for TV (`apps/tv`, Phase 2)
- Follow Compose for TV (`androidx.tv.material3`) D-pad focus guidelines (`focusRequester`, `TvLazyRow`, `Surface` scale/border focus states).
- Keep UI state unidirectional (`StateFlow<UiState>` in ViewModels).
