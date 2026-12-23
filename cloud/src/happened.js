// Echo's Activity page: what happened on somebody's clips and page in the last 30 days. The list `activity` (appcommunity.js)
// makes for every Echo comes in, and leaves with the rest a newer Echo shows: followers by name, likes on their own
// comments, the three totals on top and their most watched clips. Read only, part of GET /app/community/me (signed in).
// Followers are named only when they are in follower lists (Settings > Privacy, followers.js); everybody else is a number.
// Who liked something is never said to anyone, only how many.
import { LIVE, WHO } from "./social.js";
import { titleOf } from "./cliptext.js";

const DAY = 86400, NAMES = 30;
const FINE = "NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = c.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) AND c.user_id NOT IN (SELECT blocked FROM blocks WHERE user_id = ?)";

/// news = activity()'s list, whole: each kind has its own limit there, so many comments never push the followers out.
/// L = { all, personOf, cardOf, now }
export async function monthOf(env, me, news, L) {
  const t = L.now(), from = t - 30 * DAY;
  const [fans, cheers, [likes], [said], best, [shy]] = await Promise.all([
    L.all(env, `SELECT ${WHO}, f.created AS at FROM follows f JOIN profiles p ON p.user_id = f.follower WHERE f.followee = ? AND f.created > ? AND p.fshow = 1
      AND p.user_id NOT IN (SELECT blocked FROM blocks WHERE user_id = ?) AND NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = p.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) ORDER BY f.created DESC LIMIT ${NAMES}`, me, from, me, t),
    L.all(env, `SELECT c.text, c.share_id AS place, s.id, s.title, s.key, s.thumb, COUNT(*) AS n, MAX(l.at) AS at FROM comments c JOIN comment_likes l ON l.comment_id = c.id LEFT JOIN shares s ON s.id = c.share_id
      WHERE c.user_id = ? AND c.hidden = 0 AND l.user_id != ? AND l.at > ? AND (s.id IS NULL OR (${LIVE})) GROUP BY c.id ORDER BY at DESC LIMIT 12`, me, me, from, t),
    L.all(env, `SELECT COUNT(*) AS n FROM likes l JOIN shares s ON s.id = l.share_id WHERE s.user_id = ? AND l.user_id != ? AND l.at > ? AND ${LIVE}`, me, me, from, t),
    L.all(env, `SELECT COUNT(*) AS n FROM comments c LEFT JOIN shares s ON s.id = c.share_id WHERE c.hidden = 0 AND c.user_id != ? AND c.at > ? AND ((s.user_id = ? AND ${LIVE}) OR c.share_id = ?) AND ${FINE}`, me, from, me, t, `@${me}`, t, me),
    L.all(env, `SELECT s.*, ${WHO} FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE s.user_id = ? AND ${LIVE} AND s.public_at > ? AND s.views > 0 ORDER BY s.views DESC, s.public_at DESC LIMIT 3`, me, t, from),
    L.all(env, "SELECT MAX(f.created) AS at FROM follows f LEFT JOIN profiles p ON p.user_id = f.follower WHERE f.followee = ? AND f.created > ? AND COALESCE(p.fshow, 0) != 1", me, from),
  ]);
  const more = news.find((n) => n.k === "fans"), rest = more ? more.n - fans.length : 0;
  const list = [
    ...news.filter((n) => n.k !== "fans"),
    ...fans.map((f) => ({ k: "fan", at: f.at, by: L.personOf(f) })),
    // "shy" = all of them aren't in lists; with very many new followers "fans", the rest of any kind. The time is the
    // newest one's, so Echo can say there is something new
    ...(rest > 0 ? [{ k: fans.length < NAMES ? "shy" : "fans", at: shy?.at || (fans.length ? fans[fans.length - 1].at : more.at), n: rest }] : []),
    ...cheers.map((c) => ({ k: "cheers", at: c.at, n: c.n, text: c.text, clip: c.id || "", title: c.key ? titleOf(c) || "Clip" : "", pic: c.thumb ? `/s/${c.id}.jpg` : "" })),
  ].sort((a, b) => b.at - a.at);
  return { likes: likes?.n || 0, comments: said?.n || 0, fans: more ? more.n : 0, list, best: best.map(L.cardOf) };
}
