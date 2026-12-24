import { test } from "node:test";
import assert from "node:assert/strict";
import { settled, PLAN_BACKFILL } from "../src/planstate.js";

const T = 1_800_000_000, DAY = 86400;
const free = { gift_gb: 0, gift_until: 0, paid_sub: null, paid_gb: 0, paid_until: 0, paid_ends: 0 };
const acc = (x) => ({ ...free, ...x });

test("nothing = free; a given plan alone; a paid plan alone", () => {
  assert.deepEqual(settled(acc({}), T), { gb: 0, plan: "free", polar_sub: null, plan_until: 0, plan_ends: 0 });
  assert.deepEqual(settled(acc({ gift_gb: 500 }), T), { gb: 500, plan: "500 GB", polar_sub: "gift:admin", plan_until: 0, plan_ends: 0 });
  const g = settled(acc({ gift_gb: 250, gift_until: T + 30 * DAY }), T);
  assert.equal(g.plan_until, T + 30 * DAY);
  assert.equal(g.plan_ends, T + 30 * DAY, "a given plan with an end falls back to free then");
  assert.deepEqual(settled(acc({ paid_sub: "sub_1", paid_gb: 1000, paid_until: T + 20 * DAY }), T),
    { gb: 1000, plan: "1 TB", polar_sub: "sub_1", plan_until: T + 20 * DAY, plan_ends: 0 });
});

test("given 500 GB + bought 1 TB = 1 TB on Polar; cancelled = still not falling to free; ended = back to 500 GB", () => {
  const both = acc({ gift_gb: 500, paid_sub: "sub_1", paid_gb: 1000, paid_until: T + 20 * DAY });
  const s = settled(both, T);
  assert.equal(s.plan, "1 TB");
  assert.equal(s.polar_sub, "sub_1", "Manage plan opens their subscription");
  // cancelled: the paid plan stops at the period's end, but the given 500 GB has no end -> never free
  assert.equal(settled({ ...both, paid_ends: T + 20 * DAY }, T).plan_ends, 0);
  // the webhook's "revoked" clears the paid columns -> the given plan is the plan again
  assert.deepEqual(settled({ ...both, paid_sub: null, paid_gb: 0, paid_until: 0 }, T),
    { gb: 500, plan: "500 GB", polar_sub: "gift:admin", plan_until: 0, plan_ends: 0 });
});

test("a smaller paid plan never shrinks a bigger given one, and the paid one shows once the given one ends", () => {
  const both = acc({ gift_gb: 1000, gift_until: T + 10 * DAY, paid_sub: "sub_2", paid_gb: 250, paid_until: T + 30 * DAY });
  const s = settled(both, T);
  assert.equal(s.gb, 1000);
  assert.equal(s.polar_sub, "sub_2", "they pay, so Manage plan still works");
  assert.equal(s.plan_ends, 0, "the paid plan renews: never free");
  const later = settled(both, T + 11 * DAY);
  assert.equal(later.gb, 250, "after the given plan's end the paid 250 GB is left");
});

test("falls back to free only when every plan that's on has an end, on the latest of them", () => {
  const both = acc({ gift_gb: 500, gift_until: T + 10 * DAY, paid_sub: "s", paid_gb: 1000, paid_until: T + 25 * DAY, paid_ends: T + 25 * DAY });
  assert.equal(settled(both, T).plan_ends, T + 25 * DAY);
  assert.equal(settled({ ...both, gift_until: T + 40 * DAY }, T).plan_ends, T + 40 * DAY);
  assert.equal(settled({ ...both, paid_ends: 0 }, T).plan_ends, 0);
});

test("a given plan whose time is up counts as gone even before the daily job clears it", () => {
  assert.equal(settled(acc({ gift_gb: 500, gift_until: T - 1 }), T).gb, 0);
  assert.equal(settled(acc({ gift_gb: 500, gift_until: T - 1, paid_sub: "s", paid_gb: 250 }), T).plan, "250 GB");
});

test("a paid row without a subscription doesn't count", () => {
  assert.equal(settled(acc({ paid_gb: 1000 }), T).gb, 0);
});

test("the copy of older accounts only touches rows that still need it", () => {
  for (const q of PLAN_BACKFILL) assert.match(q, / WHERE .*(gift_gb = 0|plan_ends = 0|paid_sub IS NULL|free_gb = 0)/);
});

// the same statements on a real SQLite: older accounts are copied over, then settle() writes what the account has
import { DatabaseSync } from "node:sqlite";
import { settle } from "../src/planstate.js";
const sqlite = () => {
  const db = new DatabaseSync(":memory:");
  db.exec(`CREATE TABLE users (id TEXT PRIMARY KEY, plan TEXT, quota_bytes INTEGER, used_bytes INTEGER DEFAULT 0, polar_sub TEXT,
    plan_until INTEGER NOT NULL DEFAULT 0, plan_ends INTEGER NOT NULL DEFAULT 0, sub_cents INTEGER NOT NULL DEFAULT -1, sub_currency TEXT,
    over_since INTEGER NOT NULL DEFAULT 0, over_stage INTEGER NOT NULL DEFAULT 0, over_removed INTEGER NOT NULL DEFAULT 0,
    gift_gb INTEGER NOT NULL DEFAULT 0, gift_until INTEGER NOT NULL DEFAULT 0, paid_sub TEXT, paid_gb INTEGER NOT NULL DEFAULT 0,
    paid_until INTEGER NOT NULL DEFAULT 0, paid_ends INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL DEFAULT 1800000000,
    free_gb INTEGER NOT NULL DEFAULT 0, invite_n INTEGER NOT NULL DEFAULT 0, invite_own INTEGER NOT NULL DEFAULT 0)`);
  const prep = (sql) => { const st = db.prepare(sql); let a = []; const q = { bind: (...x) => { a = x; return q; }, first: async () => st.get(...a) ?? null, run: async () => st.run(...a) }; return q; };
  return { db, env: { DB: { prepare: prep } }, get: (id) => db.prepare("SELECT * FROM users WHERE id = ?").get(id) };
};

test("real SQLite: copy of older accounts, then given 500 GB + bought 1 TB + the 1 TB ending = 500 GB again", async () => {
  const { db, env, get } = sqlite(), FREE = 5e9;
  db.prepare("INSERT INTO users (id, plan, quota_bytes, polar_sub, plan_until, sub_cents) VALUES ('g', '500 GB', 500e9, 'gift:admin', 0, 0)").run();
  db.prepare("INSERT INTO users (id, plan, quota_bytes, polar_sub, plan_until, plan_ends, sub_cents) VALUES ('p', '250 GB', 250e9, 'sub_9', ?, ?, 495)").run(T + 9, T + 9);
  for (const q of PLAN_BACKFILL) db.prepare(q).run();
  for (const q of PLAN_BACKFILL) db.prepare(q).run();   // twice changes nothing
  assert.equal(get("g").gift_gb, 500);
  assert.equal(get("p").paid_sub, "sub_9"); assert.equal(get("p").paid_gb, 250); assert.equal(get("p").paid_ends, T + 9);
  // the webhook's write for a bought 1 TB, then settle
  db.prepare("UPDATE users SET paid_sub = 'sub_1', paid_gb = 1000, paid_until = ?, paid_ends = 0, sub_cents = 1900, sub_currency = 'EUR' WHERE id = 'g'").run(T + 30 * DAY);
  await settle(env, "g", FREE, T);
  let u = get("g");
  assert.equal(u.plan, "1 TB"); assert.equal(u.quota_bytes, 1000e9); assert.equal(u.polar_sub, "sub_1"); assert.equal(u.sub_cents, 1900);
  // "revoked": the paid columns cleared, settle -> the given plan again, paying 0
  db.prepare("UPDATE users SET paid_sub = NULL, paid_gb = 0, paid_until = 0, paid_ends = 0, sub_cents = -1, sub_currency = NULL WHERE id = 'g'").run();
  await settle(env, "g", FREE, T + 31 * DAY);
  u = get("g");
  assert.equal(u.plan, "500 GB"); assert.equal(u.quota_bytes, 500e9); assert.equal(u.polar_sub, "gift:admin"); assert.equal(u.sub_cents, 0);
  // the given plan taken away too -> free, money "not known". The over-warning goes with every other size since 24 Dec 2026: running plans are
  // warned too now, and somebody who was warned about 500 GB gets the full 30 days for 5 GB (it was left alone before)
  db.prepare("UPDATE users SET gift_gb = 0, over_since = 7 WHERE id = 'g'").run();
  await settle(env, "g", FREE, T + 32 * DAY);
  u = get("g");
  assert.equal(u.plan, "free"); assert.equal(u.quota_bytes, FREE); assert.equal(u.polar_sub, null); assert.equal(u.sub_cents, -1); assert.equal(u.over_since, 0);
  // the same size keeps the warning, a bigger plan clears it
  db.prepare("UPDATE users SET over_since = 7 WHERE id = 'g'").run();
  await settle(env, "g", FREE, T + 32 * DAY);
  assert.equal(get("g").over_since, 7);
  db.prepare("UPDATE users SET gift_gb = 250 WHERE id = 'g'").run();
  await settle(env, "g", FREE, T + 33 * DAY);
  assert.equal(get("g").over_since, 0);
});
