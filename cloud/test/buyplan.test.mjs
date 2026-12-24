// The plan cards on /pricing: who gets which button, and that Echo's own buttons lead to Polar, from old versions too.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { choice, wanted } from "../site/buyplan.js";
import { digits } from "../site/signbox.js";
import { signIn, testSite } from "./testsite.mjs";

const go = (me) => [250, 500, 1000].map((gb) => { const c = choice(me, gb); return (c.mine ? "*" : "") + c.go; }).join(" ");

test("signed out everybody signs in first, a free account can buy any size", () => {
  assert.equal(go(null), "in in in");
  assert.equal(go({ plan: "free", paid: false }), "card card card");
});
test("who pays on Polar never gets a second checkout", () => {
  const me = { plan: "500 GB", paid: true, gift: false };
  assert.equal(go(me), "switch *polar switch");
  assert.equal(choice(me, 500).label, "Change or cancel");
  assert.equal(choice(me, 1000).label, "Switch to {size}");
});
test("the same size paid more or less often is not marked as their plan", () => {
  const me = { plan: "250 GB", paid: true, gift: false, every: "quarter" }, at = (m, every, gb = 250) => { const c = choice(m, gb, every); return [c.mine, c.same, c.go, c.label]; };
  assert.deepEqual(at(me, "quarter"), [true, false, "polar", "Change or cancel"]);
  for (const every of ["month", "year"]) assert.deepEqual(at(me, every), [false, true, "switch", "Change how you pay"]);
  assert.deepEqual(at(me, "month", 500), [false, false, "switch", "Switch to {size}"]);
  // not known, or given by Echo: the size alone decides
  assert.equal(choice({ ...me, every: "" }, 250, "year").mine, true);
  assert.equal(choice({ plan: "250 GB", paid: true, gift: true, until: 0, every: "" }, 250, "year").mine, true);
});
test("a plan Echo gave: for good = only bigger ones, until a day = it can be kept", () => {
  assert.equal(go({ plan: "1 TB", paid: true, gift: true, until: 0 }), "none none *manage");
  assert.deepEqual([choice({ plan: "1 TB", paid: true, gift: true, until: 0 }, 250).label, choice({ plan: "1 TB", paid: true, gift: true, until: 0 }, 1000).label], ["In your plan", "See your plan"]);
  assert.equal(go({ plan: "250 GB", paid: true, gift: true, until: 0 }), "*manage card card");
  assert.equal(go({ plan: "250 GB", paid: true, gift: true, until: 1900000000 }), "*card card card");
});
test("the button does what the card says: the click asks with how often it's paid, like the drawing", () => {
  const js = readFileSync(new URL("../site/buyplan.js", import.meta.url), "utf8");
  assert.match(js, /const c = choice\(me, gb, interval\);/);
  assert.match(js, /c\.go === "switch"\) { look\("sw-press"\); location\.href = `\/change-plan\?to=\$\{gb\}-\$\{interval\}`/);
});
test("the plan in the address", () => {
  assert.deepEqual(wanted("?buy=250-year"), { gb: 250, interval: "year" });
  assert.deepEqual(wanted("?buy=1000-month"), { gb: 1000, interval: "month" });
  for (const s of ["", "?buy=", "?buy=250", "?buy=250-week", "?buy=250-year%22", "?buy=99999-year"]) assert.equal(wanted(s), null, s);
});

test("an Echo from 2.0.59 on still buys a plan: it asks for /coin first and says way = card", async () => {
  const { get, db, env } = await testSite(), made = [], real = globalThis.fetch;
  env.POLAR_TOKEN = "x";
  globalThis.fetch = async (u, o = {}) => {
    const path = new URL(String(u)).pathname, ok = (j) => new Response(JSON.stringify(j), { headers: { "content-type": "application/json" } });
    if (path === "/v1/products/") return ok({ items: [{ id: "p1", name: "250 GB", metadata: { quota_gb: 250 }, recurring_interval: "year", prices: [{ amount_type: "fixed", price_amount: 4950, price_currency: "eur" }] }] });
    if (path === "/v1/checkouts/") { made.push(JSON.parse(o.body)); return ok({ url: "https://polar.sh/checkout/x" }); }
    throw new Error("not expected: " + path);
  };
  try {
    const headers = { ...(await signIn(db, "u2", "app_u2")), "user-agent": "Echo/2.0.62" };
    // Echo reads anything but a good answer as "no crypto" and goes on with the plans
    assert.equal((await get("/coin", { headers })).status, 404);
    const me = await (await get("/me", { headers })).json();
    assert.deepEqual([me.plan, "coin" in me], ["free", false]);
    for (const body of [{ product_id: "p1", way: "card" }, { product_id: "p1" }]) {
      const r = await get("/checkout", { method: "POST", headers, body: JSON.stringify(body) });
      assert.deepEqual([r.status, (await r.json()).url], [200, "https://polar.sh/checkout/x"]);
    }
    assert.deepEqual(made.map((m) => m.external_customer_id), ["u2", "u2"]);
    assert.equal((await get("/thanks?coin=" + "0".repeat(32))).status, 200, "an old address opens the plain thank-you page");
  } finally { globalThis.fetch = real; }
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
test("the Early Premium badge under the plans is the real one, and its line goes on the day the badge does", async () => {
  const { BADGES, EARLY_SUPPORT } = await import("../src/badges.js"), { EARLY_UNTIL } = await import("../site/planprice.js");
  assert.equal(EARLY_UNTIL, EARLY_SUPPORT * 1000);
  const page = readFileSync(new URL("../site/pricing.html", import.meta.url), "utf8"), line = page.match(/<p class="ec-early".*<\/p>/)[0];
  const [, , drawing, colour] = BADGES.early_premium;
  assert.ok(line.includes(drawing) && line.includes(`--b:${colour}`) && line.includes("before 1 July 2027"));
});
