// The update check's count key: the install number when it's sent and the network hasn't brought too many new ones
// today, else the IP; the number is only kept scrambled.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { DatabaseSync } from "node:sqlite";
import { pcKeyOf, PC_NUMBERS_PER_DAY } from "../src/pcnum.js";

function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE uv (day TEXT, h TEXT, PRIMARY KEY (day, h))");
  const stmt = (sql, args = []) => ({
    bind: (...a) => stmt(sql, a),
    first: async () => db.prepare(sql).get(...args) ?? null,
    run: async () => { const r = db.prepare(sql).run(...args); return { meta: { changes: Number(r.changes) } }; },
  });
  return { raw: db, prepare: (sql) => stmt(sql) };
}
function setup() {
  const env = { DB: d1(), ADMIN_KEY: "k" }, hits = {};
  const h = {
    migrate: async () => { }, ipOf: (r) => r.ip, netOf: (r) => r.ip, utcDay: () => "2026-12-10",
    sha256: async (s) => createHash("sha256").update(s).digest("hex"),
    allow: async (_e, key, max) => (hits[key] = (hits[key] || 0) + 1) <= max,
  };
  const req = (ip, num) => ({ ip, headers: new Map(num ? [["x-echo-pc", num]] : []) });
  return { env, h, req };
}
const num = (i) => i.toString(16).padStart(32, "0");

test("the number is the key, the same on a new IP", async () => {
  const { env, h, req } = setup();
  assert.equal(await pcKeyOf(req("203.0.113.7", num(1)), env, h), "n:" + num(1));
  assert.equal(await pcKeyOf(req("198.51.100.9", num(1)), env, h), "n:" + num(1));
});

test("no number or a bad one = the IP, like older Echo", async () => {
  const { env, h, req } = setup();
  assert.equal(await pcKeyOf(req("203.0.113.7"), env, h), "203.0.113.7");
  assert.equal(await pcKeyOf(req("203.0.113.7", "NOT-A-NUMBER"), env, h), "203.0.113.7");
  assert.equal(await pcKeyOf(req("203.0.113.7", num(1).toUpperCase() + "0"), env, h), "203.0.113.7");
});

test("one network brings at most PC_NUMBERS_PER_DAY new numbers a day; the ones it brought keep counting", async () => {
  const { env, h, req } = setup();
  for (let i = 0; i < PC_NUMBERS_PER_DAY; i++) assert.equal(await pcKeyOf(req("203.0.113.7", num(i)), env, h), "n:" + num(i));
  assert.equal(await pcKeyOf(req("203.0.113.7", num(999)), env, h), "203.0.113.7", "one too many: the IP");
  assert.equal(await pcKeyOf(req("203.0.113.7", num(3)), env, h), "n:" + num(3), "a number it already brought today");
});

test("the number is never stored as it is", async () => {
  const { env, h, req } = setup();
  await pcKeyOf(req("203.0.113.7", num(42)), env, h);
  const all = JSON.stringify(env.DB.raw.prepare("SELECT * FROM uv").all());
  assert.ok(!all.includes(num(42)) && !all.includes("203.0.113.7"));
});
