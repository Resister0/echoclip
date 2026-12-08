// Kept copies of slow admin numbers: fresh = as kept, old = kept now + remade in the background, none = made now.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { kept, timed } from "../src/statcache.js";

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

test("timings for the Server-Timing header", async () => {
  const T = [];
  assert.equal(await timed(T, "perf", Promise.resolve(5)), 5);
  assert.match(T[0], /^perf;dur=\d+$/);
});
