// Discord: someone links their Echo account to their Discord account, and then
//  - the "Echo Premium" role in the Echo Discord follows their plan;
//  - the Supporter and Tester roles there give the same badges on their Echo page.
// The Echo bot (Worker echo-discord-bot) does everything on Discord's side with the token it already has, and calls me
// through a service binding (BotLink in index.js): no Discord secret here. Linking: the Customise page shows a short code,
// they type /link <code> in the Echo Discord, the bot tells me their Discord id.

export const DISCORD_COLUMNS = [["discord_id", "TEXT"], ["discord_name", "TEXT"],
  // what the Premium role on Discord says right now (1 = on), as the bot last told me
  ["discord_prem", "INTEGER NOT NULL DEFAULT 0"],
  // 1 = the account was made by signing in with Discord (from 6 Dec 2026; older accounts say 0 even when they were)
  ["discord_made", "INTEGER NOT NULL DEFAULT 0"]];
export const DISCORD_TABLES = [
  "CREATE TABLE IF NOT EXISTS discord_states (state TEXT PRIMARY KEY, user_id INTEGER NOT NULL, at INTEGER NOT NULL)",
  "CREATE TABLE IF NOT EXISTS discord_kv (k TEXT PRIMARY KEY, v TEXT NOT NULL)",
  // a Discord account that was unlinked while it had the Premium role: the bot still has to take it away
  "CREATE TABLE IF NOT EXISTS discord_out (discord_id TEXT PRIMARY KEY)",
  // badges that came from a Discord role (taken away with the role); one given on the admin page isn't in here
  "CREATE TABLE IF NOT EXISTS discord_badges (user_id TEXT NOT NULL, badge TEXT NOT NULL, PRIMARY KEY (user_id, badge))",
];

/// Discord role (lower case) -> badge on the Echo page
export const ROLE_BADGES = { supporter: "supporter", tester: "tester" };
const CODE_SECONDS = 600;
// no 0/O, 1/I/L: the code is typed by hand
const LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const now = () => Math.floor(Date.now() / 1000);

async function hash(code) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode("discord:" + code.toUpperCase()));
  return [...new Uint8Array(d)].map((x) => x.toString(16).padStart(2, "0")).join("");
}

export function newCode() {
  const b = new Uint8Array(6);
  crypto.getRandomValues(b);
  return [...b].map((x) => LETTERS[x % LETTERS.length]).join("");
}

/// POST /discord/link (signed in): a code to type as /link <code> in the Echo Discord, good for 10 minutes
export async function discordStart(env, user) {
  const code = newCode();
  await env.DB.batch([
    env.DB.prepare("DELETE FROM discord_states WHERE at < ? OR user_id = ?").bind(now() - CODE_SECONDS, user.id),
    env.DB.prepare("INSERT INTO discord_states (state, user_id, at) VALUES (?, ?, ?)").bind(await hash(code), user.id, now()),
  ]);
  return { code, minutes: CODE_SECONDS / 60 };
}

/// the bot: someone typed /link <code>. Keeps their Discord id + name and gives the badges their roles stand for.
export async function botLink(env, code, discordId, name, roles, premiumOf) {
  code = String(code || "").trim().toUpperCase();
  if (!/^[A-Z0-9]{6,8}$/.test(code) || !/^\d{5,25}$/.test(String(discordId))) return { ok: false, error: "That code didn't work. Get a new one on echoclip.link/settings." };
  const h = await hash(code);
  const row = await env.DB.prepare("DELETE FROM discord_states WHERE state = ? RETURNING user_id, at").bind(h).first();
  if (!row || row.at < now() - CODE_SECONDS) return { ok: false, error: "That code is old or already used. Get a new one on echoclip.link/settings." };
  const clean = String(name || "").replace(/[\u0000-\u001f]/g, "").slice(0, 40);
  // one Echo account per Discord account: linking it here unlinks it from another Echo account (and its badges from roles)
  const old = (await env.DB.prepare("SELECT id FROM users WHERE discord_id = ? AND id != ?").bind(discordId, row.user_id).all()).results || [];
  for (const o of old) await dropBadges(env, o.id);
  await env.DB.prepare("UPDATE users SET discord_id = NULL, discord_name = NULL, discord_prem = 0 WHERE discord_id = ? AND id != ?").bind(discordId, row.user_id).run();
  // the role on Discord is whatever it was; discord_prem starts as "on" when they had it via the other account
  const had = old.length ? 1 : (await env.DB.prepare("SELECT 1 AS x FROM discord_out WHERE discord_id = ?").bind(discordId).first()) ? 1 : 0;
  await env.DB.prepare("DELETE FROM discord_out WHERE discord_id = ?").bind(discordId).run();
  await env.DB.prepare("UPDATE users SET discord_id = ?, discord_name = ?, discord_prem = ? WHERE id = ?").bind(discordId, clean, had, row.user_id).run();
  await botRoles(env, discordId, roles);
  const user = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(row.user_id).first();
  return { ok: true, premium: !!user && !!premiumOf(user) };
}

/// the bot: a member's roles (lower-case names). Badges from roles come and go with the role.
export async function botRoles(env, discordId, roles) {
  const user = await env.DB.prepare("SELECT id FROM users WHERE discord_id = ?").bind(String(discordId)).first();
  if (!user) return { linked: false };
  const have = new Set((roles || []).map((r) => String(r).toLowerCase()));
  for (const [role, badge] of Object.entries(ROLE_BADGES)) {
    const given = await env.DB.prepare("SELECT 1 AS x FROM badges WHERE user_id = ? AND badge = ?").bind(user.id, badge).first();
    const fromRole = await env.DB.prepare("SELECT 1 AS x FROM discord_badges WHERE user_id = ? AND badge = ?").bind(user.id, badge).first();
    if (have.has(role) && !given) {
      await env.DB.batch([
        env.DB.prepare("INSERT OR IGNORE INTO badges (user_id, badge, at) VALUES (?, ?, ?)").bind(user.id, badge, now()),
        env.DB.prepare("INSERT OR IGNORE INTO discord_badges (user_id, badge) VALUES (?, ?)").bind(user.id, badge),
      ]);
    } else if (!have.has(role) && fromRole) {
      await env.DB.batch([
        env.DB.prepare("DELETE FROM badges WHERE user_id = ? AND badge = ?").bind(user.id, badge),
        env.DB.prepare("DELETE FROM discord_badges WHERE user_id = ? AND badge = ?").bind(user.id, badge),
      ]);
    }
  }
  return { linked: true };
}

async function dropBadges(env, userId) {
  const rows = (await env.DB.prepare("SELECT badge FROM discord_badges WHERE user_id = ?").bind(userId).all()).results || [];
  for (const r of rows) await env.DB.prepare("DELETE FROM badges WHERE user_id = ? AND badge = ?").bind(userId, r.badge).run();
  await env.DB.prepare("DELETE FROM discord_badges WHERE user_id = ?").bind(userId).run();
}

/// the bot, every 5 minutes: whose Premium role is out of date -> [{id, on}]
export async function botPending(env, premiumOf) {
  const rows = (await env.DB.prepare("SELECT * FROM users WHERE discord_id IS NOT NULL LIMIT 5000").all()).results || [];
  const out = rows.filter((u) => (premiumOf(u) ? 1 : 0) !== (u.discord_prem || 0)).map((u) => ({ id: u.discord_id, on: !!premiumOf(u) }));
  const gone = (await env.DB.prepare("SELECT discord_id FROM discord_out LIMIT 500").all()).results || [];
  return out.concat(gone.map((g) => ({ id: g.discord_id, on: false }))).slice(0, 200);
}

/// the bot: the role is now on / off
export async function botDone(env, discordId, on) {
  await env.DB.prepare("UPDATE users SET discord_prem = ? WHERE discord_id = ?").bind(on ? 1 : 0, String(discordId)).run();
  if (!on) await env.DB.prepare("DELETE FROM discord_out WHERE discord_id = ?").bind(String(discordId)).run();
}

/// the bot takes the Premium role away from this account's Discord on its next round (null = it has none). Unlinking and
/// deleting the account both need it: a deleted account kept its role for good (15 Dec 2026)
export const roleGoes = (env, user) => (user.discord_id && user.discord_prem ? env.DB.prepare("INSERT OR IGNORE INTO discord_out (discord_id) VALUES (?)").bind(user.discord_id) : null);

/// POST /discord/unlink: the id and name go now, the badges from roles too; the bot takes the role away on its next round
export async function discordUnlink(env, user) {
  const role = roleGoes(env, user);
  if (role) await role.run();
  await dropBadges(env, user.id);
  await env.DB.prepare("UPDATE users SET discord_id = NULL, discord_name = NULL, discord_prem = 0 WHERE id = ?").bind(user.id).run();
  return { ok: true };
}

/// what the Customise page and Echo show: {ready, name} (name = "" when not linked)
export const discordOf = (env, user) => ({ ready: true, name: user.discord_id ? user.discord_name || "Discord" : "" });
