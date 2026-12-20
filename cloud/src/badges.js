// Badges on profiles, and who has Echo Premium. Premium = a plan (paid, or a code); it gives the Premium badge while it runs, a ring around
// the picture, a second banner colour and more pins. Supporter is a badge the admin gives to people who help out (testing, translating, answering).
const now = () => Math.floor(Date.now() / 1000);
/// paying for Premium before this day gives the Early Premium badge for good
export const EARLY_SUPPORT = Date.UTC(2027, 6, 1) / 1000;
/// a profile made before this day has the Early badge
export const EARLY_PROFILE = Date.UTC(2027, 0, 1) / 1000;
export const PINS_PREMIUM = 12;

// id: [name, what it means, icon path (24 px, stroke), colour]. The app draws what it gets here.
export const BADGES = {
  founder: ["Founder", "Started Echo", "M4 17.5L3 7.5l5 4 4-6.5 4 6.5 5-4-1 10z M4 20.5h16", "#e3b341"],
  admin: ["Admin", "Runs Echo and its community", "M8.5 9.5a6 6 0 1 0 12 0 6 6 0 1 0-12 0z M10.3 13.7L3.5 20.5 M5.5 18.5l2 2 M8 16l2 2", "#e0483f"],
  mod: ["Moderator", "Keeps the Echo community safe", "M11 6l4-3 6 6-3 4z M13.5 10.5L4.5 19.5 M12 21h9", "#2fa8e0"],
  team: ["Echo team", "Works on Echo", "M12 3l7 3v5c0 4.6-3 8.3-7 10-4-1.7-7-5.4-7-10V6z M9 12l2.2 2.2L15.5 10", "#7c5cff"],
  early_premium: ["Early Premium", "Had Echo Premium when Echo was new", "M7 4h10l4 5-9 11L3 9z M3 9h18 M12 20L8.5 9 10 4 M12 20l3.5-11L14 4", "#d8901f"],
  premium: ["Echo Premium", "Has Echo Premium", "M7 4h10l4 5-9 11L3 9z M3 9h18 M12 20L8.5 9 10 4 M12 20l3.5-11L14 4", "#ff5c9a"],
  years: ["Year of Premium", "Has had Echo Premium for a whole year", "M8 13.5L6.5 21l5.5-2.5 5.5 2.5-1.5-7.5 M12 15a6 6 0 1 0 0-12 6 6 0 0 0 0 12z M10.5 7.5L12 6.5v5", "#0fa3b1"],
  supporter: ["Supporter", "Helps Echo out: testing, translating, answering questions", "M12 20S4 15.2 4 9.6A4.3 4.3 0 0 1 12 7.3a4.3 4.3 0 0 1 8 2.3C20 15.2 12 20 12 20z", "#f07c3f"],
  tipped: ["Tipped Echo", "Gave Echo a tip", "M5 9h11v5a5 5 0 0 1-5 5h-1a5 5 0 0 1-5-5z M16 10.5h1.5a2.3 2.3 0 0 1 0 4.6H16 M8.5 3.5v2.5 M12.5 3.5v2.5", "#8aa82a"],
  tester: ["Tester", "Runs the beta builds and reports bugs", "M9.5 3h5 M10.5 3v6L5 18.5A1.7 1.7 0 0 0 6.5 21h11a1.7 1.7 0 0 0 1.5-2.5L13.5 9V3 M8 15h8", "#17a673"],
  clipper: ["Clipper of the week", "Won clip of the week in the Echo Discord", "M8 4h8v5a4 4 0 0 1-8 0z M8 5.5H5a3 3 0 0 0 3 4 M16 5.5h3a3 3 0 0 1-3 4 M12 13v4 M8.5 20h7 M12 17v3", "#3f7cf0"],
  booster: ["Booster", "Boosts the Echo Discord", "M13 3L5 13.5h6L10 21l8-10.5h-6z", "#c13df0"],
  early: ["Early", "Made a profile in Echo's first year", "M12 3.5l2.6 5.3 5.9.9-4.2 4.1 1 5.8L12 16.8l-5.3 2.8 1-5.8L3.5 9.7l5.9-.9z", "#8a8f9c"],
};
/// the ones an admin gives; the others come by themselves (Tipped Echo does both: tip.js)
export const GIVEN = ["founder", "admin", "mod", "team", "supporter", "tipped", "tester", "clipper", "booster"];

export const BADGE_TABLES = [
  "CREATE TABLE IF NOT EXISTS badges (user_id TEXT NOT NULL, badge TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user_id, badge))",
  // one row per payment. Without an account it's found by the address (scrambled here) once somebody signs in with it.
  "CREATE TABLE IF NOT EXISTS supporters (id TEXT PRIMARY KEY, user_id TEXT, mail TEXT, cents INTEGER NOT NULL, currency TEXT, at INTEGER NOT NULL, gone INTEGER NOT NULL DEFAULT 0)",
  "CREATE INDEX IF NOT EXISTS supporters_user ON supporters (user_id)",
  "CREATE INDEX IF NOT EXISTS supporters_mail ON supporters (mail)",
];
/// months = how long a payment lasts (a plan: 1 or 12)
export const SUPPORTER_COLUMNS = [["months", "INTEGER NOT NULL DEFAULT 0"]];
export const PROFILE_COLUMNS = [["color2", "TEXT"], ["ring", "INTEGER NOT NULL DEFAULT 0"]];

/// { on, since, early, years } for an account. on = has Echo Premium now (any plan, a code too); since, early and years
/// come from real payments only (the supporters table keeps one row per payment). user = row of users, mail = its scrambled address
export async function supporterOf(env, user, mail) {
  const r = await env.DB.prepare("SELECT MIN(at) AS since, SUM(months) AS months FROM supporters WHERE gone = 0 AND (user_id = ? OR (mail = ? AND mail != ''))").bind(user.id, mail || "").first();
  const paying = !!user.polar_sub && user.sub_cents !== 0;
  const since = (r && r.since) || (paying ? Math.min(now(), EARLY_SUPPORT - 1) : 0);
  // a plan given by hand that has run out is over even before the daily job sets it back to free
  const over = String(user.polar_sub || "").startsWith("gift:") && user.plan_until > 0 && user.plan_until < now();
  return { on: !!user.polar_sub && !over, since, early: since > 0 && since < EARLY_SUPPORT, years: Math.floor(((r && r.months) || 0) / 12) };
}

/// "mod" or "helper" for someone on the moderation team (Admin > Moderation), "" for everyone else. The team gets Echo
/// Premium's profile extras, and moderators the Moderator badge while they're on it (3 Dec 2026).
export async function teamLevel(env, userId) {
  try {
    const r = await env.DB.prepare("SELECT level FROM mods WHERE user_id = ?").bind(userId).first();
    return r ? r.level || "mod" : "";
  } catch {
    // no mods table yet: nobody is on the team
    return "";
  }
}

/// the badges of a profile, in the order they're shown: [{ id, name, about, icon, color }]
export async function badgesOf(env, p, sup) {
  // Tipped Echo comes by itself while a tip of theirs wasn't paid back (tip.js); one given by hand is a row in badges
  const rows = (await env.DB.prepare("SELECT 'tipped' AS badge, MIN(at) AS at FROM tips WHERE user_id = ? AND state = 'paid' GROUP BY user_id UNION ALL SELECT badge, at FROM badges WHERE user_id = ?").bind(p.user_id, p.user_id).all()).results || [];
  const given = rows.map((r) => r.badge), at = Object.fromEntries(rows.map((r) => [r.badge, r.at]));
  const has = new Set(given);
  // Early Premium stays for good; the Premium badge shows while the plan runs, next to it (20 Dec 2026: Early Premium took
  // its place, so nobody who paid had the badge the pricing page names)
  if (sup.early) has.add("early_premium");
  if (sup.on) has.add("premium");
  if (sup.years > 0) has.add("years");
  if (p.created < EARLY_PROFILE) has.add("early");
  if ((await teamLevel(env, p.user_id)) === "mod") has.add("mod");
  const text = (k) => (k === "years" && sup.years > 1 ? [`${sup.years} years of Premium`, `Has had Echo Premium for ${sup.years} years`] : BADGES[k]);
  return Object.keys(BADGES).filter((k) => has.has(k)).map((k) => ({ id: k, name: text(k)[0], about: text(k)[1], icon: BADGES[k][2], color: BADGES[k][3], ...(at[k] ? { at: at[k] } : {}) }));
}

const escB = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const monthOf = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { month: "long", year: "numeric", timeZone: "UTC" });
/// the day a profile was made, in full (19 Dec 2026: "Here since 1 November 2026", was the month only)
export const dayOf = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

/// One badge with its hover box (name, what it's for, since when). The profile page and the "by ..." line on a share
/// page draw the same one. premiumSince: when the plan started (0 = unknown), created: when the profile was made.
export function badgeHtml(m, premiumSince, created) {
  const when = /premium/.test(m.id) && premiumSince ? `Since ${monthOf(premiumSince)}` : m.at ? `Given ${monthOf(m.at)}` : m.id === "early" && created ? `Here since ${dayOf(created)}` : "";
  const icon = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${m.icon}"/></svg>`;
  return `<span class="bd${/premium/.test(m.id) ? " shine" : ""}" tabindex="0" style="--b:${m.color}">${icon}<span class="tip" role="tooltip"><i class="ti">${icon}</i><span><b>${escB(m.name)}</b>${escB(m.about)}${when ? `<em>${escB(when)}</em>` : ""}</span></span><span class="sr">${escB(m.name)}</span></span>`;
}

/// The hover box's look (needs .bd to be position: relative). --bs = the badge's size: the box sits above it.
export const BADGE_TIP_CSS = `.bd .tip{position:absolute;left:50%;bottom:calc(100% + 13px);transform:translate(-50%,8px) scale(.94);transform-origin:50% 100%;display:flex;gap:12px;align-items:center;width:max-content;max-width:270px;padding:12px 16px 12px 12px;border-radius:14px;background:linear-gradient(155deg,color-mix(in srgb,var(--b) 24%,#1c1c20),#17171a 62%);border:1px solid color-mix(in srgb,var(--b) 45%,#ffffff1c);box-shadow:0 14px 34px #000b,0 0 30px color-mix(in srgb,var(--b) 28%,transparent);font-size:13px;line-height:1.4;color:#b8b8c0;text-align:left;font-weight:400;letter-spacing:0;white-space:normal;opacity:0;pointer-events:none;transition:opacity .16s,transform .26s cubic-bezier(.2,1.45,.4,1);z-index:5}.bd .tip:after{content:"";position:absolute;left:50%;top:100%;width:11px;height:11px;background:#17171a;border:solid color-mix(in srgb,var(--b) 45%,#ffffff1c);border-width:0 1px 1px 0;transform:translate(-50%,-6px) rotate(45deg)}.bd .tip b{display:block;color:#f5f5f7;font-weight:650;font-size:14.5px}.bd .tip em{display:block;margin-top:5px;font-style:normal;font-size:11.5px;font-weight:600;letter-spacing:.03em;color:color-mix(in srgb,var(--b) 55%,#e4e4ea)}.bd .ti{flex:none;width:42px;height:42px;border-radius:12px;display:grid;place-items:center;background:var(--b);box-shadow:0 6px 18px color-mix(in srgb,var(--b) 55%,transparent),inset 0 1px 0 #ffffff47}.bd .ti svg{width:24px;height:24px}.bd:hover .tip,.bd:focus .tip{opacity:1;transform:translate(-50%,0) scale(1)}@media(max-width:600px){.bd .tip{left:-6px;transform-origin:10% 100%;transform:translateY(8px) scale(.94)}.bd .tip:after{left:19px}.bd:hover .tip,.bd:focus .tip{transform:none}}.bd:focus-visible{outline:2px solid var(--pc,#a78bfa);outline-offset:2px}.sr{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}`;

/// order.paid / order.refunded of Polar. only plans count.
export async function orderEvent(env, type, o, scramble) {
  const meta = (o.product && o.product.metadata) || {};
  if (!(Number(meta.quota_gb) > 0)) return false;
  const id = String(o.id || "");
  if (!id) return false;
  if (type === "order.refunded") {
    const back = Number(o.refunded_amount) || 0, total = Number(o.net_amount ?? o.total_amount) || 0;
    if (o.status === "refunded" || back >= total) await env.DB.prepare("UPDATE supporters SET gone = 1 WHERE id = ?").bind(id).run();
    return true;
  }
  if (type !== "order.paid") return false;
  const cents = Number(o.net_amount ?? o.total_amount) || 0;
  if (cents <= 0) return false;
  const c = o.customer || {}, uid = c.external_id || (o.metadata && o.metadata.echo_user) || null;
  const mail = c.email ? await scramble(String(c.email)) : "";
  const every = (o.product && o.product.recurring_interval) || (o.subscription && o.subscription.recurring_interval) || "";
  const months = every === "year" ? 12 : every === "month" ? 1 : 0;
  const at = Math.floor(Date.parse(o.created_at || "") / 1000) || now();
  await env.DB.prepare("INSERT OR IGNORE INTO supporters (id, user_id, mail, cents, currency, at, months) VALUES (?, ?, ?, ?, ?, ?, ?)")
    .bind(id, uid, mail, cents, String(o.currency || "eur").toUpperCase(), at, months).run();
  return true;
}

/// Admin: gives or takes a badge. { handle, badge, on }
export async function badgeSet(env, b) {
  const handle = String(b.handle || "").trim().toLowerCase().replace(/^@/, ""), badge = String(b.badge || "");
  if (!GIVEN.includes(badge)) return { error: "That badge comes by itself", status: 400 };
  const p = await env.DB.prepare("SELECT user_id FROM profiles WHERE handle = ?").bind(handle).first();
  if (!p) return { error: "Nobody has that @name", status: 404 };
  if (b.on === false) await env.DB.prepare("DELETE FROM badges WHERE user_id = ? AND badge = ?").bind(p.user_id, badge).run();
  else await env.DB.prepare("INSERT OR IGNORE INTO badges (user_id, badge, at) VALUES (?, ?, ?)").bind(p.user_id, badge, now()).run();
  return { ok: true };
}
