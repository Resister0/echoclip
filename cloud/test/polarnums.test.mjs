// What the Money page gets from Polar: which months, who counts as one failed payment, the disputes and the night's words about them.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { readFileSync } from "node:fs";
import { failures, disputeSums, polarNumbers, disputesNight, REASONS } from "../src/polarnums.js";

const NOW = Date.UTC(2027, 1, 10, 12) / 1000, DAY = 86400, iso = (s) => new Date(s * 1000).toISOString();
function site() {
  const d = new DatabaseSync(":memory:"), st = (sql) => { const s = d.prepare(sql); let a = []; const q = { bind: (...x) => { a = x; return q; }, run: async () => ({ meta: { changes: Number(s.run(...a).changes) } }), all: async () => ({ results: s.all(...a) }), first: async () => s.get(...a) || null }; return q; };
  d.exec("CREATE TABLE supporters (id TEXT, cents INTEGER, currency TEXT, at INTEGER, gone INTEGER, tax INTEGER, fee INTEGER)");
  return { d, env: { POLAR_TOKEN: "t", DB: { prepare: st, batch: async (l) => { for (const q of l) await q.run(); } } } };
}
const pay = (o) => ({ id: "p", status: "failed", trigger: "purchase", decline_reason: "insufficient_funds", created_at: iso(NOW - DAY), ...o });
const dis = (o) => ({ id: "d1", status: "needs_response", amount: 199, tax_amount: 50, currency: "eur", reason: "fraudulent", evidence_due_by: iso(NOW + 9 * DAY), created_at: iso(NOW - DAY), ...o });

test("failed payments: three tries are one person, and one that worked in the end says so", () => {
  const l = failures([
    pay({ id: "1", checkout_id: "a", decline_reason: "incorrect_cvc", created_at: iso(NOW - DAY - 60) }), pay({ id: "2", checkout_id: "a" }), pay({ id: "3", checkout_id: "a", status: "succeeded", created_at: iso(NOW - DAY + 60) }),
    pay({ id: "4", checkout_id: "b" }), pay({ id: "5", order_id: "r", trigger: "subscription_cycle", decline_reason: null }), pay({ id: "6", order_id: "r", trigger: "retry_dunning", decline_reason: "expired_card", created_at: iso(NOW - 60) }),
    pay({ id: "7", checkout_id: "c", status: "succeeded" }), pay({ id: "8", checkout_id: "d", created_at: iso(NOW - 31 * DAY) }), pay({ id: "9", checkout_id: "e", status: "pending" }),
  ], NOW);
  assert.deepEqual(l, [{ why: "insufficient_funds", renew: false, n: 2, saved: 1 }, { why: "expired_card", renew: true, n: 1, saved: 0 }]);
});

test("disputes: the running ones, the next to answer first, with the VAT; the others only counted", () => {
  const s = disputeSums([dis({ id: "later" }), dis({ id: "looked at", status: "under_review", evidence_due_by: null }), dis({ id: "first", evidence_due_by: iso(NOW + DAY) }), dis({ status: "won" }), dis({ status: "lost" }), dis({ status: "prevented" })]);
  assert.deepEqual(s.open.map((x) => x.id), ["first", "later", "looked at"]); assert.equal(s.open[0].cents, 249); assert.equal(s.open[0].cur, "EUR");
  assert.deepEqual([s.won, s.lost, s.prevented], [1, 1, 1]); assert.ok(!JSON.stringify(s).includes("customer"));
});

test("each part comes on its own, never holds the page up, and says which right is missing", async () => {
  const { d, env } = site(), asked = [], jobs = [], ctx = { waitUntil: (p) => jobs.push(p) };
  d.exec(`INSERT INTO supporters VALUES ('1', 199, 'eur', ${Date.UTC(2026, 11, 5) / 1000}, 0, 50, 66), ('2', 199, 'eur', ${Date.UTC(2026, 11, 9) / 1000}, 0, -1, -1), ('3', 900, 'eur', ${Date.UTC(2026, 11, 9) / 1000}, 1, 0, 60), ('4', 0, 'eur', ${Date.UTC(2027, 0, 9) / 1000}, 0, 0, -1)`);
  const polar = async (_e, m, p) => {
    asked.push(p); assert.equal(m, "GET");
    if (p.startsWith("/v1/metrics/")) return { periods: [{ timestamp: "2026-12-01T00:00:00Z", checkouts: 9, succeeded_checkouts: 2, new_subscriptions: 2 }, { timestamp: "2027-01-01T00:00:00Z", checkouts: 4, canceled_subscriptions: 2, canceled_subscriptions_unused: 2, canceled_subscriptions_other: 0 }] };
    if (p.startsWith("/v1/payments/")) return { items: [pay({ checkout_id: "a" })], pagination: { max_page: 1 } };
    throw new Error("polar 403");
  };
  assert.equal(await polarNumbers({ DB: env.DB }, ctx, polar, NOW), null, "no token");
  const first = await polarNumbers(env, ctx, polar, NOW);
  assert.deepEqual([first.months, first.failed, first.disputes].map((x) => x.state), ["loading", "loading", "loading"]);
  // a refund and a 100 % code leave nothing out of nowhere; an unknown fee is worked out: 248.75 * 6.5 % + 50
  assert.deepEqual(first.income.map((r) => ({ ...r })), [{ m: "2026-12", cur: "EUR", n: 2, guess: 1, left: 199 - 66 + Math.round(199 - 66.17) }]);
  await Promise.all(jobs);
  const r = await polarNumbers(env, ctx, polar, NOW + 60);
  assert.deepEqual(r.months.v, { list: [{ m: "2026-12", opened: 9, paid: 2, fresh: 2, renewed: 0, cancelled: 0 }, { m: "2027-01", opened: 4, paid: 0, fresh: 0, renewed: 0, cancelled: 2 }], why: { unused: 2 } });
  assert.deepEqual(r.failed.v, [{ why: "insufficient_funds", renew: false, n: 1, saved: 0 }]);
  assert.deepEqual(r.disputes, { state: "error", why: "the token has no disputes:read" });
  const q = new URLSearchParams(asked.find((p) => p.startsWith("/v1/metrics/")).split("?")[1]);
  assert.deepEqual([q.get("start_date"), q.get("end_date"), q.get("interval"), q.getAll("metrics").length], ["2026-11-01", "2027-02-10", "month", 5 + REASONS.length]);
  assert.equal(asked.length, 3, "asked once an hour");
});

test("payments are read back 30 days and no further", async () => {
  const { env } = site(); let pages = 0;
  const polar = async (_e, _m, p) => { if (!p.startsWith("/v1/payments/")) throw new Error("polar 500"); pages++; return { items: [pay({ id: `x${pages}`, checkout_id: `c${pages}`, created_at: iso(NOW - pages * 12 * DAY) })], pagination: { max_page: 99 } }; };
  assert.equal((await polarNumbers(env, null, polar, NOW)).failed.v[0].n, 2); assert.equal(pages, 3);
});

test("the night tells about a dispute once, and again before the last day", async () => {
  const { env } = site(), list = (...items) => async () => ({ items });
  assert.equal(await disputesNight(env, list(), NOW), null);
  assert.match((await disputesNight(env, list(dis(), dis({ id: "d2", status: "under_review" })), NOW)).more, /^somebody disputes a payment of 2\.49 EUR, answer by 2027-02-19\. Polar > Sales > Disputes$/);
  assert.equal(await disputesNight(env, list(dis()), NOW + DAY), null);
  assert.match((await disputesNight(env, list(dis()), NOW + 7 * DAY)).more, /still waits, answer by 2027-02-19/); assert.equal(await disputesNight(env, list(dis()), NOW + 8 * DAY), null);
  const again = dis({ evidence_due_by: iso(NOW + 40 * DAY) });   // the bank looked at it and asks a second time
  assert.match((await disputesNight(env, list(again), NOW + 30 * DAY)).more, /answer by 2027-03-22/); assert.match((await disputesNight(env, list(again), NOW + 38 * DAY)).more, /still waits/);
  assert.match((await disputesNight(site().env, async () => { throw new Error("polar 401"); }, NOW)).more, /isn't accepted any more/);
  const no = async () => { throw new Error("polar 403"); };
  assert.match((await disputesNight(env, no, NOW)).more, /no disputes:read/); assert.equal(await disputesNight(env, no, NOW + 60), null, "once a week");
});

test("the page: no numbers says why, a word it doesn't know stays, and every reason has its words", () => {
  const src = readFileSync(new URL("../site/admin-pages.js", import.meta.url), "utf8"), part = src.slice(src.indexOf("const CANCEL = {"), src.indexOf("function whoPays()"));
  const P = new Function(`const PER_EUR = { EUR: 1, DKK: 7.46 }, esc = (s) => String(s).replace(/</g, "&lt;"), money = (v, c) => v.toFixed(2) + " " + c, none = (n, t) => "NONE " + t, span_ = (s) => s + " s", day = (t) => "DAY" + t, badge = (c, t) => t; ${part}; return { planMonths, cancelWhy, failTable, disputeTable, CANCEL };`)();
  for (const r of REASONS) assert.ok(P.CANCEL[r], r);
  const ok = (v, more = {}) => ({ state: "ok", v, age: 60, ...more }), M = (m, o = {}) => ({ m, opened: 0, paid: 0, fresh: 0, renewed: 0, cancelled: 0, ...o });
  const p = { months: ok({ list: [M("2026-11"), M("2026-12", { opened: 9, paid: 2 }), M("2027-01")], why: { unused: 2 } }), failed: ok([{ why: "<new_word>", renew: true, n: 3, saved: 1 }]), disputes: ok({ open: [], won: 0, lost: 0, prevented: 0 }), income: [{ m: "2026-12", cur: "EUR", n: 2, guess: 1, left: 266 }] };
  const t = P.planMonths(p, "EUR"); assert.ok(!t.includes("November") && t.indexOf("January 2027") < t.indexOf("December 2026"), "newest first, from the first month with something"); assert.match(t, /22 %/); assert.match(t, /2\.66 EUR <span class="sub">about/);
  assert.match(P.cancelWhy(p), /Didn't use it<\/td><td class="n">2</); assert.match(P.failTable(p), /&lt;new word>/); assert.equal(P.disputeTable(p), "", "none ever: no section");
  assert.match(P.disputeTable({ ...p, disputes: ok({ open: [{ status: "needs_response", cents: 249, cur: "EUR", why: "fraudulent", due: 5 }], won: 1, lost: 0, prevented: 0 }) }), /1 won.*2\.49 EUR.*they didn't make the payment.*needs an answer.*DAY5/s);
  const no = { state: "error", why: "the token has no metrics:read" }, bad = P.planMonths({ ...p, months: no }, "EUR");
  assert.ok(!/ago/.test(bad + P.failTable({ failed: no }) + P.disputeTable({ disputes: no })), "never had any numbers: no age"); assert.match(P.failTable({ failed: ok([], { why: "polar 500", age: 9 }) }), /from 9 s ago/);
  assert.ok(!/0\.00/.test(P.planMonths({ ...p, income: null }, "EUR")), "payments not read: no zero"); assert.ok(!/Answer in Polar/.test(P.disputeTable({ ...p, disputes: ok({ open: [{ status: "under_review", cents: 1, cur: "EUR", why: "", due: 0 }], won: 0, lost: 0, prevented: 0 }) })));
  assert.match(bad, /tick metrics:read/); assert.match(bad, /December 2026.*–.*2\.66 EUR/s); assert.equal(P.cancelWhy({ ...p, months: no }), "");
  assert.match(P.planMonths({ months: { state: "loading" }, income: [] }, "EUR"), /being asked.*NONE Nothing yet/s); assert.equal(P.planMonths(null, "EUR"), "");
});
