// Switching a paid plan on /change-plan: POST /plan/switch { product_id } says what the change costs, the same call with ok = what the page
// showed does it. The amount is always Polar's own. Whatever isn't the plain case (cancelled, refused card, a discount, an answer I don't know) opens Polar's
// page instead, where every change is possible. The plan itself is written by the webhook (polarhook.js), never here.

import { MONTHS } from "./interval.js";
import { offPolar, planName } from "./planstate.js";
import { isOff } from "./switches.js";

/// how Polar bills a change (its setting "Proration") -> our word: now = charged at once, bill = goes on the next bill, later = the plan changes with the next bill
const WHEN = { invoice: "now", prorate: "bill", next_period: "later" };
const secs = (d) => Math.floor(Date.parse(d || "") / 1000) || 0;
const code = (e) => Number((/^polar (\d{3})$/.exec(String(e && e.message)) || [])[1]) || 0;
const whole = (...n) => n.every((x) => Number.isSafeInteger(x));

/// the day a period of so many months from t ends, as Polar counts: the 31st becomes the last day of a shorter month
export function after(t, months) {
  const d = new Date(t * 1000), day = d.getUTCDate();
  d.setUTCDate(1); d.setUTCMonth(d.getUTCMonth() + months);
  d.setUTCDate(Math.min(day, new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 0)).getUTCDate()));
  return Math.floor(d / 1000);
}

/// What the amount is made of, in cents: { add: the new plan, off: what's left of the old one, tax, credit }, or null when Polar's list doesn't add up to it
function sums(pre, net) {
  const list = Array.isArray(pre.prorations) ? pre.prorations.map((p) => p && p.amount) : [], sum = (f) => list.filter(f).reduce((a, x) => a + x, 0);
  const add = sum((x) => x > 0), off = -sum((x) => x < 0), tax = pre.total_amount - net, credit = Math.max(0, -pre.applied_balance_amount);
  return list.length && whole(...list) && !pre.discount_amount && add - off === net && Math.max(0, add - off + tax - credit) === pre.due_amount ? { add, off, tax, credit } : null;
}

/// Polar's preview -> what the page shows, or null when it says something I don't know.
/// amount = cents to pay (now or with the next bill), left = cents of the old plan that pay for later bills
export function cost(pre, sub, to, every, nowS) {
  const when = WHEN[pre && pre.proration_behavior], end = secs(sub.current_period_end);
  if (!when || !end || !whole(pre.due_amount, pre.total_amount, pre.subtotal_amount, pre.discount_amount, pre.applied_balance_amount)) return null;
  if (when === "later") return { when, amount: 0, left: 0, sums: null, extra: null, next: end };   // Polar says nothing about tax there
  const total = pre.total_amount, net = pre.subtotal_amount - pre.discount_amount;
  return {
    when, amount: when === "now" ? pre.due_amount : Math.max(0, total), left: Math.max(0, -total), sums: when === "now" ? sums(pre, net) : null,
    extra: Math.abs(total) > Math.abs(net),   // tax comes on top of the prices there (US, Canada, India)
    next: to.interval === every ? end : after(nowS, MONTHS[to.interval]),   // another length starts a new period today
  };
}

/// is what the page showed still true? It may only have become cheaper
export const holds = (ok, c, price) => !!ok && ok.when === c.when && ok.price === price && whole(ok.amount) && c.amount <= ok.amount;

/// what the admin page counts (Pricing page > Changing a plan), day totals only: the price was shown, it changed (up = more space, down = less,
/// every = paid more or less often), the card was refused, sent on to Polar's page, no clear answer
export const COUNTED = ["sw-price", "sw-up", "sw-down", "sw-every", "sw-refused", "sw-polar", "sw-unsure"];

/// L = { polar, session, plans, payAsk, usage, badges, body, json, fail, now, count }
export function switchPlanRoutes(L) {
  const { json, fail } = L;
  return { "POST /plan/switch": async (req, env, url, user) => {
    const b = await L.body(req);
    if (!user.paid_sub || !user.polar_sub || offPolar(user)) return fail("You don't have a plan to switch. Load the page again.", 409);
    const list = await L.plans(env), to = list.find((x) => x.id === b.product_id);
    if (!to) return fail("That plan isn't available");
    if (!(await L.payAsk(user, env))) return fail("Too many tries, wait a while", 429);
    const own = await L.session(user, env), note = (k) => L.count(env, k).catch((e) => console.log("plan switch: not counted,", e && e.message));
    const page = async () => { await note("sw-polar"); return json({ url: own.customer_portal_url }); };
    // a bigger plan given by Echo counts before the paid one: switching would cost money and change nothing they can see
    const given = user.gift_gb > 0 && (!user.gift_until || user.gift_until > L.now()) ? user.gift_gb : 0;
    if (!own.token || given >= Math.min(to.gb, user.paid_gb) || await isOff(env, "plan_switch")) return page();
    const path = `/v1/customer-portal/subscriptions/${encodeURIComponent(user.paid_sub)}`, as = { token: own.token };
    const look = () => L.polar(env, "GET", path, null, as);
    /// where it stands, if it's the plan they asked for: on it, or changing to it with the next bill
    const there = (s) => (s.product_id === to.id ? { done: true, gb: to.gb, next: 0 }
      : s.pending_update && s.pending_update.product_id === to.id ? { done: true, gb: to.gb, next: secs(s.pending_update.applies_at || s.current_period_end) } : null);
    /// with the badges the page shows then; it has worked by now, so nothing here may turn it into an error
    const full = async (on) => ({ ...on, badges: on.next ? [] : await L.badges(env, user).catch((e) => (console.log("plan switch: badges,", e && e.message), [])) });

    let sub, pre;
    try {
      sub = await look();
      const on = there(sub);
      if (on) return json(await full(on));
      if (sub.status !== "active" || sub.cancel_at_period_end || sub.pause_at_period_end || sub.discount_id) return page();
      pre = await L.polar(env, "POST", `${path}/change-preview`, { product_id: to.id }, { ...as, version: "2027-01" });
    } catch (e) { console.log("plan switch: no price,", e && e.message); return page(); }
    const from = list.find((x) => x.id === sub.product_id), currency = String(sub.currency || "").toLowerCase(), price = Math.round(to.price * 100);
    const c = from && currency === String(to.currency).toLowerCase() ? cost(pre, sub, to, from.interval, L.now()) : null;
    if (!c) { console.log("plan switch: a price I can't read,", pre && pre.proration_behavior); return page(); }

    if (!holds(b.ok, c, price)) {
      if (!b.ok) await note("sw-price");
      const used = await L.usage(env, user), said = (p, cents) => ({ gb: p.gb, interval: p.interval, price: cents });
      return json({ ask: { ...c, price, currency, from: said(from, whole(sub.amount) && sub.amount > 0 ? sub.amount : Math.round(from.price * 100)), to: said(to, price), used, over: used > user.quota_bytes - (user.paid_gb - to.gb) * 1e9 }, again: !!b.ok, url: own.customer_portal_url });
    }
    const answer = async (on) => { await note(!on ? "sw-unsure" : to.gb > from.gb ? "sw-up" : to.gb < from.gb ? "sw-down" : "sw-every"); return json(on ? await full(on) : { unsure: true }); };
    try {
      // paying can take a while; giving up early would leave them guessing
      return await answer(there(await L.polar(env, "PATCH", path, { product_id: to.id }, { ...as, ms: 40000 })));
    } catch (e) {
      const no = code(e);
      if (no === 402 || no === 409) { await note("sw-refused"); return json({ refused: true, url: own.customer_portal_url }); }   // the card said no, or there is none. Polar leaves the plan as it was
      if (no >= 400 && no < 500) return page();
      console.log("plan switch: no answer for", planName(to.gb), e && e.message);
      const s = await look().catch(() => null);
      return answer(s && there(s));
    }
  } };
}
