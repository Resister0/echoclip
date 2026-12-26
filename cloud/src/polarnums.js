// What Polar knows about our plans and we don't, for the admin page's Money page: how many open the payment page and how many pay, who renews or
// cancels and the reason they picked, payments that failed, and payments somebody disputes at their bank. Only counts and sums are kept
// (statcache.js, an hour), no names, no cards. The token (POLAR_TOKEN) needs metrics:read, payments:read and disputes:read, and each part works
// without the others. Polar's own income numbers are in dollars, so income comes from the payments we keep (table supporters, paidreal.js).
import { asked } from "./statcache.js";
import { once } from "./tell.js";

const HOUR = 3600, DAY = 86400, WEEK = 7 * DAY;
/// nothing was for sale before
const FIRST = "2026-11-01";
const NUMS = { opened: "checkouts", paid: "succeeded_checkouts", fresh: "new_subscriptions", renewed: "renewed_subscriptions", cancelled: "canceled_subscriptions" };
/// the reasons somebody can pick when they cancel at Polar; one who picks none counts as "other" there
export const REASONS = ["too_expensive", "unused", "missing_features", "switched_service", "low_quality", "customer_service", "too_complex", "other"];

const dayOf = (s) => new Date(s * 1000).toISOString().slice(0, 10);
const secs = (d) => Math.floor(Date.parse(d || "") / 1000) || 0;

/// the last 12 months, oldest first: { list: [{ m: "2026-12", opened, paid, fresh, renewed, cancelled }], why: { reason: n } }
async function months(polar, nowS) {
  const d = new Date(nowS * 1000), year = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() - 11, 1)).toISOString().slice(0, 10);
  const q = new URLSearchParams({ start_date: year > FIRST ? year : FIRST, end_date: dayOf(nowS), interval: "month", timezone: "UTC" });
  for (const s of [...Object.values(NUMS), ...REASONS.map((r) => `canceled_subscriptions_${r}`)]) q.append("metrics", s);
  const j = await polar("GET", `/v1/metrics/?${q}`), why = {};
  if (!Array.isArray(j.periods)) throw new Error("Polar's answer has no months in it");
  const list = j.periods.map((p) => ({ m: String(p.timestamp).slice(0, 7), ...Object.fromEntries(Object.entries(NUMS).map(([k, s]) => [k, Number(p[s]) || 0])) }));
  for (const r of REASONS) { const n = j.periods.reduce((a, p) => a + (Number(p[`canceled_subscriptions_${r}`]) || 0), 0); if (n) why[r] = n; }
  return { list, why };
}

/// Payments that failed in the last 30 days, most first: [{ why: Polar's word, renew, n, saved }]. Somebody who tries three times on one payment
/// page is one, with the reason of the last try; saved = it worked in the end
export function failures(items, nowS) {
  const tries = new Map(), out = new Map();
  for (const p of items) {
    if (secs(p.created_at) < nowS - 30 * DAY) continue;
    const id = p.checkout_id || p.order_id || p.id;
    tries.set(id, [...(tries.get(id) || []), p]);
  }
  for (const l of tries.values()) {
    const bad = l.filter((p) => p.status === "failed").sort((a, b) => secs(b.created_at) - secs(a.created_at))[0];
    if (!bad) continue;
    const renew = bad.trigger ? bad.trigger !== "purchase" : !bad.checkout_id, why = String(bad.decline_reason || "").slice(0, 60), k = `${renew} ${why}`;
    const o = out.get(k) || { why, renew, n: 0, saved: 0 };
    o.n++; if (l.some((p) => p.status === "succeeded" && secs(p.created_at) >= secs(bad.created_at))) o.saved++;
    out.set(k, o);
  }
  return [...out.values()].sort((a, b) => b.n - a.n || (a.why < b.why ? -1 : 1));
}

async function failed(polar, nowS) {
  const items = [];
  for (let page = 1, last = 1; page <= last; page++) {
    const j = await polar("GET", `/v1/payments/?sorting=-created_at&limit=100&page=${page}`);
    if (!Array.isArray(j.items)) throw new Error("Polar's answer has no payments in it");
    items.push(...j.items);
    // newest first, so the list is long enough once it reaches back 30 days; 1,000 payments are plenty for a table of reasons
    if (!j.items.length || secs(j.items.at(-1).created_at) < nowS - 30 * DAY) break;
    last = Math.min(10, Number(j.pagination && j.pagination.max_page) || 1);
  }
  return failures(items, nowS);
}

/// { open: [{ id, status, cents, cur, why, due, at }], won, lost, prevented }: the ones that still run, the next to answer first
export function disputeSums(items) {
  const n = (s) => items.filter((d) => d.status === s).length;
  const open = items.filter((d) => ["needs_response", "early_warning", "under_review"].includes(d.status)).map((d) => ({ id: String(d.id), status: d.status, cents: (Number(d.amount) || 0) + (Number(d.tax_amount) || 0),
    cur: String(d.currency || "eur").toUpperCase(), why: String(d.reason || "").slice(0, 60), due: secs(d.evidence_due_by), at: secs(d.created_at) }));
  return { open: open.sort((a, b) => (a.due || Infinity) - (b.due || Infinity) || b.at - a.at), won: n("won"), lost: n("lost"), prevented: n("prevented") };
}

async function disputes(polar) {
  const j = await polar("GET", "/v1/disputes/?limit=100");
  if (!Array.isArray(j.items)) throw new Error("Polar's answer has no disputes in it");
  return disputeSums(j.items);
}

/// what our own payments left, by month: [{ m, cur, n, left, guess }], left in cents after VAT and Polar's fee, guess = for how many the fee is
/// worked out (6.5 % of the price + 0.50, as in paidreal.js) because Polar hasn't said it
async function income(env) {
  return (await env.DB.prepare(`SELECT strftime('%Y-%m', at, 'unixepoch') AS m, UPPER(COALESCE(currency, 'EUR')) AS cur, COUNT(*) AS n, SUM(fee <= 0) AS guess,
    ROUND(SUM(cents - CASE WHEN fee > 0 THEN fee ELSE (cents + CASE WHEN tax >= 0 THEN tax ELSE cents * 0.25 END) * 0.065 + 50 END)) AS left
    FROM supporters WHERE gone = 0 AND cents > 0 GROUP BY 1, 2 ORDER BY 1`).all()).results || [];
}

const RIGHT = { months: "metrics:read", failed: "payments:read", disputes: "disputes:read" };
// 403 = the right is missing, 401 = Polar no longer knows the token at all, and then buying a plan is broken too
const said = (right, e) => { const m = String((e && e.message) || e); return / 403$/.test(m) ? `the token has no ${right}` : / 401$/.test(m) ? "the token isn't accepted any more, so nobody can buy a plan either" : m; };

/// { months, failed, disputes: each { state: "loading" } | { state: "error", why } | { state: "ok", v, age, why? } (statcache.js), income }, or null
export async function polarNumbers(env, ctx, polar, nowS = Math.floor(Date.now() / 1000)) {
  if (!env.POLAR_TOKEN) return null;
  const ask = (m, p) => polar(env, m, p), part = (k, read) => asked(env, ctx, `polar:${k}`, HOUR, async () => { try { return await read(ask, nowS); } catch (e) { throw new Error(said(RIGHT[k], e)); } }, nowS);
  const [m, f, d, i] = await Promise.all([part("months", months), part("failed", failed), part("disputes", disputes), income(env).catch(() => null)]);
  return { months: m, failed: f, disputes: d, income: i };
}

const amount = (d) => `${(d.cents / 100).toFixed(2)} ${d.cur}`;
/// Once a night: a payment somebody disputes has a day to answer by, and after it the money is gone. Said when it's new and again three days before
/// that day; a new day to answer by is said again, as a bank can ask twice about one payment. `more` goes to the alert channel (nightly.js)
export async function disputesNight(env, polar, t = Math.floor(Date.now() / 1000)) {
  if (!env.POLAR_TOKEN) return null;
  let open;
  try { ({ open } = await disputes((m, p) => polar(env, m, p))); } catch (e) {
    return await once(env, "polar", `disputes ${Math.floor(t / WEEK)}`, t) ? { more: `disputed payments couldn't be read (${said(RIGHT.disputes, e)}), so nobody says when one needs an answer. Look at Polar > Sales > Disputes` } : null;
  }
  const out = [];
  for (const d of open) {
    if (d.status === "under_review") continue;
    const by = d.due ? `, answer by ${dayOf(d.due)}` : "", soon = d.due > t && d.due < t + 3 * DAY;
    if (await once(env, "polar", `dispute ${d.id} ${d.status} ${d.due}`, t)) out.push(`${d.status === "early_warning" ? "a bank warns that somebody may dispute" : "somebody disputes"} a payment of ${amount(d)}${by}`);
    else if (soon && await once(env, "polar", `dispute ${d.id} soon ${d.due}`, t)) out.push(`the disputed payment of ${amount(d)} still waits${by} if you haven't yet`);
  }
  return out.length ? { more: `${out.join("; ")}. Polar > Sales > Disputes` } : null;
}
