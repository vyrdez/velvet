import type {
  ActiveStreamInfo,
  EpisodeItem,
  HomeFeed,
  MediaDetail,
  MediaItem,
  MpvStatus,
  StreamSource,
} from "./types";

const isTauri = () =>
  typeof window !== "undefined" &&
  ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

async function httpJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, init);
  if (!res.ok) {
    const txt = await res.text().catch(() => res.statusText);
    throw new Error(txt || `HTTP ${res.status}`);
  }
  return res.json() as Promise<T>;
}

export const velvetApi = {
  async getHomeFeed(): Promise<HomeFeed> {
    if (isTauri()) return tauriInvoke<HomeFeed>("get_home_feed");
    return httpJson<HomeFeed>("/api/home");
  },

  async searchMedia(query: string, page = 1): Promise<MediaItem[]> {
    if (isTauri()) return tauriInvoke<MediaItem[]>("search_media", { query, page });
    const params = new URLSearchParams({ q: query, page: String(page) });
    return httpJson<MediaItem[]>(`/api/search?${params}`);
  },

  async getMediaDetail(mediaType: "movie" | "tv", id: number): Promise<MediaDetail> {
    if (isTauri()) return tauriInvoke<MediaDetail>("get_media_detail", { mediaType, id });
    return httpJson<MediaDetail>(`/api/detail/${mediaType}/${id}`);
  },

  async getSeasonEpisodes(tvId: number, season: number): Promise<EpisodeItem[]> {
    if (isTauri()) return tauriInvoke<EpisodeItem[]>("get_season_episodes", { tvId, season });
    return httpJson<EpisodeItem[]>(`/api/tv/${tvId}/season/${season}`);
  },

  async resolveStreams(
    mediaType: "movie" | "tv",
    imdbId: string,
    season?: number,
    episode?: number
  ): Promise<StreamSource[]> {
    if (isTauri()) {
      return tauriInvoke<StreamSource[]>("resolve_streams", {
        mediaType,
        imdbId,
        season: season ?? null,
        episode: episode ?? null,
      });
    }
    const params = new URLSearchParams({ media_type: mediaType, imdb_id: imdbId });
    if (season != null) params.set("season", String(season));
    if (episode != null) params.set("episode", String(episode));
    return httpJson<StreamSource[]>(`/api/streams?${params}`);
  },

  async startStream(
    infoHash: string,
    fileIdx: number | null,
    trackers: string[]
  ): Promise<ActiveStreamInfo> {
    if (isTauri()) {
      return tauriInvoke<ActiveStreamInfo>("start_stream", {
        infoHash,
        fileIdx,
        trackers,
      });
    }
    return httpJson<ActiveStreamInfo>("/api/stream/start", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ infoHash, fileIdx, trackers }),
    });
  },

  async getStreamStats(infoHash: string): Promise<ActiveStreamInfo | null> {
    if (isTauri()) return tauriInvoke<ActiveStreamInfo | null>("get_stream_stats", { infoHash });
    try {
      return await httpJson<ActiveStreamInfo>(`/api/stream/stats/${infoHash}`);
    } catch {
      return null;
    }
  },

  async stopStream(infoHash: string): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("stop_stream", { infoHash });
      return;
    }
    await httpJson(`/api/stream/stop/${infoHash}`, { method: "POST" });
  },

  async getMpvStatus(): Promise<MpvStatus> {
    if (isTauri()) return tauriInvoke<MpvStatus>("get_mpv_status");
    return { available: false, path: null };
  },

  async launchMpv(streamUrl: string, title: string): Promise<void> {
    if (isTauri()) {
      await tauriInvoke("launch_mpv", { streamUrl, title });
      return;
    }
    throw new Error("Native MPV playback is available in the Velvet desktop app.");
  },
};
