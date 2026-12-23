// The Discord card of a Lasso link: what's in it, when there is none, and its strip.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { STRIP } from "../src/linkcard.js";
import { unpack } from "../src/namestrip.js";
import { lassoCard, lassoPixels, lassoStrip, lassoTag, stripPath } from "../src/lassocard.js";
import { sizeOf } from "../src/linkcard.js";

const file = readFileSync(new URL("../site/card-letters.bin", import.meta.url)), L = await unpack(file), [W, H] = STRIP;
const env = { DB: { prepare: () => ({ bind: () => ({ all: async () => ({ results: [] }), first: async () => null }), all: async () => ({ results: [] }) }) }, ASSETS: { fetch: async () => new Response(file) } };
const o = { origin: "https://sonela.app", page: "https://sonela.app/s/abc", picture: "https://sonela.app/s/abc.png" };

test("the card: strip, picture, two buttons; a name of its own stands under the strip and can't break out", async () => {
  const kinds = (title) => lassoCard({ title, picture: "p", page: "g", strip: "s" }).component.components.map((c) => c.type);
  assert.deepEqual(kinds(""), [12, 12, 1]);
  assert.deepEqual(kinds("Screenshot"), [12, 12, 1]);
  assert.deepEqual(kinds("my map"), [12, 10, 12, 1]);
  const tag = await lassoTag(env, { title: "</script><b>[x](y)", w: 1920, h: 1080 }, o);
  assert.equal(tag.match(/<\/script>/g).length, 1);
  assert.ok(tag.includes("/s/strip/1920x1080.png?v=") && tag.includes(o.picture));
});

test("a view-once picture and one behind a password have no card", async () => {
  assert.equal(await lassoTag(env, { once: 1, w: 5, h: 5 }, o), "");
  assert.equal(await lassoTag(env, { gate: "x", w: 5, h: 5 }, o), "");
});

test("the strip: dark left, green right, white letters and rope, for any size", async () => {
  const at = (px, x, y) => [...px.slice((y * W + x) * 3, (y * W + x) * 3 + 3)], white = (px, x0, x1, y0, y1) => { let n = 0; for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) if (at(px, x, y).every((v) => v > 215)) n++; return n; };
  const px = lassoPixels(L, "1920x1080", W, H);
  assert.ok(at(px, 4, 4).every((v) => v < 40)); assert.ok(at(px, W - 2, H - 2)[1] > 140);
  assert.ok(white(px, 40, 330, 60, 125) > 1500, "Screenshot"); assert.ok(white(px, 800, W, 0, H) > 6000, "the rope");
  assert.equal(white(px, 340, 780, 0, H), 0);
  assert.notDeepEqual(at(lassoPixels(L, "", W, H), 60, 144), undefined);
  assert.match(stripPath(0, 0), /\/shot\.png/); assert.match(stripPath(99999, 3), /99999x3/); assert.match(stripPath(1e9, 3), /shot/);
  const r = await lassoStrip(new Request("https://sonela.app/s/strip/440x72.png"), env, "440x72", STRIP, "https://sonela.app");
  assert.deepEqual(sizeOf(new Uint8Array(await r.arrayBuffer())), STRIP);
});
