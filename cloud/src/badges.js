// Badges on profiles, and who supports Echo. A supporter has paid for a plan (Echo Premium). They get a badge, a ring around the picture, a second banner colour and more pins.
const now = () => Math.floor(Date.now() / 1000);
/// supporting before this day gives the Early Supporter badge for good
export const EARLY_SUPPORT = Date.UTC(2027, 6, 1) / 1000;
/// a profile made before this day has the Early badge
export const EARLY_PROFILE = Date.UTC(2027, 0, 1) / 1000;
export const PINS_SUPPORTER = 12;

// id: [name, what it means, icon path (24 px, stroke), colour]. The app draws what it gets here.
export const BADGES = {
  team: ["Echo team", "Works on Echo", "M12 3l7 3v5c0 4.6-3 8.3-7 10-4-1.7-7-5.4-7-10V6z M9 12l2.2 2.2L15.5 10", "#7c5cff"],
  early_supporter: ["Early Supporter", "Bought from Echo when it was new", "M12 20S4 15.2 4 9.6A4.3 4.3 0 0 1 12 7.3a4.3 4.3 0 0 1 8 2.3C20 15.2 12 20 12 20z M12 10v4 M10 12h4", "#d8901f"],
  supporter: ["Supporter", "Has paid for Echo Premium", "M12 20S4 15.2 4 9.6A4.3 4.3 0 0 1 12 7.3a4.3 4.3 0 0 1 8 2.3C20 15.2 12 20 12 20z", "#ff5c9a"],
  years: ["Year of support", "Has paid for Echo for a whole year", "M8 13.5L6.5 21l5.5-2.5 5.5 2.5-1.5-7.5 M12 15a6 6 0 1 0 0-12 6 6 0 0 0 0 12z M10.5 7.5L12 6.5v5", "#0fa3b1"],
  tester: ["Tester", "Runs the beta builds and reports bugs", "M9.5 3h5 M10.5 3v6L5 18.5A1.7 1.7 0 0 0 6.5 21h11a1.7 1.7 0 0 0 1.5-2.5L13.5 9V3 M8 15h8", "#17a673"],
  clipper: ["Clipper of the week", "Won clip of the week in the Echo Discord", "M8 4h8v5a4 4 0 0 1-8 0z M8 5.5H5a3 3 0 0 0 3 4 M16 5.5h3a3 3 0 0 1-3 4 M12 13v4 M8.5 20h7 M12 17v3", "#3f7cf0"],
  booster: ["Booster", "Boosts the Echo Discord", "M13 3L5 13.5h6L10 21l8-10.5h-6z", "#c13df0"],
  early: ["Early", "Made a profile in Echo's first year", "M12 3.5l2.6 5.3 5.9.9-4.2 4.1 1 5.8L12 16.8l-5.3 2.8 1-5.8L3.5 9.7l5.9-.9z", "#8a8f9c"],
};
/// the ones an admin gives; the others come by themselves
export const GIVEN = ["team", "tester", "clipper", "booster"];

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

/// { on, since, early, years } for an account. user = row of users (polar_sub, sub_cents), mail = its scrambled address
export async function supporterOf(env, user, mail) {
  const r = await env.DB.prepare("SELECT MIN(at) AS since, SUM(months) AS months FROM supporters WHERE gone = 0 AND (user_id = ? OR (mail = ? AND mail != ''))").bind(user.id, mail || "").first();
  // a plan that costs nothing (a 100 % code) doesn't count
  const paying = !!user.polar_sub && user.sub_cents !== 0;
  const since = (r && r.since) || (paying ? Math.min(now(), EARLY_SUPPORT - 1) : 0);
  return { on: !!((r && r.since) || paying), since, early: since > 0 && since < EARLY_SUPPORT, years: Math.floor(((r && r.months) || 0) / 12) };
}

/// the badges of a profile, in the order they're shown: [{ id, name, about, icon, color }]
export async function badgesOf(env, p, sup) {
  const given = ((await env.DB.prepare("SELECT badge FROM badges WHERE user_id = ?").bind(p.user_id).all()).results || []).map((r) => r.badge);
  const has = new Set(given);
  if (sup.early) has.add("early_supporter");
  else if (sup.on) has.add("supporter");
  if (sup.years > 0) has.add("years");
  if (p.created < EARLY_PROFILE) has.add("early");
  const text = (k) => (k === "years" && sup.years > 1 ? [`${sup.years} years of support`, `Has paid for Echo for ${sup.years} years`] : BADGES[k]);
  return Object.keys(BADGES).filter((k) => has.has(k)).map((k) => ({ id: k, name: text(k)[0], about: text(k)[1], icon: BADGES[k][2], color: BADGES[k][3] }));
}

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
