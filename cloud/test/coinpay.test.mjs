// Crypto: only NOWPayments' own answer makes a payment count, once, and only for the order and price it was made for. What is
// short or odd waits for the owner. A year of Premium is worked out from the paid rows, next to Polar's and a given plan.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { CLOSED, COIN_COLUMNS, COIN_TABLES, coinMonths, centsOf, coinPlan, coinRoutes, coinSums, coinsDaily, judge } from "../src/coinpay.js";
import { BADGE_TABLES, SUPPORTER_COLUMNS, badgesOf, supporterOf } from "../src/badges.js";
import { PLAN_COLUMNS, settle } from "../src/planstate.js";
import { SWITCH_TABLES } from "../src/switches.js";
import { TIP_TABLES } from "../src/tip.js";
import { payStand } from "./paystand.mjs";

const DAY = 86400, NOW = Math.floor(Date.now() / 1000), FREE = 5e9;
let PAY, env, R, sql, limit, mails, alerts;
function d1() {
  sql = new DatabaseSync(":memory:");
  const P = (q, a = []) => ({ bind: (...b) => P(q, b), first: async () => sql.prepare(q).get(...a) || null, all: async () => ({ results: sql.prepare(q).all(...a) }), run: async () => sql.prepare(q).run(...a) });
  return { prepare: (q) => P(q), batch: async (l) => { for (const s of l) await s.run(); } };
}
const user = (id) => sql.prepare("SELECT * FROM users WHERE id = ?").get(id);
const ID = { tom: "u1", ann: "u2", boss: "u0" };
const PLANS = [["month", 250, 4.95], ["year", 250, 47.95], ["month", 500, 9.95], ["year", 500, 95.95], ["year", 1000, 189]].map(([interval, gb, price]) => ({ interval, gb, price, currency: "eur" }));
const lend = { userFromToken: async (req) => (ID[req.who] ? user(ID[req.who]) : null), isAdminEmail: (_e, m) => m === "u0@example.invalid", adminDenied: async (req) => (req.who === "boss" ? null : { status: 403, j: {} }),
  allow: async () => limit, netOf: () => "net", body: async (req) => req.b || {}, json: (j, status = 200) => ({ status, j }), fail: (error, status = 400) => ({ status, j: { error } }),
  plans: async () => PLANS, freeBytes: () => FREE, log: async () => {} };
const call = (route, who, b, q = "") => R[route]({ who, b }, env, new URL("https://echoclip.link/x" + q));
const rows = () => sql.prepare("SELECT * FROM coinpays ORDER BY at, rowid").all();
const last = () => rows().at(-1);
const notice = (c, more = {}) => call("POST /coin/notice", "", { payment_id: c.payment_id, payment_status: "finished", ...more }, `?o=${String(c.order_id).replace("sonela-", "")}`);
const badge = async (id, b = "tipped") => (await badgesOf(env, { user_id: id, created: Date.UTC(2027, 5, 1) / 1000 }, await supporterOf(env, user(id), ""))).some((x) => x.id === b);
const daily = (t) => coinsDaily(env, FREE, async (to, subject, text) => { mails.push([to, subject, text]); return true; }, t);
const buy = async (who, gb, status, more, interval = "year") => { const r = await call("POST /coin/plan", who, { gb, interval }); assert.equal(r.status, 200, r.j.error); const c = PAY.coin(last().invoice, status, more); await notice(c); return c; };
const near = (a, b, why) => assert.ok(Math.abs(a - b) < 3 * DAY, `${why}: ${a} is not near ${b}`);

beforeEach(() => {
  CLOSED.now = false;
  PAY = payStand(); limit = true; mails = []; alerts = [];
  globalThis.fetch = async (u, i) => (String(u).includes("hook.invalid") ? (alerts.push(JSON.parse(i.body).content), new Response("{}")) : PAY.fetch(u, i));
  env = { DB: d1(), FLAGS: "site_coins,site_coin_plans", NOWPAYMENTS_KEY: "k", ALERT_WEBHOOK: "https://hook.invalid/x" };
  for (const q of [...COIN_TABLES, ...TIP_TABLES, ...BADGE_TABLES, ...SWITCH_TABLES, "CREATE TABLE profiles (user_id TEXT, handle TEXT)", "CREATE TABLE mods (user_id TEXT, level TEXT)",
    `CREATE TABLE users (id TEXT PRIMARY KEY, email TEXT, plan TEXT DEFAULT 'free', quota_bytes INTEGER DEFAULT ${FREE}, polar_sub TEXT, plan_until INTEGER DEFAULT 0, plan_ends INTEGER DEFAULT 0, sub_cents INTEGER DEFAULT -1, sub_currency TEXT, over_since INTEGER DEFAULT 0, over_stage INTEGER DEFAULT 0, over_removed INTEGER DEFAULT 0, ${PLAN_COLUMNS.map((c) => c.join(" ")).join(", ")})`,
    ...COIN_COLUMNS.map(([c, t]) => `ALTER TABLE coinpays ADD COLUMN ${c} ${t}`), ...SUPPORTER_COLUMNS.map(([c, t]) => `ALTER TABLE supporters ADD COLUMN ${c} ${t}`)]) sql.exec(q);
  for (const id of ["u0", "u1", "u2"]) sql.exec(`INSERT INTO users (id, email) VALUES ('${id}', '${id}@example.invalid')`);
  sql.exec("INSERT INTO profiles VALUES ('u1', 'tom')");
  R = coinRoutes(lend);
});

test("amounts", () => {
  assert.deepEqual(["5", "5,50", 500, " 7.25 "].map(centsOf), [500, 550, 50000, 725]);
  for (const x of ["", "4.99", 500.01, -5, "abc", null, Infinity, "1e9", {}]) assert.equal(centsOf(x), 0, String(x));
});

test("a tip: their page, the notice, the badge, and the second notice changes nothing", async () => {
  const r = await call("POST /coin/tip", "tom", { amount: "5", back: "/da/pricing" }), row = last();
  assert.equal(r.j.url, `https://nowpayments.io/payment/?iid=${row.invoice}`);
  const b = PAY.invoices.get(row.invoice).b;
  assert.deepEqual([b.price_amount, b.price_currency, b.order_id, b.cancel_url], [5, "eur", `sonela-${row.id}`, "https://echoclip.link/da/pricing#tip"]);
  assert.equal(b.ipn_callback_url, `https://echoclip.link/coin/notice?o=${row.id}`);
  assert.ok(!/u1|tom/.test(JSON.stringify(b).replaceAll(row.id, "")), "NOWPayments isn't told who it is");
  const c = PAY.coin(row.invoice, "waiting"); await notice(c);
  assert.equal(last().state, "new", "the notice says finished, their answer says waiting: the answer counts");
  c.payment_status = "confirming"; await notice(c); assert.equal(last().state, "moving"); assert.equal(await badge("u1"), false);
  c.payment_status = "finished"; c.actually_paid = 0.1; await notice(c);
  assert.equal(last().state, "paid"); assert.equal(await badge("u1"), true);
  const before = JSON.stringify({ ...last(), looked: 0 }); await notice(c); assert.equal(JSON.stringify({ ...last(), looked: 0 }), before);
  const d = (await call("POST /coin/done", "tom", { coin: row.id })).j;
  assert.deepEqual([d.kind, d.state, d.cents, d.badge, d.handle, d.number], ["tip", "paid", 500, "mine", "tom", String(c.payment_id)]);
});

test("somebody else's payment, another order, invoice or price never counts", async () => {
  await call("POST /coin/tip", "tom", { amount: 5 }); const cheap = last(), paid = PAY.coin(cheap.invoice);
  await call("POST /coin/plan", "tom", { gb: 1000 }); const dear = last();
  // a real 5 euro payment offered for the 189 euro order, by notice and by the address somebody comes back with
  await call("POST /coin/notice", "", { payment_id: paid.payment_id, order_id: `sonela-${dear.id}` }, `?o=${dear.id}`);
  await call("POST /coin/done", "tom", { coin: dear.id, np: String(paid.payment_id) });
  assert.equal(rows().find((r) => r.id === dear.id).state, "new"); assert.equal(user("u1").plan, "free");
  const s = { order_id: `sonela-${dear.id}`, invoice_id: dear.invoice, payment_status: "finished", price_amount: 189, price_currency: "eur", pay_amount: 2, actually_paid: 2, pay_currency: "ltc" };
  assert.equal(judge(dear, s).state, "paid");
  for (const x of [{ order_id: `nexus-${dear.id}` }, { order_id: undefined }, { invoice_id: "1" }, { payment_status: "waiting" }, { payment_status: "expired" }, { payment_status: "odd" }]) assert.equal(judge(dear, { ...s, ...x }), null);
  for (const x of [{ price_amount: 5 }, { price_currency: "huf" }, { actually_paid: 1.9 }, { actually_paid: null }, { pay_amount: 0 }, { payment_status: "partially_paid" }, { parent_payment_id: 5 }]) assert.equal(judge(dear, { ...s, ...x }).state, "review", JSON.stringify(x));
  assert.equal(judge(dear, { ...s, actually_paid: 1.97 }).state, "paid", "a wallet's fee taken out of the amount");
  for (const o of ["", "x", "0".repeat(32), "' OR 1=1"]) assert.equal((await call("POST /coin/notice", "", { payment_id: 1 }, `?o=${encodeURIComponent(o)}`)).status, 404);
  for (const coin of ["", "0".repeat(32), { a: 1 }, 5]) assert.equal((await call("POST /coin/done", "tom", { coin })).status, 404);
  assert.equal((await call("POST /coin/notice", "", { payment_id: "../invoice" }, `?o=${dear.id}`)).status, 200);
  assert.ok(!PAY.calls.some((c) => c.what.includes("..")));
});

test("a year of Premium: the space, the badge, the end, and nothing for Polar's numbers", async () => {
  await buy("tom", 250);
  let u = user("u1");
  assert.deepEqual([u.plan, u.quota_bytes, u.polar_sub, u.sub_cents, u.coin_gb], ["250 GB", 250e9, "coin:year", 0, 250]);
  near(u.plan_until, NOW + 365 * DAY, "a year"); assert.equal(u.plan_ends, u.plan_until);
  assert.deepEqual([await badge("u1", "premium"), await badge("u1", "early_premium"), await badge("u1", "years"), await badge("u1")], [true, true, true, false]);
  const until = u.plan_until; await buy("tom", 250); u = user("u1");
  near(u.plan_until, until + 365 * DAY, "the same again = a year more");
  assert.equal((await call("POST /coin/plan", "tom", { gb: 250 })).status, 200);
  await daily(NOW + 10 * DAY); assert.equal(user("u1").plan_until, u.plan_until, "the daily job changes nothing");
  const m = await coinSums(env); assert.deepEqual([m.open, m.plans.n, m.plans.total, m.tips.n, m.list.length], [true, 2, 9590, 0, 2]);
});

test("a bigger plan takes the rest of the old one along by its price, a smaller one waits", async () => {
  await buy("tom", 250);
  assert.match((await call("POST /coin/plan", "ann", { gb: 5 })).j.error, /isn't available/);
  await buy("tom", 1000); const u = user("u1");
  assert.equal(u.plan, "1 TB"); near(u.plan_until, NOW + (365 + 365 * 47.95 / 189) * DAY, "92 days for the 250 GB year");
  assert.equal((await call("POST /coin/plan", "tom", { gb: 500 })).status, 409);
  const t = Date.UTC(2027, 0, 1) / 1000, y = (n) => Date.UTC(n, 0, 1) / 1000;
  assert.deepEqual(coinPlan([]), { gb: 0, until: 0 });
  assert.deepEqual(coinPlan([{ gb: 250, cents: 4795, paid_at: t }, { gb: 250, cents: 4795, paid_at: t + 40 * DAY }]), { gb: 250, until: y(2029) });
  assert.deepEqual(coinPlan([{ gb: 1000, cents: 18900, paid_at: t }, { gb: 250, cents: 4795, paid_at: y(2029) }]), { gb: 250, until: y(2030) }, "after it ended, any size");
  const both = coinPlan([{ gb: 1000, cents: 18900, paid_at: t }, { gb: 250, cents: 4795, paid_at: t + DAY }]);
  assert.equal(both.gb, 1000); near(both.until, y(2028) + 92.6 * DAY, "two payments at once: worth what it cost");
});

test("3 months: three times the monthly price, and any mix of lengths adds up", async () => {
  assert.deepEqual([coinMonths("month"), coinMonths("year")], [3, 12]);
  await buy("tom", 250, "finished", {}, "month"); let u = user("u1"), r = last();
  assert.deepEqual([r.cents, r.months, PAY.invoices.get(r.invoice).b.price_amount, u.plan], [1485, 3, 14.85, "250 GB"]);
  assert.match(PAY.invoices.get(r.invoice).b.order_description, /250 GB for 3 months/);
  near(u.coin_until, NOW + 91 * DAY, "3 months");
  assert.equal(await badge("u1", "years"), false, "a quarter isn't a year of Premium");
  assert.equal((await coinSums(env)).plans.running, 1485 * 4, "what it costs in a year");
  await buy("tom", 250); near(user("u1").coin_until, NOW + (91 + 365) * DAY, "a year on top"); assert.equal(await badge("u1", "years"), true);
  const t = Date.UTC(2027, 10, 30) / 1000, on = (y, m, d) => Date.UTC(y, m, d) / 1000;
  assert.deepEqual(coinPlan([{ gb: 250, cents: 1485, months: 3, paid_at: t }]), { gb: 250, until: on(2028, 1, 29) }, "30 November + 3 = the last day of February");
  // 3 months of 250 GB, then at once 3 months of 500: the 14.85 are half of 29.85
  const up = coinPlan([{ gb: 250, cents: 1485, months: 3, paid_at: t }, { gb: 500, cents: 2985, months: 3, paid_at: t }]);
  assert.equal(up.gb, 500); near(up.until, t + 91 * 1.4975 * DAY, "the rest goes along by its price");
  // paid 3 months, then a year: what is left is worth what both cost, not the last price alone
  const mix = coinPlan([{ gb: 250, cents: 1485, months: 3, paid_at: t }, { gb: 250, cents: 4795, months: 12, paid_at: t }, { gb: 1000, cents: 5700, months: 3, paid_at: t }]);
  near(mix.until, t + 91 * (1 + 6280 / 5700) * DAY, "both payments go along whole");
});

test("next to Polar and a given plan", async () => {
  sql.exec("UPDATE users SET paid_sub = 'sub1', paid_gb = 250, polar_sub = 'sub1', plan = '250 GB' WHERE id = 'u1'");
  assert.match((await call("POST /coin/plan", "tom", { gb: 500 })).j.error, /through Polar/);
  sql.exec("UPDATE users SET paid_sub = NULL WHERE id = 'u1'");
  assert.equal((await call("POST /coin/plan", "tom", { gb: 500 })).status, 409, "a row from before the paid_ columns");
  sql.exec("UPDATE users SET gift_gb = 500, gift_until = 0 WHERE id = 'u2'"); await settle(env, "u2", FREE);
  assert.equal((await call("POST /coin/plan", "ann", { gb: 500 })).status, 409);
  await buy("ann", 1000); let u = user("u2"); assert.deepEqual([u.plan, u.polar_sub, u.plan_ends], ["1 TB", "coin:year", 0]);
  await daily(u.coin_until + 5); u = user("u2"); assert.deepEqual([u.plan, u.polar_sub, u.coin_gb], ["500 GB", "gift:admin", 0], "back to the given one, not to free");
});

test("the end: mails 14 and 3 days before, once each, then free", async () => {
  await buy("tom", 250); const end = user("u1").coin_until;
  await daily(end - 20 * DAY); assert.equal(mails.length, 0);
  await daily(end - 13 * DAY); await daily(end - 12 * DAY); assert.equal(mails.length, 1); assert.equal(mails[0][0], "u1@example.invalid");
  await daily(end - 2 * DAY); await daily(end - DAY); assert.equal(mails.length, 2);
  await daily(end + 5); const u = user("u1"); assert.deepEqual([u.plan, u.quota_bytes, u.polar_sub], ["free", FREE, null]); assert.equal(mails.length, 2);
});

test("too little, a later deposit, paid twice: the owner decides", async () => {
  const c = await buy("tom", 250, "partially_paid", { actually_paid: 0.04 });
  assert.equal(last().state, "review"); assert.equal(user("u1").plan, "free"); assert.equal(alerts.length, 1); assert.ok(!/example\.invalid/.test(alerts[0]));
  await notice(c); assert.equal(alerts.length, 1, "told once");
  assert.equal((await call("POST /admin/coin", "tom", { id: last().id, to: "paid" })).status, 403);
  assert.equal((await call("POST /admin/coin", "boss", { id: last().id, to: "paid" })).status, 200); assert.equal(user("u1").plan, "250 GB");
  await call("POST /coin/tip", "ann", { amount: 5 }); const late = PAY.coin(last().invoice); await notice(late, { parent_payment_id: 77 });
  assert.equal(last().state, "review"); await daily(NOW + DAY); assert.equal(last().state, "review", "the daily look remembers it was a later deposit");
  const row = rows()[0]; await notice(PAY.coin(row.invoice)); const r = rows()[0];
  assert.match(r.why, /Paid again/); near(user("u1").coin_until, NOW + 365 * DAY, "one year, not two"); assert.equal(alerts.length, 3);
});

test("paid back: the plan and its badges go", async () => {
  await buy("tom", 250); await buy("tom", 500);
  assert.equal((await call("POST /admin/coin", "boss", { id: rows()[1].id, to: "back" })).status, 200);
  assert.equal(user("u1").plan, "250 GB");
  assert.equal((await call("POST /admin/coin", "boss", { id: rows()[0].id, to: "back" })).status, 200);
  assert.equal(user("u1").plan, "free"); assert.equal(await badge("u1", "early_premium"), false);
  assert.equal((await call("POST /admin/coin", "boss", { id: rows()[0].id, to: "back" })).status, 409);
});

test("the account is closed while the coins are on their way", async () => {
  const c = await buy("tom", 250, "confirming"); sql.exec("UPDATE coinpays SET user_id = 'gone'; DELETE FROM users WHERE id = 'u1'");
  c.payment_status = "finished"; assert.equal((await notice(c)).status, 200);
  assert.deepEqual([last().state, last().given], ["paid", 1]); assert.match(last().why, /closed/); assert.equal(alerts.length, 1);
  assert.equal(sql.prepare("SELECT COUNT(*) AS n FROM supporters").get().n, 0);
  await daily(NOW + DAY); assert.equal(alerts.length, 1);
  assert.equal((await call("POST /admin/coin", "boss", { id: last().id, to: "back" })).status, 200);
});

test("a lost notice: the thank-you page and the daily job find it; NOWPayments down is never 'not paid'", async () => {
  await call("POST /coin/tip", "", { amount: 5 }); const row = last(), c = PAY.coin(row.invoice);
  PAY.down = true; assert.equal((await notice(c)).status, 503, "they send it again"); assert.equal((await call("POST /coin/done", "", { coin: row.id, np: String(c.payment_id) })).j.state, "new");
  PAY.down = false; assert.equal((await call("POST /coin/done", "", { coin: row.id, np: String(c.payment_id) })).j.badge, "free");
  assert.equal((await call("POST /coin/done", "ann", { coin: row.id })).j.badge, "mine"); assert.equal((await call("POST /coin/done", "tom", { coin: row.id })).j.badge, "given");
  await call("POST /coin/plan", "tom", { gb: 250 }); const w = PAY.coin(last().invoice, "waiting"); await notice(w);
  w.payment_status = "finished"; w.actually_paid = 0.1; await daily(NOW + DAY); assert.equal(user("u1").plan, "250 GB");
  // a stop between counting and handing out
  sql.exec("UPDATE coinpays SET given = 0; UPDATE users SET coin_gb = 0, coin_until = 0, plan = 'free' WHERE id = 'u1'"); await daily(NOW + DAY); assert.equal(user("u1").plan, "250 GB");
  await call("POST /coin/tip", "", { amount: 5 }); await daily(NOW + 29 * DAY); assert.equal(rows().length, 3); await daily(NOW + 31 * DAY); assert.equal(rows().length, 2);
});

test("closed: only the owner, who opens it; switched off again, a payment on its way still arrives", async () => {
  env.FLAGS = "";
  assert.deepEqual((await call("GET /coin", "tom")).j, { open: false, tips: false, tipsOwner: false, signed: true, min: 5 });
  assert.equal((await call("POST /coin/tip", "tom", { amount: 5 })).status, 503); assert.equal((await call("POST /coin/plan", "tom", { gb: 250 })).status, 503);
  assert.equal((await call("POST /coin/plan", "", { gb: 250 })).status, 401);
  assert.equal((await call("GET /coin", "boss")).j.tipsOwner, true);
  await call("POST /coin/tip", "boss", { amount: 5 }); await notice(PAY.coin(last().invoice));
  assert.equal((await call("POST /coin/done", "boss", { coin: last().id })).j.canOpen, true);
  assert.equal((await call("POST /coin/open", "tom")).status, 403); assert.equal((await call("POST /coin/open", "boss")).status, 200);
  assert.equal(sql.prepare("SELECT name FROM switches").get().name, "site_coins");
  delete env.NOWPAYMENTS_KEY; assert.equal((await call("GET /coin", "boss")).j.tipsOwner, false); assert.equal((await call("POST /coin/tip", "boss", { amount: 5 })).status, 503);
});

test("plans closed, tips open: plans can't be paid with crypto, not even by the owner", async () => {
  env.FLAGS = "site_coins";
  assert.deepEqual((await call("GET /coin", "boss")).j, { open: false, tips: true, tipsOwner: true, signed: true, min: 5 });
  for (const who of ["tom", "boss"]) assert.equal((await call("POST /coin/plan", who, { gb: 250 })).status, 503, who);
  assert.equal((await call("POST /coin/tip", "tom", { amount: 5 })).status, 200);
  env.FLAGS = "site_coins,site_coin_plans";
});

test("closed for good: nobody gets crypto, the owner neither, and it can't be opened", async () => {
  CLOSED.now = true;
  assert.deepEqual((await call("GET /coin", "boss")).j, { open: false, tips: false, tipsOwner: false, signed: true, min: 5 });
  for (const who of ["tom", "boss"]) {
    assert.equal((await call("POST /coin/tip", who, { amount: 5 })).status, 503, who);
    assert.equal((await call("POST /coin/plan", who, { gb: 250 })).status, 503, who);
  }
  assert.match((await call("POST /coin/open", "boss")).j.error, /doesn't serve/);
  assert.equal(rows().length, 0);
});

test("too many tries, a silly amount, NOWPayments down", async () => {
  assert.equal((await call("POST /coin/tip", "tom", { amount: 3 })).status, 400);
  PAY.down = true; assert.equal((await call("POST /coin/tip", "tom", { amount: 5 })).status, 502); assert.equal(rows().length, 0);
  PAY.down = false; await call("POST /coin/tip", "tom", { amount: 5 });
  limit = false; for (const r of ["POST /coin/tip", "POST /coin/plan", "POST /coin/done"]) assert.equal((await call(r, "tom", { amount: 5, gb: 250 })).status, 429, r);
  assert.equal((await call("POST /coin/notice", "", { payment_id: 1 }, `?o=${last().id}`)).status, 429);
});
