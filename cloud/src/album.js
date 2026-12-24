// ----- an album: one link for the clips of a whole evening (23 Dec 2026) -----
// echoclip.link/a/<id>. It holds share links, never files: a clip stays in its owner's space and is on the album for as long as its
// link works for everyone with it. Making one, adding clips and watching are free; a name of its own, a password and a picture on
// top are Echo Premium, and stay when the plan ends. The page is albumpage.js. What may be done and by whom is decided here only.
import { hashPw, random, same, sha } from "./links.js";
import { findListed, suspendedText, suspension } from "./mod.js";
import { WHO } from "./social.js";
import { isOff } from "./switches.js";

const now = () => Math.floor(Date.now() / 1000);
export const MAX_ALBUMS = 50, MAX_CLIPS = 200, MAX_EACH = 50;   // albums of one person, clips on one, clips of one person on it
const OPEN_SECONDS = 6 * 3600;   // like a share link's password (the privacy page says it)
export const ALBUM_ID = "[a-z0-9]{10}";

export const ALBUM_TABLES = [
  // open = others may add clips; head = the clip whose picture stands on top; hidden = taken down by a moderator
  "CREATE TABLE IF NOT EXISTS albums (id TEXT PRIMARY KEY, user_id TEXT NOT NULL, name TEXT NOT NULL DEFAULT '', head TEXT, open INTEGER NOT NULL DEFAULT 1, pw TEXT, gate TEXT, created INTEGER NOT NULL, hidden INTEGER NOT NULL DEFAULT 0)",
  "CREATE INDEX IF NOT EXISTS albums_user ON albums (user_id, created)",
  "CREATE TABLE IF NOT EXISTS album_clips (album TEXT NOT NULL, share_id TEXT NOT NULL, user_id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (album, share_id))",
  "CREATE INDEX IF NOT EXISTS album_clips_share ON album_clips (share_id)",
];
/// with the account (social.js dropSocial): their albums, and their clips on other people's
export const ALBUM_DROPS = [
  "DELETE FROM album_clips WHERE user_id = ?1 OR album IN (SELECT id FROM albums WHERE user_id = ?1)",
  "DELETE FROM albums WHERE user_id = ?1",
];

const rows = async (q) => (await q.all()).results || [];
/// a link everybody who has it can watch: not ended, not taken down, no password and no number of views
const WORKS = "s.kind != 'image' AND s.hidden = 0 AND s.gate IS NULL AND (s.expires = 0 OR s.expires > ?)";
const bad = (error, status = 400) => ({ error, status });
const list = (v) => [...new Set((Array.isArray(v) ? v : []).map((x) => String(x || "").toLowerCase()).filter((x) => /^[a-z0-9]{6,20}$/.test(x)))].slice(0, MAX_EACH);

export const albumRow = (env, id) => env.DB.prepare("SELECT * FROM albums WHERE id = ?").bind(String(id || "")).first();
/// "Clips from 23 December" until it has a name of its own
export const albumName = (a) => a.name || `Clips from ${new Date(a.created * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", timeZone: "UTC" })}`;
/// the clips that work right now, newest first, each with the person who made it (none = no profile)
export const albumClips = (env, id) => rows(env.DB.prepare(`SELECT s.id, s.slug, s.key, s.title, s.game, s.dur, s.thumb, s.views, s.likes, s.comments, s.created, a.user_id AS by_id, ${WHO}
  FROM album_clips a JOIN shares s ON s.id = a.share_id AND s.user_id = a.user_id LEFT JOIN profiles p ON p.user_id = a.user_id WHERE a.album = ? AND ${WORKS} ORDER BY s.created DESC, s.id LIMIT ${MAX_CLIPS}`).bind(id, now()));

// ----- a password -----
const cookieOf = (id) => `ea_${id}`;
const passFor = (a) => sha(`${a.id}|${a.gate}|album`);
/// may this browser see it?
export async function albumOpened(req, a) {
  if (!a.gate) return true;
  const m = (req.headers.get("cookie") || "").match(new RegExp(`(?:^|;\\s*)${cookieOf(a.id)}=([0-9a-f]{64})`));
  return !!m && same(m[1], await passFor(a));
}
const letIn = async (a) => `${cookieOf(a.id)}=${await passFor(a)}; Path=/a; Max-Age=${OPEN_SECONDS}; HttpOnly; Secure; SameSite=Lax`;
/// the form in front of it: { cookie } or { no: "wrong" | "slow" | "gone" }
export async function albumEnter(env, allow, id, pw, ip) {
  const a = await albumRow(env, id);
  if (!a || a.hidden) return { no: "gone" };
  if (a.pw) {
    if (!(await allow(env, `albumpw:${id}:${ip}`, 10, 3600)) || !(await allow(env, `albumpw:${id}`, 200, 3600))) return { no: "slow" };
    if (!same(await hashPw(String(pw || "").slice(0, 64), a.pw.split(":")[0]), a.pw)) return { no: "wrong" };
  }
  return { cookie: await letIn(a) };
}

// ----- what a signed-in person does with it -----
const paused = async (env, user) => { const s = await suspension(env, user.id); return s ? bad(suspendedText(s), 403) : null; };
/// may this person add? { error } or null. The one who made it always may
async function mayAdd(env, a, user) {
  if (a.user_id === user.id) return null;
  if (!a.open) return bad("Only the person who made this album adds clips to it", 403);
  const b = await env.DB.prepare("SELECT 1 AS x FROM blocks WHERE user_id = ? AND blocked = ?").bind(a.user_id, user.id).first();
  return b ? bad("You can't add clips here", 403) : null;
}
/// puts links of mine on it; what isn't mine or doesn't work for everyone is left out and counted
async function put(env, a, user, ids) {
  const t = now(), mine = [];
  for (let i = 0; i < ids.length; i += 50) {
    const part = ids.slice(i, i + 50);
    mine.push(...(await rows(env.DB.prepare(`SELECT s.id FROM shares s WHERE s.user_id = ? AND s.id IN (${part.map(() => "?").join(",")}) AND ${WORKS}`).bind(user.id, ...part, t))).map((r) => r.id));
  }
  // the limits stand in the statement itself, so two windows at once can't go past them. A link that ended leaves no gap behind it
  await env.DB.prepare("DELETE FROM album_clips WHERE album = ? AND share_id NOT IN (SELECT id FROM shares)").bind(a.id).run();
  let added = 0, full = false;
  for (const id of mine) {
    const r = await env.DB.prepare(`INSERT OR IGNORE INTO album_clips (album, share_id, user_id, at) SELECT ?1, ?2, ?3, ?4 WHERE (SELECT COUNT(*) FROM album_clips WHERE album = ?1) < ${MAX_CLIPS}
      AND (SELECT COUNT(*) FROM album_clips WHERE album = ?1 AND user_id = ?3) < ${MAX_EACH}`).bind(a.id, id, user.id, t).run();
    if ((r.meta || r).changes > 0) added++;
    else if (!(await env.DB.prepare("SELECT 1 AS x FROM album_clips WHERE album = ? AND share_id = ?").bind(a.id, id).first())) full = true;
  }
  return { added, left_out: ids.length - mine.length, full };
}
export async function albumNew(env, user, b, id) {
  const no = await paused(env, user);
  if (no) return no;
  if (await isOff(env, "albums")) return bad("New albums are switched off right now. Try again later", 503);
  const have = await env.DB.prepare("SELECT COUNT(*) AS n FROM albums WHERE user_id = ?").bind(user.id).first();
  if (have.n >= MAX_ALBUMS) return bad(`You have ${MAX_ALBUMS} albums already. Delete one first`);
  const a = { id, user_id: user.id };
  await env.DB.prepare("INSERT INTO albums (id, user_id, created) VALUES (?, ?, ?)").bind(id, user.id, now()).run();
  return { ok: true, id, ...(await put(env, a, user, list(b.clips))) };
}
export async function albumAdd(env, user, b) {
  const a = await albumRow(env, b.id);
  if (!a || a.hidden) return bad("This album is gone", 404);
  const no = (await paused(env, user)) || (await mayAdd(env, a, user));
  if (no) return no;
  const r = await put(env, a, user, list(b.clips));
  if (!r.added && r.full) return bad(`An album holds ${MAX_CLIPS} clips, ${MAX_EACH} of them from one person`);
  return { ok: true, ...r };
}
/// takes a clip off: its owner their own, the one who made the album any
export async function albumOut(env, user, b) {
  const a = await albumRow(env, b.id), clip = list([b.clip])[0] || "";
  if (!a) return bad("This album is gone", 404);
  const r = await env.DB.prepare("DELETE FROM album_clips WHERE album = ?1 AND share_id = ?2 AND (user_id = ?3 OR ?4 = 1)").bind(a.id, clip, user.id, a.user_id === user.id ? 1 : 0).run();
  return (r.meta || r).changes > 0 ? { ok: true } : bad("That clip isn't on this album any more", 404);
}
export async function albumSet(env, user, premium, b) {
  const a = await albumRow(env, b.id);
  if (!a || a.user_id !== user.id) return bad("This album is gone", 404);
  if (a.hidden) return bad("This album was taken down", 403);
  const no = await paused(env, user);
  if (no) return no;
  const set = {}, only = bad("That's part of Echo Premium", 402);
  if (b.open !== undefined) set.open = b.open ? 1 : 0;
  if (b.name !== undefined) {
    const name = String(b.name || "").replace(/[\u0000-\u001f\u007f\u200b-\u200f\u2028-\u202e]/g, " ").replace(/\s+/g, " ").trim();
    if (name !== a.name) {
      if (name && !premium) return only;
      if (name.length > 60) return bad("A name has at most 60 letters");
      if (name && (await findListed(env, name, "a", a.id))) return bad("That isn't allowed in a name. Pick another");
      set.name = name;
    }
  }
  if (b.password !== undefined) {
    const pw = String(b.password || "");
    if (pw && !premium) return only;
    if (pw && (pw.length < 4 || pw.length > 64)) return bad("A password has 4 to 64 characters");
    // everybody who was in has to type the new one
    Object.assign(set, pw ? { pw: await hashPw(pw, random()), gate: random() } : { pw: null, gate: null });
  }
  if (b.head !== undefined) {
    const head = list([b.head])[0] || null;
    if (head && head !== a.head && !premium) return only;
    if (head && !(await env.DB.prepare("SELECT 1 AS x FROM album_clips WHERE album = ? AND share_id = ?").bind(a.id, head).first())) return bad("That clip isn't on this album any more", 404);
    set.head = head;
  }
  const keys = Object.keys(set);
  if (keys.length) await env.DB.prepare(`UPDATE albums SET ${keys.map((k) => `${k} = ?`).join(", ")} WHERE id = ?`).bind(...keys.map((k) => set[k]), a.id).run();
  // the one who set the password doesn't have to type it right after
  return { ok: true, ...(set.gate ? { cookie: await letIn({ ...a, ...set }) } : {}) };
}
export async function albumEnd(env, user, id) {
  const a = await albumRow(env, id);
  if (!a || a.user_id !== user.id) return bad("This album is gone", 404);
  await env.DB.batch([env.DB.prepare("DELETE FROM album_clips WHERE album = ?").bind(a.id), env.DB.prepare("DELETE FROM albums WHERE id = ?").bind(a.id)]);
  return { ok: true };
}
/// my albums, newest first, with how many of their clips work
export async function albumsOf(env, user) {
  const l = await rows(env.DB.prepare(`SELECT a.*, (SELECT COUNT(*) FROM album_clips c JOIN shares s ON s.id = c.share_id WHERE c.album = a.id AND ${WORKS}) AS n FROM albums a WHERE a.user_id = ? ORDER BY a.created DESC`).bind(now(), user.id));
  return l.map((a) => ({ id: a.id, name: albumName(a), n: a.n, password: !!a.pw, open: !!a.open, hidden: !!a.hidden, created: a.created }));
}
/// what the page of an album shows me besides the clips: which of them are mine, may I add, and my links to pick from
export async function albumMine(env, user, id, premium) {
  const a = await albumRow(env, id);
  if (!a || a.hidden) return bad("This album is gone", 404);
  const own = a.user_id === user.id, no = await mayAdd(env, a, user);
  const links = no ? [] : await rows(env.DB.prepare(`SELECT s.id, s.title, s.key, s.game, s.dur, s.thumb, s.created, EXISTS (SELECT 1 FROM album_clips c WHERE c.album = ?1 AND c.share_id = s.id) AS on_it FROM shares s
    WHERE s.user_id = ?2 AND ${WORKS.replace("?", "?3")} ORDER BY s.created DESC LIMIT 300`).bind(a.id, user.id, now()));
  const mine = (await rows(env.DB.prepare("SELECT share_id FROM album_clips WHERE album = ? AND user_id = ?").bind(a.id, user.id))).map((r) => r.share_id);
  return { own, why: no ? no.error : "", mine, links: links.map((s) => ({ id: s.id, title: s.title || s.key.split("/").pop().replace(/\.mp4$/i, ""), game: s.game || "", dur: s.dur || 0, thumb: !!s.thumb, created: s.created, on: !!s.on_it })),
    ...(own ? { premium, name: a.name, given: albumName({ ...a, name: "" }), open: !!a.open, password: !!a.pw, head: a.head || "" } : {}) };
}

// ----- moderators -----
export async function albumReported(env, id) {
  const a = await env.DB.prepare("SELECT a.*, p.handle, (SELECT COUNT(*) FROM album_clips c WHERE c.album = a.id) AS n FROM albums a LEFT JOIN profiles p ON p.user_id = a.user_id WHERE a.id = ?").bind(id).first();
  // the clips by themselves, so a moderator can look at them when the album has a password
  return a ? { exists: true, title: albumName(a), hidden: a.hidden, by: a.handle || "", holds: a.n, clips: (await albumClips(env, a.id)).slice(0, 12).map((c) => c.id) } : { exists: false };
}
/// taken down or brought back; the clips on it have their own reports. -> the row, or null
export async function albumHide(env, id, on) {
  const a = await albumRow(env, id);
  if (a) await env.DB.prepare("UPDATE albums SET hidden = ? WHERE id = ?").bind(on ? 1 : 0, a.id).run();
  return a;
}

/// L = { body, json, fail, allow, netOf, perks, randomId }
export function albumRoutes(L) {
  const said = (r) => (r.error ? L.fail(r.error, r.status) : L.json(r));
  const slow = () => L.fail("Too many tries. Wait a moment and try again.", 429);
  const writes = (n, f) => async (req, env, url, user) => ((await L.allow(env, `album:${user.id}`, n, 3600)) ? said(await f(env, user, await L.body(req))) : slow());
  return {
    "GET /my/albums": async (req, env, url, user) => L.json({ albums: await albumsOf(env, user) }),
    "GET /my/album": async (req, env, url, user) => said(await albumMine(env, user, url.searchParams.get("id"), await L.perks(env, user))),
    "POST /my/album/new": async (req, env, url, user) => ((await L.allow(env, `albumnew:${user.id}`, 20, 86400)) ? said(await albumNew(env, user, await L.body(req), L.randomId())) : slow()),
    "POST /my/album/add": writes(120, albumAdd),
    "POST /my/album/out": writes(300, albumOut),
    "POST /my/album/set": async (req, env, url, user) => {
      if (!(await L.allow(env, `album:${user.id}`, 120, 3600))) return slow();
      const { cookie, ...r } = await albumSet(env, user, await L.perks(env, user), await L.body(req)), x = said(r);
      if (cookie) x.headers.append("set-cookie", cookie);
      return x;
    },
    "POST /my/album/end": writes(60, (env, user, b) => albumEnd(env, user, b.id)),
  };
}
