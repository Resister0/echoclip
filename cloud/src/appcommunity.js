// The Community pages for Echo, as plain lists: the same clips, games and people the website's page shows (social.js), in the
// same order (ranks.js). Open routes look the same for everybody and are kept a minute; the one with the account says whose
// clips somebody follows and what happened on their own clips. Nothing here counts as a view: Echo sends POST /s/<id>/view
// when a clip really plays, like the website.
//   GET /app/community           the week, the newest, all games, what's talked about, who clips this week
//   GET /app/community/clips     one list by page: ?list=new|month|top|game &game= &p=
//   GET /app/community/find      ?q= games, people, clips
//   GET /app/clip                ?id= one public clip with the clips next to it (its comments: GET /s/<id>/talk)
//   GET /app/community/me        signed in: me, the people I follow and their clips, who else there is, what's new for me
import { clipSides } from "./feed.js";
import { WHO, gameIconOf, LIVE, activeWeek, find, following, gameSize, gamesAll, list, talked, weekSize } from "./social.js";
import { busiest, isGame, onePerPerson, spread } from "./ranks.js";
import { nameInk } from "./theme.js";
import { smallFrame } from "./applook.js";
import { forgetLooks, lookFree } from "./badges.js";
import { titleOf } from "./cliptext.js";

const DAY = 86400, PAGE = 24, now = () => Math.floor(Date.now() / 1000);
/// the setup asks about Community only from here on: a page with one clip on it would be a sad first look
export const READY = { clips: 20, people: 10 };
const all = async (env, sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];

const COLOR = /^#[0-9a-f]{6}$/i;
/// people whose looks are drawn without a plan; read again before each answer (lookFree keeps it a minute)
let free = new Set();
/// a person: @name, name, colour, the colours their name is written in, their picture's address and the frame around it
export const personOf = (p) => ({ h: p.handle, name: p.pname || p.name || p.handle, col: COLOR.test(p.color || "") ? p.color : "#7c5cff", ink: nameInk(p), pic: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "", ...smallFrame(p, !!p.sup || free.has(p.uid || p.user_id)) });
export const cardOf = (s) => ({ id: s.id, title: titleOf(s) || "Clip", game: s.game || "", dur: s.dur || 0, pic: s.thumb ? `/s/${s.id}.jpg` : "", views: s.views || 0, likes: s.likes || 0, comments: s.comments || 0, at: s.public_at || 0, by: personOf(s) });
const gameOf = (g) => ({ name: g.game, n: g.n, people: g.people, week: g.week || 0, icon: g.icon ? `/g/${g.icon}.png` : "", pic: g.pic ? `/s/${g.pic}.jpg` : "", at: g.at || [] });

/// every game with public clips, the busiest first. at = when its newest clips came, so Echo can say how many are new since
/// somebody last looked without telling the server when that was
export async function gamesOfWeek(env) {
  const t = now(), rows = await gamesAll(env), last = await all(env, `SELECT s.game, s.user_id AS u, s.public_at AS at FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE ${LIVE} AND s.game != '' AND s.public_at > ? ORDER BY s.public_at DESC LIMIT 3000`, t, t - 30 * DAY);
  const by = new Map(rows.map((g) => [g.game, { ...g, at: [], week: 0, who: new Set() }]));
  for (const c of last) {
    const g = by.get(c.game);
    if (!g) continue;
    if (g.at.length < 20) g.at.push(c.at);
    if (c.at > t - 7 * DAY) { g.week++; g.who.add(c.u); }
  }
  return [...by.values()].filter(isGame).map((g) => ({ ...g, wpeople: g.who.size })).sort(busiest);
}

async function lastWord(env, id) {
  const c = await env.DB.prepare(`SELECT c.text, p.name, p.handle FROM comments c JOIN profiles p ON p.user_id = c.user_id WHERE c.share_id = ? AND c.hidden = 0 AND c.text != ''
    AND NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = c.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) ORDER BY c.at DESC LIMIT 1`).bind(id, now()).first();
  return c ? { by: c.name || c.handle, text: c.text } : null;
}
const talkOf = async (env, game) => Promise.all((await talked(env, { game, limit: 4 })).map(async (r) => ({ clip: cardOf(r), said: r.said, last: r.last, word: await lastWord(env, r.id) })));
const whoOf = async (env, game) => (await activeWeek(env, { game })).map((p) => ({ ...personOf(p), n: p.n, likes: p.likes || 0 }));

const publicSize = (env) => env.DB.prepare(`SELECT COUNT(*) AS n, COUNT(DISTINCT s.user_id) AS people FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE ${LIVE}`).bind(now()).first();
const enough = (sum) => (sum?.n || 0) >= READY.clips && (sum?.people || 0) >= READY.people;
let ready = { at: 0, yes: false };
/// is there enough to ask people about Community? Goes along with the update check's flags; looked up every 10 minutes, and
/// a yes stays one, so the setup's step doesn't come and go
export async function communityReady(env, t = now()) {
  if (ready.yes || t - ready.at < 600) return ready.yes;
  try {
    ready = { at: t, yes: enough(await publicSize(env)) };
  } catch (e) {
    ready = { at: t, yes: false };
    console.log("community: size not read", e && e.message);
  }
  return ready.yes;
}

async function front(env) {
  const t = now();
  const [week, fresh, size, games, talk, who, sum] = await Promise.all([list(env, { sort: "week", limit: 60 }), list(env, { sort: "new", limit: 30 }), weekSize(env), gamesOfWeek(env), talkOf(env, ""), whoOf(env, ""),
    publicSize(env)]);
  // this week's best; in a quiet week the newest clips stand there instead, without places
  const best = onePerPerson(week), ranked = week.length > 2, seen = new Set(), pool = [...best, ...fresh].filter((x) => !seen.has(x.id) && seen.add(x.id)), top = pool.slice(0, 3);
  const rest = spread(pool.slice(3).sort((a, b) => b.public_at - a.public_at)).slice(0, 12);
  return { v: 1, week: { n: size?.n || 0, people: size?.people || 0 }, ready: enough(sum), ranked,
    best: top.map(cardOf), fresh: rest.map(cardOf), at: fresh.map((s) => s.public_at), games: games.map(gameOf), talk, who };
}

async function clips(env, q) {
  const what = ["new", "month", "top", "game"].find((x) => x === q.get("list")) || "new", game = String(q.get("game") || "").slice(0, 60), page = Math.max(1, Math.min(200, parseInt(q.get("p"), 10) || 1));
  const sort = what === "game" ? (q.get("sort") === "new" ? "new" : "top") : what;
  if (what === "game" && !game) return { clips: [], more: false };
  const rows = await list(env, { sort, game: what === "game" ? game : "", page }), page1 = rows.slice(0, PAGE);
  const out = { clips: (sort === "new" && what === "new" ? spread(page1) : page1).map(cardOf), more: rows.length > PAGE };
  if (what !== "game" || page > 1) return out;
  const [size, talk, who, icon] = await Promise.all([gameSize(env, game), talkOf(env, game), whoOf(env, game), gameIconOf(env, game)]);
  return { ...out, game: { name: game, n: size?.n || 0, people: size?.people || 0, icon: icon ? `/g/${icon}.png` : "", pic: rows[0]?.thumb ? `/s/${rows[0].id}.jpg` : "" }, talk, who };
}

async function oneClip(env, id) {
  const s = await env.DB.prepare(`SELECT s.*, ${WHO} FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE s.id = ? AND ${LIVE}`).bind(id, now()).first();
  if (!s) return null;
  const [fans, icon, sides] = await Promise.all([env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(s.user_id).first(), gameIconOf(env, s.game), clipSides(env, s)]);
  return { clip: { ...cardOf(s), about: s.about || "", w: s.w || 0, h: s.h || 0, fps: s.fps || 0, kbps: s.kbps || 0, icon: icon ? `/g/${icon}.png` : "", fans: fans?.n || 0, slug: s.slug || s.id, talk: !!s.talk },
    sides: sides.filter((x) => x.rows.length).map((x) => ({ k: x.k, clips: x.rows.map((c) => ({ ...cardOf(c), icon: x.icons[c.game] ? `/g/${x.icons[c.game]}.png` : "" })) })) };
}

// ----- signed in -----
/// what happened on somebody's clips and wall in the last 30 days: comments with their words, likes and followers as numbers only
export async function activity(env, me) {
  const t = now(), from = t - 30 * DAY, fine = "NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = c.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) AND c.user_id NOT IN (SELECT blocked FROM blocks WHERE user_id = ?)";
  const [said, likes, fans] = await Promise.all([
    all(env, `SELECT c.id, c.text, c.at, c.share_id AS place, c.parent, ${WHO}, s.title, s.key, s.user_id AS owner, s.thumb, o.user_id AS asked
      FROM comments c JOIN profiles p ON p.user_id = c.user_id LEFT JOIN shares s ON s.id = c.share_id LEFT JOIN comments o ON o.id = c.parent
      WHERE c.hidden = 0 AND c.user_id != ? AND c.at > ? AND (s.id IS NULL OR (${LIVE})) AND (s.user_id = ? OR c.share_id = ? OR o.user_id = ?) AND ${fine} ORDER BY c.at DESC LIMIT 40`, me, from, t, me, `@${me}`, me, t, me),
    all(env, `SELECT s.id, s.title, s.key, s.thumb, COUNT(*) AS n, MAX(l.at) AS at FROM likes l JOIN shares s ON s.id = l.share_id WHERE s.user_id = ? AND l.user_id != ? AND l.at > ? AND ${LIVE} GROUP BY s.id ORDER BY at DESC LIMIT 12`, me, me, from, t),
    env.DB.prepare("SELECT COUNT(*) AS n, MAX(created) AS at FROM follows WHERE followee = ? AND created > ?").bind(me, from).first(),
  ]);
  const clipOf = (r) => (r.key ? { title: titleOf(r) || "Clip", pic: r.thumb ? `/s/${r.place || r.id}.jpg` : "" } : { title: "", pic: "" });
  return [
    ...said.map((c) => ({ k: c.asked === me && c.owner !== me ? "answer" : c.key ? "comment" : "wall", at: c.at, by: personOf(c), text: c.text, clip: c.key ? c.place : "", ...clipOf(c) })),
    ...likes.map((l) => ({ k: "likes", at: l.at, n: l.n, clip: l.id, ...clipOf(l) })),
    ...(fans?.n ? [{ k: "fans", at: fans.at, n: fans.n }] : []),
  ].sort((a, b) => b.at - a.at).slice(0, 50);
}

async function mine(env, user) {
  const t = now();
  free = await lookFree(env);
  const [p, feed, people, blocked, news, posted] = await Promise.all([
    env.DB.prepare(`SELECT ${WHO} FROM profiles p WHERE p.user_id = ?`).bind(user.id).first(), following(env, user.id),
    all(env, `SELECT ${WHO} FROM follows f JOIN profiles p ON p.user_id = f.followee WHERE f.follower = ? ORDER BY f.created DESC LIMIT 500`, user.id),
    all(env, "SELECT p.handle FROM blocks b JOIN profiles p ON p.user_id = b.blocked WHERE b.user_id = ? LIMIT 500", user.id), activity(env, user.id),
    all(env, "SELECT id FROM shares WHERE user_id = ? AND public = 1 AND (expires = 0 OR expires IS NULL OR expires > ?) ORDER BY public_at DESC LIMIT 500", user.id, t)]);
  // people to follow: whoever posted lately and wants to be found, with the games they clip
  const more = await all(env, `SELECT ${WHO}, COUNT(*) AS n, GROUP_CONCAT(DISTINCT s.game) AS games FROM shares s JOIN profiles p ON p.user_id = s.user_id
    WHERE ${LIVE} AND p.listed = 1 AND p.user_id != ? AND p.user_id NOT IN (SELECT followee FROM follows WHERE follower = ?) AND p.user_id NOT IN (SELECT blocked FROM blocks WHERE user_id = ?)
    AND NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = p.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) GROUP BY p.user_id ORDER BY MAX(s.public_at) DESC LIMIT 12`, t, user.id, user.id, user.id, t);
  return { me: p ? personOf(p) : null, age: !!user.age_at, feed: feed.map(cardOf), follows: people.map(personOf), more: more.map((x) => ({ ...personOf(x), n: x.n, games: String(x.games || "").split(",").filter(Boolean).slice(0, 3) })), blocked: blocked.map((b) => b.handle), news, posted: posted.map((s) => s.id) };
}

/// kept a minute per copy of the server: every Echo with a Community page open asks for the same thing
const kept = new WeakMap();
export const forget = (env) => { kept.delete(env.DB); forgetLooks(env); };
async function once(env, key, make) {
  let m = kept.get(env.DB);
  if (!m) kept.set(env.DB, (m = new Map()));
  const have = m.get(key);
  if (have && have.at > now() - 45) return have.v;
  const v = await make();
  if (m.size > 60) m.clear();
  m.set(key, { at: now(), v });
  return v;
}

/// L = { json, fail, allow, netOf }
export const appCommunityRoutes = (L) => {
  const open = (work) => async (req, env, url) => {
    if (!(await L.allow(env, `appcomm:${L.netOf(req)}`, 900, 3600))) return L.fail("Slow down a little - try again in a while", 429);
    free = await lookFree(env);
    const v = await work(env, url.searchParams);
    if (!v) return L.fail("This clip isn't public (anymore)", 404);
    const r = L.json(v);
    r.headers.set("cache-control", "public, max-age=60");
    return r;
  };
  return {
    "GET /app/community": open((env) => once(env, "front", () => front(env))),
    "GET /app/community/clips": open((env, q) => clips(env, q)),
    "GET /app/community/find": open(async (env, q) => {
      const r = await find(env, q.get("q"), { people: 12, clips: 24, games: 8 });
      return { q: r.q, games: r.games.filter((g) => g.icon || g.n > 1).map((g) => gameOf({ ...g, people: 0 })), people: r.people.map((p) => ({ ...personOf(p), n: p.n })), clips: r.clips.map(cardOf) };
    }),
    "GET /app/clip": open((env, q) => (/^[a-z0-9]{6,20}$/.test(q.get("id") || "") ? oneClip(env, q.get("id")) : null)),
  };
};
export const appCommunitySigned = (L) => ({
  "GET /app/community/me": async (req, env, url, user) => {
    if (!(await L.allow(env, `appme:${user.id}`, 300, 3600))) return L.fail("Slow down a little - try again in a while", 429);
    const r = L.json(await mine(env, user));
    r.headers.set("cache-control", "no-store");
    return r;
  },
});
