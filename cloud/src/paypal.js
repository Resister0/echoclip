// Tips in the admin page's money numbers. They go to PayPal, not Polar (pricing page), so the server asks PayPal for the
// account's payments and adds them up. Only sums are kept (statcache.js, an hour): no names, no single payments.
// PayPal answers 31 days at a time and is up to 3 hours behind. It needs the live app's PAYPAL_LIVE_ID and
// PAYPAL_LIVE_SECRET, with "Transaction Search" switched on in that app. Without them the page says so.
import { peek, remake } from "./statcache.js";

const API = "https://api-m.paypal.com";
const DAY = 86400;
/// the tip link went up in December 2026, nothing before it is a tip
export const FIRST = Date.UTC(2026, 11, 1) / 1000;

/// [from, to] pairs of at most 30 days that cover everything since `first`
export function windows(first, nowS) {
  const out = [];
  for (let a = first; a < nowS; a += 30 * DAY) out.push([a, Math.min(nowS, a + 30 * DAY)]);
  return out;
}

const num = (x) => { const n = Number(x && x.value); return Number.isFinite(n) ? n : 0; };

/// PayPal's rows -> { got, given, n }, both { EUR: { month, total } }: given = what people sent, got = what landed in the
/// account. Small tips lose a lot on the way: PayPal takes a fixed fee on each one, and turns euros into kroner at its
/// own rate. That exchange is a pair of rows of its own (T02xx: euros out, kroner in) pointing at the payment, so its
/// kroner are what is counted. A payment is T00xx with money coming in (T0001 is a payout); one that was paid back
/// (T11xx, T12xx, pointing at it) counts for nothing.
export function tipSums(rows, nowS) {
  const t = rows.map((r) => r.transaction_info || {}).filter((x) => x.transaction_id);
  const code = (x) => String(x.transaction_event_code || ""), cur = (x) => String((x.transaction_amount || {}).currency_code || "EUR");
  const paid = new Map(), of = new Map(); // of = a payment's or its refund's id -> the payment
  const add = (p, x) => { p.got[cur(x)] = (p.got[cur(x)] || 0) + num(x.transaction_amount) + num(x.fee_amount); };
  for (const x of t) {
    if (!/^T00/.test(code(x)) || code(x) === "T0001" || !["S", "V"].includes(x.transaction_status) || num(x.transaction_amount) <= 0) continue;
    const p = { cur: cur(x), given: num(x.transaction_amount), got: {}, at: Date.parse(x.transaction_initiation_date || "") / 1000 || 0 };
    add(p, x); paid.set(x.transaction_id, p); of.set(x.transaction_id, p);
  }
  for (const x of t) {
    const p = /^T1[12]/.test(code(x)) && paid.get(x.paypal_reference_id);
    if (!p || num(x.transaction_amount) >= 0) continue;
    p.given += num(x.transaction_amount); add(p, x); of.set(x.transaction_id, p);
  }
  for (const x of t) { const p = /^T02/.test(code(x)) && of.get(x.paypal_reference_id); if (p) add(p, x); }
  const out = { got: {}, given: {}, n: 0 };
  const put = (k, c, v, p) => {
    const o = (out[k][c] = out[k][c] || { month: 0, total: 0 });
    o.total += v; if (p.at > nowS - 30 * DAY) o.month += v;
  };
  for (const p of paid.values()) {
    if (p.given <= 0.005) continue;
    out.n++; put("given", p.cur, p.given, p);
    for (const [c, v] of Object.entries(p.got)) if (Math.abs(v) > 0.005) put("got", c, v, p);
  }
  for (const k of ["got", "given"]) for (const o of Object.values(out[k])) { o.month = Math.round(o.month * 100) / 100; o.total = Math.round(o.total * 100) / 100; }
  return out;
}

async function ask(url, init) {
  const r = await fetch(url, { ...init, signal: AbortSignal.timeout(8000) });
  if (r.ok) return r.json();
  const j = await r.json().catch(() => ({}));
  const word = String(j.name || j.error || "").slice(0, 60);
  throw new Error(r.status === 403 ? "Transaction Search isn't switched on in the PayPal app yet (PayPal needs up to 9 hours after that)"
    : r.status === 401 ? "PayPal doesn't know this app ID and secret" : `PayPal answered ${r.status}${word ? ` ${word}` : ""}`);
}

async function read(env, nowS) {
  const { access_token: tok } = await ask(`${API}/v1/oauth2/token`, {
    method: "POST", body: "grant_type=client_credentials",
    headers: { authorization: "Basic " + btoa(`${env.PAYPAL_LIVE_ID}:${env.PAYPAL_LIVE_SECRET}`), "content-type": "application/x-www-form-urlencoded" },
  });
  const iso = (s) => new Date(s * 1000).toISOString().replace(/\.\d+Z$/, "Z");
  const rows = [];
  for (const [a, b] of windows(FIRST, nowS)) {
    for (let page = 1, pages = 1; page <= pages && page <= 20; page++) {
      const q = new URLSearchParams({ start_date: iso(a), end_date: iso(b), fields: "transaction_info", page_size: "500", page: String(page) });
      const j = await ask(`${API}/v1/reporting/transactions?${q}`, { headers: { authorization: `Bearer ${tok}` } });
      rows.push(...(j.transaction_details || []));
      pages = Number(j.total_pages) || 1;
    }
  }
  return tipSums(rows, nowS);
}

/// PayPal is asked once an hour, and never while the page waits (22 Dec 2026: each call may take 8 s, and two in a row held up
/// the whole admin page). The page gets the sums from last time; what went wrong is kept too, and PayPal gets 5 minutes' peace.
/// { state: "off", missing: the keys not set yet, test: the sandbox's are } | { state: "loading" } the first time |
/// { state: "error", why } | { state: "ok", sums, age, why: only when the sums are over 6 h old because PayPal says no }
export async function tips(env, ctx, nowS = Math.floor(Date.now() / 1000)) {
  if (!env.PAYPAL_LIVE_ID || !env.PAYPAL_LIVE_SECRET) return { state: "off", missing: ["PAYPAL_LIVE_ID", "PAYPAL_LIVE_SECRET"].filter((k) => !env[k]), test: !!env.PAYPAL_SANDBOX_ID };
  try {
    let [k, no] = await Promise.all([peek(env, "tips", nowS), peek(env, "tips:no", nowS)]);
    if (no && k && k.age <= no.age) no = null;   // it worked again since
    if ((!k || k.age >= 3600) && !(no && no.age < 300)) {
      const job = remake(env, "tips", () => read(env, nowS), nowS).catch((e) => remake(env, "tips:no", async () => String((e && e.message) || e).slice(0, 160), nowS));
      if (ctx && ctx.waitUntil) ctx.waitUntil(job); else { await job; return tips(env, { waitUntil() { } }, nowS); }
    }
    if (k) return { state: "ok", sums: k.v, age: k.age, ...(no && k.age > 6 * 3600 ? { why: no.v } : {}) };
    return no ? { state: "error", why: no.v } : { state: "loading" };
  } catch (e) {
    return { state: "error", why: String((e && e.message) || e).slice(0, 160) };
  }
}
