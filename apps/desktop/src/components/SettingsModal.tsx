import { CheckCircle2, Keyboard, RefreshCw, Settings, Trash2, Tv, X, XCircle } from "lucide-react";
import { useState } from "react";
import type { MpvStatus, VelvetSettings } from "../types";

interface SettingsModalProps {
  mpvStatus: MpvStatus;
  settings: VelvetSettings;
  historyCount: number;
  savedCount: number;
  onRecheckMpv: () => Promise<void>;
  onUpdateSettings: (patch: Partial<VelvetSettings>) => void;
  onClearHistory: () => void;
  onClearSaved: () => void;
  onClose: () => void;
}

export function SettingsModal({
  mpvStatus,
  settings,
  historyCount,
  savedCount,
  onRecheckMpv,
  onUpdateSettings,
  onClearHistory,
  onClearSaved,
  onClose,
}: SettingsModalProps) {
  const [checkingMpv, setCheckingMpv] = useState(false);

  const handleRecheck = async () => {
    setCheckingMpv(true);
    try {
      await onRecheckMpv();
    } finally {
      setCheckingMpv(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/75 backdrop-blur-md flex items-center justify-center p-4"
      onClick={onClose}
    >
      <div
        className="glass-strong rounded-3xl w-full max-w-lg overflow-hidden relative"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="px-6 py-5 border-b border-white/8 flex items-center justify-between">
          <div className="flex items-center gap-2.5">
            <span className="w-8 h-8 rounded-full glass-chip flex items-center justify-center text-[#3d9bff]">
              <Settings className="w-4 h-4" />
            </span>
            <h2 className="font-display text-xl font-bold text-[#f6f5f3]">Settings</h2>
          </div>
          <button
            onClick={onClose}
            className="btn-glass w-8 h-8 rounded-full flex items-center justify-center cursor-pointer"
            aria-label="Close settings"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Body */}
        <div className="p-6 space-y-6">
          {/* MPV Playback Section */}
          <section className="space-y-3.5">
            <div className="flex items-center justify-between">
              <h3 className="font-display text-sm font-bold uppercase tracking-wider text-[#aaa8b2] flex items-center gap-2">
                <Tv className="w-3.5 h-3.5 text-[#3d9bff]" />
                External 4K Player (MPV)
              </h3>
              <button
                onClick={handleRecheck}
                disabled={checkingMpv}
                className="btn-glass px-3 py-1 rounded-full text-xs font-medium flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
              >
                <RefreshCw className={`w-3 h-3 ${checkingMpv ? "animate-spin text-[#3d9bff]" : ""}`} />
                {checkingMpv ? "Checking..." : "Re-check MPV"}
              </button>
            </div>

            <div className="rounded-2xl bg-white/[0.04] border border-white/8 p-4 space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="text-sm font-medium text-[#f6f5f3]">Detection Status</span>
                {mpvStatus.available ? (
                  <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[#34d399]">
                    <CheckCircle2 className="w-3.5 h-3.5" />
                    MPV 4K Ready
                  </span>
                ) : (
                  <span className="inline-flex items-center gap-1.5 text-xs font-semibold text-[#aaa8b2]">
                    <XCircle className="w-3.5 h-3.5 text-[#74727d]" />
                    Not Detected
                  </span>
                )}
              </div>

              <div className="space-y-1">
                <span className="text-[11px] text-[#74727d]">Detected Binary Path</span>
                <div className="px-3 py-2 rounded-xl bg-[#08080b]/80 border border-white/8 font-mono text-xs text-[#aaa8b2] break-all">
                  {mpvStatus.path || "No mpv executable found on system PATH"}
                </div>
              </div>
            </div>

            {/* Auto-launch toggle */}
            <div className="rounded-2xl bg-white/[0.04] border border-white/8 p-4 flex items-center justify-between gap-4">
              <div className="space-y-0.5">
                <p className="text-sm font-medium text-[#f6f5f3]">Auto-launch MPV 4K on Play</p>
                <p className="text-xs text-[#74727d]">
                  Automatically open streams in MPV for native 4K HDR / HEVC / Dolby playback.
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={settings.autoLaunchMpv}
                onClick={() => onUpdateSettings({ autoLaunchMpv: !settings.autoLaunchMpv })}
                className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full transition-colors cursor-pointer ${
                  settings.autoLaunchMpv ? "bg-[#3d9bff]" : "bg-white/15"
                }`}
              >
                <span
                  className={`inline-block h-4 w-4 transform rounded-full bg-[#f6f5f3] shadow transition-transform ${
                    settings.autoLaunchMpv ? "translate-x-6" : "translate-x-1"
                  }`}
                />
              </button>
            </div>
          </section>

          {/* Local Library & History Section */}
          <section className="space-y-3">
            <h3 className="font-display text-sm font-bold uppercase tracking-wider text-[#aaa8b2]">
              Library &amp; Watch History
            </h3>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <button
                onClick={onClearHistory}
                disabled={historyCount === 0}
                className="btn-glass px-4 py-3 rounded-2xl text-left flex items-center justify-between gap-2 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed group"
              >
                <div>
                  <p className="text-xs font-semibold text-[#f6f5f3]">Clear Watch History</p>
                  <p className="text-[11px] text-[#74727d] mt-0.5">
                    {historyCount} {historyCount === 1 ? "title" : "titles"}
                  </p>
                </div>
                <Trash2 className="w-4 h-4 text-[#aaa8b2] group-hover:text-red-400 transition shrink-0" />
              </button>

              <button
                onClick={onClearSaved}
                disabled={savedCount === 0}
                className="btn-glass px-4 py-3 rounded-2xl text-left flex items-center justify-between gap-2 cursor-pointer disabled:opacity-40 disabled:cursor-not-allowed group"
              >
                <div>
                  <p className="text-xs font-semibold text-[#f6f5f3]">Clear Saved Library</p>
                  <p className="text-[11px] text-[#74727d] mt-0.5">
                    {savedCount} {savedCount === 1 ? "title" : "titles"}
                  </p>
                </div>
                <Trash2 className="w-4 h-4 text-[#aaa8b2] group-hover:text-red-400 transition shrink-0" />
              </button>
            </div>
          </section>

          {/* Keyboard Shortcuts Reference */}
          <div className="pt-2 border-t border-white/8 flex items-center justify-between text-[11px] text-[#74727d]">
            <span className="flex items-center gap-1.5">
              <Keyboard className="w-3.5 h-3.5" /> Shortcuts
            </span>
            <div className="flex items-center gap-3">
              <span className="flex items-center gap-1">
                <kbd className="px-1.5 py-0.5 rounded bg-white/[0.06] border border-white/10 text-[#aaa8b2] font-mono">
                  /
                </kbd>
                Search
              </span>
              <span className="flex items-center gap-1">
                <kbd className="px-1.5 py-0.5 rounded bg-white/[0.06] border border-white/10 text-[#aaa8b2] font-mono">
                  Esc
                </kbd>
                Close overlay
              </span>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
