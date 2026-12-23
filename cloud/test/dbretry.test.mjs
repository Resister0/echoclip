// A read that failed for a moment is asked again; a write, an overloaded database and any other error aren't.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { d1, shaky } from "./testsite.mjs";
import { dbKey, onlyReads, shortLived, sturdy } from "../src/dbretry.js";
import { together } from "../src/together.js";
import { watched } from "../src/watch.js";

const made = () => {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE t (id INTEGER PRIMARY KEY, a TEXT); INSERT INTO t (a) VALUES ('x'), ('y')");
  const DB = shaky(d1(db));
  return { db, DB, env: sturdy({ DB, other: 1 }) };
};
const LOST = "D1_ERROR: Network connection lost.";

test("only a question that changes nothing counts as a read", () => {
  for (const q of ["SELECT 1", "  select * from t;", "-- why\nSELECT 1", "/* a */ SELECT 1", "WITH a AS (SELECT 1) SELECT * FROM a", "EXPLAIN SELECT 1"]) assert.equal(onlyReads(q), true, q);
  for (const q of ["INSERT INTO t VALUES (1)", "UPDATE t SET a = 1", "DELETE FROM t", "WITH a AS (SELECT 1) DELETE FROM t", "SELECT 1; DELETE FROM t", "PRAGMA table_info(t)", "", null]) assert.equal(onlyReads(q), false, String(q));
});

test("the errors that are over in a moment, and the ones that aren't", () => {
  for (const m of [LOST, "D1_ERROR: internal error; reference = abc", "Cannot resolve D1 DB due to transient issue on remote node", "Replica disconnected", "D1 DB reset because its code was updated", "D1 DB storage caused object to be reset"]) assert.equal(shortLived(new Error(m)), true, m);
  for (const m of ["D1 DB is overloaded. Requests queued for too long", "D1 DB storage operation exceeded timeout which caused object to be reset", "no such column: x", "UNIQUE constraint failed: t.a"]) assert.equal(shortLived(new Error(m)), false, m);
  assert.equal(shortLived(new Error("D1_ERROR", { cause: new Error("Network connection lost") })), true);
});

test("a read gets three more tries, in every way it can be asked", async () => {
  const { DB, env } = made();
  DB.shake(/SELECT/, LOST, 3);
  assert.equal(await env.DB.prepare("SELECT a FROM t WHERE id = ?").bind(2).first("a"), "y");
  DB.shake(/SELECT/, LOST, 1);
  assert.equal((await env.DB.prepare("SELECT a FROM t").all()).results.length, 2);
  DB.shake(/SELECT/, LOST, 1);
  const r = await env.DB.batch([env.DB.prepare("SELECT a FROM t WHERE id = 1"), env.DB.prepare("SELECT a FROM t WHERE id = ?").bind(2)]);
  assert.deepEqual(r.map((x) => x.results[0].a), ["x", "y"]);
  DB.shake(/SELECT/, LOST, 4);
  await assert.rejects(env.DB.prepare("SELECT a FROM t").all(), /connection lost/, "after the fourth time the error comes through");
});

test("a write runs once, also inside a batch with reads, and other errors come through at once", async () => {
  const { db, DB, env } = made();
  DB.shake(/INSERT/, LOST, 1);
  await assert.rejects(env.DB.prepare("INSERT INTO t (a) VALUES (?)").bind("z").run(), /connection lost/);
  DB.shake(/SELECT/, LOST, 1);
  await assert.rejects(env.DB.batch([env.DB.prepare("SELECT 1"), env.DB.prepare("INSERT INTO t (a) VALUES ('z')")]), /connection lost/);
  assert.equal(db.prepare("SELECT COUNT(*) AS n FROM t").get().n, 2);
  DB.calm();
  DB.shake(/SELECT/, "D1 DB is overloaded. Too many requests queued.");
  await assert.rejects(env.DB.prepare("SELECT 1").all(), /overloaded/);
  assert.equal(DB.asked.length, 1);
});

test("the rest of env stays, one database keeps one wrapper, and what is kept per database is found through all of them", async () => {
  const { DB, env } = made();
  assert.equal(env.other, 1);
  assert.equal(sturdy(env), env, "never wrapped twice");
  assert.equal(sturdy({ DB }).DB, env.DB);
  assert.equal(sturdy(undefined), undefined);
  assert.deepEqual(sturdy({ a: 1 }), { a: 1 });
  for (const e of [{ DB }, env, together(env), together({ DB })]) assert.equal(dbKey(e), DB);
  DB.shake(/SELECT/, LOST, 1);
  const t = together(env);
  const [a, b] = await Promise.all([t.DB.prepare("SELECT a FROM t WHERE id = 1").first(), t.DB.prepare("SELECT a FROM t WHERE id = 2").first()]);
  assert.deepEqual([a.a, b.a], ["x", "y"]);
  assert.equal(DB.asked.length, 3, "one trip failed (it stops at its first question), one with both");
});

test("every request and the daily run get that database", async () => {
  const { DB } = made(), seen = [];
  const w = watched({ fetch: async (_r, e) => { seen.push(e.DB); return new Response(""); }, scheduled: async (_e, e) => { seen.push(e.DB); } }, async () => {}, () => new Response(""));
  await w.fetch(new Request("https://x/"), { DB }, null);
  await w.scheduled({}, { DB }, null);
  assert.equal(seen[0], seen[1]);
  assert.notEqual(seen[0], DB);
});

test("a count that failed is tried once more, and says so in the log", async () => {
  let n = 0, waits = null;
  const said = [], log = console.log;
  console.log = (...a) => said.push(a.join(" "));
  try {
    const w = watched({ fetch: async () => new Response("", { status: 500 }) }, async () => { if (!n++) throw new Error("no database"); }, () => null, 1);
    await w.fetch(new Request("https://x/s/abc"), {}, { waitUntil: (p) => { waits = p; } });
    await waits;
  } finally { console.log = log; }
  assert.equal(n, 2);
  assert.match(said.join("\n"), /error not counted: err:GET \/s.* no database/);
});
