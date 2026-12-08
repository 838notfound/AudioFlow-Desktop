import { useEffect, useState, type FormEvent } from "react";
import { FolderOpen, Loader2 } from "lucide-react";
import { api, isTauriRuntime } from "../lib/tauri";
import {
  AUDIO_FORMATS,
  AUDIO_QUALITIES,
  TEMPLATE_TOKENS,
  type AudioFormat,
  type AudioQuality,
  type DownloadProfile,
} from "../types/ipc";
import { ModalShell } from "./ModalShell";

interface ProfileModalProps {
  initial: DownloadProfile | null;
  onSave: (profile: DownloadProfile) => Promise<void>;
  onClose: () => void;
}

export function ProfileModal({ initial, onSave, onClose }: ProfileModalProps) {
  const [name, setName] = useState(initial?.name ?? "");
  const [audioFormat, setAudioFormat] = useState<AudioFormat>(
    initial?.audioFormat ?? "mp3"
  );
  const [audioQuality, setAudioQuality] = useState<AudioQuality>(
    initial?.audioQuality ?? "320k"
  );
  const [addMetadata, setAddMetadata] = useState(initial?.addMetadata ?? true);
  const [embedThumbnail, setEmbedThumbnail] = useState(
    initial?.embedThumbnail ?? true
  );
  const [outputDir, setOutputDir] = useState(initial?.outputDir ?? "");
  const [filenameTemplate, setFilenameTemplate] = useState(
    initial?.filenameTemplate ?? "{artist} - {title}"
  );
  const [subfolderTemplate, setSubfolderTemplate] = useState(
    initial?.subfolderTemplate ?? "{playlist_title}"
  );
  const [previewPath, setPreviewPath] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const timer = setTimeout(() => {
      void api
        .previewTemplate(
          filenameTemplate,
          subfolderTemplate,
          outputDir.trim() || null,
          audioFormat
        )
        .then(setPreviewPath);
    }, 100);
    return () => clearTimeout(timer);
  }, [audioFormat, filenameTemplate, outputDir, subfolderTemplate]);

  async function handleBrowse() {
    if (!isTauriRuntime()) return;
    const chosen = await api.pickOutputFolder(outputDir || undefined);
    if (chosen) setOutputDir(chosen);
  }

  async function handleSubmit(e: FormEvent) {
    e.preventDefault();
    if (!name.trim() || saving) return;
    setSaving(true);
    try {
      await onSave({
        id: initial?.id ?? "",
        name: name.trim(),
        audioFormat,
        audioQuality,
        addMetadata,
        embedThumbnail,
        outputDir: outputDir.trim() || null,
        filenameTemplate: filenameTemplate.trim() || "{artist} - {title}",
        subfolderTemplate: subfolderTemplate.trim(),
        lyricsMode: initial?.lyricsMode ?? "none",
        isBuiltin: initial?.isBuiltin ?? false,
        createdAt: initial?.createdAt ?? 0,
      });
      onClose();
    } finally {
      setSaving(false);
    }
  }

  return (
    <ModalShell
      title={initial ? "Edit profile" : "New download profile"}
      subtitle="Configure encoding defaults and tokenized output path templates."
      onClose={onClose}
    >
      <form onSubmit={handleSubmit} className="space-y-4">
        <div>
          <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
            Profile name
          </label>
          <input
            type="text"
            required
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="e.g. Car USB MP3"
            className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:bg-[var(--surface-hover)] focus:outline-none"
          />
        </div>

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Format
            </label>
            <select
              value={audioFormat}
              onChange={(e) => setAudioFormat(e.target.value as AudioFormat)}
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
            >
              {AUDIO_FORMATS.map((f) => (
                <option key={f.value} value={f.value}>
                  {f.label}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Quality
            </label>
            <select
              value={audioQuality}
              onChange={(e) => setAudioQuality(e.target.value as AudioQuality)}
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
            >
              {AUDIO_QUALITIES.map((q) => (
                <option key={q.value} value={q.value}>
                  {q.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div>
          <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
            Output folder override (optional)
          </label>
          <div className="flex gap-2">
            <input
              type="text"
              value={outputDir}
              onChange={(e) => setOutputDir(e.target.value)}
              placeholder="Use global save location"
              className="flex-1 rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] placeholder:text-[var(--text-tertiary)] focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void handleBrowse()}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-xs text-[var(--text)] hover:bg-[var(--surface-hover)]"
            >
              <FolderOpen className="h-3.5 w-3.5" />
              Browse
            </button>
          </div>
        </div>

        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Subfolder template
            </label>
            <input
              type="text"
              value={subfolderTemplate}
              onChange={(e) => setSubfolderTemplate(e.target.value)}
              placeholder="{playlist_title}"
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
            />
          </div>

          <div>
            <label className="mb-1.5 block text-xs text-[var(--text-secondary)]">
              Filename template
            </label>
            <input
              type="text"
              value={filenameTemplate}
              onChange={(e) => setFilenameTemplate(e.target.value)}
              placeholder="{artist} - {title}"
              className="w-full rounded-xl bg-[var(--surface-muted)] px-3 py-2 text-sm text-[var(--text)] focus:outline-none"
            />
          </div>
        </div>

        <div className="flex flex-wrap gap-1.5">
          {TEMPLATE_TOKENS.map((token) => (
            <button
              key={token}
              type="button"
              onClick={() => setFilenameTemplate((prev) => `${prev}${prev ? " " : ""}${token}`)}
              className="rounded-lg bg-[var(--surface-muted)] px-2 py-1 font-mono text-[11px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
            >
              {token}
            </button>
          ))}
        </div>

        {previewPath && (
          <div className="rounded-xl bg-[var(--bg)] px-3.5 py-2.5 text-xs">
            <span className="text-[var(--text-secondary)]">Preview: </span>
            <span className="break-all font-mono text-[11px] text-[var(--text)]">
              {previewPath}
            </span>
          </div>
        )}

        <div className="flex flex-wrap gap-6 pt-1 text-xs text-[var(--text)]">
          <label className="inline-flex cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={addMetadata}
              onChange={(e) => setAddMetadata(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent)]"
            />
            Embed metadata
          </label>
          <label className="inline-flex cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={embedThumbnail}
              onChange={(e) => setEmbedThumbnail(e.target.checked)}
              className="h-3.5 w-3.5 accent-[var(--accent)]"
            />
            Embed artwork (MP3/M4A)
          </label>
        </div>

        <div className="flex justify-end gap-2 pt-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-xl bg-[var(--surface-muted)] px-3.5 py-2 text-xs font-medium text-[var(--text)] hover:bg-[var(--surface-hover)]"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={!name.trim() || saving}
            className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--accent)] px-4 py-2 text-xs font-medium text-[var(--accent-text)] transition-opacity hover:opacity-90 disabled:opacity-40"
          >
            {saving && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            Save profile
          </button>
        </div>
      </form>
    </ModalShell>
  );
}
