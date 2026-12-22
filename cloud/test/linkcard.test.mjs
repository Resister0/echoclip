// The big Discord card of a share link (src/linkcard.js): what's in it, what a person's words can't do to it, and when it shows
// no banner or isn't there at all.
import test from "node:test";
import assert from "node:assert/strict";
import { testSite } from "./testsite.mjs";
import { CARD_MAX, STRIP, VIOLET, cardOf, cardTag, plain, sizeOf } from "../src/linkcard.js";
import { glowPath, glowPixels } from "../src/glow.js";

const BOT = { "user-agent": "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)" };
const C = { title: "combo", about: "took 40 tries", who: "Nova", game: "Minecraft", length: "3:02", color: "#e0457b", face: "https://x/a.jpg", strip: "https://x/s.webp", video: "https://x/v.mp4", picture: "https://x/p.jpg", page: "https://x/u/nova", origin: "https://x" };
const read = (html) => { const m = html.match(/<script id="discord:component-embed" type="application\/json">([^<]*)<\/script>/); return m && JSON.parse(m[1]).component; };
const types = (c) => c.components.map((x) => x.type);
/// only the parts and fields Discord allows: one wrong one and it shows no card
function sound(c) {
  const F = { 17: ["type", "accent_color", "components"], 9: ["type", "components", "accessory"], 10: ["type", "content"], 11: ["type", "media"], 12: ["type", "items"], 1: ["type", "components"], 2: ["type", "style", "label", "url"] };
  let n = 0;
  const go = (x) => {
    n++;
    assert.ok(F[x.type], `part ${x.type}`);
    for (const k of Object.keys(x)) assert.ok(F[x.type].includes(k), `${x.type}.${k}`);
    if (x.type === 2) assert.ok(x.style === 5 && x.label && [...x.label].length <= 80 && x.url.length <= 512);
    if (x.type === 10) assert.ok(x.content.length > 0);
    for (const m of [x.media, ...(x.items || []).map((i) => i.media)].filter(Boolean)) assert.match(m.url, /^https:\/\//);
    [...(x.components || []), ...(x.accessory ? [x.accessory] : [])].forEach(go);
  };
  go(c);
  assert.ok(n <= 40 && Number.isInteger(c.accent_color));
}

test("a card with everything: banner, title and picture, the clip, two buttons, one small line", () => {
  const c = cardOf(C).component;
  sound(c);
  assert.deepEqual(types(c), [12, 9, 12, 1, 10]);
  assert.equal(c.accent_color, 0xe0457b);
  assert.equal(c.components[1].components[0].content, "### combo\nNova · Minecraft · 3:02\ntook 40 tries");
  assert.deepEqual(c.components[3].components.map((b) => b.label), ["Follow Nova", "Get Echo"]);
});

test("nobody's own colour = the deeper violet, also with a profile that never picked one", () => {
  for (const color of ["", undefined, "#7c5cff", "#7C5CFF", "red"]) assert.equal(cardOf({ ...C, color }).component.accent_color, parseInt(VIOLET.slice(1), 16), String(color));
  const c = cardOf({ ...C, who: "", page: "", face: "", strip: "", color: "" }).component;
  sound(c);
  assert.deepEqual(c.components[2].components.map((b) => b.label), ["Get Echo"]);
  assert.match(c.components[0].accessory.media.url, /echo-card\.png$/);
});

test("people's words stay words: no links, mentions, headings, lists or tags", () => {
  assert.equal(plain("[free](http://x.y) <@1> `a` **b**", 99), "\\[free\\]\\(http\\://x.y\\) \\<\\@1\\> \\`a\\` \\*\\*b\\*\\*");
  assert.equal(plain("# big\n- list", 99), "\\# big - list");
  assert.equal(plain("- list", 99), "\\- list");
  assert.equal(plain("1. list", 99), "1\\. list");
  assert.equal(plain("a\u202eb\u200bc", 99), "a b c");
  const tag = cardTag({ ...C, title: "</script><script>alert(1)</script>" });
  assert.equal(tag.match(/<\/script>/g).length, 1);
  sound(read(tag));
});

test("never over Discord's 3,000 bytes: the description goes first, then the card", () => {
  const long = cardTag({ ...C, title: "語".repeat(300), about: "🎮".repeat(300), who: "名".repeat(32) });
  const body = (t) => new TextEncoder().encode(t.replace(/^<script[^>]*>|<\/script>$/g, "")).length;
  assert.ok(long && body(long) <= CARD_MAX);
  assert.equal(cardTag({ ...C, page: `https://x/${"a".repeat(3000)}` }), "");
});

test("the strip's size is read from the file", () => {
  const png = new Uint8Array(30); png.set([0x89, 0x50, 0x4e, 0x47]); png.set([0, 0, 4, 108], 16); png.set([0, 0, 0, 220], 20);
  assert.deepEqual(sizeOf(png), STRIP);
  const webp = new Uint8Array(30); webp.set([..."RIFF"].map((c) => c.charCodeAt(0))); webp.set([..."WEBPVP8 "].map((c) => c.charCodeAt(0)), 8); webp.set([1132 & 255, 1132 >> 8, 220, 0], 26);
  assert.deepEqual(sizeOf(webp), STRIP);
  assert.equal(sizeOf(new Uint8Array(30)), null);
});

const site = await testSite();
const sql = (q, ...v) => site.db.prepare(q).run(...v);
const row = site.db.prepare("SELECT s.id, p.handle, p.user_id FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE p.handle = 'everything' LIMIT 1").get();
const card = async (ua = BOT) => read(await (await site.get(`/s/${row.id}`, { headers: ua })).text());
const top = (c) => (types(c)[0] === 12 ? c.components[0].items[0].media.url : "");
const hasBanner = (c) => /\/strip\.webp/.test(top(c));

test("only Discord gets the card, and the og: tags stay", async () => {
  const c = await card();
  sound(c);
  assert.equal(await card({ "user-agent": "Mozilla/5.0", accept: "text/html" }), null);
  assert.match(await (await site.get(`/s/${row.id}`, { headers: BOT })).text(), /property="og:title"/);
});

test("the banner is on the card only while everything about it is in order", async () => {
  sql("UPDATE profiles SET banner = 'image/webp', strip = NULL, linkcard = 1 WHERE user_id = ?", row.user_id);
  assert.equal(hasBanner(await card()), false, "no strip yet");
  sql("UPDATE profiles SET strip = 'image/webp', stripv = 3 WHERE user_id = ?", row.user_id);
  const c = await card();
  sound(c);
  assert.equal(c.components[0].items[0].media.url, "https://echoclip.link/u/everything/strip.webp?v=3");
  sql("UPDATE profiles SET linkcard = 0 WHERE user_id = ?", row.user_id);
  assert.equal(top(await card()), "", "colours picked: only the stripe");
  sql("UPDATE profiles SET linkcard = 1 WHERE user_id = ?", row.user_id);
  for (const [kind, target] of [["u", row.handle], ["s", row.id]]) {
    sql("INSERT INTO reports (kind, target, reason, details, contact, created, h) VALUES (?, ?, 'other', '', '', 1, ?)", kind, target, kind);
    assert.equal(hasBanner(await card()), false, `open report on ${kind}`);
    sql("UPDATE reports SET status = 'done'");
  }
  sql("UPDATE profiles SET banner = NULL WHERE user_id = ?", row.user_id);
  assert.equal(hasBanner(await card()), false, "the banner is gone");
  sql("UPDATE profiles SET banner = 'image/webp' WHERE user_id = ?", row.user_id);
  assert.equal(hasBanner(await card()), true);
  sql("UPDATE users SET plan = 'free', plan_until = 0, polar_sub = NULL WHERE id = ?", row.user_id);
  sql("DELETE FROM supporters");
  assert.equal(hasBanner(await card()), false, "the plan is over");
});

test("a link with a password or a number of views gets no card", async () => {
  sql("UPDATE shares SET gate = 'x', pw = 'x' WHERE id = ?", row.id);
  assert.equal(await card(), null);
  sql("UPDATE shares SET gate = NULL, pw = NULL WHERE id = ?", row.id);
});

test("the switch off:link_card brings the old card back", async () => {
  site.env.FLAGS = "off:link_card";
  assert.equal(await card(), null);
  site.env.FLAGS = "off:card_banner";
  assert.ok(await card());
  site.env.FLAGS = "";
});

test("without a banner the card has the glow of the profile's colours", async () => {
  sql("UPDATE profiles SET banner = NULL, strip = NULL, linkcard = 1, color = '#66BCE1', color2 = '#f0192e' WHERE user_id = ?", row.user_id);
  const c = await card();
  sound(c);
  assert.equal(top(c), "https://echoclip.link/glow/66bce1.png", "the second colour is part of Premium");
  sql("UPDATE users SET plan_until = 4000000000, polar_sub = 'x', sub_cents = 500 WHERE id = ?", row.user_id);
  assert.match(top(await card()), /\/glow\/66bce1-f0192e\.png$/);
  assert.equal(glowPath("#66BCE1", "#f0192e"), "/glow/66bce1-f0192e.png");
  const r = await site.get("/glow/66bce1-f0192e.png"), b = new Uint8Array(await r.arrayBuffer());
  assert.equal(r.headers.get("content-type"), "image/png");
  assert.deepEqual(sizeOf(b), STRIP);
  for (const x of ["66bce1-", "zzzzzz", "66bce1-f0192e0", "66bce", "------"]) assert.equal((await site.get(`/glow/${x}.png`)).status, 404, x);
});

test("the glow is the page's: the first colour top left, the second bottom right, dark between them", () => {
  const w = 200, h = 40, px = glowPixels("#66bce1", "#f0192e", w, h), at = (x, y) => [...px.slice((y * w + x) * 3, (y * w + x) * 3 + 3)];
  const [a, b, mid] = [at(40, 0), at(184, 39), at(130, 2)];
  assert.ok(a[2] > 160 && a[2] > a[0] * 1.5, `blue ${a}`);
  assert.ok(b[0] > 110 && b[0] > b[2] * 3, `red ${b}`);
  assert.ok(mid.every((v) => v < 40), `dark ${mid}`);
});
