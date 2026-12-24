// Kept copies of slow admin numbers: fresh = as kept, old = kept now + remade in the background, none = made now.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { kept, remake, timed } from "../src/statcache.js";

function d1() {
  const db = new DatabaseSync(":memory:");
  const wrap = (sql) => { const st = db.prepare(sql); let a = []; const q = { bind: (...x) => { a = x; return q; }, first: async () => st.get(...a) ?? null, run: async () => st.run(...a), all: async () => ({ results: st.all(...a) }) }; return q; };
  return { prepare: wrap, batch: async (qs) => { for (const q of qs) await q.run(); } };
}

test("made once, then kept; an old copy is served while a new one is made", async () => {
  const env = { DB: d1() };
  let n = 0;
  const compute = async () => ({ n: ++n });
  const jobs = [];
  const ctx = { waitUntil: (p) => jobs.push(p) };
  assert.deepEqual(await kept(env, ctx, "k", 600, compute, { nowS: 1000 }), { v: { n: 1 }, age: 0 });
  assert.deepEqual(await kept(env, ctx, "k", 600, compute, { nowS: 1300 }), { v: { n: 1 }, age: 300 });
  assert.equal(jobs.length, 0);
  // 20 minutes later: the old copy at once, the remake in the background
  assert.deepEqual(await kept(env, ctx, "k", 600, compute, { nowS: 2200 }), { v: { n: 1 }, age: 1200 });
  await Promise.all(jobs);
  assert.deepEqual(await kept(env, ctx, "k", 600, compute, { nowS: 2300 }), { v: { n: 2 }, age: 100 });
  // far too old (a day): made now
  assert.deepEqual(await kept(env, ctx, "k", 600, compute, { nowS: 2300 + 86400 }), { v: { n: 3 }, age: 0 });
});

test("numbers that never make the page wait: a copy from last week at once, the new one after the answer", async () => {
  const env = { DB: d1() }, jobs = [], ctx = { waitUntil: (p) => jobs.push(p) };
  let n = 0;
  const compute = async () => ({ n: ++n }), later = { tooOld: Infinity, after: 30 };
  await kept(env, ctx, "k", 600, compute, { ...later, nowS: 1000 });
  assert.deepEqual(await kept(env, ctx, "k", 600, compute, { ...later, nowS: 1000 + 7 * 86400 }), { v: { n: 1 }, age: 7 * 86400 });
  await new Promise((r) => { setTimeout(r, 5); });
  assert.equal(n, 1, "its queries wait until the answer is out");
  await Promise.all(jobs);
  assert.equal(n, 2);
});

test("timings for the Server-Timing header", async () => {
  const T = [];
  assert.equal(await timed(T, "perf", Promise.resolve(5)), 5);
  assert.match(T[0], /^perf;dur=\d+$/);
});

test("numbers that couldn't be counted don't replace the copy from before", async () => {
  const rows = new Map([["perf", { at: 100, v: '{"pcs":5}' }]]);
  const DB = { batch: async () => [], prepare: (q) => { const st = { a: [], bind: (...a) => { st.a = a; return st; }, first: async () => rows.get(st.a[0]) || null, run: async () => { if (/INSERT/.test(q)) rows.set(st.a[0], { at: st.a[1], v: st.a[2] }); } }; return st; } };
  assert.deepEqual(await remake({ DB }, "perf", async () => null, 900), { pcs: 5 });
  assert.equal(rows.get("perf").at, 100);
  assert.equal(await remake({ DB }, "other", async () => null, 900), null);
  assert.equal(rows.has("other"), false);
  assert.deepEqual(await remake({ DB }, "perf", async () => ({ pcs: 6 }), 900), { pcs: 6 });
  assert.equal(rows.get("perf").at, 900);
});
