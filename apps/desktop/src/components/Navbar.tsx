import { Bookmark, Film, Home, Search, Settings, Tv, X } from "lucide-react";
import type { RefObject } from "react";
import type { MpvStatus } from "../types";

export type NavTab = "home" | "movies" | "tv" | "saved";

interface NavbarProps {
  tab: NavTab;
  onTabChange: (tab: NavTab) => void;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  mpvStatus: MpvStatus;
  savedCount: number;
  searchInputRef?: RefObject<HTMLInputElement | null>;
  onOpenSettings: () => void;
}

export function Navbar({
  tab,
  onTabChange,
  searchQuery,
  onSearchChange,
  mpvStatus,
  savedCount,
  searchInputRef,
  onOpenSettings,
}: NavbarProps) {
  const navItems: { id: NavTab; label: string; icon: typeof Home }[] = [
    { id: "home", label: "Home", icon: Home },
    { id: "movies", label: "Movies", icon: Film },
    { id: "tv", label: "Series", icon: Tv },
    { id: "saved", label: savedCount > 0 ? `Saved (${savedCount})` : "Saved", icon: Bookmark },
  ];

  return (
    <header className="fixed top-0 inset-x-0 z-40 px-6 pt-4 pointer-events-none">
      <div className="max-w-[1440px] mx-auto flex items-center justify-between gap-4 pointer-events-auto">
        {/* Brand */}
        <button
          onClick={() => {
            onSearchChange("");
            onTabChange("home");
          }}
          className="glass-chip rounded-full px-4 py-2 flex items-center gap-2.5 hover:bg-white/10 transition cursor-pointer"
        >
          <span className="w-2.5 h-2.5 rounded-full bg-[#3d9bff] shadow-[0_0_12px_#3d9bff]" />
          <span className="font-display text-lg font-bold tracking-tight text-[#f6f5f3]">
            Velvet
          </span>
        </button>

        {/* Center Nav Pill */}
        <nav className="glass rounded-full p-1.5 flex items-center gap-1">
          {navItems.map(({ id, label, icon: Icon }) => {
            const active = tab === id && !searchQuery.trim();
            return (
              <button
                key={id}
                onClick={() => {
                  onSearchChange("");
                  onTabChange(id);
                }}
                className={`px-4 py-1.5 rounded-full text-sm font-medium flex items-center gap-2 transition cursor-pointer ${
                  active
                    ? "bg-[#f6f5f3] text-[#08080b]"
                    : "text-[#aaa8b2] hover:text-[#f6f5f3] hover:bg-white/8"
                }`}
              >
                <Icon className="w-3.5 h-3.5" />
                <span>{label}</span>
              </button>
            );
          })}
        </nav>

        {/* Search + Player Badge */}
        <div className="flex items-center gap-2.5">
          <div className="glass rounded-full px-3.5 py-1.5 flex items-center gap-2 w-56 focus-within:w-72 transition-all duration-300">
            <Search className="w-4 h-4 text-[#74727d] shrink-0" />
            <input
              ref={searchInputRef}
              value={searchQuery}
              onChange={(e) => onSearchChange(e.target.value)}
              placeholder="Search movies & series..."
              className="bg-transparent text-sm text-[#f6f5f3] placeholder-[#74727d] outline-none w-full"
            />
            {searchQuery ? (
              <button
                onClick={() => onSearchChange("")}
                className="text-[#aaa8b2] hover:text-white cursor-pointer"
                aria-label="Clear search"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            ) : (
              <kbd className="hidden sm:inline-flex items-center justify-center px-1.5 py-0.5 text-[10px] font-semibold text-[#74727d] bg-white/[0.06] border border-white/10 rounded-md shrink-0">
                /
              </kbd>
            )}
          </div>

          <div
            title={
              mpvStatus.available
                ? `Native 4K MPV ready (${mpvStatus.path})`
                : "MPV not detected — using built-in player"
            }
            className={`glass-chip rounded-full px-3 py-1.5 text-xs font-semibold tracking-wide flex items-center gap-1.5 ${
              mpvStatus.available ? "text-[#34d399]" : "text-[#aaa8b2]"
            }`}
          >
            <span
              className={`w-1.5 h-1.5 rounded-full ${
                mpvStatus.available ? "bg-[#34d399]" : "bg-[#74727d]"
              }`}
            />
            {mpvStatus.available ? "MPV 4K" : "Web Player"}
          </div>

          <button
            onClick={onOpenSettings}
            className="btn-glass w-9 h-9 rounded-full flex items-center justify-center text-[#aaa8b2] hover:text-[#f6f5f3] cursor-pointer"
            aria-label="Settings"
            title="Settings"
          >
            <Settings className="w-4 h-4" />
          </button>
        </div>
      </div>
    </header>
  );
}
