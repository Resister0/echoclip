// Server fixes from the bug hunt of 15 Dec 2026: S5 comments with many
// attached clips, S10 Polar event order, S12 the Discord role of a deleted account, S13 log cleanup past the first 1000 logs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { commentList } from "../src/social.js";
import { roleGoes } from "../src/discord.js";
import { dropOldLogs } from "../src/logref.js";
import { DatabaseSync } from "node:sqlite";
import { PLAN_COLUMNS, endPaid, putPaid } from "../src/planstate.js";

test("S5: a comment list with 100 attached clips stays under D1's 100 bound values", async () => {
  const comments = Array.from({ length: 120 }, (_, i) => ({ id: `c${i}`, clip: `clip${i}`, text: "x", at: i, user_id: "u", handle: "h" }));
  let most = 0;
  const env = { DB: { prepare: (sql) => ({ bind: (...v) => ({ all: async () => {
    most = Math.max(most, v.length);
    if (v.length > 100) throw new Error("D1_ERROR: too many SQL variables");
    return { results: /FROM comments c/.test(sql) ? comments : [] };
  } }) }) } };
  const list = await commentList(env, "share1", null, "owner");
  assert.equal(list.length, 120);
  assert.ok(most <= 100, `bound ${most} values`);
});

test("S12: deleting or unlinking an account with the Premium role queues the role's removal", () => {
  const env = { DB: { prepare: (sql) => ({ bind: (...v) => ({ sql, v }) }) } };
  const s = roleGoes(env, { discord_id: "55555", discord_prem: 1 });
  assert.match(s.sql, /INSERT OR IGNORE INTO discord_out/);
  assert.deepEqual(s.v, ["55555", 1, 0]);
  assert.deepEqual(roleGoes(env, { discord_id: "55555", discord_prem: 0, discord_tip: 1 }).v, ["55555", 0, 1]);
  assert.equal(roleGoes(env, { discord_id: "55555", discord_prem: 0 }), null);
  assert.equal(roleGoes(env, { discord_id: null, discord_prem: 1 }), null);
});

test("S13: log cleanup looks at every page of logs, not only the first 1000", async () => {
  const t = 100 * 86400, day = (d) => new Date((t - d * 86400) * 1000).toISOString();
  // 2500 logs in key order; the old ones are spread over all three pages
  const all = Array.from({ length: 2500 }, (_, i) => ({ key: `logs/${String(i).padStart(5, "0")}.txt`, uploaded: day(i % 3 === 0 ? 20 : 2) }));
  const gone = new Set();
  const bucket = {
    async list({ limit, cursor }) {
      const from = cursor ? Number(cursor) : 0, objects = all.slice(from, from + limit);
      return { objects, truncated: from + limit < all.length, cursor: String(from + limit) };
    },
    async delete(keys) { keys.forEach((k) => gone.add(k)); },
  };
  const n = await dropOldLogs(bucket, 14, t);
  assert.equal(n, all.filter((_, i) => i % 3 === 0).length);
  assert.ok(gone.has("logs/02499.txt") || gone.has("logs/02496.txt"), "an old log on the last page went");
  assert.ok(!gone.has("logs/00001.txt"), "a new log stays");
});

test("S10: of two Polar events for one account, an older one never wins after a newer one", async () => {
  const db = new DatabaseSync(":memory:");
  db.exec(`CREATE TABLE users (id TEXT PRIMARY KEY, polar_sub TEXT, sub_cents INTEGER, sub_currency TEXT, polar_at INTEGER NOT NULL DEFAULT 0, ${PLAN_COLUMNS.map((c) => c.join(" ")).join(", ")}); INSERT INTO users (id) VALUES ('u')`);
  const env = { DB: { prepare: (sql) => ({ bind: (...v) => ({ first: async () => db.prepare(sql).get(...v) ?? null }) }) } };
  const plan = (gb) => ({ sub: "s", gb, until: 1, ends: 0, due: 0, cents: 495, currency: "EUR" }), has = () => { const u = db.prepare("SELECT paid_sub, paid_gb, polar_at FROM users").get(); return [u.paid_sub, u.paid_gb, u.polar_at]; };
  assert.equal(await putPaid(env, "u", 500, plan(250)), true);
  assert.equal(await endPaid(env, "u", 2000, "other"), false, "the end of another subscription"); assert.deepEqual(has(), ["s", 250, 500]);
  assert.equal(await endPaid(env, "u", 2000, "s"), true, "revoked at 2000");
  assert.equal(await putPaid(env, "u", 1000, plan(250)), false, "a late 'active' from 1000 is skipped"); assert.deepEqual(has(), [null, 0, 2000]);
  assert.equal(await putPaid(env, "u", 2000, plan(500)), true, "the same moment again still goes on");
  assert.equal(await putPaid(env, "u", 0, plan(1000)), true, "an event without a time goes on"); assert.deepEqual(has(), ["s", 1000, 2000]);
});
