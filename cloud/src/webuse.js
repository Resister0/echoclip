// Who uses the website signed in (14 Dec 2026): the first time an account signs in on echoclip.link, opens the Customize
// page and saves something there. One row per account, dates only - no pages, no addresses. The admin page's Echo Cloud tab
// shows the counts and the list; the row goes with the account.
// A website session's token starts with "site_" (index.js authVerify, hand.js, discordauth.js), so Echo's own calls to the
// same routes never count.

export const WEBUSE_TABLES = [
  "CREATE TABLE IF NOT EXISTS webuse (user_id TEXT PRIMARY KEY, how TEXT NOT NULL, signed INTEGER NOT NULL, opened INTEGER, saved INTEGER)",
];
const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;

export const fromSite = (req) => /^Bearer site_/.test(req.headers.get("authorization") || "");

/// counting must never stop a sign-in or a save
async function quiet(write) {
  try { await write(); } catch (e) { console.log("webuse not counted", String(e)); }
}

/// signed in on the website: how = "email", "discord" or "echo" (the app's Customize button). The first time counts
export const noteSigned = (env, userId, how) =>
  quiet(() => env.DB.prepare("INSERT OR IGNORE INTO webuse (user_id, how, signed) VALUES (?, ?, ?)").bind(userId, how, now()).run());

/// opened the Customize page, or saved something on it. Someone whose sign-in is older than this table gets a row here,
/// with how = "before"
export async function noteUse(env, req, userId, what) {
  if (!fromSite(req)) return;
  const t = now(), col = what === "saved" ? "saved" : "opened";
  await quiet(() => env.DB.prepare(`INSERT INTO webuse (user_id, how, signed, ${col}) VALUES (?, 'before', ?, ?)
    ON CONFLICT(user_id) DO UPDATE SET ${col} = excluded.${col} WHERE ${col} IS NULL`).bind(userId, t, t).run());
}

/// the answer of a save, counted when it worked
export async function countSave(env, req, userId, answer) {
  if (answer.status === 200) await noteUse(env, req, userId, "saved");
  return answer;
}

/// the profile routes the Customize page shares with Echo, each counted when it came from the website (L = index.js)
export function profileRoutes(L) {
  return {
    "GET /profile/me": async (req, env, url, user) => {
      if (url.searchParams.has("customize")) await noteUse(env, req, user.id, "opened");
      return L.me(user, env, url.origin);
    },
    "POST /profile": async (req, env, url, user) => countSave(env, req, user.id, await L.save(req, user, env, url.origin)),
    "POST /profile/avatar": async (req, env, url, user) => countSave(env, req, user.id, await L.avatar(req, user, env, url.origin)),
    "POST /profile/media": async (req, env, url, user) => countSave(env, req, user.id, await L.media(req, user, env, url)),
  };
}

/// for the admin page. Saves from before the table still show: only the Customize page sets a profile's theme, so a
/// profile with one was saved there (its date isn't known)
export async function webUse(env, t = now()) {
  const rows = ((await env.DB.prepare(`SELECT u.email, w.how, w.signed, w.opened, w.saved, p.theme IS NOT NULL AS themed
    FROM users u LEFT JOIN webuse w ON w.user_id = u.id LEFT JOIN profiles p ON p.user_id = u.id
    WHERE u.plan != 'device' AND (w.user_id IS NOT NULL OR p.theme IS NOT NULL)`).all()).results) || [];
  return summary(rows, t);
}

export function summary(rows, t) {
  const list = rows.map((r) => ({ email: r.email, how: r.how || "before", signed: r.signed || 0, opened: r.opened || 0, saved: r.saved || 0, done: !!(r.saved || r.themed) }))
    .sort((a, b) => Math.max(b.signed, b.opened, b.saved) - Math.max(a.signed, a.opened, a.saved));
  const week = (k) => list.filter((r) => r[k] > t - 7 * DAY).length, by = (h) => list.filter((r) => r.how === h).length;
  return {
    // someone who saved their page or opened Customize was signed in on the website, also when that was before the table
    people: list.length, new_7d: list.filter((r) => r.how !== "before" && r.signed > t - 7 * DAY).length,
    how: { email: by("email"), discord: by("discord"), echo: by("echo"), before: by("before") },
    opened: list.filter((r) => r.opened || r.done).length, opened_7d: week("opened"),
    saved: list.filter((r) => r.done).length, saved_7d: week("saved"),
    list: list.slice(0, 2000),
  };
}
