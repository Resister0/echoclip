// Echo Premium from three places at once: a plan somebody pays for on Polar, a year paid with crypto (coinpay.js) and a
// plan given by hand (admin page). Each keeps its own columns (paid_*, coin_* and gift_*); the plan an account has is always worked out from all of them here, so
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
  // paid with crypto: its GB and the day it ends (it never renews by itself)
  ["coin_gb", "INTEGER NOT NULL DEFAULT 0"], ["coin_until", "INTEGER NOT NULL DEFAULT 0"],
  // the free size this account was made with when it isn't today's: 10 GB until 1 Dec 2026, and the terms say they keep it (0 = today's)
  ["free_gb", "INTEGER NOT NULL DEFAULT 0"],
];
const TEN_UNTIL = Date.UTC(2026, 11, 2) / 1000;

/// a plan Polar knows nothing about: there is no subscription page to open and nothing to cancel there
export const offPolar = (user) => /^(gift|coin):/.test(String((user && user.polar_sub) || ""));
export const coinPaid = (user) => String((user && user.polar_sub) || "").startsWith("coin:");

// 6 Dec 2026: accounts from before kept a plan only in the shared columns - copy it into its own place once
export const PLAN_BACKFILL = [
  "UPDATE users SET gift_gb = CAST(ROUND(quota_bytes / 1e9) AS INTEGER), gift_until = plan_until WHERE polar_sub LIKE 'gift:%' AND gift_gb = 0",
  "UPDATE users SET plan_ends = plan_until WHERE polar_sub LIKE 'gift:%' AND plan_until > 0 AND plan_ends = 0",
  "UPDATE users SET paid_sub = polar_sub, paid_gb = CAST(ROUND(quota_bytes / 1e9) AS INTEGER), paid_until = plan_until, paid_ends = plan_ends WHERE polar_sub IS NOT NULL AND polar_sub != '' AND polar_sub NOT LIKE 'gift:%' AND paid_sub IS NULL",
  // 23 Dec 2026: only quota_bytes knew about the 10 GB, so a plan that ended (or a GB from an invite) would have made it 5
  `UPDATE users SET free_gb = 10 WHERE created < ${TEN_UNTIL} AND free_gb = 0 AND plan != 'device'`,
];

export const planName = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`);

/// the plan an account has right now, from its gift_*, coin_* and paid_* columns:
/// { gb (0 = free), plan, polar_sub, plan_until, plan_ends }
///   polar_sub: the Polar subscription while one runs (Manage plan opens it), else "coin:year" for one paid
///     with crypto, "gift:admin" for a given plan (the bigger of the two), else null
///   plan_until: the end of that plan (0 = until taken away)
///   plan_ends: the day the account falls back to FREE (0 = it doesn't) - Echo offers to download the cloud-only clips then
export function settled(u, t) {
  const gift = (u.gift_gb || 0) > 0 && (!u.gift_until || u.gift_until > t) ? u.gift_gb : 0;
  const paid = u.paid_sub && (u.paid_gb || 0) > 0 ? u.paid_gb : 0;
  const coin = (u.coin_gb || 0) > 0 && (u.coin_until || 0) > t ? u.coin_gb : 0;
  const gb = Math.max(gift, paid, coin), byCoin = coin > 0 && coin >= gift;
  // free once every source that's on has ended; a source without an end keeps the account on a plan
  const ends = [gift && (u.gift_until || 0), paid && (u.paid_ends || 0), coin && u.coin_until].filter((x) => x !== 0);
  const open = (gift && !u.gift_until) || (paid && !u.paid_ends);
  return {
    gb, plan: gb ? planName(gb) : "free",
    polar_sub: paid ? u.paid_sub : byCoin ? "coin:year" : gift ? "gift:admin" : null,
    plan_until: paid ? u.paid_until || 0 : byCoin ? u.coin_until : gift ? u.gift_until || 0 : 0,
    plan_ends: gb && !open && ends.length ? Math.max(...ends) : 0,
  };
}

/// writes what settled() says into the account, with the GB from invites on top (extra.js). A bigger plan than before clears an over-the-plan warning.
/// freeBytes = the free plan's size. Returns the settled plan.
export async function settle(env, uid, freeBytes, t = Math.floor(Date.now() / 1000)) {
  const u = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(uid).first();
  if (!u) return null;
  const s = settled(u, t), quota = (s.gb ? s.gb * 1e9 : Math.max(freeBytes, (u.free_gb || 0) * 1e9)) + extraGb(u) * 1e9;
  const grew = quota > (u.quota_bytes || 0);
  // what it pays per month belongs to Polar's plan: a given one or a year paid at once pays 0, no plan at all = not known (-1)
  const money = s.polar_sub && !offPolar(s) ? "" : `, sub_cents = ${s.polar_sub ? 0 : -1}, sub_currency = NULL`;
  await env.DB.prepare(`UPDATE users SET plan = ?, quota_bytes = ?, polar_sub = ?, plan_until = ?, plan_ends = ?${money}${grew ? ", over_since = 0, over_stage = 0, over_removed = 0" : ""} WHERE id = ?`)
    .bind(s.plan, quota, s.polar_sub, s.plan_until, s.plan_ends, uid).run();
  return s;
}

/// a Polar subscription event may change the plan only if it isn't older than the last one that did: true = go on.
/// One UPDATE that checks and sets, so two deliveries at once can't both pass a read-then-write check and let the
/// older one ("active" after "revoked") win (15 Dec 2026). at = 0 (no time on the event) always goes on.
export async function newerEvent(env, uid, at) {
  if (!at) return true;
  return !!(await env.DB.prepare("UPDATE users SET polar_at = ? WHERE id = ? AND polar_at <= ? RETURNING id").bind(at, uid, at).first());
}
