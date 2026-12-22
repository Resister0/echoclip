// PCs that came back: the day before, after a break, or not seen in the 14 days before.
import { test } from "node:test";
import assert from "node:assert/strict";
import { pcBack } from "../src/pcback.js";

const rows = (o) => Object.entries(o).flatMap(([day, hs]) => hs.map((h) => ({ day, h })));

test("the day before, after a break, and new", () => {
  const b = pcBack(rows({
    "2026-11-20": ["a", "b", "c"],
    "2026-12-02": ["a"],
    "2026-12-03": ["a", "b", "d"],
    "2026-12-04": ["a", "b", "c", "e"],
  }));
  assert.equal(b["2026-11-20"], undefined); // nothing known before the first day
  assert.deepEqual(b["2026-12-03"], { pcs: 3, y: 1, b: 1, k: 13 }); // a yesterday, b back from 20 Nov, d new
  assert.deepEqual(b["2026-12-04"], { pcs: 4, y: 2, b: 1, k: 14 }); // c last seen 20 Nov = 14 days back, e new
});

test("a break of exactly 14 days counts, 15 doesn't", () => {
  const b = pcBack(rows({ "2026-11-01": ["x"], "2026-11-02": ["y"], "2026-11-16": ["x", "y"] }));
  assert.deepEqual(b["2026-11-16"], { pcs: 2, y: 0, b: 1, k: 14 });
});
