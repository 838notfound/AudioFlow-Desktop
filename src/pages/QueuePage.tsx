import { useEffect, useRef, useState, type FormEvent } from "react";
import {
  ClipboardPaste,
  Download,
  ListPlus,
  Loader2,
  RotateCcw,
  Search,
  Upload,
} from "lucide-react";
import { QueueItemRow } from "../components/QueueItemRow";
import { looksLikePlaylistUrl } from "../lib/batch";
import { api } from "../lib/tauri";
import type { DownloadItem, DownloadProfile } from "../types/ipc";

interface QueuePageProps {
  items: DownloadItem[];
  profiles: DownloadProfile[];
  activeProfileId: string;
  ready: boolean;
  clipboardSuggestion: string | null;
  onDismissClipboard: () => void;
  onAcceptClipboard: (url: string) => Promise<void>;
  onEnqueue: (query: string, profileId: string) => Promise<void>;
  onExpandPlaylist: (url: string) => Promise<void>;
  onOpenBatch: () => void;
  onOpenRematch: (item: DownloadItem) => void;
  onChangeItemProfile: (id: number, profileId: string) => void;
  onApprove: (id: number) => void;
  onApproveSelected: (ids: number[]) => void;
  onApproveAll: () => void;
  onClearStaging: () => void;
  onPause: (id: number) => void;
  onResume: (id: number) => void;
  onReorder: (id: number, targetIndex: number) => void;
  onDeleteSelected: (ids: number[]) => void;
  onRetry: (id: number) => void;
  onRetryAllFailed: () => void;
  onRemove: (id: number) => void;
  onOpenLogs: (item: DownloadItem) => void;
  onImportQueue: () => void;
  onExportQueue: () => void;
  onOpenHistory: () => void;
  modalOpen: boolean;
}

function isEditableElement(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.tagName === "SELECT" ||
    target.isContentEditable
  );
}

export function QueuePage({
  items,
  profiles,
  activeProfileId,
  ready,
  clipboardSuggestion,
  onDismissClipboard,
  onAcceptClipboard,
  onEnqueue,
  onExpandPlaylist,
  onOpenBatch,
  onOpenRematch,
  onChangeItemProfile,
  onApprove,
  onApproveSelected,
  onApproveAll,
  onClearStaging,
  onPause,
  onResume,
  onReorder,
  onDeleteSelected,
  onRetry,
  onRetryAllFailed,
  onRemove,
  onOpenLogs,
  onImportQueue,
  onExportQueue,
  onOpenHistory,
  modalOpen,
}: QueuePageProps) {
  const [query, setQuery] = useState("");
  const [selectedProfileId, setSelectedProfileId] = useState(activeProfileId);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [draggedId, setDraggedId] = useState<number | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setSelectedProfileId(activeProfileId);
  }, [activeProfileId]);

  const stagingItems = items.filter((i) => i.status === "staging");
  const runningItems = items.filter(
    (i) => i.status === "downloading" || i.status === "extracting"
  );
  const queuedItems = items.filter((i) => i.status === "queued");
  const pausedItems = items.filter((i) => i.status === "paused");
  const failedItems = items.filter((i) => i.status === "failed");
  const completedCount = items.filter((i) => i.status === "completed").length;

  const stagingIdSet = new Set(stagingItems.map((i) => i.id));
  const selectedStagingIds = Array.from(selectedIds).filter((id) =>
    stagingIdSet.has(id)
  );

  async function submitQuery(raw: string) {
    const trimmed = raw.trim();
    if (!trimmed || submitting) return;
    setSubmitting(true);
    setError(null);
    try {
      if (looksLikePlaylistUrl(trimmed)) {
        await onExpandPlaylist(trimmed);
      } else {
        await onEnqueue(trimmed, selectedProfileId);
      }
      setQuery("");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    await submitQuery(query);
  }

  async function handlePasteAndGo() {
    try {
      const clip = await api.readClipboardText();
      if (clip.trim()) {
        setQuery(clip.trim());
        await submitQuery(clip);
      }
    } catch {
      setError("Clipboard read unavailable in this context.");
    }
  }

  function toggleSelect(id: number) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (modalOpen) return;
      const mod = e.ctrlKey || e.metaKey;

      if (mod && e.key.toLowerCase() === "b") {
        e.preventDefault();
        onOpenBatch();
        return;
      }

      if (mod && e.key === "Enter" && stagingItems.length > 0) {
        e.preventDefault();
        onApproveAll();
        return;
      }

      if (
        (e.key === "Delete" || e.key === "Backspace") &&
        selectedStagingIds.length > 0 &&
        !isEditableElement(e.target)
      ) {
        e.preventDefault();
        onDeleteSelected(selectedStagingIds);
        setSelectedIds(new Set());
        return;
      }

      if (mod && e.key.toLowerCase() === "v" && !isEditableElement(e.target)) {
        e.preventDefault();
        void api.readClipboardText().then((clip) => {
          if (clip.trim()) {
            setQuery(clip.trim());
            inputRef.current?.focus();
          }
        });
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    modalOpen,
    onApproveAll,
    onDeleteSelected,
    onOpenBatch,
    selectedStagingIds,
    stagingItems.length,
  ]);

  const queueEmpty =
    stagingItems.length === 0 &&
    runningItems.length === 0 &&
    queuedItems.length === 0 &&
    pausedItems.length === 0 &&
    failedItems.length === 0;

  return (
    <div className="animate-view space-y-6">
      <div className="space-y-2.5">
        <form onSubmit={handleSubmit} className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-[var(--text-tertiary)]" />
            <input
              ref={inputRef}
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search a track, or paste a YouTube / playlist link..."
              className="w-full rounded-xl bg-[var(--surface)] py-2.5 pr-10 pl-10 text-sm text-[var(--text)] placeholder:text-[var(--text-tertiary)] transition-colors duration-150 focus:bg-[var(--surface-muted)] focus:outline-none"
            />
            {!query && (
              <button
                type="button"
                title="Paste from clipboard and resolve"
                onClick={() => void handlePasteAndGo()}
                className="absolute top-1/2 right-2 -translate-y-1/2 rounded-lg p-1.5 text-[var(--text-tertiary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
              >
                <ClipboardPaste className="h-4 w-4" />
              </button>
            )}
          </div>

          <button
            type="button"
            title="Batch import (Ctrl+B)"
            disabled={!ready}
            onClick={onOpenBatch}
            className="inline-flex shrink-0 items-center justify-center rounded-xl bg-[var(--surface)] p-2.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)] disabled:opacity-40"
          >
            <ListPlus className="h-4 w-4" />
          </button>

          <button
            type="submit"
            disabled={!query.trim() || submitting || !ready}
            className="inline-flex shrink-0 items-center gap-2 rounded-xl bg-[var(--accent)] px-4 py-2.5 text-sm font-medium text-[var(--accent-text)] transition-all duration-150 hover:opacity-90 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40"
          >
            {submitting && <Loader2 className="h-4 w-4 animate-spin" />}
            {submitting ? "Resolving" : "Add"}
          </button>
        </form>

        <div className="flex flex-wrap items-center justify-between gap-2 px-1 text-xs text-[var(--text-secondary)]">
          <div className="flex items-center gap-2">
            <span>Profile:</span>
            <select
              aria-label="Preset for next download"
              value={selectedProfileId}
              onChange={(e) => setSelectedProfileId(e.target.value)}
              className="rounded-lg bg-[var(--surface)] px-2 py-1 text-xs text-[var(--text)] focus:outline-none"
            >
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center gap-3">
            <button
              type="button"
              onClick={onImportQueue}
              className="inline-flex items-center gap-1 transition-colors hover:text-[var(--text)]"
            >
              <Upload className="h-3.5 w-3.5" />
              Import
            </button>
            {(stagingItems.length > 0 ||
              queuedItems.length > 0 ||
              failedItems.length > 0) && (
              <button
                type="button"
                onClick={onExportQueue}
                className="inline-flex items-center gap-1 transition-colors hover:text-[var(--text)]"
              >
                <Download className="h-3.5 w-3.5" />
                Export
              </button>
            )}
          </div>
        </div>
      </div>

      {clipboardSuggestion && (
        <div className="animate-row flex items-center justify-between gap-3 rounded-xl bg-[var(--surface)] px-4 py-2.5 text-xs">
          <div className="min-w-0 flex-1">
            <span className="text-[var(--text-secondary)]">Copied link: </span>
            <span className="truncate font-medium text-[var(--text)]">
              {clipboardSuggestion}
            </span>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={() => void onAcceptClipboard(clipboardSuggestion)}
              className="rounded-lg bg-[var(--accent)] px-2.5 py-1 font-medium text-[var(--accent-text)] transition-opacity hover:opacity-90"
            >
              Add
            </button>
            <button
              type="button"
              onClick={onDismissClipboard}
              className="px-1.5 py-1 text-[var(--text-secondary)] hover:text-[var(--text)]"
            >
              Dismiss
            </button>
          </div>
        </div>
      )}

      {error && (
        <div
          className="animate-row flex items-center justify-between rounded-xl px-4 py-2.5 text-xs"
          style={{ backgroundColor: "var(--err-surface)", color: "var(--err)" }}
        >
          <span>{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="ml-4 font-medium opacity-80 hover:opacity-100"
          >
            Dismiss
          </button>
        </div>
      )}

      {stagingItems.length > 0 && (
        <section className="space-y-2">
          <div className="flex flex-wrap items-center justify-between gap-2 px-1">
            <span className="text-xs font-medium text-[var(--text-secondary)]">
              To review · {stagingItems.length}
            </span>

            <div className="flex items-center gap-3 text-xs">
              {selectedStagingIds.length > 0 && (
                <>
                  <button
                    type="button"
                    onClick={() => {
                      onApproveSelected(selectedStagingIds);
                      setSelectedIds(new Set());
                    }}
                    className="font-medium text-[var(--text)] hover:opacity-80"
                  >
                    Approve selected ({selectedStagingIds.length})
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      onDeleteSelected(selectedStagingIds);
                      setSelectedIds(new Set());
                    }}
                    className="text-[var(--err)] hover:opacity-80"
                  >
                    Remove selected
                  </button>
                </>
              )}
              <button
                type="button"
                onClick={onClearStaging}
                className="text-[var(--text-secondary)] transition-colors hover:text-[var(--text)]"
              >
                Clear
              </button>
              <button
                type="button"
                title="Ctrl+Enter"
                onClick={onApproveAll}
                className="font-medium text-[var(--text)] transition-opacity hover:opacity-80"
              >
                Approve all
              </button>
            </div>
          </div>

          <div className="divide-y divide-[var(--hairline)]">
            {stagingItems.map((item) => (
              <QueueItemRow
                key={item.id}
                item={item}
                profiles={profiles}
                selected={selectedIds.has(item.id)}
                onToggleSelect={toggleSelect}
                onRematch={onOpenRematch}
                onChangeProfile={onChangeItemProfile}
                onApprove={onApprove}
                onRetry={onRetry}
                onRemove={onRemove}
              />
            ))}
          </div>
        </section>
      )}

      {(runningItems.length > 0 ||
        queuedItems.length > 0 ||
        pausedItems.length > 0) && (
        <section className="space-y-2">
          <div className="flex items-center justify-between px-1">
            <span className="text-xs font-medium text-[var(--text-secondary)]">
              Active & queued ·{" "}
              {runningItems.length + queuedItems.length + pausedItems.length}
            </span>
          </div>

          <div className="divide-y divide-[var(--hairline)]">
            {runningItems.map((item) => (
              <QueueItemRow
                key={item.id}
                item={item}
                onApprove={onApprove}
                onPause={onPause}
                onRetry={onRetry}
                onRemove={onRemove}
                onOpenLogs={onOpenLogs}
              />
            ))}

            {queuedItems.map((item, idx) => (
              <QueueItemRow
                key={item.id}
                item={item}
                queueIndex={idx}
                queueTotal={queuedItems.length}
                onApprove={onApprove}
                onPause={onPause}
                onReorder={onReorder}
                onRetry={onRetry}
                onRemove={onRemove}
                onDragStart={setDraggedId}
                onDragOverItem={(targetIdx) => {
                  if (draggedId !== null && draggedId !== item.id) {
                    onReorder(draggedId, targetIdx);
                    setDraggedId(null);
                  }
                }}
              />
            ))}

            {pausedItems.map((item) => (
              <QueueItemRow
                key={item.id}
                item={item}
                onApprove={onApprove}
                onResume={onResume}
                onRetry={onRetry}
                onRemove={onRemove}
                onOpenLogs={onOpenLogs}
              />
            ))}
          </div>
        </section>
      )}

      {failedItems.length > 0 && (
        <section className="space-y-2">
          <div className="flex items-center justify-between px-1">
            <span
              className="text-xs font-medium"
              style={{ color: "var(--err)" }}
            >
              Failed · {failedItems.length}
            </span>
            <button
              type="button"
              onClick={onRetryAllFailed}
              className="inline-flex items-center gap-1 text-xs text-[var(--text-secondary)] transition-colors hover:text-[var(--text)]"
            >
              <RotateCcw className="h-3 w-3" />
              Retry all
            </button>
          </div>

          <div className="divide-y divide-[var(--hairline)]">
            {failedItems.map((item) => (
              <QueueItemRow
                key={item.id}
                item={item}
                onApprove={onApprove}
                onRetry={onRetry}
                onRemove={onRemove}
                onOpenLogs={onOpenLogs}
              />
            ))}
          </div>
        </section>
      )}

      {queueEmpty && (
        <div className="py-24 text-center">
          <p className="text-sm font-medium text-[var(--text)]">
            Queue is idle
          </p>
          <p className="mt-1 text-xs text-[var(--text-secondary)]">
            Search a track, paste a playlist link, or press Ctrl+B for batch import.
          </p>
          {completedCount > 0 && (
            <button
              type="button"
              onClick={onOpenHistory}
              className="mt-4 rounded-xl bg-[var(--surface)] px-3.5 py-1.5 text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
            >
              View {completedCount} completed in History
            </button>
          )}
        </div>
      )}
    </div>
  );
}
