// The big Discord card of a share link (src/linkcard.js): what's in it, what a person's words can't do to it, and when it shows
// no banner or isn't there at all.
import test from "node:test";
import assert from "node:assert/strict";
import { testSite } from "./testsite.mjs";
import { CARD_MAX, PARTS, STRIP, VIOLET, cardOf, cardTag, plain, sizeOf, sizeText, twitterTags } from "../src/linkcard.js";
import { fastFps } from "../src/byline.js";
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

test("a fast clip says so next to its length, a usual one doesn't", () => {
  const line = (o) => { const c = cardOf({ ...C, about: "", ...o }).component; sound(c); return c.components.find((x) => x.type === 10 || x.type === 9); };
  assert.equal(line({ fps: "120 fps", named: true }).content, "### combo\nMinecraft · 3:02 · **120 fps**");
  assert.equal(line({ named: true }).content, "### combo\nMinecraft · 3:02");
  assert.deepEqual([120, 144, 240, 60, 30, 117, 0, undefined].map(fastFps), ["120 fps", "144 fps", "240 fps", "", "", "", "", ""]);
});

test("every part its owner took off is gone, and any mix is still a card Discord takes", () => {
  const all = JSON.stringify(cardOf(C)), gone = { who: /Nova(?!s)/, game: /Minecraft/, time: /3:02/, about: /took 40 tries/, follow: /Follow/, echo: /Get Echo|Clipped with Echo/ };
  for (const [k, re] of Object.entries(gone)) {
    assert.match(all, re, k);
    assert.doesNotMatch(JSON.stringify(cardOf({ ...C, hide: PARTS[k] })).replace(/https:[^"]*/g, ""), re, k);
  }
  for (let hide = 0; hide < 64; hide++) for (const named of [true, false]) sound(cardOf({ ...C, hide, named }).component);
  assert.deepEqual(types(cardOf({ ...C, hide: 63 }).component), [12, 10, 12], "the banner, the title and the clip are left");
});

test("nobody's own colour = the deeper violet, also with a profile that never picked one", () => {
  for (const color of ["", undefined, "#7c5cff", "#7C5CFF", "red"]) assert.equal(cardOf({ ...C, color }).component.accent_color, parseInt(VIOLET.slice(1), 16), String(color));
  const c = cardOf({ ...C, who: "", page: "", face: "", strip: "", color: "" }).component;
  sound(c);
  assert.deepEqual(c.components[2].components.map((b) => b.label), ["Get Echo"]);
  assert.match(c.components[0].accessory.media.url, /echo-card\.png\?v=2$/);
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
  sql("UPDATE profiles SET linkcard = 2 WHERE user_id = ?", row.user_id);
  const plainOne = await card(), all = JSON.stringify(plainOne);
  assert.equal(top(plainOne), "", "basic picked: no banner");
  assert.deepEqual(plainOne.components.map((x) => x.type), [10, 12], "only the words and the clip, no buttons and no line under them");
  assert.ok(!/Follow|Get Echo|Clipped with/.test(all) && plainOne.accent_color > 0, "with the stripe");
  sql("UPDATE profiles SET linkcard = 1, cardhide = 1, strip = NULL WHERE user_id = ?", row.user_id);
  assert.match(top(await card()), /glow/, "no name: the strip without it");
  sql("UPDATE profiles SET cardhide = 0, strip = 'image/webp' WHERE user_id = ?", row.user_id);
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
  sql("UPDATE profiles SET banner = NULL, strip = NULL, linkcard = 1, color = '#66BCE1', color2 = '#f0192e', theme = '' WHERE user_id = ?", row.user_id);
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

test("a page with a look gives the card the look's colours, not the profile's older one", async () => {
  sql("UPDATE profiles SET color = '#2fa8e0', color2 = '', theme = ? WHERE user_id = ?", JSON.stringify({ head: { c1: "#9e1622", c2: "#3a0a10" } }), row.user_id);
  const c = await card();
  assert.equal(c.accent_color, 0x9e1622);
  assert.match(top(c), /\/glow\/9e1622-3a0a10\.png$/);
  sql("UPDATE profiles SET theme = '' WHERE user_id = ?", row.user_id);
});

test("the glow is the page's: the first colour top left, the second bottom right, dark between them", () => {
  const w = 200, h = 40, px = glowPixels("#66bce1", "#f0192e", w, h), at = (x, y) => [...px.slice((y * w + x) * 3, (y * w + x) * 3 + 3)];
  const [a, b, mid] = [at(40, 0), at(184, 39), at(130, 2)];
  assert.ok(a[2] > 160 && a[2] > a[0] * 1.5, `blue ${a}`);
  assert.ok(b[0] > 110 && b[0] > b[2] * 3, `red ${b}`);
  assert.ok(mid.every((v) => v < 40), `dark ${mid}`);
});

test("a profile, an invite, Community and a game's page have a card too, only for Discord", async () => {
  const { get, db } = site, t = Math.floor(Date.now() / 1000), put = (sql, ...v) => db.prepare(sql).run(...v);
  put("INSERT INTO users (id, email, created, quota_bytes) VALUES ('lp', 'lp@example.com', ?, 0)", t);
  put("INSERT INTO profiles (user_id, handle, name, bio, color, created, updated) VALUES ('lp', 'lpnova', '名前', 'Hi [me](https://x) </script>', '#e0457b', ?, 1)", t);
  put("INSERT INTO shares (id, user_id, key, created, thumb, public, public_at, title, game, kind) VALUES ('lpclip01', 'lp', 'k', ?, 1, 1, ?, 'Ace', 'Minecraft', 'clip')", t, t);
  put("INSERT INTO invite_codes (code, user_id, made) VALUES ('abcdefgh', 'lp', ?)", t);
  const card = async (path, h = BOT) => read(await (await get(path, { headers: h })).text());
  const u = await card("/u/lpnova"), i = await card("/i/abcdefgh"), c = await card("/clips"), g = await card("/clips?game=Minecraft");
  [u, i, c, g].forEach(sound);
  assert.equal(u.accent_color, 0xe0457b);
  assert.match(u.components[1].components[0].content, /\\\[me\\\]/, "the bio's link is only text");
  assert.ok(JSON.stringify(u).includes("/s/lpclip01.jpg") && /\/s\/\w+\.jpg/.test(c.components[0].items[0].media.url));
  assert.match(i.components[1].components[0].content, /invites you to Echo\nYou both get 1 GB/);
  assert.match(g.components[1].content, /^### Minecraft clips/);
  assert.equal(await card("/u/lpnova", {}), null, "a browser doesn't get it");
  // without a banner on my links there's none here either, and still a card
  put("UPDATE profiles SET linkcard = 2 WHERE user_id = 'lp'");
  for (const p of ["/u/lpnova", "/i/abcdefgh"]) { const x = await card(p); sound(x); assert.ok(!/strip\.webp|\/u\/\w+\/card\.png|\/glow\//.test(JSON.stringify(x)), p); }
});

test("a clip too big for Discord says why there is only a picture, and has a button to watch it", () => {
  const big = { ...C, video: "", picture: "https://x/p.jpg", big: 1134875153, watch: "https://x/s/combo" };
  const c = cardOf(big).component; sound(c);
  assert.deepEqual(types(c), [12, 9, 12, 10, 1, 10], "the line stands right under the picture");
  assert.equal(c.components[3].content, "**This clip is 1.1 GB. Discord only plays videos up to 100 MB.**");
  assert.deepEqual(c.components[4].components.map((b) => [b.label, b.url]).at(0), ["Watch the clip", "https://x/s/combo"]);
  for (let hide = 0; hide < 64; hide++) { const x = cardOf({ ...big, hide }).component; sound(x); assert.match(JSON.stringify(x), /Discord only plays/, "also with every part taken off"); }
  assert.doesNotMatch(JSON.stringify(cardOf(C)), /Discord only plays|Watch the clip/, "a clip that plays there");
  assert.deepEqual([100_000_001, 130e6, 1e9].map(sizeText), ["101 MB", "130 MB", "1.0 GB"]);
});

test("the page of a big clip hands Discord that card, with the smaller copy it plays instead", async () => {
  const was = site.env.BUCKET; let copy = false;
  site.env.BUCKET = { ...was, head: async (k) => (k.startsWith("pv/") ? (copy ? { size: 9e7 } : null) : { size: 1134875153 }) };
  const page = async () => (await site.get(`/s/${row.id}`, { headers: BOT })).text();
  const html = await page(); assert.match(JSON.stringify(read(html)), /This clip is 1\.1 GB/); assert.match(html, /og:description" content="Too big to play here, open the link to watch it/); assert.doesNotMatch(html, /og:video/);
  copy = true; const plays = await page(); assert.doesNotMatch(plays, /Discord only plays|Too big to play/); assert.match(plays, /og:video/);
  site.env.BUCKET = was;
});

test("X gets a big picture instead of a player it can't use, everybody else keeps the video", () => {
  const tags = (ua) => twitterTags(ua, "This is Echo", "https://echoclip.link/s/ab12cd34.jpg", "https://echoclip.link/s/ab12cd34.mp4", 1920, 1080);
  const x = tags("Twitterbot/1.0");
  assert.match(x, /twitter:card" content="summary_large_image"/);
  assert.match(x, /twitter:image" content="https:\/\/echoclip\.link\/s\/ab12cd34\.jpg"/);
  assert.ok(!x.includes("twitter:player"));
  for (const ua of ["Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)", "TelegramBot (like TwitterBot)", null]) {
    assert.match(tags(ua), /twitter:card" content="player"/);
    assert.match(tags(ua), /twitter:player" content="https:\/\/echoclip\.link\/s\/ab12cd34\.mp4"/);
  }
});
