// Video data for search engines: only on public clips, and a typed name can't break out of the script.
import { test } from "node:test";
import assert from "node:assert/strict";
import { clipVideoData } from "../src/clipdata.js";

const page = { name: "Ace </script><b>", link: "https://echoclip.link/s/abc", video: "https://echoclip.link/s/abc.mp4", picture: "https://echoclip.link/s/abc.jpg", desc: "0:42 · Counter-Strike 2", game: "Counter-Strike 2" };

test("a public clip gets a VideoObject with its length, date and game", () => {
  const out = clipVideoData({ public: 1, public_at: Date.UTC(2026, 11, 3) / 1000, dur: 65, w: 1920, h: 1080, views: 3 }, page);
  const v = JSON.parse(out.replace(/^<script[^>]*>|<\/script>$/g, ""));
  assert.equal(v["@type"], "VideoObject");
  assert.equal(v.duration, "PT1M5S");
  assert.equal(v.uploadDate, "2026-12-03T00:00:00.000Z");
  assert.equal(v.about.name, "Counter-Strike 2");
  assert.equal(v.interactionStatistic.userInteractionCount, 3);
  assert.doesNotMatch(out.slice(8, -9), /<\//);
});

test("private, hidden or password clips get nothing", () => {
  assert.equal(clipVideoData({ public: 0 }, page), "");
  assert.equal(clipVideoData({ public: 1, hidden: 1 }, page), "");
  assert.equal(clipVideoData({ public: 1, gate: "x" }, page), "");
});
