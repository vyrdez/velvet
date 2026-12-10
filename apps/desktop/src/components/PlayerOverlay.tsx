import { Copy, ExternalLink, Loader2, Square, Users, X, Zap } from "lucide-react";
import { useEffect, useState } from "react";
import { velvetApi } from "../api";
import type { ActiveStreamInfo, MpvStatus } from "../types";

interface PlayerOverlayProps {
  title: string;
  stream: ActiveStreamInfo | null;
  starting: boolean;
  error: string | null;
  mpvStatus: MpvStatus;
  autoLaunchMpv?: boolean;
  onLaunchMpv: () => void;
  onStop: () => void;
}

export function PlayerOverlay({
  title,
  stream,
  starting,
  error,
  mpvStatus,
  autoLaunchMpv = true,
  onLaunchMpv,
  onStop,
}: PlayerOverlayProps) {
  const [liveStats, setLiveStats] = useState<ActiveStreamInfo | null>(stream);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    setLiveStats(stream);
    if (!stream) return;
    const timer = setInterval(async () => {
      const s = await velvetApi.getStreamStats(stream.infoHash);
      if (s) setLiveStats(s);
    }, 1500);
    return () => clearInterval(timer);
  }, [stream]);

  const stats = liveStats ?? stream;

  const copyUrl = () => {
    if (!stats?.streamUrl) return;
    navigator.clipboard.writeText(stats.streamUrl);
    setCopied(true);
    setTimeout(() => setCopied(false), 1800);
  };

  return (
    <div className="fixed inset-0 z-50 bg-[#050508]/95 backdrop-blur-xl flex flex-col">
      {/* Top Bar */}
      <div className="px-6 py-4 flex items-center justify-between border-b border-white/8">
        <div className="min-w-0">
          <h2 className="font-display text-lg font-bold text-[#f6f5f3] truncate">{title}</h2>
          {stats && (
            <div className="flex items-center gap-3 text-xs text-[#aaa8b2] mt-0.5">
              <span className="flex items-center gap-1 text-[#34d399]">
                <Users className="w-3.5 h-3.5" /> {stats.peersLive} peers
              </span>
              <span className="flex items-center gap-1 text-[#3d9bff]">
                <Zap className="w-3.5 h-3.5" /> {stats.downloadSpeedMbps.toFixed(2)} MB/s
              </span>
              <span>{stats.progressPct.toFixed(1)}% buffered</span>
              <span className="text-[#74727d] truncate max-w-xs">{stats.fileName}</span>
            </div>
          )}
        </div>

        <div className="flex items-center gap-2">
          {stats && mpvStatus.available && (
            <button
              onClick={onLaunchMpv}
              className="px-4 py-2 rounded-full bg-[#3d9bff] text-white text-xs font-semibold flex items-center gap-1.5 hover:brightness-110 transition cursor-pointer"
            >
              <ExternalLink className="w-3.5 h-3.5" />
              Open in MPV 4K
            </button>
          )}
          {stats && (
            <button
              onClick={copyUrl}
              className="btn-glass px-3.5 py-2 rounded-full text-xs font-medium flex items-center gap-1.5 cursor-pointer"
            >
              <Copy className="w-3.5 h-3.5" />
              {copied ? "Copied!" : "Stream URL"}
            </button>
          )}
          <button
            onClick={onStop}
            className="btn-glass px-3.5 py-2 rounded-full text-xs font-medium text-red-300 flex items-center gap-1.5 cursor-pointer"
          >
            <Square className="w-3 h-3 fill-current" />
            Stop
          </button>
          <button
            onClick={onStop}
            className="btn-glass w-9 h-9 rounded-full flex items-center justify-center cursor-pointer"
            aria-label="Close player"
          >
            <X className="w-4 h-4" />
          </button>
        </div>
      </div>

      {/* Main Viewport */}
      <div className="flex-1 flex items-center justify-center p-6">
        {starting ? (
          <div className="flex flex-col items-center gap-3 text-[#aaa8b2]">
            <Loader2 className="w-8 h-8 animate-spin text-[#3d9bff]" />
            <p className="text-sm font-medium text-[#f6f5f3]">
              Connecting to BitTorrent peers via librqbit...
            </p>
            <p className="text-xs text-[#74727d]">Fetching torrent metadata & opening stream</p>
          </div>
        ) : error ? (
          <div className="glass-strong rounded-2xl p-6 max-w-md text-center space-y-3">
            <p className="text-sm font-semibold text-red-400">Stream Failed</p>
            <p className="text-xs text-[#aaa8b2]">{error}</p>
            <button
              onClick={onStop}
              className="btn-glass px-4 py-2 rounded-full text-xs cursor-pointer"
            >
              Back to Browse
            </button>
          </div>
        ) : stats ? (
          <div className="w-full h-full max-w-6xl flex flex-col items-center justify-center gap-4">
            <video
              key={stats.streamUrl}
              src={stats.streamUrl}
              controls
              autoPlay
              className="w-full max-h-[74vh] rounded-2xl bg-black border border-white/10 shadow-2xl"
            />
            {mpvStatus.available && (
              <p className="text-xs text-[#74727d]">
                {autoLaunchMpv
                  ? "MPV launched for native 4K HDR / HEVC / MKV / Dolby playback. Keep this bar open while watching so the local Rust stream stays active."
                  : "Native 4K MPV is ready — click Open in MPV 4K above for HDR / HEVC / MKV playback. Keep this bar open so the local Rust stream stays active."}
              </p>
            )}
          </div>
        ) : null}
      </div>
    </div>
  );
}
