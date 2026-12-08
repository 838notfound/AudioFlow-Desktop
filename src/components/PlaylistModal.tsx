import { useState } from "react";
import { Loader2 } from "lucide-react";
import { formatShortDate } from "../lib/format";
import type {
  DownloadProfile,
  PlaylistPreview,
  SearchResultItem,
} from "../types/ipc";
import { ModalShell } from "./ModalShell";

interface PlaylistModalProps {
  preview: PlaylistPreview;
  profiles: DownloadProfile[];
  defaultProfileId: string;
  onConfirm: (
    selected: SearchResultItem[],
    subfolder: string | null,
    profileId: string | null,
    queueImmediately: boolean
  ) => Promise<void>;
  onClose: () => void;
}

export function PlaylistModal({
  preview,
  profiles,
  defaultProfileId,
  onConfirm,
  onClose,
}: PlaylistModalProps) {
  const [selectedIndexes, setSelectedIndexes] = useState<Set<number>>(
    () => new Set(preview.entries.map((_, i) => i))
  );
  const [subfolder, setSubfolder] = useState(preview.title);
  const [profileId, setProfileId] = useState(defaultProfileId);
  const [submitting, setSubmitting] = useState(false);

  const allSelected = selectedIndexes.size === preview.entries.length;
  const duplicateCount = preview.entries.filter((e) => e.duplicateOfAt).length;

  function toggleIndex(idx: number) {
    setSelectedIndexes((prev) => {
      const next = new Set(prev);
      if (next.has(idx)) next.delete(idx);
      else next.add(idx);
      return next;
    });
  }

  function toggleAll() {
    if (allSelected) {
      setSelectedIndexes(new Set());
    } else {
      setSelectedIndexes(new Set(preview.entries.map((_, i) => i)));
    }
  }

  function deselectDuplicates() {
    setSelectedIndexes((prev) => {
      const next = new Set(prev);
      preview.entries.forEach((entry, idx) => {
        if (entry.duplicateOfAt) next.delete(idx);
      });
      return next;
    });
  }

  async function submit(queueImmediately: boolean) {
    const chosen = preview.entries.filter((_, i) => selectedIndexes.has(i));
    if (chosen.length === 0 || submitting) return;
    setSubmitting(true);
    try {
      await onConfirm(
        chosen,
        subfolder.trim() || null,
        profileId || null,
        queueImmediately
      );
      onClose();
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <ModalShell
      title={preview.title}
      subtitle={`${selectedIndexes.size} of ${preview.entries.length} tracks selected`}
      onClose={onClose}
      maxWidthClass="max-w-2xl"
    >
      <div className="space-y-4">
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Save into subfolder
            </label>
            <input
              type="text"
              value={subfolder}
              onChange={(e) => setSubfolder(e.target.value)}
              placeholder="Use profile template"
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:bg-[var(--surface-hover)] focus:outline-none"
            />
          </div>

          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Download profile
            </label>
            <select
              value={profileId}
              onChange={(e) => setProfileId(e.target.value)}
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
            >
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-end gap-2">
          {duplicateCount > 0 && (
            <button
              type="button"
              onClick={deselectDuplicates}
              className="rounded-xl bg-[var(--surface-muted)] px-3 py-1.5 text-xs font-medium text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
            >
              Skip {duplicateCount} downloaded
            </button>
          )}
          <button
            type="button"
            onClick={toggleAll}
            className="rounded-xl bg-[var(--surface-muted)] px-3 py-1.5 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)]"
          >
            {allSelected ? "Deselect all" : "Select all"}
          </button>
        </div>

        <div className="max-h-72 divide-y divide-[var(--hairline)] overflow-y-auto rounded-xl bg-[var(--bg)]/50 px-2">
          {preview.entries.map((entry, idx) => {
            const checked = selectedIndexes.has(idx);
            return (
              <label
                key={`${entry.videoId}-${idx}`}
                className="flex cursor-pointer items-center justify-between gap-3 px-2 py-2 transition-colors hover:bg-[var(--surface-muted)]/60"
              >
                <div className="flex min-w-0 flex-1 items-center gap-3">
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => toggleIndex(idx)}
                    className="h-3.5 w-3.5 accent-[var(--accent)]"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <p className="truncate text-sm text-[var(--text)]">
                        {entry.title}
                      </p>
                      {entry.duplicateOfAt && (
                        <span
                          className="shrink-0 text-[11px]"
                          style={{ color: "var(--warn)" }}
                        >
                          Downloaded {formatShortDate(entry.duplicateOfAt)}
                        </span>
                      )}
                    </div>
                    <p className="truncate text-xs text-[var(--text-secondary)]">
                      {entry.channel}
                    </p>
                  </div>
                </div>
                <span className="shrink-0 tabular-nums text-xs text-[var(--text-tertiary)]">
                  {entry.duration}
                </span>
              </label>
            );
          })}
        </div>

        <div className="flex items-center justify-end gap-2 pt-1">
          <button
            type="button"
            disabled={selectedIndexes.size === 0 || submitting}
            onClick={() => void submit(false)}
            className="rounded-xl bg-[var(--surface-muted)] px-3.5 py-2 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)] disabled:opacity-40"
          >
            Add to Review
          </button>
          <button
            type="button"
            disabled={selectedIndexes.size === 0 || submitting}
            onClick={() => void submit(true)}
            className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--accent)] px-4 py-2 text-xs font-medium text-[var(--accent-text)] transition-opacity hover:opacity-90 disabled:opacity-40"
          >
            {submitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            Queue Selected
          </button>
        </div>
      </div>
    </ModalShell>
  );
}
