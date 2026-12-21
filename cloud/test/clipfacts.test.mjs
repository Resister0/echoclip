import test from "node:test";
import assert from "node:assert/strict";
import { factsFrom, recordedIn } from "../src/clipfacts.js";

test("the line has what is known and nothing else", () => {
  assert.equal(recordedIn({ w: 2560, h: 1440, fps: 120, kbps: 45210 }), "Recorded in 2560×1440 · 120 FPS · 45 Mbps");
  assert.equal(recordedIn({ w: 1280, h: 720, fps: 30, kbps: 4460 }), "Recorded in 1280×720 · 30 FPS · 4.5 Mbps");
  assert.equal(recordedIn({ w: 1920, h: 1080, fps: 0, kbps: 0 }), "Recorded in 1920×1080", "a link from an older Echo");
  assert.equal(recordedIn({ w: 0, h: 0 }), "");
  assert.equal(recordedIn({ w: 320, h: 240, kbps: 20 }), "Recorded in 320×240 · 0.1 Mbps");
});

test("only numbers that make sense are kept", () => {
  assert.deepEqual(factsFrom({ fps: 59.94, kbps: "20000" }), { fps: 60, kbps: 20000 });
  assert.deepEqual(factsFrom({}), { fps: 0, kbps: 0 });
  assert.deepEqual(factsFrom({ fps: "<b>", kbps: -5 }), { fps: 0, kbps: 0 });
  assert.deepEqual(factsFrom({ fps: 1e9, kbps: Infinity }), { fps: 0, kbps: 0 });
});

test("the facts as a line of their own: each part on its own, the whole sentence in the hover text", async () => {
  const { recChips } = await import("../src/clipfacts.js");
  assert.equal(recChips({ w: 1920, h: 1080, fps: 120, kbps: 13000 }), '<span class="rec" title="Recorded in 1920×1080 · 120 FPS · 13 Mbps"><span>1920×1080</span><span>120 FPS</span><span>13 Mbps</span></span>');
  assert.equal(recChips({}), "");
});
