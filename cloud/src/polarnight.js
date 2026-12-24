// Once a night: are the plans here the ones Polar charges for? Polar sends each change to our webhook (polarhook.js), tries ten times and then
// gives up, so a purchase whose messages all got lost would stay "paid, and no plan" with nobody knowing. This only says what differs, once a week for
// each subscription, and changes nothing: Redeliver in Polar (Settings > Webhooks > echo-cloud) sends the message again and the webhook does the rest.
// Needs subscriptions:read on the token (POLAR_TOKEN).

import { RUNNING } from "./polarhook.js";
import { planName } from "./planstate.js";
import { once } from "./tell.js";

const secs = (d) => Math.floor(Date.parse(d || "") / 1000) || 0;
const HOUR = 3600, DAY = 86400, WEEK = 7 * DAY, SHOWN = 8;

/// What differs. there = Polar's running subscriptions, here = our rows with a paid plan: [{ id, what }]
export function differences(there, here, t) {
  const mine = new Map(here.map((u) => [u.paid_sub, u])), seen = new Set(), out = [];
  for (const s of there) {
    seen.add(s.id);
    const gb = Number(s.product && s.product.metadata && s.product.metadata.quota_gb) || 0, u = mine.get(s.id);
    // another product, or something that changed just now and is still on its way
    if (!gb || Math.max(secs(s.modified_at), secs(s.created_at)) > t - HOUR) continue;
    const ends = s.cancel_at_period_end ? secs(s.current_period_end) : 0;
    // one that ends by itself needs nobody, as in the webhook
    if (!u) { if (!ends) out.push({ id: s.id, what: `pays for ${planName(gb)} and has no plan here` }); }
    else if (u.paid_gb !== gb) out.push({ id: s.id, what: `pays for ${planName(gb)}, has ${planName(u.paid_gb)} here` });
    else if (!!ends !== u.paid_ends > 0) out.push({ id: s.id, what: ends ? "is cancelled at Polar, renews here" : "renews at Polar, is cancelled here" });
    else if (Math.abs(secs(s.current_period_end) - u.paid_until) > DAY) out.push({ id: s.id, what: "has another end date here" });
  }
  for (const u of here) if (!seen.has(u.paid_sub) && (u.polar_at || 0) < (t - HOUR) * 1000) out.push({ id: u.paid_sub, what: `has ${planName(u.paid_gb)} here, and nothing runs at Polar` });
  return out;
}

/// polar(env, method, path) asks Polar's API. `more` goes to the alert channel (nightly.js)
export async function comparePolar(env, polar, t = Math.floor(Date.now() / 1000)) {
  if (!env.POLAR_TOKEN) return null;
  const week = Math.floor(t / WEEK), there = [];
  try {
    for (let page = 1, last = 1; page <= last; page++) {
      const j = await polar(env, "GET", `/v1/subscriptions/?${RUNNING.map((s) => `status=${s}`).join("&")}&limit=100&page=${page}`);
      // part of a list says nothing about the rest of it
      if (!Array.isArray(j.items) || !j.pagination || (last = Number(j.pagination.max_page) || 0) > 50) throw new Error("not the whole list");
      there.push(...j.items);
    }
  } catch (e) {
    const no = /40[13]$/.test(String(e && e.message));
    console.log("polar: plans not compared", e && e.message);
    return await once(env, "polar", `${no ? "scope" : "list"} ${week}`, t) ? { more: no ? "the token may not read subscriptions, so nobody checks whether somebody paid and got no plan. Polar > Settings > Developers: a token that also has subscriptions:read, then npx wrangler secret put POLAR_TOKEN" : "Polar's list couldn't be read, the plans weren't compared" } : null;
  }
  const here = (await env.DB.prepare("SELECT COALESCE(paid_sub, polar_sub) AS paid_sub, paid_gb, paid_until, paid_ends, polar_at FROM users WHERE paid_sub IS NOT NULL OR polar_sub NOT LIKE 'gift:%'").all()).results || [], fresh = [];
  for (const d of differences(there, here, t)) if (await once(env, "polar", `differs ${d.id} ${week}`, t)) fresh.push(`${d.id} ${d.what}`);
  return fresh.length ? { more: `${fresh.slice(0, SHOWN).join("; ")}${fresh.length > SHOWN ? `; and ${fresh.length - SHOWN} more` : ""}. Polar > Settings > Webhooks > echo-cloud: Redeliver the last message of it` } : null;
}
