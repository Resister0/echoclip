// Days in three time zones: a count lands in the UTC tables and in each zone's copy under that zone's date, a visitor
// counts once per zone day, and reading a zone falls back to the UTC rows for days before the zone counting started.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { ZONES, zoneOf, bumpIn, unbumpIn, firstIn, rowsIn, zoneFirst, cleanupZones, bumpSlot } from "../src/zonedays.js";

function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE stats (day TEXT NOT NULL, k TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, k))");
  db.exec("CREATE TABLE uv (day TEXT NOT NULL, h TEXT NOT NULL, PRIMARY KEY (day, h))");
  db.exec("CREATE TABLE upc (day TEXT NOT NULL, h TEXT NOT NULL, os TEXT NOT NULL, ver TEXT NOT NULL, cc TEXT, ch TEXT, PRIMARY KEY (day, h))");
  const stmt = (sql, args = []) => ({
    bind: (...a) => stmt(sql, a),
    first: async () => db.prepare(sql).get(...args) ?? null,
    all: async () => ({ results: db.prepare(sql).all(...args) }),
    run: async () => db.prepare(sql).run(...args),
  });
  return { prepare: (sql) => stmt(sql), batch: async (list) => { for (const s of list) await s.run(); return []; }, raw: db };
}
const at = (iso, f) => { const real = Date.now; Date.now = () => Date.parse(iso); return Promise.resolve(f()).finally(() => { Date.now = real; }); };
const n = (env, t, day, k) => (env.DB.raw.prepare(`SELECT n FROM ${t} WHERE day = ? AND k = ?`).get(day, k) || {}).n || 0;

test("zone dates", () => {
  const t = Date.parse("2026-12-04T04:30:00Z") / 1000; // 05:30 in Denmark, 23:30 the evening before in New York
  assert.equal(zoneOf("").day(t), "2026-12-04");
  assert.equal(zoneOf("cph").day(t), "2026-12-04");
  assert.equal(zoneOf("ny").day(t), "2026-12-03");
  assert.equal(zoneOf("nonsense").z, "");
  // summer time
  assert.equal(zoneOf("ny").day(Date.parse("2026-07-01T03:59:00Z") / 1000), "2026-06-30");
  assert.equal(zoneOf("ny").day(Date.parse("2026-07-01T04:00:00Z") / 1000), "2026-07-01");
});

test("the half hour of a first visit is counted in each zone's own time", async () => {
  const env = { DB: d1() };
  await at("2026-12-04T04:30:00Z", async () => { await bumpIn(env, ZONES, "x"); await bumpSlot(env, "vish", ZONES); await bumpSlot(env, "vish", [ZONES[0]]); await bumpSlot(env, "vish", []); });
  assert.equal(n(env, "stats", "2026-12-04", "vish:9"), 2); // 04:30
  assert.equal(n(env, "stats_cph", "2026-12-04", "vish:11"), 1); // 05:30
  assert.equal(n(env, "stats_ny", "2026-12-03", "vish:47"), 1); // 23:30 the evening before
});

test("a count goes into every zone under its own date", async () => {
  const env = { DB: d1() };
  await at("2026-12-04T04:30:00Z", () => bumpIn(env, ZONES, ["visitors", "look:x"]));
  assert.equal(n(env, "stats", "2026-12-04", "visitors"), 1);
  assert.equal(n(env, "stats_cph", "2026-12-04", "visitors"), 1);
  assert.equal(n(env, "stats_ny", "2026-12-03", "visitors"), 1);
  assert.equal(n(env, "stats_ny", "2026-12-03", "look:x"), 1);
  await at("2026-12-04T04:31:00Z", () => unbumpIn(env, ZONES, "look:x"));
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS c FROM stats_ny WHERE k = 'look:x'").get().c, 0);
});

test("once per zone day: New York starts a new day five hours after UTC", async () => {
  const env = { DB: d1() };
  const code = async (d) => "who|" + d;
  const zs = async (iso) => (await at(iso, () => firstIn(env, code))).map((Z) => Z.z || "utc").sort();
  assert.deepEqual(await zs("2026-12-03T12:00:00Z"), ["cph", "ny", "utc"]);
  assert.deepEqual(await zs("2026-12-03T20:00:00Z"), []); // same day everywhere
  assert.deepEqual(await zs("2026-12-03T23:30:00Z"), ["cph"]); // Denmark is past midnight already
  assert.deepEqual(await zs("2026-12-04T01:00:00Z"), ["utc"]);
  assert.deepEqual(await zs("2026-12-04T05:30:00Z"), ["ny"]);
});

test("reading a zone: UTC rows up to its first day, the zone's own after", async () => {
  const env = { DB: d1() };
  const put = (t, day, k, v) => env.DB.raw.prepare(`INSERT INTO ${t} (day, k, n) VALUES (?, ?, ?)`).run(day, k, v);
  for (const [d, v] of [["2026-12-01", 10], ["2026-12-02", 20], ["2026-12-03", 30]]) put("stats", d, "visitors", v);
  const ny = zoneOf("ny");
  // before the zone counting: all UTC
  assert.deepEqual((await rowsIn(env, ny, "stats", "day, n", "2026-12-01")).map((r) => r.n), [10, 20, 30]);
  assert.equal(await zoneFirst(env, ny), null);
  await at("2026-12-02T12:00:00Z", () => bumpIn(env, [ny], "visitors", 7)); // counting starts mid-day 2 Dec
  await at("2026-12-03T12:00:00Z", () => bumpIn(env, [ny], "visitors", 25));
  assert.equal(await zoneFirst(env, ny), "2026-12-02");
  const rows = await rowsIn(env, ny, "stats", "day, n", "2026-12-01", "AND k = 'visitors'");
  assert.deepEqual(rows.map((r) => [r.day, r.n]), [["2026-12-01", 10], ["2026-12-02", 20], ["2026-12-03", 25]]);
  // UTC never reads a zone copy
  assert.deepEqual((await rowsIn(env, zoneOf(""), "stats", "day, n", "2026-12-03")).map((r) => r.n), [30]);
});

test("old dedup rows go", async () => {
  const env = { DB: d1() };
  await at("2026-12-01T12:00:00Z", () => firstIn(env, async (d) => "x" + d));
  await cleanupZones(env, Date.parse("2026-12-04T12:00:00Z") / 1000);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS c FROM uv_ny").get().c, 0);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS c FROM uv").get().c, 1); // the UTC table is index.js's job
});
