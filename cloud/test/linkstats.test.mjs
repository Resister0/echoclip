// Share links in numbers (linkstats.js): what the admin page's graphs are made of.
import { test } from "node:test";
import assert from "node:assert/strict";
import { linkStats, noteCard, noteLink, noteView } from "../src/linkstats.js";
import { testSite } from "./testsite.mjs";

const T = 1_798_113_600, DAY = 86400;   // 24 Dec 2026, 12:00 UTC
const UTC = { z: "", s: "", tz: "UTC", day: (t) => new Date(t * 1000).toISOString().slice(0, 10) };
const site = await testSite(), { db, env } = site;
const link = (id, days, o = {}) => db.prepare("INSERT INTO shares (id, user_id, key, created, expires, kind, views, discord_at) VALUES (?,?,?,?,0,?,?,?)").run(id, "u2", `u/u2/${id}.mp4`, T - days * DAY, o.kind || "video", o.views || 0, o.at || 0);
const stat = (days, k, n) => db.prepare("INSERT INTO stats (day, k, n) VALUES (?,?,?)").run(UTC.day(T - days * DAY), k, n);
const empty = () => { for (const t of ["shares", "stats"]) db.prepare(`DELETE FROM ${t}`).run(); };

test("30 days, oldest first, with nothing in them", async () => {
  empty();
  const x = await linkStats(env, UTC, T);
  assert.equal(x.days.length, 30);
  assert.deepEqual([x.days[0].day, x.days[29].day], ["2026-11-25", "2026-12-24"]);
  assert.deepEqual([x.made, x.watched, x.known, x.posted], [0, 0, 0, 0]);
});
test("a day has the counted links, or those still there when that's more", async () => {
  empty();
  link("a1", 10); link("a2", 10, { views: 4 }); link("p1", 10, { kind: "image" }); link("old", 40, { views: 9 });
  link("b1", 0, { at: T }); stat(0, "slink:clip", 5); stat(0, "slink:image", 2); stat(0, "sembed:discord", 7); stat(0, "sembed:other", 1); stat(0, "sview", 3); stat(0, "sembed:third", 99);
  const x = await linkStats(env, UTC, T);
  const day = ({ h: _, ...d }) => d;
  assert.deepEqual(day(x.days[19]), { day: "2026-12-14", clip: 2, image: 1, discord: 0, other: 0, views: 0 });
  assert.deepEqual(day(x.days[29]), { day: "2026-12-24", clip: 5, image: 2, discord: 7, other: 1, views: 3 });
  assert.deepEqual([x.made, x.watched], [3, 1], "pictures and older links aren't in it");
});
test("the last 8 days by the half hour: counted ones, or the links still there when that's more", async () => {
  empty();
  link("h1", 0); link("h2", 1); link("h3", 1 / 48);   // 12:00 today, 12:00 yesterday, 11:30 today
  stat(1, "lh:made:3", 4); stat(0, "lh:discord:20", 2); stat(0, "lh:views:47", 1); stat(0, "lh:views:48", 9); stat(0, "lh:nothing:1", 9);
  const { days } = await linkStats(env, UTC, T), slots = (l) => Object.fromEntries(l.map((n, i) => [i, n]).filter(([, n]) => n));
  assert.deepEqual([days[21].h, slots(days[28].h.made), slots(days[29].h.made)], [undefined, { 3: 4 }, { 23: 1, 24: 1 }]);
  assert.deepEqual([slots(days[29].h.discord), slots(days[29].h.views)], [{ 20: 2 }, { 47: 1 }]);
});
test("30 different days in a row, also around a clock change", async () => {
  empty();
  const { zoneOf } = await import("../src/zonedays.js");
  for (const [zone, t] of [["cph", "2027-03-31T22:30:00Z"], ["cph", "2026-11-01T22:30:00Z"], ["ny", "2027-03-20T04:30:00Z"]]) {
    const l = (await linkStats(env, zoneOf(zone), Date.parse(t) / 1000)).days.map((d) => Date.parse(d.day));
    assert.deepEqual([...new Set(l.slice(1).map((d, i) => d - l[i]))], [864e5], `${zone} ${t}`);
  }
});
test("a new link, a preview and a play each count once for the day and once for the half hour", async () => {
  empty(); link("n1", 1);
  const bump = async (_, k) => { db.prepare("INSERT INTO stats (day, k, n) VALUES ('x', ?, 1)").run(k); };
  await noteLink(env, bump, false); await noteView(env, bump); await noteCard(env, bump, "n1", "Discordbot/2.0");
  assert.deepEqual(db.prepare("SELECT k FROM stats ORDER BY k").all().map((r) => r.k.replace(/\d+$/, "N")), ["lh:discord:N", "lh:made:N", "lh:views:N", "sembed:discord", "slink:clip", "sview"]);
});
test("posted in Discord is only said about links made since that is marked", async () => {
  empty();
  link("before", 5); link("before2", 3, { at: T - DAY }); link("one", 0, { at: T }); link("two", 0); link("locked", 0); db.prepare("UPDATE shares SET gate = '{}' WHERE id = 'locked'").run();   // Discord never gets a locked link's card
  const x = await linkStats(env, UTC, T);
  assert.deepEqual([x.made, x.known, x.posted], [5, 2, 1]);
});
test("Discord's first look marks the link once, other apps only count, and trouble stops nothing", async () => {
  empty();
  link("m1", 1);
  const got = [], bump = async (_, k) => { got.push(k); }, at = () => db.prepare("SELECT discord_at AS a FROM shares WHERE id = 'm1'").get().a;
  await noteCard(env, bump, "m1", "WhatsApp/2.0"); assert.equal(at(), 0);
  await noteCard(env, bump, "m1", "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)");
  assert.ok(at() > 0);
  db.prepare("UPDATE shares SET discord_at = 5 WHERE id = 'm1'").run();
  await noteCard(env, bump, "m1", "Discordbot/2.0"); assert.equal(at(), 5);
  assert.deepEqual(got, ["sembed:other", "sembed:discord", "sembed:discord"]);
  await noteCard(env, async () => { throw new Error("no answer"); }, "m1", "Discordbot/2.0");
});
test("the whole way: Discord opens a link, and the admin page's numbers have it", async () => {
  empty();
  const now = Math.floor(Date.now() / 1000);
  db.prepare("INSERT INTO shares (id, user_id, key, created, expires, title) VALUES ('abcd1234', 'u2', 'u/u2/a.mp4', ?, 0, 'x')").run(now);
  await site.get("/s/abcd1234", { headers: { "user-agent": "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)" } });
  const j = await (await site.get("/admin/stats", { headers: { "x-admin-key": env.ADMIN_KEY, "cf-connecting-ip": "203.0.113.90" } })).json();
  assert.equal(j.linkdays.days.length, 30);
  assert.deepEqual([j.linkdays.days[29].clip, j.linkdays.days[29].discord, j.linkdays.made, j.linkdays.posted], [1, 1, 1, 1]);
});
