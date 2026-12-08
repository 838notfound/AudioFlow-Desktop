import { useMemo, useState } from "react";
import {
  Copy,
  Download,
  FolderOpen,
  RotateCcw,
  Search,
  Terminal,
  Trash2,
} from "lucide-react";
import { formatBytes, formatShortDate, statusLabel } from "../lib/format";
import { api } from "../lib/tauri";
import {
  AUDIO_FORMATS,
  type AudioFormat,
  type AudioQuality,
  type DownloadItem,
  type DownloadStatus,
} from "../types/ipc";

interface HistoryPageProps {
  items: DownloadItem[];
  onRetry: (id: number) => void;
  onRetryAllFailed: () => void;
  onRedownload: (
    id: number,
    format: AudioFormat,
    quality: AudioQuality
  ) => void;
  onDelete: (id: number, deleteFile: boolean) => void;
  onClearCompleted: () => void;
  onOpenFolder: (path: string) => void;
  onOpenLogs: (item: DownloadItem) => void;
  onExportHistory: (statuses: DownloadStatus[]) => void;
}

type DateFilter = "all" | "today" | "7d" | "30d";

export function HistoryPage({
  items,
  onRetry,
  onRetryAllFailed,
  onRedownload,
  onDelete,
  onClearCompleted,
  onOpenFolder,
  onOpenLogs,
  onExportHistory,
}: HistoryPageProps) {
  const [search, setSearch] = useState("");
  const [statusFilter, setStatusFilter] = useState<string>("all");
  const [formatFilter, setFormatFilter] = useState<string>("all");
  const [folderFilter, setFolderFilter] = useState<string>("all");
  const [dateFilter, setDateFilter] = useState<DateFilter>("all");
  const [confirmDeleteId, setConfirmDeleteId] = useState<number | null>(null);
  const [redownloadMenuId, setRedownloadMenuId] = useState<number | null>(null);
  const [copiedId, setCopiedId] = useState<number | null>(null);

  const historyItems = useMemo(
    () =>
      items.filter(
        (i) =>
          i.status === "completed" ||
          i.status === "failed" ||
          i.status === "cancelled"
      ),
    [items]
  );

  const folders = useMemo(() => {
    const set = new Set<string>();
    for (const i of historyItems) {
      if (i.subfolder) set.add(i.subfolder);
    }
    return Array.from(set).sort();
  }, [historyItems]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    const now = Date.now();
    const startOfToday = new Date();
    startOfToday.setHours(0, 0, 0, 0);

    return historyItems.filter((item) => {
      if (statusFilter !== "all" && item.status !== statusFilter) return false;
      if (formatFilter !== "all" && item.audioFormat !== formatFilter)
        return false;
      if (folderFilter !== "all" && (item.subfolder ?? "") !== folderFilter)
        return false;

      if (dateFilter === "today" && item.createdAt < startOfToday.getTime()) {
        return false;
      }
      if (dateFilter === "7d" && now - item.createdAt > 7 * 86_400_000) {
        return false;
      }
      if (dateFilter === "30d" && now - item.createdAt > 30 * 86_400_000) {
        return false;
      }

      if (!q) return true;
      return (
        item.songTitle.toLowerCase().includes(q) ||
        item.artist.toLowerCase().includes(q) ||
        item.query.toLowerCase().includes(q) ||
        (item.outputPath ?? "").toLowerCase().includes(q)
      );
    });
  }, [dateFilter, folderFilter, formatFilter, historyItems, search, statusFilter]);

  const failedCount = historyItems.filter((i) => i.status === "failed").length;
  const completedCount = historyItems.filter(
    (i) => i.status === "completed"
  ).length;

  async function handleCopyUrl(item: DownloadItem) {
    await api.writeClipboardText(item.sourceUrl || item.query);
    setCopiedId(item.id);
    setTimeout(() => setCopiedId(null), 1500);
  }

  return (
    <div className="animate-view space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="relative min-w-60 flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-[var(--text-tertiary)]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Filter download history..."
            className="w-full rounded-xl bg-[var(--surface)] py-2 pr-3 pl-10 text-sm text-[var(--text)] placeholder:text-[var(--text-tertiary)] focus:bg-[var(--surface-muted)] focus:outline-none"
          />
        </div>

        <div className="flex flex-wrap items-center gap-2 text-xs">
          {failedCount > 0 && (
            <button
              type="button"
              onClick={onRetryAllFailed}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface)] px-3 py-2 font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-muted)]"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              Retry failed ({failedCount})
            </button>
          )}
          {historyItems.length > 0 && (
            <button
              type="button"
              onClick={() =>
                onExportHistory(["completed", "failed", "cancelled"])
              }
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface)] px-3 py-2 font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              <Download className="h-3.5 w-3.5" />
              Export
            </button>
          )}
          {completedCount > 0 && (
            <button
              type="button"
              onClick={onClearCompleted}
              className="rounded-xl px-2.5 py-2 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface)] hover:text-[var(--text)]"
            >
              Clear completed
            </button>
          )}
        </div>
      </div>

      <div className="flex flex-wrap items-center gap-2 text-xs">
        <select
          aria-label="Filter by status"
          value={statusFilter}
          onChange={(e) => setStatusFilter(e.target.value)}
          className="rounded-lg bg-[var(--surface)] px-2.5 py-1.5 text-[var(--text)] focus:outline-none"
        >
          <option value="all">All statuses</option>
          <option value="completed">Completed</option>
          <option value="failed">Failed</option>
          <option value="cancelled">Cancelled</option>
        </select>

        <select
          aria-label="Filter by format"
          value={formatFilter}
          onChange={(e) => setFormatFilter(e.target.value)}
          className="rounded-lg bg-[var(--surface)] px-2.5 py-1.5 text-[var(--text)] focus:outline-none"
        >
          <option value="all">All formats</option>
          {AUDIO_FORMATS.map((f) => (
            <option key={f.value} value={f.value}>
              {f.value.toUpperCase()}
            </option>
          ))}
        </select>

        {folders.length > 0 && (
          <select
            aria-label="Filter by subfolder"
            value={folderFilter}
            onChange={(e) => setFolderFilter(e.target.value)}
            className="rounded-lg bg-[var(--surface)] px-2.5 py-1.5 text-[var(--text)] focus:outline-none"
          >
            <option value="all">All folders</option>
            {folders.map((folder) => (
              <option key={folder} value={folder}>
                {folder}
              </option>
            ))}
          </select>
        )}

        <select
          aria-label="Filter by date"
          value={dateFilter}
          onChange={(e) => setDateFilter(e.target.value as DateFilter)}
          className="rounded-lg bg-[var(--surface)] px-2.5 py-1.5 text-[var(--text)] focus:outline-none"
        >
          <option value="all">Any date</option>
          <option value="today">Today</option>
          <option value="7d">Last 7 days</option>
          <option value="30d">Last 30 days</option>
        </select>
      </div>

      {filtered.length === 0 ? (
        <div className="py-24 text-center">
          <p className="text-sm font-medium text-[var(--text)]">
            {historyItems.length === 0
              ? "No download history yet"
              : "No matching downloads"}
          </p>
          <p className="mt-1 text-xs text-[var(--text-secondary)]">
            Completed, failed, and cancelled jobs appear here for diagnostics and re-downloading.
          </p>
        </div>
      ) : (
        <div className="divide-y divide-[var(--hairline)]">
          {filtered.map((item) => {
            const missingFile =
              item.status === "completed" && item.fileExists === false;
            const dotColor =
              item.status === "completed"
                ? missingFile
                  ? "var(--warn)"
                  : "var(--ok)"
                : item.status === "failed"
                  ? "var(--err)"
                  : "var(--text-tertiary)";

            return (
              <div
                key={item.id}
                className="animate-row group rounded-xl px-3.5 py-3 transition-colors duration-150 hover:bg-[var(--surface)]"
              >
                <div className="flex items-center justify-between gap-3.5">
                  <div className="flex min-w-0 flex-1 items-center gap-3">
                    {item.thumbnailUrl ? (
                      <img
                        src={item.thumbnailUrl}
                        alt=""
                        className="h-10 w-10 shrink-0 rounded-lg bg-[var(--surface-muted)] object-cover"
                      />
                    ) : (
                      <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-lg bg-[var(--surface-muted)] text-[11px] font-medium text-[var(--text-secondary)]">
                        {item.audioFormat.toUpperCase()}
                      </div>
                    )}

                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <p className="truncate text-sm font-medium text-[var(--text)]">
                          {item.songTitle}
                        </p>
                        {missingFile && (
                          <span
                            className="shrink-0 text-[11px] font-medium"
                            style={{ color: "var(--warn)" }}
                          >
                            Moved / missing
                          </span>
                        )}
                      </div>

                      <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-xs text-[var(--text-secondary)]">
                        <span className="inline-flex items-center gap-1.5">
                          <span
                            className="h-1.5 w-1.5 rounded-full"
                            style={{ backgroundColor: dotColor }}
                          />
                          {statusLabel(item.status)}
                        </span>
                        <span className="text-[var(--text-tertiary)]">·</span>
                        <span className="truncate">
                          {item.artist || "Unknown Artist"}
                        </span>
                        <span className="text-[var(--text-tertiary)]">·</span>
                        <span className="uppercase">{item.audioFormat}</span>
                        {item.fileSizeBytes > 0 && (
                          <>
                            <span className="text-[var(--text-tertiary)]">·</span>
                            <span className="tabular-nums">
                              {formatBytes(item.fileSizeBytes)}
                            </span>
                          </>
                        )}
                        <span className="text-[var(--text-tertiary)]">·</span>
                        <span>{formatShortDate(item.createdAt)}</span>
                      </div>
                    </div>
                  </div>

                  <div className="flex shrink-0 items-center gap-1">
                    {confirmDeleteId === item.id ? (
                      <div className="flex items-center gap-1.5 text-xs">
                        <button
                          type="button"
                          onClick={() => {
                            onDelete(item.id, false);
                            setConfirmDeleteId(null);
                          }}
                          className="rounded-lg bg-[var(--surface-muted)] px-2 py-1 text-[var(--text)] hover:bg-[var(--surface-hover)]"
                        >
                          Remove record
                        </button>
                        {item.fileExists && (
                          <button
                            type="button"
                            onClick={() => {
                              onDelete(item.id, true);
                              setConfirmDeleteId(null);
                            }}
                            className="rounded-lg px-2 py-1 font-medium"
                            style={{
                              backgroundColor: "var(--err-surface)",
                              color: "var(--err)",
                            }}
                          >
                            Delete file
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={() => setConfirmDeleteId(null)}
                          className="px-1.5 py-1 text-[var(--text-secondary)]"
                        >
                          Cancel
                        </button>
                      </div>
                    ) : (
                      <>
                        {redownloadMenuId === item.id ? (
                          <select
                            autoFocus
                            defaultValue=""
                            onBlur={() => setRedownloadMenuId(null)}
                            onChange={(e) => {
                              const fmt = e.target.value as AudioFormat;
                              if (fmt) {
                                onRedownload(item.id, fmt, item.audioQuality);
                                setRedownloadMenuId(null);
                              }
                            }}
                            className="rounded-lg bg-[var(--surface-muted)] px-2 py-1 text-xs text-[var(--text)] focus:outline-none"
                          >
                            <option value="" disabled>
                              Re-download as...
                            </option>
                            {AUDIO_FORMATS.map((f) => (
                              <option key={f.value} value={f.value}>
                                {f.label}
                              </option>
                            ))}
                          </select>
                        ) : (
                          <button
                            type="button"
                            onClick={() => setRedownloadMenuId(item.id)}
                            className="rounded-lg px-2 py-1 text-xs text-[var(--text-secondary)] opacity-80 transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)] group-hover:opacity-100"
                          >
                            Re-download
                          </button>
                        )}

                        {item.status === "completed" &&
                          item.outputPath &&
                          item.fileExists !== false && (
                            <button
                              type="button"
                              title="Open containing folder"
                              onClick={() => onOpenFolder(item.outputPath!)}
                              className="rounded-lg p-1.5 text-[var(--text-secondary)] opacity-80 transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)] group-hover:opacity-100"
                            >
                              <FolderOpen className="h-4 w-4" />
                            </button>
                          )}

                        {(item.status === "failed" ||
                          item.status === "cancelled" ||
                          missingFile) && (
                          <button
                            type="button"
                            title="Retry download"
                            onClick={() => onRetry(item.id)}
                            className="rounded-lg p-1.5 text-[var(--text-secondary)] opacity-80 transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)] group-hover:opacity-100"
                          >
                            <RotateCcw className="h-4 w-4" />
                          </button>
                        )}

                        <button
                          type="button"
                          title={
                            copiedId === item.id ? "Copied" : "Copy source URL"
                          }
                          onClick={() => void handleCopyUrl(item)}
                          className="rounded-lg p-1.5 text-[var(--text-secondary)] opacity-80 transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)] group-hover:opacity-100"
                        >
                          <Copy className="h-4 w-4" />
                        </button>

                        <button
                          type="button"
                          title="Execution logs"
                          onClick={() => onOpenLogs(item)}
                          className="rounded-lg p-1.5 text-[var(--text-secondary)] opacity-80 transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)] group-hover:opacity-100"
                        >
                          <Terminal className="h-4 w-4" />
                        </button>

                        <button
                          type="button"
                          title="Remove"
                          onClick={() => setConfirmDeleteId(item.id)}
                          className="rounded-lg p-1.5 text-[var(--text-secondary)] opacity-80 transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--err)] group-hover:opacity-100"
                        >
                          <Trash2 className="h-4 w-4" />
                        </button>
                      </>
                    )}
                  </div>
                </div>

                {item.outputPath && (
                  <p
                    className="mt-1 truncate pl-13 text-[11px] text-[var(--text-tertiary)]"
                    title={item.outputPath}
                  >
                    {item.outputPath}
                  </p>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
