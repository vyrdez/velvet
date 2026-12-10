export interface MediaItem {
  id: number;
  mediaType: "movie" | "tv";
  title: string;
  overview: string;
  posterUrl: string | null;
  backdropUrl: string | null;
  releaseDate: string | null;
  year: string | null;
  rating: number;
  voteCount: number;
  genreIds: number[];
}

export interface HomeFeed {
  hero: MediaItem | null;
  trendingAll: MediaItem[];
  trendingMovies: MediaItem[];
  trendingTv: MediaItem[];
  topRatedMovies: MediaItem[];
  topRatedTv: MediaItem[];
  nowPlaying: MediaItem[];
}

export interface CastMember {
  id: number;
  name: string;
  character: string;
  profileUrl: string | null;
}

export interface SeasonSummary {
  seasonNumber: number;
  name: string;
  episodeCount: number;
  airDate: string | null;
  posterUrl: string | null;
}

export interface EpisodeItem {
  episodeNumber: number;
  seasonNumber: number;
  name: string;
  overview: string;
  stillUrl: string | null;
  airDate: string | null;
  runtime: number | null;
  rating: number;
}

export interface MediaDetail {
  id: number;
  mediaType: "movie" | "tv";
  imdbId: string | null;
  title: string;
  tagline: string | null;
  overview: string;
  posterUrl: string | null;
  backdropUrl: string | null;
  logoUrl: string | null;
  releaseDate: string | null;
  year: string | null;
  runtime: number | null;
  rating: number;
  voteCount: number;
  genres: string[];
  cast: CastMember[];
  seasons: SeasonSummary[];
  recommendations: MediaItem[];
}

export interface StreamSource {
  id: string;
  infoHash: string;
  fileIdx: number | null;
  title: string;
  provider: string;
  quality: "4K" | "1080p" | "720p" | "SD" | string;
  hdr: string | null;
  codec: string | null;
  audio: string | null;
  sizeLabel: string | null;
  sizeBytes: number | null;
  seeders: number;
  filename: string | null;
  score: number;
  isBrowserFriendly: boolean;
  trackers: string[];
}

export interface ActiveStreamInfo {
  infoHash: string;
  fileIdx: number;
  fileName: string;
  fileSize: number;
  streamUrl: string;
  downloadedBytes: number;
  downloadSpeedMbps: number;
  peersLive: number;
  progressPct: number;
  state: string;
}

export interface MpvStatus {
  available: boolean;
  path: string | null;
}

export interface WatchHistoryEntry {
  item: MediaItem;
  episodeLabel?: string;
  watchedAt: number;
}

export interface VelvetSettings {
  autoLaunchMpv: boolean;
}
