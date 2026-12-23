// The second line of a share link's Discord card: who clipped it, the game and the length
import { test } from "node:test";
import assert from "node:assert/strict";
import { clipLength, shareByline } from "../src/byline.js";

test("lengths read like a player shows them", () => {
  assert.equal(clipLength(13), "0:13");
  assert.equal(clipLength(75.4), "1:15");
  assert.equal(clipLength(3725), "1:02:05");
  assert.equal(clipLength(0), "");
  assert.equal(clipLength(undefined), "");
});

test("the byline names the clipper, the game and the length", () => {
  const row = { key: "u1/Echo/2026/12/Minecraft/combo.mp4", dur: 13 };
  const b = shareByline(row, { name: "will", handle: "echo" }, "https://echoclip.link", "abc123");
  assert.equal(b.author_name, "will (@echo) · Minecraft · 0:13");
  assert.equal(b.author_url, "https://echoclip.link/u/echo");
});

test("without a profile Echo leads and it links to the clip; a set game wins over the folder", () => {
  const row = { key: "u1/Echo/2026/12/21/x.mp4", game: "Fwd Assault", dur: 8 };
  const b = shareByline(row, null, "https://echoclip.link", "dijy53xsea", "clutch");
  assert.equal(b.author_name, "Clipped with Echo · Fwd Assault · 0:08");
  assert.equal(b.author_url, "https://echoclip.link/s/dijy53xsea");
});

test("the game isn't said twice when the title starts with it", () => {
  const row = { key: "u1/Echo/2026/12/21/x.mp4", game: "Fwd Assault", dur: 8 };
  assert.equal(shareByline(row, null, "https://echoclip.link", "a1", "Fwd Assault 2026-12-20 23-23-03").author_name, "Clipped with Echo · 0:08");
  assert.equal(shareByline({ key: "u1/x.mp4" }, null, "https://echoclip.link", "a1").author_name, "Clipped with Echo");
});
