import assert from "node:assert/strict";
import { test } from "node:test";
import {
  formatBytes,
  formatShortDate,
  isActiveStatus,
  statusLabel,
} from "./format.ts";

test("formats byte sizes cleanly", () => {
  assert.equal(formatBytes(0), "—");
  assert.equal(formatBytes(512), "512 B");
  assert.equal(formatBytes(3 * 1024 * 1024), "3.0 MB");
  assert.equal(formatBytes(15 * 1024 * 1024), "15 MB");
});

test("maps status labels, active state, and dates", () => {
  assert.equal(statusLabel("extracting"), "Converting");
  assert.equal(isActiveStatus("downloading"), true);
  assert.equal(isActiveStatus("completed"), false);
  assert.equal(formatShortDate(0), "");
  assert.ok(formatShortDate(Date.UTC(2026, 11, 8)).length > 0);
});
