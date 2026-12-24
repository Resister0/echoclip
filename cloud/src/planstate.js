// Echo Premium from two places at once: a plan somebody pays for on Polar and a plan given by hand (admin page).
// Each keeps its own columns (paid_* and gift_*); the plan an account has is always worked out from both of them here, so
// one ending never takes the other with it. Given 500 GB + bought 1 TB = 1 TB; the 1 TB cancelled and ended = back
// to the given 500 GB, not to free. A smaller paid plan never shrinks a bigger given one.
// The account columns everything else reads (plan, quota_bytes, polar_sub, plan_until, plan_ends) are written only by
// settle() below, from what settled() works out.

import { extraGb } from "./extra.js";

export const PLAN_COLUMNS = [
  // given by hand: GB (0 = none) and until when (0 = until taken away)
  ["gift_gb", "INTEGER NOT NULL DEFAULT 0"], ["gift_until", "INTEGER NOT NULL DEFAULT 0"],
  // paid on Polar: the subscription, its GB, the end of the paid period, and the day it stops when cancelled (0 = renews)
  ["paid_sub", "TEXT"], ["paid_gb", "INTEGER NOT NULL DEFAULT 0"], ["paid_until", "INTEGER NOT NULL DEFAULT 0"], ["paid_ends", "INTEGER NOT NULL DEFAULT 0"],
  // since when the card is refused (0 = all is well): Polar tries it again for three weeks, and paid_until is already the end of the time nobody paid for
  ["paid_due", "INTEGER NOT NULL DEFAULT 0"],
  // how often the paid plan is paid: "month", "quarter", "year" ('' = not known), so the plans page marks the right card
  ["paid_every", "TEXT NOT NULL DEFAULT ''"],
  // the free size this account was made with when it isn't today's: 10 GB until 1 Dec 2026, and the terms say they keep it (0 = today's)
  ["free_gb", "INTEGER NOT NULL DEFAULT 0"],
];
const TEN_UNTIL = Date.UTC(2026, 11, 2) / 1000;

/// a plan Polar knows nothing about: there is no subscription page to open and nothing to cancel there
export const offPolar = (user) => String((user && user.polar_sub) || "").startsWith("gift:");

// 6 Dec 2026: accounts from before kept a plan only in the shared columns - copy it into its own place once
export const PLAN_BACKFILL = [
  "UPDATE users SET gift_gb = CAST(ROUND(quota_bytes / 1e9) AS INTEGER), gift_until = plan_until WHERE polar_sub LIKE 'gift:%' AND gift_gb = 0",
  "UPDATE users SET plan_ends = plan_until WHERE polar_sub LIKE 'gift:%' AND plan_until > 0 AND plan_ends = 0",
  "UPDATE users SET paid_sub = polar_sub, paid_gb = CAST(ROUND(quota_bytes / 1e9) AS INTEGER), paid_until = plan_until, paid_ends = plan_ends WHERE polar_sub IS NOT NULL AND polar_sub != '' AND polar_sub NOT LIKE 'gift:%' AND paid_sub IS NULL",
  // 23 Dec 2026: only quota_bytes knew about the 10 GB, so a plan that ended (or a GB from an invite) would have made it 5
  `UPDATE users SET free_gb = 10 WHERE created < ${TEN_UNTIL} AND free_gb = 0 AND plan != 'device'`,
];

/// Plans from before there was paid_every: the last payment says how many months it was for. Runs after the supporters table has its columns
export const EVERY_BACKFILL = `UPDATE users SET paid_every = COALESCE((SELECT CASE months WHEN 1 THEN 'month' WHEN 3 THEN 'quarter' WHEN 12 THEN 'year' END
  FROM supporters s WHERE s.user_id = users.id AND s.gone = 0 ORDER BY at DESC LIMIT 1), '') WHERE paid_sub IS NOT NULL AND paid_every = ''`;

/// how often the plan this account has is paid. '' = not known, given by hand, or the paid one is smaller than the given one
export const paidEvery = (u) => (u.paid_sub && planName(u.paid_gb) === u.plan && u.paid_every) || "";

/// the sizes there are plans for, in GB
export const SIZES = [50, 250, 500, 1000];
export const planName = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`);

/// the plan an account has right now, from its gift_* and paid_* columns:
/// { gb (0 = free), plan, polar_sub, plan_until, plan_ends }
///   polar_sub: the Polar subscription while one runs (Manage plan opens it), else "gift:admin" for a
///     given plan, else null
///   plan_until: the end of that plan (0 = until taken away)
///   plan_ends: the day the account falls back to FREE (0 = it doesn't) - Echo offers to download the cloud-only clips then
export function settled(u, t) {
  const gift = (u.gift_gb || 0) > 0 && (!u.gift_until || u.gift_until > t) ? u.gift_gb : 0;
  const paid = u.paid_sub && (u.paid_gb || 0) > 0 ? u.paid_gb : 0;
  const gb = Math.max(gift, paid);
  // free once every source that's on has ended; a source without an end keeps the account on a plan
  const ends = [gift && (u.gift_until || 0), paid && (u.paid_ends || 0)].filter((x) => x !== 0);
  const open = (gift && !u.gift_until) || (paid && !u.paid_ends);
  return {
    gb, plan: gb ? planName(gb) : "free",
    polar_sub: paid ? u.paid_sub : gift ? "gift:admin" : null,
    plan_until: paid ? u.paid_until || 0 : gift ? u.gift_until || 0 : 0,
    plan_ends: gb && !open && ends.length ? Math.max(...ends) : 0,
  };
}

/// writes what settled() says into the account, with the GB from invites on top (extra.js). Another size than before clears an over-the-plan warning: it fits now,
/// or its 30 days start again with an email that names the new size (overplan.js).
/// freeBytes = the free plan's size. Returns the settled plan. When a plan changed between the reading and the writing, both are done again:
/// the older of two runs side by side would else put back a plan that is over, and no nightly job looks for that (24 Dec 2026).
const FROM = ["paid_sub", "paid_gb", "paid_until", "paid_ends", "gift_gb", "gift_until"];
export async function settle(env, uid, freeBytes, t = Math.floor(Date.now() / 1000)) {
  for (let tries = 0; tries < 5; tries++) {
    const u = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(uid).first();
    if (!u) return null;
    const s = settled(u, t), quota = (s.gb ? s.gb * 1e9 : Math.max(freeBytes, (u.free_gb || 0) * 1e9)) + extraGb(u) * 1e9;
    const other = quota !== (u.quota_bytes || 0);
    // what it pays per month belongs to Polar's plan: a given one pays 0, no plan at all = not known (-1)
    const money = s.polar_sub && !offPolar(s) ? "" : `, sub_cents = ${s.polar_sub ? 0 : -1}, sub_currency = NULL`;
    if (await env.DB.prepare(`UPDATE users SET plan = ?, quota_bytes = ?, polar_sub = ?, plan_until = ?, plan_ends = ?${money}${other ? ", over_since = 0, over_stage = 0, over_removed = 0" : ""} WHERE id = ? AND ${FROM.map((c) => `${c} IS ?`).join(" AND ")} RETURNING id`)
      .bind(s.plan, quota, s.polar_sub, s.plan_until, s.plan_ends, uid, ...FROM.map((c) => u[c] ?? null)).first()) return s;
  }
  throw new Error("the plan changed five times while it was written");
}

/// The two writes of a Polar subscription event, `at` = the event's time in ms. An older event never wins after a newer one: the check stands in the
/// write itself, so two events at the same moment can't both pass it first and then write in the wrong order (15 and 24 Dec 2026). The same
/// event again goes through, and so does one without a time (0). true = the account changed.
/// Two subscriptions on one account: one that ends never takes the place of one that goes on, or its end would take the plan somebody still pays for.
const IN_TIME = "(? = 0 OR polar_at <= ?)";
export async function putPaid(env, uid, at, p) {
  return !!(await env.DB.prepare(`UPDATE users SET paid_sub = ?, paid_gb = ?, paid_until = ?, paid_ends = ?, paid_due = ?, paid_every = ?, sub_cents = ?, sub_currency = ?, polar_at = MAX(polar_at, ?) WHERE id = ? AND ${IN_TIME}
    AND (paid_sub IS NULL OR paid_sub = ? OR ? = 0 OR paid_ends BETWEEN 1 AND ?) RETURNING id`)
    .bind(p.sub, p.gb, p.until, p.ends, p.due, p.every || "", p.cents, p.currency, at, uid, at, at, p.sub, p.ends, p.ends).first());
}
/// the end of subscription `sub`. Another one of the same account stays
export async function endPaid(env, uid, at, sub) {
  return !!(await env.DB.prepare(`UPDATE users SET paid_sub = NULL, paid_gb = 0, paid_until = 0, paid_ends = 0, paid_due = 0, paid_every = '', sub_cents = -1, sub_currency = NULL, polar_at = MAX(polar_at, ?)
    WHERE id = ? AND (paid_sub = ? OR (paid_sub IS NULL AND polar_sub = ?)) AND ${IN_TIME} RETURNING id`).bind(at, uid, sub, sub, at, at).first());
}

/// Is there a plan Polar still charges for? Then the account can't be deleted: the payments would go on with nobody left to cancel them. Not
/// asked by the end of the paid time, that has passed for a moment at each renewal until Polar's message is here
export const stillCharged = (u, t) => !!u.paid_sub && !(u.paid_ends > 0 && u.paid_ends < t);
