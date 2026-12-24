// What Polar tells the server: POST /polar/webhook. A subscription event writes the paid plan into the account (planstate.js works out the
// plan from it), a payment goes into the badges' table (badges.js). Until 24 Dec 2026 a message the server couldn't use was only a line in the
// log, so somebody could have paid and got nothing without anybody knowing: those go to the alert channel now, with the subscription's number and no name.

import { orderEvent } from "./badges.js";
import { MONTHS, intervalOf } from "./interval.js";
import { PAID } from "./interest.js";
import { endPaid, planName, putPaid, settle } from "./planstate.js";
import { once, say } from "./tell.js";

const secs = (d) => Math.floor(Date.parse(d || "") / 1000) || 0;
const now = () => Math.floor(Date.now() / 1000);
/// the states in which somebody has what they paid for. past_due = the card was refused and Polar tries it again for three weeks
export const RUNNING = ["active", "trialing", "past_due"];

/// The Echo account a subscription or payment belongs to, or null. Our checkout writes the account that pressed Buy into the metadata, so that
/// one counts first: Polar keeps one customer per email address, and somebody who deleted their account and came back has the old number there.
export async function accountOf(env, o) {
  const ids = [o.metadata, o.subscription && o.subscription.metadata].map((m) => m && m.echo_user).concat(o.customer && o.customer.external_id);
  for (const id of new Set(ids.filter(Boolean).map(String))) {
    const u = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(id).first();
    if (u) return u;
  }
  return null;
}

/// What the subscription pays a month after discounts, in cents (the stats). A 100 % code = 0; a code for the first payment only counts at the full price.
/// An interval we don't have = -1, unknown: the plan runs, but no wrong sum
export function centsAMonth(s, product) {
  let cents = Number(s.amount) || 0;
  const dc = s.discount;
  if (dc && dc.duration !== "once") {
    if (dc.type === "percentage") cents = Math.round(cents * (1 - (Number(dc.basis_points) || 0) / 10000));
    else if (dc.type === "fixed") cents = Math.max(0, cents - (Number((dc.amounts && dc.amounts[String(s.currency || "eur").toLowerCase()]) ?? dc.amount) || 0));
  }
  if (cents <= 0) return cents;
  const every = intervalOf(s, product);
  return every ? Math.round(cents / MONTHS[every]) : -1;
}

/// a problem with one subscription, said once
async function tell(env, kind, id, text) {
  console.log("polar:", kind, id);
  if (await once(env, "polar", `${kind} ${id}`, now())) await say(env, fetch, "Echo payments", text);
}

/// One subscription event. L = { polar, freeBytes }. An error thrown here answers 500, and Polar sends the event again
export async function subscriptionEvent(env, type, s, sentAt, L) {
  const live = type !== "subscription.revoked" && RUNNING.includes(s.status), user = await accountOf(env, s);
  // a late retry of an older event must not undo a newer one ("active" after "revoked"): putPaid and endPaid check it while they write
  const at = Date.parse(s.modified_at || sentAt || "") || 0;
  const wrote = async (id, what) => { const p = await settle(env, id, L.freeBytes); console.log("polar:", type, id, what, "->", p && p.plan); };
  const over = async (id) => { if (await endPaid(env, id, at, s.id)) await wrote(id, "paid plan over"); };
  // whoever has this subscription's plan, also when its note names another account by now
  const others = ((await env.DB.prepare("SELECT id FROM users WHERE paid_sub = ?").bind(String(s.id)).all()).results || []).filter((u) => !user || u.id !== user.id);
  if (!live) { for (const u of user ? [user, ...others] : others) await over(u.id); return; }
  let product = s.product, gb = Number(product && product.metadata && product.metadata.quota_gb) || 0;
  if (!user) {
    // another product's, or a plan that ends by itself, needs nobody
    if (gb && !s.cancel_at_period_end) await tell(env, "no account", s.id, `Somebody pays for ${planName(gb)}, but the subscription ${s.id} belongs to no Echo account (deleted?). Look at it in Polar > Sales > Subscriptions: end it and refund the payment, or ask them for their account.`);
    return;
  }
  if (!gb && s.product_id) {
    // Polar is down: thrown on, so the event comes again. Polar says no: it will the next time too, and ten such answers in a row switch the whole webhook off
    product = await L.polar(env, "GET", `/v1/products/${encodeURIComponent(s.product_id)}`).catch((e) => { if (/polar 4(?!29)\d\d/.test(String(e && e.message))) return null; throw e; });
    gb = Number(product && product.metadata && product.metadata.quota_gb) || 0;
  }
  if (!gb) return tell(env, "no size", s.id, `The subscription ${s.id} runs on a product without quota_gb (or our token may not read it), so Echo can't give the space they pay for. Polar > Catalog > that product > Metadata: quota_gb = 50, 250, 500 or 1000. Then Settings > Webhooks > echo-cloud > the last event > Redeliver.`);
  // active until the paid period ends, also after cancelling
  const until = secs(s.current_period_end), ends = s.cancel_at_period_end ? until : 0;
  if (!(await putPaid(env, user.id, at, { sub: s.id, gb, until, ends, due: s.status === "past_due" ? secs(s.past_due_at) || now() : 0,
    every: intervalOf(s, product) || "", cents: centsAMonth(s, product), currency: String(s.currency || "eur").toUpperCase() }))) { console.log("polar: nothing to change", type, s.id); return; }
  await wrote(user.id, `paid ${planName(gb)}`);
  for (const u of others) await over(u.id);
  if (!ends && user.paid_sub && user.paid_sub !== s.id && user.paid_until > now() && !(user.paid_ends > 0))
    await tell(env, "second plan", s.id, `One account has two running subscriptions, ${user.paid_sub} and ${s.id}. Echo counts the one it heard of last. End the one they don't want in Polar, and look that Settings > Subscriptions > Allow multiple subscriptions is off.`);
}

/// A payment or a refund. true = the first payment of a plan
export async function paymentEvent(env, type, o, scramble) {
  const user = await accountOf(env, o), r = await orderEvent(env, type, o, scramble, user && user.id);
  // a refund gives the money back and nothing else: the plan goes on, and the next payment comes. Polar can be about to end it itself
  const sub = o.subscription_id || (o.subscription && o.subscription.id);
  if (r === "refunded" && user && sub && user.paid_sub === sub && !user.paid_ends)
    await tell(env, "refunded", o.id, `A payment was refunded, but the subscription ${sub} still renews. If they wanted to stop: Polar > Sales > Subscriptions > Cancel Subscription > Immediately.`);
  return r === "first";
}

/// POST /polar/webhook. L = { ok(req, env, raw), polar, freeBytes, scramble, bump }
export async function polarWebhook(req, env, L) {
  const answer = (o, status) => Response.json(o, { status });
  const raw = await req.text();
  // only a line in the log: anybody can send this, and an alert for it could be set off from outside. A secret that no longer fits shows
  // in the nightly comparison (polarnight.js), and Polar mails when it gives up on the address
  if (!(await L.ok(req, env, raw))) { console.log("polar: wrong signature"); return answer({ error: "bad signature" }, 403); }
  let ev;
  try { ev = JSON.parse(raw); } catch { return answer({ error: "bad json" }, 400); }
  const type = String((ev && ev.type) || ""), data = (ev && ev.data) || {};
  if (type.startsWith("order.")) { if (await paymentEvent(env, type, data, L.scramble)) await L.bump(env, PAID); }
  else if (type.startsWith("subscription.")) await subscriptionEvent(env, type, data, ev.timestamp, L);
  return answer({ ok: true }, 202);
}
