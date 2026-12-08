import { useEffect, useState } from "react";
import { Check, Copy, Loader2, X } from "lucide-react";
import { formatShortDate } from "../lib/format";
import { api } from "../lib/tauri";
import type { DownloadItem, DownloadLogEntry } from "../types/ipc";

interface LogDrawerProps {
  item: DownloadItem;
  onClose: () => void;
}

export function LogDrawer({ item, onClose }: LogDrawerProps) {
  const [logs, setLogs] = useState<DownloadLogEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [copiedId, setCopiedId] = useState<number | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    void api
      .listDownloadLogs(item.id)
      .then((res) => {
        if (active) setLogs(res);
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      active = false;
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [item.id, onClose]);

  async function copyEntry(entry: DownloadLogEntry) {
    const content = `Command:\n${entry.commandLine}\n\nExit code: ${entry.exitCode ?? "terminated"}\n\nOutput:\n${entry.stderrTail}`;
    await api.writeClipboardText(content);
    setCopiedId(entry.id);
    setTimeout(() => setCopiedId(null), 1500);
  }

  return (
    <div
      className="fixed inset-0 z-50 flex justify-end bg-black/40"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        className="animate-drawer flex h-full w-full max-w-xl flex-col bg-[var(--surface)] shadow-2xl"
      >
        <div className="flex items-start justify-between gap-4 px-5 pt-5 pb-3">
          <div className="min-w-0">
            <h2 className="truncate text-base font-semibold text-[var(--text)]">
              Execution Logs
            </h2>
            <p className="mt-0.5 truncate text-xs text-[var(--text-secondary)]">
              {item.songTitle}
            </p>
          </div>
          <button
            type="button"
            aria-label="Close logs"
            onClick={onClose}
            className="rounded-lg p-1.5 text-[var(--text-secondary)] transition-colors hover:bg-[var(--surface-muted)] hover:text-[var(--text)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex-1 space-y-4 overflow-y-auto px-5 pb-6">
          {loading ? (
            <div className="flex items-center justify-center py-16 text-xs text-[var(--text-secondary)]">
              <Loader2 className="mr-2 h-4 w-4 animate-spin" />
              Loading logs...
            </div>
          ) : logs.length === 0 ? (
            <p className="py-16 text-center text-xs text-[var(--text-secondary)]">
              No execution logs recorded for this item yet.
            </p>
          ) : (
            logs.map((entry) => (
              <div
                key={entry.id}
                className="space-y-2.5 rounded-xl bg-[var(--bg)] p-4 text-xs"
              >
                <div className="flex items-center justify-between gap-2">
                  <div className="flex items-center gap-2 text-[var(--text-secondary)]">
                    <span className="font-semibold text-[var(--text)]">
                      Attempt #{entry.attempt}
                    </span>
                    <span>·</span>
                    <span>
                      Exit:{" "}
                      <span
                        style={{
                          color:
                            entry.exitCode === 0 ? "var(--ok)" : "var(--err)",
                        }}
                      >
                        {entry.exitCode ?? "interrupted"}
                      </span>
                    </span>
                    <span>·</span>
                    <span>{formatShortDate(entry.createdAt)}</span>
                  </div>

                  <button
                    type="button"
                    onClick={() => void copyEntry(entry)}
                    className="inline-flex items-center gap-1 rounded-lg bg-[var(--surface-muted)] px-2 py-1 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--surface-hover)] hover:text-[var(--text)]"
                  >
                    {copiedId === entry.id ? (
                      <Check className="h-3 w-3" />
                    ) : (
                      <Copy className="h-3 w-3" />
                    )}
                    {copiedId === entry.id ? "Copied" : "Copy"}
                  </button>
                </div>

                <pre className="overflow-x-auto rounded-lg bg-[var(--surface-muted)] p-2.5 font-mono text-[11px] leading-relaxed text-[var(--text-secondary)]">
                  {entry.commandLine}
                </pre>

                {entry.stderrTail.trim() && (
                  <pre className="max-h-56 overflow-auto rounded-lg bg-[var(--surface-muted)] p-2.5 font-mono text-[11px] leading-relaxed text-[var(--text)]">
                    {entry.stderrTail}
                  </pre>
                )}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
