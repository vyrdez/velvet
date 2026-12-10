import { Star } from "lucide-react";
import type { MediaItem } from "../types";

interface MediaCardProps {
  item: MediaItem;
  onSelect: (item: MediaItem) => void;
  badge?: string;
}

export function MediaCard({ item, onSelect, badge }: MediaCardProps) {
  return (
    <button
      onClick={() => onSelect(item)}
      className="group relative flex flex-col text-left shrink-0 w-[168px] md:w-[186px] focus:outline-none cursor-pointer"
    >
      <div className="relative aspect-[2/3] w-full rounded-2xl overflow-hidden bg-[#15151b] border border-white/8 transition-all duration-300 group-hover:scale-[1.035] group-hover:border-white/25 group-hover:shadow-[0_18px_40px_rgba(0,0,0,0.65)] group-focus-visible:ring-2 group-focus-visible:ring-[#3d9bff]">
        {item.posterUrl ? (
          <img
            src={item.posterUrl}
            alt={item.title}
            loading="lazy"
            className="w-full h-full object-cover transition duration-500 group-hover:scale-105"
          />
        ) : (
          <div className="w-full h-full flex items-center justify-center text-xs text-[#74727d] px-3 text-center">
            {item.title}
          </div>
        )}

        <div className="absolute inset-0 bg-gradient-to-t from-black/75 via-transparent to-transparent opacity-0 group-hover:opacity-100 transition-opacity duration-300" />

        {badge && (
          <div className="absolute top-2.5 left-2.5 px-2 py-0.5 rounded-full text-[10px] font-bold tracking-wide bg-[#3d9bff]/90 text-white shadow-[0_4px_12px_rgba(61,155,255,0.4)]">
            {badge}
          </div>
        )}

        {item.rating > 0 && (
          <div className="absolute top-2.5 right-2.5 glass-chip rounded-full px-2 py-0.5 text-[11px] font-semibold text-[#ffc857] flex items-center gap-1">
            <Star className="w-2.5 h-2.5 fill-[#ffc857]" />
            {item.rating.toFixed(1)}
          </div>
        )}
      </div>

      <div className="mt-2.5 px-0.5">
        <p className="text-sm font-medium text-[#f6f5f3] truncate group-hover:text-white">
          {item.title}
        </p>
        <p className="text-xs text-[#74727d] mt-0.5">
          {item.year || "—"} · {item.mediaType === "tv" ? "Series" : "Movie"}
        </p>
      </div>
    </button>
  );
}
