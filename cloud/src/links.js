// What an account can do with its share links: a name of its own, a password, a number of views, and the numbers of
// each clip. Setting a name, a password or a number of views and reading the numbers needs Echo Premium. What is set
// stays when the plan ends: a link never breaks and a password never falls off by itself.
import { folderGame } from "./cliptext.js";
import { checkLinkName, suspendedText, suspension } from "./mod.js";
const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;
const OPEN_SECONDS = 6 * 3600;      // how long a browser that got in stays in (one view of a link with a number of views)
const KEEP_DAYS = 90;               // the numbers per day
const MAX_NAMES = 200;              // names one account can hold

export const LINK_COLUMNS = [["slug", "TEXT"],
  // gate = a random code, set while the link has a password or a number of views; changes with every setting
  ["pw", "TEXT"], ["gate", "TEXT"], ["max_views", "INTEGER NOT NULL DEFAULT 0"], ["opens", "INTEGER NOT NULL DEFAULT 0"]];
export const LINK_TABLES = [
  "CREATE TABLE IF NOT EXISTS share_days (id TEXT NOT NULL, day TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (id, day))",
  "CREATE TABLE IF NOT EXISTS share_refs (id TEXT NOT NULL, host TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (id, host))",
];
export const LINK_INDEX = "CREATE UNIQUE INDEX IF NOT EXISTS shares_slug ON shares (slug) WHERE slug IS NOT NULL";
export const SHARE_NAME = "[a-z0-9][a-z0-9-]{1,39}";

const hex = (b) => [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, "0")).join("");
export const random = () => hex(crypto.getRandomValues(new Uint8Array(16)));
export const sha = async (t) => hex(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(t)));
export async function hashPw(pw, salt) {
  const k = await crypto.subtle.importKey("raw", new TextEncoder().encode(pw), "PBKDF2", false, ["deriveBits"]);
  return `${salt}:${hex(await crypto.subtle.deriveBits({ name: "PBKDF2", hash: "SHA-256", salt: new TextEncoder().encode(salt), iterations: 60000 }, k, 256))}`;
}
export const same = (a, b) => { let d = a.length ^ b.length; for (let i = 0; i < a.length; i++) d |= a.charCodeAt(i) ^ b.charCodeAt(i % (b.length || 1)); return d === 0; };

// ----- getting in -----
const cookieOf = (id) => `es_${id}`;
const passFor = (row) => sha(`${row.id}|${row.gate}|open`);
/// may this request see the clip? Always, unless the link has a password or a number of views.
export async function opened(req, row) {
  if (!row.gate) return true;
  const m = (req.headers.get("cookie") || "").match(new RegExp(`(?:^|;\\s*)${cookieOf(row.id)}=([0-9a-f]{64})`));
  return !!m && same(m[1], await passFor(row));
}
export const usedUp = (row) => row.max_views > 0 && row.opens >= row.max_views;
/// POST /s/<id>/open: the form of the page in front. pass = its owner or a moderator, who get in without using a view.
/// { ok, cookie } or { no: "wrong" | "slow" | "used" | "gone" }
export async function openLink(env, allow, req, id, pw, ip, pass) {
  const row = await env.DB.prepare("SELECT * FROM shares WHERE id = ?").bind(id).first();
  if (!row || row.hidden || row.kind === "image" || (row.expires && row.expires < now())) return { no: "gone" };
  if (!row.gate || (await opened(req, row))) return { ok: true };
  if (!pass) {
    if (row.pw) {
      if (!(await allow(env, `linkpw:${id}:${ip}`, 10, 3600)) || !(await allow(env, `linkpw:${id}`, 200, 3600))) return { no: "slow" };
      if (!same(await hashPw(String(pw || "").slice(0, 64), row.pw.split(":")[0]), row.pw)) return { no: "wrong" };
    }
    if (row.max_views > 0) {
      const r = await env.DB.prepare("UPDATE shares SET opens = opens + 1 WHERE id = ? AND opens < max_views").bind(id).run();
      if (!((r.meta || r).changes > 0)) return { no: "used" };
    }
  }
  return { ok: true, cookie: `${cookieOf(id)}=${await passFor(row)}; Path=/s; Max-Age=${OPEN_SECONDS}; HttpOnly; Secure; SameSite=Lax` };
}

// ----- numbers -----
// only these names are kept, never an address: everything else is "other", nothing at all is "direct"
const HOSTS = [["discord", /(^|\.)discord(app)?\.com$/], ["reddit", /(^|\.)(reddit\.com|redd\.it)$/], ["youtube", /(^|\.)(youtube\.com|youtu\.be)$/],
  ["x", /(^|\.)(x\.com|twitter\.com|t\.co)$/], ["twitch", /(^|\.)twitch\.tv$/], ["tiktok", /(^|\.)tiktok\.com$/], ["instagram", /(^|\.)instagram\.com$/],
  ["facebook", /(^|\.)(facebook\.com|messenger\.com)$/], ["steam", /(^|\.)(steamcommunity\.com|steampowered\.com)$/], ["search", /(^|\.)(google\.[a-z.]+|bing\.com|duckduckgo\.com)$/],
  ["profile", /(^|\.)echoclip\.link$/]];
export function fromWhere(ref) {
  if (!ref) return "direct";
  const h = String(ref).toLowerCase().slice(0, 100);
  const hit = HOSTS.find(([, re]) => re.test(h));
  return hit ? hit[0] : "other";
}
export async function countDay(env, id, ref) {
  const day = new Date().toISOString().slice(0, 10);
  await env.DB.batch([
    env.DB.prepare("INSERT INTO share_days (id, day, n) VALUES (?, ?, 1) ON CONFLICT(id, day) DO UPDATE SET n = n + 1").bind(id, day),
    env.DB.prepare("INSERT INTO share_refs (id, host, n) VALUES (?, ?, 1) ON CONFLICT(id, host) DO UPDATE SET n = n + 1").bind(id, fromWhere(ref)),
  ]);
}
/// daily: old days, and the numbers of links that are gone
export async function cleanNumbers(env) {
  const old = new Date(Date.now() - KEEP_DAYS * DAY * 1000).toISOString().slice(0, 10);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM share_days WHERE day < ? OR id NOT IN (SELECT id FROM shares)").bind(old),
    env.DB.prepare("DELETE FROM share_refs WHERE id NOT IN (SELECT id FROM shares)"),
  ]);
}
const lastDays = (n) => [...Array(n)].map((_, i) => new Date(Date.now() - (n - 1 - i) * DAY * 1000).toISOString().slice(0, 10));
async function numbers(env, userId, id) {
  const days = lastDays(30), one = id ? " AND s.id = ?" : "", args = id ? [userId, id] : [userId];
  const d = ((await env.DB.prepare(`SELECT d.day, SUM(d.n) AS n FROM share_days d JOIN shares s ON s.id = d.id WHERE s.user_id = ?${one} AND d.day >= ? GROUP BY d.day`).bind(...args, days[0]).all()).results) || [];
  const r = ((await env.DB.prepare(`SELECT r.host, SUM(r.n) AS n FROM share_refs r JOIN shares s ON s.id = r.id WHERE s.user_id = ?${one} GROUP BY r.host ORDER BY n DESC`).bind(...args).all()).results) || [];
  const at = new Map(d.map((x) => [x.day, x.n]));
  return { days: days.map((day) => ({ day, n: at.get(day) || 0 })), from: r };
}

// ----- the page "My links" -----
const view = (x) => ({ id: x.id, name: x.slug || "", title: x.title || x.key.split("/").pop().replace(/\.mp4$/i, ""), game: x.game ?? folderGame(x.key), path: x.key.split("/").slice(2).join("/"),
  created: x.created, expires: x.expires, thumb: !!x.thumb, dur: x.dur || 0, views: x.views || 0, password: !!x.pw, max_views: x.max_views || 0, opens: x.opens || 0, hidden: !!x.hidden,
  public: x.public === 1 && !x.hidden && !x.gate, locked: x.public < 0, talk: !!x.talk, likes: x.likes || 0, comments: x.comments || 0, about: x.about || "" });
/// Echo asks how often its links were watched: which of them are gone? One that ran out, or one nobody has any more. A link
/// of another account isn't "gone", so signing in to a second account never makes Echo forget the first one's links.
export async function goneLinks(env, user, ids) {
  const gone = [];
  for (let i = 0; i < ids.length; i += 90) {
    const part = ids.slice(i, i + 90);
    const rows = ((await env.DB.prepare(`SELECT id, user_id, expires FROM shares WHERE id IN (${part.map(() => "?").join(",")})`).bind(...part).all()).results) || [];
    const has = new Map(rows.map((r) => [r.id, r]));
    for (const id of part) { const r = has.get(id); if (!r || (r.user_id === user.id && r.expires && r.expires < now())) gone.push(id); }
  }
  return gone;
}
/// the file one of my links plays: a clip's own page only knows the link
export async function keyOfLink(env, user, id) {
  const r = await env.DB.prepare("SELECT key FROM shares WHERE id = ? AND user_id = ? AND hidden = 0").bind(String(id).slice(0, 40), user.id).first();
  return r ? r.key : "";
}
export async function myLinks(env, user, premium) {
  const rows = ((await env.DB.prepare("SELECT * FROM shares WHERE user_id = ? AND kind != 'image' AND (expires = 0 OR expires > ?) ORDER BY created DESC LIMIT 1000").bind(user.id, now()).all()).results) || [];
  // more = the list is cut: Echo's Cloud limit then deletes nothing, it can't see every link
  return { premium, links: rows.map(view), more: rows.length >= 1000, ...(premium ? await numbers(env, user.id) : {}) };
}
export async function linkNumbers(env, user, premium, id) {
  if (!premium) return { error: "The numbers of a clip are part of Echo Premium", status: 402 };
  return numbers(env, user.id, id);
}
const NAME_RE = new RegExp(`^${SHARE_NAME}$`);
const cleanName = (t) => String(t || "").trim().toLowerCase().replace(/[\s_]+/g, "-");
/// why a link can't have this name, null = it can. id = the link it's for ("" = one that isn't made yet), typing = nothing is saved yet
async function nameStop(env, id, name, reserved, typing = false) {
  if (name.length < 3 || !NAME_RE.test(name) || name.endsWith("-") || name.includes("--")) return { error: "A name is 3 to 40 letters, numbers and dashes" };
  if (reserved.has(name)) return { error: "That name is reserved. Pick another" };
  if (await env.DB.prepare("SELECT 1 AS x FROM shares WHERE (id = ? OR slug = ?) AND id != ?").bind(name, name, id).first()) return { error: "That name is taken. Pick another", status: 409 };
  const no = await checkLinkName(env, typing ? "" : id, name);
  return no ? { error: no } : null;
}
/// The name line in Echo's share menu: may this account name links (Echo Premium), what is this link called now (also after a plan
/// ended: Echo copies links with the name they have), and can it have the name being typed? Only looks, linkSave checks everything again
export async function linkName(env, user, premium, id, want, reserved) {
  const row = id ? await env.DB.prepare("SELECT id, slug FROM shares WHERE id = ? AND user_id = ? AND kind != 'image'").bind(id, user.id).first() : null;
  const now = { premium: !!premium, name: (row && row.slug) || "" }, name = cleanName(want);
  if (!premium || !name || name === now.name) return now;
  const no = await nameStop(env, row ? row.id : "", name, reserved, true);
  return { ...now, want: name, free: !no, taken: !!no && no.status === 409, why: no ? no.error : "" };
}
export async function linkSave(env, user, premium, b, reserved) {
  const row = await env.DB.prepare("SELECT * FROM shares WHERE id = ? AND user_id = ? AND kind != 'image'").bind(String(b.id || ""), user.id).first();
  if (!row || (row.expires && row.expires < now())) return { error: "That link is gone", status: 404 };
  if (row.hidden) return { error: "This link was taken down", status: 403 };
  const paused = await suspension(env, user.id);
  if (paused) return { error: suspendedText(paused), status: 403 };
  const set = {}, only = "That's part of Echo Premium";
  if (b.name !== undefined) {
    const name = cleanName(b.name);
    if (!name) set.slug = null;
    else if (name !== row.slug) {
      if (!premium) return { error: only, status: 402 };
      const have = await env.DB.prepare("SELECT COUNT(*) AS n FROM shares WHERE user_id = ? AND slug IS NOT NULL").bind(user.id).first();
      if (!row.slug && (have.n || 0) >= MAX_NAMES) return { error: `You have ${MAX_NAMES} names already. Take one off first` };
      const no = await nameStop(env, row.id, name, reserved);
      if (no) return no;
      set.slug = name;
    }
  }
  if (b.password !== undefined) {
    const pw = String(b.password || "");
    if (!pw) set.pw = null;
    else {
      if (!premium) return { error: only, status: 402 };
      if (pw.length < 4 || pw.length > 64) return { error: "A password has 4 to 64 characters" };
      set.pw = await hashPw(pw, random());
    }
  }
  if (b.views !== undefined) {
    const n = Math.round(Number(b.views) || 0);
    if (n > 0 && n !== row.max_views && !premium) return { error: only, status: 402 };
    if (n < 0 || n > 10000) return { error: "A number of views is 1 to 10,000" };
    if (n !== row.max_views) { set.max_views = n; set.opens = 0; }
  }
  if ("pw" in set || "max_views" in set) {
    const pw = "pw" in set ? set.pw : row.pw, max = "max_views" in set ? set.max_views : row.max_views;
    set.gate = pw || max ? random() : null;
    // a pinned clip plays on the profile page, a locked one can't
    if (set.gate) await env.DB.prepare("DELETE FROM pins WHERE share_id = ?").bind(row.id).run();
    if (set.gate && row.public === 1) set.public = 0;
  }
  const keys = Object.keys(set);
  if (keys.length) {
    try { await env.DB.prepare(`UPDATE shares SET ${keys.map((k) => `${k} = ?`).join(", ")} WHERE id = ?`).bind(...keys.map((k) => set[k]), row.id).run(); }
    // somebody took the name in between
    catch (e) { if (/unique/i.test(e.message)) return { error: "That name is taken. Pick another", status: 409 }; throw e; }
  }
  return { ok: true, link: view(await env.DB.prepare("SELECT * FROM shares WHERE id = ?").bind(row.id).first()) };
}

/// "Stop sharing" for a clip whose file waits for the daily cleanup: its row stays that long, so it leaves the Community page here,
/// with its likes and comments. A moderator's no (-1) stays a no.
export async function endLinks(env, user, ids, at) {
  if (!ids.length) return;
  await env.DB.batch(ids.flatMap((id) => [
    env.DB.prepare("UPDATE shares SET expires = ?, public = MIN(public, 0) WHERE id = ? AND user_id = ?").bind(at, id, user.id),
    env.DB.prepare("DELETE FROM likes WHERE share_id = ?").bind(id),
    env.DB.prepare("DELETE FROM comments WHERE share_id = ?").bind(id),
  ]));
}

/// A new link for a clip that had one. If the old one had ended, the clip is only a link again: being on the Community page is a new choice
export const openAgain = (env, id, expires, at) =>
  env.DB.prepare("UPDATE shares SET public = CASE WHEN expires > 0 AND expires <= ?1 THEN MIN(public, 0) ELSE public END, expires = ?2 WHERE id = ?3").bind(at, expires, id).run();

/// echoclip.link/links for the person signed in: the list, one clip's numbers, and a link's name, password or views.
/// L = { perks (who has the link extras), reserved, body, json, fail, allow }
export function linkRoutes(L) {
  return {
    "GET /my/links": async (req, env, url, user) => { const r = L.json(await myLinks(env, user, await L.perks(env, user))); r.headers.set("cache-control", "no-store"); return r; },
    "GET /my/numbers": async (req, env, url, user) => { const r = await linkNumbers(env, user, await L.perks(env, user), url.searchParams.get("id") || ""); return r.error ? L.fail(r.error, r.status) : L.json(r); },
    "GET /my/linkname": async (req, env, url, user) => {
      if (!(await L.allow(env, `linkname:${user.id}`, 600, 3600))) return L.fail("Slow down a little - try again in a while", 429);
      const q = (k, n) => (url.searchParams.get(k) || "").slice(0, n);
      const r = L.json(await linkName(env, user, await L.perks(env, user), q("id", 40), q("name", 60), L.reserved));
      r.headers.set("cache-control", "no-store");
      return r;
    },
    "POST /my/links": async (req, env, url, user) => {
      if (!(await L.allow(env, `links:${user.id}`, 120, 3600))) return L.fail("Slow down a little - try again in a while", 429);
      const r = await linkSave(env, user, await L.perks(env, user), await L.body(req), L.reserved);
      return r.error ? L.fail(r.error, r.status || 400) : L.json(r);
    },
  };
}
