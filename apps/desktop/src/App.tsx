import { Loader2, Search } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { velvetApi } from "./api";
import { DetailModal } from "./components/DetailModal";
import { HeroBanner } from "./components/HeroBanner";
import { MediaCard } from "./components/MediaCard";
import { MediaRow } from "./components/MediaRow";
import { Navbar, type NavTab } from "./components/Navbar";
import { PlayerOverlay } from "./components/PlayerOverlay";
import { SettingsModal } from "./components/SettingsModal";
import type {
  ActiveStreamInfo,
  HomeFeed,
  MediaItem,
  MpvStatus,
  StreamSource,
  VelvetSettings,
  WatchHistoryEntry,
} from "./types";

const SAVED_KEY = "velvet.saved.v1";
const HISTORY_KEY = "velvet.history.v1";
const SETTINGS_KEY = "velvet.settings.v1";
const MAX_HISTORY_ITEMS = 20;

const DEFAULT_SETTINGS: VelvetSettings = {
  autoLaunchMpv: true,
};

export default function App() {
  const [tab, setTab] = useState<NavTab>("home");
  const [feed, setFeed] = useState<HomeFeed | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [searchQuery, setSearchQuery] = useState("");
  const [searchResults, setSearchResults] = useState<MediaItem[]>([]);
  const [searching, setSearching] = useState(false);

  const [saved, setSaved] = useState<MediaItem[]>(() => {
    try {
      const parsed = JSON.parse(localStorage.getItem(SAVED_KEY) || "[]");
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  });

  const [history, setHistory] = useState<WatchHistoryEntry[]>(() => {
    try {
      const parsed = JSON.parse(localStorage.getItem(HISTORY_KEY) || "[]");
      return Array.isArray(parsed) ? parsed.slice(0, MAX_HISTORY_ITEMS) : [];
    } catch {
      return [];
    }
  });

  const [settings, setSettings] = useState<VelvetSettings>(() => {
    try {
      const parsed = JSON.parse(localStorage.getItem(SETTINGS_KEY) || "{}");
      return {
        ...DEFAULT_SETTINGS,
        ...(parsed && typeof parsed === "object" ? parsed : {}),
      };
    } catch {
      return DEFAULT_SETTINGS;
    }
  });

  const [settingsOpen, setSettingsOpen] = useState(false);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const [mpvStatus, setMpvStatus] = useState<MpvStatus>({ available: false, path: null });
  const [selectedItem, setSelectedItem] = useState<{ item: MediaItem; autoPlay: boolean } | null>(
    null
  );

  const [activeStream, setActiveStream] = useState<ActiveStreamInfo | null>(null);
  const [playingTitle, setPlayingTitle] = useState("");
  const [startingStream, setStartingStream] = useState(false);
  const [streamError, setStreamError] = useState<string | null>(null);

  useEffect(() => {
    velvetApi.getMpvStatus().then(setMpvStatus).catch(() => {});
    velvetApi
      .getHomeFeed()
      .then(setFeed)
      .catch((e) => setError(String(e)))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    const q = searchQuery.trim();
    if (!q) {
      setSearchResults([]);
      return;
    }
    const timer = setTimeout(() => {
      setSearching(true);
      velvetApi
        .searchMedia(q)
        .then(setSearchResults)
        .catch(() => {})
        .finally(() => setSearching(false));
    }, 320);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const toggleSave = useCallback((item: MediaItem) => {
    setSaved((prev) => {
      const exists = prev.some((x) => x.id === item.id && x.mediaType === item.mediaType);
      const next = exists
        ? prev.filter((x) => !(x.id === item.id && x.mediaType === item.mediaType))
        : [item, ...prev];
      localStorage.setItem(SAVED_KEY, JSON.stringify(next));
      return next;
    });
  }, []);

  const isSaved = useCallback(
    (item: MediaItem) => saved.some((x) => x.id === item.id && x.mediaType === item.mediaType),
    [saved]
  );

  const recordHistory = useCallback((item: MediaItem, episodeLabel?: string) => {
    setHistory((prev) => {
      const filtered = prev.filter(
        (entry) => !(entry.item.id === item.id && entry.item.mediaType === item.mediaType)
      );
      const next: WatchHistoryEntry[] = [
        { item, episodeLabel, watchedAt: Date.now() },
        ...filtered,
      ].slice(0, MAX_HISTORY_ITEMS);
      localStorage.setItem(HISTORY_KEY, JSON.stringify(next));
      return next;
    });
  }, []);

  const updateSettings = useCallback((patch: Partial<VelvetSettings>) => {
    setSettings((prev) => {
      const next = { ...prev, ...patch };
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(next));
      return next;
    });
  }, []);

  const clearHistory = useCallback(() => {
    setHistory([]);
    localStorage.setItem(HISTORY_KEY, "[]");
  }, []);

  const clearSaved = useCallback(() => {
    setSaved([]);
    localStorage.setItem(SAVED_KEY, "[]");
  }, []);

  const recheckMpv = useCallback(async () => {
    const status = await velvetApi.getMpvStatus().catch(() => ({ available: false, path: null }));
    setMpvStatus(status);
  }, []);

  const handleStartStream = useCallback(
    async (source: StreamSource, title: string, item: MediaItem, episodeLabel?: string) => {
      recordHistory(item, episodeLabel);
      setSelectedItem(null);
      setPlayingTitle(title);
      setStartingStream(true);
      setStreamError(null);
      setActiveStream(null);
      try {
        const info = await velvetApi.startStream(source.infoHash, source.fileIdx, source.trackers);
        setActiveStream(info);
        if (mpvStatus.available && settings.autoLaunchMpv) {
          velvetApi.launchMpv(info.streamUrl, title).catch(() => {});
        }
      } catch (e) {
        setStreamError(String(e));
      } finally {
        setStartingStream(false);
      }
    },
    [mpvStatus.available, settings.autoLaunchMpv, recordHistory]
  );

  const handleStopStream = useCallback(async () => {
    if (activeStream) {
      await velvetApi.stopStream(activeStream.infoHash).catch(() => {});
    }
    setActiveStream(null);
    setStartingStream(false);
    setStreamError(null);
    setPlayingTitle("");
  }, [activeStream]);

  const playerOpen = Boolean(startingStream || activeStream || streamError);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (settingsOpen) {
          e.preventDefault();
          setSettingsOpen(false);
        } else if (playerOpen) {
          e.preventDefault();
          handleStopStream();
        } else if (selectedItem) {
          e.preventDefault();
          setSelectedItem(null);
        }
        return;
      }

      if (e.key === "/" && !e.metaKey && !e.ctrlKey && !e.altKey) {
        const target = e.target as HTMLElement | null;
        const tag = target?.tagName;
        const isTyping =
          tag === "INPUT" ||
          tag === "TEXTAREA" ||
          tag === "SELECT" ||
          Boolean(target?.isContentEditable);
        if (!isTyping && !settingsOpen && !playerOpen && !selectedItem) {
          e.preventDefault();
          searchInputRef.current?.focus();
          searchInputRef.current?.select();
        }
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [settingsOpen, playerOpen, selectedItem, handleStopStream]);

  const continueWatchingItems = useMemo(() => history.map((entry) => entry.item), [history]);

  const continueWatchingBadges = useMemo(() => {
    const map: Record<string, string> = {};
    for (const entry of history) {
      if (entry.episodeLabel) {
        map[`${entry.item.mediaType}-${entry.item.id}`] = entry.episodeLabel;
      }
    }
    return map;
  }, [history]);

  const showSearch = searchQuery.trim().length > 0;

  return (
    <div className="min-h-screen bg-[#08080b] text-[#f6f5f3] pb-20">
      <Navbar
        tab={tab}
        onTabChange={setTab}
        searchQuery={searchQuery}
        onSearchChange={setSearchQuery}
        mpvStatus={mpvStatus}
        savedCount={saved.length}
        searchInputRef={searchInputRef}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      {loading ? (
        <div className="h-screen flex flex-col items-center justify-center gap-3 text-[#aaa8b2]">
          <Loader2 className="w-7 h-7 animate-spin text-[#3d9bff]" />
          <p className="text-sm">Loading Velvet catalog...</p>
        </div>
      ) : error ? (
        <div className="h-screen flex items-center justify-center px-6">
          <div className="glass-strong rounded-3xl p-8 max-w-md text-center space-y-2">
            <h2 className="font-display text-xl font-bold">Unable to load catalog</h2>
            <p className="text-xs text-[#aaa8b2]">{error}</p>
          </div>
        </div>
      ) : showSearch ? (
        <main className="pt-28 px-8 max-w-[1440px] mx-auto space-y-6">
          <div className="flex items-center gap-2.5">
            <Search className="w-5 h-5 text-[#3d9bff]" />
            <h1 className="font-display text-2xl font-bold">
              Results for “{searchQuery.trim()}”
            </h1>
            {searching && <Loader2 className="w-4 h-4 animate-spin text-[#aaa8b2]" />}
          </div>
          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-5 lg:grid-cols-6 gap-5">
            {searchResults.map((item) => (
              <MediaCard
                key={`${item.mediaType}-${item.id}`}
                item={item}
                onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
              />
            ))}
          </div>
          {!searching && searchResults.length === 0 && (
            <p className="text-sm text-[#74727d]">No matching movies or series found.</p>
          )}
        </main>
      ) : tab === "saved" ? (
        <main className="pt-28 px-8 max-w-[1440px] mx-auto space-y-6">
          <h1 className="font-display text-2xl font-bold">Saved Library</h1>
          {saved.length === 0 ? (
            <p className="text-sm text-[#74727d]">
              Bookmark any movie or series to build your Velvet watchlist.
            </p>
          ) : (
            <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-5 lg:grid-cols-6 gap-5">
              {saved.map((item) => (
                <MediaCard
                  key={`${item.mediaType}-${item.id}`}
                  item={item}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
              ))}
            </div>
          )}
        </main>
      ) : (
        <main className="space-y-10">
          {feed?.hero && (
            <HeroBanner
              item={
                tab === "movies"
                  ? feed.trendingMovies[0] || feed.hero
                  : tab === "tv"
                    ? feed.trendingTv[0] || feed.hero
                    : feed.hero
              }
              isSaved={isSaved(
                tab === "movies"
                  ? feed.trendingMovies[0] || feed.hero
                  : tab === "tv"
                    ? feed.trendingTv[0] || feed.hero
                    : feed.hero
              )}
              onPlay={(m) => setSelectedItem({ item: m, autoPlay: true })}
              onDetails={(m) => setSelectedItem({ item: m, autoPlay: false })}
              onToggleSave={toggleSave}
            />
          )}

          <div className="-mt-6 relative z-10 space-y-10">
            {tab === "home" && feed && (
              <>
                {continueWatchingItems.length > 0 && (
                  <MediaRow
                    title="Continue Watching"
                    items={continueWatchingItems}
                    badges={continueWatchingBadges}
                    onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                  />
                )}
                <MediaRow
                  title="Trending Today"
                  items={feed.trendingAll}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
                <MediaRow
                  title="Now Playing"
                  items={feed.nowPlaying}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
                <MediaRow
                  title="Trending Series"
                  items={feed.trendingTv}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
                <MediaRow
                  title="Top Rated Movies"
                  items={feed.topRatedMovies}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
              </>
            )}

            {tab === "movies" && feed && (
              <>
                <MediaRow
                  title="Trending Movies"
                  items={feed.trendingMovies}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
                <MediaRow
                  title="Now Playing"
                  items={feed.nowPlaying}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
                <MediaRow
                  title="Top Rated Movies"
                  items={feed.topRatedMovies}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
              </>
            )}

            {tab === "tv" && feed && (
              <>
                <MediaRow
                  title="Trending Series"
                  items={feed.trendingTv}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
                <MediaRow
                  title="Top Rated Series"
                  items={feed.topRatedTv}
                  onSelect={(m) => setSelectedItem({ item: m, autoPlay: false })}
                />
              </>
            )}
          </div>
        </main>
      )}

      {selectedItem && (
        <DetailModal
          item={selectedItem.item}
          autoPlay={selectedItem.autoPlay}
          isSaved={isSaved(selectedItem.item)}
          onToggleSave={toggleSave}
          onClose={() => setSelectedItem(null)}
          onSelectItem={(m) => setSelectedItem({ item: m, autoPlay: false })}
          onStartStream={handleStartStream}
        />
      )}

      {playerOpen && (
        <PlayerOverlay
          title={playingTitle}
          stream={activeStream}
          starting={startingStream}
          error={streamError}
          mpvStatus={mpvStatus}
          autoLaunchMpv={settings.autoLaunchMpv}
          onLaunchMpv={() => {
            if (activeStream) {
              velvetApi.launchMpv(activeStream.streamUrl, playingTitle).catch(() => {});
            }
          }}
          onStop={handleStopStream}
        />
      )}

      {settingsOpen && (
        <SettingsModal
          mpvStatus={mpvStatus}
          settings={settings}
          historyCount={history.length}
          savedCount={saved.length}
          onRecheckMpv={recheckMpv}
          onUpdateSettings={updateSettings}
          onClearHistory={clearHistory}
          onClearSaved={clearSaved}
          onClose={() => setSettingsOpen(false)}
        />
      )}
    </div>
  );
}
