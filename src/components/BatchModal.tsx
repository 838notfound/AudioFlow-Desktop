import { useRef, useState, type DragEvent, type FormEvent } from "react";
import { ClipboardPaste, FileText, Loader2 } from "lucide-react";
import { parseBatchQueries } from "../lib/batch";
import { api } from "../lib/tauri";
import type { DownloadProfile } from "../types/ipc";
import { ModalShell } from "./ModalShell";

interface BatchModalProps {
  profiles: DownloadProfile[];
  defaultProfileId: string;
  onSubmit: (
    queries: string[],
    subfolder: string | null,
    profileId: string | null
  ) => Promise<void>;
  onClose: () => void;
}

export function BatchModal({
  profiles,
  defaultProfileId,
  onSubmit,
  onClose,
}: BatchModalProps) {
  const [text, setText] = useState("");
  const [subfolder, setSubfolder] = useState("");
  const [profileId, setProfileId] = useState(defaultProfileId);
  const [submitting, setSubmitting] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  const queries = parseBatchQueries(text);

  async function appendFile(file: File) {
    const content = await file.text();
    setText((prev) => (prev.trim() ? `${prev.trim()}\n${content}` : content));
  }

  function handleDrop(e: DragEvent<HTMLTextAreaElement>) {
    e.preventDefault();
    setDragging(false);
    const file = e.dataTransfer.files?.[0];
    if (file) void appendFile(file);
  }

  async function handlePaste() {
    const clip = await api.readClipboardText();
    if (clip.trim()) {
      setText((prev) =>
        prev.trim() ? `${prev.trim()}\n${clip.trim()}` : clip.trim()
      );
    }
  }

  async function handleFormSubmit(e: FormEvent) {
    e.preventDefault();
    if (queries.length === 0 || submitting) return;
    setSubmitting(true);
    setError(null);
    try {
      await onSubmit(queries, subfolder.trim() || null, profileId || null);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <ModalShell
      title="Batch import"
      subtitle="Paste track names, YouTube links, or drop a .txt / .csv file."
      onClose={onClose}
    >
      <form onSubmit={handleFormSubmit} className="space-y-4">
        <textarea
          rows={7}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onDragOver={(e) => {
            e.preventDefault();
            setDragging(true);
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={handleDrop}
          placeholder={
            "Blinding Lights - The Weeknd\nShape of You - Ed Sheeran\nhttps://www.youtube.com/watch?v=..."
          }
          className={`w-full resize-y rounded-xl bg-[var(--surface-muted)] p-3 text-sm text-[var(--text)] placeholder:text-[var(--text-tertiary)] transition-colors focus:bg-[var(--surface-hover)] focus:outline-none ${
            dragging ? "ring-2 ring-[var(--text-secondary)]" : ""
          }`}
        />

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Optional subfolder
            </label>
            <input
              type="text"
              value={subfolder}
              onChange={(e) => setSubfolder(e.target.value)}
              placeholder="e.g. Roadtrip Mix"
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] placeholder:text-[var(--text-tertiary)] focus:bg-[var(--surface-hover)] focus:outline-none"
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

        {error && (
          <p className="text-xs" style={{ color: "var(--err)" }}>
            {error}
          </p>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handlePaste()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)]"
            >
              <ClipboardPaste className="h-3.5 w-3.5" />
              Paste
            </button>
            <button
              type="button"
              onClick={() => fileRef.current?.click()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-xs font-medium text-[var(--text)] transition-colors hover:bg-[var(--surface-hover)]"
            >
              <FileText className="h-3.5 w-3.5" />
              Load .txt / .csv
            </button>
            <input
              ref={fileRef}
              type="file"
              accept=".txt,.csv,text/plain,text/csv"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) void appendFile(f);
                e.target.value = "";
              }}
            />
          </div>

          <button
            type="submit"
            disabled={queries.length === 0 || submitting}
            className="inline-flex items-center gap-2 rounded-xl bg-[var(--accent)] px-4 py-2 text-xs font-medium text-[var(--accent-text)] transition-opacity hover:opacity-90 disabled:opacity-40"
          >
            {submitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            {submitting
              ? "Matching..."
              : `Match ${queries.length} ${queries.length === 1 ? "track" : "tracks"}`}
          </button>
        </div>
      </form>
    </ModalShell>
  );
}
