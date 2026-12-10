import { Bookmark, Check, Info, Play, Star } from "lucide-react";
import type { MediaItem } from "../types";

interface HeroBannerProps {
  item: MediaItem;
  isSaved: boolean;
  onPlay: (item: MediaItem) => void;
  onDetails: (item: MediaItem) => void;
  onToggleSave: (item: MediaItem) => void;
}

export function HeroBanner({
  item,
  isSaved,
  onPlay,
  onDetails,
  onToggleSave,
}: HeroBannerProps) {
  return (
    <section className="relative w-full h-[76vh] min-h-[520px] max-h-[760px] overflow-hidden">
      {item.backdropUrl && (
        <img
          src={item.backdropUrl}
          alt={item.title}
          className="absolute inset-0 w-full h-full object-cover object-center scale-[1.02]"
        />
      )}

      {/* Cinema OLED gradient vignettes */}
      <div className="absolute inset-0 bg-gradient-to-t from-[#08080b] via-[#08080b]/45 to-[#08080b]/35" />
      <div className="absolute inset-0 bg-gradient-to-r from-[#08080b]/95 via-[#08080b]/45 to-transparent" />

      <div className="relative z-10 h-full max-w-[1440px] mx-auto px-8 pb-16 flex flex-col justify-end">
        <div className="max-w-2xl space-y-4">
          <div className="flex items-center gap-2.5 text-xs font-semibold uppercase tracking-wider">
            <span className="glass-chip px-2.5 py-1 rounded-full text-[#3d9bff]">
              {item.mediaType === "tv" ? "Series" : "Movie"}
            </span>
            {item.year && (
              <span className="glass-chip px-2.5 py-1 rounded-full text-[#f6f5f3]">
                {item.year}
              </span>
            )}
            {item.rating > 0 && (
              <span className="glass-chip px-2.5 py-1 rounded-full text-[#ffc857] flex items-center gap-1">
                <Star className="w-3 h-3 fill-[#ffc857]" />
                {item.rating.toFixed(1)}
              </span>
            )}
          </div>

          <h1 className="font-display text-4xl md:text-6xl font-extrabold tracking-tight text-[#f6f5f3] leading-[1.06] drop-shadow-lg">
            {item.title}
          </h1>

          <p className="text-[#aaa8b2] text-sm md:text-base leading-relaxed line-clamp-3 max-w-xl">
            {item.overview}
          </p>

          <div className="flex items-center gap-3 pt-2">
            <button
              onClick={() => onPlay(item)}
              className="px-6 py-3 rounded-full bg-[#f6f5f3] text-[#08080b] font-semibold text-sm flex items-center gap-2 hover:bg-white active:scale-[0.98] transition cursor-pointer shadow-[0_8px_30px_rgba(255,255,255,0.18)]"
            >
              <Play className="w-4 h-4 fill-current" />
              Watch Now
            </button>

            <button
              onClick={() => onDetails(item)}
              className="btn-glass px-5 py-3 rounded-full text-sm font-medium flex items-center gap-2 cursor-pointer"
            >
              <Info className="w-4 h-4" />
              Details & Streams
            </button>

            <button
              onClick={() => onToggleSave(item)}
              className="btn-glass w-11 h-11 rounded-full flex items-center justify-center cursor-pointer"
              aria-label={isSaved ? "Remove from saved" : "Save title"}
            >
              {isSaved ? (
                <Check className="w-4 h-4 text-[#34d399]" />
              ) : (
                <Bookmark className="w-4 h-4" />
              )}
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
