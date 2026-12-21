// Follower lists (8 Dec 2026): the follower count on echoclip.link/u/<name> opens who follows that page - but only the
// people who chose "Show me in follower lists" (Settings > Privacy). Everybody else is counted, never named: until then
// the privacy page promised that who follows whom is never shown, so nobody turns up in a list without saying yes.
// Profiles made since 20 Dec 2026 say yes from the start (the privacy page says so); Settings turns it off.
// profiles.fshow: NULL = not asked yet (the website shows one notice), 0 = no (or the notice closed with X), 1 = yes.
// A page that hides its numbers (Settings > Privacy > "Show followers and views") has no list either.

/// the most names one list shows; the rest are "and N more"
export const FOLLOW_LIST_MAX = 300;

/// GET /u/<name>/followers -> { total, people: [{ handle, name, avatar, color }], hidden } or null (no such page / numbers hidden)
export async function followersOf(env, handle) {
  const p = await env.DB.prepare("SELECT user_id, counts FROM profiles WHERE handle = ?").bind(handle).first();
  if (!p || Number(p.counts ?? 1) === 0) return null;
  const t = Math.floor(Date.now() / 1000);
  const all = await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(p.user_id).first();
  const people = ((await env.DB.prepare(`SELECT q.handle, q.name, q.avatar, q.color FROM follows f JOIN profiles q ON q.user_id = f.follower
      WHERE f.followee = ? AND q.fshow = 1 AND NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = f.follower AND (u.until IS NULL OR u.until = 0 OR u.until > ?))
      ORDER BY f.created DESC LIMIT ?`).bind(p.user_id, t, FOLLOW_LIST_MAX).all()).results) || [];
  return listOf((all && all.n) || 0, people);
}

/// rows -> what the page gets (pure, for the tests)
export function listOf(total, rows) {
  const people = rows.map((r) => ({ handle: r.handle, name: r.name || r.handle, avatar: r.avatar ? `/u/${r.handle}/avatar.jpg?v=${r.avatar}` : "", color: /^#[0-9a-f]{6}$/i.test(r.color || "") ? r.color : "#6a4cf5" }));
  return { total, people, hidden: Math.max(0, total - people.length) };
}

/// the list's look on the profile page (the dialog itself is built by profile.js)
export const FOLLOW_CSS = `.count.fl{font:inherit;font-size:15px;background-color:transparent;border:0;cursor:pointer;border-radius:0;color:#a0a0ab}.count.fl:hover{color:#efefef}
.count.fl:focus-visible{outline:2px solid #a996ff;outline-offset:2px}
dialog.fls{margin:auto;width:min(440px,calc(100vw - 32px));max-height:min(620px,calc(100vh - 64px));padding:24px 8px 16px 24px;border-radius:20px;border:1px solid #ffffff1f;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif;display:none;flex-direction:column}
dialog.fls[open]{display:flex}dialog.fls::backdrop{background:#000b}
.fls h3{margin:0 16px 14px 0;font-size:24px;font-weight:500;letter-spacing:-.02em;display:flex;align-items:center;justify-content:space-between;gap:12px}
.fls h3 button{width:36px;height:36px;border-radius:50%;border:0;background:none;color:#c4c4c4;cursor:pointer;display:grid;place-items:center}.fls h3 button:hover{background:#ffffff14;color:#efefef}
.fls h3 svg{width:18px;height:18px;stroke:currentColor;stroke-width:2;fill:none;stroke-linecap:round}
/* the list scrolls, which cut a row's highlight at the picture: the list reaches 10px further left instead, so the highlight has the same 14px to both edges of the box */
.fls ul{list-style:none;margin:0 0 0 -10px;padding:0 6px 0 0;overflow-y:auto;display:grid;gap:2px}
.fls li a{display:flex;align-items:center;gap:12px;padding:8px 10px;border-radius:10px;color:#efefef;text-decoration:none}.fls li a:hover{background:#ffffff0b}
.fls img,.fls .fav{flex:none;width:40px;height:40px;border-radius:50%;object-fit:cover;display:grid;place-items:center;font-weight:500;color:#fff}.fls .fav:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
.fls li span{min-width:0}.fls li b{display:block;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.fls li small{color:#a0a0ab;font-size:12.5px}
.fls p{margin:14px 16px 0 0;color:#a0a0ab;font-size:14px}.fls p a{color:#c4c4c4}
/* nobody yet: a quiet centred note instead of one grey line under a big title */
.fls .none{display:grid;justify-items:center;gap:6px;margin:6px 16px 10px 0;padding:22px 16px;border-radius:14px;background:#ffffff08;text-align:center}
.fls .none svg{width:30px;height:30px;stroke:#a0a0ab;stroke-width:1.6;fill:none;stroke-linecap:round;stroke-linejoin:round;margin-bottom:4px}
.fls .none b{color:#efefef;font-weight:500;font-size:16px}`;

/// The one "New: follower lists" notice: only for a profile made before the lists came (20 Dec 2026, 00:00 UTC) that
/// never answered. Anyone newer is in the lists from the start and never sees it, also when a profile row has no answer.
export const LISTS_CAME = 1797724800;
export function askLists(p) {
  return !!(p && p.fshow == null && Number(p.created) > 0 && Number(p.created) < LISTS_CAME);
}
