// echoclip.link/settings: the account (sign-in ways, sign out elsewhere), privacy (found in search, numbers on the page,
// who can comment on my clips) and the people I blocked, plus everything the account has as one file to download.
// Deleting the account stays POST /account/delete and unlinking Discord POST /discord/unlink (index.js / discord.js).
import { WALL_MODES, wallMode } from "./wall.js";

const now = () => Math.floor(Date.now() / 1000);
/// profiles: listed = found in Community search and "active this week", and search engines may show the page;
/// counts = followers and views on the page; clipcm = who can comment on my public clips (numbers as the wall: 0 off, 1 all, 2 people I follow)
export const SETTINGS_COLUMNS = [["listed", "INTEGER NOT NULL DEFAULT 1"], ["counts", "INTEGER NOT NULL DEFAULT 1"], ["clipcm", "INTEGER NOT NULL DEFAULT 1"]];
const MODE_NAME = Object.fromEntries(Object.entries(WALL_MODES).map(([k, v]) => [v, k]));

/// a profile row -> what the page shows (a missing column = the old behaviour: shown, counted, everybody comments)
export function privacyOf(p) {
  const n = (v, d) => (v === undefined || v === null ? d : Number(v));
  return { listed: !!n(p.listed, 1), counts: !!n(p.counts, 1), clips: MODE_NAME[n(p.clipcm, 1)] || "all", wall: MODE_NAME[n(p.wall, 0)] || "off" };
}
/// what the page sent -> the columns to change; only what's there and valid, anything else is left out
export function privacyChanges(b) {
  const out = {};
  if (typeof b.listed === "boolean") out.listed = b.listed ? 1 : 0;
  if (typeof b.counts === "boolean") out.counts = b.counts ? 1 : 0;
  if (wallMode(b.clips) !== null) out.clipcm = wallMode(b.clips);
  if (wallMode(b.wall) !== null) out.wall = wallMode(b.wall);
  return out;
}

const rows = async (env, sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
const profileOf = (env, id) => env.DB.prepare("SELECT * FROM profiles WHERE user_id = ?").bind(id).first();

/// the people I blocked, newest first
export const blockList = (env, userId) => rows(env, `SELECT p.handle, p.name, p.avatar, b.at FROM blocks b JOIN profiles p ON p.user_id = b.blocked
  WHERE b.user_id = ? ORDER BY b.at DESC LIMIT 500`, userId);

/// GET /my/settings
export async function settingsGet(env, user, L) {
  const p = await profileOf(env, user.id);
  const others = await env.DB.prepare("SELECT COUNT(*) AS n FROM sessions WHERE user_id = ? AND token_hash != ?").bind(user.id, await L.sha256(L.tokenOf())).first();
  return {
    // paying = a Polar subscription (switched or cancelled on Polar's page); a plan given by hand has nothing to manage
    me: await L.meOf(env, user), paying: !!user.polar_sub && user.plan !== "free" && !String(user.polar_sub).startsWith("gift:"), discord: user.discord_id ? user.discord_name || "Discord" : "", others: (others && others.n) || 0,
    profile: p ? { handle: p.handle, ...privacyOf(p) } : null,
    blocks: (await blockList(env, user.id)).map((b) => ({ handle: b.handle, name: b.name || b.handle, avatar: b.avatar ? `/u/${b.handle}/avatar.jpg?v=${b.avatar}` : "", at: b.at })),
  };
}
/// POST /my/settings { listed?, counts?, clips?, wall? }
export async function settingsSave(env, user, b) {
  const c = privacyChanges(b), keys = Object.keys(c);
  if (!keys.length) return { error: "Nothing to change", status: 400 };
  const r = await env.DB.prepare(`UPDATE profiles SET ${keys.map((k) => `${k} = ?`).join(", ")}, updated = ? WHERE user_id = ?`).bind(...keys.map((k) => c[k]), now(), user.id).run();
  if (!((r.meta || r).changes > 0)) return { error: "Make your profile first", status: 404 };
  return { ok: true, profile: privacyOf({ ...(await profileOf(env, user.id)) }) };
}
/// POST /my/signout-others: every other browser and every Echo signed in with this account has to sign in again
export async function signOutOthers(env, user, token, sha256) {
  const r = await env.DB.prepare("DELETE FROM sessions WHERE user_id = ? AND token_hash != ?").bind(user.id, await sha256(token)).run();
  return { ok: true, gone: (r.meta || r).changes || 0 };
}

/// GET /my/data: the account, the profile, share links, comments, likes, follows and blocks as one JSON file.
/// The clips themselves are downloaded in Echo (they can be many GB).
export async function dataFile(env, user, origin) {
  const p = await profileOf(env, user.id), id = user.id;
  const strip = (o) => Object.fromEntries(Object.entries(o || {}).filter(([k, v]) => v !== null && v !== "" && !/^(user_id|token|.*_hash)$/.test(k)));
  const out = {
    made: new Date().toISOString(), site: origin,
    account: strip({ email: user.email, plan: user.plan, created: user.created, discord: user.discord_name || null, quota_bytes: user.quota_bytes }),
    profile: p ? strip(p) : null,
    links: await rows(env, "SELECT id, slug, title, kind, created, expires, views, public, game, likes, comments FROM shares WHERE user_id = ? ORDER BY created DESC LIMIT 5000", id),
    pins: await rows(env, "SELECT share_id, pos FROM pins WHERE user_id = ? ORDER BY pos", id),
    comments: await rows(env, `SELECT c.id, c.share_id AS at, c.parent, c.text, c.at AS written, c.clip, c.hidden, c.hidden_why FROM comments c WHERE c.user_id = ? ORDER BY c.at DESC LIMIT 5000`, id),
    likes: await rows(env, "SELECT share_id, at FROM likes WHERE user_id = ? ORDER BY at DESC LIMIT 5000", id),
    following: await rows(env, "SELECT p.handle, f.created FROM follows f JOIN profiles p ON p.user_id = f.followee WHERE f.follower = ? ORDER BY f.created DESC", id),
    followers: (await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(id).first() || {}).n || 0,
    blocked: (await blockList(env, id)).map((b) => ({ handle: b.handle, at: b.at })),
  };
  return new Response(JSON.stringify(out, null, 1), { headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store",
    "content-disposition": `attachment; filename="echo-account-${new Date().toISOString().slice(0, 10)}.json"` } });
}

/// the routes; L = what index.js lends (json, fail, body, meOf, sha256)
export function settingsRoutes(L) {
  const said = (x) => (x.error ? L.fail(x.error, x.status || 400) : L.json(x));
  const bearer = (req) => (req.headers.get("authorization") || "").slice(7).trim();
  return {
    "GET /my/settings": async (req, env, url, user) => {
      const r = L.json(await settingsGet(env, user, { ...L, tokenOf: () => bearer(req) }));
      r.headers.set("cache-control", "no-store");
      return r;
    },
    "POST /my/settings": async (req, env, url, user) => said(await settingsSave(env, user, await L.body(req))),
    "POST /my/signout-others": async (req, env, url, user) => said(await signOutOthers(env, user, bearer(req), L.sha256)),
    "GET /my/data": async (req, env, url, user) => dataFile(env, user, url.origin),
  };
}
