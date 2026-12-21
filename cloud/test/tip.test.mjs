// Tips: only PayPal's own answer makes one count, the badge comes and goes with it, and the owner's play money stays apart.
// Thank-you page for a plan: what Polar's checkout says, and nothing about who paid.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { TIP_TABLES, centsOf, paidOf, tipRoutes, tipsDaily } from "../src/tip.js";
import { COIN_COLUMNS, COIN_TABLES } from "../src/coinpay.js";
import { BADGE_TABLES, badgesOf } from "../src/badges.js";
import { SWITCH_TABLES } from "../src/switches.js";
import { planFacts, thanksRoutes } from "../src/thanks.js";
import { planName } from "../src/planstate.js";
import { payStand } from "./paystand.mjs";

const KEYS = { PAYPAL_LIVE_ID: "a", PAYPAL_LIVE_SECRET: "b", PAYPAL_SANDBOX_ID: "c", PAYPAL_SANDBOX_SECRET: "d" };
const NOW = Math.floor(Date.now() / 1000);
let PAY, env, R, sql, limit;
function d1() {
  sql = new DatabaseSync(":memory:");
  const P = (q, a = []) => ({ bind: (...b) => P(q, b), first: async () => sql.prepare(q).get(...a) || null, all: async () => ({ results: sql.prepare(q).all(...a) }), run: async () => sql.prepare(q).run(...a) });
  return { prepare: (q) => P(q), batch: async (l) => { for (const s of l) await s.run(); } };
}
const USERS = { tom: { id: "u1", email: "tom@example.invalid" }, ann: { id: "u2", email: "ann@example.invalid" }, boss: { id: "u0", email: "boss@example.invalid" } };
const lend = { userFromToken: async (req) => USERS[req.who] || null, isAdminEmail: (_e, m) => m === USERS.boss.email, allow: async () => limit, netOf: () => "net",
  body: async (req) => req.b || {}, json: (j, status = 200) => ({ status, j }), fail: (error, status = 400) => ({ status, j: { error } }) };
const url = new URL("https://echoclip.link/tip");
const call = (route, who, b) => R[route]({ who, b }, env, url);
const badge = async (id) => (await badgesOf(env, { user_id: id, created: Date.UTC(2027, 5, 1) / 1000 }, { on: false, early: false, years: 0 })).some((b) => b.id === "tipped");
const numberOf = () => [...PAY.orders.values()].at(-1).unit.custom_id;
const rows = () => sql.prepare("SELECT * FROM tips").all();

beforeEach(() => {
  PAY = payStand(); globalThis.fetch = PAY.fetch; limit = true;
  env = { DB: d1(), FLAGS: "site_tips", ...KEYS };
  for (const q of [...TIP_TABLES, ...COIN_TABLES, ...BADGE_TABLES, ...SWITCH_TABLES, ...COIN_COLUMNS.map(([c, t]) => `ALTER TABLE coinpays ADD COLUMN ${c} ${t}`), "CREATE TABLE profiles (user_id TEXT, handle TEXT)", "CREATE TABLE mods (user_id TEXT, level TEXT)"]) sql.exec(q);
  sql.exec("INSERT INTO profiles VALUES ('u1', 'tom')");
  R = tipRoutes(lend);
});

test("amounts", () => {
  assert.deepEqual(["5", "5,50", 2, 500, " 7.25 "].map(centsOf), [500, 550, 200, 50000, 725]);
  for (const x of ["", "1.99", 500.01, -5, "abc", null, Infinity, "1e9", {}]) assert.equal(centsOf(x), 0, String(x));
});

test("a tip from somebody signed in: PayPal's page, then the badge, and the same again when the page is opened twice", async () => {
  const r = await call("POST /tip", "tom", { amount: "5", back: "/da/pricing" });
  assert.equal(r.j.url, "https://www.paypal.com/checkoutnow?token=ORDER000000000001");
  const o = [...PAY.orders.values()][0], made = PAY.calls.find((c) => c.what === "POST /v2/checkout/orders").body;
  assert.deepEqual(o.unit.amount, { currency_code: "EUR", value: "5.00" });
  assert.equal(o.back.cancel_url, "https://echoclip.link/da/pricing#tip");
  assert.equal(o.back.return_url, `https://echoclip.link/thanks?tip=${o.unit.custom_id}`);
  assert.ok(!JSON.stringify(made).match(/"u1"|tom@|"tom"|donat/i), "PayPal isn't told who it is, and it's never called a donation");
  assert.equal(await badge("u1"), false);
  const d = (await call("POST /tip/done", "tom", { tip: numberOf() })).j;
  assert.deepEqual([d.state, d.cents, d.currency, d.badge, d.handle, d.number, d.test], ["paid", 500, "EUR", "mine", "tom", "CAP000000000001", false]);
  assert.equal(await badge("u1"), true);
  const before = PAY.calls.length;
  assert.deepEqual((await call("POST /tip/done", "tom", { tip: numberOf() })).j, d);
  assert.equal(PAY.calls.length, before, "a tip that is paid isn't asked about again");
  assert.deepEqual(PAY.calls.filter((c) => c.once).map((c) => c.once), [numberOf(), `${numberOf()}-c`]); // each call its own number
});

test("coming back without paying, or with a wrong number, gives nothing", async () => {
  await call("POST /tip", "tom", { amount: 10 });
  [...PAY.orders.values()][0].said = false;
  assert.equal((await call("POST /tip/done", "tom", { tip: numberOf() })).j.state, "new");
  assert.equal(await badge("u1"), false);
  for (const tip of ["", "x", "0".repeat(32), "' OR 1=1", 5]) assert.equal((await call("POST /tip/done", "tom", { tip })).status, 404);
});

test("a payment of another amount, currency or number doesn't count", async () => {
  for (const change of [(c) => { c.amount.value = "0.01"; }, (c) => { c.amount.currency_code = "HUF"; }, (c) => { c.custom_id = "f".repeat(32); }, (c) => { c.status = "DECLINED"; }]) {
    PAY.change = change;
    await call("POST /tip", "tom", { amount: 10 });
    assert.notEqual((await call("POST /tip/done", "tom", { tip: numberOf() })).j.state, "paid");
    assert.equal(await badge("u1"), false);
  }
  assert.equal(paidOf({}, {}).state, "new");
});

test("a tip without an account goes to the first one that opens it signed in, and stays there", async () => {
  await call("POST /tip", "", { amount: 3 });
  const tip = numberOf();
  assert.equal((await call("POST /tip/done", "", { tip })).j.badge, "free");
  assert.equal((await call("POST /tip/done", "ann", { tip })).j.badge, "mine");
  const other = (await call("POST /tip/done", "tom", { tip })).j;
  assert.deepEqual([other.badge, other.handle], ["given", ""]);
  assert.deepEqual([await badge("u1"), await badge("u2")], [false, true]);
});

test("paid back: the badge goes with the daily look; half of it back, or PayPal not answering, changes nothing", async () => {
  await call("POST /tip", "tom", { amount: 5 });
  await call("POST /tip/done", "tom", { tip: numberOf() });
  const o = [...PAY.orders.values()][0];
  o.capture.status = "PARTIALLY_REFUNDED"; await tipsDaily(env, NOW + 86400); assert.equal(await badge("u1"), true);
  PAY.down = true; await assert.rejects(tipsDaily(env, NOW + 86400)); assert.equal(await badge("u1"), true);
  PAY.down = false; o.capture.status = "REFUNDED"; await tipsDaily(env, NOW + 2 * 86400);
  assert.equal(await badge("u1"), false); assert.equal(rows().length, 0);
  sql.exec("INSERT INTO badges (user_id, badge, at) VALUES ('u1', 'tipped', 1)"); // given by hand: the daily look leaves it alone
  await tipsDaily(env, NOW + 3 * 86400); assert.equal(await badge("u1"), true);
});

test("PayPal still checking: no badge yet, it comes with the daily look", async () => {
  PAY.next = "PENDING";
  await call("POST /tip", "tom", { amount: 5 });
  assert.equal((await call("POST /tip/done", "tom", { tip: numberOf() })).j.state, "pending");
  assert.equal(await badge("u1"), false);
  [...PAY.orders.values()][0].capture.status = "COMPLETED"; await tipsDaily(env, NOW + 86400);
  assert.equal(await badge("u1"), true);
});

test("rows nobody paid go after two days, ones on no account after the refund time", async () => {
  await call("POST /tip", "tom", { amount: 5 });
  await tipsDaily(env, NOW + 86400); assert.equal(rows().length, 1);
  await tipsDaily(env, NOW + 3 * 86400); assert.equal(rows().length, 0);
  await call("POST /tip", "", { amount: 5 }); await call("POST /tip/done", "", { tip: numberOf() });
  await tipsDaily(env, NOW + 170 * 86400); assert.equal(rows().length, 1);
  await tipsDaily(env, NOW + 181 * 86400); assert.equal(rows().length, 0);
});

test("closed: only the owner gets the box; their play money never touches the real account, and opens tips for everyone", async () => {
  env.FLAGS = "";
  assert.deepEqual((await call("GET /tip", "tom")).j, { open: false, owner: false, signed: true });
  assert.equal((await call("POST /tip", "tom", { amount: 5 })).status, 503);
  assert.equal((await call("POST /tip", "tom", { amount: 5, test: true })).status, 503, "play money is the owner's only");
  assert.deepEqual((await call("GET /tip", "boss")).j, { open: false, owner: true, signed: true });
  assert.match((await call("POST /tip", "boss", { amount: 5, test: true })).j.url, /^https:\/\/www\.sandbox\.paypal\.com\//);
  const d = (await call("POST /tip/done", "boss", { tip: numberOf() })).j;
  assert.deepEqual([d.state, d.test, d.canOpen], ["paid", true, true]);
  assert.ok(PAY.calls.every((c) => c.host === "api-m.sandbox.paypal.com"));
  assert.equal((await call("POST /tip/open", "tom")).status, 403);
  assert.equal(sql.prepare("SELECT COUNT(*) AS n FROM switches").get().n, 0);
  assert.equal((await call("POST /tip/open", "boss")).status, 200);
  assert.equal(sql.prepare("SELECT name FROM switches").get().name, "site_tips");
  await tipsDaily(env, NOW + 2 * 86400); assert.equal(rows().length, 0, "play money is gone the next day");
});

test("too many tries, a silly amount, PayPal down", async () => {
  assert.equal((await call("POST /tip", "tom", { amount: 1 })).status, 400);
  PAY.down = true; assert.equal((await call("POST /tip", "tom", { amount: 5 })).status, 502); assert.equal(rows().length, 0);
  PAY.down = false; await call("POST /tip", "tom", { amount: 5 });
  PAY.down = true; assert.equal((await call("POST /tip/done", "tom", { tip: numberOf() })).status, 502, "never 'not paid' when PayPal didn't say so");
  limit = false; for (const r of ["POST /tip", "POST /tip/done"]) assert.equal((await call(r, "tom", { amount: 5 })).status, 429);
});

const CHECKOUT = { status: "succeeded", total_amount: 499, tax_amount: 100, discount_amount: 0, currency: "eur", created_at: "2026-12-20T10:00:00Z", subscription_id: "sub1", external_customer_id: "u1",
  customer_name: "Real Name", customer_email: "tom@example.invalid", product: { name: "Echo Premium", recurring_interval: "month", metadata: { quota_gb: 250 } } };

test("a plan's thank-you page: what was paid, and never who paid", async () => {
  const f = planFacts(CHECKOUT, planName, Date.UTC(2027, 0, 20) / 1000);
  assert.deepEqual([f.total, f.size, f.done], ["€4.99", "250 GB", true]);
  assert.deepEqual(Object.fromEntries(f.rows.filter((r) => r[1])), { Plan: "Echo Premium, 250 GB", Billed: "Every month", "VAT included": "€1.00", Date: "20 December 2026", "Next payment": "20 January 2027" });
  for (const c of [null, {}, { ...CHECKOUT, status: "open" }, { ...CHECKOUT, product: null }, { ...CHECKOUT, product: { metadata: {} } }]) assert.equal(planFacts(c, planName), null);
  sql.exec("CREATE TABLE users (id TEXT, paid_sub TEXT, paid_until INTEGER)"); sql.exec("INSERT INTO users VALUES ('u1', 'sub1', 1800403200)");
  const id = "11111111-2222-4333-8444-555555555555"; PAY.checkouts.set(id, CHECKOUT);
  const T = thanksRoutes({ polar: async (_e, _m, p) => { const r = await PAY.fetch("https://api.polar.sh" + p); if (!r.ok) throw new Error("polar " + r.status); return r.json(); }, planName, allow: async () => limit, netOf: () => "n" })["GET /thanks"];
  const page = async (q) => (await T({}, env, new URL("https://echoclip.link/thanks?" + q))).text();
  const html = await page(`gb=250&checkout_id=${id}`);
  assert.ok(html.includes("€4.99") && html.includes("Next payment") && html.includes("Thank you for getting Echo Premium"));
  assert.ok(!/Real Name|tom@example|u1|sub1/.test(html));
  // an unknown number, Polar down, too many: the page from before, without numbers
  for (const q of ["gb=250", "gb=250&checkout_id=99999999-2222-4333-8444-555555555555", "gb=250&checkout_id=<script>"]) { const h = await page(q); assert.ok(h.includes("250 GB of space is on the way") && !h.includes("€")); }
  limit = false; assert.ok(!(await page(`gb=250&checkout_id=${id}`)).includes("€"));
});
