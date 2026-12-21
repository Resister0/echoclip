// The Community page: the cards, the first three clips, the week's numbers, and what a new profile starts with.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { CARD_CSS, clipCard, many, pic } from "../src/clipcard.js";
import { stage, tiles, top } from "../src/stage.js";
import { weekSize } from "../src/social.js";
import { BADGE_TIP_CSS, staffBadges } from "../src/badges.js";

const clip = (o = {}) => ({ id: "abc12345", key: "u/1/Echo/Minecraft/my clip.mp4", handle: "mira", pname: "mira", color: "#e0609e", views: 1, likes: 2, comments: 1, dur: 72, thumb: 1, game: "Minecraft", title: "The bridge", ...o });

test("a card escapes what people wrote and has no browser tooltip", () => {
  const h = clipCard(clip({ title: '"><img src=x onerror=1>', pname: "<b>x", game: "A&B" }));
  assert.ok(!h.includes("<img src=x") && !h.includes("<b>x"));
  assert.ok(h.includes("A&amp;B") && h.includes("game=A%26B"));
  assert.ok(!/ title=/.test(h));
});

test("a card says one view, and the big one has the likes and comments too", () => {
  assert.equal(many(1, "view", "views"), "1 view");
  assert.ok(clipCard(clip()).includes("<span>1 view</span>"));
  assert.ok(clipCard(clip(), false, { big: true }).includes("1 view<i> · 2 likes</i><i> · 1 comment</i>"));
});

test("on the person's own page a card names the game, not the person; on a game's board the other way round", () => {
  const own = clipCard(clip(), true), board = clipCard(clip(), "game");
  assert.ok(!own.includes("/u/mira") && own.includes("Minecraft"));
  assert.ok(board.includes("/u/mira") && !board.includes("Minecraft"));
});

test("the picture and the text light up on their own, never together", () => {
  // a rule that reacts to the whole card would light up both
  assert.ok(!/\.cc:hover|\.cc:has\(/.test(CARD_CSS));
  assert.ok(/\.cc__p:hover \.th/.test(CARD_CSS) && /\.cc__n:hover/.test(CARD_CSS));
});

test("what plays under the mouse is the file, not the clip's page (that would count a view)", () => {
  assert.ok(pic(clip()).includes('data-v="/s/abc12345.mp4"'));
});

test("the first clips: places only when there are enough of them, and room for one, two or three", () => {
  const [a, b, c] = ["a", "b", "c"].map((x) => clip({ id: `clip000${x}`, title: x }));
  assert.ok(stage([a], false).includes("/s/clip000a"));
  assert.ok(!/<em class="p/.test(stage([a, b], false)));
  const three = stage([a, b, c], true);
  for (const p of ["p1", "p2", "p3"]) assert.ok(three.includes(`<em class="${p}">`), p);
});

test("the top and the game tiles escape a search and a game's name", () => {
  assert.ok(!top("x", '"><script>').includes("<script>"));
  assert.ok(!tiles([{ game: "<i>x", n: 1 }]).includes("<i>x"));
});

test("the week's numbers count public clips of the last seven days only", async () => {
  const db = new DatabaseSync(":memory:"), t = Math.floor(Date.now() / 1000), day = 86400;
  db.exec("CREATE TABLE shares (id TEXT, user_id TEXT, public INTEGER, public_at INTEGER, hidden INTEGER DEFAULT 0, gate TEXT, kind TEXT DEFAULT 'video', expires INTEGER DEFAULT 0); CREATE TABLE profiles (user_id TEXT, handle TEXT); INSERT INTO profiles VALUES ('1','mira'),('2','jonas')");
  const env = { DB: { prepare: (q) => ({ bind: (...v) => ({ first: async () => db.prepare(q).get(...v) ?? null }) }) } };
  const add = (id, user, at, pub, hidden = 0) => db.prepare("INSERT INTO shares (id, user_id, public, public_at, hidden) VALUES (?, ?, ?, ?, ?)").run(id, user, pub, at, hidden);
  add("a", "1", t - day, 1); add("b", "1", t - 2 * day, 1); add("c", "2", t - 3 * day, 1); add("old", "2", t - 20 * day, 1); add("private", "2", t - day, 0); add("taken down", "2", t - day, 1, 1);
  const r = await weekSize(env);
  assert.equal(r.n, 3); assert.equal(r.people, 2);
});

test("a new profile is in follower lists from the start, and the question only comes on a profile page", () => {
  const server = readFileSync(new URL("../src/index.js", import.meta.url), "utf8"), page = readFileSync(new URL("../site/account.js", import.meta.url), "utf8");
  assert.ok(/INSERT INTO profiles \([^)]*updated, fshow\) VALUES \([^)]*, 1\)/.test(server));
  assert.ok(/m\.fask && m\.handle && who &&/.test(page));
});

test("a comment shows who is talking: one staff badge, the highest, and none for the other badges", async () => {
  const db = new DatabaseSync(":memory:"), env = { DB: { prepare: (q) => ({ all: async () => ({ results: db.prepare(q).all() }) }) } };
  db.exec("CREATE TABLE badges (user_id TEXT, badge TEXT, at INTEGER); INSERT INTO badges VALUES ('a', 'mod', 1), ('a', 'admin', 1), ('a', 'early', 1), ('b', 'team', 1), ('c', 'tester', 1), ('d', 'supporter', 1)");
  const names = async () => Object.fromEntries(Object.entries(await staffBadges(env)).map(([k, v]) => [k, v.name]));
  assert.deepEqual(await names(), { a: "Admin", b: "Echo team" });   // before anybody was put on the team there's no mods table
  db.exec("CREATE TABLE mods (user_id TEXT, level TEXT); INSERT INTO mods VALUES ('a', 'admin'), ('c', 'mod'), ('d', 'helper')");
  assert.deepEqual(await names(), { a: "Admin", b: "Echo team", c: "Moderator" });
});

test("on a phone a badge's card can't make the page wider than the screen", () => {
  assert.match(BADGE_TIP_CSS.split("@media(max-width:600px)")[1], /\.tip\{position:fixed;left:16px;right:16px/);
});
