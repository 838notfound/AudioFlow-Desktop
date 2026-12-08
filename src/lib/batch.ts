import type { SearchResultItem } from "../types/ipc";

/** Splits multi-line / comma / semicolon / CSV track inputs into clean deduplicated queries. */
export function parseBatchQueries(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];

  for (const line of raw.split(/\r?\n/)) {
    // Support basic CSV rows like "Title - Artist, extra" by splitting on semicolons or commas
    // only when the line isn't an HTTP URL (which may contain commas/query params).
    const trimmedLine = line.trim();
    if (!trimmedLine) continue;

    const segments = /^https?:\/\//i.test(trimmedLine)
      ? [trimmedLine]
      : trimmedLine.split(/[;,]+/);

    for (const seg of segments) {
      const cleaned = seg.replace(/^["']|["']$/g, "").trim();
      if (!cleaned) continue;
      // Skip common CSV header row.
      if (/^(track|title|song|query|url)$/i.test(cleaned)) continue;
      const key = cleaned.toLowerCase();
      if (!seen.has(key)) {
        seen.add(key);
        out.push(cleaned);
      }
    }
  }
  return out;
}

export function looksLikeYouTubeUrl(raw: string): boolean {
  const s = raw.trim().toLowerCase();
  return (
    (s.startsWith("http://") || s.startsWith("https://")) &&
    (s.includes("youtube.com/") || s.includes("youtu.be/"))
  );
}

export function looksLikePlaylistUrl(raw: string): boolean {
  if (!looksLikeYouTubeUrl(raw)) return false;
  const s = raw.trim().toLowerCase();
  if (s.includes("/playlist?")) return true;
  if (!s.includes("list=")) return false;
  return !/[?&]v=[a-z0-9_-]{11}/i.test(raw);
}

export function parseAlternativesJson(json: string): SearchResultItem[] {
  if (!json.trim()) return [];
  try {
    const parsed: unknown = JSON.parse(json);
    return Array.isArray(parsed) ? (parsed as SearchResultItem[]) : [];
  } catch {
    return [];
  }
}

export function confidenceTier(confidence: number): {
  label: string;
  tone: "ok" | "warn" | "err";
} {
  if (confidence >= 85) return { label: `${confidence}%`, tone: "ok" };
  if (confidence >= 65) return { label: `${confidence}%`, tone: "warn" };
  return { label: `${confidence}%`, tone: "err" };
}
