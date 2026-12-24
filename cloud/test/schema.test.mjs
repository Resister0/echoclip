// Table setup once per Worker version, the database check behind /health/db, and the daily tidy.
import { test } from "node:test";
import assert from "node:assert/strict";
import { onceThisVersion, dbCheck, dailyTidy } from "../src/schema.js";

// a database that knows which versions finished the setup, and logs every statement
function fakeDb() {
  const done = new Set();
  const log = [];
  const stmt = (sql) => ({
    sql, args: [],
    bind(...a) { this.args = a; return this; },
    async first() { log.push(sql); return sql.startsWith("SELECT 1 AS x FROM schema_done") && done.has(this.args[0]) ? { x: 1 } : null; },
    async run() { log.push(sql); },
  });
  return {
    done, log,
    prepare: stmt,
    async batch(list) { for (const s of list) { log.push(s.sql); if (s.sql.startsWith("INSERT OR IGNORE INTO schema_done")) done.add(s.args[0]); } },
  };
}

test("the setup runs once per version, and again after a new deploy", async () => {
  const DB = fakeDb();
  let runs = 0;
  const setUp = async () => { runs++; };
  await onceThisVersion({ DB, CF_VERSION_METADATA: { id: "v1" } }, setUp, 1000);
  await onceThisVersion({ DB, CF_VERSION_METADATA: { id: "v1" } }, setUp, 1001);
  assert.equal(runs, 1);
  await onceThisVersion({ DB, CF_VERSION_METADATA: { id: "v2" } }, setUp, 2000);
  assert.equal(runs, 2);
});

test("a setup that fails isn't written down, so the next copy tries again", async () => {
  const DB = fakeDb();
  await assert.rejects(onceThisVersion({ DB, CF_VERSION_METADATA: { id: "v1" } }, async () => { throw new Error("D1 busy"); }));
  let runs = 0;
  await onceThisVersion({ DB, CF_VERSION_METADATA: { id: "v1" } }, async () => { runs++; });
  assert.equal(runs, 1);
});

test("no version id (tests, wrangler dev): the setup runs every time, as before", async () => {
  let runs = 0;
  await onceThisVersion({ DB: fakeDb() }, async () => { runs++; });
  await onceThisVersion({ DB: fakeDb() }, async () => { runs++; });
  assert.equal(runs, 2);
});

test("the database check: answer, error, no answer", async () => {
  assert.equal((await dbCheck(async () => {}, 1000)).ok, true);
  assert.deepEqual(await dbCheck(async () => { throw new Error("D1_ERROR: overloaded"); }, 1000), { ok: false, why: "database: D1_ERROR: overloaded" });
  assert.deepEqual(await dbCheck(() => new Promise(() => {}), 20), { ok: false, why: "database: no answer in 0.02 s" });
});

test("the daily tidy deletes by the privacy page's times", async () => {
  const DB = fakeDb();
  const calls = [];
  DB.batch = async (list) => { for (const s of list) calls.push([s.sql, s.args]); };
  await dailyTidy({ DB }, Date.UTC(2026, 11, 18) / 1000);
  assert.deepEqual(calls.map((c) => c[1][0]), ["2026-06-21", Date.UTC(2026, 11, 17) / 1000, "2026-09-19", Date.UTC(2026, 11, 17) / 1000, Date.UTC(2026, 5, 21) / 1000]);
  assert.match(calls[3][0], /FROM codes WHERE expires/);
  assert.match(calls[4][0], /FROM sessions WHERE last_seen/);
  assert.match(calls[0][0], /FROM perf/);
  assert.match(calls[2][0], /FROM encfail/);
});
