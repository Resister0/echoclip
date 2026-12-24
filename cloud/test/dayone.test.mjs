// Do new people keep Echo, and do clips save: once per PC, only real Echos with an install number, totals only (dayone.js).
import test from "node:test";
import assert from "node:assert/strict";
import { testSite } from "./testsite.mjs";
import { said, weekLines, weekOf, dayOne } from "../src/dayone.js";
import { ZONES, ZONE_TABLES } from "../src/zonedays.js";

const S = await testSite();
const settle = S.settle;
const check = async (n, q, ip = "203.0.113.1", ua = "Echo/2.0.63", v = "2.0.63") => {
  const r = await S.get(`/update/windows/x86_64/${v}?fl=1${q}`, { headers: { "user-agent": ua, "cf-connecting-ip": ip, ...(n ? { "x-echo-pc": String(n).repeat(32) } : {}) } });
  await settle(); return r;
};
// counted for a while already, like the live database: a zone's first day is read from the UTC table (rowsIn), and between midnight in
// Copenhagen and midnight in New York that is another date
for (const q of ZONE_TABLES) S.db.prepare(q).run();
for (const Z of ZONES) if (Z.s) S.db.prepare(`INSERT INTO stats${Z.s} (day, k, n) VALUES ('2026-12-01', 'visitors', 1)`).run();
const days = async (Z = ZONES[0]) => (await dayOne(S.env, 14, Z)).days[Z.day()] || {};

test("what a check says, and nonsense says nothing", () => {
  const q = (s) => said(new URLSearchParams(s));
  assert.deepEqual(q("first=1&nd=1&boot=1&cs=12,1"), { fresh: true, again: false, boot: "1", ok: 12, bad: 1 });
  assert.deepEqual(q("first=1"), { fresh: false, again: false, boot: "", ok: 0, bad: 0 }, "an older Echo");
  assert.deepEqual(q("boot=yes&cs=9999,-1&again=2"), { fresh: false, again: false, boot: "", ok: 0, bad: 0 });
  assert.equal(q("cs=9999,0").ok, 300);
});

test("each PC once a day, clips added up, in every zone", async () => {
  assert.equal((await check(1, "&first=1&nd=1&boot=1")).status, 200);
  await check(1, "&first=1&nd=1&boot=0&cs=3,0");       // asked again: still one PC, its first word stays
  await check(2, "&again=1&boot=0&cs=5,1"); await check(2, "&again=1", "203.0.113.2");
  for (const Z of ZONES) assert.deepEqual(await days(Z), { new: 1, again: 1, boot1: 1, boot0: 1, ok: 8, bad: 1 }, Z.tz);
});

test("no install number, a browser, a script or a made-up version count nothing", async () => {
  const before = JSON.stringify(await days());
  await check(0, "&first=1&nd=1&boot=1&cs=5,5&again=1");
  await check(3, "&boot=1&cs=5,5", "203.0.113.3", "Mozilla/5.0");
  await check(3, "&boot=1&cs=5,5", "203.0.113.3", "curl/8");
  await check(3, "&boot=1&cs=5,5", "203.0.113.3", "Echo", "9.9.9-zz");
  assert.equal(JSON.stringify(await days()), before);
});

test("one PC can't push the clips up without end", async () => {
  const was = (await days()).ok;
  for (let i = 0; i < 64; i++) await S.get("/update/windows/x86_64/2.0.63?cs=300,0", { headers: { "user-agent": "Echo", "cf-connecting-ip": "203.0.113.9", "x-echo-pc": "4".repeat(32) } });
  await settle();
  assert.equal((await days()).ok - was, 60 * 300);
});

test("the weekly report's lines", async () => {
  assert.deepEqual(weekLines({}), []);
  assert.deepEqual(weekLines({ new: 19, again: 9 }), [], "too few to say anything");
  assert.deepEqual(weekLines({ new: 200, again: 31, ok: 2997, bad: 3 }), ["Saved a clip on a later day: 31 PCs, 200 new ones this week (16 per 100)", "Clips saved well: 2,997 of 3,000 (999 of 1,000)"]);
  const d = ZONES[0].day();
  assert.equal((await weekOf(S.env, d, "9999-12-31")).again, 1);
  assert.deepEqual(await weekOf(S.env, "2020-01-01", "2020-01-08"), {});
});

test("nothing that names a PC is in what was written", () => {
  const all = ["stats", "uv", "limits"].flatMap((t) => S.db.prepare(`SELECT * FROM ${t}`).all()).map((r) => JSON.stringify(r)).join("\n");
  for (const n of [1, 2, 4]) assert.ok(!all.includes(String(n).repeat(32)));
});

test("the admin page gets the numbers", async () => {
  const r = await S.get("/admin/stats", { headers: { "x-admin-key": S.env.ADMIN_KEY, "cf-connecting-ip": "203.0.113.80" } });
  assert.equal(r.status, 200);
  assert.equal((await r.json()).dayone.days[ZONES[0].day()].new, 1);
});

test("a download from the Microsoft Store is a Windows one", async () => {
  const put = S.db.prepare("INSERT OR REPLACE INTO stats (day, k, n) VALUES (date('now'), ?, ?)");
  for (const [k, n] of [["dl:store", 5], ["dl:windows", 3], ["dl:windows-portable", 1], ["dl:linux", 2], ["dl:flatpak", 4]]) put.run(k, n);
  const r = await S.get("/admin/stats?tz=utc", { headers: { "x-admin-key": S.env.ADMIN_KEY, "cf-connecting-ip": "203.0.113.81" } });
  const d = (await r.json()).site.daily.at(-1);
  assert.deepEqual([d.dlw, d.dll, d.downloads], [9, 6, 15]);
});
