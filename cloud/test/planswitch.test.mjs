// Switching a plan on /change-plan: what the page shows, and that nothing is charged that it didn't show. Polar is a stand-in here, the server is the real one.
import { test } from "node:test";
import assert from "node:assert/strict";
import { after, cost, holds } from "../src/planswitch.js";
import { readFileSync } from "node:fs";
import { words } from "../site/changeplan.js";
import { signIn, testSite } from "./testsite.mjs";

const DAY = 86400, NOW = Math.floor(Date.now() / 1000), iso = (t) => new Date(t * 1000).toISOString();
const PRODUCTS = [["p250q", 250, "month", 3, 1395], ["p500q", 500, "month", 3, 2795], ["p500y", 500, "year", 1, 9595], ["p50q", 50, "month", 3, 695]]
  .map(([id, gb, recurring_interval, recurring_interval_count, price_amount]) => ({ id, name: `${gb} GB`, metadata: { quota_gb: gb }, recurring_interval, recurring_interval_count, prices: [{ amount_type: "fixed", price_amount, price_currency: "eur" }] }));
const PRE = { proration_behavior: "invoice", subtotal_amount: 840, discount_amount: 0, net_amount: 672, tax_amount: 168, total_amount: 840, applied_balance_amount: 0, due_amount: 840, prorations: [{ label: "a", amount: 1607 }, { label: "b", amount: -767 }] };
const SUB = { id: "s1", amount: 1295, product_id: "p250q", status: "active", cancel_at_period_end: false, discount_id: null, currency: "eur", current_period_end: iso(NOW + 50 * DAY), pending_update: null };

/// one server for all: P = what the stand-in answers now, calls = what it was asked
const { get, db, env } = await testSite(), P = {}, calls = [];
env.POLAR_TOKEN = "org";
db.prepare("UPDATE users SET polar_sub='s1', paid_sub='s1', paid_gb=250, plan='250 GB', quota_bytes=250000000000, paid_every='quarter' WHERE id='u2'").run();
const headers = await signIn(db, "u2");
const reset = (o = {}) => { Object.assign(P, { sub: { ...SUB }, pre: { ...PRE }, patch: null, session: 200 }, o); calls.length = 0; db.prepare("DELETE FROM limits").run(); };
const real = globalThis.fetch;
globalThis.fetch = async (u, o = {}) => {
  const path = new URL(String(u)).pathname, m = o.method || "GET", out = (j, status = 200) => new Response(JSON.stringify(j), { status });
  if (path === "/v1/products/") return out({ items: PRODUCTS });
  if (path === "/v1/customer-sessions/") return P.session === 200 ? out({ token: "cust", customer_portal_url: "https://polar.sh/portal" }) : out({}, P.session);
  if (!path.startsWith("/v1/customer-portal/subscriptions/s1")) throw new Error("not expected: " + path);
  calls.push({ m, path, body: o.body && JSON.parse(o.body), auth: o.headers.authorization, version: o.headers["polar-version"] });
  if (path.endsWith("/change-preview")) return typeof P.pre === "number" ? out({}, P.pre) : out(P.pre);
  if (m === "GET") return typeof P.sub === "number" ? out({}, P.sub) : out(P.sub);
  if (typeof P.patch === "function") return P.patch();
  if (P.patch) return out({ error: "x" }, P.patch);
  P.sub = { ...P.sub, product_id: JSON.parse(o.body).product_id };
  return out(P.sub);
};
test.after(() => { globalThis.fetch = real; });
const post = async (b, h = headers) => { const r = await get("/plan/switch", { method: "POST", headers: h, body: JSON.stringify(b) }); return { status: r.status, ...(await r.json()) }; };
const paid = () => calls.filter((c) => c.m === "PATCH");
const OK = { when: "now", amount: 840, price: 2795 };

test("first only the price, with the customer's own session, and nothing changes", async () => {
  reset();
  const { ask, again, url } = await post({ product_id: "p500q" });
  assert.deepEqual(ask, { when: "now", amount: 840, left: 0, sums: { add: 1607, off: 767, tax: 0, credit: 0 }, extra: false, next: Math.floor(Date.parse(SUB.current_period_end) / 1000), price: 2795, currency: "eur",
    from: { gb: 250, interval: "quarter", price: 1295 }, to: { gb: 500, interval: "quarter", price: 2795 }, used: 0, over: false });   // their own old price, not the shop's
  assert.deepEqual([again, url, paid().length], [false, "https://polar.sh/portal", 0]);
  assert.ok(calls.every((c) => c.auth === "Bearer cust"));
  assert.equal(calls.find((c) => c.path.endsWith("change-preview")).version, "2027-01");
});
test("the button changes it once, to the plan that was shown", async () => {
  reset();
  const r = await post({ product_id: "p500q", ok: OK });
  assert.deepEqual([r.done, r.gb, r.next], [true, 500, 0]);
  assert.deepEqual(paid().map((c) => c.body), [{ product_id: "p500q" }]);
  // pressed again: it's there already
  assert.equal((await post({ product_id: "p500q", ok: OK })).done, true);
  assert.equal(paid().length, 1);
  // the account itself is the webhook's
  assert.equal(db.prepare("SELECT paid_gb FROM users WHERE id='u2'").get().paid_gb, 250);
});
test("the answer brings the badges, and trouble with those never hides that it worked", async () => {
  reset();
  const ids = (r) => r.badges.map((b) => b.id), ask = env.DB.prepare;
  assert.ok(ids(await post({ product_id: "p500q", ok: OK })).includes("premium"));
  reset();
  env.DB.prepare = (sql) => { if (/FROM supporters/.test(sql)) throw new Error("no answer"); return ask(sql); };
  try { const r = await post({ product_id: "p500q", ok: OK }); assert.deepEqual([r.status, r.done, r.badges], [200, true, []]); } finally { env.DB.prepare = ask; }
});
test("a higher price, another way of billing or a half answer never charges, it shows the window again", async () => {
  for (const ok of [{ ...OK, amount: 839 }, { ...OK, price: 2695 }, { ...OK, when: "later" }, {}, true, { ...OK, amount: "840" }, { ...OK, amount: null }]) {
    reset();
    const r = await post({ product_id: "p500q", ok });
    assert.deepEqual([!!r.ask, r.again, paid().length], [true, true, 0], JSON.stringify(ok));
  }
  reset({ pre: { ...PRE, due_amount: 839, total_amount: 839, subtotal_amount: 839 } });
  assert.equal((await post({ product_id: "p500q", ok: OK })).done, true, "cheaper by a cent is fine");
});
test("a refused card says so, and is asked once", async () => {
  for (const no of [402, 409]) {
    reset({ patch: no });
    const r = await post({ product_id: "p500q", ok: OK });
    assert.deepEqual([r.refused, r.url, paid().length], [true, "https://polar.sh/portal", 1]);
  }
});
test("no answer while paying: it looks, and never says try again", async () => {
  const cut = () => { throw new TypeError("network"); };
  reset({ patch: cut });
  assert.equal((await post({ product_id: "p500q", ok: OK })).unsure, true);
  reset({ patch: () => { P.sub = { ...P.sub, product_id: "p500q" }; return cut(); } });
  assert.equal((await post({ product_id: "p500q", ok: OK })).done, true);
  reset({ patch: () => { P.sub = 500; return new Response("{}", { status: 502 }); } });
  const r = await post({ product_id: "p500q", ok: OK });
  assert.deepEqual([r.unsure, paid().length], [true, 1]);
  reset({ patch: () => new Response(JSON.stringify(P.sub)) });
  assert.equal((await post({ product_id: "p500q", ok: OK })).unsure, true, "yes, but still the old plan");
});
// 24 Dec 2026: the admin page showed who pressed Get and nothing about a plan that was changed
test("the admin page's day totals: each step once, and trouble counting never stops a switch", async () => {
  const { COUNTED } = await import("../src/planswitch.js"), { LOOKS } = await import("../src/interest.js");
  const n = () => Object.fromEntries(db.prepare("SELECT k, SUM(n) AS n FROM stats WHERE k LIKE 'look:sw-%' GROUP BY k").all().map((r) => [r.k.slice(8), r.n]));
  const go = async (o, b) => { db.prepare("DELETE FROM stats").run(); reset(o); const r = await post(b); return [r, n()]; };
  assert.deepEqual((await go({}, { product_id: "p500q" }))[1], { price: 1 });
  assert.deepEqual((await go({}, { product_id: "p500q", ok: OK }))[1], { up: 1 });
  await post({ product_id: "p500q", ok: OK });
  assert.deepEqual(n(), { up: 1 }, "there already: not a second change");
  assert.deepEqual((await go({ sub: { ...SUB, product_id: "p500y" } }, { product_id: "p500q", ok: OK }))[1], { every: 1 });
  assert.deepEqual((await go({}, { product_id: "p50q", ok: { ...OK, price: 695 } }))[1], { down: 1 });
  assert.deepEqual((await go({}, { product_id: "p500q", ok: { ...OK, amount: 1 } }))[1], {}, "the price again isn't a second visit");
  assert.deepEqual((await go({ patch: 402 }, { product_id: "p500q", ok: OK }))[1], { refused: 1 });
  assert.deepEqual((await go({ pre: 500 }, { product_id: "p500q" }))[1], { polar: 1 });
  assert.deepEqual((await go({ patch: () => { throw new TypeError("network"); } }, { product_id: "p500q", ok: OK }))[1], { unsure: 1 });
  // a page can't send them
  for (const k of COUNTED) assert.ok(!(k in LOOKS), k);
  const ask = env.DB.prepare;
  env.DB.prepare = (sql) => { if (/INTO stats/.test(sql)) throw new Error("no answer"); return ask(sql); };
  try { assert.equal((await go({}, { product_id: "p500q", ok: OK }))[0].done, true); } finally { env.DB.prepare = ask; }
});
test("whatever isn't the plain case opens Polar's page and changes nothing", async () => {
  const subs = [{ cancel_at_period_end: true }, { status: "past_due" }, { status: "paused" }, { pause_at_period_end: true }, { discount_id: "d1" }, { currency: "usd" }, { product_id: "unknown" }, { current_period_end: null }];
  for (const o of [...subs.map((x) => ({ sub: { ...SUB, ...x } })), { sub: 404 }, { pre: 404 }, { pre: 403 }, { pre: 500 }, { pre: {} }, { pre: { ...PRE, proration_behavior: "reset" } }, { pre: { ...PRE, due_amount: "8.40" } }, { pre: { ...PRE, total_amount: undefined } }]) {
    reset(o);
    const r = await post({ product_id: "p500q", ok: OK });
    assert.deepEqual([r.url, r.ask, r.done, paid().length], ["https://polar.sh/portal", undefined, undefined, 0], JSON.stringify(o));
  }
  reset({ patch: 403 });
  assert.equal((await post({ product_id: "p500q", ok: OK })).url, "https://polar.sh/portal");
});
test("only somebody who pays can switch, and only to a plan that's for sale", async () => {
  reset();
  assert.equal((await post({ product_id: "nope" })).status, 400);
  assert.equal((await post({ product_id: "p500q" }, await signIn(db, "u4"))).status, 409);
  assert.equal((await post({ product_id: "p500q" }, { "content-type": "application/json" })).status, 401);
  assert.equal(calls.length, 0);
});
test("a smaller plan than what's stored is said before", async () => {
  reset({ pre: { ...PRE, subtotal_amount: -300, total_amount: -300, due_amount: 0, applied_balance_amount: 0 } });
  db.prepare("UPDATE users SET used_bytes = 72400000000, used_at = ? WHERE id='u2'").run(NOW + 60);
  const { ask } = await post({ product_id: "p50q" });
  assert.deepEqual([ask.amount, ask.left, ask.used, ask.over], [0, 300, 72400000000, true]);
  // the gigabytes from invites count
  db.prepare("UPDATE users SET quota_bytes = 275000000000 WHERE id='u2'").run();
  assert.equal((await post({ product_id: "p50q" })).ask.over, false);
  db.prepare("UPDATE users SET quota_bytes = 250000000000 WHERE id='u2'").run();
  db.prepare("UPDATE users SET used_bytes = 0 WHERE id='u2'").run();
});
test("the three ways Polar bills it", async () => {
  const to = { interval: "quarter" }, end = Math.floor(Date.parse(SUB.current_period_end) / 1000);
  assert.deepEqual(cost({ ...PRE, proration_behavior: "prorate" }, SUB, to, "quarter", NOW), { when: "bill", amount: 840, left: 0, sums: null, extra: false, next: end });
  assert.deepEqual(cost({ ...PRE, proration_behavior: "next_period" }, SUB, to, "quarter", NOW), { when: "later", amount: 0, left: 0, sums: null, extra: null, next: end });
  const c = (o) => cost({ ...PRE, ...o }, SUB, to, "quarter", NOW);
  assert.deepEqual([c({ total_amount: 1008, due_amount: 1008 }).extra, c({ total_amount: 1008, due_amount: 1008 }).sums.tax], [true, 168]);
  assert.equal(c({ applied_balance_amount: -240, due_amount: 600 }).sums.credit, 240);
  // a list that doesn't add up to the amount is left out, the amount stays
  for (const o of [{ prorations: [{ amount: 1000 }] }, { prorations: undefined }, { prorations: [{ amount: "8" }] }, { applied_balance_amount: 100, due_amount: 940 }]) assert.deepEqual([c(o).sums, c(o).amount], [null, o.due_amount || 840]);
  // paid more or less often = a new period from today
  assert.equal(cost(PRE, SUB, { interval: "year" }, "quarter", NOW).next, after(NOW, 12));
  assert.equal(iso(after(Date.parse("2026-11-30T10:00:00Z") / 1000, 3)).slice(0, 10), "2027-02-28");
  assert.equal(iso(after(Date.parse("2026-12-24T10:00:00Z") / 1000, 3)).slice(0, 10), "2027-03-24");
  // changing with the next bill: done, with its day, also when it's asked again
  reset({ pre: { ...PRE, proration_behavior: "next_period" }, patch: () => { P.sub = { ...P.sub, pending_update: { product_id: "p50q", applies_at: SUB.current_period_end } }; return new Response(JSON.stringify(P.sub)); } });
  for (let i = 0; i < 2; i++) { const r = await post({ product_id: "p50q", ok: { when: "later", amount: 0, price: 695 } }); assert.deepEqual([r.done, r.next], [true, end]); }
  assert.equal(paid().length, 1);
  assert.equal(holds({ when: "now", amount: 0, price: 1 }, { when: "now", amount: 0 }, 1), true);
});
test("a bigger plan given by Echo: nothing is sold that they couldn't see", async () => {
  reset(); db.prepare("UPDATE users SET gift_gb = 1000 WHERE id='u2'").run();
  assert.deepEqual([(await post({ product_id: "p500q", ok: OK })).url, paid().length], ["https://polar.sh/portal", 0]);
  db.prepare("UPDATE users SET gift_until = 5 WHERE id='u2'").run();
  assert.ok((await post({ product_id: "p500q" })).ask, "a given plan that is over doesn't count");
  db.prepare("UPDATE users SET gift_gb = 0, gift_until = 0 WHERE id='u2'").run();
});
test("what the page says", () => {
  const T = (s) => s, money = ({ price }) => "€" + price.toFixed(2), day = () => "12 February 2027", size = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`);
  const from = { gb: 250, interval: "quarter", price: 1395 }, to = { gb: 500, interval: "quarter", price: 2795 };
  const base = { when: "now", amount: 840, left: 0, sums: { add: 1607, off: 767, tax: 0, credit: 0 }, extra: false, next: 1, price: 2795, currency: "eur", from, to, used: 72.4e9, over: false };
  const w = (o) => words({ ...base, ...o }, T, money, day, size), bill = (x) => x.facts.at(-1)[1];
  assert.deepEqual(w({}), { title: "Switch to 500 GB", from: { size: "250 GB", price: "€13.95 every 3 months" }, to: { size: "500 GB", price: "€27.95 every 3 months" },
    bill: [["New plan until 12 February 2027", "€16.07"], ["What's left of your plan now", "−€7.67"]], today: "€8.40", note: "",
    facts: [["Space in Echo Cloud", "250 GB → 500 GB"], ["Your clips", "73 GB, all of it fits"], ["Extras for links and your profile", "Stay as they are"], ["Next bill", "€27.95 on 12 February 2027"]], over: null, go: "Pay €8.40 and switch" });
  assert.deepEqual(w({ amount: 966, extra: true, sums: { add: 1607, off: 767, tax: 168, credit: 42 } }).bill.slice(2), [["Tax", "€1.68"], ["Credit you have", "−€0.42"]]);
  assert.equal(bill(w({ extra: true })), "€27.95 on 12 February 2027 plus tax");
  const less = w({ amount: 0, left: 300, price: 695, to: { ...to, gb: 50, price: 695 }, sums: null, over: true });
  assert.deepEqual([less.today, less.go, less.note, bill(less), less.over[0]], ["€0.00", "Switch to 50 GB", "€3.00 of your plan is left. It pays for your next bills.", "€3.95 on 12 February 2027", "Your clips take 73 GB, more than 50 GB."]);
  assert.match(less.over[1], /After 30 days we delete the oldest/);
  assert.equal(less.facts.some(([k]) => k === "Your clips"), false);
  const bills = w({ when: "bill", sums: null });
  assert.deepEqual([bills.today, bills.note, bill(bills)], ["€0.00", "€8.40 goes on your next bill.", "€36.35 on 12 February 2027"]);
  const later = w({ when: "later", amount: 0, sums: null, extra: null });
  assert.deepEqual([later.note, bill(later)], ["Your plan changes on 12 February 2027. Until then it stays as it is.", "€27.95 on 12 February 2027 plus tax where it applies"]);
  assert.equal(w({ to: { ...to, gb: 250, interval: "year" }, amount: 0 }).go, "Change how you pay");
});
test("every text of the page is in the tables of the other languages", () => {
  const js = readFileSync(new URL("../site/changeplan.js", import.meta.url), "utf8").replace(/^\s*\/\/.*$/gm, ""), table = JSON.parse(readFileSync(new URL("../i18n/strings/live-da.json", import.meta.url), "utf8"));
  const said = [...js.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]).filter((x) => (/^[A-Z{].*[a-z}]/.test(x) && / |^Tax$/.test(x) && !/^(M\d|Bearer)/.test(x)) || /^plus tax/.test(x));
  assert.ok(said.length > 38, String(said.length));
  assert.deepEqual(said.filter((x) => !table[x]), []);
});
