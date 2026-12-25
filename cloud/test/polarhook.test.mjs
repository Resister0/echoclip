// What Polar tells us, sent signed through the real route: every way a plan starts, changes and ends, the payments, what the server can't use, and
// the nightly comparison. A slip here takes a plan from somebody who pays, or never ends one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { differences, comparePolar } from "../src/polarnight.js";
import { monthOf, realOf } from "../src/paidreal.js";
import { EVERY_BACKFILL, settle } from "../src/planstate.js";
import { signIn, testSite } from "./testsite.mjs";

const DAY = 86400, iso = (s) => new Date(s * 1000).toISOString(), T = Math.floor(Date.now() / 1000), product = (gb, count = 1) => ({ id: `p${gb}`, recurring_interval: "month", recurring_interval_count: count, metadata: { quota_gb: gb } });

const one = await testSite();   // one server for the file (its tables are made once), emptied for each test
/// a test server with Polar and Discord played: said = the alert channel, asked = the calls to Polar, polar(path) = its answer
async function site(polar = () => { throw new Error("nobody asked for this"); }) {
  const { get, db, env } = one, real = globalThis.fetch, said = [], asked = [];
  db.exec("CREATE TABLE IF NOT EXISTS alerts (ver TEXT NOT NULL, what TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (ver, what)); DELETE FROM alerts; DELETE FROM supporters; DELETE FROM limits; DELETE FROM stats");
  db.exec("UPDATE users SET plan = 'free', polar_sub = NULL, polar_at = 0, paid_sub = NULL, paid_gb = 0, paid_until = 0, paid_ends = 0, paid_due = 0, plan_until = 0, plan_ends = 0, sub_cents = -1");
  Object.assign(env, { POLAR_TOKEN: "x", POLAR_WEBHOOK_SECRET: "whsec_plain", ALERT_WEBHOOK: "https://discord.example/hook" });
  globalThis.fetch = async (u, r) => {
    if (String(u) === env.ALERT_WEBHOOK) { said.push(JSON.parse(r.body).content); return new Response(null, { status: 204 }); }
    const { pathname, search } = new URL(String(u)); asked.push(pathname + search);
    return polar(pathname, r);
  };
  let n = 0;
  const hook = async (type, data, secret = "whsec_plain") => {
    const body = JSON.stringify({ type, timestamp: iso(T), data }), id = "m" + ++n;
    const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
    const sig = btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(`${id}.${T}.${body}`)))));
    return (await get("/polar/webhook", { method: "POST", body, headers: { "content-type": "application/json", "webhook-id": id, "webhook-timestamp": String(T), "webhook-signature": `v1,${sig}` } })).status;
  };
  const has = (id = "u2") => { const u = db.prepare("SELECT * FROM users WHERE id = ?").get(id); return { plan: u.plan, sub: u.paid_sub, ends: u.paid_ends, due: u.paid_due, until: u.paid_until, cents: u.sub_cents }; };
  return { get, db, env, hook, has, said, asked, done: () => { globalThis.fetch = real; } };
}
let clock = T - 90 * DAY;   // each event is a second younger than the one before
const sub = (o = {}) => ({ id: "s1", status: "active", amount: 495, currency: "eur", recurring_interval: "month", recurring_interval_count: 1, modified_at: iso(++clock), current_period_end: iso(T + 20 * DAY),
  metadata: { echo_user: "u2" }, customer: { external_id: "u2" }, product: product(250), ...o });
const order = (o = {}) => ({ id: "o1", status: "paid", net_amount: 396, currency: "eur", billing_reason: "subscription_create", created_at: iso(T), subscription_id: "s1", metadata: { echo_user: "u2" }, customer: { external_id: "u2" }, product: product(250), ...o });

test("a plan's life: bought, switched, cancelled, taken back, card refused, paid, over", async () => {
  const s = await site();
  try {
    assert.equal(await s.hook("subscription.active", sub()), 202); assert.deepEqual(s.has(), { plan: "250 GB", sub: "s1", ends: 0, due: 0, until: T + 20 * DAY, cents: 495 });
    await s.hook("subscription.updated", sub({ product: product(1000), amount: 1900 })); assert.equal(s.has().plan, "1 TB");
    await s.hook("subscription.updated", sub({ product: product(50, 3), amount: 695, recurring_interval_count: 3 })); assert.deepEqual([s.has().plan, s.has().cents], ["50 GB", 232]);
    await s.hook("subscription.canceled", sub({ cancel_at_period_end: true })); assert.deepEqual([s.has().plan, s.has().ends], ["250 GB", T + 20 * DAY], "stays until the end");
    await s.hook("subscription.uncanceled", sub()); assert.equal(s.has().ends, 0);
    await s.hook("subscription.past_due", sub({ status: "past_due", past_due_at: iso(T - DAY), current_period_end: iso(T + 50 * DAY) })); assert.deepEqual([s.has().plan, s.has().due], ["250 GB", T - DAY], "the plan stays, and we know");
    await s.hook("subscription.active", sub({ current_period_end: iso(T + 50 * DAY) })); assert.equal(s.has().due, 0);
    const late = sub(); await s.hook("subscription.revoked", sub({ status: "canceled" })); assert.deepEqual([s.has().plan, s.has().sub, s.has().cents], ["free", null, -1]);
    assert.equal(await s.hook("subscription.active", late), 202); assert.equal(s.has().plan, "free", "a late older message changes nothing");
    assert.deepEqual(s.said, [], "nothing of this needs anybody");
  } finally { s.done(); }
});

test("the plans page hears how often somebody pays", async () => {
  const s = await site(), headers = await signIn(s.db, "u2", "site_u2"), every = async () => { const m = await (await s.get("/me", { headers })).json(); return [m.plan, m.every]; };
  try {
    await s.hook("subscription.active", sub({ product: product(250, 3), recurring_interval_count: 3 })); assert.deepEqual(await every(), ["250 GB", "quarter"]);
    // a plan from before the column existed takes it from its last payment, a refunded one doesn't count
    s.db.exec("UPDATE users SET paid_every = '' WHERE id = 'u2'"); assert.deepEqual(await every(), ["250 GB", ""]);
    s.db.exec("INSERT INTO supporters (id, user_id, cents, at, gone, months) VALUES ('a', 'u2', 1, 5, 0, 12), ('b', 'u2', 1, 9, 1, 1)");
    s.db.exec(EVERY_BACKFILL); assert.deepEqual(await every(), ["250 GB", "year"]);
    s.db.exec("UPDATE users SET gift_gb = 500 WHERE id = 'u2'"); await settle(s.env, "u2", 5e9); assert.deepEqual(await every(), ["500 GB", ""], "the bigger one is given, nobody pays for it");
    s.db.exec("UPDATE users SET gift_gb = 0 WHERE id = 'u2'");
    await s.hook("subscription.revoked", sub({ status: "canceled" })); assert.deepEqual(await every(), ["free", ""]);
  } finally { s.done(); }
});

test("payments: once, refunds in any order, a refund of a plan that goes on is said", async () => {
  const s = await site(), rows = () => s.db.prepare("SELECT id, user_id AS u, gone, months FROM supporters ORDER BY id").all().map((r) => Object.values(r).join(" "));
  try {
    await s.hook("subscription.active", sub()); await s.hook("order.paid", order()); await s.hook("order.paid", order()); assert.deepEqual(rows(), ["o1 u2 0 1"]);
    await s.hook("order.refunded", order({ refunded_amount: 100, status: "partially_refunded" })); assert.deepEqual(rows(), ["o1 u2 0 1"], "a part back is still a payment"); assert.equal(s.said.length, 0);
    await s.hook("order.refunded", order({ refunded_amount: 396, status: "refunded" })); assert.deepEqual(rows(), ["o1 u2 1 1"]); assert.match(s.said[0], /s1 still renews/); assert.equal(s.has().plan, "250 GB", "nothing is ended by itself");
    await s.hook("order.refunded", order({ id: "o2", status: "refunded" })); await s.hook("order.paid", order({ id: "o2" })); assert.equal(rows()[1], "o2 u2 1 1", "the refund came first");
    const told = s.said.length; await s.hook("subscription.canceled", sub({ cancel_at_period_end: true })); await s.hook("order.refunded", order({ id: "o3", status: "refunded" })); assert.equal(s.said.length, told, "a plan that ends anyway");
    await s.hook("order.paid", order({ id: "o4", product: { metadata: {} } })); await s.hook("order.paid", order({ id: "o5", net_amount: 0 })); assert.equal(rows().length, 3, "no plan, no money");
  } finally { s.done(); }
});

test("what the server can't use is said once, without a name, and nobody's plan changes", async () => {
  let down = true;
  const s = await site((p) => { if (down) return new Response("", { status: 503 }); return Response.json(p === "/v1/products/p9" ? { metadata: {} } : product(500)); });
  try {
    const gone = { metadata: { echo_user: "nobody" }, customer: { external_id: "nobody", email: "x@example.com" } };
    for (let i = 0; i < 2; i++) assert.equal(await s.hook("subscription.updated", sub({ id: "s7", ...gone })), 202);
    assert.equal(s.said.length, 1); assert.match(s.said[0], /250 GB.*s7 belongs to no Echo account/); assert.ok(!s.said[0].includes("@"));
    await s.hook("subscription.updated", sub({ id: "s8", ...gone, cancel_at_period_end: true })); await s.hook("subscription.updated", sub({ id: "s9", ...gone, product: { metadata: {} } })); await s.hook("subscription.revoked", sub({ id: "s7", ...gone }));
    assert.equal(s.said.length, 1, "ends by itself, another product, over: nobody has to look");
    // Polar doesn't say the product's size: 500, so it sends the same message again, and that one works
    const bare = sub({ product: undefined, product_id: "p500" });
    assert.equal(await s.hook("subscription.active", bare), 500); assert.equal(s.has().plan, "free");
    down = false; assert.equal(await s.hook("subscription.active", bare), 202); assert.equal(s.has().plan, "500 GB");
    assert.equal(await s.hook("subscription.updated", sub({ product: { metadata: {} }, product_id: "p9" })), 202); assert.equal(s.has().plan, "500 GB"); assert.match(s.said[1], /without quota_gb/);
    await s.hook("subscription.active", sub({ id: "s2" })); assert.match(s.said[2], /two running subscriptions, s1 and s2/);
    await s.hook("subscription.revoked", sub({ id: "s1" })); assert.equal(s.has().sub, "s2", "the end of the other one");
    // a wrong secret: refused, and no alert that anybody could set off
    for (let i = 0; i < 3; i++) assert.equal(await s.hook("subscription.active", sub(), "whsec_other"), 403);
    assert.equal(s.db.prepare("SELECT MAX(n) AS n FROM stats WHERE k = 'err:POST /polar'").get().n, 1, "only the 500 from above");
  } finally { s.done(); }
});

test("the account that pressed Buy gets the plan, not the one Polar knew by that address", async () => {
  const s = await site();
  try {
    for (const old of ["deleted", "u3"]) { await s.hook("subscription.active", sub({ customer: { external_id: old } })); assert.equal(s.has().plan, "250 GB"); assert.equal(s.has("u3").plan, "free"); }
    await s.hook("order.paid", order({ metadata: {}, subscription: { id: "s1", metadata: { echo_user: "u2" } }, customer: { external_id: "deleted" } })); assert.equal(s.db.prepare("SELECT user_id FROM supporters").get().user_id, "u2");
    await s.hook("subscription.active", sub({ id: "s3", metadata: {}, customer: { external_id: "u3" } })); assert.equal(s.has("u3").plan, "250 GB", "without our note the customer counts");
  } finally { s.done(); }
});

test("two subscriptions on one account: the end of one never takes what the other pays for", async () => {
  const s = await site();
  try {
    await s.hook("subscription.active", sub({ id: "a" })); const old = sub({ id: "a" });
    await s.hook("subscription.active", sub({ id: "b", product: product(1000) })); assert.equal(s.said.length, 1); assert.match(s.said[0], /a and b/);
    await s.hook("subscription.canceled", sub({ id: "a", cancel_at_period_end: true })); assert.deepEqual([s.has().plan, s.has().sub, s.has().ends], ["1 TB", "b", 0]);
    await s.hook("subscription.revoked", sub({ id: "a", status: "canceled" })); assert.deepEqual([s.has().plan, s.has().sub], ["1 TB", "b"]);
    await s.hook("subscription.active", old); assert.equal(s.has().sub, "b"); assert.equal(s.said.length, 1, "a late old message says nothing");
    // cancelled, and a new one bought before it ends: the new one counts; and of two that end, the one that lasts longer
    await s.hook("subscription.canceled", sub({ id: "b", cancel_at_period_end: true })); await s.hook("subscription.active", sub({ id: "c" })); assert.deepEqual([s.has().sub, s.has().ends], ["c", 0]);
    await s.hook("subscription.canceled", sub({ id: "c", cancel_at_period_end: true })); await s.hook("subscription.updated", sub({ id: "b", cancel_at_period_end: true, current_period_end: iso(T + 9 * DAY) })); assert.equal(s.has().sub, "c");
    assert.equal(s.said.length, 1);
  } finally { s.done(); }
});

test("a plan that moved to another account ends on the old one, and its end reaches whoever has it", async () => {
  const s = await site();
  try {
    await s.hook("subscription.active", sub({ id: "m", metadata: {}, customer: { external_id: "u5" } })); assert.equal(s.has("u5").plan, "250 GB");
    await s.hook("subscription.updated", sub({ id: "m", customer: { external_id: "u5" } })); assert.deepEqual([s.has().plan, s.has("u5").plan], ["250 GB", "free"]);
    await s.hook("subscription.revoked", sub({ id: "m", metadata: { echo_user: "nobody" }, customer: {}, status: "canceled" })); assert.equal(s.has().plan, "free");
  } finally { s.done(); }
});

test("two messages at the same moment: the slower one can't put back a plan that is over", async () => {
  const s = await site(), { settle, putPaid, endPaid } = await import("../src/planstate.js");
  try {
    await putPaid(s.env, "u2", 1000, { sub: "r", gb: 250, until: T + DAY, ends: 0, due: 0, cents: 495, currency: "EUR" });
    // the first one has read the account and waits; the end comes and is written; then the first one writes
    let read, go; const waits = new Promise((r) => { read = r; }), held = new Promise((r) => { go = r; }), real = s.env.DB; let first = true;
    const slow = { ...s.env, DB: { ...real, prepare: (q) => { const st = real.prepare(q); return !first || !q.startsWith("SELECT *") ? st : { bind: (...a) => ({ first: async () => { first = false; const u = await st.bind(...a).first(); read(); await held; return u; } }) }; } } };
    const one = settle(slow, "u2", 5e9); await waits;
    await endPaid(s.env, "u2", 2000, "r"); await settle(s.env, "u2", 5e9); go();
    assert.equal((await one).plan, "free"); assert.deepEqual([s.has().plan, s.has().sub], ["free", null]);
  } finally { s.done(); }
});

test("Polar says no to a question for ever: said, not an error that comes back; and Manage plan for somebody with a new account", async () => {
  const s = await site((p, r) => {
    if (p.startsWith("/v1/products/")) return new Response("", { status: 404 });
    if (p === "/v1/subscriptions/k") return Response.json({ customer_id: "cus_9" });
    return JSON.parse(r.body).customer_id === "cus_9" ? Response.json({ customer_portal_url: "https://polar.example/9" }) : new Response("", { status: 422 });
  });
  try {
    assert.equal(await s.hook("subscription.active", sub({ id: "k", product: { metadata: {} }, product_id: "px" })), 202); assert.match(s.said[0], /may not read it/); assert.equal(s.has().plan, "free");
    const headers = await signIn(s.db, "u2"), manage = async () => { const r = await s.get("/portal", { method: "POST", headers, body: "{}" }); return [r.status, (await r.json()).url]; };
    assert.equal((await manage())[0], 500, "no plan, nobody to open it for");
    await s.hook("subscription.active", sub({ id: "k", customer: { external_id: "deleted" } })); assert.deepEqual(await manage(), [200, "https://polar.example/9"]);
  } finally { s.done(); }
});

test("an account somebody still pays for can't be deleted, also not while a renewal is on its way", async () => {
  const s = await site();
  try {
    const headers = await signIn(s.db, "u4"), del = async () => (await s.get("/account/delete", { method: "POST", headers, body: JSON.stringify({ confirm: "u4@example.com" }) })).status;
    await s.hook("subscription.active", sub({ metadata: { echo_user: "u4" },  current_period_end: iso(T - 900) })); assert.equal(await del(), 409, "the paid time is over, the renewal's message isn't here yet");
    await s.hook("subscription.canceled", sub({ metadata: { echo_user: "u4" },  cancel_at_period_end: true })); assert.equal(await del(), 409);
    await s.hook("subscription.canceled", sub({ metadata: { echo_user: "u4" },  cancel_at_period_end: true, current_period_end: iso(T - 900) })); assert.equal(await del(), 200, "cancelled and over");
  } finally { s.done(); }
});

test("Polar has a bad moment: the prices stay; and nobody can ask it without end", async () => {
  let how = "ok";
  const s = await site((p) => (how === "down" ? new Response("", { status: 503 }) : p.includes("products") ? Response.json(how === "empty" ? {} : { items: [{ ...product(250), name: "x", prices: [{ amount_type: "fixed", price_amount: 495, price_currency: "eur" }] }] }) : Response.json({ customer_portal_url: "https://polar.example" }))), real = Date.now;
  const list = async () => { const r = await s.get("/plans"); return [r.status, ((await r.json()).plans || []).length]; };
  try {
    how = "ok"; Date.now = () => real() + 3600e3; assert.deepEqual(await list(), [200, 1]);
    for (const [bad, later] of [["down", 7200e3], ["empty", 9000e3]]) {
      how = bad; Date.now = () => real() + later; assert.deepEqual(await list(), [200, 1], bad);
      const before = s.asked.length; await list(); assert.equal(s.asked.length, before, "not asked again right away");
    }
    how = "ok"; Date.now = real;
    const headers = await signIn(s.db, "u2"), codes = []; for (let i = 0; i < 32; i++) codes.push((await s.get("/portal", { method: "POST", headers, body: "{}" })).status);
    assert.deepEqual([codes[29], codes[30], codes[31]], [200, 429, 429]);
  } finally { Date.now = real; s.done(); }
});

test("the nightly comparison says what differs and changes nothing", async () => {
  const t = 1_800_000_000, there = (o) => ({ id: "a", created_at: iso(t - 9 * DAY), modified_at: iso(t - 9 * DAY), current_period_end: iso(t + 9 * DAY), product: product(250), ...o });
  const here = (o) => ({ paid_sub: "a", paid_gb: 250, paid_until: t + 9 * DAY, paid_ends: 0, polar_at: (t - 9 * DAY) * 1000, ...o }), d = (a, b) => differences(a, b, t).map((x) => x.what);
  assert.deepEqual(d([there()], [here()]), []); assert.deepEqual(d([there({ cancel_at_period_end: true })], [here({ paid_ends: t + 9 * DAY })]), []);
  assert.deepEqual(d([there()], []), ["pays for 250 GB and has no plan here"]); assert.deepEqual(d([there({ cancel_at_period_end: true })], []), [], "ends by itself"); assert.deepEqual(d([there({ product: product(1000) })], [here()]), ["pays for 1 TB, has 250 GB here"]);
  assert.deepEqual(d([there({ cancel_at_period_end: true })], [here()]), ["is cancelled at Polar, renews here"]); assert.deepEqual(d([there()], [here({ paid_ends: t + 9 * DAY })]), ["renews at Polar, is cancelled here"]);
  assert.deepEqual(d([there()], [here({ paid_until: t })]), ["has another end date here"]); assert.deepEqual(d([], [here()]), ["has 250 GB here, and nothing runs at Polar"]);
  assert.deepEqual(d([there({ modified_at: iso(t - 60) })], []), [], "bought a minute ago"); assert.deepEqual(d([], [here({ polar_at: (t - 60) * 1000 })]), []); assert.deepEqual(d([there({ product: { metadata: {} } })], []), [], "another product");
  const s = await site();
  try {
    await s.get("/health"); await s.hook("subscription.active", sub());
    const now = T + 2 * DAY, full = (items, max = 1) => async (_e, _m, path) => { s.asked.push(path); return { items, pagination: { max_page: max } }; };
    const lost = [there({ id: "x", created_at: iso(T - DAY), modified_at: iso(T - DAY) })], ours = sub({ modified_at: iso(T - DAY) });
    assert.equal(await comparePolar(s.env, full([ours]), now), null);
    assert.match((await comparePolar(s.env, full([ours, ...lost]), now)).more, /^x pays for 250 GB and has no plan here\. /); assert.equal(await comparePolar(s.env, full([ours, ...lost]), now + 60), null, "once a week");
    assert.match(s.asked.at(-1), /status=active&status=trialing&status=past_due&limit=100&page=1$/);
    let page = 0; await comparePolar(s.env, async () => ({ items: page++ ? [ours] : lost, pagination: { max_page: 2 } }), now + 120); assert.equal(page, 2, "all pages");
    // no answer, half an answer and a token without the right: said, and nobody is called a difference
    assert.match((await comparePolar(s.env, async () => { throw new Error("polar 403"); }, now)).more, /subscriptions:read/); assert.equal(await comparePolar(s.env, async () => { throw new Error("polar 403"); }, now), null);
    assert.match((await comparePolar(s.env, async () => ({}), now)).more, /weren't compared/);
    assert.equal(s.has().plan, "250 GB");
    s.db.exec("UPDATE users SET paid_sub = NULL, paid_gb = 0 WHERE id = 'u2'"); assert.match((await comparePolar(s.env, full([]), now + 7 * DAY)).more, /s1 has .* here, and nothing runs at Polar/, "a plan without its own columns");
  } finally { s.done(); }
});

test("what stays of a plan each month", () => {
  assert.deepEqual([[495, 1], [400, 12], [232, 3], [1900, 1]].map(([c, m]) => (monthOf(c, { months: m, cents: c, tax: -1, fee: -1 }).left / 100).toFixed(2)), ["3.14", "2.90", "1.54", "13.46"]);
});

test("VAT and Polar's fee come from the payment, not from a guess", async () => {
  const left = (c, p) => { const m = monthOf(c, p); return [m.vat, m.fee, m.left].map((x) => Math.round(x)).concat(m.realVat, m.realFee); };
  assert.deepEqual(left(495, { months: 1, cents: 495, tax: 0, fee: 82 }), [0, 82, 413, true, true], "a buyer without VAT");
  assert.deepEqual(left(495, { months: 1, cents: 402, tax: 93, fee: -1 }), [93, 82, 320, true, false], "23 %, the fee not known yet");
  assert.deepEqual(left(232, { months: 3, cents: 565, tax: 130, fee: 95 }), [43, 32, 157, true, true], "one fee for three months");
  assert.deepEqual(left(1900, { months: 1, cents: 672, tax: 168, fee: 105 }), [380, 174, 1347, true, false], "the last payment was only the difference of a switch");
  assert.deepEqual(left(495, null), [99, 82, 314, false, false], "no payment here");
  const taxOf = (subtotal_amount, net_amount, tax_amount, discount_amount = 0) => realOf({ subtotal_amount, net_amount, tax_amount, discount_amount }).tax;
  assert.deepEqual([taxOf(495, 402, 93), taxOf(495, 495, 40), taxOf(495, 495, 0), taxOf(1000, 640, 160, 200), taxOf(1000, 800, 60, 200)], [93, 0, 0, 160, 0], "inside the price, on top in the US, none, and both with a discount");
  assert.deepEqual(realOf({ currency: "eur", tax_amount: 0, platform_fee_amount: 116, platform_fee_currency: "usd" }), { tax: 0, fee: 100 });
  assert.deepEqual([realOf({}), realOf({ tax_amount: null, platform_fee_amount: 0 }), realOf({ tax_amount: 5, platform_fee_amount: 9, platform_fee_currency: "xyz" })], [{ tax: -1, fee: -1 }, { tax: -1, fee: -1 }, { tax: 5, fee: -1 }]);
  const s = await site(), row = () => { const r = s.db.prepare("SELECT tax, fee, gone FROM supporters WHERE id = 'o1'").get(); return r && Object.values(r); };
  try {
    await s.hook("order.updated", order({ tax_amount: 99, platform_fee_amount: 82 })); assert.equal(row(), undefined, "an update makes no payment");
    await s.hook("order.paid", order({ tax_amount: 99, platform_fee_amount: 0 })); assert.deepEqual(row(), [99, -1, 0]);
    await s.hook("order.updated", order({ tax_amount: 99, platform_fee_amount: 82 })); assert.deepEqual(row(), [99, 82, 0], "the fee came later");
    await s.hook("order.updated", order({ tax_amount: 0, platform_fee_amount: 900 })); assert.deepEqual(row(), [99, 82, 0], "what is known stays");
    await s.hook("subscription.active", sub());
    const m = (await (await s.get("/admin/stats", { headers: { "x-admin-key": s.env.ADMIN_KEY, "cf-connecting-ip": "203.0.113.97" } })).json()).money;
    assert.deepEqual([m.gross_month, m.net_month, m.off], [4.95, 3.14, { vat: 0.99, fee: 0.82, vat_real: 1, vat_none: 0, fee_real: 1 }]);
  } finally { s.done(); }
});
