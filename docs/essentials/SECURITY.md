# Security Policy & Architecture - Velvet

## 1. Security Principles
- **Zero Telemetry**: Velvet bundles no analytics, ad SDKs, crash reporters, or third-party tracking scripts.
- **Local-First Execution**: All torrent streaming and metadata aggregation run locally on the user's device (`127.0.0.1` loopback by default for the embedded HTTP Range streamer).
- **Secret Isolation**: `TMDB_API_KEY` is loaded from `.env` or process environment variables and must never be committed to Git, hardcoded in frontend bundles, or logged.

## 2. Network & Storage Boundaries
- **Outbound Connections**: Limited to `api.themoviedb.org`, `image.tmdb.org`, `torrentio.strem.fun`, and BitTorrent DHT/tracker peers when a user initiates playback.
- **P2P Notice**: Direct BitTorrent streaming (`librqbit`) connects to public peer swarms from the host network unless routed through a VPN.
- **Ephemeral Cache**: Active torrent data is stored under the OS temp cache (`velvet-cache`), capped at 2 active torrents, and deleted upon eviction or stop.

## 3. Desktop & TV Hardening
- **Tauri IPC**: Only explicitly registered Velvet commands are exposed to the WebView; no arbitrary shell execution commands are exposed to frontend JavaScript.
- **External Player Launch**: `mpv` is spawned using literal argument arrays (`Command::new`)—never interpolated into a shell string—to prevent command injection from media titles.
