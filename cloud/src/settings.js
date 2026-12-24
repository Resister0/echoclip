// echoclip.link/settings: the account (email - changed with a code to the new address -, sign-in ways, sign out elsewhere), privacy (found in search, numbers on the page,
// who can comment on my clips) and the people I blocked, plus everything the account has as one file to download.
// Deleting the account stays POST /account/delete and unlinking Discord POST /discord/unlink (index.js / discord.js).
import { inviteData } from "./invites.js";
import { offPolar } from "./planstate.js";
import { clipLength, fastFps } from "./byline.js";
import { LINKCARD, hideOf, partsOf, personStrip } from "./linkcard.js";
import { buttonsOf } from "./cardbutton.js";
import { pageColours } from "./theme.js";
import { WALL_MODES, wallMode } from "./wall.js";

const now = () => Math.floor(Date.now() / 1000);
/// profiles: listed = found in Community search and "active this week", and search engines may show the page;
/// counts = followers and views on the page; fshow = I show up in the follower lists of pages I follow (NULL = not asked yet,
/// 0 = no / the notice closed, 1 = yes - followers.js); linkcard = what the card of my links shows in Discord, cardhide = the parts I took off it (linkcard.js), cardbtn = the site of my own button on it (cardbutton.js, '' = none); clipcm = who can comment on my public clips (numbers as the wall: 0 off, 1 all, 2 people I follow)
export const SETTINGS_COLUMNS = [["listed", "INTEGER NOT NULL DEFAULT 1"], ["counts", "INTEGER NOT NULL DEFAULT 1"], ["clipcm", "INTEGER NOT NULL DEFAULT 1"], ["fshow", "INTEGER"], ["linkcard", "INTEGER NOT NULL DEFAULT 1"], ["cardhide", "INTEGER NOT NULL DEFAULT 0"], ["cardbtn", "TEXT NOT NULL DEFAULT ''"]];
const MODE_NAME = Object.fromEntries(Object.entries(WALL_MODES).map(([k, v]) => [v, k]));

/// a profile row -> what the page shows (a missing column = the old behaviour: shown, counted, everybody comments)
export function privacyOf(p) {
  const n = (v, d) => (v === undefined || v === null ? d : Number(v));
  return { listed: !!n(p.listed, 1), counts: !!n(p.counts, 1), follows: n(p.fshow, 0) === 1, clips: MODE_NAME[n(p.clipcm, 1)] || "all", wall: MODE_NAME[n(p.wall, 0)] || "off",
    card: Object.keys(LINKCARD).find((k) => LINKCARD[k] === n(p.linkcard, 1)) || "banner", parts: partsOf(p.cardhide), button: p.cardbtn || "" };
}
/// what the page sent -> the columns to change; only what's there and valid, anything else is left out
export function privacyChanges(b) {
  const out = {};
  if (typeof b.listed === "boolean") out.listed = b.listed ? 1 : 0;
  if (typeof b.counts === "boolean") out.counts = b.counts ? 1 : 0;
  if (typeof b.follows === "boolean") out.fshow = b.follows ? 1 : 0;
  if (wallMode(b.clips) !== null) out.clipcm = wallMode(b.clips);
  if (Object.hasOwn(LINKCARD, String(b.card))) out.linkcard = LINKCARD[b.card];
  if (wallMode(b.wall) !== null) out.wall = wallMode(b.wall);
  return out;
}

const rows = async (env, sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
const profileOf = (env, id) => env.DB.prepare("SELECT * FROM profiles WHERE user_id = ?").bind(id).first();

/// the people I blocked, newest first
export const blockList = (env, userId) => rows(env, `SELECT p.handle, p.name, p.avatar, b.at FROM blocks b JOIN profiles p ON p.user_id = b.blocked
  WHERE b.user_id = ? ORDER BY b.at DESC LIMIT 500`, userId);

/// what the small picture of my card next to the choices is drawn with
async function mineOf(env, user, p, L) {
  const pro = await L.perks(env, user);
  // the stripe on the left has the first colour for everybody, the second one and an own banner come with Premium
  const { main } = pageColours(p, false), { second } = pageColours(p, pro);
  // the very pictures Discord gets: strip = my banner, or the one drawn with my name on it (named); bare = when my name is switched off
  // the links that can be my own button, also without Premium: the choice shows then, but can't be changed (pro)
  const buttons = buttonsOf(p, true).map(({ k, label }) => ({ k, label }));
  const of = (cardhide) => personStrip(env, { ...p, linkcard: 1, cardhide }, L.origin, { pro: async () => pro, suspension: L.suspension }).catch(() => ({ path: "" }));
  const [strip, bare, [c]] = await Promise.all([of(0), of(hideOf({ who: false }).hide),
    rows(env, "SELECT id, title, game, dur, fps FROM shares WHERE user_id = ? AND thumb > 0 AND gate IS NULL ORDER BY created DESC LIMIT 1", user.id)]);
  return { name: p.name || p.handle, main, second, face: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "", strip: strip.path, named: !!strip.named, bare: bare.path, pro, buttons,
    clip: c ? { title: c.title || "", game: c.game || "", length: clipLength(c.dur), fps: fastFps(c.fps) || "", pic: `/s/${c.id}.jpg` } : null };
}
/// GET /my/settings
export async function settingsGet(env, user, L) {
  const p = await profileOf(env, user.id);
  const others = await env.DB.prepare("SELECT COUNT(*) AS n FROM sessions WHERE user_id = ? AND token_hash != ?").bind(user.id, await L.sha256(L.tokenOf())).first();
  return {
    // paying = a Polar subscription (switched or cancelled on Polar's page); a plan given by hand has nothing to manage
    me: await L.meOf(env, user), paying: !!user.polar_sub && user.plan !== "free" && !offPolar(user), discord: user.discord_id ? user.discord_name || "Discord" : "", others: (others && others.n) || 0,
    profile: p ? { handle: p.handle, ...privacyOf(p), mine: await mineOf(env, user, p, L) } : null,
    blocks: (await blockList(env, user.id)).map((b) => ({ handle: b.handle, name: b.name || b.handle, avatar: b.avatar ? `/u/${b.handle}/avatar.jpg?v=${b.avatar}` : "", at: b.at })),
  };
}
/// why this can't be my own button ("" = it can): it has to be one of my profile's links, and it comes with Premium. "" takes it off
async function buttonProblem(env, user, k, L) {
  if (k === "") return "";
  const p = await profileOf(env, user.id);
  if (!p) return "Make your profile first";
  if (!buttonsOf(p, true).some((x) => x.k === k)) return "That link isn't on your profile";
  return (await L.perks(env, user)) ? "" : "Your own button comes with Echo Premium";
}
/// POST /my/settings { listed?, counts?, follows?, clips?, wall?, card?, parts?, button? }; parts = only the switches that changed, button = a site of LINKS or ""
export async function settingsSave(env, user, b, L) {
  const c = privacyChanges(b), parts = hideOf(b.parts);
  if (b.button !== undefined) {
    const no = await buttonProblem(env, user, b.button, L);
    if (no) return { error: no, status: 400 };
    c.cardbtn = b.button;
  }
  const keys = Object.keys(c);
  if (!keys.length && !parts) return { error: "Nothing to change", status: 400 };
  const r = await env.DB.prepare(`UPDATE profiles SET ${[...keys.map((k) => `${k} = ?`), ...(parts ? ["cardhide = (cardhide & ~?) | ?"] : [])].join(", ")}, updated = ? WHERE user_id = ?`).bind(...keys.map((k) => c[k]), ...(parts ? [parts.mask, parts.hide] : []), now(), user.id).run();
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
    website: await rows(env, "SELECT how, signed, opened AS customize_opened, saved AS customize_saved FROM webuse WHERE user_id = ?", id),
    deleted_clips: await rows(env, "SELECT key, size, at AS deleted FROM bin WHERE user_id = ? AND ready = 1 ORDER BY at DESC", id),
    albums: await rows(env, "SELECT id, name, created FROM albums WHERE user_id = ? ORDER BY created DESC", id),
    pins: await rows(env, "SELECT share_id, pos FROM pins WHERE user_id = ? ORDER BY pos", id),
    comments: await rows(env, `SELECT c.id, c.share_id AS at, c.parent, c.text, c.at AS written, c.clip, c.hidden, c.hidden_why FROM comments c WHERE c.user_id = ? ORDER BY c.at DESC LIMIT 5000`, id),
    likes: await rows(env, "SELECT share_id, at FROM likes WHERE user_id = ? ORDER BY at DESC LIMIT 5000", id),
    following: await rows(env, "SELECT p.handle, f.created FROM follows f JOIN profiles p ON p.user_id = f.followee WHERE f.follower = ? ORDER BY f.created DESC", id),
    followers: (await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(id).first() || {}).n || 0,
    tips: await rows(env, "SELECT cents, currency, capture AS paypal_number, at FROM tips WHERE user_id = ? AND state != 'new' ORDER BY at", id),
    invites: await inviteData(env, user),
    blocked: (await blockList(env, id)).map((b) => ({ handle: b.handle, at: b.at })),
  };
  return new Response(JSON.stringify(out, null, 1), { headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store",
    "content-disposition": `attachment; filename="echo-account-${new Date().toISOString().slice(0, 10)}.json"` } });
}

// ----- Change email (7 Dec 2026) -----
// A code goes to the NEW address (same limits as a sign-in code), the account switches when it's typed in, and the OLD
// address gets a note - so a stolen session can't move the account away quietly. Sessions stay signed in. Discord
// sign-in finds the account by its linked Discord id first, so it keeps working; Polar knows the account by its id.
export const EMAIL_TABLES = ["CREATE TABLE IF NOT EXISTS email_change (user_id TEXT PRIMARY KEY, email TEXT NOT NULL, code_hash TEXT NOT NULL, expires INTEGER NOT NULL, tries INTEGER NOT NULL DEFAULT 0, sent INTEGER NOT NULL)"];
const CHANGE_MINUTES = 15;

/// why `email` can't become this account's address ("" = it can): `same` = it's the address now (any Gmail spelling),
/// `taken` = another account has it, `admin` = the admin address (it opens /admin), `problem` = a throwaway / made-up
/// address (emailProblem)
export function emailChangeProblem({ email, same, taken, admin, problem }) {
  if (!email) return "Enter a valid email address";
  if (same) return "That's already your email";
  if (taken || admin) return "Another Echo account uses that email";
  return problem || "";
}

/// POST /my/email { email }: a code to the new address
export async function emailStart(env, user, b, L, net) {
  if (user.plan === "device") return { error: "This account has no email", status: 400 };
  const email = L.cleanEmail(b.email);
  const other = email ? await L.accountFor(env, email) : null;
  const why = emailChangeProblem({ email, same: !!email && L.canonEmail(email) === L.canonEmail(user.email), taken: !!other && other.id !== user.id,
    admin: !!email && L.isAdminEmail(env, email), problem: email ? L.emailProblem(email) : "" });
  if (why) return { error: why, status: 400 };
  // the same limits as a sign-up (authStart in index.js, same keys, so the two share them): per network an hour and a
  // day, per inbox an hour; plus per account
  if (!(await L.allow(env, `chg:${user.id}`, 5, 3600)) || !(await L.allow(env, `mail:${L.canonEmail(email)}`, 5, 3600))
    || !(await L.allow(env, `ip:${net}`, 10, 3600)) || !(await L.allow(env, `ipday:${net}`, 20, 86400)))
    return { error: "Too many codes - try again in an hour", status: 429 };
  await env.DB.batch(EMAIL_TABLES.map((q) => env.DB.prepare(q)));
  const old = await env.DB.prepare("SELECT sent FROM email_change WHERE user_id = ?").bind(user.id).first();
  if (old && now() - old.sent < 45) return { error: "A code was just sent - wait a moment before asking again", status: 429 };
  // the new address has no account, so it counts like a sign-up of a new one: two thirds of the day's mail at most
  const dayMail = Number(env.MAIL_DAY_LIMIT || 90);
  if (!(await L.allow(env, "mail:new", Math.floor((dayMail * 2) / 3), 86400)) || !(await L.allow(env, "mail:all", dayMail, 86400)))
    return { error: "Echo can't send more emails today - try again tomorrow", status: 429 };
  const code = L.sixDigits();
  await env.DB.prepare("INSERT OR REPLACE INTO email_change (user_id, email, code_hash, expires, tries, sent) VALUES (?, ?, ?, ?, 0, ?)")
    .bind(user.id, email, await L.sha256(`${user.id}:${email}:${code}`), now() + CHANGE_MINUTES * 60, now()).run();
  const sent = await L.mail(env, email, `${code} is your code to change your Echo email`,
    `Type ${code} on echoclip.link/settings to make this the email of your Echo account.\n\nIt works for ${CHANGE_MINUTES} minutes. If you didn't ask for it, ignore this email - nothing changes.`, code);
  if (!sent) return { error: "Couldn't send the email - try again later", status: 502 };
  return { ok: true, email };
}

/// POST /my/email/verify { code }: the account takes the new address; the old one gets a note
export async function emailVerify(env, user, b, L, net) {
  const code = String(b.code || "").replace(/\D/g, "");
  if (code.length !== 6) return { error: "Enter the 6-digit code from the email", status: 400 };
  if (!(await L.allow(env, `chgtry:${user.id}`, 10, 3600)) || !(await L.allow(env, `tryip:${net}`, 30, 3600))) return { error: "Too many tries - wait an hour and ask for a new code", status: 429 };
  await env.DB.batch(EMAIL_TABLES.map((q) => env.DB.prepare(q)));
  const row = await env.DB.prepare("SELECT * FROM email_change WHERE user_id = ?").bind(user.id).first();
  if (!row || row.expires < now()) return { error: "The code expired - ask for a new one", status: 400 };
  if (row.tries >= 5) return { error: "Too many wrong codes - ask for a new one", status: 400 };
  if ((await L.sha256(`${user.id}:${row.email}:${code}`)) !== row.code_hash) {
    await env.DB.prepare("UPDATE email_change SET tries = tries + 1 WHERE user_id = ?").bind(user.id).run();
    return { error: "Wrong code", status: 400 };
  }
  // checked again like a sign-up's code: taken meanwhile (someone made an account with it after the code went out),
  // or the throwaway list grew
  const other = await L.accountFor(env, row.email);
  const why = emailChangeProblem({ email: row.email, taken: !!other && other.id !== user.id, admin: L.isAdminEmail(env, row.email), problem: L.emailProblem(row.email) });
  if (why) { await env.DB.prepare("DELETE FROM email_change WHERE user_id = ?").bind(user.id).run(); return { error: why, status: 400 }; }
  try {
    await env.DB.prepare("UPDATE users SET email = ? WHERE id = ?").bind(row.email, user.id).run();
  } catch {
    return { error: "Another Echo account uses that email", status: 400 };
  }
  await env.DB.prepare("DELETE FROM email_change WHERE user_id = ?").bind(user.id).run();
  await L.mail(env, user.email, "The email of your Echo account was changed",
    `The email of your Echo account was changed from ${user.email} to ${row.email} on echoclip.link.\n\nIf that was you, there's nothing to do. If it wasn't, reply to this email straight away so we can put it back.`);
  return { ok: true, email: row.email };
}

/// the routes; L = what index.js lends (json, fail, body, meOf, sha256; for the email: cleanEmail, canonEmail,
/// emailProblem, accountFor, isAdminEmail, allow, sixDigits, mail, netOf)
export function settingsRoutes(L) {
  const said = (x) => (x.error ? L.fail(x.error, x.status || 400) : L.json(x));
  const bearer = (req) => (req.headers.get("authorization") || "").slice(7).trim();
  return {
    "GET /my/settings": async (req, env, url, user) => {
      const r = L.json(await settingsGet(env, user, { ...L, origin: new URL(req.url).origin, tokenOf: () => bearer(req) }));
      r.headers.set("cache-control", "no-store");
      return r;
    },
    "POST /my/settings": async (req, env, url, user) => said(await settingsSave(env, user, await L.body(req), L)),
    "POST /my/signout-others": async (req, env, url, user) => said(await signOutOthers(env, user, bearer(req), L.sha256)),
    "GET /my/data": async (req, env, url, user) => dataFile(env, user, url.origin),
    "POST /my/email": async (req, env, url, user) => said(await emailStart(env, user, await L.body(req), L, L.netOf(req))),
    "POST /my/email/verify": async (req, env, url, user) => said(await emailVerify(env, user, await L.body(req), L, L.netOf(req))),
  };
}
