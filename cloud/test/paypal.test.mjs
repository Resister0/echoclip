// Tips from PayPal: what counts as one, what was paid back, the 31-day windows, and what the page gets when PayPal says no.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { tipSums, windows, tips, FIRST } from "../src/paypal.js";

const NOW = Date.UTC(2027, 1, 10) / 1000;
const row = (id, code, value, day, more = {}) => ({ transaction_info: { transaction_id: id, transaction_event_code: code, transaction_status: "S",
  transaction_initiation_date: `${day}T12:00:00+0000`, transaction_amount: { currency_code: "EUR", value: String(value) }, ...more } });
const fee = (v) => ({ fee_amount: { currency_code: "EUR", value: String(v) } });

test("tips are counted after PayPal's fee, the last 30 days apart", () => {
  assert.deepEqual(tipSums([row("A", "T0013", "5.00", "2026-12-18", fee("-0.52")), row("B", "T0006", "10.00", "2027-02-01", fee("-0.69"))], NOW),
    { got: { EUR: { month: 9.31, total: 13.79 } }, given: { EUR: { month: 10, total: 15 } }, n: 2 });
});

test("a tip turned into kroner counts as the kroner that landed", () => {
  const dkk = row("D", "T0200", "18.02", "2027-02-01", { paypal_reference_id: "A" }); dkk.transaction_info.transaction_amount.currency_code = "DKK";
  const rows = [row("C", "T0200", "-2.51", "2027-02-01", { paypal_reference_id: "A" }), dkk, row("A", "T0013", "3.00", "2027-02-01", fee("-0.49"))];
  assert.deepEqual(tipSums(rows, NOW), { got: { DKK: { month: 18.02, total: 18.02 } }, given: { EUR: { month: 3, total: 3 } }, n: 1 });
  // the whole balance changed by hand later points at no tip: the euros stay
  assert.deepEqual(tipSums([rows[2], row("H", "T0201", "-2.51", "2027-02-03")], NOW).got, { EUR: { month: 2.51, total: 2.51 } });
});

test("money out, payouts, conversions and open payments aren't tips", () => {
  assert.deepEqual(tipSums([
    row("A", "T0006", "-12.00", "2027-02-01"),          // something bought with the account
    row("B", "T0001", "40.00", "2027-02-01"),           // a payout
    row("C", "T0200", "40.00", "2027-02-01"),           // a currency conversion
    row("D", "T0400", "-40.00", "2027-02-01"),          // to the bank
    row("E", "T0006", "5.00", "2027-02-01", { transaction_status: "P" }),
    {},
  ], NOW), { got: {}, given: {}, n: 0 });
});

test("a tip that was paid back is gone, half of one counts half", () => {
  assert.deepEqual(tipSums([
    row("A", "T0006", "5.00", "2027-02-01", fee("-0.50")), row("R", "T1107", "-5.00", "2027-02-02", { paypal_reference_id: "A", ...fee("0.50") }),
    row("B", "T0006", "10.00", "2027-02-01"), row("S", "T1107", "-4.00", "2027-02-02", { paypal_reference_id: "B" }),
    row("X", "T1107", "-9.00", "2027-02-02", { paypal_reference_id: "not a tip" }),
  ], NOW), { got: { EUR: { month: 6, total: 6 } }, given: { EUR: { month: 6, total: 6 } }, n: 1 });
});

test("currencies stay apart", () => {
  const usd = row("B", "T0006", "3.00", "2027-02-01"); usd.transaction_info.transaction_amount.currency_code = "USD";
  assert.deepEqual(Object.keys(tipSums([row("A", "T0006", "5.00", "2027-02-01"), usd], NOW).got), ["EUR", "USD"]);
});

test("the windows cover every second and none is over 31 days", () => {
  const w = windows(FIRST, NOW);
  assert.equal(w[0][0], FIRST); assert.equal(w.at(-1)[1], NOW);
  for (let i = 0; i < w.length; i++) { assert.ok(w[i][1] - w[i][0] <= 31 * 86400); if (i) assert.equal(w[i][0], w[i - 1][1]); }
});

function db() {
  const d = new DatabaseSync(":memory:");
  const wrap = (sql) => { const st = d.prepare(sql); let a = []; const q = { bind: (...x) => { a = x; return q; }, first: async () => st.get(...a) ?? null, run: async () => st.run(...a) }; return q; };
  return { prepare: wrap, batch: async (qs) => { for (const q of qs) await q.run(); } };
}
const withFetch = async (f, go) => { const old = globalThis.fetch; globalThis.fetch = f; try { return await go(); } finally { globalThis.fetch = old; } };
const answer = (status, j) => ({ ok: status < 300, status, json: async () => j });

test("not set up, switched off at PayPal, and working", async () => {
  assert.deepEqual(await tips({}, null, NOW), { state: "off", missing: ["PAYPAL_LIVE_ID", "PAYPAL_LIVE_SECRET"], test: false });
  // the test keys alone count nothing, and the page says which one is still missing
  assert.deepEqual(await tips({ PAYPAL_SANDBOX_ID: "x", PAYPAL_LIVE_ID: "y" }, null, NOW), { state: "off", missing: ["PAYPAL_LIVE_SECRET"], test: true });
  const env = { DB: db(), PAYPAL_LIVE_ID: "id", PAYPAL_LIVE_SECRET: "s" };
  const no = await withFetch(async (u) => (String(u).includes("oauth2") ? answer(200, { access_token: "t" }) : answer(403, { name: "NOT_AUTHORIZED" })), () => tips(env, null, NOW));
  assert.equal(no.state, "error"); assert.match(no.why, /Transaction Search/);
  let asked = 0;
  const yes = async (u) => { asked++; return String(u).includes("oauth2") ? answer(200, { access_token: "t" }) : answer(200, { transaction_details: String(u).includes("2026-12-01") ? [row("A", "T0006", "5.00", "2026-12-18")] : [], total_pages: 1 }); };
  // after a no it's left alone for 5 minutes
  assert.equal((await withFetch(yes, () => tips(env, null, NOW + 60))).state, "error"); assert.equal(asked, 0);
  const ok = await withFetch(yes, () => tips(env, null, NOW + 301));
  assert.deepEqual(ok, { state: "ok", sums: { got: { EUR: { month: 0, total: 5 } }, given: { EUR: { month: 0, total: 5 } }, n: 1 }, age: 0 });
  const before = asked;
  await withFetch(yes, () => tips(env, null, NOW + 361));
  assert.equal(asked, before, "asked once an hour");
});

test("the page never waits for PayPal, not the first time and not when it's down", async () => {
  const env = { DB: db(), PAYPAL_LIVE_ID: "id", PAYPAL_LIVE_SECRET: "s" }, jobs = [], ctx = { waitUntil: (p) => jobs.push(p) };
  let asked = 0, open_;
  const gate = new Promise((r) => { open_ = r; });
  const slow = async (u) => { asked++; await gate; return String(u).includes("oauth2") ? answer(200, { access_token: "t" }) : answer(200, { transaction_details: [], total_pages: 1 }); };
  await withFetch(slow, async () => {
    assert.deepEqual(await tips(env, ctx, NOW), { state: "loading" });   // PayPal hasn't said a word yet
    open_(); await Promise.all(jobs);
    assert.equal((await tips(env, ctx, NOW + 60)).state, "ok");
  });
  // the day after PayPal is down: the old sums at once, with the reason next to them, and it's left alone for 5 minutes
  asked = 0;
  await withFetch(async () => { asked++; return answer(500, {}); }, async () => {
    const day = NOW + 86400, first = await tips(env, ctx, day);
    assert.equal(first.state, "ok"); assert.equal(first.age, 86400);
    await Promise.all(jobs);
    assert.match((await tips(env, ctx, day + 60)).why, /500/);
    assert.equal(asked, 1);
    await tips(env, ctx, day + 400); await Promise.all(jobs);
    assert.equal(asked, 2);
  });
});
