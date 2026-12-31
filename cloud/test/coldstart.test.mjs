// A fresh copy of the server while the database is gone for a moment (24 Dec 2026): everybody who waited for its table check got an error, on
// every page. The whole server runs here, with a version id like the real one, and one trip to the database fails after the other.
import test from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { existsSync, readFileSync } from "node:fs";
import { d1, testSite } from "./testsite.mjs";

const LOST = "D1_ERROR: Network connection lost.", PATHS = ["/me", "/games", "/app/community", "/update/linux/x86_64/2.0.62", "/clips", "/u/nobody"];
let copy = 0;
/// each question = one trip; bad(n, sql) says what goes wrong with the n-th: "" = nothing, "before" / "after" the database did it
function counted(db, bad) {
  let n = 0;
  const go = async (sql, run) => { const w = bad(++n, sql); if (w === "before") throw new Error(LOST); const r = await run(); if (w === "after") throw new Error(LOST); return r; };
  const st = (sql, s) => ({ sql, s, bind: (...a) => st(sql, s.bind(...a)), first: (c) => go(sql, () => s.first(c)), all: () => go(sql, () => s.all()), run: () => go(sql, () => s.run()) });
  return { prepare: (sql) => st(sql, db.prepare(sql)), exec: (q) => db.exec(q), batch: (l) => go(l.map((x) => x.sql).join(";"), () => db.batch(l.map((x) => x.s))), trips: () => n };
}
async function fresh(bad, db = new DatabaseSync(":memory:")) {
  const sql = new URL("../schema.sql", import.meta.url);
  if (existsSync(sql)) db.exec(readFileSync(sql, "utf8"));
  const { default: worker } = await import(`../src/index.js?copy=${++copy}`), late = new Set(), DB = counted(d1(db), bad);
  const none = { get: async () => null, put: async () => { }, delete: async () => { }, head: async () => null, list: async () => ({ objects: [] }) };
  const env = { DB, BUCKET: none, ASSETS: { fetch: async () => new Response("", { status: 404 }) }, ADMIN_KEY: "k".repeat(32), CF_VERSION_METADATA: { id: "v1" } };
  const ctx = { waitUntil: (p) => { const x = Promise.resolve(p).catch(() => { }).finally(() => late.delete(x)); late.add(x); } };
  const get = (p) => worker.fetch(new Request(`https://echoclip.link${p}`, { headers: { "user-agent": "node" } }), env, ctx);
  return { get, DB, db, settle: async () => { while (late.size) await Promise.all(late); } };
}
const crowd = async (s) => (await Promise.all([...PATHS, ...PATHS].map((p) => s.get(p)))).filter((r) => r.status >= 500).length;
const quiet = async (f) => { const log = console.log; console.log = () => { }; try { return await f(); } finally { console.log = log; } };

test("one lost trip anywhere in the setup is nobody's error, also when only the answer got lost", () => quiet(async () => {
  let last = 0;
  // the setup's own trips: everything until its row is written
  const plain = await fresh((n, sql) => { if (/schema_done WHERE at/.test(sql)) last = n; return ""; });
  await plain.get("/games"); await plain.settle();
  assert.ok(last > 15, `the setup is there: ${last} trips`);
  const runs = Array.from({ length: last }, (_, i) => i + 1).flatMap((k) => ["before", "after"].map((how) => async () => {
    let done = false; const s = await fresh((n) => (n === k && !done ? ((done = true), how) : "")), failed = await crowd(s); await s.settle();
    return failed ? `trip ${k} ${how}: ${failed} of 12` : "";
  }));
  const out = []; while (runs.length) out.push(...await Promise.all(runs.splice(0, 12).map((f) => f())));
  assert.deepEqual(out.filter(Boolean), []);
}));

test("a database that doesn't answer isn't a missing table: the setup doesn't start", () => quiet(async () => {
  const db = new DatabaseSync(":memory:"), first = await fresh(() => "", db); await first.get("/games"); await first.settle();
  let fails = 5; const seen = [];
  const s = await fresh((_n, sql) => { seen.push(sql); return /FROM schema_done/.test(sql) && fails-- > 0 ? "before" : ""; }, db);
  assert.ok((await s.get("/games")).status < 500); await s.settle();
  assert.deepEqual(seen.filter((q) => /PRAGMA|CREATE TABLE/.test(q)), []);
}));

// 30 Dec 2026: the visitor who starts the setup may leave (a refresh). Then the server drops what they were waiting for, unless it was told to go on
test("sonela.app's and the bot's calls keep the setup going when the caller leaves, like every page here", async () => {
  const s = await testSite(), { HubStats } = await import("../src/index.js"), kept = [];
  assert.equal(await new HubStats({ waitUntil: (p) => kept.push(p) }, s.env).isAdmin("adm_" + "0".repeat(64)), false);
  assert.equal(kept.length, 1);
  assert.doesNotMatch(readFileSync(new URL("../src/index.js", import.meta.url), "utf8"), /migrate\(this\.env\)/);
});
