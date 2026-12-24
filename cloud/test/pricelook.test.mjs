// What the Echo Premium page counts (site/pricelook.js in the browser, src/interest.js on the server, admin-pages.js shows it)
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fromOf, listOf, reached } from "../site/pricelook.js";
import { LOOKS, lookKeys } from "../src/interest.js";
import { orderEvent } from "../src/badges.js";

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8");
const H = "echoclip.link", at = (p) => fromOf(`https://${H}${p}`, "", H);

test("where a visit came from is one word off the list, never the address", () => {
  for (const [p, want] of [["/", "home"], ["/da/", "home"], ["/da", "home"], ["/vs-medal", "compare"], ["/da/vs-medal.html", "compare"], ["/download", "download"], ["/links", "links"],
    ["/customize", "customize"], ["/settings", "settings"], ["/s/abc123", "link"], ["/a/xyz", "link"], ["/u/somebody", "community"], ["/clips/minecraft", "community"], ["/changelog", "page"], ["/linksome", "page"]])
    assert.equal(at(p), "from-" + want, p);
  assert.equal(fromOf("https://www.reddit.com/r/x", "", H), "from-web");
  assert.equal(fromOf("", "", H), "from-direct");
  assert.equal(fromOf("", "?from=echo", H), "from-echo");
  assert.equal(fromOf("https://discord.com/", "?buy=250-year", H), "from-buy");
  assert.equal(fromOf("", "?from=somebody@example.com", H), "from-direct");
});

test("a list says only what's new, and each part again once Get was pressed", () => {
  const seen = new Set(["view", "from-home", "x-song"]), done = new Set();
  assert.deepEqual(listOf(seen, done), ["view", "from-home", "x-song"]);
  assert.deepEqual(listOf(seen, done), []);
  seen.add("plan-250"); assert.deepEqual(listOf(seen, done), ["plan-250", "any-plan"]);
  seen.add("get-250"); seen.add("t-30");
  assert.deepEqual(listOf(seen, done), ["get-250", "t-30", "b-from-home", "b-x-song"]);
  assert.deepEqual(listOf(new Set(["view", "plan-free"]), new Set()), ["view", "plan-free"], "the free plan isn't a paid one");
});

test("the server takes the parts it knows, each once, and nobody can send a payment", () => {
  assert.deepEqual(lookKeys({ p: "/pricing", k: ["view", "view", "b-x-song", "b-nope", "me@example.com", "buy-paid", "b-buy-paid", "from-home"] }), ["view", "b-x-song", "from-home"]);
  assert.deepEqual(lookKeys({ p: "/download", k: ["view"] }), []);
  // everything one visit can say fits in one list
  const all = Object.keys(LOOKS); assert.ok(listOf(new Set(all), new Set()).length <= 120);
});

test("every part on the page and every step has its name in the list", () => {
  const html = read("../site/pricing.html"), buy = read("../site/buyplan.js"), js = read("../site/pricelook.js");
  const used = [...html.matchAll(/data-(?:look|seen)="([^"]+)"/g), ...js.matchAll(/"((?:t|from)-[a-z0-9]+)"/g), ...buy.matchAll(/"(buy-[a-z]+)"/g)].map((m) => m[1]).filter((k) => k !== "buy-msg");
  for (const k of new Set(used)) assert.ok(Object.hasOwn(LOOKS, k), k);
  for (const gb of html.matchAll(/data-gb="(\d+)"/g)) assert.ok(Object.hasOwn(LOOKS, "get-" + gb[1]), gb[1]);
});

test("paid = the first payment of a plan, once, not a renewal", async () => {
  const have = new Set(), env = { DB: { prepare: () => ({ bind: (id) => ({ run: async () => { const n = have.has(id) ? 0 : 1; have.add(id); return { meta: { changes: n } }; } }) }) } };
  const o = (id, why, cents = 300) => ({ id, billing_reason: why, net_amount: cents, product: { metadata: { quota_gb: 250 } } });
  const go = (x) => orderEvent(env, "order.paid", x, async () => "");
  assert.equal(await go(o("a", "subscription_create")), "first");
  assert.equal(await go(o("a", "subscription_create")), true, "Polar sent it twice");
  assert.equal(await go(o("b", "subscription_cycle")), true);
  assert.equal(await go(o("c", "subscription_create", 0)), false, "a 100 % code");
});

test("the admin page: steps, shares, and what buyers look at more than others stands out", () => {
  const src = read("../site/admin-pages.js"), part = src.slice(src.indexOf("let PRICE = null"), src.indexOf("function pricePick()"));
  const draw = (keys) => new Function("esc", "tile", "WSPAN", "site", `${part}; PRICE = site; return priceBody();`)(String, (k, v, s) => `[${k}|${v}|${s}]`, ["Today", "7 days", "30 days"], { looks: LOOKS, keys });
  const k = (o) => Object.fromEntries(Object.entries(o).map(([x, v]) => ["look:" + x, [0, 0, v]]));
  const out = draw(k({ view: 300, "from-home": 150, "from-links": 50, "b-from-home": 6, "b-from-links": 4, "any-plan": 100, "buy-on": 5, "buy-pay": 4, "buy-paid": 1, "get-year": 3, "get-quarter": 2, "get-month": 5, "get-50": 2, "sec-extras": 80, "b-sec-extras": 8, "x-song": 8, "b-x-song": 4, "x-1440": 40, "b-x-1440": 4 }));
  const row = (n) => out.match(new RegExp(`<tr[^>]*><td>${n}.*?</tr>`))[0].replace(/<[^>]+>/g, " ").replace(/\s+/g, " ").trim();
  assert.equal(row("Opened the page"), "Opened the page 200 100 %");
  assert.equal(row("Pressed Get"), "Pressed Get 10 5 %");
  assert.equal(row("Your own song"), "Your own song 8 10 % 50 %");
  assert.match(out, /<td class="n hl">50 %<\/td><\/tr><tr[^>]*><td>|<td class="n hl">50 %/);
  assert.match(out.match(/<td>Links in 1440p.*?<\/tr>/)[0], /<td class="n">50 %<\/td>$|<td class="n">50 %/, "looked at as much by everybody");
  assert.match(out, /3 of 10 picked yearly, 2 every 3 months/);
  assert.match(row("50 GB"), /^50 GB 0 0 % 2$/);
  assert.match(out, /<b>300 visits\.<\/b> 10 pressed Get, 1 paid\./);
  assert.match(out, /11 nobody looked at/, "extras without a visit are one line");
  assert.doesNotMatch(out, /Echo's own window/, "nobody came from there");
  // changing a plan: counted on the server, a share would mean nothing next to visits
  const sw = draw(k({ view: 9, "sw-press": 4, "sw-price": 3, "sw-up": 2, "sw-every": 1 }));
  assert.match(sw, /2 to more space, 0 to less, 1 to pay more or less often\./);
  assert.match(sw, /<td>Changed the plan<\/td>.*?<td class="n">3<\/td><td class="n pof"><\/td>/);
  // few buyers say nothing about what sells: no column, and no steps after the one nobody took
  const few = draw(k({ view: 184, "from-home": 3, "any-plan": 2, "sec-extras": 77, "x-1440": 15, "plan-250": 36 }));
  assert.match(few, /Nobody pressed Get\./); assert.doesNotMatch(few, /Buyers|Payment page opened/);
  assert.match(few, /Counted since 23 Dec: 3 visits so far, too few to trust\./);
  assert.match(draw({}), /Nothing counted in these days/); assert.doesNotMatch(draw({}), /NaN|undefined|Infinity/);
});

test("a section counts on a small phone too, where a third of it is taller than the screen", () => {
  assert.equal(reached(667 / 2295, 667, 667), true);
  assert.equal(reached(0.35, 300, 900), true);
  assert.equal(reached(0.1, 230, 667), false);
});
