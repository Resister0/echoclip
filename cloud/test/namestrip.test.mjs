// The strip we draw on a Discord card for a profile without a banner (src/namestrip.js, src/jpeg.js): the picture, the name, the colours
// and the logo, and what happens with names and pictures it can't draw.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { testSite } from "./testsite.mjs";
import { STRIP, sizeOf } from "../src/linkcard.js";
import { canDraw, fitName, stripKey, stripPixels, unpack } from "../src/namestrip.js";
import { readJpeg } from "../src/jpeg.js";

const file = readFileSync(new URL("../site/card-letters.bin", import.meta.url)), L = await unpack(file);
const [W, H] = STRIP, at = (px, x, y) => [...px.slice((y * W + x) * 3, (y * W + x) * 3 + 3)], bytes = (s) => new Uint8Array(Buffer.from(s, "base64"));
// 40 x 33, left half blue, right half orange; the second one is the same picture saved as progressive
const PIC = bytes("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAYEBQYFBAYGBQYHBwYIChAKCgkJChQODwwQFxQYGBcUFhYaHSUfGhsjHBYWICwgIyYnKSopGR8tMC0oMCUoKSj/2wBDAQcHBwoIChMKChMoGhYaKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCj/wAARCAAhACgDASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAYH/8QAGBABAAMBAAAAAAAAAAAAAAAAAAdFg8L/xAAXAQADAQAAAAAAAAAAAAAAAAAGBwgF/8QAHhEAAQIHAQAAAAAAAAAAAAAAAAOyAQIFBjQ1gYL/2gAMAwEAAhEDEQA/AI4A1gPLGO7DPpYo6O7DPpYp+vfeL+WSjIoGAn10QAFDYMdAVYJ8sY7sM+lijo7sM+lin6994v5ZKMigYCfXRAAUNgx0BVgnyxjuwz6WIJ+vfeL+WSjIoGAn10QAFDYP/9k=");
const PROG = bytes("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAYEBQYFBAYGBQYHBwYIChAKCgkJChQODwwQFxQYGBcUFhYaHSUfGhsjHBYWICwgIyYnKSopGR8tMC0oMCUoKSj/2wBDAQcHBwoIChMKChMoGhYaKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCj/wgARCAAhACgDASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAUG/8QAFwEAAwEAAAAAAAAAAAAAAAAABQYHBP/aAAwDAQACEAMQAAABjBrD2bEexPmQBWzHCrJ9mxHsT5kAVsxwqyfZsE+ZAFbP/8QAFhABAQEAAAAAAAAAAAAAAAAABSAQ/9oACAEBAAEFAsOk6TpOk7f/xAAYEQADAQEAAAAAAAAAAAAAAAABBBAzAP/aAAgBAwEBPwHkMBUMBUMBP//EABoRAAEFAQAAAAAAAAAAAAAAAAIFEDRB8AD/2gAIAQIBAT8B5amnqdamnqdamnqb/8QAFxAAAwEAAAAAAAAAAAAAAAAAAyCBEP/aAAgBAQAGPwLCRSRSRSRSTf/EABcQAAMBAAAAAAAAAAAAAAAAACCB8BD/2gAIAQEAAT8hyDGDGDGDGD3/2gAMAwEAAgADAAAAEPFvPFvPHvP/xAAWEQEBAQAAAAAAAAAAAAAAAACxEAD/2gAIAQMBAT8QyWpaln//xAAWEQEBAQAAAAAAAAAAAAAAAACxEAD/2gAIAQIBAT8QxBSCkE//xAAUEAEAAAAAAAAAAAAAAAAAAABA/9oACAEBAAE/EE5mZn//2Q==");
const near = (a, b, d = 12) => a.every((v, i) => Math.abs(v - b[i]) <= d);

test("a profile picture's JPEG is read; other kinds and broken files are null, never an error", () => {
  const p = readJpeg(PIC), px = (x, y) => [...p.px.slice((y * p.w + x) * 3, (y * p.w + x) * 3 + 3)];
  assert.deepEqual([p.w, p.h], [40, 33]);
  assert.ok(near(px(3, 3), [0x20, 0x60, 0xe0]) && near(px(37, 31), [0xe0, 0xa0, 0x20]), `${px(3, 3)} ${px(37, 31)}`);
  assert.equal(readJpeg(PROG), null);
  for (let n = 0; n < PIC.length - 2; n += 7) assert.equal(readJpeg(PIC.slice(0, n)), null, `cut at ${n}`);
  const bad = PIC.slice(); for (let i = 200; i < bad.length; i += 3) bad[i] ^= 0x5a;
  assert.doesNotThrow(() => readJpeg(bad));
  assert.equal(readJpeg(new Uint8Array(0)), null);
});

test("the strip: picture left, white name, the logo right, both colours behind", () => {
  const px = stripPixels(L, { name: "will", color: "#66bce1", color2: "#f0192e", face: PIC }, W, H);
  assert.ok(near(at(px, 75, 110), [0x20, 0x60, 0xe0], 16) && near(at(px, 130, 110), [0xe0, 0xa0, 0x20], 16), "the picture, cut to a circle");
  assert.ok(at(px, 38, 110).every((v) => v > 200), "its white ring");
  let white = 0; for (let y = 60; y < 160; y++) for (let x = 198; x < 330; x++) if (at(px, x, y).every((v) => v > 245)) white++;
  assert.ok(white > 1500, `letters: ${white}`);
  const logo = at(px, 1000, 70); assert.ok(logo[2] > 200 && logo[2] > logo[1] + 60, `logo ${logo}`);
  const [a, b] = [at(px, 250, 6), at(px, 1040, 10)]; assert.ok(a[2] > a[0] && b[0] > b[2] * 2, `${a} / ${b}`);
});

test("a long name gets smaller, a very long one an ellipsis, and none reaches the logo", () => {
  const room = 770;
  for (const [n, size] of [["x", 1], ["Midnight Raccoon", 1], ["Ærøskøbing Gamer 2009", null], ["W".repeat(32), 0.6]]) {
    const l = fitName(L, n, room);
    assert.ok(l.w <= room + 1, `${n}: ${l.w}`);
    if (size) assert.equal(l.size, size, n); else assert.ok(l.size < 1 && l.size > 0.6);
  }
});

test("names the font can't draw are known before", () => {
  for (const n of ["will", "Zoë", "J. O'Neil_99", "e\u0301clair"]) assert.ok(canDraw(L, n), n);
  for (const n of ["", "  ", "ニック", "Ник", "gg🎮"]) assert.ok(!canDraw(L, n), n);
});

const site = await testSite(), sql = (q, ...v) => site.db.prepare(q).run(...v);
const row = site.db.prepare("SELECT s.id, p.handle, p.user_id FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE p.handle = 'everything' LIMIT 1").get();
const BOT = { "user-agent": "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)" };
const card = async () => JSON.parse((await (await site.get(`/s/${row.id}`, { headers: BOT })).text()).match(/component-embed" type="application\/json">([^<]*)</)[1]).component;
const words = (c) => c.components.find((x) => x.type === 10 || x.type === 9);

test("on the card: the drawn strip instead of a banner, and name and picture only once", async () => {
  site.env.ASSETS = { fetch: async (r) => (new URL(r.url).pathname === "/card-letters.bin" ? new Response(file) : new Response("", { status: 404 })) };
  sql("UPDATE profiles SET banner = NULL, strip = NULL, linkcard = 1, name = 'Milo', color = '#66bce1', color2 = '#f0192e' WHERE user_id = ?", row.user_id);
  const c = await card(), url = c.components[0].items[0].media.url;
  assert.match(url, /^https:\/\/echoclip\.link\/u\/everything\/card\.png\?v=[0-9a-z]+$/);
  assert.equal(words(c).type, 10);
  assert.ok(!words(c).content.includes("Milo"), words(c).content);
  assert.ok(c.components.some((x) => x.type === 1 && x.components[0].label === "Follow Milo"));
  const r = await site.get(new URL(url).pathname), b = new Uint8Array(await r.arrayBuffer());
  assert.equal(r.headers.get("content-type"), "image/png");
  assert.deepEqual(sizeOf(b), STRIP);
  assert.equal((await site.get("/u/nobody_here/card.png")).status, 404);

  sql("UPDATE profiles SET name = '🎮 Milo' WHERE user_id = ?", row.user_id);
  const e = await card();
  assert.match(e.components[0].items[0].media.url, /\/glow\/66bce1/);
  assert.ok(words(e).type === 9 && words(e).components[0].content.includes("🎮 Milo"), "the glow, and the name as text");
  assert.equal((await site.get("/u/everything/card.png")).status, 404);

  sql("UPDATE profiles SET name = 'Milo', linkcard = 0 WHERE user_id = ?", row.user_id);
  assert.equal(words(await card()).type, 9, "colours picked: no strip, the name as text");
});

test("a new name, colour or picture is a new address, so Discord's copy never stays behind", () => {
  const k = stripKey("will", "#66bce1", "#f0192e", 3);
  for (const o of [["Will", "#66bce1", "#f0192e", 3], ["will", "#66bce2", "#f0192e", 3], ["will", "#66bce1", "", 3], ["will", "#66bce1", "#f0192e", 4]]) assert.notEqual(stripKey(...o), k);
  assert.equal(stripKey(" will ", "#66bce1", "#f0192e", 3), k);
});
