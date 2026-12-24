// Invite a friend (23 Dec 2026): every account has a link, echoclip.link/i/<code>. With a profile the friend sees the name and
// picture, without one only "A friend invites you": nothing else of the account is ever shown. When a friend who came with it
// really uses Echo, both get 1 GB more in Echo Cloud, up to 10 GB each. "Uses" = signed in on 3 different days and one clip in
// Echo Cloud or behind a link: both are things the server sees anyway, nothing new is sent.
// It counts by itself, also when nobody comes back for it: with the friend's first call of a day, when one of the two looks at the
// invite page, and in the daily job. A friend from the inviter's own home (or a second one from the same home) is kept, but held:
// it counts only after the admin let it.
// The space itself isn't written here: an account holds how many friends counted (invite_n) and whether its own invite did
// (invite_own), and settle() in planstate.js adds the GB to whatever plan it has. The switch off:invites stops new ones, and
// with them Echo's note; space somebody already has stays. off:invite_note stops only the note.
import { netKey } from "./newacc.js";
import { settle } from "./planstate.js";
import { shell, STEPS } from "./pages.js";
import { isOff } from "./switches.js";
import { suspendedText, suspension } from "./mod.js";
import { EXTRA_EACH, EXTRA_MAX, extraGb } from "./extra.js";
import { echoCard, isDiscord, personCard } from "./linkpages.js";
import { book } from "./badgebook.js";
import { badgeClass } from "./badges.js";
import { noRoom } from "./nightly.js";

export const NEED_DAYS = 3, NEW_DAYS = 14, OPEN_DAYS = 60, NET_DAYS = 30, NOTE_AFTER = 5;
export const INVITE_TABLES = [
  // net = the inviter's network, scrambled like in newacc.js, for 30 days after they looked at their invites
  "CREATE TABLE IF NOT EXISTS invite_codes (code TEXT PRIMARY KEY, user_id TEXT NOT NULL UNIQUE, made INTEGER NOT NULL, net TEXT, net_at INTEGER NOT NULL DEFAULT 0)",
  // one row per invited account. days / last_day are the day counter, emptied when it counts; counted = when it did, 0 = not yet
  "CREATE TABLE IF NOT EXISTS invites (friend_id TEXT PRIMARY KEY, by_id TEXT NOT NULL, at INTEGER NOT NULL, days INTEGER NOT NULL DEFAULT 1, last_day INTEGER NOT NULL DEFAULT 0, counted INTEGER NOT NULL DEFAULT 0, net TEXT)",
  "CREATE INDEX IF NOT EXISTS invites_by ON invites (by_id)",
  // one number, no account: the GB that deleted accounts had got, so the admin page's sum stays the whole program's
  "CREATE TABLE IF NOT EXISTS invite_gone (k TEXT PRIMARY KEY, gb INTEGER NOT NULL)",
];
/// invite_n = friends that counted (stays when one of them deletes the account), invite_own = this account came with an invite that
/// counted, invite_wait = the last day it was seen while its invite is open (0 = none open), invite_note = saw Echo's one note
/// invites.clip = the friend had a clip here at some point (its link may have run out since), held = same home, waits for the admin
export const INVITE_ROW_COLUMNS = [["clip", "INTEGER NOT NULL DEFAULT 0"], ["held", "INTEGER NOT NULL DEFAULT 0"]];
export const INVITE_COLUMNS = [["invite_n", "INTEGER NOT NULL DEFAULT 0"], ["invite_own", "INTEGER NOT NULL DEFAULT 0"], ["invite_wait", "INTEGER NOT NULL DEFAULT 0"], ["invite_note", "INTEGER NOT NULL DEFAULT 0"]];

const DAY = 86400, now = () => Math.floor(Date.now() / 1000), dayOf = (t) => Math.floor(t / DAY);
const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
// 32 letters and digits, none that look alike, so a random byte falls on each equally often
const LETTERS = "abcdefghijkmnpqrstuvwxyz23456789";
const newCode = () => [...crypto.getRandomValues(new Uint8Array(8))].map((b) => LETTERS[b & 31]).join("");
/// the code in what somebody typed: the code itself or the whole link, or ""
export const codeOf = (s) => (String(s || "").trim().toLowerCase().match(/^(?:.*\/i\/)?([a-km-np-z2-9]{8})\/?$/) || [])[1] || "";

const off = (env) => isOff(env, "invites");
const changed = (r) => (r.meta || r).changes || 0;

/// this account's code, made the first time it's asked for. Never for an account that was deleted while the call ran
async function codeFor(env, userId, net, t) {
  const get = () => env.DB.prepare("SELECT code FROM invite_codes WHERE user_id = ?").bind(userId).first();
  let r = await get();
  for (let i = 0; !r && i < 5; i++) {
    await env.DB.prepare("INSERT OR IGNORE INTO invite_codes (code, user_id, made) SELECT ?1, id, ?3 FROM users WHERE id = ?2").bind(newCode(), userId, t).run();
    r = await get();
  }
  if (r && net) await env.DB.prepare("UPDATE invite_codes SET net = ?, net_at = ? WHERE user_id = ?").bind(await netKey(env, net), t, userId).run();
  return r ? r.code : "";
}

const CLIP = (id) => `(EXISTS (SELECT 1 FROM shares s WHERE s.user_id = ${id} AND s.kind != 'image' AND s.hidden = 0) OR EXISTS (SELECT 1 FROM objects o WHERE o.user_id = ${id} AND o.share_only = 0))`;
/// a clip an open invite's friend has now is remembered (id = only this friend)
const seeClips = (env, id) => env.DB.prepare(`UPDATE invites SET clip = 1 WHERE counted = 0 AND clip = 0${id ? " AND friend_id = ?1" : ""} AND ${CLIP("invites.friend_id")}`).bind(...(id ? [id] : [])).run();
const isNew = (user, t) => user.plan !== "device" && !user.invite_own && user.created > t - NEW_DAYS * DAY;
const canTake = (user, t) => isNew(user, t) && !user.invite_wait;

/// Both get their GB. One transaction, so the friend is never closed without being added, and two calls at once add it once.
async function close(env, friendId, byId, freeBytes, t) {
  const open = "EXISTS (SELECT 1 FROM invites WHERE friend_id = ?1 AND by_id = ?2 AND counted = 0 AND held = 0)";
  const r = await env.DB.batch([
    env.DB.prepare(`UPDATE users SET invite_n = invite_n + 1 WHERE id = ?2 AND ${open}`).bind(friendId, byId),
    env.DB.prepare(`UPDATE users SET invite_own = 1, invite_wait = 0 WHERE id = ?1 AND ${open}`).bind(friendId, byId),
    env.DB.prepare("UPDATE invites SET counted = ?3, days = 0, last_day = 0 WHERE friend_id = ?1 AND by_id = ?2 AND counted = 0 AND held = 0 RETURNING friend_id").bind(friendId, byId, t),
  ]);
  if (!((r[2] && r[2].results) || []).length) return false;
  await settle(env, friendId, freeBytes, t);
  await settle(env, byId, freeBytes, t);
  return true;
}
/// Counts every invite that has all it needs (who = only this account's, as friend or as inviter). Returns how many.
export async function countReady(env, freeBytes, t = now(), who = "") {
  if (await off(env)) return 0;
  const l = (await env.DB.prepare(`SELECT friend_id, by_id FROM invites WHERE counted = 0 AND held = 0 AND clip = 1 AND days >= ?1${who ? " AND (friend_id = ?2 OR by_id = ?2)" : ""} LIMIT 300`).bind(NEED_DAYS, ...(who ? [who] : [])).all()).results || [];
  let n = 0;
  for (const x of l) if (noRoom(env)) break; else if (await close(env, x.friend_id, x.by_id, freeBytes, t)) n++;
  return n;
}

/// Echo's one note, once in a lifetime: a profile of 5 days and something shared
const noteDue = async (env, user, p, t) => !user.invite_note && !(await isOff(env, "invite_note")) && !!p && p.created < t - NOTE_AFTER * DAY
  && !!(await env.DB.prepare("SELECT 1 AS x FROM shares WHERE user_id = ? AND kind != 'image' LIMIT 1").bind(user.id).first());
/// The badges for bringing friends, fewest first, as the site and Echo draw them: { n = friends it takes, name, icon, ... }.
/// The highest one reached is the only one on a profile (earned.js reached).
export async function friendBadges(env) {
  const B = await book(env);
  return Object.entries(B.rules).filter(([id, r]) => r[0] === "friends" && B.defs[id]).sort((a, b) => a[1][1] - b[1][1]).slice(0, 5).map(([id, [, n]]) => {
    const d = B.defs[id], b = { id, tier: d.tier, shape: d.shape === "wide" ? "medal" : d.shape };
    return { n, name: d.name, about: d.about, icon: d.icon, color: d.color, shape: b.shape, tier: b.tier, cls: badgeClass(b), ...(d.shape === "pic" && d.pic ? { pic: d.pic } : {}) };
  });
}
/// what Echo shows: whether there are invites at all, and whether its note is due (GET /app/community/me, GET /me).
/// all = also what Settings shows: how many friends, and the badges. The note is only for people with a profile
export async function inviteForApp(env, user, all = false, t = now()) {
  if (await off(env)) return { invites: false };
  const p = await env.DB.prepare("SELECT created FROM profiles WHERE user_id = ?").bind(user.id).first();
  // invite_ask = new enough to say who invited them: Echo then has a button that opens the page that takes it
  const w = all ? await env.DB.prepare("SELECT COUNT(*) AS n FROM invites WHERE by_id = ? AND counted = 0 AND held = 0").bind(user.id).first() : null;
  return { invites: user.plan !== "device", ...(all ? { invite: { joined: user.invite_n || 0, waiting: (w && w.n) || 0, badges: await friendBadges(env) } } : {}), ...((await noteDue(env, user, p, t)) ? { invite_note: true } : {}), ...(canTake(user, t) ? { invite_ask: true } : {}) };
}

/// GET /my/invites: the link, how many friends, and where this account's own invite stands. Never who came.
export async function mine(env, user, net, origin, freeBytes, t = now()) {
  if (await off(env)) return { on: false };
  if (user.invite_wait) await seeClips(env, user.id);
  if (await countReady(env, freeBytes, t, user.id)) user = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(user.id).first();
  const p = await env.DB.prepare("SELECT handle, name, color, avatar, created FROM profiles WHERE user_id = ?").bind(user.id).first();
  const w = await env.DB.prepare("SELECT SUM(held = 0) AS open, SUM(held) AS held FROM invites WHERE by_id = ? AND counted = 0").bind(user.id).first();
  const own = user.invite_wait ? await env.DB.prepare("SELECT i.days, i.clip, i.held, i.counted, p.name, p.handle FROM invites i LEFT JOIN profiles p ON p.user_id = i.by_id WHERE i.friend_id = ?").bind(user.id).first() : null;
  const paused = await suspension(env, user.id), code = paused || user.plan === "device" ? "" : await codeFor(env, user.id, net, t);
  return {
    on: true, each: EXTRA_EACH, max: EXTRA_MAX, extra: extraGb(user), joined: user.invite_n || 0, waiting: (w && w.open) || 0, held: (w && w.held) || 0,
    ...(code ? { code, url: `${origin}/i/${code}` } : {}), ...(paused ? { paused: suspendedText(paused) } : {}),
    ...(p ? { me: { name: p.name || p.handle, color: /^#[0-9a-f]{6}$/i.test(p.color || "") ? p.color : "#7c5cff", pic: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${Number(p.avatar)}` : "" } } : {}),
    ask: canTake(user, t),
    ...(own && !own.counted ? { mine: { by: own.name || own.handle || "", used: own.days >= NEED_DAYS, clip: !!own.clip, held: !!own.held } } : {}),
    note: await noteDue(env, user, p, t), badges: await friendBadges(env),
  };
}

/// POST /invite/take { code }: this account came with that invite. quiet = nothing the page has to tell somebody who only opened a link.
/// held = the friend is from the inviter's home or from the home of a friend who came before
export async function take(env, user, raw, net, t = now()) {
  const no = (error, status = 400, quiet = false) => ({ error, status, quiet });
  if (await off(env)) return no("Invites are switched off right now", 503, true);
  const code = codeOf(raw);
  const c = code && await env.DB.prepare("SELECT * FROM invite_codes WHERE code = ?").bind(code).first();
  if (!c || (await suspension(env, c.user_id))) return no("That invite doesn't exist. Ask your friend for the link again.", 404);
  if (c.user_id === user.id) return no("That's your own invite. Send the link to a friend.", 400, true);
  // one that is held can be changed for another friend's
  const had = await env.DB.prepare("SELECT by_id, held FROM invites WHERE friend_id = ? AND counted = 0").bind(user.id).first();
  if (user.invite_own || (had && (!had.held || had.by_id === c.user_id))) return no("You already used an invite", 409, true);
  if (!isNew(user, t)) return no(`An invite only works in the first ${NEW_DAYS} days of an account`, 409, true);
  if (await env.DB.prepare("SELECT 1 AS x FROM invites WHERE friend_id = ? AND by_id = ?").bind(c.user_id, user.id).first()) return no("You can't use an invite from someone you invited", 409, true);
  const nk = await netKey(env, net);
  const held = c.net === nk || !!(await env.DB.prepare("SELECT 1 AS x FROM invites WHERE by_id = ? AND net = ? AND friend_id != ?").bind(c.user_id, nk, user.id).first());
  if (!(await start(env, user.id, c.user_id, held, nk, t, !!had))) return no("You already used an invite", 409, true);
  const p = await env.DB.prepare("SELECT name, handle FROM profiles WHERE user_id = ?").bind(c.user_id).first();
  return { ok: true, by: p ? p.name || p.handle : "", each: EXTRA_EACH, ...(held ? { held: true } : {}) };
}
async function start(env, friendId, byId, held, nk, t, again) {
  if (again) await env.DB.prepare("DELETE FROM invites WHERE friend_id = ? AND counted = 0 AND held = 1").bind(friendId).run();
  if (!changed(await env.DB.prepare("INSERT OR IGNORE INTO invites (friend_id, by_id, at, days, last_day, net, held) VALUES (?, ?, ?, 1, ?, ?, ?)").bind(friendId, byId, t, dayOf(t), nk, held ? 1 : 0).run())) return false;
  await env.DB.prepare("UPDATE users SET invite_wait = ? WHERE id = ?").bind(dayOf(t), friendId).run();
  return true;
}

/// is there anything to count for this signed-in call? No question to the database: the account's row is read for every call anyway
export const dueInvite = (user, t = now()) => !!user.invite_wait && user.invite_wait < dayOf(t);

/// The first signed-in call of a day while an invite is open: one more day, and with enough days and a clip both get their GB. True = it counted.
export async function countInvite(env, user, freeBytes, t = now()) {
  const d = dayOf(t);
  await env.DB.prepare("UPDATE invites SET days = days + 1, last_day = ? WHERE friend_id = ? AND counted = 0 AND last_day < ?").bind(d, user.id, d).run();
  await seeClips(env, user.id);
  const r = await env.DB.prepare("SELECT counted FROM invites WHERE friend_id = ?").bind(user.id).first();
  // the inviter deleted the account, or 60 days went by: nothing is open anymore
  await env.DB.prepare("UPDATE users SET invite_wait = ? WHERE id = ?").bind(r && !r.counted ? d : 0, user.id).run();
  return !!r && !r.counted && (await countReady(env, freeBytes, t, user.id)) > 0;
}

/// Daily: counts what is ready. Day counters of invites that never counted go after 60 days, the scrambled networks after 30. Whatever counted in the
/// last two days is settled once more, in case the server stopped between counting and adding the space.
export async function invitesDaily(env, freeBytes, t = now()) {
  // first everyone who has all it needs, so an invite never runs out on the day it would have counted
  await seeClips(env);
  await countReady(env, freeBytes, t);
  await env.DB.batch([
    env.DB.prepare("UPDATE users SET invite_wait = 0 WHERE invite_wait > 0 AND id IN (SELECT friend_id FROM invites WHERE counted = 0 AND at < ?)").bind(t - OPEN_DAYS * DAY),
    env.DB.prepare("DELETE FROM invites WHERE counted = 0 AND at < ?").bind(t - OPEN_DAYS * DAY),
    env.DB.prepare("UPDATE invites SET net = NULL WHERE net IS NOT NULL AND at < ?").bind(t - NET_DAYS * DAY),
    env.DB.prepare("UPDATE invite_codes SET net = NULL, net_at = 0 WHERE net IS NOT NULL AND net_at < ?").bind(t - NET_DAYS * DAY),
  ]);
  const fresh = (await env.DB.prepare("SELECT friend_id, by_id FROM invites WHERE counted > ?").bind(t - 2 * DAY).all()).results || [];
  for (const id of new Set(fresh.flatMap((r) => [r.friend_id, r.by_id]))) if (noRoom(env)) break; else await settle(env, id, freeBytes, t);
}

/// Admin: a friend's invite was a fake. Both lose what it gave; over the space then means the usual mails and days.
export async function takeBack(env, friendId, freeBytes, t = now()) {
  const r = await env.DB.prepare("SELECT by_id, counted FROM invites WHERE friend_id = ?").bind(friendId).first();
  if (!r) return { error: "They didn't come with an invite", status: 404 };
  await env.DB.batch([
    env.DB.prepare("UPDATE users SET invite_n = MAX(0, invite_n - 1) WHERE id = (SELECT by_id FROM invites WHERE friend_id = ? AND counted > 0)").bind(friendId),
    env.DB.prepare("UPDATE users SET invite_own = 0, invite_wait = 0 WHERE id = ?").bind(friendId),
    env.DB.prepare("DELETE FROM invites WHERE friend_id = ?").bind(friendId),
  ]);
  await settle(env, friendId, freeBytes, t);
  await settle(env, r.by_id, freeBytes, t);
  return { ok: true, counted: !!r.counted };
}

/// Admin: an invite that is held (same home) may count like any other
export async function letCount(env, friendId, freeBytes, t = now()) {
  if (!changed(await env.DB.prepare("UPDATE invites SET held = 0 WHERE friend_id = ? AND counted = 0 AND held = 1").bind(friendId).run())) return { error: "That invite isn't waiting", status: 404 };
  await seeClips(env, friendId);
  return { ok: true, counted: (await countReady(env, freeBytes, t, friendId)) > 0 };
}
/// Admin: somebody came with an invite but it was never added (another browser, too late). It starts like any other, so the space
/// still comes only when the friend really uses Echo. from = the inviter's code, link, @name or email
export async function addInvite(env, friend, from, t = now()) {
  const f = String(from || "").trim().slice(0, 200), code = codeOf(f);
  const by = (code && await env.DB.prepare("SELECT user_id AS id FROM invite_codes WHERE code = ?").bind(code).first())
    || await env.DB.prepare("SELECT u.id FROM users u LEFT JOIN profiles p ON p.user_id = u.id WHERE u.plan != 'device' AND (u.email = ?1 OR p.handle = ?2)").bind(f.toLowerCase(), f.replace(/^@/, "").toLowerCase()).first();
  if (!by) return { error: "Nobody has that code, @name or email", status: 404 };
  if (by.id === friend.id) return { error: "That's the same account", status: 400 };
  if (await env.DB.prepare("SELECT 1 AS x FROM invites WHERE friend_id = ?").bind(friend.id).first() || friend.invite_own) return { error: "They already came with an invite", status: 409 };
  if (await env.DB.prepare("SELECT 1 AS x FROM invites WHERE friend_id = ? AND by_id = ?").bind(by.id, friend.id).first()) return { error: "They invited the other one", status: 409 };
  return (await start(env, friend.id, by.id, false, null, t)) ? { ok: true } : { error: "They already came with an invite", status: 409 };
}

/// the account goes: its own row, its code, and the open or counted rows of the people it invited (they keep their GB)
export const inviteGoes = (env, user) => [env.DB.prepare("DELETE FROM invites WHERE friend_id = ?1 OR by_id = ?1").bind(user.id), env.DB.prepare("DELETE FROM invite_codes WHERE user_id = ?").bind(user.id),
  ...(extraGb(user) ? [env.DB.prepare("INSERT INTO invite_gone (k, gb) VALUES ('gb', ?1) ON CONFLICT (k) DO UPDATE SET gb = gb + ?1").bind(extraGb(user))] : [])];

/// for the account's export: its code, whether it came with an invite, how many it brought
export async function inviteData(env, user) {
  const c = await env.DB.prepare("SELECT code, made FROM invite_codes WHERE user_id = ?").bind(user.id).first();
  const own = await env.DB.prepare("SELECT at, days, counted FROM invites WHERE friend_id = ?").bind(user.id).first();
  return { code: c ? c.code : null, friends: user.invite_n || 0, extra_gb: extraGb(user), invited: own || null };
}

/// Who brought whom, as a flat list the admin page makes a tree of: everyone who has an invite of either kind. by = the email of the
/// person who invited them (none and own = that account is gone), n = how many of theirs counted, gb = the extra space they have, open / held = their own invite isn't done
export const TREE_MAX = 3000;
async function inviteTree(env) {
  const l = ((await env.DB.prepare(`SELECT u.email AS who, p.handle AS at, b.email AS by, u.invite_n, u.invite_own, i.at AS came, i.counted, i.held
    FROM users u LEFT JOIN profiles p ON p.user_id = u.id LEFT JOIN invites i ON i.friend_id = u.id LEFT JOIN users b ON b.id = i.by_id
    WHERE i.friend_id IS NOT NULL OR u.invite_n > 0 OR u.invite_own > 0 OR u.id IN (SELECT by_id FROM invites) ORDER BY u.invite_n DESC, u.created LIMIT ${TREE_MAX}`).all()).results) || [];
  return l.map(({ invite_n, invite_own, counted, held, ...r }) => ({ ...r, n: invite_n, gb: extraGb({ invite_n, invite_own }), open: !!r.by && !counted, held: !!held, own: !!invite_own }));
}

/// Admin page, Accounts > Invites: the switches, the sums, every invite that's still open (what is done, what is missing), the ones that
/// counted last, and the tree of who brought whom
export async function inviteBoard(env, t = now()) {
  const all = async (sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
  const a = await env.DB.prepare("SELECT SUM(at > ?1) AS d7, SUM(at > ?2) AS d30, SUM(counted = 0) AS open, SUM(counted > 0) AS counted, SUM(counted > ?2) AS c30 FROM invites").bind(t - 7 * DAY, t - 30 * DAY).first();
  const g = await env.DB.prepare(`SELECT SUM(MIN(${EXTRA_MAX}, (invite_n + invite_own) * ${EXTRA_EACH})) AS gb FROM users WHERE invite_n > 0 OR invite_own > 0`).first();
  const gone = await env.DB.prepare("SELECT gb FROM invite_gone WHERE k = 'gb'").first();
  // from the site's own counts (sitepages.js): opened the invite page, copied the link, opened somebody's link
  const seen = await all("SELECT k, SUM(n) AS d30, SUM(CASE WHEN day >= date(?1, 'unixepoch', '-6 days') THEN n ELSE 0 END) AS d7 FROM stats WHERE day >= date(?1, 'unixepoch', '-29 days') AND k IN ('view:/invite', 'click:invite', 'view:/i') GROUP BY k", t)
    .catch((e) => (console.log("invite views:", e && e.message), []));
  const saw = (k) => { const r = seen.find((x) => x.k === k); return [(r && r.d7) || 0, (r && r.d30) || 0]; };
  const made = await env.DB.prepare("SELECT COUNT(*) AS n FROM invite_codes").first();
  const WHO = "f.email AS friend, fp.handle AS friend_at, b.email AS by, bp.handle AS by_at", FROM = "FROM invites i JOIN users f ON f.id = i.friend_id LEFT JOIN profiles fp ON fp.user_id = f.id LEFT JOIN users b ON b.id = i.by_id LEFT JOIN profiles bp ON bp.user_id = b.id";
  const open = await all(`SELECT ${WHO}, i.at, i.days, i.last_day, i.held, (i.clip = 1 OR ${CLIP("f.id")}) AS clip, f.created AS joined ${FROM} WHERE i.counted = 0 ORDER BY i.held DESC, i.days DESC, i.at DESC LIMIT 300`);
  return {
    on: !(await off(env)), note: !(await isOff(env, "invite_note")), need: NEED_DAYS, each: EXTRA_EACH, max: EXTRA_MAX,
    page: saw("view:/invite"), copied: saw("click:invite"), opened: saw("view:/i"), links: (made && made.n) || 0,
    taken_7d: a.d7 || 0, taken_30d: a.d30 || 0, waiting: a.open || 0, counted: a.counted || 0, counted_30d: a.c30 || 0, gb: (g && g.gb) || 0, gb_gone: (gone && gone.gb) || 0,
    open: open.map(({ last_day, ...r }) => ({ ...r, days: Math.min(r.days, NEED_DAYS), clip: !!r.clip, held: !!r.held, last: last_day * DAY, ends: r.at + OPEN_DAYS * DAY })),
    done: await all(`SELECT ${WHO}, i.at, i.counted ${FROM} WHERE i.counted > 0 ORDER BY i.counted DESC LIMIT 100`),
    tree: await inviteTree(env),
  };
}

const CSS = `.who{display:flex;align-items:center;gap:14px;margin-bottom:24px;font-size:17px;font-weight:500}.who i{width:56px;height:56px;border-radius:50%;display:grid;place-items:center;overflow:hidden;color:#fff;font-style:normal;font-size:24px}
.who img{width:100%;height:100%;object-fit:cover}.card .fine{margin-top:20px}.code{font:500 15px/1 "JetBrains Mono",ui-monospace,monospace;letter-spacing:.06em;color:#efefef}.said{margin-top:20px;font-size:16px}.said:empty{display:none}`;
/// GET /i/<code>: who invites, the download, and what both get. /invited.js keeps the code in the browser until somebody signs in
export async function invitePage(env, raw, origin, req, perks) {
  const code = codeOf(raw);
  const c = code && !(await off(env)) && await env.DB.prepare("SELECT p.*, c.user_id AS by_id FROM invite_codes c JOIN users u ON u.id = c.user_id LEFT JOIN profiles p ON p.user_id = c.user_id WHERE c.code = ?").bind(code).first();
  if (!c || (await suspension(env, c.by_id)))
    return shell("This invite doesn't work anymore", `<div><h1>This invite doesn't work anymore</h1><p class="lead">You can still use Echo for free.</p><div class="acts"><a class="btn p" href="/download?via=invite">Download Echo</a><a class="btn s" href="/">See what Echo does</a></div></div>`, { status: 404, script: "/invited.js", say: true });
  // no profile: no name, no picture and no page to lead to
  const has = !!c.handle, name = has ? c.name || c.handle : "A friend", color = /^#[0-9a-f]{6}$/i.test(c.color || "") ? c.color : "#7c5cff";
  const about = "Echo records your games in the background. Press a key and the last moments are saved as a clip. It's free on Windows and Linux.";
  const pic = c.avatar ? `<img src="/u/${esc(c.handle)}/avatar.jpg?v=${Number(c.avatar)}" alt="" width="56" height="56">` : has ? esc([...name][0].toUpperCase()) : '<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 11.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z M5 20a7 7 0 0 1 14 0"/></svg>';
  const said = { title: `${name} invites you to Echo`, line: `You both get ${EXTRA_EACH} GB of extra Echo Cloud space`, about }, accept = ["Take the invite", `${origin}/i/${code}`];
  const discord = !req || !isDiscord(req) ? "" : !has ? await echoCard(env, origin, { ...said, buttons: [accept] }) : await personCard(env, c, origin, { ...said, buttons: [accept, [`${name}'s clips`, `${origin}/u/${c.handle}`]] },
    { pro: async () => { const u = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(c.by_id).first(); return !!u && perks(env, u); }, suspension });
  return shell(`${name} invites you to Echo`, `<div class="two" data-code="${code}"><div><p class="who"><i data-raw style="background:${color}">${pic}</i><span>${esc(name)} invites you</span></p>
<h1>Clip your games with Echo</h1><p class="lead">${about}</p>
<div class="acts"><a class="btn p" href="/download?via=invite">Download Echo</a>${has ? `<a class="btn s" href="/u/${esc(c.handle)}">${esc(name)}'s clips</a>` : '<a class="btn s" href="/">See what Echo does</a>'}</div><p class="said" id="said" role="status"></p></div>
<div class="card"><h2>You both get ${EXTRA_EACH} GB of extra Echo Cloud space</h2>${STEPS(["Download Echo and sign in to Echo Cloud in the settings.", '<a href="/signin?next=%2Finvite">Sign in on this website with the same account</a>',
    "Use Echo for a few days and share a clip or save one to Echo Cloud."])}
<p class="fine">Your account has to be less than ${NEW_DAYS} days old.</p><p class="fine"><a href="/invite">Using another browser? Enter this code on echoclip.link/invite.</a> <span class="code">${code}</span></p></div></div>`,
  { css: CSS, script: "/invited.js", say: true, card: { title: `${name} invites you to Echo`, about, url: `${origin}/i/${code}`, image: `${origin}/og-card.jpg?v=3`, discord } });
}

/// the signed-in calls. L = what index.js lends: body, json, fail, allow, netOf, freeBytes
export function inviteRoutes(L) {
  const said = (r) => { const x = r.error ? L.json({ error: r.error, ...(r.quiet ? { quiet: true } : {}) }, r.status) : L.json(r); x.headers.set("cache-control", "no-store"); return x; };
  const slow = () => L.fail("Slow down a little - try again in a while", 429);
  return {
    "GET /my/invites": async (req, env, url, user) => ((await L.allow(env, `invm:${user.id}`, 120, 3600)) ? said(await mine(env, user, L.netOf(req), url.origin, L.freeBytes(env))) : slow()),
    // guessing codes gives nothing but a friend one doesn't know, still it's limited per account and per network
    "POST /invite/take": async (req, env, url, user) => {
      if (!(await L.allow(env, `inv:${user.id}`, 10, 3600)) || !(await L.allow(env, `invn:${L.netOf(req)}`, 20, 3600))) return slow();
      return said(await take(env, user, String((await L.body(req)).code || "").slice(0, 200), L.netOf(req)));
    },
    "POST /invite/note": async (req, env, url, user) => {
      if (!user.invite_note) await env.DB.prepare("UPDATE users SET invite_note = 1 WHERE id = ?").bind(user.id).run();
      return said({ ok: true });
    },
  };
}
/// the open page, for the path /i/<code>
export async function openInvite(L, req, env, url) {
  if (!(await L.allow(env, `invp:${L.netOf(req)}`, 300, 3600))) return L.fail("Slow down a little - try again in a while", 429);
  return invitePage(env, url.pathname.slice(3), url.origin, req, L.perks);
}
