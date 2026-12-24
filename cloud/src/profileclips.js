// The Clips list on a profile page: which game, order and page the address asks for, the clips for that, and how many
// clips each game has. A profile shows 60 clips at a time; with more, picking a game or an order asks the server, so it
// covers every clip and not only the ones on screen (21 Dec 2026).
import { list, LIVE } from "./social.js";

export const PER = 60;
const SORTS = new Set(["new", "old", "likes", "views"]);

/// ?g=<game>&s=<new|old|likes|views>&p=<page>; part=clips asks for the cards alone (the More button)
export function clipAsk(url) {
  const q = url.searchParams, s = q.get("s");
  return { g: (q.get("g") || "").slice(0, 100), s: SORTS.has(s) ? s : "new", p: Math.min(100, Math.max(1, parseInt(q.get("p"), 10) || 1)), part: q.get("part") === "clips" };
}

export async function clipsOf(env, user, a) {
  const rows = await list(env, { user, game: a.g, sort: a.s, page: a.p, limit: PER });
  return { rows: rows.slice(0, PER), more: rows.length > PER };
}

/// every game of the person's public clips with its count, most first
export async function gamesOf(env, user, t) {
  const r = await env.DB.prepare(`SELECT s.game AS g, COUNT(*) AS n FROM shares s WHERE ${LIVE} AND s.user_id = ? AND s.game != '' GROUP BY s.game ORDER BY n DESC, s.game LIMIT 80`).bind(t, user).all();
  return (r.results || []).map((x) => [x.g, x.n]);
}

export const moreHref = (handle, a) => `/u/${encodeURIComponent(handle)}?${new URLSearchParams({ ...(a.g ? { g: a.g } : {}), ...(a.s !== "new" ? { s: a.s } : {}), p: String(a.p + 1) })}`;

export const clipsOnly = (cards, more) => new Response(`<div id="clips">${cards}</div>${more}`, { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "no-store", "x-robots-tag": "noindex", "x-content-type-options": "nosniff" } });

/// The clip that stands beside the featured one, and what it is: { clip, tag }, or null when there is no other. Asked on its own, never taken from the
/// clips on the page: those are in the order somebody picked there. The tag has to be true with the featured clip counted: when that one is
/// the newest itself, the clip after it isn't "Newest clip" (24 Dec 2026).
export async function beside(env, user, featured) {
  const [liked, fresh, watched] = await Promise.all(["likes", "new", "views"].map((sort) => list(env, { user, sort, limit: 2 }))), is = (l) => l[0] && l[0].id !== featured;
  if (is(liked) && liked[0].likes > 0) return { clip: liked[0], tag: "liked" };
  if (is(fresh)) return { clip: fresh[0], tag: "newest" };
  if (is(watched) && watched[0].views > 0) return { clip: watched[0], tag: "watched" };
  return fresh[1] ? { clip: fresh[1], tag: "more" } : null;
}

/// how many public clips the person has, for the header
export const clipCount = async (env, user, t) => ((await env.DB.prepare(`SELECT COUNT(*) AS n FROM shares s WHERE ${LIVE} AND s.user_id = ?`).bind(t, user).first()) || {}).n || 0;
