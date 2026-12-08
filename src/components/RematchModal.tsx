import { useState, type FormEvent } from "react";
import { Check, Loader2, Search } from "lucide-react";
import { confidenceTier, parseAlternativesJson } from "../lib/batch";
import type { DownloadItem, SearchResultItem } from "../types/ipc";
import { ModalShell } from "./ModalShell";

interface RematchModalProps {
  item: DownloadItem;
  onSearchAgain: (id: number, query: string) => Promise<DownloadItem>;
  onSelect: (id: number, choice: SearchResultItem) => Promise<void>;
  onClose: () => void;
}

export function RematchModal({
  item,
  onSearchAgain,
  onSelect,
  onClose,
}: RematchModalProps) {
  const [query, setQuery] = useState(item.query || item.songTitle);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const alternatives = parseAlternativesJson(item.alternativesJson);

  async function handleReSearch(e: FormEvent) {
    e.preventDefault();
    const trimmed = query.trim();
    if (!trimmed || searching) return;
    setSearching(true);
    setError(null);
    try {
      await onSearchAgain(item.id, trimmed);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSearching(false);
    }
  }

  return (
    <ModalShell
      title="Change match"
      subtitle={item.query}
      onClose={onClose}
    >
      <form onSubmit={handleReSearch} className="mb-4 flex gap-2">
        <div className="relative flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-tertiary)]" />
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Refine search query..."
            className="w-full rounded-xl bg-[var(--surface-muted)] py-2 pr-3 pl-9 text-sm text-[var(--text)] focus:bg-[var(--surface-hover)] focus:outline-none"
          />
        </div>
        <button
          type="submit"
          disabled={!query.trim() || searching}
          className="inline-flex items-center gap-1.5 rounded-xl bg-[var(--accent)] px-3.5 py-2 text-xs font-medium text-[var(--accent-text)] transition-opacity hover:opacity-90 disabled:opacity-45"
        >
          {searching && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
          Search
        </button>
      </form>

      {error && (
        <p className="mb-3 text-xs" style={{ color: "var(--err)" }}>
          {error}
        </p>
      )}

      {alternatives.length === 0 ? (
        <p className="py-8 text-center text-xs text-[var(--text-secondary)]">
          No alternatives cached. Try searching with a refined query above.
        </p>
      ) : (
        <div className="divide-y divide-[var(--hairline)]">
          {alternatives.map((alt) => {
            const selected = alt.videoId && alt.videoId === item.videoId;
            const tier = confidenceTier(alt.confidence);
            return (
              <button
                key={`${alt.videoId}-${alt.url}`}
                type="button"
                onClick={() => void onSelect(item.id, alt)}
                className="flex w-full items-center justify-between gap-3 rounded-xl px-2.5 py-2.5 text-left transition-colors hover:bg-[var(--surface-muted)]"
              >
                <div className="flex min-w-0 flex-1 items-center gap-3">
                  {alt.thumbnailUrl ? (
                    <img
                      src={alt.thumbnailUrl}
                      alt=""
                      className="h-10 w-10 shrink-0 rounded-lg bg-[var(--surface-muted)] object-cover"
                    />
                  ) : (
                    <div className="h-10 w-10 shrink-0 rounded-lg bg-[var(--surface-muted)]" />
                  )}
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-sm font-medium text-[var(--text)]">
                      {alt.title}
                    </p>
                    <p className="mt-0.5 flex items-center gap-1.5 truncate text-xs text-[var(--text-secondary)]">
                      <span className="truncate">{alt.channel}</span>
                      <span>·</span>
                      <span className="tabular-nums">{alt.duration}</span>
                      <span>·</span>
                      <span
                        className="tabular-nums"
                        style={{ color: `var(--${tier.tone})` }}
                      >
                        {tier.label}
                      </span>
                    </p>
                  </div>
                </div>
                {selected && (
                  <Check className="h-4 w-4 shrink-0 text-[var(--text)]" />
                )}
              </button>
            );
          })}
        </div>
      )}
    </ModalShell>
  );
}
