import {
  Bookmark,
  Check,
  Clock,
  Film,
  Loader2,
  Play,
  Sparkles,
  Star,
  Users,
  X,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { velvetApi } from "../api";
import type { EpisodeItem, MediaDetail, MediaItem, StreamSource } from "../types";

type StreamQualityFilter = "all" | "4k" | "1080p" | "hdr";

interface DetailModalProps {
  item: MediaItem;
  autoPlay?: boolean;
  isSaved: boolean;
  onToggleSave: (item: MediaItem) => void;
  onClose: () => void;
  onSelectItem: (item: MediaItem) => void;
  onStartStream: (
    source: StreamSource,
    title: string,
    item: MediaItem,
    episodeLabel?: string
  ) => void;
}

function getInitials(name: string): string {
  const parts = name.trim().split(/\s+/);
  if (parts.length === 0) return "?";
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase();
  return `${parts[0][0] ?? ""}${parts[parts.length - 1][0] ?? ""}`.toUpperCase();
}

export function DetailModal({
  item,
  autoPlay,
  isSaved,
  onToggleSave,
  onClose,
  onSelectItem,
  onStartStream,
}: DetailModalProps) {
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  const [detail, setDetail] = useState<MediaDetail | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(true);
  const [selectedSeason, setSelectedSeason] = useState(1);
  const [episodes, setEpisodes] = useState<EpisodeItem[]>([]);
  const [selectedEpisode, setSelectedEpisode] = useState(1);
  const [streams, setStreams] = useState<StreamSource[]>([]);
  const [streamFilter, setStreamFilter] = useState<StreamQualityFilter>("all");
  const [loadingStreams, setLoadingStreams] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [didAutoPlay, setDidAutoPlay] = useState(false);

  useEffect(() => {
    let cancelled = false;
    scrollContainerRef.current?.scrollTo({ top: 0, behavior: "smooth" });
    setLoadingDetail(true);
    setDetail(null);
    setEpisodes([]);
    setStreams([]);
    setStreamFilter("all");
    setSelectedSeason(1);
    setSelectedEpisode(1);
    setDidAutoPlay(false);
    setError(null);
    velvetApi
      .getMediaDetail(item.mediaType, item.id)
      .then((d) => {
        if (cancelled) return;
        setDetail(d);
        if (d.seasons.length > 0) {
          setSelectedSeason(d.seasons[0].seasonNumber);
        }
      })
      .catch((e) => !cancelled && setError(String(e)))
      .finally(() => !cancelled && setLoadingDetail(false));
    return () => {
      cancelled = true;
    };
  }, [item.id, item.mediaType]);

  useEffect(() => {
    if (!detail || detail.mediaType !== "tv") return;
    let cancelled = false;
    velvetApi
      .getSeasonEpisodes(detail.id, selectedSeason)
      .then((eps) => {
        if (cancelled) return;
        setEpisodes(eps);
        if (eps.length > 0) setSelectedEpisode(eps[0].episodeNumber);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [detail, selectedSeason]);

  useEffect(() => {
    if (!detail?.imdbId) return;
    let cancelled = false;
    setLoadingStreams(true);
    setStreams([]);
    setStreamFilter("all");
    velvetApi
      .resolveStreams(
        detail.mediaType,
        detail.imdbId,
        detail.mediaType === "tv" ? selectedSeason : undefined,
        detail.mediaType === "tv" ? selectedEpisode : undefined
      )
      .then((list) => {
        if (cancelled) return;
        setStreams(list);
        if (autoPlay && !didAutoPlay && list.length > 0) {
          setDidAutoPlay(true);
          const epLabel =
            detail.mediaType === "tv" ? `S${selectedSeason}E${selectedEpisode}` : undefined;
          const label = epLabel ? `${detail.title} · ${epLabel}` : detail.title;
          onStartStream(list[0], label, item, epLabel);
        }
      })
      .catch((e) => !cancelled && setError(String(e)))
      .finally(() => !cancelled && setLoadingStreams(false));
    return () => {
      cancelled = true;
    };
  }, [detail, selectedSeason, selectedEpisode, autoPlay, didAutoPlay, onStartStream, item]);

  const episodeLabel =
    detail?.mediaType === "tv" ? `S${selectedSeason}E${selectedEpisode}` : undefined;

  const playLabel = episodeLabel
    ? `${detail?.title ?? item.title} · ${episodeLabel}`
    : (detail?.title ?? item.title);

  const filterCounts = useMemo(() => {
    let count4k = 0;
    let count1080p = 0;
    let countHdr = 0;
    for (const s of streams) {
      const q = s.quality.toUpperCase();
      if (q === "4K" || q.includes("2160")) count4k++;
      if (q === "1080P") count1080p++;
      if (s.hdr) countHdr++;
    }
    return {
      all: streams.length,
      "4k": count4k,
      "1080p": count1080p,
      hdr: countHdr,
    };
  }, [streams]);

  const filteredStreams = useMemo(() => {
    if (streamFilter === "all") return streams;
    return streams.filter((s) => {
      const q = s.quality.toUpperCase();
      if (streamFilter === "4k") return q === "4K" || q.includes("2160");
      if (streamFilter === "1080p") return q === "1080P";
      if (streamFilter === "hdr") return Boolean(s.hdr);
      return true;
    });
  }, [streams, streamFilter]);

  const allFilterOptions: { id: StreamQualityFilter; label: string; count: number }[] = [
    { id: "all", label: "All", count: filterCounts.all },
    { id: "4k", label: "4K", count: filterCounts["4k"] },
    { id: "1080p", label: "1080p", count: filterCounts["1080p"] },
    { id: "hdr", label: "HDR", count: filterCounts.hdr },
  ];
  const filterOptions = allFilterOptions.filter((opt) => opt.id === "all" || opt.count > 0);

  return (
    <div
      className="fixed inset-0 z-50 bg-black/75 backdrop-blur-md flex items-center justify-center p-4 md:p-8"
      onClick={onClose}
    >
      <div
        ref={scrollContainerRef}
        className="glass-strong rounded-3xl w-full max-w-4xl max-h-[88vh] overflow-y-auto no-scrollbar relative"
        onClick={(e) => e.stopPropagation()}
      >
        <button
          onClick={onClose}
          className="btn-glass fixed md:absolute top-4 right-4 z-20 w-9 h-9 rounded-full flex items-center justify-center cursor-pointer"
          aria-label="Close"
        >
          <X className="w-4 h-4" />
        </button>

        {/* Header Backdrop */}
        <div className="relative h-64 md:h-80 w-full overflow-hidden rounded-t-3xl">
          {(detail?.backdropUrl || item.backdropUrl) && (
            <img
              src={detail?.backdropUrl || item.backdropUrl || ""}
              alt={item.title}
              className="w-full h-full object-cover"
            />
          )}
          <div className="absolute inset-0 bg-gradient-to-t from-[#0e0e14] via-[#0e0e14]/45 to-transparent" />
          <div className="absolute bottom-5 left-6 right-6 flex flex-col gap-2">
            <h2 className="font-display text-3xl md:text-4xl font-extrabold text-[#f6f5f3]">
              {detail?.title || item.title}
            </h2>
            <div className="flex flex-wrap items-center gap-2 text-xs text-[#aaa8b2]">
              {(detail?.year || item.year) && <span>{detail?.year || item.year}</span>}
              {detail?.runtime && (
                <span className="flex items-center gap-1">
                  · <Clock className="w-3 h-3" /> {detail.runtime}m
                </span>
              )}
              {(detail?.rating ?? item.rating) > 0 && (
                <span className="text-[#ffc857] flex items-center gap-1 font-semibold">
                  · <Star className="w-3 h-3 fill-[#ffc857]" />
                  {(detail?.rating ?? item.rating).toFixed(1)}
                </span>
              )}
              {detail?.genres.slice(0, 3).map((g) => (
                <span key={g} className="glass-chip px-2 py-0.5 rounded-full text-[#f6f5f3]">
                  {g}
                </span>
              ))}
            </div>
          </div>
        </div>

        {/* Body */}
        <div className="p-6 space-y-6">
          {loadingDetail ? (
            <div className="flex items-center gap-2 text-sm text-[#aaa8b2] py-6">
              <Loader2 className="w-4 h-4 animate-spin" /> Loading details...
            </div>
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-3">
                <button
                  disabled={streams.length === 0}
                  onClick={() => streams[0] && onStartStream(streams[0], playLabel, item, episodeLabel)}
                  className="px-6 py-2.5 rounded-full bg-[#f6f5f3] text-[#08080b] font-semibold text-sm flex items-center gap-2 hover:bg-white disabled:opacity-40 transition cursor-pointer"
                >
                  <Play className="w-4 h-4 fill-current" />
                  {streams[0]
                    ? `Play Best (${streams[0].quality}${streams[0].hdr ? ` ${streams[0].hdr}` : ""})`
                    : loadingStreams
                      ? "Finding 4K Streams..."
                      : "No Streams Found"}
                </button>

                <button
                  onClick={() => onToggleSave(item)}
                  className="btn-glass px-4 py-2.5 rounded-full text-sm font-medium flex items-center gap-2 cursor-pointer"
                >
                  {isSaved ? (
                    <>
                      <Check className="w-4 h-4 text-[#34d399]" /> Saved
                    </>
                  ) : (
                    <>
                      <Bookmark className="w-4 h-4" /> Save
                    </>
                  )}
                </button>
              </div>

              <p className="text-sm text-[#aaa8b2] leading-relaxed">
                {detail?.overview || item.overview}
              </p>

              {/* TV Seasons & Episodes */}
              {detail?.mediaType === "tv" && detail.seasons.length > 0 && (
                <div className="space-y-3">
                  <div className="flex items-center gap-2 overflow-x-auto no-scrollbar">
                    {detail.seasons.map((s) => (
                      <button
                        key={s.seasonNumber}
                        onClick={() => setSelectedSeason(s.seasonNumber)}
                        className={`px-3.5 py-1.5 rounded-full text-xs font-semibold shrink-0 transition cursor-pointer ${
                          selectedSeason === s.seasonNumber
                            ? "bg-[#3d9bff] text-white"
                            : "btn-glass text-[#aaa8b2]"
                        }`}
                      >
                        {s.name}
                      </button>
                    ))}
                  </div>

                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 max-h-48 overflow-y-auto pr-1">
                    {episodes.map((ep) => (
                      <button
                        key={ep.episodeNumber}
                        onClick={() => setSelectedEpisode(ep.episodeNumber)}
                        className={`text-left p-2.5 rounded-xl border transition cursor-pointer ${
                          selectedEpisode === ep.episodeNumber
                            ? "bg-[#3d9bff]/15 border-[#3d9bff]/60 text-white"
                            : "bg-white/4 border-white/8 text-[#aaa8b2] hover:bg-white/8"
                        }`}
                      >
                        <div className="text-xs font-semibold text-[#f6f5f3] truncate">
                          E{ep.episodeNumber}. {ep.name}
                        </div>
                        {ep.overview && (
                          <p className="text-[11px] text-[#74727d] line-clamp-1 mt-0.5">
                            {ep.overview}
                          </p>
                        )}
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {/* Streams List */}
              <div className="space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <h3 className="font-display text-base font-bold text-[#f6f5f3] flex items-center gap-2">
                    <Sparkles className="w-4 h-4 text-[#3d9bff]" />
                    Available Streams ({filteredStreams.length})
                  </h3>
                  {loadingStreams && (
                    <span className="text-xs text-[#aaa8b2] flex items-center gap-1.5">
                      <Loader2 className="w-3.5 h-3.5 animate-spin" /> Resolving Torrentio...
                    </span>
                  )}
                </div>

                {streams.length > 0 && (
                  <div className="flex flex-wrap items-center gap-2">
                    {filterOptions.map((opt) => {
                      const active = streamFilter === opt.id;
                      return (
                        <button
                          key={opt.id}
                          onClick={() => setStreamFilter(opt.id)}
                          className={`px-3 py-1 rounded-full text-xs font-semibold transition flex items-center gap-1.5 cursor-pointer ${
                            active
                              ? "bg-[#3d9bff] text-white shadow-[0_0_16px_rgba(61,155,255,0.35)]"
                              : "btn-glass text-[#aaa8b2] hover:text-[#f6f5f3]"
                          }`}
                        >
                          <span>{opt.label}</span>
                          <span
                            className={`text-[10px] px-1.5 py-0.2 rounded-full ${
                              active ? "bg-white/20 text-white" : "bg-white/8 text-[#74727d]"
                            }`}
                          >
                            {opt.count}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                )}

                {error && (
                  <div className="text-xs text-red-400 bg-red-500/10 border border-red-500/20 rounded-xl px-3 py-2">
                    {error}
                  </div>
                )}

                <div className="space-y-2 max-h-64 overflow-y-auto pr-1">
                  {filteredStreams.map((s) => (
                    <button
                      key={s.id}
                      onClick={() => onStartStream(s, playLabel, item, episodeLabel)}
                      className="w-full text-left p-3 rounded-2xl bg-white/[0.04] hover:bg-white/[0.09] border border-white/8 hover:border-white/20 transition flex items-center justify-between gap-3 cursor-pointer"
                    >
                      <div className="min-w-0 space-y-1">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span
                            className={`px-2 py-0.5 rounded-md text-[11px] font-bold ${
                              s.quality === "4K"
                                ? "bg-[#3d9bff]/25 text-[#3d9bff]"
                                : "bg-white/10 text-[#f6f5f3]"
                            }`}
                          >
                            {s.quality}
                          </span>
                          {s.hdr && (
                            <span className="px-2 py-0.5 rounded-md text-[11px] font-semibold bg-amber-500/20 text-amber-300">
                              {s.hdr}
                            </span>
                          )}
                          {s.codec && (
                            <span className="px-2 py-0.5 rounded-md text-[11px] bg-white/8 text-[#aaa8b2]">
                              {s.codec}
                            </span>
                          )}
                          {s.audio && (
                            <span className="px-2 py-0.5 rounded-md text-[11px] bg-white/8 text-[#aaa8b2]">
                              {s.audio}
                            </span>
                          )}
                          {s.sizeLabel && (
                            <span className="text-[11px] text-[#74727d]">{s.sizeLabel}</span>
                          )}
                        </div>
                        <p className="text-xs text-[#aaa8b2] truncate">{s.title}</p>
                      </div>

                      <div className="shrink-0 flex items-center gap-3">
                        <span className="text-xs text-[#34d399] font-medium flex items-center gap-1">
                          <Users className="w-3.5 h-3.5" />
                          {s.seeders}
                        </span>
                        <span className="w-8 h-8 rounded-full bg-white/10 flex items-center justify-center text-white">
                          <Play className="w-3.5 h-3.5 fill-current" />
                        </span>
                      </div>
                    </button>
                  ))}
                </div>
              </div>

              {/* Cast Row */}
              {detail && detail.cast.length > 0 && (
                <div className="space-y-3 pt-1">
                  <h3 className="font-display text-base font-bold text-[#f6f5f3]">Cast</h3>
                  <div className="flex gap-4 overflow-x-auto no-scrollbar pb-1">
                    {detail.cast.map((member) => (
                      <div
                        key={member.id}
                        className="flex flex-col items-center text-center shrink-0 w-20"
                      >
                        <div className="w-16 h-16 rounded-full overflow-hidden bg-[#15151b] border border-white/10 flex items-center justify-center">
                          {member.profileUrl ? (
                            <img
                              src={member.profileUrl}
                              alt={member.name}
                              loading="lazy"
                              className="w-full h-full object-cover"
                            />
                          ) : (
                            <span className="text-xs font-semibold text-[#aaa8b2]">
                              {getInitials(member.name)}
                            </span>
                          )}
                        </div>
                        <p className="text-xs font-semibold text-[#f6f5f3] mt-2 w-full truncate">
                          {member.name}
                        </p>
                        {member.character && (
                          <p className="text-[11px] text-[#74727d] w-full truncate">
                            {member.character}
                          </p>
                        )}
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* More Like This Recommendations */}
              {detail && detail.recommendations.length > 0 && (
                <div className="space-y-3 pt-1">
                  <h3 className="font-display text-base font-bold text-[#f6f5f3] flex items-center gap-2">
                    <Film className="w-4 h-4 text-[#3d9bff]" />
                    More Like This
                  </h3>
                  <div className="flex gap-3.5 overflow-x-auto no-scrollbar pb-1">
                    {detail.recommendations.map((rec) => (
                      <button
                        key={`${rec.mediaType}-${rec.id}`}
                        onClick={() => onSelectItem(rec)}
                        className="group flex flex-col text-left shrink-0 w-[126px] focus:outline-none cursor-pointer"
                      >
                        <div className="relative aspect-[2/3] w-full rounded-xl overflow-hidden bg-[#15151b] border border-white/8 transition-all duration-300 group-hover:scale-[1.035] group-hover:border-white/25 group-focus-visible:ring-2 group-focus-visible:ring-[#3d9bff]">
                          {rec.posterUrl ? (
                            <img
                              src={rec.posterUrl}
                              alt={rec.title}
                              loading="lazy"
                              className="w-full h-full object-cover transition duration-500 group-hover:scale-105"
                            />
                          ) : (
                            <div className="w-full h-full flex items-center justify-center text-[11px] text-[#74727d] px-2 text-center">
                              {rec.title}
                            </div>
                          )}
                          {rec.rating > 0 && (
                            <div className="absolute top-2 right-2 glass-chip rounded-full px-1.5 py-0.5 text-[10px] font-semibold text-[#ffc857] flex items-center gap-0.5">
                              <Star className="w-2.5 h-2.5 fill-[#ffc857]" />
                              {rec.rating.toFixed(1)}
                            </div>
                          )}
                        </div>
                        <p className="text-xs font-medium text-[#f6f5f3] truncate mt-2 group-hover:text-white">
                          {rec.title}
                        </p>
                        <p className="text-[11px] text-[#74727d]">
                          {rec.year || "—"} · {rec.mediaType === "tv" ? "Series" : "Movie"}
                        </p>
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
