// Share links in numbers, for the admin page (Echo Cloud > Share links > Numbers, 24 Dec 2026): how many are made, how often Discord and other
// apps draw a link's card, how often a link's page is watched, all per day, and what became of the links of the last 30 days.
//   slink:clip / slink:image   links made (Echo's clips, Lasso's pictures). Counted since 24 Dec 2026; before that a day is counted from the links
//                              that are still there, so a deleted one is missing
//   sembed:discord / :other    cards drawn: the same link in two channels can be one or two, Discord keeps a card for a while
//   sview                      a clip's plays: on the link's page and in Community, on the site and in Echo. Plays inside Discord never reach the server
//   lh:made|discord|views:<s>  the same three by the half hour (s = 0 to 47) since 24 Dec 2026, for the graph of today so far
import { ZONES, bumpSlot, rowsIn, slotOf } from "./zonedays.js";

/// when Discord drew a link's card for the first time, 0 = never. Says how many links end up there at all, which the cards per day can't
export const STAT_COLUMNS = [["discord_at", "INTEGER NOT NULL DEFAULT 0"]];
const DAYS = 30, SLOTS = 8, KEYS = { "slink:clip": "clip", "slink:image": "image", "sembed:discord": "discord", "sembed:other": "other", sview: "views" };
const now = () => Math.floor(Date.now() / 1000), sum = (l) => l.reduce((a, n) => a + n, 0);
const slot = (env, what) => bumpSlot(env, `lh:${what}`, ZONES);

/// a chat app fetches a link's card. Counting never stops the answer
export async function noteCard(env, bump, id, ua) {
  const discord = /discordbot/i.test(ua);
  try {
    await bump(env, discord ? "sembed:discord" : "sembed:other");
    if (discord) await Promise.all([slot(env, "discord"), env.DB.prepare("UPDATE shares SET discord_at = ? WHERE id = ? AND discord_at = 0").bind(now(), id).run()]);
  } catch (e) { console.log("link card not counted", String(e)); }
}

/// a new link; the same clip shared again keeps its link and isn't one
export const noteLink = (env, bump, image) => Promise.all([bump(env, image ? "slink:image" : "slink:clip"), slot(env, "made")]).catch((e) => console.log("new link not counted", String(e)));
/// a play (index.js shareView)
export async function noteView(env, bump) {
  await bump(env, "sview");
  await slot(env, "views").catch((e) => console.log("play not counted by the half hour", String(e)));
}

/// { days: [{ day, clip, image, discord, other, views, h }] oldest first; h = { made, discord, views }: 48 half hours each, on the last 8 days,
///   made, watched: Echo's links of these days that are still there,
///   known, posted: those anybody may open, made since the marks began, and how many of them Discord has drawn }
export async function linkStats(env, Z, t = now()) {
  // by the date, not 24 hours at a time: around a clock change that skips a day or has it twice
  const noon = Date.parse(`${Z.day(t)}T12:00:00Z`), dayAt = (i) => new Date(noon - (DAYS - 1 - i) * 864e5).toISOString().slice(0, 10);
  const days = [...Array(DAYS)].map((_, i) => ({ day: dayAt(i), clip: 0, image: 0, discord: 0, other: 0, views: 0 })), at = new Map(days.map((d) => [d.day, d])), last = days.slice(-SLOTS);
  for (const d of last) d.h = { made: Array(48).fill(0), discord: Array(48).fill(0), views: Array(48).fill(0) };
  for (const r of await rowsIn(env, Z, "stats", "day, k, n", days[0].day, "AND (k = 'sview' OR k LIKE 'sembed:%' OR k LIKE 'slink:%')")) {
    const d = at.get(r.day); if (d && KEYS[r.k]) d[KEYS[r.k]] += r.n;
  }
  for (const r of await rowsIn(env, Z, "stats", "day, k, n", last[0].day, "AND k LIKE 'lh:%'")) {
    const [, k, s] = r.k.split(":"), d = at.get(r.day); if (d && d.h && d.h[k] && +s >= 0 && +s < 48) d.h[k][+s] += r.n;
  }
  const from = t - (DAYS + 1) * 86400, there = {}, half = {};
  // by the quarter of an hour: every zone's midnight falls on one
  for (const r of (await env.DB.prepare("SELECT created / 900 AS q, kind = 'image' AS image, COUNT(*) AS n FROM shares WHERE created >= ? GROUP BY q, image").bind(from).all()).results || []) {
    const day = Z.day(r.q * 900), k = `${day} ${r.image ? "image" : "clip"}`; there[k] = (there[k] || 0) + r.n;
    if (at.get(day) && at.get(day).h) (half[day] = half[day] || Array(48).fill(0))[slotOf(Z, r.q * 900)] += r.n;
  }
  for (const d of days) for (const k of ["clip", "image"]) d[k] = Math.max(d[k], there[`${d.day} ${k}`] || 0);
  // a day from before the counting has its half hours from the links still there
  for (const d of last) if (half[d.day] && sum(half[d.day]) > sum(d.h.made)) d.h.made = half[d.day];
  const s = (await env.DB.prepare(`SELECT COUNT(*) AS made, SUM(views > 0) AS watched, SUM(gate IS NULL AND created >= m.first) AS known, SUM(gate IS NULL AND created >= m.first AND discord_at > 0) AS posted
    FROM shares, (SELECT MIN(discord_at) AS first FROM shares WHERE discord_at > 0) m WHERE kind != 'image' AND created >= ?`).bind(t - DAYS * 86400).first()) || {};
  return { at: t, days, made: s.made || 0, watched: s.watched || 0, known: s.known || 0, posted: s.posted || 0 };
}
