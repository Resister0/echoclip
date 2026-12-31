// What moderators can do at echoclip.link/mod, beyond the reports themselves: hide a link or a comment and bring it back,
// clear parts of a profile, suspend somebody, notes, word lists, badges. Nobody here sees an account's email address.
// Two levels: helpers handle reports, hide links and clear profiles; moderators do everything.
import { albumHide } from "./album.js";
import { commentHide, commentsBy, recountBy, unlist } from "./social.js";
import { lookClear } from "./look.js";
import { book } from "./badgebook.js";
import { setQuiet } from "./soundoff.js";
import { setRole } from "./roles.js";
const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;

export const MOD_TABLES = [
  "CREATE TABLE IF NOT EXISTS suspended (user_id TEXT PRIMARY KEY, until INTEGER NOT NULL, why TEXT NOT NULL, hide INTEGER NOT NULL DEFAULT 0, who TEXT NOT NULL, at INTEGER NOT NULL)",
  "CREATE TABLE IF NOT EXISTS mod_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id TEXT NOT NULL, text TEXT NOT NULL, who TEXT NOT NULL, at INTEGER NOT NULL)",
  "CREATE INDEX IF NOT EXISTS mod_notes_user ON mod_notes (user_id)",
  "CREATE TABLE IF NOT EXISTS mod_words (word TEXT PRIMARY KEY, level TEXT NOT NULL, who TEXT NOT NULL, at INTEGER NOT NULL)",
  "CREATE TABLE IF NOT EXISTS mod_settings (k TEXT PRIMARY KEY, v TEXT NOT NULL)",
];
/// hidden: 1 = a moderator took the link down, 2 = its owner is suspended, 3 = by itself after enough reports
export const SHARE_COLUMNS = [["hidden", "INTEGER NOT NULL DEFAULT 0"], ["hidden_why", "TEXT"]];
/// [table, column, type] for the tables that were there before
export const MOD_COLUMNS = [["mods", "level", "TEXT NOT NULL DEFAULT 'mod'"], ["reports", "taken_by", "TEXT"], ["reports", "taken_at", "INTEGER NOT NULL DEFAULT 0"], ["mod_log", "user_id", "TEXT"]];
/// log lines without an email address in them
export const NO_MAIL = "target NOT LIKE '%@%.%'";
/// what a helper may call
const HELPER = new Set(["me", "hidec", "showc", "unlist", "dismiss", "take", "reopen", "hide", "restore", "quiet", "loud", "hidea", "showa", "clean", "note", "person", "closed", "log"]);
/// what a role in the mods table may do: an Admin has every right a Moderator has, and echoclip.link/admin on top (staff).
/// "admin" is never a level here, that one is the owner's
export const rightsOf = (role) => ({ level: role === "helper" ? "helper" : "mod", staff: role === "admin" });
export const ROLE_NAMES = { admin: "Admin", mod: "moderator", helper: "helper" };
export const allowedTo = (mod, what) => mod.label === "admin" || mod.level !== "helper" || HELPER.has(what);
/// who brings a clip's sound or music back after a claim (27 Dec 2026): Admins and the developer, on the website and in Echo
export const bringsBack = (mod, isOwner) => mod.label === "admin" || !!mod.staff || isOwner(mod.user);
/// the first pick of badges a moderator may give (the others are the admin's); the admin page can change it
export { MOD_BADGES } from "./badges.js";
/// Whose account a call changes for good: nobody on the team does that to somebody else on the team, only the developer
const ON_STAFF = new Set(["clean", "name", "profile-takedown", "profile-handle", "takedown"]);
/// What nobody decides about their own link, comment or profile
const ON_SELF = new Set(["dismiss", "take", "restore", "loud", "showc", "showa", "badge"]);
/// Why this call isn't for this moderator, or "". d = the helpers of modMore. In one place for the website, the menu and Echo
export async function staffStop(d, env, mod, what, b) {
  // the developer: signed in on the website or in Echo
  if (mod.label === "admin" || d.isAdminUser(mod.user) || !(ON_STAFF.has(what) || ON_SELF.has(what))) return "";
  const one = async (sql, v) => { const r = await env.DB.prepare(sql).bind(v).first(); return r ? r.user_id : null; };
  const link = (v) => one("SELECT user_id FROM shares WHERE id = ?", d.shareIdOf(v)), comment = (v) => one("SELECT user_id FROM comments WHERE id = ?", Number(v) || 0), album = (v) => one("SELECT user_id FROM albums WHERE id = ?", String(v || ""));
  const person = (v) => resolve(env, v, d);
  let id = null;
  if (what === "dismiss" || what === "take") { const [kind, target] = d.reportKey(b.kind, b.target); id = await (kind === "s" ? link(target) : kind === "c" ? comment(target) : kind === "a" ? album(target) : person("@" + target)); }
  else if (what === "takedown" || what === "restore" || what === "loud") id = await link(b.id);
  else if (what === "showc") id = await comment(b.id);
  else if (what === "showa") id = await album(b.id);
  // the same way each call finds the person: a link with "/u/" behind it, or a link named like somebody, was one person here and
  // another one there
  else id = await person(what === "profile-takedown" ? "@" + d.handleOf(b.handle) : what === "badge" || what === "profile-handle" ? "@" + d.handleOf(b.who) : b.who);
  if (!id) return "";
  if (id === mod.user.id) return ON_SELF.has(what) ? "That's about you. Somebody else on the team has to decide it" : "";
  if (!ON_STAFF.has(what)) return "";
  const staff = d.isAdminUser(await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(id).first()) || (await env.DB.prepare("SELECT 1 AS x FROM mods WHERE user_id = ?").bind(id).first());
  return staff ? "They're staff - only the developer can do this" : "";
}
/// A report about something of the moderator's own: cleaning up your own profile or link doesn't answer what others said about it
export async function ownReport(env, mod, owner, kind, target) {
  if (mod.label === "admin" || owner) return false;
  const q = kind === "s" ? "SELECT user_id FROM shares WHERE id = ?" : kind === "c" ? "SELECT user_id FROM comments WHERE id = ?" : kind === "a" ? "SELECT user_id FROM albums WHERE id = ?" : "SELECT user_id FROM profiles WHERE handle = ?";
  const r = await env.DB.prepare(q).bind(target).first();
  return !!r && r.user_id === mod.user.id;
}
const CLEAN = { picture: "picture", name: "name", bio: "bio", color: "colours", pins: "pinned clips", look: "background, banner, moving picture and boxes" };

// ----- suspended accounts -----
/// the running suspension of an account, or null
export async function suspension(env, userId) {
  const s = await env.DB.prepare("SELECT * FROM suspended WHERE user_id = ?").bind(userId).first();
  return s && (!s.until || s.until > now()) ? s : null;
}
const day = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
/// what the person reads when something is refused
export const suspendedText = (s) => `Sharing and your profile are paused ${s.until ? "until " + day(s.until) : "for good"}: ${s.why}. Questions: support@echoclip.link`;
export async function lift(env, userId) {
  await env.DB.batch([
    env.DB.prepare("DELETE FROM suspended WHERE user_id = ?").bind(userId),
    env.DB.prepare("UPDATE shares SET hidden = 0, hidden_why = NULL WHERE user_id = ? AND hidden = 2").bind(userId),
  ]);
  await recountBy(env, userId);   // what they wrote is back in the lists
}
/// once a day: suspensions that are over
export async function liftOld(env) {
  const rows = ((await env.DB.prepare("SELECT user_id FROM suspended WHERE until > 0 AND until <= ?").bind(now()).all()).results) || [];
  for (const r of rows) await lift(env, r.user_id);
  return rows.length;
}

// ----- words -----
let words = null, wordsAt = 0;
async function wordList(env) {
  if (words && now() - wordsAt < 60) return words;
  words = ((await env.DB.prepare("SELECT word, level FROM mod_words ORDER BY word").all()).results) || [];
  wordsAt = now();
  return words;
}
const LEET = { 0: "o", 1: "i", 3: "e", 4: "a", 5: "s", 7: "t", "@": "a", $: "s" };
const plain = (t) => String(t || "").normalize("NFKD").replace(/[̀-ͯ]/g, "").toLowerCase().replace(/[013457@$]/g, (c) => LEET[c] || c);
/// Does one of the words stand in the text? In a @name it may be inside (names have no spaces), elsewhere it has to be a word of its own.
export function findWord(list, text, inside) {
  const p = plain(text);
  if (inside) { const tight = p.replace(/[^a-z\p{L}]/gu, ""); return list.find((w) => tight.includes(plain(w.word).replace(/[^a-z\p{L}]/gu, ""))) || null; }
  const spaced = ` ${p.replace(/[^\p{L}\p{N}]+/gu, " ")} `;
  return list.find((w) => spaced.includes(` ${plain(w.word).replace(/[^\p{L}\p{N}]+/gu, " ").trim()} `)) || null;
}
/// a profile being saved: an error text, or "" (a word to look at makes a report)
export async function checkProfile(env, { handle, old, name, bio }) {
  const list = await wordList(env);
  if (!list.length) return "";
  // an @name somebody already has stays; only the rest is looked at
  const hit = (!old && findWord(list, handle, true)) || findWord(list, `${name} ${bio}`, false);
  if (!hit) return "";
  if (hit.level === "block") return "That isn't allowed in a profile - pick another name or text";
  await autoReport(env, "u", handle, `Word list: ${hit.word}`);
  return "";
}
/// a clip's title: sharing always works, a listed word makes a report
export async function checkTitle(env, id, title) {
  const list = await wordList(env);
  const hit = title && list.length ? findWord(list, title, false) : null;
  if (hit) await autoReport(env, "s", id, `Word list: ${hit.word}`);
}
/// the name somebody gives a share link: an error text, or ""
export async function checkLinkName(env, id, name) {
  const list = await wordList(env);
  const hit = list.length ? findWord(list, name, true) : null;
  if (!hit) return "";
  if (hit.level === "block") return "That isn't allowed in a name. Pick another";
  if (id) await autoReport(env, "s", id, `Word list: ${hit.word}`);   // "" = it's only being typed, no link has it yet
  return "";
}
/// a clip's title and description before they stand on the Community page: an error text, or ""
export async function checkWords(env, id, text) {
  const list = await wordList(env), hit = text && list.length ? findWord(list, text, false) : null;
  if (!hit) return "";
  if (hit.level === "block") return "The title or description has a word that isn't allowed on the Community page. Change it and try again";
  await autoReport(env, "s", id, `Word list: ${hit.word}`);
  return "";
}
/// a comment: { no: error text } or { flag: makes the report once the comment has its number }
export async function checkComment(env, text) {
  const list = await wordList(env), hit = list.length ? findWord(list, text, false) : null;
  if (!hit) return {};
  return hit.level === "block" ? { no: "That has a word that isn't allowed here" } : { flag: (id) => autoReport(env, "c", String(id), `Word list: ${hit.word}`) };
}
/// a name on something of a kind of its own: is it blocked? A word that is only to be looked at makes a report
export async function findListed(env, text, kind, target) {
  const list = await wordList(env), hit = list.length ? findWord(list, text, false) : null;
  if (hit && hit.level !== "block") await autoReport(env, kind, target, `Word list: ${hit.word}`);
  return !!hit && hit.level === "block";
}
async function autoReport(env, kind, target, details) {
  const h = `auto:${kind}:${target}:${details}`;
  if (await env.DB.prepare("SELECT 1 AS x FROM reports WHERE h = ?").bind(h).first()) return;
  await env.DB.prepare("INSERT INTO reports (kind, target, reason, details, contact, created, h) VALUES (?, ?, 'other', ?, '', ?, ?)").bind(kind, target, details, now(), h).run();
}

// ----- settings -----
const SETTINGS = { auto_hide: 0 };
export async function settings(env) {
  const r = ((await env.DB.prepare("SELECT k, v FROM mod_settings").all()).results) || [];
  return { ...SETTINGS, ...Object.fromEntries(r.filter((x) => x.k in SETTINGS).map((x) => [x.k, Number(x.v) || 0])) };
}

/// after a report came in: tell the moderators' channel (secret MOD_WEBHOOK, optional) and hide a link that got enough of them
export async function reported(env, { kind, target, reason, urgent }, log) {
  const n = ((await env.DB.prepare("SELECT COUNT(*) AS n FROM reports WHERE status = 'open' AND kind = ? AND target = ?").bind(kind, target).first()) || {}).n || 0;
  const { auto_hide } = await settings(env);
  let hid = false;
  if (kind === "s" && auto_hide >= 3 && n >= auto_hide) {
    const r = await env.DB.prepare("UPDATE shares SET hidden = 3, hidden_why = 'Reported by several people' WHERE id = ? AND hidden = 0").bind(target).run();
    hid = ((r.meta || r).changes || 0) > 0;
    if (hid) await log(env, "Echo", `hid share link (${n} reports)`, "/s/" + target);
  }
  if (!env.MOD_WEBHOOK || !(n === 1 || n === 3 || n === 10 || hid || urgent)) return;
  const what = kind === "s" ? `clip /s/${target}` : kind === "c" ? "a comment" : kind === "a" ? `album /a/${target}` : `profile @${target}`;
  try {
    await fetch(env.MOD_WEBHOOK, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ username: "Echo reports", allowed_mentions: { parse: [] },
      content: `${urgent ? "**Urgent** - " : ""}${n} report${n === 1 ? "" : "s"}: ${what} · ${reason}${hid ? " · hidden until somebody looks" : ""}\nhttps://echoclip.link/mod` }) });
  } catch (e) { console.log("mod webhook", e && e.message); }
}

// ----- one person -----
/// the account behind a @name, a /u/ link or a share link; never by email
export async function resolve(env, v, { shareIdOf, handleOf }) {
  const t = String(v || "").trim();
  if (/\/s\//.test(t) || (/^[a-z0-9]{8,20}$/.test(t) && !t.startsWith("@"))) {
    const s = await env.DB.prepare("SELECT user_id FROM shares WHERE id = ?1 OR slug = ?1").bind(shareIdOf(t)).first();
    if (s) return s.user_id;
  }
  const p = await env.DB.prepare("SELECT user_id FROM profiles WHERE handle = ?").bind(handleOf(t)).first();
  return p ? p.user_id : null;
}
/// everything a moderator sees about somebody
export async function person(env, userId, badgesOf, REASONS) {
  const all = async (sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
  const u = await env.DB.prepare("SELECT created FROM users WHERE id = ?").bind(userId).first();
  const p = await env.DB.prepare("SELECT * FROM profiles WHERE user_id = ?").bind(userId).first();
  const t = now();
  const shares = await all("SELECT id, title, created, views, thumb, dur, kind, hidden, hidden_why FROM shares WHERE user_id = ? AND (expires = 0 OR expires > ?) ORDER BY created DESC LIMIT 60", userId, t);
  const targets = [...shares.map((s) => ["s", s.id])].concat(p ? [["u", p.handle]] : [], (await commentsBy(env, userId)).map((c) => ["c", String(c.id)]));
  let reports = [];
  for (let i = 0; i < targets.length; i += 40) {
    const part = targets.slice(i, i + 40);
    reports = reports.concat(await all(`SELECT kind, target, reason, details, created, status, handled_by, handled_at FROM reports WHERE ${part.map(() => "(kind = ? AND target = ?)").join(" OR ")} ORDER BY created DESC LIMIT 30`, ...part.flat()));
  }
  const log = await all("SELECT at, who, action, target, detail FROM mod_log WHERE user_id = ? OR target = ? ORDER BY at DESC LIMIT 40", userId, p ? "@" + p.handle : "-");
  return {
    handle: p ? p.handle : "", name: p ? p.name : "", bio: p ? p.bio : "", avatar: p && p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "", color: p ? p.color : "",
    since: u ? u.created : 0, badges: p ? (await badgesOf(env, p, { on: false, early: false })).map((b) => ({ id: b.id, name: b.name })) : [],
    given: (await all("SELECT badge FROM badges WHERE user_id = ?", userId)).map((x) => x.badge),
    suspended: await suspension(env, userId), notes: await all("SELECT id, text, who, at FROM mod_notes WHERE user_id = ? ORDER BY at DESC LIMIT 50", userId),
    comments: await commentsBy(env, userId), shares, reports: reports.sort((a, b) => b.created - a.created).slice(0, 40).map((x) => ({ ...x, reason: REASONS[x.reason] || x.reason })), log,
  };
}

/// the rest of /mod/*: a Response body, { error, status }, or null when the path isn't one of these. d = helpers of index.js
export async function modMore(d, env, mod, what, b, url) {
  const who = mod.label, bad = (error, status = 400) => ({ error, status });
  const why = String(b.why || "").replace(/\s+/g, " ").trim().slice(0, 200);
  const all = async (sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
  const userOf = async () => resolve(env, b.who || url.searchParams.get("who"), d);
  const label = async (id) => { const p = await env.DB.prepare("SELECT handle FROM profiles WHERE user_id = ?").bind(id).first(); return p ? "@" + p.handle : "an account without a profile"; };
  const kt = () => d.reportKey(b.kind, b.target), name = (kind, target) => ({ s: "/s/", c: "comment ", a: "/a/" }[kind] || "@") + target;
  if (what === "take") {
    const [kind, target] = kt();
    await env.DB.prepare("UPDATE reports SET taken_by = ?, taken_at = ? WHERE status = 'open' AND kind = ? AND target = ?").bind(b.on === false ? null : who, b.on === false ? 0 : now(), kind, target).run();
    return { ok: true };
  }
  if (what === "reopen") {
    const [kind, target] = kt();
    const r = await env.DB.prepare("UPDATE reports SET status = 'open', handled_by = NULL, handled_at = 0, taken_by = NULL WHERE kind = ? AND target = ? AND status != 'open' AND created > ?").bind(kind, target, now() - 90 * DAY).run();
    if (!((r.meta || r).changes > 0)) return bad("Nothing to open again (older than 90 days)", 404);
    await d.modLog(env, who, "opened reports again", name(kind, target));
    return { ok: true };
  }
  if (what === "hide" || what === "restore") {
    const id = d.shareIdOf(b.id), on = what === "hide";
    const s = await env.DB.prepare("SELECT id, user_id, title, hidden FROM shares WHERE id = ?").bind(id).first();
    if (!s) return bad("No share link with that id", 404);
    if (!on && s.hidden === 2) return bad("Its owner is suspended - lift that first");
    if (on && !why) return bad("Say why - the person reads it");
    await env.DB.prepare("UPDATE shares SET hidden = ?, hidden_why = ? WHERE id = ?").bind(on ? 1 : 0, on ? why : null, id).run();
    await d.closeReports(env, "s", id, who, on ? "done" : "dismissed");
    await d.modLog(env, who, on ? "hid share link" : "brought share link back", "/s/" + id, why, s.user_id);
    if (on && b.mail) await d.mailUser(env, s.user_id, "A clip link of yours was taken down", `Your shared clip "${s.title || id}" (https://echoclip.link/s/${id}) was taken down by Echo's moderators.\n\nWhy: ${why}\n\nThe clip itself is untouched, only the link stopped working.`);
    return { ok: true };
  }
  if (what === "quiet" || what === "loud") return setQuiet(d, env, who, bringsBack(mod, d.isAdminUser), what === "quiet", b, why);
  if (what === "hidea" || what === "showa") {
    const on = what === "hidea";
    if (on && !why) return bad("Say why - the person reads it");
    const a = await albumHide(env, String(b.id || ""), on);
    if (!a) return bad("That album is gone", 404);
    await d.closeReports(env, "a", a.id, who, on ? "done" : "dismissed");
    await d.modLog(env, who, on ? "hid album" : "brought album back", "/a/" + a.id, why, a.user_id);
    if (on && b.mail) await d.mailUser(env, a.user_id, "An album of yours was taken down", `Echo's moderators took down your album https://echoclip.link/a/${a.id}.\n\nWhy: ${why}\n\nThe clips on it and their own links are untouched.`);
    return { ok: true };
  }
  if (what === "hidec" || what === "showc") {
    const on = what === "hidec", id = Number(b.id) || 0;
    if (on && !why) return bad("Say why - the person reads it");
    const c = await commentHide(env, id, on ? why : "");
    if (!c) return bad("That comment is gone", 404);
    await d.closeReports(env, "c", String(id), who, on ? "done" : "dismissed");
    await d.modLog(env, who, on ? "hid comment" : "brought comment back", `/s/${c.share_id}`, `${why ? why + " · " : ""}${c.text.slice(0, 120)}`, c.user_id);
    if (on && b.mail) await d.mailUser(env, c.user_id, "A comment of yours was taken down", `Echo's moderators took down your comment under https://echoclip.link/s/${c.share_id}:\n\n${c.text}\n\nWhy: ${why}`);
    return { ok: true };
  }
  if (what === "unlist") {
    const id = await d.realId(env, b.id);
    if (!why) return bad("Say why - the person reads it");
    if (!(await unlist(env, id))) return bad("No share link with that id", 404);
    const s = await env.DB.prepare("SELECT user_id, title FROM shares WHERE id = ?").bind(id).first();
    await d.closeReports(env, "s", id, who);
    await d.modLog(env, who, "took off the Community page", "/s/" + id, why, s.user_id);
    if (b.mail) await d.mailUser(env, s.user_id, "A clip of yours is off the Community page", `Echo's moderators took your clip "${s.title || id}" (https://echoclip.link/s/${id}) off the public Community page. The link itself still works.\n\nWhy: ${why}`);
    return { ok: true };
  }
  if (what === "clean") {
    const id = await userOf();
    if (!id) return bad("Nobody has that @name", 404);
    const parts = (Array.isArray(b.parts) ? b.parts : []).filter((x) => CLEAN[x]);
    if (!parts.length) return bad("Pick what to clear");
    const p = await env.DB.prepare("SELECT handle, avatar FROM profiles WHERE user_id = ?").bind(id).first();
    if (!p) return bad("They have no profile", 404);
    if (parts.includes("picture")) { await env.BUCKET.delete(`avatars/${id}.jpg`); await env.DB.prepare("UPDATE profiles SET avatar = 0 WHERE user_id = ?").bind(id).run(); }
    if (parts.includes("name")) await env.DB.prepare("UPDATE profiles SET name = handle WHERE user_id = ?").bind(id).run();
    if (parts.includes("bio")) await env.DB.prepare("UPDATE profiles SET bio = '' WHERE user_id = ?").bind(id).run();
    if (parts.includes("color")) await env.DB.prepare("UPDATE profiles SET color = '#7c5cff', color2 = '' WHERE user_id = ?").bind(id).run();
    if (parts.includes("pins")) await env.DB.prepare("DELETE FROM pins WHERE user_id = ?").bind(id).run();
    if (parts.includes("look")) await lookClear(env, id);
    await d.closeReports(env, "u", p.handle, who);
    const list = parts.map((x) => CLEAN[x]).join(", ");
    await d.modLog(env, who, `cleared ${list}`, "@" + p.handle, why, id);
    if (b.mail) await d.mailUser(env, id, "Your Echo profile was changed", `Echo's moderators cleared this on your profile @${p.handle}: ${list}.${why ? `\n\nWhy: ${why}` : ""}`);
    return { ok: true };
  }
  // the name shown on a profile (19 Dec 2026). { who, name, why?, mail? }; an empty name goes back to the @name
  if (what === "name") {
    const id = await userOf();
    if (!id) return bad("Nobody has that @name", 404);
    const p = await env.DB.prepare("SELECT handle, name FROM profiles WHERE user_id = ?").bind(id).first();
    if (!p) return bad("They have no profile", 404);
    const name = String(b.name || "").replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, "").replace(/\s+/g, " ").trim().slice(0, 32) || p.handle;
    await env.DB.prepare("UPDATE profiles SET name = ? WHERE user_id = ?").bind(name, id).run();
    await d.modLog(env, who, "changed name", "@" + p.handle, `${p.name} -> ${name}${why ? " · " + why : ""}`, id);
    if (b.mail && id !== mod.user.id) await d.mailUser(env, id, "Your Echo profile was changed", `Echo's moderators changed the name on your profile @${p.handle} to "${name}".${why ? `\n\nWhy: ${why}` : ""}`);
    return { ok: true, name };
  }
  if (what === "suspend") {
    const id = await userOf();
    if (!id) return bad("Nobody has that @name", 404);
    if (id === mod.user.id) return bad("That's you");
    if (d.isAdminUser(await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(id).first()) || (who !== "admin" && (await env.DB.prepare("SELECT 1 AS x FROM mods WHERE user_id = ?").bind(id).first())))
      return bad("They're staff - only the developer can do this", 403);
    const days = Math.round(Number(b.days)), runs = await suspension(env, id);
    // a moderator could end or shorten the developer's
    if (runs && runs.who === "admin" && who !== "admin" && !d.isAdminUser(mod.user)) return bad("The developer set this suspension - ask them", 403);
    if (!days) {
      await lift(env, id);
      await d.modLog(env, who, "lifted suspension", await label(id), why, id);
      return { ok: true };
    }
    if (!(days > 0 && days <= 30) && who !== "admin") return bad("Up to 30 days - ask the developer for longer");
    if (!why) return bad("Say why - the person reads it");
    const until = days < 0 ? 0 : now() + days * DAY, hide = b.hide ? 1 : 0;
    await env.DB.prepare("INSERT OR REPLACE INTO suspended (user_id, until, why, hide, who, at) VALUES (?, ?, ?, ?, ?, ?)").bind(id, until, why, hide, d.isAdminUser(mod.user) ? "admin" : who, now()).run();
    await env.DB.prepare(hide ? "UPDATE shares SET hidden = 2, hidden_why = 'Suspended' WHERE user_id = ? AND hidden = 0" : "UPDATE shares SET hidden = 0, hidden_why = NULL WHERE user_id = ? AND hidden = 2").bind(id).run();
    await recountBy(env, id);   // with "hide" their comments left the lists, without it they came back
    const at = await label(id);
    if (at[0] === "@") await d.closeReports(env, "u", at.slice(1), who);
    await d.modLog(env, who, `suspended ${days < 0 ? "for good" : `for ${days} day${days === 1 ? "" : "s"}`}${hide ? ", links hidden" : ""}`, at, why, id);
    if (b.mail) await d.mailUser(env, id, "Sharing on Echo is paused for you", `Echo's moderators paused sharing and profile changes on your account ${until ? `until ${day(until)}` : "for good"}.\n\nWhy: ${why}\n\nYour clips, your recordings and your Echo Cloud space are not affected.`);
    return { ok: true, until };
  }
  if (what === "warn") {
    const id = await userOf();
    if (!id) return bad("Nobody has that @name", 404);
    if (!why) return bad("Write what it's about");
    const sent = await d.mailUser(env, id, "A message from Echo's moderators", why);
    if (!sent) return bad("Couldn't send that mail right now", 502);
    await d.modLog(env, who, "warned by mail", await label(id), why, id);
    return { ok: true };
  }
  if (what === "note") {
    if (b.remove) {
      await env.DB.prepare("DELETE FROM mod_notes WHERE id = ? AND (who = ? OR ? = 'admin')").bind(Number(b.remove) || 0, who, who).run();
      return { ok: true };
    }
    const id = await userOf(), text = String(b.text || "").trim().slice(0, 600);
    if (!id) return bad("Nobody has that @name", 404);
    if (!text) return bad("Write something first");
    await env.DB.prepare("INSERT INTO mod_notes (user_id, text, who, at) VALUES (?, ?, ?, ?)").bind(id, text, who, now()).run();
    return { ok: true };
  }
  if (what === "badge") {
    // moderators give the ones the admin page lets them (Tester, Clipper of the week); the admin every badge that's given by hand
    const B = await book(env);
    if (!(who === "admin" ? B.hand : B.mods).includes(String(b.badge || ""))) return bad("Only the admin gives that badge", 403);
    const r = await d.badgeSet(env, { handle: d.handleOf(b.who), badge: b.badge, on: b.on, note: b.note });
    if (r.error) return r;
    await d.modLog(env, who, `${b.on === false ? "took" : "gave"} badge ${b.badge}`, "@" + d.handleOf(b.who));
    return r;
  }
  // GET /mod/me: who this is, with the open reports. level "admin" = the owner, staff = an Admin
  if (what === "me") return { name: who, level: who === "admin" ? "admin" : mod.level, staff: !!mod.staff, ...(await d.modReports(env, false)) };
  if (what === "person") {
    const id = await userOf();
    if (!id) return bad("Nobody found - use a @name, a profile link or a share link", 404);
    const p = await person(env, id, d.badgesOf, d.REASONS);
    // the badges this moderator may give, with their names; the admin also sees and sets the person's role
    const role = await env.DB.prepare("SELECT level FROM mods WHERE user_id = ?").bind(id).first();
    const B = await book(env);
    return { ...p, givable: (who === "admin" ? B.hand : B.mods).map((k) => [k, B.defs[k].name]), ...(who === "admin" ? { role: role ? role.level : "" } : {}) };
  }
  // admin: make someone a moderator or helper, or take it away. { who, role: "mod" | "helper" | "" }
  if (what === "role") {
    if (who !== "admin") return bad("Only the admin changes roles", 403);
    const id = await userOf();
    if (!id) return bad("Nobody found", 404);
    const u = await env.DB.prepare("SELECT id, email FROM users WHERE id = ?").bind(id).first();
    if (!u) return bad("That account is gone", 404);
    const role = ["mod", "helper", "admin"].includes(b.role) ? b.role : "", had = await setRole(env, u, role);
    await d.modLog(env, who, !role ? `removed ${ROLE_NAMES[had] || "moderator"}` : `made ${ROLE_NAMES[role]}`, await label(id));
    return { ok: true, role };
  }
  if (what === "closed") {
    const rows = await all("SELECT kind, target, status, handled_by, MAX(handled_at) AS at, COUNT(*) AS n, GROUP_CONCAT(DISTINCT reason) AS reasons FROM reports WHERE status != 'open' GROUP BY kind, target, status ORDER BY at DESC LIMIT 60");
    return { closed: rows.map((r) => ({ ...r, reasons: String(r.reasons || "").split(",").map((x) => d.REASONS[x] || x).join(", ") })) };
  }
  if (what === "log") {
    const q = String(url.searchParams.get("q") || "").trim().slice(0, 60), like = `%${q.replace(/[%_]/g, "")}%`;
    return { log: q ? await all(`SELECT * FROM mod_log WHERE ${who === "admin" ? "1" : NO_MAIL} AND (who LIKE ? OR action LIKE ? OR target LIKE ? OR detail LIKE ?) ORDER BY at DESC LIMIT 200`, like, like, like, like) : await all(`SELECT * FROM mod_log WHERE ${who === "admin" ? "1" : NO_MAIL} ORDER BY at DESC LIMIT 200`) };
  }
  if (what === "words") {
    if (b.add) {
      const w = String(b.add).toLowerCase().replace(/\s+/g, " ").trim().slice(0, 40);
      if (w.length < 3) return bad("At least 3 letters");
      await env.DB.prepare("INSERT OR REPLACE INTO mod_words (word, level, who, at) VALUES (?, ?, ?, ?)").bind(w, b.level === "block" ? "block" : "flag", who, now()).run();
      await d.modLog(env, who, "added word", w, b.level === "block" ? "not allowed" : "makes a report");
      words = null;
    } else if (b.remove) {
      await env.DB.prepare("DELETE FROM mod_words WHERE word = ?").bind(String(b.remove)).run();
      await d.modLog(env, who, "removed word", String(b.remove).slice(0, 40));
      words = null;
    } else if (b.auto_hide !== undefined) {
      const n = Math.max(0, Math.min(50, Math.round(Number(b.auto_hide) || 0)));
      if (n && n < 3) return bad("3 or more, or 0 for off");
      await env.DB.prepare("INSERT OR REPLACE INTO mod_settings (k, v) VALUES ('auto_hide', ?)").bind(String(n)).run();
      await d.modLog(env, who, "changed auto-hide", n ? `${n} reports` : "off");
    }
    return { words: await wordList(env), ...(await settings(env)), webhook: !!env.MOD_WEBHOOK };
  }
  return null;
}
