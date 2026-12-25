// Badges on profiles, and who has Echo Premium. Premium = a plan (paid, or a code); it gives the Premium badge while it runs, a ring around
// the picture, a second banner colour and more pins. Supporter is a badge the admin gives to people who help out (testing, translating, answering).
import { REAL_COLUMNS, realOf } from "./paidreal.js";
import { offPolar } from "./planstate.js";
import { MONTHS, intervalOf } from "./interval.js";
import { earnedOf, reached } from "./earned.js";
import { book, bookOf } from "./badgebook.js";
import { dbKey } from "./dbretry.js";
import { isOff, isOn } from "./switches.js";
const now = () => Math.floor(Date.now() / 1000);
/// paying for Premium before this day gives the Early Premium badge for good
export const EARLY_SUPPORT = Date.UTC(2027, 6, 1) / 1000;
/// a profile made before this day has the Early badge
export const EARLY_PROFILE = Date.UTC(2027, 0, 1) / 1000;
export const PINS_PREMIUM = 12;

// friends brought to Echo: one more person, three, and three with a crown
const CREW_2 = "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M3.5 19a5.5 5.5 0 0 1 11 0 M18.5 8v6 M15.5 11h6";
const CREW_KING = "M8.6 6V2.6l2 1.5L12 2.2l1.4 1.9 2-1.5V6z M12 13.4a2.6 2.6 0 1 0 0-5.2 2.6 2.6 0 0 0 0 5.2z M7 20a5 5 0 0 1 10 0 M5.4 13.4a2 2 0 1 1 1-3.6 M18.6 13.4a2 2 0 1 0-1-3.6 M2.8 18.6a3.8 3.8 0 0 1 2.4-2.8 M21.2 18.6a3.8 3.8 0 0 0-2.4-2.8";
const CREW = "M12 11.5a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M6.5 19a5.5 5.5 0 0 1 11 0 M5 11.6a2.2 2.2 0 1 1 1.6-3.8 M19 11.6a2.2 2.2 0 1 0-1.6-3.8 M2.5 17.4a4 4 0 0 1 2.7-3 M21.5 17.4a4 4 0 0 0-2.7-3";
// id: [name, what it means, icon path (24 px, stroke), colour]. The app draws what it gets here. These are the first versions: the admin
// page can change them and add others (badgebook.js), so everything that shows a badge asks book(env), never this list.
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
  // earned (earned.js) and the given ones that go with them: the clips, then helping out (20 Dec 2026)
  legendary: ["Legendary", "A clip of theirs was watched 100,000 times", "M12 3c1 3.5 5.5 5.3 5.5 10.2A5.5 5.5 0 0 1 12 19.5a5.5 5.5 0 0 1-5.5-6.3c0-2 1-3.3 2-4.2.3 1.6 1 2.3 1.8 2.6C10 8.5 10.6 5.5 12 3z", "#a8123c"],
  on_fire: ["On fire", "A clip of theirs was watched 10,000 times", "M12 3c1 3.5 5.5 5.3 5.5 10.2A5.5 5.5 0 0 1 12 19.5a5.5 5.5 0 0 1-5.5-6.3c0-2 1-3.3 2-4.2.3 1.6 1 2.3 1.8 2.6C10 8.5 10.6 5.5 12 3z", "#a83c00"],
  spotted: ["Spotted", "A clip of theirs was watched 1,000 times", "M12 3c1 3.5 5.5 5.3 5.5 10.2A5.5 5.5 0 0 1 12 19.5a5.5 5.5 0 0 1-5.5-6.3c0-2 1-3.3 2-4.2.3 1.6 1 2.3 1.8 2.6C10 8.5 10.6 5.5 12 3z", "#94643f"],
  top: ["Best of the month", "Had the most liked clip of a game that month", "M3.5 20v-5h5.7 M9.2 20V10.5h5.6V20 M14.8 13h5.7v7 M2.5 20h19 M11 5.2l1.4-1.2v4", "#3d3fb8"],
  hattrick: ["Hat-trick", "Won clip of the week three times", "M7.2 15.5V6.5c0-1.2 9.6-1.2 9.6 0v9 M3.5 15.5c2.5 3 14.5 3 17 0 M7.2 12.5c3 1.2 6.6 1.2 9.6 0", "#8f2bb5"],
  crowd: ["Crowd favourite", "A clip of theirs got 100 likes", "M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M3.5 19a5.5 5.5 0 0 1 11 0 M16 5.3a3 3 0 0 1 0 5.5 M17.3 13.8a5.5 5.5 0 0 1 3.2 5.2", "#c2187a"],
  year_round: ["All year round", "Showed a clip on the Community page in 12 different months", "M5 6h14v13.5H5z M5 10.5h14 M9 3.5v4 M15 3.5v4 M9 15l2 2 4-4", "#0b7a6c"],
  crew_legend: ["Crew legend", "Brought 25 friends to Echo", CREW_KING, "#b8860b"],
  crew_leader: ["Crew leader", "Brought 10 friends to Echo", CREW, "#2b7fa8"],
  crew_builder: ["Crew builder", "Brought 3 friends to Echo", CREW_2, "#8a6a3a"],
  bug_hunter: ["Bug hunter", "Found a bug that got fixed", "M9 8.5a3 3 0 0 1 6 0 M7.5 9.5h9v5a4.5 4.5 0 0 1-9 0z M12 10v9 M7.5 12H4 M7.5 15.5L4.5 18 M16.5 12H20 M16.5 15.5l3 2.5 M9.8 6L8.5 4 M14.2 6l1.3-2", "#4f7f16"],
  translator: ["Translator", "Helped put Echo in another language", "M4 6h9 M8.5 4v2 M11 6c-.8 4-3.5 6.5-7 8 M6 9c1 2.5 3.5 4.5 6 5 M13 20l4-10 4 10 M14.3 17h5.4", "#3a68a6"],
};
/// The order badges show in (21 Dec 2026: special ones before join dates): who runs Echo, then what someone won
/// or reached with their clips (rarest first), then backing Echo, then helping, and Early (when the profile was made) last.
export const BADGE_ORDER = ["founder", "admin", "mod", "team",
  "legendary", "top", "hattrick", "clipper", "on_fire", "crowd", "crew_legend", "crew_leader", "year_round", "crew_builder", "spotted",
  "early_premium", "years", "premium", "booster", "supporter", "tipped",
  "tester", "bug_hunter", "translator",
  "early"];
/// A badge that is the next step of another one takes its place, { the higher: the lower }. Views, likes, months and friends do that
/// by themselves (reached in earned.js). Not steps, so both show: Early Premium next to Premium (one is history, one is now), the
/// roles, Tester and Bug hunter.
export const STEPS = { hattrick: "clipper" };
/// How rare a badge is: the medal's rim. 3 = gold (few will ever have it), 2 = silver, 1 = bronze.
export const BADGE_TIER = { founder: 3, early_premium: 3, years: 3, clipper: 3, admin: 2, mod: 2, team: 2, premium: 2, tester: 2, booster: 2, supporter: 1, tipped: 1, early: 1,
  legendary: 3, top: 3, hattrick: 3, on_fire: 2, crowd: 2, year_round: 2, spotted: 1, crew_legend: 3, crew_leader: 2, crew_builder: 1, bug_hunter: 1, translator: 1 };
/// The look of every badge on the site (site/medal.css): "medal" = a six-sided medal with a rim of its own colour, "edge" = the rounded
/// square with a thin metal edge. Changing this one word switches all of them (20 Dec 2026: Medals picked, the edge a close second).
export const BADGE_LOOK = "medal";
/// b = a badge as book(env) has it: its shape and how rare it is. In a row of small ones (a comment) a wide one is drawn as a medal.
export const badgeClass = (b, small) => `bd ${{ round: "b-round", wide: small ? BADGE_LOOK : "b-wide", pic: "b-pic" }[b.shape] || BADGE_LOOK} t${b.tier || BADGE_TIER[b.id] || 1}`;

/// the ones an admin gives; the others come by themselves (Tipped Echo does both: tip.js)
export const GIVEN = ["founder", "admin", "mod", "team", "supporter", "tipped", "tester", "clipper", "booster", "hattrick", "bug_hunter", "translator"];
/// and of those the ones a moderator may give too
export const MOD_BADGES = ["clipper", "tester"];

export const BADGE_TABLES = [
  "CREATE TABLE IF NOT EXISTS badges (user_id TEXT NOT NULL, badge TEXT NOT NULL, at INTEGER NOT NULL, note TEXT NOT NULL DEFAULT '', PRIMARY KEY (user_id, badge))",
  // one row per payment. Without an account it's found by the address (scrambled here) once somebody signs in with it.
  "CREATE TABLE IF NOT EXISTS supporters (id TEXT PRIMARY KEY, user_id TEXT, mail TEXT, cents INTEGER NOT NULL, currency TEXT, at INTEGER NOT NULL, gone INTEGER NOT NULL DEFAULT 0)",
  "CREATE INDEX IF NOT EXISTS supporters_user ON supporters (user_id)",
  "CREATE INDEX IF NOT EXISTS supporters_mail ON supporters (mail)",
];
/// months = how long a payment lasts (a plan: 1, 3 or 12)
/// note = a word that goes with a badge given by hand: the Translator's language (21 Dec 2026)
export const BADGE_COLUMNS = [["note", "TEXT NOT NULL DEFAULT ''"]];
export const SUPPORTER_COLUMNS = [["months", "INTEGER NOT NULL DEFAULT 0"], ...REAL_COLUMNS];
export const PROFILE_COLUMNS = [["color2", "TEXT"], ["ring", "INTEGER NOT NULL DEFAULT 0"]];

/// How many months somebody has paid for, from their payments [{ at, months }]. A switch of plan is a payment of its own while the one before still
/// runs, so a payment counts only up to the next one. Days of difference are normal: months are 28 to 31 days long and a card can be charged late.
export function paidMonths(list) {
  const MONTH = 30.44 * 86400, NEAR = 5 * 86400, pays = list.filter((p) => p.months > 0).sort((a, b) => a.at - b.at);
  return pays.reduce((sum, p, i) => {
    const next = pays[i + 1], early = next && next.at < p.at + p.months * MONTH - NEAR;
    return sum + (early ? (next.at - p.at) / MONTH : p.months);
  }, 0);
}
/// whole years of it
const yearsOf = (months) => Math.floor((months || 0) / 12);

/// { on, since, early, years } for an account. on = has Echo Premium now (any plan, a code too); since, early and years
/// come from real payments only (the supporters table keeps one row per payment). user = row of users, mail = its scrambled address
export async function supporterOf(env, user, mail) {
  const pays = (await env.DB.prepare("SELECT at, months FROM supporters WHERE gone = 0 AND (user_id = ? OR (mail = ? AND mail != '')) ORDER BY at").bind(user.id, mail || "").all()).results || [];
  const paying = !!user.polar_sub && user.sub_cents !== 0;
  const since = (pays[0] && pays[0].at) || (paying ? Math.min(now(), EARLY_SUPPORT - 1) : 0);
  // a given plan that has run out is over even before the daily job sets it back to free
  const over = offPolar(user) && user.plan_until > 0 && user.plan_until < now();
  return { on: !!user.polar_sub && !over, since, early: since > 0 && since < EARLY_SUPPORT, years: yearsOf(paidMonths(pays)) };
}

/// The badges that come with a plan, the ones that stay first: what somebody has right after paying or switching
export function planBadges(sup, B) {
  return ["early_premium", "years", "premium"].filter((k) => ({ early_premium: sup.early, years: sup.years > 0, premium: sup.on })[k] && B.defs[k])
    .map((k) => ({ id: k, name: B.defs[k].name, about: B.defs[k].about, icon: B.defs[k].icon, color: B.defs[k].color, look: `${badgeClass(B.defs[k], true)} shine`, ...(B.defs[k].shape === "pic" && B.defs[k].pic ? { pic: B.defs[k].pic } : {}) }));
}

/// Has the Tester badge (given on the admin page, by a moderator, or by the Tester role on Discord). Testers get Echo
/// Premium's profile extras while they have it (21 Dec 2026).
export async function isTester(env, userId) {
  try {
    return !!(await env.DB.prepare("SELECT 1 AS x FROM badges WHERE user_id = ? AND badge = 'tester'").bind(userId).first());
  } catch {
    // no badges table yet: nobody is a tester
    return false;
  }
}

/// What a tester gets of Echo Premium, two ticks on the admin page (Switches > Testers): the profile extras, on unless
/// off:tester_looks is set, and the link extras (a name, a password, a number of views, the numbers), off until tester_links is.
/// Cloud space is never part of it: that is given to one person at a time.
export const testerLooks = async (env, userId) => (await isTester(env, userId)) && !(await isOff(env, "tester_looks"));
export const testerLinks = async (env, userId) => (await isOn(env, "tester_links")) && (await isTester(env, userId));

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

/// a badge as a comment draws it: small, the name on hover
export const markOf = (b) => ({ name: b.name, icon: b.icon, color: b.color, cls: badgeClass(b, true), ...(b.shape === "pic" && b.pic ? { pic: b.pic } : {}) });

/// Everybody whose profile looks are drawn without a plan: the team and testers (the same people as perks() in index.js, for a
/// whole list at once). Kept a minute.
const looks = new WeakMap();
export const forgetLooks = (env) => looks.delete(dbKey(env));
export async function lookFree(env) {
  const have = looks.get(dbKey(env)), t = now();
  if (have && have.at > t - 60) return have.ids;
  const all = async (q) => { try { return (await env.DB.prepare(q).all()).results || []; } catch { return []; } };
  const testers = (await isOff(env, "tester_looks")) ? "" : ", 'tester'";
  const ids = new Set([...await all(`SELECT user_id FROM badges WHERE badge IN ('founder', 'admin', 'mod', 'team'${testers})`), ...await all("SELECT user_id FROM mods")].map((r) => r.user_id));
  looks.set(dbKey(env), { at: t, ids });
  return ids;
}

/// Who runs Echo, for the comments: { user id: { name, icon, color } }, one badge each, the highest. A comment shows that and Echo
/// Premium and nothing else, so it's clear who is talking; the other badges are on the profile (20 Dec 2026).
export async function staffBadges(env) {
  const all = async (q) => { try { return (await env.DB.prepare(q).all()).results || []; } catch { return []; } };   // no mods table yet: nobody is on it
  const rows = [...await all("SELECT user_id, badge FROM badges WHERE badge IN ('founder', 'admin', 'mod', 'team')"), ...await all("SELECT user_id, 'mod' AS badge FROM mods WHERE COALESCE(level, 'mod') IN ('mod', '')")];
  const out = {}, { defs } = await book(env);
  for (const k of ["team", "mod", "admin", "founder"]) for (const r of rows) if (r.badge === k) out[r.user_id] = markOf(defs[k]);
  return out;
}

/// The badges of a profile, in the order they're shown: [{ id, name, about, icon, color, shape, tier, pic?, note?, at?, when? }].
/// when = the date line for Echo: { text ("Given {}"), at + day (a date, with the day) or n (a number) }
export async function badgesOf(env, p, supp) {
  const books = book(env);
  // Tipped Echo comes by itself while a tip of theirs wasn't paid back (tip.js); one given by hand is a row in badges
  const [sup, got, level, B, wins] = await Promise.all([supp, env.DB.prepare("SELECT 'tipped' AS badge, MIN(at) AS at, '' AS note FROM tips WHERE user_id = ?1 AND state = 'paid' GROUP BY 1 UNION ALL SELECT badge, at, note FROM badges WHERE user_id = ?1").bind(p.user_id).all(),
    teamLevel(env, p.user_id), books, books.then((x) => earnedOf(env, p.user_id, now(), x.rules)).catch((e) => (console.log("earned badges error", e && e.message), []))]);
  const rows = got.results || [];
  const given = rows.map((r) => r.badge), at = Object.fromEntries(rows.map((r) => [r.badge, r.at])), notes = Object.fromEntries(rows.map((r) => [r.badge, r.note || ""]));
  const has = new Set(given);
  // Early Premium stays for good; the Premium badge shows while the plan runs, next to it (20 Dec 2026: Early Premium took
  // its place, so nobody who paid had the badge the pricing page names)
  if (sup.early) has.add("early_premium");
  if (sup.on) has.add("premium");
  if (sup.years > 0) has.add("years");
  if (p.created < EARLY_PROFILE) has.add("early");
  if (level === "mod") has.add("mod");
  // the ones earned from clips (earned.js) bring their own line for the hover box, and Best of a game its name
  const won = Object.fromEntries(wins.map((e) => [e.id, e]));
  for (const k in won) has.add(k);
  // a higher step that was taken away for everyone (badgebook.js) hides nothing
  for (const k in STEPS) if (has.has(k) && B.defs[k]) has.delete(STEPS[k]);
  const text = (k) => (k === "years" && sup.years > 1 ? [`${sup.years} years of Premium`, `Has had Echo Premium for ${sup.years} years`]
    : k === "translator" && notes[k] ? [B.defs[k].name, `Helped put Echo in ${notes[k]}`] : [B.defs[k].name, B.defs[k].about]);
  return B.order.filter((k) => has.has(k)).map((k) => {
    const d = B.defs[k], m = { id: k, name: won[k]?.name || text(k)[0], about: won[k]?.about || text(k)[1], icon: d.icon, color: d.color, shape: d.shape, tier: d.tier, ...(d.shape === "pic" && d.pic ? { pic: d.pic } : {}), ...(won[k] ? { note: won[k].note } : {}), ...(at[k] ? { at: at[k] } : {}) };
    const when = won[k]?.when || whenOf(m, sup.since, p.created);
    return when ? { ...m, when } : m;
  });
}

/// The badges that come by themselves, for the admin list (21 Dec 2026: it showed only the ones given by hand). The same
/// rules as supporterOf, badgesOf and earnedOf, from numbers the list fetches for everyone at once. u = the account row
/// (polar_sub, sub_cents, plan_until, pcreated = when its profile was made), f = { since, months, tipped, views, likes,
/// shown (months with a Community clip), top }. Moderator isn't here: the list shows the role next to the name.
export function autoBadges(u, f, t = now(), B = bookOf([])) {
  const paying = !!u.polar_sub && u.sub_cents !== 0;
  const since = f.since || (paying ? Math.min(t, EARLY_SUPPORT - 1) : 0);
  const over = offPolar(u) && u.plan_until > 0 && u.plan_until < t;
  const has = new Set();
  if (since > 0 && since < EARLY_SUPPORT) has.add("early_premium");
  if (u.polar_sub && !over) has.add("premium");
  if (yearsOf(f.months)) has.add("years");
  if (u.pcreated && u.pcreated < EARLY_PROFILE) has.add("early");
  if (f.tipped) has.add("tipped");
  for (const id in reached({ views: f.views, likes: f.likes, months: f.shown, friends: u.invite_n }, B.rules)) has.add(id);
  if (f.top) has.add("top");
  return B.order.filter((k) => has.has(k));
}

/// everybody who has the Tipped Echo badge now: a tip that wasn't paid back, or the badge given by hand (the same as badgesOf)
export async function tippedAccounts(env) {
  const r = await env.DB.prepare("SELECT user_id FROM tips WHERE state = 'paid' AND user_id IS NOT NULL UNION SELECT user_id FROM badges WHERE badge = 'tipped'").all();
  return new Set((r.results || []).map((x) => x.user_id));
}

const escB = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const monthOf = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { month: "long", year: "numeric", timeZone: "UTC" });
/// the day a profile was made, in full (19 Dec 2026: "Here since 1 November 2026", was the month only)
export const dayOf = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

// the badges that run with a plan
const PLAN = /premium/;
/// Since when somebody has a badge: Premium since the plan started, one given by hand its month, Early the day the profile was made.
export function whenOf(m, premiumSince, created) {
  if (PLAN.test(m.id) && premiumSince) return { text: "Since {}", at: premiumSince };
  if (m.at) return { text: "Given {}", at: m.at };
  return m.id === "early" && created ? { text: "Here since {}", at: created, day: true } : null;
}

/// One badge with its hover box (name, what it's for, since when). The profile page and the "by ..." line on a share
/// page draw the same one. premiumSince: when the plan started (0 = unknown), created: when the profile was made.
export function badgeHtml(m, premiumSince, created) {
  const w = m.note ? null : whenOf(m, premiumSince, created), when = m.note || (w ? w.text.replace("{}", w.day ? dayOf(w.at) : monthOf(w.at)) : "");
  const icon = m.pic ? `<img src="${escB(m.pic)}" alt="">` : `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${m.icon}"/></svg>`;
  return `<span class="${badgeClass(m)}${PLAN.test(m.id) ? " shine" : ""}" tabindex="0" style="--b:${m.color}"><span class="m">${icon}${m.shape === "wide" ? `<b aria-hidden="true">${escB(m.name)}</b>` : ""}</span><span class="tip" role="tooltip"><i class="ti"><span class="m">${icon}</span></i><span><b>${escB(m.name)}</b>${escB(m.about)}${when ? `<em>${escB(when)}</em>` : ""}</span></span><span class="sr">${escB(m.name)}</span></span>`;
}

/// The hover box's look (needs .bd to be position: relative). --bs = the badge's size: the box sits above it.
/// On a phone it lies along the bottom of the screen: next to the badge it stuck out and made the page wider than the phone.
/// 21 Dec 2026: there nothing around a badge moves with a transform - a tapped badge stays :hover on a phone, and its lift
/// made the badge the box the fixed tip counted from, so the tip was squeezed to one word per line.
export const BADGE_TIP_CSS = `.bd .tip{position:absolute;left:50%;bottom:calc(100% + 13px);transform:translate(-50%,8px) scale(.94);transform-origin:50% 100%;display:flex;gap:12px;align-items:center;width:max-content;max-width:270px;padding:12px 16px 12px 12px;border-radius:14px;background:linear-gradient(155deg,color-mix(in srgb,var(--b) 24%,#1c1c20),#17171a 62%);border:1px solid color-mix(in srgb,var(--b) 45%,#ffffff1c);box-shadow:0 14px 34px #000b,0 0 30px color-mix(in srgb,var(--b) 28%,transparent);font-size:12.5px;line-height:1.4;color:#b8b8c0;text-align:left;font-weight:400;letter-spacing:0;white-space:normal;opacity:0;pointer-events:none;transition:opacity .16s,transform .26s cubic-bezier(.2,1.45,.4,1);z-index:5}.bd .tip:after{content:"";position:absolute;left:50%;top:100%;width:11px;height:11px;background:#17171a;border:solid color-mix(in srgb,var(--b) 45%,#ffffff1c);border-width:0 1px 1px 0;transform:translate(-50%,-6px) rotate(45deg)}.bd .tip b{display:block;color:#f5f5f7;font-weight:650;font-size:15px}.bd .tip em{display:block;margin-top:5px;font-style:normal;font-size:11px;font-weight:600;letter-spacing:.03em;color:color-mix(in srgb,var(--b) 55%,#e4e4ea)}.bd .ti{flex:none;width:42px;height:42px;display:block;--s:42px}.bd:hover .tip,.bd:focus-visible .tip{opacity:1;transform:translate(-50%,0) scale(1)}@media(hover:none){.bd:focus .tip{opacity:1;transform:translate(-50%,0) scale(1)}}@media(max-width:600px){.bd,.bd:hover,.bd:focus-visible,.bds,.nm.low.dsc .bds{transform:none}.bd .tip{position:fixed;left:16px;right:16px;bottom:16px;width:auto;max-width:none;transform:translateY(12px);z-index:60}.bd .tip:after{display:none}.bd:hover .tip,.bd:focus .tip{transform:none}}.bd:focus-visible{outline:2px solid var(--pc,#a78bfa);outline-offset:2px}.sr{position:absolute;width:1px;height:1px;overflow:hidden;clip-path:inset(50%)}`;

/// order.paid / order.refunded of Polar, only plans count. uid = the account it belongs to (polarhook.js). "first" = the first payment of a plan,
/// "refunded" = all of it went back. A refund whose payment never arrived leaves its row too, so the late payment doesn't count after it
export async function orderEvent(env, type, o, scramble, uid = null) {
  const meta = (o.product && o.product.metadata) || {}, id = String(o.id || "");
  if (!(Number(meta.quota_gb) > 0) || !id || !["order.paid", "order.refunded", "order.updated"].includes(type)) return false;
  const cents = Number(o.net_amount ?? o.total_amount) || 0, back = type === "order.refunded";
  if (cents <= 0 || (back && o.status !== "refunded" && (Number(o.refunded_amount) || 0) < cents)) return false;
  const { tax, fee } = realOf(o);
  // Polar may know its fee only after the payment: what was missing is filled in, and an update alone never makes a payment
  if (!back) await env.DB.prepare("UPDATE supporters SET tax = MAX(tax, ?), fee = MAX(fee, ?) WHERE id = ? AND (tax < 0 OR fee < 0)").bind(tax, fee, id).run();
  if (type === "order.updated") return true;
  const mail = o.customer && o.customer.email ? await scramble(String(o.customer.email)) : "";
  const r = await env.DB.prepare(`INSERT INTO supporters (id, user_id, mail, cents, currency, at, months, gone, tax, fee) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (id) DO ${back ? "UPDATE SET gone = 1" : "NOTHING"}`)
    .bind(id, uid, mail, cents, String(o.currency || "eur").toUpperCase(), Math.floor(Date.parse(o.created_at || "") / 1000) || now(), MONTHS[intervalOf(o.product, o.subscription)] || 0, back ? 1 : 0, tax, fee).run();
  if (back) return "refunded";
  // not a renewal, and only once when Polar sends it twice
  return r.meta && r.meta.changes && o.billing_reason === "subscription_create" ? "first" : true;
}

/// Admin: gives or takes a badge. { handle, badge, on }
export async function badgeSet(env, b) {
  const handle = String(b.handle || "").trim().toLowerCase().replace(/^@/, ""), badge = String(b.badge || "");
  const B = await book(env);
  if (!B.defs[badge]) return { error: "That badge doesn't exist", status: 404 };
  if (!B.hand.includes(badge)) return { error: "That badge comes by itself", status: 400 };
  const p = await env.DB.prepare("SELECT user_id FROM profiles WHERE handle = ?").bind(handle).first();
  if (!p) return { error: "Nobody has that @name", status: 404 };
  // the Translator's language goes with it ("Danish"); giving it again with a language only changes that
  const note = badge === "translator" ? String(b.note || "").trim().replace(/\s+/g, " ").slice(0, 40) : "";
  if (b.on === false) await env.DB.prepare("DELETE FROM badges WHERE user_id = ? AND badge = ?").bind(p.user_id, badge).run();
  else await env.DB.prepare("INSERT INTO badges (user_id, badge, at, note) VALUES (?, ?, ?, ?) ON CONFLICT (user_id, badge) DO UPDATE SET note = excluded.note WHERE excluded.note != ''").bind(p.user_id, badge, now(), note).run();
  return { ok: true };
}
