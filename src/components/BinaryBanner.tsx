import { Loader2 } from "lucide-react";
import type { BinaryStatus } from "../types/ipc";

interface BinaryBannerProps {
  status: BinaryStatus;
  bootstrapping: boolean;
  progress: { binary: string; stage: string; progress: number } | null;
  error: string | null;
  onBootstrap: () => void;
}

export function BinaryBanner({
  status,
  bootstrapping,
  progress,
  error,
  onBootstrap,
}: BinaryBannerProps) {
  if (status.ready && !bootstrapping) {
    return null;
  }

  const missing: string[] = [];
  if (!status.ytDlp.available) missing.push("yt-dlp");
  if (!status.ffmpeg.available) missing.push("ffmpeg");

  return (
    <div
      className="animate-row mb-6 rounded-xl p-4"
      style={{ backgroundColor: "var(--warn-surface)" }}
    >
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0 flex-1">
          <p className="text-sm font-medium text-[var(--text)]">
            {bootstrapping
              ? `Installing ${progress?.binary ?? "binaries"}`
              : `Missing ${missing.join(" and ")}`}
          </p>
          <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
            {bootstrapping && progress
              ? `${progress.stage} (${Math.round(progress.progress)}%)`
              : "Download official yt-dlp and FFmpeg builds to start extracting audio."}
          </p>
          {error && (
            <p className="mt-1.5 text-xs" style={{ color: "var(--err)" }}>
              {error}
            </p>
          )}
        </div>

        <button
          type="button"
          disabled={bootstrapping}
          onClick={onBootstrap}
          className="inline-flex items-center gap-2 rounded-lg bg-[var(--accent)] px-3.5 py-2 text-xs font-medium text-[var(--accent-text)] transition-transform duration-150 hover:opacity-90 active:scale-[0.98] disabled:opacity-50"
        >
          {bootstrapping && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
          {bootstrapping ? "Installing..." : "Install Binaries"}
        </button>
      </div>

      {bootstrapping && progress && (
        <div className="mt-3 h-0.5 w-full overflow-hidden rounded-full bg-[var(--track)]">
          <div
            className="h-full bg-[var(--text)] transition-all duration-300 ease-out"
            style={{ width: `${Math.min(100, Math.max(0, progress.progress))}%` }}
          />
        </div>
      )}
    </div>
  );
}
