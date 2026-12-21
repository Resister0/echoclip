// The plan cards on /pricing: who gets which button, and where Echo's own buttons lead once plans can be paid with crypto.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { readFileSync } from "node:fs";
import { choice, sumOf, wanted } from "../site/buyplan.js";
import { digits } from "../site/signbox.js";
import { CLOSED, coinMonths, pickPage } from "../src/coinpay.js";
import { SWITCH_TABLES } from "../src/switches.js";

const go = (me, coin = true) => [250, 500, 1000].map((gb) => { const c = choice(me, gb, coin); return (c.mine ? "*" : "") + c.go; }).join(" ");

test("signed out everybody signs in first, a free account can buy any size", () => {
  assert.equal(go(null), "in in in");
  assert.equal(go({ plan: "free", paid: false }), "card card card");
});
test("who pays on Polar never gets a second checkout", () => {
  const me = { plan: "500 GB", paid: true, gift: false };
  assert.equal(go(me), "polar *polar polar");
  assert.equal(choice(me, 500, true).label, "Change or cancel");
  assert.equal(choice(me, 1000, true).label, "Switch to {size}");
});
test("time paid with crypto: longer or bigger with crypto, never a smaller one or a card next to the same size", () => {
  const me = { plan: "500 GB", paid: true, gift: true, coin: true, until: 1900000000 };
  assert.equal(go(me), "none *coin coin");
  assert.deepEqual([choice(me, 500, true).label, choice(me, 500, true, "month").label, choice(me, 1000, true, "month").label], ["Add a year", "Add 3 months", "Get {size}"]);
  for (const interval of ["month", "year"]) assert.equal(sumOf({ price: 4.95, interval }, true), Math.round(4.95 * 100) * (interval === "month" ? coinMonths(interval) : 1) / 100, "the box says what the server asks for");
  assert.equal(sumOf({ price: 4.95, interval: "month" }, false), 4.95);
  // crypto switched off later: only a bigger card plan is left
  assert.equal(go(me, false), "none *manage card");
});
test("a plan Echo gave: for good = only bigger ones, until a day = it can be kept", () => {
  assert.equal(go({ plan: "1 TB", paid: true, gift: true, until: 0 }), "none none *manage");
  assert.deepEqual([choice({ plan: "1 TB", paid: true, gift: true, until: 0 }, 250, true).label, choice({ plan: "1 TB", paid: true, gift: true, until: 0 }, 1000, true).label], ["In your plan", "See your plan"]);
  assert.equal(go({ plan: "250 GB", paid: true, gift: true, until: 0 }), "*manage card card");
  assert.equal(go({ plan: "250 GB", paid: true, gift: true, until: 1900000000 }), "*card card card");
});
test("the plan in the address", () => {
  assert.deepEqual(wanted("?buy=250-year"), { gb: 250, interval: "year" });
  assert.deepEqual(wanted("?buy=1000-month"), { gb: 1000, interval: "month" });
  for (const s of ["", "?buy=", "?buy=250", "?buy=250-week", "?buy=250-year%22", "?buy=99999-year"]) assert.equal(wanted(s), null, s);
});

test("Echo's plan buttons open our page only while crypto is a choice there", async () => {
  const sql = new DatabaseSync(":memory:"); for (const q of SWITCH_TABLES) sql.exec(q);
  const P = (q, a = []) => ({ bind: (...b) => P(q, b), first: async () => sql.prepare(q).get(...a) || null, all: async () => ({ results: sql.prepare(q).all(...a) }), run: async () => sql.prepare(q).run(...a) });
  const env = { DB: { prepare: (q) => P(q) }, NOWPAYMENTS_KEY: "x" };
  const app = new Request("https://echoclip.link/checkout", { headers: { authorization: "Bearer abc" } }), site = new Request("https://echoclip.link/checkout", { headers: { authorization: "Bearer site_abc" } });
  const year = { gb: 250, interval: "year" }, month = { gb: 250, interval: "month" };
  assert.equal(await pickPage({ ...env, FLAGS: "site_coins,site_coin_plans" }, app, year, false), "", "closed for good in the code");
  CLOSED.now = false;
  assert.equal(await pickPage(env, app, year, false), "", "closed: straight to Polar");
  assert.equal(await pickPage(env, app, year, true), "", "the owner too: plans by crypto would be real sales");
  // switches set as fixed flags: the ones in the table are kept for a minute
  assert.equal(await pickPage({ ...env, FLAGS: "site_coins" }, app, year, false), "", "tips open, plans still closed");
  const both = { ...env, FLAGS: "site_coins,site_coin_plans" };
  assert.equal(await pickPage(both, app, month, false), "/pricing?buy=250-month", "both open: for everybody");
  assert.equal(await pickPage(both, app, year, true, "card"), "", "a newer Echo has asked already");
  assert.equal(await pickPage(both, site, year, true), "", "the website has asked already");
  assert.equal(await pickPage({ ...both, NOWPAYMENTS_KEY: "" }, app, year, true), "", "no key, no crypto");
  CLOSED.now = true;
});
test("a pasted code keeps its digits", () => {
  assert.equal(digits(" 123 456\n"), "123456");
  assert.equal(digits("Code: 12-34-5678"), "123456");
});
test("every text of the boxes on /pricing is in the list that gets translated", () => {
  const site = (f) => readFileSync(new URL(`../site/${f}`, import.meta.url), "utf8");
  const list = new Set([...site("site.js").matchAll(/ECT\("((?:[^"\\]|\\.)*)"\)/g)].map((m) => m[1]));
  const said = [...site("signbox.js").matchAll(/\b(?:t|T|say)\(("[^)]*?|\w+ [?|][^)]*?)\)/g)].flatMap((m) => [...m[1].matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((x) => x[1])).filter(Boolean);
  assert.ok(said.length > 12, String(said.length));
  for (const s of said) assert.ok(list.has(s), s);
  // what the server answers there reads the same on both sides
  const srv = readFileSync(new URL("../src/index.js", import.meta.url), "utf8");
  for (const s of ["Wrong code", "Enter a valid email address", "Too many new Echo Cloud accounts from this network today - try again tomorrow"]) assert.ok(list.has(s) && srv.includes(`"${s}"`), s);
});
