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
  assert.ok(!/<em class="place/.test(stage([a, b], false)));
  const three = stage([a, b, c], true);
  for (const p of [1, 2, 3]) assert.ok(three.includes(`<em class="place p${p}"><i>${p}</i></em>`), p);
  // the medal itself is drawn by medal.css, so the page has to load it
  assert.match(readFileSync(new URL("../src/feed.js", import.meta.url), "utf8"), /href="\/medal\.css"/);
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

test("the three best: the week while three people posted in it, else the month, else all time, and never empty", async () => {
  const { testSite } = await import("./testsite.mjs"), { forget } = await import("../src/appcommunity.js"), { weekBest } = await import("../src/frontclips.js");
  const s = await testSite(), t = Math.floor(Date.now() / 1000), day = 86400;
  const ids = s.db.prepare("SELECT s.id FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE s.public = 1 GROUP BY s.user_id LIMIT 3").all().map((r) => r.id);
  assert.equal(ids.length, 3);
  // everything a year old, then the three clips (three people) as old as asked
  const at = (...days) => { s.db.exec(`UPDATE shares SET public_at = ${t - 365 * day}`); ids.forEach((id, i) => s.db.prepare("UPDATE shares SET public_at = ? WHERE id = ?").run(t - days[i] * day, id)); forget(s.env); };
  const both = async () => { const r = await (await s.get("/app/community")).json(), h = await (await s.get("/clips")).text(); return { r, h }; };
  for (const [days, of, says, lately] of [[[1, 2, 3], "week", "Best this week", false], [[1, 2, 20], "month", "Best this month", true], [[1, 2, 200], "all", "Best so far", false]]) {
    at(...days);
    const { r, h } = await both();
    assert.equal(r.best_of, of);
    assert.equal(r.best.length, 3);
    // the Discord bot's clip of the week: the same clips, and none while the page shows older ones
    const week = await weekBest(s.env);
    assert.deepEqual(week.map((c) => c.id), of === "week" ? r.best.map((b) => b.id) : []);
    assert.ok(week.every((c) => c.title && c.name));
    assert.equal(r.ranked, of === "week", "an Echo that only knows the week gives places to the week's clips only");
    assert.ok(h.includes(`<h2 class="cl-of">${says}</h2>`) && h.includes('<em class="place p1">'), says);
    assert.ok(!h.includes(">This week<"));
    assert.equal(Boolean(r.lately), lately);
    // the third one's clip is from 200 days ago: two people are too few for a list of who clips
    const shown = days.every((d) => d <= 90);
    assert.equal(r.who.length, shown ? days.filter((d) => d <= 7).length : 0, "an Echo that only reads `who` still gets the week's people");
    assert.equal(/Clipping (this week|lately)/.test(h), shown);
    assert.equal(h.includes("Clipping lately"), lately);
    assert.ok(r.best.every((b) => !r.fresh.some((f) => f.id === b.id)), "a clip stands on the page once");
  }
});
