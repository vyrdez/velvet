import { ChevronLeft, ChevronRight } from "lucide-react";
import { useRef } from "react";
import type { MediaItem } from "../types";
import { MediaCard } from "./MediaCard";

interface MediaRowProps {
  title: string;
  items: MediaItem[];
  onSelect: (item: MediaItem) => void;
  badges?: Record<string, string>;
}

export function MediaRow({ title, items, onSelect, badges }: MediaRowProps) {
  const scrollerRef = useRef<HTMLDivElement>(null);

  if (!items.length) return null;

  const scrollBy = (dir: -1 | 1) => {
    const el = scrollerRef.current;
    if (!el) return;
    el.scrollBy({ left: dir * el.clientWidth * 0.75, behavior: "smooth" });
  };

  return (
    <section className="space-y-3.5">
      <div className="flex items-center justify-between px-8 max-w-[1440px] mx-auto">
        <h2 className="font-display text-xl md:text-2xl font-bold tracking-tight text-[#f6f5f3]">
          {title}
        </h2>
        <div className="flex items-center gap-1.5">
          <button
            onClick={() => scrollBy(-1)}
            className="btn-glass w-8 h-8 rounded-full flex items-center justify-center cursor-pointer"
            aria-label={`Scroll ${title} left`}
          >
            <ChevronLeft className="w-4 h-4" />
          </button>
          <button
            onClick={() => scrollBy(1)}
            className="btn-glass w-8 h-8 rounded-full flex items-center justify-center cursor-pointer"
            aria-label={`Scroll ${title} right`}
          >
            <ChevronRight className="w-4 h-4" />
          </button>
        </div>
      </div>

      <div
        ref={scrollerRef}
        className="flex gap-4 overflow-x-auto no-scrollbar px-8 pb-2 max-w-[1440px] mx-auto"
      >
        {items.map((item) => {
          const key = `${item.mediaType}-${item.id}`;
          return (
            <MediaCard
              key={key}
              item={item}
              onSelect={onSelect}
              badge={badges?.[key]}
            />
          );
        })}
      </div>
    </section>
  );
}
