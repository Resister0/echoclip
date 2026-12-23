// Badges people earn by themselves from their clips: views on their best clip (Spotted, On fire, Legendary), likes
// from other people on one clip (Crowd favourite), months with a clip on the Community page (All year round), and the
// most liked Community clip of a game in a month (Best of <game>). The first three are counted when a profile is drawn,
// so they follow the clips that exist; the month's best is picked once by the daily job and kept for good.
import { folderGame } from "./cliptext.js";

export const EARNED_TABLES = [
  "CREATE TABLE IF NOT EXISTS top_clips (month TEXT NOT NULL, game TEXT NOT NULL, share_id TEXT NOT NULL, user_id TEXT NOT NULL, likes INTEGER NOT NULL, PRIMARY KEY (month, game))",
  "CREATE INDEX IF NOT EXISTS top_clips_user ON top_clips (user_id)",
  // a profile asks for one person's clips: without this every profile read the whole table
  "CREATE INDEX IF NOT EXISTS shares_user ON shares (user_id)",
];
/// what a badge that comes by itself counts: views or likes on one clip, months with a Community clip, friends who came with an invite
export const RULES = { legendary: ["views", 100000], on_fire: ["views", 10000], spotted: ["views", 1000], crowd: ["likes", 100], year_round: ["months", 12],
  crew_legend: ["friends", 25], crew_leader: ["friends", 10], crew_builder: ["friends", 3] };
export const TOP_LIKES = 5;
/// The rules somebody has reached: { id: number they have }, of each kind only the highest. have = { views, likes, months, friends }
export function reached(have, rules = RULES) {
  const best = {};
  for (const [id, [kind, n]] of Object.entries(rules)) if (Number(have[kind]) >= n && (!best[kind] || n > best[kind][1])) best[kind] = [id, n];
  return Object.fromEntries(Object.entries(best).map(([kind, [id]]) => [id, { kind, have: Number(have[kind]) }]));
}
/// the line in the badge's box, {} = the number; Echo translates the text and puts the number in
const LINE = { views: "Best clip: {} views", likes: "Best clip: {} likes", months: "{} months with a clip", friends: "{} friends joined" };

const now = () => Math.floor(Date.now() / 1000);
const num = (n) => Number(n).toLocaleString("en-US");
const monthName = (m) => new Date(`${m}-01T00:00:00Z`).toLocaleDateString("en-GB", { month: "long", year: "numeric", timeZone: "UTC" });
// a clip that counts: not hidden, not behind a password (its numbers stay private), not a picture, its link not run out
const LIVE = "s.user_id = ?1 AND s.hidden = 0 AND s.gate IS NULL AND s.kind != 'image' AND (s.expires = 0 OR s.expires > ?2)";

/// The earned badges of one person: [{ id, note, when, name? }], of each kind of rule only the highest.
export async function earnedOf(env, userId, t = now(), rules = RULES) {
  const r = await env.DB.prepare(`SELECT
      (SELECT MAX(s.views) FROM shares s WHERE ${LIVE}) AS views,
      (SELECT MAX(n) FROM (SELECT COUNT(*) AS n FROM likes l JOIN shares s ON s.id = l.share_id WHERE ${LIVE} AND l.user_id != ?1 GROUP BY l.share_id)) AS likes,
      (SELECT COUNT(DISTINCT strftime('%Y-%m', s.public_at, 'unixepoch')) FROM shares s WHERE ${LIVE} AND s.public = 1 AND s.public_at > 0) AS months,
      (SELECT invite_n FROM users WHERE id = ?1) AS friends,
      (SELECT month || '|' || game FROM top_clips WHERE user_id = ?1 ORDER BY month DESC LIMIT 1) AS top`).bind(userId, t).first() || {};
  const out = [];
  for (const [id, x] of Object.entries(reached(r, rules))) out.push({ id, note: LINE[x.kind].replace("{}", num(x.have)), when: { text: LINE[x.kind], n: num(x.have) } });
  if (r.top) { const [m, game] = String(r.top).split("|"); out.push({ id: "top", name: `Best of ${game}, ${monthName(m)}`, about: `Had the most liked ${game} clip that month`, note: monthName(m), when: { text: "{}", at: Date.parse(`${m}-01T00:00:00Z`) / 1000 } }); }
  return out;
}

/// The month before the one t is in, in UTC: { month: "2026-11", from, to } (to = the first second of t's month).
export function lastMonth(t) {
  const d = new Date(t * 1000), to = Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1), from = Date.UTC(d.getUTCFullYear(), d.getUTCMonth() - 1, 1);
  return { month: new Date(from).toISOString().slice(0, 7), from: from / 1000, to: to / 1000 };
}

/// Daily job, in the first week of a month: the most liked Community clip of each game last month (likes from other
/// people, at least TOP_LIKES) gets a row in top_clips. A game that already has its row keeps it.
export async function pickTops(env, t = now()) {
  if (new Date(t * 1000).getUTCDate() > 7) return 0;
  const { month, from, to } = lastMonth(t);
  const rows = (await env.DB.prepare(`SELECT s.id, s.user_id, s.game, s.key, s.public_at,
      (SELECT COUNT(*) FROM likes l WHERE l.share_id = s.id AND l.user_id != s.user_id) AS n
      FROM shares s WHERE s.public = 1 AND s.hidden = 0 AND s.gate IS NULL AND s.kind != 'image' AND s.public_at >= ? AND s.public_at < ?`).bind(from, to).all()).results || [];
  const best = new Map();
  for (const s of rows) {
    const game = String(s.game ?? folderGame(s.key)).trim().slice(0, 60);
    if (!game || s.n < TOP_LIKES) continue;
    const b = best.get(game);
    if (!b || s.n > b.n || (s.n === b.n && s.public_at < b.public_at)) best.set(game, s);
  }
  let added = 0;
  for (const [game, s] of best) {
    const r = await env.DB.prepare("INSERT OR IGNORE INTO top_clips (month, game, share_id, user_id, likes) VALUES (?, ?, ?, ?, ?)").bind(month, game, s.id, s.user_id, s.n).run();
    added += (r.meta || r).changes || 0;
  }
  return added;
}
