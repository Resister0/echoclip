// Public clips, likes and comments. A clip is public only when its owner says so; a share link stays what it was, a link
// for the people who have it. Writing needs a profile, an age of 13 or more and an account that isn't suspended.
import { knownGame } from "./onegame.js";
import { ALBUM_DROPS } from "./album.js";
import { lookFree, markOf, staffBadges } from "./badges.js";
import { smallFrame } from "./applook.js";
import { book } from "./badgebook.js";
import { nameInk, nameLook } from "./theme.js";
import { checkComment, checkWords, suspendedText, suspension } from "./mod.js";
import { isGame } from "./ranks.js";
import { TEXT_COLUMNS, folderGame, textOf, textSave, titleOf } from "./cliptext.js";
import { extras } from "./extras.js";
const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;
export const AGE = 13;
export const TEXT_MAX = 500;
const PAGE = 24;
/// from this many public clips on, the site links to /clips and search engines may show it
const ENOUGH = 20;

export const SOCIAL_TABLES = [
  "CREATE TABLE IF NOT EXISTS likes (share_id TEXT NOT NULL, user_id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (share_id, user_id))",
  "CREATE INDEX IF NOT EXISTS likes_user ON likes (user_id)",
  // parent = the comment it answers (0 = none); hidden = a moderator took it down
  "CREATE TABLE IF NOT EXISTS comments (id INTEGER PRIMARY KEY AUTOINCREMENT, share_id TEXT NOT NULL, user_id TEXT NOT NULL, parent INTEGER NOT NULL DEFAULT 0, text TEXT NOT NULL, at INTEGER NOT NULL, "
    + "hidden INTEGER NOT NULL DEFAULT 0, hidden_why TEXT, likes INTEGER NOT NULL DEFAULT 0)",
  "CREATE INDEX IF NOT EXISTS comments_share ON comments (share_id, parent)",
  "CREATE INDEX IF NOT EXISTS comments_user ON comments (user_id)",
  "CREATE TABLE IF NOT EXISTS comment_likes (comment_id INTEGER NOT NULL, user_id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (comment_id, user_id))",
  "CREATE INDEX IF NOT EXISTS comment_likes_user ON comment_likes (user_id)",
  // whoever somebody blocked can't like or comment on their clips
  "CREATE TABLE IF NOT EXISTS blocks (user_id TEXT NOT NULL, blocked TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user_id, blocked))",
];
/// public: 1 = on the Community page, 0 = not, -1 = a moderator took it off. talk = comments allowed
export const SOCIAL_COLUMNS = [["public", "INTEGER NOT NULL DEFAULT 0"], ["public_at", "INTEGER NOT NULL DEFAULT 0"], ["game", "TEXT"],
  ["talk", "INTEGER NOT NULL DEFAULT 1"], ["likes", "INTEGER NOT NULL DEFAULT 0"], ["comments", "INTEGER NOT NULL DEFAULT 0"], ...TEXT_COLUMNS];
export const SOCIAL_INDEX = "CREATE INDEX IF NOT EXISTS shares_public ON shares (public, public_at)";
export const USER_COLUMNS = [["age_at", "INTEGER NOT NULL DEFAULT 0"]];
/// clip = a public clip shown with the comment (picked from a list: a typed link is still refused)
export const COMMENT_COLUMNS = [["clip", "TEXT"]];

const bad = (error, status = 400, more = {}) => ({ error, status, ...more });
const rowsOf = async (env, sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
/// a public clip that can be seen right now; one "?" = the time
export const LIVE = "s.public = 1 AND s.hidden = 0 AND s.gate IS NULL AND s.kind != 'image' AND (s.expires = 0 OR s.expires > ?)";
export const isPublic = (row) => row.public === 1 && !row.hidden && !row.gate;
/// a person in a list: what their name and the frame around their picture are drawn from. sup = Echo Premium
export const WHO = "p.handle, p.name AS pname, p.avatar, p.color, p.color2, p.grad, p.ring, p.ringstyle, p.theme, p.user_id AS uid, (SELECT x.polar_sub IS NOT NULL FROM users x WHERE x.id = p.user_id) AS sup";
const CARD = `s.id, s.slug, s.title, s.key, s.game, s.dur, s.thumb, s.views, s.likes, s.comments, s.public_at, ${WHO}`;
const FROM = "FROM shares s JOIN profiles p ON p.user_id = s.user_id";

// ----- the Community page -----
/// icon = the game's own icon (from the game's program, sent by Echo for Echo Cloud): the one most people with public clips of
/// that game have; pic = a clip's picture when nobody's Echo sent an icon
/// An icon is kept under the name of the game's folder, and a folder can't have : * ? " < > | in it, while a clip says
/// "SCP: Secret Laboratory" (23 Dec 2026: that game had no icon although its player's Echo had sent one)
const iconFor = (g) => `gi.k IN (lower(trim(${g})), trim(${[":", "*", "?", '"', "<", ">", "|"].reduce((x, c) => `replace(${x}, '${c}', '')`, `lower(${g})`)}))`;
export const gamesAll = (env) => rowsOf(env, `SELECT s.game, COUNT(*) AS n, COUNT(DISTINCT s.user_id) AS people, MAX(CASE WHEN s.thumb THEN s.id END) AS pic,
  (SELECT gi.hash FROM game_icons gi WHERE ${iconFor("s.game")} AND gi.user_id IN (SELECT x.user_id FROM shares x WHERE x.public = 1 AND x.hidden = 0 AND x.game = s.game)
    GROUP BY gi.hash ORDER BY COUNT(*) DESC, MIN(gi.updated) LIMIT 1) AS icon
  ${FROM} WHERE ${LIVE} AND s.game != '' GROUP BY s.game ORDER BY n DESC, s.game LIMIT 500`, now());
/// the website's game tiles: only what counts as a game (ranks.js)
export const games = async (env) => (await gamesAll(env)).filter(isGame).slice(0, 12);
/// one game's icon (as games() picks it), "" when nobody's Echo sent one - for a clip's own page and the cards next to it
export async function gameIconOf(env, game) {
  if (!game) return "";
  const r = await env.DB.prepare(`SELECT gi.hash AS icon FROM game_icons gi WHERE ${iconFor("?1")} AND gi.user_id IN (SELECT x.user_id FROM shares x WHERE x.public = 1 AND x.hidden = 0 AND x.game = ?1)
    GROUP BY gi.hash ORDER BY COUNT(*) DESC, MIN(gi.updated) LIMIT 1`).bind(game).first();
  return (r && r.icon) || "";
}
// ----- search on the Community page -----
// a LIKE pattern that finds the words anywhere; %, _ and \ in what was typed are just letters
const likeOf = (q) => `%${q.replace(/[\\%_]/g, (c) => "\\" + c)}%`;
const SHOWN = "NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = p.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?))";
/// people (name or @name), clips (title, or the file's name when it has none) and games for what somebody typed.
/// Only what the Community page could show anyway: public clips, people who aren't suspended.
export async function find(env, q, { people = 8, clips = 24, games = 6 } = {}) {
  q = String(q || "").trim().slice(0, 60);
  if (q.length < 2) return { q, games: [], people: [], clips: [] };
  const w = likeOf(q), h = likeOf(q.replace(/^@/, "")), low = q.replace(/^@/, "").toLowerCase(), t = now();
  const [g, p, c] = await Promise.all([
    rowsOf(env, `SELECT s.game, COUNT(*) AS n, MAX(CASE WHEN s.thumb THEN s.id END) AS pic,
      (SELECT gi.hash FROM game_icons gi WHERE ${iconFor("s.game")} AND gi.user_id IN (SELECT x.user_id FROM shares x WHERE x.public = 1 AND x.hidden = 0 AND x.game = s.game)
        GROUP BY gi.hash ORDER BY COUNT(*) DESC, MIN(gi.updated) LIMIT 1) AS icon
      ${FROM} WHERE ${LIVE} AND s.game LIKE ? ESCAPE '\\' GROUP BY s.game ORDER BY n DESC, s.game LIMIT ?`, t, w, games),
    rowsOf(env, `SELECT ${WHO}, (SELECT COUNT(*) FROM shares s WHERE s.user_id = p.user_id AND ${LIVE}) AS n
      FROM profiles p WHERE (p.handle LIKE ? ESCAPE '\\' OR p.name LIKE ? ESCAPE '\\') AND p.listed = 1 AND ${SHOWN}
      ORDER BY p.handle = ? DESC, lower(p.name) = ? DESC, n DESC, p.handle LIMIT ?`, t, h, w, t, low, low, people),
    rowsOf(env, `SELECT ${CARD} ${FROM} WHERE ${LIVE} AND ${SHOWN} AND (s.title LIKE ? ESCAPE '\\' OR (COALESCE(s.title, '') = '' AND s.key LIKE ? ESCAPE '\\'))
      ORDER BY s.views + s.likes * 5 DESC, s.public_at DESC LIMIT ?`, t, t, w, w, clips),
  ]);
  return { q, games: g, people: p, clips: c };
}
/// sort: "new", "top" (all time), "month" or "best" (likes count more than views); days = only clips posted since then
export async function list(env, { sort = "new", game = "", page = 1, limit = PAGE, user = "", not = "", days = 0 } = {}) {
  const where = [LIVE], args = [now()];
  if (game) { where.push("s.game = ?"); args.push(game); }
  if (user) { where.push("s.user_id = ?"); args.push(user); }
  if (not) { where.push("s.id != ?"); args.push(not); }
  if (days) { where.push("s.public_at > ?"); args.push(now() - days * DAY); }
  if (sort === "month") { where.push("s.public_at > ?"); args.push(now() - 30 * DAY); }
  const by = { new: "s.public_at DESC", old: "s.public_at ASC", likes: "s.likes DESC, s.public_at DESC", views: "s.views DESC, s.public_at DESC", month: "s.views DESC, s.likes DESC, s.public_at DESC" }[sort] || "s.views + s.likes * 5 DESC, s.public_at DESC";
  return rowsOf(env, `SELECT ${CARD} ${FROM} WHERE ${where.join(" AND ")} ORDER BY ${by} LIMIT ? OFFSET ?`, ...args, limit + 1, (page - 1) * limit);
}
const NOT_SUSPENDED = "NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = c.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?))";
/// how many clips became public in the last 7 days, and from how many people
export const weekSize = (env) => env.DB.prepare(`SELECT COUNT(*) AS n, COUNT(DISTINCT s.user_id) AS people ${FROM} WHERE ${LIVE} AND s.public_at > ?`).bind(now(), now() - 7 * DAY).first();
/// who made the most-liked public clips in the last days (in one game, or all)
export const activeWeek = (env, { game = "", limit = 5, days = 7 } = {}) => rowsOf(env, `SELECT ${WHO}, COUNT(*) AS n, SUM(s.likes) AS likes ${FROM}
  WHERE ${LIVE} AND p.listed = 1 AND s.public_at > ?${game ? " AND s.game = ?" : ""} GROUP BY s.user_id ORDER BY SUM(s.likes) DESC, COUNT(*) DESC LIMIT ?`, now(), now() - days * DAY, ...(game ? [game] : []), limit);
/// the clips people are talking about: the newest comment first, like the threads of a forum
export const talked = (env, { game = "", limit = 6 } = {}) => rowsOf(env, `SELECT ${CARD}, MAX(c.at) AS last, COUNT(c.id) AS said, COUNT(DISTINCT c.user_id) AS people ${FROM}
  JOIN comments c ON c.share_id = s.id AND c.hidden = 0
  WHERE ${LIVE} AND s.talk = 1 AND ${NOT_SUSPENDED}${game ? " AND s.game = ?" : ""} GROUP BY s.id ORDER BY last DESC LIMIT ?`, now(), now(), ...(game ? [game] : []), limit);
/// how many clips and people a game has on the Community page
export const gameSize = (env, game) => env.DB.prepare(`SELECT COUNT(*) AS n, COUNT(DISTINCT s.user_id) AS people, SUM(s.comments) AS said FROM shares s WHERE ${LIVE} AND s.game = ?`).bind(now(), game).first();
export const following = (env, userId) => rowsOf(env, `SELECT ${CARD} ${FROM} JOIN follows f ON f.followee = s.user_id WHERE f.follower = ? AND ${LIVE} ORDER BY s.public_at DESC LIMIT 60`, userId, now());
let open = null, openAt = 0;
/// are there enough public clips to link to the page?
export async function enough(env) {
  if (open !== null && now() - openAt < 600) return open;
  const r = await env.DB.prepare(`SELECT COUNT(*) AS n FROM shares s WHERE ${LIVE}`).bind(now()).first();
  open = ((r && r.n) || 0) >= ENOUGH; openAt = now();
  return open;
}

// ----- what somebody has to be before they can write something other people see -----
const named = (env, id) => env.DB.prepare("SELECT handle FROM profiles WHERE user_id = ?").bind(id).first();
async function mayWrite(env, user) {
  const paused = await suspension(env, user.id);
  if (paused) return bad(suspendedText(paused), 403);
  if (!(await named(env, user.id))) return bad("You need a profile first. Make one in Echo, under Settings → Profile.", 403, { need: "profile" });
  if (!user.age_at) return bad(`Are you ${AGE} or older?`, 403, { need: "age" });
  return null;
}
/// why this person can't write at `owner`'s clips or wall, known before they typed a word (null = they can; the age is asked at the
/// first comment). An Echo from before 2.0.61 doesn't read it and hears the same at the end, from mayWrite.
export async function stopFor(env, user, owner) {
  const paused = await suspension(env, user.id);
  if (paused) return { need: "paused", say: suspendedText(paused) };
  if (!(await named(env, user.id))) return { need: "profile", say: "You need a profile first" };
  return user.id !== owner && (await blockedBy(env, owner, user.id)) ? { need: "blocked", say: "You can't comment here" } : null;
}
/// the same for an answer that has the comments: without it when it can't be looked up, and { need: "signin" } for a sign-in that ended
export async function withStop(env, user, owner, out, lapsed) {
  if (!out.talk || out.can === false && user) return out;
  const stop = user ? await extras("comments")("who may write", () => stopFor(env, user, owner)) : lapsed ? { need: "signin", say: "Signed out - sign in to Echo Cloud again" } : null;
  return stop ? { ...out, stop } : out;
}
export async function setAge(env, user) {
  await env.DB.prepare("UPDATE users SET age_at = ? WHERE id = ? AND age_at = 0").bind(now(), user.id).run();
  return { ok: true };
}
const blockedBy = (env, owner, other) => env.DB.prepare("SELECT 1 AS x FROM blocks WHERE user_id = ? AND blocked = ?").bind(owner, other).first();
export async function setBlock(env, user, handle, on) {
  const p = await env.DB.prepare("SELECT user_id FROM profiles WHERE handle = ?").bind(handle).first();
  if (!p) return bad("Nobody has that @name", 404);
  if (p.user_id === user.id) return bad("That's you");
  if (on === false) await env.DB.prepare("DELETE FROM blocks WHERE user_id = ? AND blocked = ?").bind(user.id, p.user_id).run();
  else await env.DB.batch([
    env.DB.prepare("INSERT OR IGNORE INTO blocks (user_id, blocked, at) VALUES (?, ?, ?)").bind(user.id, p.user_id, now()),
    env.DB.prepare("DELETE FROM follows WHERE (follower = ?1 AND followee = ?2) OR (follower = ?2 AND followee = ?1)").bind(p.user_id, user.id),
  ]);
  // their comments on my clips are hidden from now on (commentList), so the numbers on my clips change too
  await recountBy(env, p.user_id, user.id);
  return { ok: true };
}

// ----- making a clip public -----
/// b = { id, public?, talk?, title?, about?, game? }; gameOf = the game's name from the clip's folder, for when nobody typed one. The title and the
/// description are checked with the rest and everything is saved in one go, so a clip never goes up without the words that were typed for it
export async function setPublic(env, user, b, gameOf, allow) {
  const row = await env.DB.prepare("SELECT * FROM shares WHERE id = ? AND user_id = ? AND kind != 'image'").bind(String(b.id || ""), user.id).first();
  if (!row || (row.expires && row.expires < now())) return bad("That link is gone", 404);
  const words = b.title !== undefined || b.about !== undefined || b.game !== undefined;
  if (words && row.hidden) return bad("This link was taken down", 403);
  const paused = words ? await suspension(env, user.id) : null;
  if (paused) return bad(suspendedText(paused), 403);
  const text = await textOf(row, b, b.public === true || row.public === 1 ? (t) => checkWords(env, row.id, t) : null, now(), (g) => knownGame(env, g, row.id));
  if (text.error) return bad(text.error);
  const save = [];
  if (b.talk !== undefined) save.push(env.DB.prepare("UPDATE shares SET talk = ? WHERE id = ?").bind(b.talk ? 1 : 0, row.id));
  if (b.public === false && row.public === 1) save.push(env.DB.prepare("UPDATE shares SET public = 0 WHERE id = ?").bind(row.id));
  if (b.public === true && row.public !== 1) {
    if (row.public < 0) return bad("A moderator took this clip off the Community page. Questions: support@echoclip.link", 403);
    if (row.hidden) return bad("This link was taken down", 403);
    if (row.gate) return bad("A link with a password or a number of views can't be public. Take that off first");
    const no = (await mayWrite(env, user)) || (await checkWords(env, row.id, [text.set.title ?? row.title, text.set.about ?? row.about, text.set.game ?? row.game].filter(Boolean).join("\n")));
    if (no) return typeof no === "string" ? bad(no) : no;
    if (!(await allow(env, `public:${user.id}`, 25, DAY))) return bad("That's a lot of clips for one day. Try again tomorrow", 429);
    // nobody typed a game: the folder's name, written the way the other clips of that game have it (onegame.js)
    const own = row.game ?? String(gameOf(row) || "").slice(0, 60), game = text.set.game ?? ((await knownGame(env, own, row.id)) || own);
    save.push(env.DB.prepare("UPDATE shares SET public = 1, public_at = CASE WHEN public_at = 0 THEN ? ELSE public_at END, game = ? WHERE id = ?").bind(now(), game, row.id));
  }
  save.push(...textSave(env, row.id, text.set));
  if (save.length) await env.DB.batch(save);
  if (b.public === true) open = null;
  const r = await env.DB.prepare("SELECT public, talk, title, about, game, key FROM shares WHERE id = ?").bind(row.id).first();
  return { ok: true, public: r.public === 1, talk: !!r.talk, title: titleOf(r), about: r.about || "", game: r.game ?? gameOf(r) };
}

// ----- likes -----
const clip = (env, id) => env.DB.prepare(`SELECT s.* ${FROM} WHERE s.id = ? AND ${LIVE}`).bind(id, now()).first();
export async function like(env, user, id, on) {
  const row = await clip(env, id);
  if (!row) return bad("This clip isn't public (anymore)", 404);
  const paused = await suspension(env, user.id);
  if (paused) return bad(suspendedText(paused), 403);
  if (on !== false && (await blockedBy(env, row.user_id, user.id))) return bad("You can't do that here", 403);
  // the like and the clip's number go together, so an error means neither happened
  const done = await env.DB.batch([
    on === false ? env.DB.prepare("DELETE FROM likes WHERE share_id = ? AND user_id = ?").bind(id, user.id)
      : env.DB.prepare("INSERT OR IGNORE INTO likes (share_id, user_id, at) VALUES (?, ?, ?)").bind(id, user.id, now()),
    env.DB.prepare("UPDATE shares SET likes = (SELECT COUNT(*) FROM likes WHERE share_id = shares.id) WHERE id = ?").bind(id),
    env.DB.prepare("SELECT likes FROM shares WHERE id = ?").bind(id)]);
  const r = (done[2].results || [])[0];   // none when the link went away in that moment
  return { ok: true, liked: on !== false, likes: (r && r.likes) || 0 };
}
/// where a comment can be: a public clip (its id) or a profile wall ("@" + the owner's user id, see wall.js).
/// { owner, talk } or null when it's gone
export async function placeOf(env, at) {
  if (String(at).startsWith("@")) {
    const p = await env.DB.prepare("SELECT user_id, wall FROM profiles WHERE user_id = ?").bind(at.slice(1)).first();
    return p ? { owner: p.user_id, talk: (p.wall || 0) > 0, wall: p.wall || 0 } : null;
  }
  const row = await clip(env, at);
  return row ? { owner: row.user_id, talk: !!row.talk, row } : null;
}
export async function commentLike(env, user, cid, on) {
  const c = await env.DB.prepare("SELECT share_id FROM comments WHERE id = ? AND hidden = 0").bind(cid).first(), row = c && (await placeOf(env, c.share_id));
  if (!row) return bad("That comment is gone", 404);
  const paused = await suspension(env, user.id);
  if (paused) return bad(suspendedText(paused), 403);
  // blocked by the owner of the clip or the wall: nothing of theirs there, a like on a comment neither
  if (on !== false && (await blockedBy(env, row.owner, user.id))) return bad("You can't do that here", 403);
  await env.DB.batch([
    on === false ? env.DB.prepare("DELETE FROM comment_likes WHERE comment_id = ? AND user_id = ?").bind(cid, user.id)
      : env.DB.prepare("INSERT OR IGNORE INTO comment_likes (comment_id, user_id, at) VALUES (?, ?, ?)").bind(cid, user.id, now()),
    env.DB.prepare("UPDATE comments SET likes = (SELECT COUNT(*) FROM comment_likes WHERE comment_id = comments.id) WHERE id = ?").bind(cid)]);
  return { ok: true };
}

// ----- comments -----
const LINK = /https?:|www\.|\b[a-z0-9-]{2,}\.(com|net|org|gg|ru|xyz|link|io|tv|me|shop|site|online|info|top|cc|app|dev|dk|de|uk)\b/i;
// a clip's number of comments: the ones a visitor sees in the list (commentList), so without anybody whose suspension hides
// what they wrote and without people the clip's owner blocked
const SEEN = `SELECT COUNT(*) FROM comments c JOIN profiles p ON p.user_id = c.user_id WHERE c.share_id = shares.id AND c.hidden = 0
  AND c.user_id NOT IN (SELECT blocked FROM blocks WHERE user_id = shares.user_id)
  AND NOT EXISTS (SELECT 1 FROM suspended z WHERE z.user_id = c.user_id AND z.hide = 1 AND (z.until = 0 OR z.until > unixepoch()))`;
/// The number follows something that already happened (a comment was written, taken down, somebody was blocked): when it
/// can't be counted that is logged and the next count puts it right, but the thing itself isn't answered with an error
const counting = (name, ask) => extras("comments")(name, ask);
const recount = (env, id) => counting("the clip's number", () => env.DB.prepare(`UPDATE shares SET comments = (${SEEN}) WHERE id = ?`).bind(id).run());
/// every clip somebody commented on, or only the ones of `owner`: they were suspended, are back, or got blocked
export const recountBy = (env, userId, owner = "") => counting("the clips' numbers", () => env.DB.prepare(`UPDATE shares SET comments = (${SEEN})
  WHERE id IN (SELECT share_id FROM comments WHERE user_id = ?1) AND (?2 = '' OR user_id = ?2)`).bind(userId, owner).run());
const clean = (t) => String(t || "").replace(/\r/g, "").replace(/[\u0000-\u0009\u000b-\u001f\u007f​-‏‪-‮⁦-⁩]/g, "").replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
export async function comment(env, user, id, b, allow) {
  const row = await clip(env, id);
  if (!row) return bad("This clip isn't public (anymore)", 404);
  if (!row.talk) return bad("Comments are off for this clip", 403);
  if (!(await mayComment(env, row.user_id, user.id))) return bad("Only people the clip's owner follows can comment here", 403);
  return addComment(env, user, id, row.user_id, b, allow);
}
/// the owner's "who can comment on my clips": everybody (1, the start), people they follow (2) or nobody (0)
const clipMode = async (env, owner) => { const p = await env.DB.prepare("SELECT clipcm FROM profiles WHERE user_id = ?").bind(owner).first(); return p && p.clipcm !== undefined && p.clipcm !== null ? p.clipcm : 1; };
async function mayComment(env, owner, writer) {
  const m = await clipMode(env, owner);
  return writer === owner || m === 1 || (m === 2 && !!(await env.DB.prepare("SELECT 1 AS x FROM follows WHERE follower = ? AND followee = ?").bind(owner, writer).first()));
}
/// writes a comment at `at` (a clip id or a wall), after every check that's the same for both
export async function addComment(env, user, at, owner, b, allow) {
  const id = at;
  const no = await mayWrite(env, user);
  if (no) return no;
  if (await blockedBy(env, owner, user.id)) return bad("You can't do that here", 403);
  const text = clean(b.text), kid = String(b.clip || "");
  if (kid && (!/^[a-z0-9]{6,20}$/.test(kid) || !(await clip(env, kid)))) return bad("That clip isn't public (anymore)", 404);
  if (!text && !kid) return bad("Write something first");
  if (text.length > TEXT_MAX) return bad(`Up to ${TEXT_MAX} letters`);
  if (LINK.test(text)) return bad("Links aren't allowed in comments");
  let parent = Math.round(Number(b.parent) || 0);
  if (parent) {
    const p = await env.DB.prepare("SELECT id, parent FROM comments WHERE id = ? AND share_id = ? AND hidden = 0").bind(parent, id).first();
    if (!p) return bad("The comment you answer is gone", 404);
    parent = p.parent || p.id;   // one level deep
  }
  const same = await env.DB.prepare("SELECT 1 AS x FROM comments WHERE user_id = ? AND text = ? AND COALESCE(clip, '') = ? AND at > ?").bind(user.id, text, kid, now() - 600).first();
  if (same) return bad("You wrote that already");
  if (!(await allow(env, `cm1:${user.id}`, 5, 60)) || !(await allow(env, `cm:${user.id}`, 40, 3600))) return bad("Slow down a little - try again in a while", 429);
  const word = text ? await checkComment(env, text) : {};
  if (word.no) return bad(word.no);
  const r = await env.DB.prepare("INSERT INTO comments (share_id, user_id, parent, text, at, clip) VALUES (?, ?, ?, ?, ?, ?)").bind(id, user.id, parent, text, now(), kid || null).run();
  const cid = (r.meta || r).last_row_id;
  // it's written: what follows is ours to do, and an error there must not read as "not posted"
  if (word.flag) await counting("the word list's report", () => word.flag(cid));
  await recount(env, id);
  return { ok: true, id: cid };
}
/// its writer or the owner of the clip / the wall
export async function commentRemove(env, user, cid) {
  const c = await env.DB.prepare(`SELECT c.id, c.user_id, c.share_id, COALESCE(s.user_id, CASE WHEN c.share_id LIKE '@%' THEN substr(c.share_id, 2) END) AS owner
    FROM comments c LEFT JOIN shares s ON s.id = c.share_id WHERE c.id = ?`).bind(cid).first();
  if (!c) return bad("That comment is gone", 404);
  if (c.user_id !== user.id && c.owner !== user.id) return bad("Not your comment", 403);
  await env.DB.prepare("DELETE FROM comments WHERE id = ? OR parent = ?").bind(cid, cid).run();
  await recount(env, c.share_id);
  return { ok: true };
}
/// everything clip.js shows around a clip. user = who asks (null = nobody signed in)
export async function talk(env, id, user, lapsed = false) {
  const row = await env.DB.prepare("SELECT * FROM shares WHERE id = ? AND kind != 'image' AND (expires = 0 OR expires > ?)").bind(id, now()).first();
  if (!row || row.hidden) return bad("gone", 404);
  const owner = !!user && row.user_id === user.id, pub = isPublic(row);
  const mode = await clipMode(env, row.user_id);
  const out = { public: pub, talk: !!row.talk && mode !== 0, owner, ...(mode === 2 && user && !owner ? { can: await mayComment(env, row.user_id, user.id) } : {}), ...(owner ? { locked: row.public < 0, gate: !!row.gate, title: titleOf(row), about: row.about || "", game: row.game ?? folderGame(row.key), thumb: !!row.thumb, dur: row.dur || 0 } : {}) };
  if (!pub) return out;
  return { ...(await withStop(env, user, row.user_id, out, lapsed)), likes: row.likes, liked: !!user && !!(await env.DB.prepare("SELECT 1 AS x FROM likes WHERE share_id = ? AND user_id = ?").bind(id, user.id).first()),
    comments: out.talk ? await commentList(env, id, user, row.user_id) : [] };
}
/// the comments at a clip or a wall, as clip.js / talk.js show them; the writer sees their own taken-down ones
/// the most ids in one IN (...) list next to other values: D1 binds at most 100
export const IN_MAX = 90;
export async function commentList(env, at, user, owner) {
  const id = at, me = user ? user.id : "", t = now();
  const list = await rowsOf(env, `SELECT c.id, c.parent, c.text, c.at, c.likes, c.clip, c.hidden, c.hidden_why, c.user_id, p.handle, p.name, p.avatar, p.color, p.color2, p.grad, p.ring, p.ringstyle, p.theme,
      (u.polar_sub IS NOT NULL) AS sup,
      EXISTS (SELECT 1 FROM comment_likes l WHERE l.comment_id = c.id AND l.user_id = ?) AS liked
      FROM comments c JOIN profiles p ON p.user_id = c.user_id JOIN users u ON u.id = c.user_id
      LEFT JOIN suspended z ON z.user_id = c.user_id AND z.hide = 1 AND (z.until = 0 OR z.until > ?)
      WHERE c.share_id = ? AND z.user_id IS NULL AND (c.hidden = 0 OR c.user_id = ?)
        AND (c.user_id = ? OR c.user_id NOT IN (SELECT blocked FROM blocks WHERE user_id = ?)) ORDER BY c.at DESC LIMIT 400`, me, t, id, me, me, owner || "");
  // the clips shown with comments: only while they're still public. 90 like every other IN list: with the time that
  // made 101 values, over D1's 100, and the comments of a clip with 100 attached clips never loaded (15 Dec 2026)
  const ids = [...new Set(list.map((c) => c.clip).filter(Boolean))].slice(0, IN_MAX), clips = {};
  if (ids.length) for (const k of await rowsOf(env, `SELECT s.id, s.slug, s.title, s.key, s.game, s.dur, s.thumb, p.handle, p.name AS pname ${FROM} WHERE ${LIVE} AND s.id IN (${ids.map(() => "?").join(",")})`, t, ...ids))
    clips[k.id] = { id: k.id, href: `/s/${k.slug || k.id}`, title: (k.title || k.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Clip", game: k.game || "", dur: k.dur || 0, thumb: k.thumb ? `/s/${k.id}.jpg` : "", by: k.pname || k.handle };
  const staff = list.length ? await staffBadges(env) : {}, free = await lookFree(env), prem = markOf((await book(env)).defs.premium);
  return list.map((c) => ({ ...(c.clip ? { clip: clips[c.clip] || { gone: true } } : {}), id: c.id, parent: c.parent, text: c.text, at: c.at, likes: c.likes, liked: !!c.liked, mine: c.user_id === me,
      ...(c.hidden ? { hidden: c.hidden_why || "Taken down" } : {}),
      by: { handle: c.handle, name: c.name || c.handle, color: c.color, avatar: c.avatar ? `/u/${c.handle}/avatar.jpg?v=${c.avatar}` : "", owner: c.user_id === owner, sup: !!c.sup, ...(c.sup ? { supc: prem.cls, supb: prem } : {}), role: staff[c.user_id], look: nameLook(c, !!c.sup || free.has(c.user_id)), ink: nameInk(c), ...smallFrame(c, !!c.sup || free.has(c.user_id)) } }));
}

// ----- cleaning up -----
/// everything one account wrote or liked (its profile or the whole account goes)
export async function dropSocial(env, userId) {
  await env.DB.batch([
    // the numbers first, as they'll be without this person, while the tables still say where they were. Every clip and
    // comment at once and together with the deleting: until 22 Dec 2026 it stopped after 500 clips and left out comments' likes
    ...[
      "UPDATE shares SET likes = (SELECT COUNT(*) FROM likes l WHERE l.share_id = shares.id AND l.user_id != ?1) WHERE id IN (SELECT share_id FROM likes WHERE user_id = ?1)",
      `UPDATE shares SET comments = (${SEEN} AND c.user_id != ?1 AND c.parent NOT IN (SELECT id FROM comments WHERE user_id = ?1)) WHERE id IN (SELECT share_id FROM comments WHERE user_id = ?1)`,
      "UPDATE comments SET likes = (SELECT COUNT(*) FROM comment_likes l WHERE l.comment_id = comments.id AND l.user_id != ?1) WHERE id IN (SELECT comment_id FROM comment_likes WHERE user_id = ?1)",
      "DELETE FROM comments WHERE user_id = ?1 OR share_id = '@' || ?1 OR parent IN (SELECT id FROM comments WHERE user_id = ?1)",
      "DELETE FROM likes WHERE user_id = ?1",
      "DELETE FROM comment_likes WHERE user_id = ?1",
      "DELETE FROM blocks WHERE user_id = ?1 OR blocked = ?1",
      "UPDATE shares SET public = 0 WHERE user_id = ?1 AND public = 1", ...ALBUM_DROPS,
    ].map((q) => env.DB.prepare(q).bind(userId)),
  ]);
}
/// daily: what belonged to links that are gone
export async function cleanSocial(env) {
  await env.DB.batch([
    env.DB.prepare("DELETE FROM comments WHERE share_id NOT LIKE '@%' AND share_id NOT IN (SELECT id FROM shares)"),
    // a wall whose profile is gone
    env.DB.prepare("DELETE FROM comments WHERE share_id LIKE '@%' AND substr(share_id, 2) NOT IN (SELECT user_id FROM profiles)"),
    env.DB.prepare("DELETE FROM likes WHERE share_id NOT IN (SELECT id FROM shares)"),
    env.DB.prepare("DELETE FROM comment_likes WHERE comment_id NOT IN (SELECT id FROM comments)"),
  ]);
}

// ----- moderators -----
/// a comment for the report page and /mod
/// wall = the @name whose wall it's on (empty under a clip)
export const commentOf = (env, id) => env.DB.prepare(`SELECT c.*, p.handle, s.title, s.slug, w.handle AS wall FROM comments c LEFT JOIN profiles p ON p.user_id = c.user_id
  LEFT JOIN shares s ON s.id = c.share_id LEFT JOIN profiles w ON c.share_id LIKE '@%' AND w.user_id = substr(c.share_id, 2) WHERE c.id = ?`).bind(Number(id) || 0).first();
export async function commentHide(env, id, why) {
  const c = await commentOf(env, id);
  if (!c) return null;
  await env.DB.prepare("UPDATE comments SET hidden = ?, hidden_why = ? WHERE id = ?").bind(why ? 1 : 0, why || null, c.id).run();
  await recount(env, c.share_id);
  return c;
}
export const commentsBy = (env, userId) => rowsOf(env, `SELECT c.id, c.share_id, c.text, c.at, c.hidden, c.hidden_why, w.handle AS wall FROM comments c
  LEFT JOIN profiles w ON c.share_id LIKE '@%' AND w.user_id = substr(c.share_id, 2) WHERE c.user_id = ? ORDER BY c.at DESC LIMIT 40`, userId);
/// takes a clip off the Community page for good; its link keeps working
export async function unlist(env, id) {
  const r = await env.DB.prepare("UPDATE shares SET public = -1 WHERE id = ? AND kind != 'image'").bind(id).run();
  open = null;
  return ((r.meta || r).changes || 0) > 0;
}
