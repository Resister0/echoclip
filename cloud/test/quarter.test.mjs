// Plans paid every 3 months: Polar has no quarter, it says "month" with a count of 3. Everything that reads the interval - the price
// list, the stats, the years badge, the thank-you page and the cards on /pricing - and the page while there is no such plan yet.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MONTHS, intervalOf } from "../src/interval.js";
import { planFacts } from "../src/thanks.js";
import { SIZES, planName } from "../src/planstate.js";
import { orderEvent, paidMonths } from "../src/badges.js";
import { LOOKS } from "../src/interest.js";
import * as P from "../site/planprice.js";
import { choice, wanted } from "../site/buyplan.js";
import { listOf } from "../site/pricelook.js";
import { signIn, testSite } from "./testsite.mjs";

// a product as Polar's API 2026-10 sends it (the fields we read, and a few we don't)
const product = (id, gb, interval, count, cents) => ({ id, name: `Echo Cloud ${gb} GB`, recurring_interval: interval, recurring_interval_count: count, is_recurring: true, is_archived: false, metadata: { quota_gb: gb },
  prices: [{ id: "pr_" + id, amount_type: "fixed", price_amount: cents, price_currency: "eur", is_archived: false }] });
const ITEMS = [product("y250", 250, "year", 1, 4795), product("q250", 250, "month", 3, 1395), product("q50", 50, "month", 3, 695), product("m250", 250, "month", 1, 495), product("w250", 250, "week", 2, 195), product("h250", 250, "month", 6, 2500)];

/// console.log lines while f runs
async function logged(f) { const out = [], log = console.log; console.log = (...a) => out.push(a.join(" ")); try { await f(); } finally { console.log = log; } return out; }

test("one word for each interval, from the product or the subscription", async () => {
  assert.equal(intervalOf({ recurring_interval: "month", recurring_interval_count: 1 }), "month");
  assert.equal(intervalOf({ recurring_interval: "month", recurring_interval_count: 3 }), "quarter");
  assert.equal(intervalOf({ recurring_interval: "year", recurring_interval_count: 1 }), "year");
  assert.equal(intervalOf({ recurring_interval: "year" }), "year", "no count = every one");
  // a subscription without the count: its product knows it
  assert.equal(intervalOf({ recurring_interval: "month" }, ITEMS[1]), "quarter");
  assert.equal(intervalOf({ recurring_interval: "month", recurring_interval_count: null }, null), "month");
  assert.equal(intervalOf({ recurring_interval: "month", recurring_interval_count: 1 }, ITEMS[1]), "month", "the first one that says both");
  const none = await logged(() => { for (const x of [null, {}, { recurring_interval: null, recurring_interval_count: null }]) assert.equal(intervalOf(x), null); });
  assert.deepEqual(none, [], "paid once is nothing to report");
  const odd = await logged(() => { for (let i = 0; i < 3; i++) assert.equal(intervalOf({ recurring_interval: "day", recurring_interval_count: 10 }), null); });
  assert.deepEqual(odd, ["polar: a plan with an interval we don't have: 10 day"], "said once");
  assert.equal(MONTHS.quarter, 3);
});

test("the server: the price list, what a subscription pays a month, and the gift of 50 GB", async () => {
  const { get, db, env } = await testSite(), real = globalThis.fetch;
  Object.assign(env, { POLAR_TOKEN: "x", POLAR_WEBHOOK_SECRET: "whsec_plain" });
  globalThis.fetch = async (u) => {
    const path = new URL(String(u)).pathname;
    if (path === "/v1/products/") return Response.json({ items: ITEMS });
    if (path === "/v1/products/q50") return Response.json(ITEMS[2]);
    throw new Error("not expected: " + path);
  };
  let n = 0;
  const hook = async (type, data) => {
    const body = JSON.stringify({ type, data }), id = "m" + ++n, ts = Math.floor(Date.now() / 1000);
    const key = await crypto.subtle.importKey("raw", new TextEncoder().encode("whsec_plain"), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
    const sig = btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(`${id}.${ts}.${body}`)))));
    const r = await get("/polar/webhook", { method: "POST", body, headers: { "content-type": "application/json", "webhook-id": id, "webhook-timestamp": String(ts), "webhook-signature": `v1,${sig}` } });
    assert.equal(r.status, 202);
  };
  const sub = (o) => ({ id: "sub_q", status: "active", amount: 1395, currency: "eur", recurring_interval: "month", recurring_interval_count: 3, current_period_end: "2027-03-24T00:00:00Z", customer: { external_id: "u2" }, product: ITEMS[1], ...o });
  const paid = async (o) => { await hook("subscription.updated", sub(o)); return { ...db.prepare("SELECT plan, quota_bytes AS q, sub_cents AS c FROM users WHERE id = 'u2'").get() }; };
  try {
    const { plans } = await (await get("/plans")).json();
    assert.deepEqual(plans.map((p) => `${p.gb} ${p.interval} ${p.price}`), ["50 quarter 6.95", "250 month 4.95", "250 quarter 13.95", "250 year 47.95"], "a week or half a year isn't for sale");

    assert.deepEqual(await paid({}), { plan: "250 GB", q: 250e9, c: 465 });
    assert.equal((await paid({ recurring_interval_count: undefined })).c, 465, "no count on the subscription: the product's");
    assert.equal((await paid({ recurring_interval_count: 1, amount: 495, product: ITEMS[3] })).c, 495);
    assert.equal((await paid({ recurring_interval: "year", recurring_interval_count: 1, amount: 4795, product: ITEMS[0] })).c, 400);
    assert.equal((await paid({ discount: { duration: "forever", type: "percentage", basis_points: 10000 } })).c, 0, "a 100 % code");
    // only the product's number: the product is asked for, its count too
    assert.deepEqual(await paid({ amount: 695, recurring_interval_count: undefined, product: undefined, product_id: "q50" }), { plan: "50 GB", q: 50e9, c: 232 });
    // an interval we don't have: they paid, so they have it, and the stats say "unknown" and not a wrong sum
    assert.deepEqual(await paid({ recurring_interval: "week", recurring_interval_count: 2, amount: 195, product: ITEMS[4] }), { plan: "250 GB", q: 250e9, c: -1 });

    const headers = await signIn(db, "u1");
    const me = async () => (await (await get("/me", { headers })).json()).plan;
    const give = (gb) => get("/admin/premium", { method: "POST", headers: { "content-type": "application/json", "x-admin-key": "k".repeat(32) }, body: JSON.stringify({ who: "u1@example.com", gb, days: 0 }) });
    assert.equal((await give(50)).status, 200); assert.equal(await me(), "50 GB");
    const no = await give(75); assert.equal(no.status, 400); assert.match(await no.text(), /Pick 50 GB, 250 GB, 500 GB, 1 TB/);
  } finally { globalThis.fetch = real; }
});

test("a payment for 3 months counts 3 months for the years badge", async () => {
  const months = async (o) => { let got; const env = { DB: { prepare: () => ({ bind: (...a) => ({ run: async () => { got = a[6]; return { meta: { changes: 1 } }; } }) }) } };
    await orderEvent(env, "order.paid", { id: "o", net_amount: 1395, billing_reason: "subscription_cycle", ...o }, async () => ""); return got; };
  assert.equal(await months({ product: ITEMS[1] }), 3);
  assert.equal(await months({ product: ITEMS[3] }), 1);
  assert.equal(await months({ product: ITEMS[0] }), 12);
  assert.equal(await months({ product: { metadata: { quota_gb: 250 } }, subscription: { recurring_interval: "month", recurring_interval_count: 3 } }), 3);
  assert.equal(await months({ product: ITEMS[5] }), 0, "an interval we don't have");
});

test("switching a plan doesn't count its months twice", () => {
  const D = 86400, at = (day) => 1_796_000_000 + day * D, m = (...list) => paidMonths(list.map(([day, months]) => ({ at: at(day), months })));
  const near = (got, want) => assert.ok(Math.abs(got - want) < 0.2, `${got}, not about ${want}`);
  near(m([0, 3], [0.01, 3]), 3);                          // 50 GB, then 250 GB ten minutes later: one 3 months
  near(m([0, 3], [40, 3], [91, 3]), 6);                   // a switch in the middle, then the next payment on the old day
  near(m([0, 1], [10, 12]), 12.3);                        // monthly to yearly after 10 days
  near(m([0, 12], [61, 1], [92, 1]), 4);                  // yearly to monthly after 2 months: the rest of the year was given back as credit
  near(m([0, 3], [1, 3], [2, 3], [3, 3]), 3);
  // the usual payments are whole months, short and long ones and a day late or early
  const months = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334].map((d) => [d, 1]);
  assert.equal(m(...months), 12); assert.equal(m(...months.slice(0, 11)), 11);
  assert.equal(m([0, 12], [365, 12]), 24); assert.equal(m([0, 3], [89, 3], [181, 3], [274, 3]), 12);
  assert.equal(m([0, 1], [200, 1]), 2, "a break between two plans adds nothing");
  assert.equal(m([0, 12], [5, 0]), 12, "a payment of unknown length changes nothing"); assert.equal(m(), 0);
  assert.equal(m([91, 3], [0, 3]), 6, "in any order");
});

test("the thank-you page says every 3 months", () => {
  const billed = (p) => planFacts({ status: "succeeded", total_amount: 695, currency: "eur", created_at: "2026-12-24T10:00:00Z", product: p }, planName).rows.find((r) => r[0] === "Billed")[1];
  assert.equal(billed(ITEMS[2]), "Every 3 months"); assert.equal(billed(ITEMS[3]), "Every month"); assert.equal(billed(ITEMS[0]), "Once a year");
  assert.ok(!billed(ITEMS[4]));
});

// ----- the page -----
const T = (s) => s, money = (p) => "€" + (p.price % 1 ? p.price.toFixed(2) : p.price);
const html = readFileSync(new URL("../site/pricing.html", import.meta.url), "utf8");

test("what a card says, by the switch", () => {
  const all = P.byCard([["month", 4.95], ["quarter", 13.95], ["year", 47.95], ["week", 1]].map(([interval, price]) => ({ gb: 250, interval, price, currency: "eur" })).concat({ gb: 50, interval: "quarter", price: 6.95, currency: "eur" }));
  const say = (gb, picked) => { const every = P.shows(all[gb], picked), t = P.priceText(all[gb], every, T, money); return `${every}: ${t.words[0]}${t.big} ${t.words[1]}|${t.small}`; };
  assert.equal(say(250, "month"), "month: €4.95 a month|");
  assert.equal(say(250, "quarter"), "quarter: €13.95 every 3 months|€4.65 a month");
  assert.equal(say(250, "year"), "year: €47.95 a year|€4 a month");
  for (const k of ["month", "quarter", "year"]) assert.equal(say(50, k), "quarter: €6.95 every 3 months|€2.32 a month", "50 GB has one price");
  assert.deepEqual(P.priceText(all[50], "quarter", (s) => s.replace("{price} every 3 months", "3か月ごとに {price}"), money).words, ["3か月ごとに", ""], "a language that says the price last");
  assert.equal(P.hasQuarter(all), true); assert.equal(P.hasQuarter(P.byCard([{ gb: 250, interval: "month", price: 4.95 }])), false);
});

/// just enough of a page for the cards: the real page's own numbers, no layout
function page() {
  const el = (o = {}) => { const on = {}, cls = new Set(); return Object.assign(Object.create({ get text() { return this.kids.map((k) => (typeof k === "string" ? k : k.textContent)).join("").replace(/\s+/g, " ").trim(); } }), { dataset: {}, hidden: false, attrs: {}, kids: [],
    classList: { toggle: (c, v) => (v ? cls.add(c) : cls.delete(c)), add: (c) => cls.add(c), has: (c) => cls.has(c), contains: (c) => cls.has(c) },
    addEventListener: (k, f) => { on[k] = f; }, click: () => on.click({ preventDefault() { } }), scrollIntoView() { }, setAttribute(k, v) { this.attrs[k] = v; }, getAttribute(k) { return this.attrs[k]; }, toggleAttribute(k, v) { if (v) this.attrs[k] = ""; else delete this.attrs[k]; }, replaceChildren(...k) { this.kids = k; } }, o); };
  const cards = [...html.matchAll(/<div class="plan[^"]*"([^>]*)data-gb="(\d+)"[\s\S]*?<div class="price"([^>]*)>/g)].map((m) => {
    const price = el({ dataset: Object.fromEntries([...m[3].matchAll(/data-(\w+)="([^"]+)"/g)].map((x) => [x[1], x[2]])) });
    const of = { ".price": price, ".tag": el({ textContent: "" }), ".ec-buy": el({ attrs: { href: "/signin" } }) };
    return el({ dataset: { gb: m[2] }, hidden: / hidden/.test(m[1]), querySelector: (q) => of[q], price, tag: of[".tag"], buy: of[".ec-buy"] });
  });
  const tabs = ["month", "quarter", "year"].map((k) => el({ dataset: { int: k } })), room = el();
  const all = el({ querySelectorAll: () => cards, querySelector: () => room }), msg = el({ hidden: true });
  const byId = { plans: all, "plan-1000": cards.at(-1), "buy-msg": msg };
  globalThis.document = { documentElement: { lang: "en" }, getElementById: (id) => byId[id], querySelectorAll: (q) => (q.startsWith(".toggle") ? tabs : cards), createElement: () => el(), dispatchEvent: () => true };
  return { all, msg, cards, tabs, room, card: (gb) => cards.find((c) => c.dataset.gb === String(gb)), on: () => tabs.find((t) => t.classList.has("on")).dataset.int, seen: () => cards.filter((c) => !c.hidden).map((c) => c.dataset.gb).join(" ") };
}
const withPlans = async (answer, f) => { const real = globalThis.fetch; globalThis.fetch = async () => (answer === "down" ? new Response("", { status: 503 }) : Response.json({ plans: answer })); try { await f(); } finally { globalThis.fetch = real; delete globalThis.document; } };
const LIST = [[50, "quarter", 6.95], [250, "month", 4.95], [250, "quarter", 13.95], [250, "year", 47.95], [500, "month", 9.95], [500, "quarter", 27.95], [500, "year", 95.95], [1000, "month", 19], [1000, "quarter", 53.95], [1000, "year", 189]].map(([gb, interval, price]) => ({ gb, interval, price, currency: "eur" }));

test("the page as it loads is the page after the prices came: nothing moves", async () => {
  assert.deepEqual([...html.matchAll(/data-gb="(\d+)"/g)].map((m) => +m[1]), SIZES);
  await withPlans(LIST, async () => {
    const p = page(), c = P.priceCards(T, "en"), at = () => [p.on(), p.seen(), ...p.cards.map((x) => x.price.text)].join(" | "), first = at();
    // the same words as in the file, before any script ran
    const said = [...html.matchAll(/<div class="price" [^>]*>(.*?)<\/div>/g)].map((m) => m[1].replace(/<[^>]+>/g, ""));
    assert.deepEqual(p.cards.map((x) => x.price.text), said);
    await c.ready; assert.equal(at(), first);
    assert.equal(first, "quarter | 50 250 500 | €6.95 every 3 months€2.32 a month | €13.95 every 3 months€4.65 a month | €27.95 every 3 months€9.32 a month | €53.95 every 3 months€17.98 a month");
    p.tabs[0].click(); assert.equal(p.card(250).price.text, "€4.95 a month"); assert.equal(p.card(250).dataset.every, "month");
    assert.equal(p.card(50).price.text, "€6.95 every 3 months€2.32 a month"); assert.equal(p.card(50).dataset.every, "quarter", "its button buys what it shows");
    p.room.click(); assert.equal(p.seen(), "50 250 500 1000"); assert.equal(p.room.attrs["aria-expanded"], "true");
    p.room.click(); assert.equal(p.seen(), "50 250 500"); assert.equal(p.room.attrs["aria-expanded"], "false");
    c.more(); assert.equal(p.seen(), "50 250 500 1000");
  });
});

test("no 3-month plans for sale: the page from before them", async () => {
  const older = LIST.filter((p) => p.interval !== "quarter");
  await withPlans(older, async () => {
    const p = page(), c = P.priceCards(T, "en"); await c.ready;
    assert.deepEqual([p.on(), p.seen(), p.tabs[1].hidden, p.room.hidden, p.all.classList.has("before")], ["month", "250 500 1000", true, true, true]);
    assert.deepEqual(p.cards.slice(1).map((x) => x.price.text), ["€4.95 / month", "€9.95 / month", "€19 / month"]);
    p.tabs[2].click(); assert.equal(p.card(250).price.text, "€47.95 / year");
    c.pick("quarter"); assert.equal(p.on(), "year", "an address that asks for 3 months changes nothing");
  });
  // a choice made before the answer came stays
  await withPlans(older, async () => { const p = page(), c = P.priceCards(T, "en"); c.pick("year"); await c.ready; assert.equal(p.on(), "year"); });
  // no answer: the page's own prices stay
  for (const answer of ["down", []]) await withPlans(answer, async () => { const p = page(), c = P.priceCards(T, "en"); await c.ready; assert.equal(p.on(), "quarter"); assert.equal(p.card(50).price.text, "€6.95 every 3 months€2.32 a month"); });
});

/// buyplan.js on that page: me = the account that's signed in, search = the address's "?...". Gives the page and what was asked of the server
let runs = 0;
async function opened(me, search = "", plans = LIST) {
  const real = globalThis.fetch, asked = [], p = page();
  Object.assign(globalThis, { window: {}, location: { search, pathname: "/pricing", href: "" }, history: { replaceState() { } }, localStorage: { getItem: () => "site_x", removeItem() { } } });
  globalThis.fetch = async (path, o = {}) => { asked.push(path); if (o.body) asked.push(o.body);
    return Response.json(path === "/me" ? me : path === "/checkout" ? { url: "https://polar.sh/checkout/x" } : path === "/portal" ? { url: "https://polar.sh/portal/x" } : { plans }); };
  const wait = () => new Promise((r) => setTimeout(r, 20));
  try { await import(`../site/buyplan.js?${++runs}`); await wait(); return { p, asked, wait, went: () => globalThis.location.href, press: async (b) => { b.click(); await wait(); } }; }
  finally { opened.done = () => { globalThis.fetch = real; for (const k of ["document", "window", "location", "history", "localStorage"]) delete globalThis[k]; }; }
}
const WITH_ID = LIST.map((p) => ({ ...p, id: `${p.gb}-${p.interval}` }));

test("somebody who comes signed in: their plan is marked and leads to Polar's page, 1 TB is open when it's theirs", async () => {
  try {
    let x = await opened({ plan: "250 GB", paid: true }, "", WITH_ID);
    assert.deepEqual(x.p.cards.map((c) => c.buy.textContent), ["Switch to 50 GB", "Change or cancel", "Switch to 500 GB", "Switch to 1 TB"]);
    assert.deepEqual(x.p.cards.map((c) => c.tag.textContent), ["", "Your plan", "", ""]);
    assert.equal(x.p.seen(), "50 250 500");
    await x.press(x.p.card(250).buy); assert.equal(x.went(), "https://polar.sh/portal/x"); assert.ok(!x.asked.includes("/checkout"));
    x = await opened({ plan: "1 TB", paid: true }, "", WITH_ID);
    assert.equal(x.p.seen(), "50 250 500 1000"); assert.equal(x.p.card(1000).tag.textContent, "Your plan"); assert.equal(x.p.card(1000).buy.textContent, "Change or cancel");
    // the page opens on what they pay, and the same size paid another way only says so in small
    x = await opened({ plan: "500 GB", paid: true, every: "year" }, "", WITH_ID);
    assert.equal(x.p.on(), "year"); assert.deepEqual(x.p.cards.map((c) => c.tag.textContent), ["", "", "Your plan", ""]); assert.ok(!x.p.card(250).classList.has("best"));
    x.p.tabs[0].click(); assert.equal(x.p.card(500).tag.textContent, "You have this size"); assert.equal(x.p.card(500).buy.textContent, "Change how you pay");
  } finally { opened.done(); }
});

test("the plan in the address is bought, only the way it's sold", async () => {
  try {
    const ids = (x) => x.asked.filter((a) => a.startsWith("{")).map((a) => JSON.parse(a).product_id);
    const free = { plan: "free", paid: false };
    for (const [search, want, seen] of [["?buy=50-quarter", ["50-quarter"]], ["?buy=250-month", ["250-month"]], ["?buy=250-year", ["250-year"]], ["?buy=1000-year", ["1000-year"], "50 250 500 1000"], ["?buy=50-month", []], ["", []]]) {
      const x = await opened(free, search, WITH_ID);
      assert.deepEqual(ids(x), want, search); if (seen) assert.equal(x.p.seen(), seen);
    }
    // an address for 3 months while there is no such plan: the page shows what there is and buys nothing
    let x = await opened(free, "?buy=250-quarter", WITH_ID.filter((p) => p.interval !== "quarter")); assert.deepEqual(ids(x), []); assert.equal(x.p.on(), "month");
    // the button of 50 GB buys its one plan, whatever the switch says
    x = await opened(free, "", WITH_ID); x.p.tabs[2].click(); await x.press(x.p.card(50).buy); assert.deepEqual(ids(x), ["50-quarter"]);
    x = await opened(free, "", WITH_ID); x.p.tabs[2].click(); await x.press(x.p.card(500).buy); assert.deepEqual(ids(x), ["500-year"]);
  } finally { opened.done(); }
});

test("a 50 GB account, the address, and what is counted", () => {
  const go = (me) => SIZES.map((gb) => { const c = choice(me, gb); return (c.mine ? "*" : "") + c.go; }).join(" ");
  assert.equal(go({ plan: "50 GB", paid: true }), "*polar switch switch switch");   // the others lead to /change-plan since 24 Dec 2026
  assert.deepEqual([50, 250].map((gb) => choice({ plan: "50 GB", paid: true }, gb).label), ["Change or cancel", "Switch to {size}"]);
  assert.equal(go({ plan: "50 GB", paid: true, gift: true, until: 0 }), "*manage card card card");
  assert.equal(go({ plan: "250 GB", paid: true, gift: true, until: 0 }), "none *manage card card");
  assert.deepEqual(wanted("?buy=50-quarter"), { gb: 50, interval: "quarter" });
  for (const k of ["plan-50", "get-50", "get-quarter", "quarter"]) assert.ok(LOOKS[k], k);
  assert.deepEqual(listOf(new Set(["plan-50"]), new Set()), ["plan-50", "any-plan"]);
  assert.ok(listOf(new Set(["get-50", "quarter"]), new Set()).includes("b-quarter"));
});
