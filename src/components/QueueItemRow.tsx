import {
  ArrowDown,
  ArrowUp,
  ArrowUpToLine,
  Check,
  FolderOpen,
  Pause,
  Play,
  RotateCcw,
  SlidersHorizontal,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import { confidenceTier } from "../lib/batch";
import { formatBytes, formatShortDate, isActiveStatus, statusLabel } from "../lib/format";
import type { DownloadItem, DownloadProfile, DownloadStatus } from "../types/ipc";

interface QueueItemRowProps {
  item: DownloadItem;
  profiles?: DownloadProfile[];
  selected?: boolean;
  queueIndex?: number;
  queueTotal?: number;
  onToggleSelect?: (id: number) => void;
  onRematch?: (item: DownloadItem) => void;
  onChangeProfile?: (id: number, profileId: string) => void;
  onApprove: (id: number) => void;
  onPause?: (id: number) => void;
  onResume?: (id: number) => void;
  onReorder?: (id: number, targetIndex: number) => void;
  onRetry: (id: number) => void;
  onRemove: (id: number) => void;
  onOpenFolder?: (path: string) => void;
  onOpenLogs?: (item: DownloadItem) => void;
  onDragStart?: (id: number) => void;
  onDragOverItem?: (index: number) => void;
}

const STATUS_DOT_COLOR: Record<DownloadStatus, string> = {
  staging: "var(--warn)",
  queued: "var(--text-tertiary)",
  downloading: "var(--text)",
  extracting: "var(--text)",
  paused: "var(--warn)",
  completed: "var(--ok)",
  failed: "var(--err)",
  cancelled: "var(--text-tertiary)",
};

export function QueueItemRow({
  item,
  profiles,
  selected = false,
  queueIndex,
  queueTotal,
  onToggleSelect,
  onRematch,
  onChangeProfile,
  onApprove,
  onPause,
  onResume,
  onReorder,
  onRetry,
  onRemove,
  onOpenFolder,
  onOpenLogs,
  onDragStart,
  onDragOverItem,
}: QueueItemRowProps) {
  const active = isActiveStatus(item.status);
  const isStaging = item.status === "staging";
  const isQueued = item.status === "queued";
  const isPaused = item.status === "paused";
  const tier = confidenceTier(item.confidence);

  return (
    <div
      draggable={isQueued && Boolean(onDragStart)}
      onDragStart={() => onDragStart?.(item.id)}
      onDragOver={(e) => {
        if (isQueued && queueIndex !== undefined && onDragOverItem) {
          e.preventDefault();
          onDragOverItem(queueIndex);
        }
      }}
      className="animate-row group relative rounded-xl px-3.5 py-3 transition-colors duration-150 hover:bg-[var(--surface)]"
    >
      <div className="flex items-center justify-between gap-3.5">
        <div className="flex min-w-0 flex-1 items-center gap-3">
          {isStaging && onToggleSelect && (
            <input
              type="checkbox"
              checked={selected}
              onChange={() => onToggleSelect(item.id)}
              aria-label={`Select ${item.songTitle}`}
              className="h-3.5 w-3.5 shrink-0 accent-[var(--accent)]"
            />
          )}

          {item.thumbnailUrl ? (
            <img
              src={item.thumbnailUrl}
              alt=""
              className="h-11 w-11 shrink-0 rounded-lg bg-[var(--surface-muted)] object-cover"
            />
          ) : (
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-[var(--surface-muted)] text-[11px] font-medium text-[var(--text-secondary)]">
              {item.audioFormat.toUpperCase()}
            </div>
          )}

          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <p className="truncate text-sm font-medium text-[var(--text)]">
                {item.songTitle}
              </p>
              {isStaging && item.duplicateOfAt && (
                <span
                  className="shrink-0 text-[11px] font-medium"
                  style={{ color: "var(--warn)" }}
                >
                  Downloaded {formatShortDate(item.duplicateOfAt)}
                </span>
              )}
            </div>

            <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-[var(--text-secondary)]">
              {isStaging ? (
                <span
                  className="inline-flex items-center gap-1.5 tabular-nums"
                  title="Match confidence"
                >
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ backgroundColor: `var(--${tier.tone})` }}
                  />
                  {tier.label}
                </span>
              ) : (
                <span className="inline-flex items-center gap-1.5">
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ backgroundColor: STATUS_DOT_COLOR[item.status] }}
                  />
                  {statusLabel(item.status)}
                </span>
              )}

              <span className="text-[var(--text-tertiary)]">·</span>
              <span className="truncate">{item.artist || "Unknown Artist"}</span>
              <span className="text-[var(--text-tertiary)]">·</span>
              <span className="uppercase">{item.audioFormat}</span>

              {item.subfolder && (
                <>
                  <span className="text-[var(--text-tertiary)]">·</span>
                  <span className="truncate">{item.subfolder}</span>
                </>
              )}

              {active || (isPaused && item.progress > 0) ? (
                <>
                  <span className="text-[var(--text-tertiary)]">·</span>
                  <span className="tabular-nums">{Math.round(item.progress)}%</span>
                  {item.speedText && (
                    <>
                      <span className="text-[var(--text-tertiary)]">·</span>
                      <span className="tabular-nums">{item.speedText}</span>
                    </>
                  )}
                  {item.etaText && (
                    <>
                      <span className="text-[var(--text-tertiary)]">·</span>
                      <span className="tabular-nums">ETA {item.etaText}</span>
                    </>
                  )}
                </>
              ) : (
                <>
                  {item.durationText && item.durationText !== "--:--" && (
                    <>
                      <span className="text-[var(--text-tertiary)]">·</span>
                      <span className="tabular-nums">{item.durationText}</span>
                    </>
                  )}
                  {item.status === "completed" && item.fileSizeBytes > 0 && (
                    <>
                      <span className="text-[var(--text-tertiary)]">·</span>
                      <span className="tabular-nums">
                        {formatBytes(item.fileSizeBytes)}
                      </span>
                    </>
                  )}
                </>
              )}
            </div>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1 opacity-75 transition-opacity duration-150 group-hover:opacity-100">
          {isStaging && profiles && profiles.length > 0 && onChangeProfile && (
            <select
              aria-label="Profile override"
              value={item.profileId ?? ""}
              onChange={(e) => {
                if (e.target.value) onChangeProfile(item.id, e.target.value);
              }}
              className="mr-1 max-w-28 rounded-lg bg-[var(--surface-muted)] px-2 py-1 text-[11px] text-[var(--text-secondary)] focus:outline-none"
            >
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          )}

          {isStaging && onRematch && (
            <button
              type="button"
              title="Change match"
              onClick={() => onRematch(item)}
              className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <SlidersHorizontal className="h-4 w-4" />
            </button>
          )}
          {isStaging && (
            <button
              type="button"
              title="Approve and Queue"
              onClick={() => onApprove(item.id)}
              className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <Check className="h-4 w-4" />
            </button>
          )}

          {isQueued &&
            onReorder &&
            queueIndex !== undefined &&
            queueTotal !== undefined && (
              <>
                {queueIndex > 0 && (
                  <>
                    <button
                      type="button"
                      title="Move to top"
                      onClick={() => onReorder(item.id, 0)}
                      className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
                    >
                      <ArrowUpToLine className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      title="Move up"
                      onClick={() => onReorder(item.id, queueIndex - 1)}
                      className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
                    >
                      <ArrowUp className="h-3.5 w-3.5" />
                    </button>
                  </>
                )}
                {queueIndex < queueTotal - 1 && (
                  <button
                    type="button"
                    title="Move down"
                    onClick={() => onReorder(item.id, queueIndex + 1)}
                    className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
                  >
                    <ArrowDown className="h-3.5 w-3.5" />
                  </button>
                )}
              </>
            )}

          {active && onPause && (
            <button
              type="button"
              title="Pause item"
              onClick={() => onPause(item.id)}
              className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <Pause className="h-4 w-4" />
            </button>
          )}
          {isPaused && onResume && (
            <button
              type="button"
              title="Resume item"
              onClick={() => onResume(item.id)}
              className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <Play className="h-4 w-4" />
            </button>
          )}

          {item.status === "completed" && item.outputPath && onOpenFolder && (
            <button
              type="button"
              title="Open containing folder"
              onClick={() => onOpenFolder(item.outputPath!)}
              className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <FolderOpen className="h-4 w-4" />
            </button>
          )}
          {(item.status === "failed" || item.status === "cancelled") && (
            <button
              type="button"
              title="Retry Download"
              onClick={() => onRetry(item.id)}
              className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <RotateCcw className="h-4 w-4" />
            </button>
          )}
          {!isStaging && !isQueued && onOpenLogs && (
            <button
              type="button"
              title="View execution logs"
              onClick={() => onOpenLogs(item)}
              className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <Terminal className="h-4 w-4" />
            </button>
          )}
          <button
            type="button"
            title={active ? "Cancel Download" : "Remove Item"}
            onClick={() => onRemove(item.id)}
            className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--err)]"
          >
            {active ? <X className="h-4 w-4" /> : <Trash2 className="h-4 w-4" />}
          </button>
        </div>
      </div>

      {(active || (isPaused && item.progress > 0)) && (
        <div className="mt-2.5 h-0.5 w-full overflow-hidden rounded-full bg-[var(--track)]">
          <div
            className="h-full rounded-full transition-all duration-300 ease-out"
            style={{
              width: `${Math.min(100, Math.max(2, item.progress))}%`,
              backgroundColor: isPaused ? "var(--warn)" : "var(--text)",
            }}
          />
        </div>
      )}

      {item.status === "completed" && item.outputPath && (
        <p
          className="mt-1.5 truncate pl-14 text-[11px] text-[var(--text-tertiary)]"
          title={item.outputPath}
        >
          {item.outputPath}
        </p>
      )}

      {item.status === "failed" && item.errorMessage && (
        <p
          className="mt-2 ml-14 line-clamp-2 rounded-lg px-2.5 py-1.5 text-xs"
          style={{
            backgroundColor: "var(--err-surface)",
            color: "var(--err)",
          }}
        >
          {item.errorMessage}
        </p>
      )}
    </div>
  );
}
