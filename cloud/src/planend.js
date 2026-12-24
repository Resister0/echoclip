// One mail before a cancelled card plan ends (23 Dec 2026): the day, what stays and what stops. No discount, no second mail. Until then
// only an account that was over its space heard anything.

import { extraGb } from "./extra.js";
import { once } from "./tell.js";
import { settled } from "./planstate.js";

const DAY = 86400, AHEAD = 7 * DAY;
export const PLANEND_COLUMNS = [["end_told", "INTEGER NOT NULL DEFAULT 0"]];   // the end this account was told about

const dayOf = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
const sizeOf = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`);

/// { subject, text }. over = the clips take more room than the free plan has
export function endMail({ gb, ends, free, over }) {
  const day = dayOf(ends);
  return {
    subject: `Your Echo Premium ends on ${day}`,
    text: `Hi,\n\nYou cancelled Echo Premium (${sizeOf(gb)}). It runs until ${day}, and nothing more is charged.\n\n`
      + `What stays:\n- your clips and share links, with the names and passwords you gave them\n- your profile, and the Early Premium badge if you have it\n- your Premium look: it's hidden, and comes back if you get a plan again\n\n`
      + `What stops:\n- your space goes back to ${sizeOf(free)}\n- new names, passwords and view limits for links, and the numbers of a clip\n- links in 1440p\n\n`
      + (over ? `Your clips take more than ${sizeOf(free)} right now. They stay for at least 30 days after that day, and we email you before any is removed. The clips on your PC are never touched.\n\n` : "")
      + `Changed your mind? You can keep the plan in Echo, under Settings > Cloud > Manage plan.\n\n`
      + `Was something missing? If you like, answer this mail and tell us. You don't have to.\n\nEcho - echoclip.link`,
  };
}

/// daily. mail(to, subject, text) -> sent?
export async function planEndDaily(env, freeGb, mail, t = Math.floor(Date.now() / 1000)) {
  const list = (await env.DB.prepare(`SELECT * FROM users WHERE paid_sub IS NOT NULL AND paid_ends > ? AND paid_ends < ? AND end_told != paid_ends LIMIT 200`).bind(t, t + AHEAD).all()).results || [];
  let sent = 0;
  for (const u of list) {
    // a given plan goes on after it: nothing this mail says would be true
    if (!u.email || settled({ ...u, paid_sub: null }, u.paid_ends + 1).gb) continue;
    const free = Math.max(freeGb, u.free_gb || 0) + extraGb(u), m = endMail({ gb: u.paid_gb, ends: u.paid_ends, free, over: u.used_bytes > free * 1e9 });
    if (!(await mail(u.email, m.subject, m.text))) continue;
    await env.DB.prepare("UPDATE users SET end_told = ? WHERE id = ?").bind(u.paid_ends, u.id).run();
    sent++;
  }
  return sent;
}

/// A paid plan whose paid time is over for days and that is still on: Polar's message about it never came (it tries 10 times,
/// then gives up), so the space is given away. Said once a week while it lasts. Only counted, a person looks at Polar before anything is taken from anybody
export async function latePlans(env, t = Math.floor(Date.now() / 1000)) {
  const n = Number(((await env.DB.prepare("SELECT COUNT(*) AS n FROM users WHERE paid_sub IS NOT NULL AND paid_until > 0 AND paid_until < ?").bind(t - 5 * 86400).first()) || {}).n || 0);
  return n && await once(env, "plans", `late ${Math.floor(t / (7 * 86400))}`, t) ? { more: `${n} paid ${n === 1 ? "plan is" : "plans are"} still on though the paid time ended over 5 days ago. Did Polar's message get through? polar.sh > Settings > Webhooks > Deliveries` } : null;
}

/// A plan somebody pays for, with no payment in our table for the time that runs now: Polar sends its plan events but not its payment events (they are
/// ticked one by one at the webhook). Nothing looks wrong then, but the Early Premium badge goes when the plan ends and the years aren't counted. That
/// was so until 24 Dec 2026. Left out: a 100 % code, a card that is being tried again, a day-old change. Said once for each paid time
export async function unseenPayments(env, t = Math.floor(Date.now() / 1000)) {
  const list = (await env.DB.prepare(`SELECT u.paid_sub, u.paid_until, s.at, s.months FROM users u LEFT JOIN supporters s ON s.user_id = u.id
    WHERE u.paid_sub IS NOT NULL AND u.sub_cents != 0 AND u.paid_due = 0 AND u.polar_at < ?`).bind((t - DAY) * 1000).all()).results || [];
  const plans = new Map();
  for (const r of list) {
    const covers = r.at && (!r.months || r.at + r.months * 31 * DAY + 5 * DAY >= r.paid_until);
    plans.set(`${r.paid_sub} ${r.paid_until}`, covers || plans.get(`${r.paid_sub} ${r.paid_until}`) || false);
  }
  const bare = [];
  for (const [k, paid] of plans) if (!paid && await once(env, "plans", `unseen ${k}`, t)) bare.push(k.split(" ")[0]);
  return bare.length ? { more: `no payment on record for ${bare.slice(0, 8).join(", ")}${bare.length > 8 ? ` and ${bare.length - 8} more` : ""}. Normal after a switch that was paid with credit, or a code for a free first payment. Otherwise: are order.paid and order.refunded ticked? polar.sh > Settings > Webhooks > echo-cloud` } : null;
}
