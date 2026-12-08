import assert from "node:assert/strict";
import { test } from "node:test";
import {
  confidenceTier,
  looksLikePlaylistUrl,
  looksLikeYouTubeUrl,
  parseBatchQueries,
} from "./batch.ts";

test("parses batch lines, csv segments, and deduplicates", () => {
  const input = `
    track
    Blinding Lights - The Weeknd, Shape of You - Ed Sheeran
    blinding lights - the weeknd
    https://www.youtube.com/watch?v=dQw4w9WgXcQ
  `;
  assert.deepEqual(parseBatchQueries(input), [
    "Blinding Lights - The Weeknd",
    "Shape of You - Ed Sheeran",
    "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
  ]);
});

test("detects youtube and playlist urls cleanly", () => {
  assert.equal(
    looksLikePlaylistUrl("https://music.youtube.com/playlist?list=OLAK5uy_123"),
    true
  );
  assert.equal(
    looksLikePlaylistUrl("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
    false
  );
  assert.equal(
    looksLikeYouTubeUrl("https://youtu.be/dQw4w9WgXcQ"),
    true
  );
  assert.equal(confidenceTier(92).tone, "ok");
  assert.equal(confidenceTier(70).tone, "warn");
  assert.equal(confidenceTier(45).tone, "err");
});
