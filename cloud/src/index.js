// echo-cloud, the Cloudflare Worker behind echoclip.link: the site, the update check, accounts, Echo Cloud storage,
// share links and the admin page's numbers. Routes are listed in ROUTES; each group lives in its own module.
import { DISPOSABLE } from "./disposable.js";
import { CLIP_THUMB_TABLES, thumbsHave, thumbsGet, thumbsPut, dropClipThumbs, moveClipThumb, dropUserThumbs } from "./clip_thumbs.js";
import { nameLook, onColour } from "./theme.js";
import { WALL_COLUMNS, wallTalk, wallWrite } from "./wall.js";
import { SONG_FRAMES } from "./song.js";
import { LOOKS, lookKeys } from "./interest.js";
import { LOOK_COLUMNS, lookCard, lookDrop, lookFile, lookMe, lookMedia, lookPage, lookSave } from "./look.js";
import { EARNED_TABLES, pickTops } from "./earned.js";
import { BADGE_COLUMNS, BADGE_TABLES, PINS_PREMIUM, PROFILE_COLUMNS, SUPPORTER_COLUMNS, BADGE_TIP_CSS, badgeHtml as badgeHtml1, badgeSet, badgesOf, orderEvent, supporterOf, teamLevel, isTester } from "./badges.js";
import { MOD_COLUMNS, MOD_TABLES, NO_MAIL, SHARE_COLUMNS, ROLE_NAMES, allowedTo, checkProfile, checkTitle, liftOld, modMore, reported, rightsOf, suspendedText, suspension } from "./mod.js";
import { LINK_COLUMNS, LINK_INDEX, LINK_TABLES, SHARE_NAME, cleanNumbers, countDay, linkNumbers, linkSave, myLinks, openLink, opened, usedUp } from "./links.js";
import { aboutHtml, folderGame } from "./cliptext.js";
import { COMMENT_COLUMNS, USER_COLUMNS, SOCIAL_COLUMNS, SOCIAL_INDEX, SOCIAL_TABLES, cleanSocial, comment, commentLike, commentOf, commentRemove, dropSocial, enough, following, gameIconOf, isPublic, like, list, setAge, setBlock, setPublic, talk } from "./social.js";
import { clipAsk, clipsOf, gamesOf, moreHref, clipsOnly, clipCount } from "./profileclips.js";
import { FOOTER as SHELL_FOOTER, HEAD as SHELL_HEAD, HEADER as SHELL_HEADER } from "./site-shell.js";
import { CARD_CSS, SIDE_CSS, ago, clipCard, clipSide, clipsPage, findJson, short } from "./feed.js";
/// pages the Worker makes with the site's own header and footer: its stylesheets, its scripts and the theme line before them
const SITE_CSP = "default-src 'none'; script-src 'self' 'sha256-ixmgL8FRSqbaZ57vH9PG6ncXs4GVVUtMnUxtOdfhEv4='; connect-src 'self'; media-src 'self' blob:; img-src 'self' data: blob:; font-src 'self' data:; style-src 'self' 'unsafe-inline'; manifest-src 'self'; base-uri 'none'; form-action 'none'";
import { peopleList, peopleRoutes } from "./people.js";
import { DISCORD_COLUMNS, DISCORD_TABLES, OUT_COLUMNS, botDone, botLink, botPending, botRoles, discordOf, discordStart, discordUnlink, roleDone, roleGoes, rolesDue } from "./discord.js";
import { HAND_TABLES, handMake, handPage, handUse, safeNext } from "./hand.js";
import { ERR_TABLES, errorRoutes } from "./errreports.js";
import { WEBUSE_TABLES, noteSigned, profileRoutes, webUse } from "./webuse.js";
import { DISCORD_AUTH_COLUMNS, DISCORD_AUTH_TABLES, discordRoutes } from "./discordauth.js";
import { PLAN_BACKFILL, PLAN_COLUMNS, coinPaid, newerEvent, offPolar, planName, settle } from "./planstate.js";
import { SETTINGS_COLUMNS, settingsRoutes } from "./settings.js";
import { gateHtml, goneHtml, messageHtml, reportForm, reportResult, shell } from "./pages.js";
import { thanksRoutes } from "./thanks.js";
import { TIP_TABLES, tipRoutes, tipsDaily } from "./tip.js";
import { COIN_COLUMNS, COIN_TABLES, coinRoutes, coinsDaily, pickPage } from "./coinpay.js";
import { oldEcho, startParts } from "./upkeep.js";
import { flagsFor, switchRoutes } from "./switches.js";
import { FACT_COLUMNS, factsFrom, recChips } from "./clipfacts.js";
import { channelFor, devCode, devCodeRoutes, sameSecret } from "./devcode.js";
import { countCrash, runAlerts } from "./alerts.js";
import { watched, runErrors, runBackupDrill, runWeekly } from "./watch.js";
import { adminStatsRoutes } from "./adminstats.js";
import { asked, keepBuilds, withBuilds } from "./skipped.js";
import { syncReleasesIn } from "./relsync.js";
import { polarSigOk } from "./polarsig.js";
import { SWAP_STALE_COLUMN, endStale, hiddenPlays, oldContentGoes } from "./stalecopy.js";
import { fixedFlag, updateUrl } from "./updurl.js"; // 16 Dec 2026: updates download the fixed copy
import { changelogPage } from "./changelog.js";
import { clipVideoData } from "./clipdata.js";
import { indexNow } from "./indexnow.js";
import { pcBack } from "./pcback.js";
import { followersOf, FOLLOW_CSS, askLists } from "./followers.js";
import { ZONES, ZONE_TABLES, bumpIn, unbumpIn, firstIn, cleanupZones, rowsIn, zoneOf, zoneFirst, slotOf } from "./zonedays.js";
import { pcKeyOf } from "./pcnum.js";
import { picNo } from "./picno.js";
import { STORE_PATH, storeInstaller } from "./storedl.js";
import { dropOldLogs, logSender } from "./logref.js";
import { monthProblem, noteNew, runNewAccWatch } from "./newacc.js";
import { dailyTidy, healthRoutes, onceThisVersion } from "./schema.js";
import { isStaffAdmin, staffRoutes } from "./staff.js";
import { WorkerEntrypoint } from "cloudflare:workers";
// Echo Cloud server: sign in with an email code, usage / quota, and short-lived R2 keys that only
// reach the account's own folder (u/<id>/) in the bucket. Echo then talks to R2 directly (rclone s3).
//
// Secrets (npx wrangler secret put NAME):
//   CF_API_TOKEN           Cloudflare API token with "Workers R2 Storage: Edit" (makes the temporary keys)
//   ACCOUNT_ID             Cloudflare account id
//   PARENT_ACCESS_KEY_ID   access key id of an R2 API token (Object Read & Write on echo-cloud)
//   RESEND_KEY             Resend API key for the sign-in emails (without it the code is only logged: wrangler tail)
//   POLAR_TOKEN            Polar organization access token (products:read, checkouts:write, customer_sessions:write)
//   POLAR_WEBHOOK_SECRET   secret of the Polar webhook pointing at https://echoclip.link/polar/webhook
//   RELEASE_KEY            (optional) long random string; the public build sends it with POST /release/push
//   ADMIN_EMAIL            (optional) the one email that can sign in to echoclip.link/admin with an email code
//   ADMIN_KEY              (optional) long random string for /admin/takedown (removing reported share links)
// Var UPLOAD_KEYS: "rw" (default) = /creds hands out read-write keys like before; "ro" = read-only keys, and Echo
// uploads / deletes / moves through /upload, /delete, /move (per-file, size-checked). Switch to "ro" once every
// Echo in use has updated: then nobody can upload past their plan with the keys.
// Plans are the Polar products with metadata quota_gb; paying sets the account's quota, ending it goes back to free.

const GB = 1e9; // decimal GB, like Echo shows sizes
const PLANS = { free: 5 * GB, plus: 250 * GB, pro: 1024 * GB };
const CODE_MINUTES = 10;
const CREDS_SECONDS = 3600;     // short: upload keys can't be taken back, so an account can only overshoot its plan this long
const USAGE_CACHE_SECONDS = 300;
const USAGE_FRESH_SECONDS = 20; // "fresh" usage is still cached this long (listing the bucket costs money)
/// echoclip.link/admin signs in with the normal email code, only for secret ADMIN_EMAIL (a secret, not in the
/// code, because cloud/ is copied to the public repo). Not set = email sign-in for /admin is off. ADMIN_KEY header still works.
const isAdminEmail = (env, e) => !!e && !!env.ADMIN_EMAIL && canonEmail(String(e).toLowerCase()) === canonEmail(env.ADMIN_EMAIL.trim().toLowerCase());
const SESSION_DAYS = 180;       // signed out after this long without using Echo Cloud
const OVER_GRACE_DAYS = 30;     // over the plan (e.g. a paid plan ended): clips above it are removed after this many days
const OVER_REMIND_DAYS = 23;    // reminder email (7 days before)
const OVER_DELETE_PER_RUN = 1000; // files removed per account per daily run (big accounts finish over several days)

const now = () => Math.floor(Date.now() / 1000);
const json = (body, status = 200) =>
  new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
const fail = (msg, status = 400) => json({ error: msg }, status);

async function sha256(s) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s));
  return [...new Uint8Array(d)].map((b) => b.toString(16).padStart(2, "0")).join("");
}
function randomHex(bytes) {
  return [...crypto.getRandomValues(new Uint8Array(bytes))].map((b) => b.toString(16).padStart(2, "0")).join("");
}
function randomId() {
  const abc = "abcdefghijkmnpqrstuvwxyz23456789";
  return [...crypto.getRandomValues(new Uint8Array(10))].map((b) => abc[b % abc.length]).join("");
}
function sixDigits() {
  const n = crypto.getRandomValues(new Uint32Array(1))[0] % 1000000;
  return String(n).padStart(6, "0");
}
// ----- sign-up checks: no throwaway addresses, and Gmail aliases are one account -----
const GMAIL = new Set(["gmail.com", "googlemail.com"]);
/// Gmail ignores dots and everything after "+" (and googlemail.com = gmail.com): "a.b.c+x@gmail.com" is abc@gmail.com.
/// "Gmail generator" sites hand out such variants of one inbox to make endless "new" accounts.
function canonEmail(e) {
  const [local, dom] = String(e).split("@");
  if (!GMAIL.has(dom)) return e;
  return local.split("+")[0].replace(/\./g, "") + "@gmail.com";
}
/// why a NEW account can't use this address, or "" (existing accounts can always sign in)
function emailProblem(e) {
  const dom = String(e).split("@")[1] || "";
  // the domain itself or any parent (x.mailinator.com) on the throwaway list
  const parts = dom.split(".");
  for (let i = 0; i < parts.length - 1; i++) if (DISPOSABLE.has(parts.slice(i).join("."))) return "Throwaway email addresses can't be used for Echo Cloud - please use your normal email";
  if (GMAIL.has(dom)) {
    // real Gmail names: 6-30 letters/digits (dots don't count), nothing else - "a_b-c!x@gmail.com" can't exist
    const name = String(e).split("@")[0].split("+")[0];
    if (!/^[a-z0-9.]+$/.test(name) || !/^[a-z0-9]{6,30}$/.test(name.replace(/\./g, "")) || /^\.|\.$|\.\./.test(name))
      return "That isn't a valid Gmail address";
  }
  return "";
}

function cleanEmail(e) {
  e = String(e || "").trim().toLowerCase();
  return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(e) && e.length <= 200 ? e : "";
}
async function body(req) {
  try { return await req.json(); } catch { return {}; }
}

/// Fixed-window counter in D1: true while `key` was hit at most `max` times in the last `window` seconds.
async function allow(env, key, max, window) {
  const t = now();
  const r = await env.DB.prepare(
    "INSERT INTO limits (k, n, reset) VALUES (?, 1, ?) ON CONFLICT(k) DO UPDATE SET "
    + "n = CASE WHEN reset <= ? THEN 1 ELSE n + 1 END, reset = CASE WHEN reset <= ? THEN ? ELSE reset END RETURNING n"
  ).bind(key, t + window, t, t, t + window).first();
  return !r || r.n <= max;
}
const ipOf = (req) => req.headers.get("cf-connecting-ip") || "?";
/// the sender's network for rate limits: an IPv4 address, or the /64 of an IPv6 one (a home or a server gets a whole
/// /64, so counting single IPv6 addresses limited nothing). Stats keep using ipOf, so their numbers don't jump.
function netOf(req) {
  const ip = ipOf(req);
  if (!ip.includes(":")) return ip;
  const [head, tail = ""] = ip.split("::");
  const h = head ? head.split(":") : [], t = tail ? tail.split(":") : [];
  const full = ip.includes("::") ? [...h, ...Array(Math.max(0, 8 - h.length - t.length)).fill("0"), ...t] : h;
  return full.slice(0, 4).map((x) => (x || "0").toLowerCase().replace(/^0+(?=.)/, "")).join(":") + "::/64";
}

async function sendCode(env, email, code) {
  if (!env.RESEND_KEY) {
    console.log(`sign-in code for ${email}: ${code}`); // dev: read it with "npx wrangler tail"
    return true;
  }
  const r = await fetch("https://api.resend.com/emails", {
    method: "POST",
    headers: { authorization: `Bearer ${env.RESEND_KEY}`, "content-type": "application/json" },
    body: JSON.stringify({
      from: env.MAIL_FROM,
      to: [email],
      subject: `${code} is your Echo sign-in code`,
      text: `Your Echo sign-in code is ${code}\n\nIt works for ${CODE_MINUTES} minutes. If you didn't ask for it, ignore this email.`,
      html: `<div style="font-family:system-ui,Segoe UI,Arial,sans-serif;max-width:420px;margin:0 auto;padding:24px;color:#111">`
        + `<h2 style="margin:0 0 16px">Your Echo sign-in code</h2>`
        + `<div style="font-size:32px;font-weight:700;letter-spacing:6px;background:#f2f2f5;border-radius:10px;padding:16px;text-align:center">${code}</div>`
        + `<p style="color:#555;font-size:14px;margin-top:16px">It works for ${CODE_MINUTES} minutes. If you didn't ask for it, you can ignore this email.</p></div>`,
    }),
  });
  if (!r.ok) console.log("resend failed", r.status, await r.text());
  return r.ok;
}

async function userFromToken(req, env) {
  const h = req.headers.get("authorization") || "";
  const token = h.startsWith("Bearer ") ? h.slice(7).trim() : "";
  if (!token) return null;
  const th = await sha256(token);
  const s = await env.DB.prepare("SELECT user_id, last_seen FROM sessions WHERE token_hash = ?").bind(th).first();
  if (!s) return null;
  if (s.last_seen < now() - SESSION_DAYS * 86400) {
    await env.DB.prepare("DELETE FROM sessions WHERE token_hash = ?").bind(th).run();
    return null;
  }
  // the admin page's own session (adm_, refreshes every 5 min) doesn't make the admin an active Echo Cloud user
  // (21 Nov 2026 review); it still expires like any session, so it gets a touch at most once a day
  if (!token.startsWith("adm_") || s.last_seen < now() - 86400)
    await env.DB.prepare("UPDATE sessions SET last_seen = ? WHERE token_hash = ?").bind(now(), th).run();
  return env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(s.user_id).first();
}

/// bytes stored under u/<id>/ (counted from R2, cached for a few minutes)
async function usage(env, user, fresh = false) {
  if (now() - user.used_at < (fresh ? USAGE_FRESH_SECONDS : USAGE_CACHE_SECONDS)) return user.used_bytes;
  let used = 0, cursor;
  // faster-share-links: a hidden original whose small copy took over is only kept a few hours for players - not counted
  const gone = new Set(((await env.DB.prepare("SELECT tmp FROM swaps WHERE user_id = ? AND done > 0").bind(user.id).all()).results || []).map((r) => r.tmp));
  for (let page = 0; page < 200; page++) {
    const l = await env.BUCKET.list({ prefix: `u/${user.id}/`, cursor, limit: 1000 });
    for (const o of l.objects) if (!gone.has(o.key)) used += o.size;
    if (!l.truncated) break;
    cursor = l.cursor;
  }
  await env.DB.prepare("UPDATE users SET used_bytes = ?, used_at = ? WHERE id = ?").bind(used, now(), user.id).run();
  return used;
}

function me(user, used) {
  // over_since > 0: over the plan, clips above it go on delete_at (Echo shows a warning)
  const since = user.over_since || 0;
  // gift = given by hand (6 Dec 2026), or a year paid with crypto (coin too): Echo then sells a plan instead of opening Polar's subscription page
  return { id: user.id, email: user.plan === "device" ? "" : user.email, plan: user.plan, paid: !!user.polar_sub, gift: offPolar(user), ...(coinPaid(user) ? { coin: true } : {}), until: user.plan_until || 0, used, quota: user.quota_bytes,
    over_since: since, delete_at: since ? since + OVER_GRACE_DAYS * 86400 : 0,
    // the plan stops on this day (cancelled, or given by hand until then): Echo offers to download the cloud-only clips
    ends: user.plan_ends || 0 };
}

async function authStart(req, env) {
  const b0 = await body(req);
  const email = cleanEmail(b0.email);
  if (!email) return fail("Enter a valid email address");
  // stop guessing (new code = 5 new tries) and email spam / using up the Resend quota
  // limits and the code itself go by the inbox: the Gmail spellings of one address (dots, +tags) are one account, and
  // each spelling used to get its own 10 guesses
  const inbox = canonEmail(email);
  if (!(await allow(env, `ip:${netOf(req)}`, 10, 3600)) || !(await allow(env, `mail:${inbox}`, 5, 3600)) || !(await allow(env, `ipday:${netOf(req)}`, 20, 86400)))
    return fail("Too many sign-in emails - try again in an hour", 429);
  const old = await env.DB.prepare("SELECT sent FROM codes WHERE email = ?").bind(inbox).first();
  if (old && now() - old.sent < 45) return fail("A code was just sent - wait a moment before asking again", 429);
  // new accounts only: throwaway domains / impossible Gmail names (people who already have an account still get in)
  // echoclip.link/mod: only moderators get a code (others get the same "sent" answer, so the page doesn't tell who is one)
  // echoclip.link/admin: only the admin address gets a code (same quiet "sent" answer for anyone else)
  if (b0.admin && !isAdminEmail(env, email)) return json({ ok: true });
  if (b0.mod) {
    const acc = await accountFor(env, email);
    const isMod = isAdminEmail(env, email) || (acc && (await env.DB.prepare("SELECT 1 AS x FROM mods WHERE user_id = ?").bind(acc.id).first()));
    if (!isMod) return json({ ok: true });
  }
  const problem = emailProblem(email);
  const known = !!(await accountFor(env, email));
  if (problem && !known) return fail(problem);
  // the day's total counts only mail that really goes out (the quiet answers above used it up for everyone before:
  // 90 requests from a few networks and nobody could sign in that day)
  // made-up addresses (new accounts) get two thirds of the day's mail at most, so a flood of them from many networks
  // still leaves room for people who have an account
  const dayMail = Number(env.MAIL_DAY_LIMIT || 90);
  if ((!known && !(await allow(env, "mail:new", Math.floor((dayMail * 2) / 3), 86400))) || !(await allow(env, "mail:all", dayMail, 86400)))
    return fail("Echo Cloud can't send more sign-in emails today - try again tomorrow", 429);
  const code = sixDigits();
  await env.DB.prepare(
    "INSERT OR REPLACE INTO codes (email, code_hash, expires, tries, sent) VALUES (?, ?, ?, 0, ?)"
  ).bind(inbox, await sha256(`${inbox}:${code}`), now() + CODE_MINUTES * 60, now()).run();
  if (!(await sendCode(env, email, code))) return fail("Couldn't send the email - try again later", 502);
  return json({ ok: true });
}

/// The existing account for an email: exact match, or for Gmail the same inbox in another spelling.
async function accountFor(env, email) {
  const exact = await env.DB.prepare("SELECT * FROM users WHERE email = ?").bind(email).first();
  if (exact || !GMAIL.has(email.split("@")[1])) return exact;
  const want = canonEmail(email);
  const rows = (await env.DB.prepare("SELECT * FROM users WHERE email LIKE '%@gmail.com' OR email LIKE '%@googlemail.com' ORDER BY created LIMIT 20000").all()).results || [];
  return rows.find((u) => canonEmail(u.email) === want) || null;
}

/// a new free account for this email (the email code or Discord, both only from the apps)
async function makeAccount(env, email) {
  const id = randomId();
  await env.DB.prepare("INSERT INTO users (id, email, plan, quota_bytes, used_bytes, used_at, created) VALUES (?, ?, 'free', ?, 0, 0, ?)").bind(id, email, Number(env.FREE_GB || 5) * GB, now()).run();
  return await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(id).first();
}

async function authVerify(req, env) {
  const b = await body(req);
  const email = cleanEmail(b.email);
  const code = String(b.code || "").replace(/\D/g, "");
  if (!email || code.length !== 6) return fail("Enter the 6-digit code from the email");
  const inbox = canonEmail(email);
  if (!(await allow(env, `try:${inbox}`, 10, 3600)) || !(await allow(env, `tryip:${netOf(req)}`, 30, 3600)))
    return fail("Too many tries - wait an hour and ask for a new code", 429);
  const row = await env.DB.prepare("SELECT * FROM codes WHERE email = ?").bind(inbox).first();
  if (!row || row.expires < now()) return fail("The code expired - ask for a new one");
  if (row.tries >= 5) return fail("Too many wrong codes - ask for a new one");
  if ((await sha256(`${inbox}:${code}`)) !== row.code_hash) {
    await env.DB.prepare("UPDATE codes SET tries = tries + 1 WHERE email = ?").bind(inbox).run();
    return fail("Wrong code");
  }
  await env.DB.prepare("DELETE FROM codes WHERE email = ?").bind(inbox).run();
  // the account of this address - for Gmail also of the same inbox written differently (dots / +tag / googlemail)
  let user = await accountFor(env, email);
  if (!user && emailProblem(email)) return fail(emailProblem(email));
  // the website makes accounts too (20 Dec 2026, people buy a plan there), with the same limits as Echo. Only the sign-in of /mod doesn't
  if (!user && b.mod) return fail("There's no Echo account with this email yet.");
  if (b.admin && !isAdminEmail(env, email)) return fail("Wrong code");
  const made = !user;
  if (!user) {
    // one person making lots of free accounts: at most 3 new accounts per network per day, 5 in 30 days (newacc.js)
    const month = await monthProblem(env, netOf(req));
    if (month) return fail(month, 429);
    if (!(await allow(env, `newacc:${netOf(req)}`, Number(env.NEW_ACCOUNTS_PER_DAY || 3), 86400)))
      return fail("Too many new Echo Cloud accounts from this network today - try again tomorrow", 429);
    user = await makeAccount(env, email);
    await noteNew(env, netOf(req), user.id);
  }
  // admin page sessions start with "adm_" (hash covers the prefix): an app sign-in token of the same account can't open /admin
  // the admin signing in on /mod also gets an admin session (modFrom lets it in)
  // a sign-in on the website starts with "site_": it reads the moderator pages, never /admin
  const token = (b.admin || (b.mod && isAdminEmail(env, email)) ? "adm_" : b.site ? "site_" : "") + randomHex(32);
  await env.DB.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, ?, ?, ?)")
    .bind(await sha256(token), user.id, now(), now()).run();
  if (token.startsWith("site_")) await noteSigned(env, user.id, "email");
  return json({ token, ...(made ? { made } : {}), ...me(user, await usage(env, user)) });
}

// ----- Lasso share links without an account (21 Nov 2026) -----
// Lasso makes a random device key on its first link and keeps it in a file. POST /auth/device turns it into a normal
// session of a hidden "device" account (plan 'device', no e-mail - the address column gets a made-up
// d-<hash>@device.lasso that is never mailed). Such an account can only upload and share Lasso pictures, its links
// last a year at most (365 days, also when it asks for "never"), 1 GB of room, at most DEVICE_SHARES_PER_DAY links a
// day; signing in to a real account in Lasso lifts all that. The key itself is never stored, only its hash.
const DEVICE_DAYS = 365;
const DEVICE_OK = new Set(["POST /upload", "POST /share", "POST /share/remove", "POST /shares/views", "GET /me", "POST /auth/logout"]);
async function authDevice(req, env) {
  const b = await body(req);
  const key = String(b.device || "");
  if (!/^[0-9a-f]{64}$/.test(key)) return fail("Bad device key");
  if (!(await allow(env, `devip:${netOf(req)}`, 30, 3600))) return fail("Too many tries - wait a while", 429);
  const email = `d-${(await sha256(`device:${key}`)).slice(0, 32)}@device.lasso`;
  let user = await env.DB.prepare("SELECT * FROM users WHERE email = ?").bind(email).first();
  if (!user) {
    if (!(await allow(env, `newdev:${netOf(req)}`, Number(env.DEVICE_ACCOUNTS_PER_DAY || 5), 86400)))
      return fail("Too many new Lasso devices from this network today - try again tomorrow", 429);
    // and a ceiling for all networks together: each device account gets free room, so endless new networks
    // (IPv6) would be endless free storage
    if (!(await allow(env, "newdev:all", Number(env.DEVICE_DAY_LIMIT || 500), 86400)))
      return fail("Lasso can't make more new devices today - try again tomorrow, or sign in", 429);
    const id = randomId();
    await env.DB.prepare("INSERT INTO users (id, email, plan, quota_bytes, used_bytes, used_at, created) VALUES (?, ?, 'device', ?, 0, 0, ?)")
      .bind(id, email, Number(env.DEVICE_GB || 1) * GB, now()).run();
    user = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(id).first();
  }
  const token = randomHex(32);
  await env.DB.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, ?, ?, ?)")
    .bind(await sha256(token), user.id, now(), now()).run();
  return json({ token, device: true, ...me(user, await usage(env, user)) });
}

async function creds(user, env) {
  if (!env.CF_API_TOKEN || !env.ACCOUNT_ID || !env.PARENT_ACCESS_KEY_ID)
    return fail("Echo Cloud storage isn't set up yet", 503);
  const used = await usage(env, user, true);
  const full = used >= user.quota_bytes;
  // read-only unless UPLOAD_KEYS = "rw" on purpose: a missing setting must not hand out write keys without a size check
  const readOnly = full || env.UPLOAD_KEYS !== "rw";
  const r = await fetch(`https://api.cloudflare.com/client/v4/accounts/${env.ACCOUNT_ID}/r2/temp-access-credentials`, {
    method: "POST",
    headers: { authorization: `Bearer ${env.CF_API_TOKEN}`, "content-type": "application/json" },
    body: JSON.stringify({
      bucket: env.BUCKET_NAME,
      parentAccessKeyId: env.PARENT_ACCESS_KEY_ID,
      permission: readOnly ? "object-read-only" : "object-read-write",
      ttlSeconds: CREDS_SECONDS,
      prefixes: [`u/${user.id}/`],
    }),
  });
  const j = await r.json().catch(() => ({}));
  if (!r.ok || !j.success) {
    console.log("temp creds failed", r.status, JSON.stringify(j.errors || j));
    return fail("Echo Cloud couldn't hand out storage keys - try again later", 502);
  }
  return json({
    endpoint: `https://${env.ACCOUNT_ID}.r2.cloudflarestorage.com`,
    bucket: env.BUCKET_NAME,
    root: `${env.BUCKET_NAME}/u/${user.id}`,
    access_key_id: j.result.accessKeyId,
    secret_access_key: j.result.secretAccessKey,
    session_token: j.result.sessionToken,
    expires: now() + CREDS_SECONDS,
    read_only: full,
    keys_read_only: readOnly,
    writes: "server",   // this server has /upload, /delete, /move (newer Echo uses them)
    ...me(user, used), premium: premium(env, user),
  });
}

// ----- writes through the server: one presigned upload per file (size checked against the plan), delete, move -----
const enc3986 = (s) => encodeURIComponent(s).replace(/[!'()*]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase());
async function hmac(key, msg) {
  const k = await crypto.subtle.importKey("raw", typeof key === "string" ? new TextEncoder().encode(key) : key, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return new Uint8Array(await crypto.subtle.sign("HMAC", k, new TextEncoder().encode(msg)));
}
const hex = (b) => [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
/// AWS Signature V4 presigned URL (query auth). `headers` = extra headers that must be sent exactly like this
/// (e.g. content-length, so the upload can't be bigger than what was checked). Exported for the test.
export async function presign({ method, host, path, accessKey, secretKey, sessionToken, region = "auto", service = "s3", expires = 3600, headers = {}, date = new Date() }) {
  const amzDate = date.toISOString().replace(/[-:]/g, "").replace(/\.\d{3}/, "");
  const day = amzDate.slice(0, 8);
  const scope = `${day}/${region}/${service}/aws4_request`;
  const hs = { host, ...Object.fromEntries(Object.entries(headers).map(([k, v]) => [k.toLowerCase(), String(v).trim()])) };
  const signed = Object.keys(hs).sort();
  const q = {
    "X-Amz-Algorithm": "AWS4-HMAC-SHA256",
    "X-Amz-Credential": `${accessKey}/${scope}`,
    "X-Amz-Date": amzDate,
    "X-Amz-Expires": String(expires),
    "X-Amz-SignedHeaders": signed.join(";"),
  };
  if (sessionToken) q["X-Amz-Security-Token"] = sessionToken;
  const query = Object.keys(q).sort().map((k) => `${enc3986(k)}=${enc3986(q[k])}`).join("&");
  const canonPath = path.split("/").map(enc3986).join("/");
  const canon = [method, canonPath, query, signed.map((k) => `${k}:${hs[k]}\n`).join(""), signed.join(";"), "UNSIGNED-PAYLOAD"].join("\n");
  const toSign = ["AWS4-HMAC-SHA256", amzDate, scope, await sha256(canon)].join("\n");
  let k = await hmac(`AWS4${secretKey}`, day);
  for (const part of [region, service, "aws4_request"]) k = await hmac(k, part);
  const sig = hex(await hmac(k, toSign));
  return `https://${host}${canonPath}?${query}&X-Amz-Signature=${sig}`;
}

/// "Echo/2026/11/02/FiveM/clip.mp4" -> "u/<id>/Echo/…" (null if the path is odd)
function userKey(user, p) {
  const path = String(p || "").replace(/^\/+/, "");
  if (!path || path.length > 1000 || path.split("/").some((x) => x === ".." || x === "" || x === ".")) return null;
  return `u/${user.id}/${path}`;
}

/// temporary R2 keys for exactly one object (or a prefix)
async function tempKeys(env, permission, prefixes, ttl) {
  const r = await fetch(`https://api.cloudflare.com/client/v4/accounts/${env.ACCOUNT_ID}/r2/temp-access-credentials`, {
    method: "POST",
    headers: { authorization: `Bearer ${env.CF_API_TOKEN}`, "content-type": "application/json" },
    body: JSON.stringify({ bucket: env.BUCKET_NAME, parentAccessKeyId: env.PARENT_ACCESS_KEY_ID, permission, ttlSeconds: ttl, prefixes }),
  });
  const j = await r.json().catch(() => ({}));
  if (!r.ok || !j.success) { console.log("temp creds failed", r.status, JSON.stringify(j.errors || j)); return null; }
  return j.result;
}

const UPLOAD_SECONDS = 6 * 3600;   // big clips on slow connections
const cleanHash = (h) => (typeof h === "string" && /^[0-9a-f]{64}$/.test(h) ? h : null);
const userPath = (user, key) => key.slice(`u/${user.id}/`.length);

/// Another object of this user with the same clip content (hash of the clip on the PC), still in R2 - or null.
/// Rows whose object is gone are dropped on the way.
async function sameContent(env, user, hash, key) {
  const rows = (await env.DB.prepare("SELECT key, moved_from FROM objects WHERE user_id = ? AND hash = ? AND key != ? LIMIT 5").bind(user.id, hash, key).all()).results || [];
  for (const r of rows) {
    if ((await env.BUCKET.head(r.key)) || (await liveSwap(env, r.key))) return r;
    // gone - unless its upload is still running (the row is written when the upload link is handed out)
    const pending = await env.DB.prepare("SELECT 1 FROM uploads WHERE key = ? AND expires > ?").bind(r.key, now()).first();
    if (!pending) await env.DB.prepare("DELETE FROM objects WHERE key = ?").bind(r.key).run();
  }
  return null;
}

// ----- share first, shrink after (11 Nov 2026) -----
// Making Echo Cloud's smaller copy of a long clip takes a while. For a share link Echo (2.0.5+) now uploads the
// ORIGINAL first, to a hidden key (swaps.tmp = u/<id>/Echo/.swap/<random>.mp4 - Echo's cloud list skips dot folders,
// 2.0.4 too), and the link plays it at once. Echo then makes the smaller copy, uploads it to the clip's real key and
// calls POST /upload/swap: from then on the link plays the small copy. Nothing is overwritten while someone watches:
// the share page asks for "?v=o" while the swap is pending and keeps getting the original for SWAP_GRACE after it,
// then tmp is deleted (daily job). The quota stops counting tmp once the swap is done (usage()).
// Echo 2.0.4 and older never send share_first: for them nothing changes.
const SWAP_GRACE = 6 * 3600;
/// a finished swap's row stays this long (its hidden original is gone after SWAP_GRACE): Echo 2.0.5 retries a
/// smaller copy for up to 3 days and, on "swap: false", deleted the clip it had just put in place (11 Nov 2026)
const SWAP_KEEP_ROW = 4 * 86400;
/// objects.fmt values Echo may send (see upload())
const FMTS = new Set(["small", "orig", "keep"]);
/// the swap row of a clip key (pending: done = 0; done: when the small copy took over)
const swapOf = (env, key) => env.DB.prepare("SELECT * FROM swaps WHERE key = ?").bind(key).first();
/// a pending swap whose original is in R2 (the clip's link plays it until the small copy is there)
async function liveSwap(env, key) {
  const s = await swapOf(env, key);
  return s && !s.done && (await env.BUCKET.head(s.tmp)) ? s : null;
}
/// the clip is deleted: its swap (and hidden original) goes too
async function dropSwap(env, key) {
  const s = await swapOf(env, key);
  if (!s) return;
  if (s.tmp) await env.BUCKET.delete(s.tmp);
  await env.DB.prepare("DELETE FROM swaps WHERE key = ?").bind(key).run();
}
/// the original becomes the clip itself (no smaller copy came): copied inside R2, like /move; tmp stays for SWAP_GRACE
async function promoteSwap(env, s) {
  const o = await env.BUCKET.get(s.tmp);
  if (!o) return false;
  const { readable, writable } = new FixedLengthStream(o.size);
  const put = env.BUCKET.put(s.key, readable, { httpMetadata: o.httpMetadata, customMetadata: o.customMetadata });
  await o.body.pipeTo(writable);
  await put;
  return true;
}

/// POST /upload/swap {path, keep_original?}: the smaller copy is uploaded to the clip's key - the link plays it from
/// now on. keep_original: no smaller copy (it wouldn't save enough, or making it failed): the original is kept as
/// the clip. Answers {swap: false} when there's nothing to swap (old row gone, clip moved / deleted meanwhile).
async function uploadSwap(req, user, env) {
  const b = await body(req);
  const key = userKey(user, b.path);
  if (!key) return fail("Bad clip path");
  const s = await swapOf(env, key);
  if (!s || s.user_id !== user.id) return json({ ok: true, swap: false });
  if (s.done) return json({ ok: true, swap: true, done: true });
  let have = !!(await env.BUCKET.head(key));
  if (!have && b.keep_original) have = await promoteSwap(env, s);
  if (!have) return fail(b.keep_original ? "The upload is gone - share the clip again" : "Upload the smaller copy first", 409);
  // kept as it is: on purpose ("keep": a copy wouldn't save enough) or for now ("orig": Echo's sweep makes it smaller later)
  if (b.keep_original) await env.DB.prepare("UPDATE objects SET fmt = ? WHERE key = ? AND user_id = ?").bind(b.keep ? "keep" : "orig", key, user.id).run();
  await env.DB.prepare("UPDATE swaps SET done = ? WHERE key = ?").bind(now(), key).run();
  await endStale(env, key);   // the clip changed meanwhile: its old original isn't played for SWAP_GRACE
  await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(user.id).run();   // recount without tmp
  return json({ ok: true, swap: true, done: true });
}

/// POST /objects/fmt {paths}: for Echo's daily sweep (faster-share-links) - per clip what Echo Cloud knows:
/// {files: {path: {fmt, hash, last_read}}} (fmt: small / orig / keep / null = uploaded by an older Echo, unknown).
/// Clips without a row are missing from the answer (older uploads). Echo decides with the clip on its PC.
async function objectsFmt(req, user, env) {
  const b = await body(req);
  const keys = (Array.isArray(b.paths) ? b.paths : []).slice(0, 500).map((p) => userKey(user, p)).filter(Boolean);
  const files = {};
  for (let i = 0; i < keys.length; i += 90) {
    const part = keys.slice(i, i + 90);
    const rows = (await env.DB.prepare(`SELECT key, fmt, hash, last_read FROM objects WHERE user_id = ? AND key IN (${part.map(() => "?").join(",")})`)
      .bind(user.id, ...part).all()).results || [];
    for (const r of rows) files[userPath(user, r.key)] = { fmt: r.fmt || null, hash: r.hash || null, last_read: r.last_read || 0 };
  }
  return json({ files });
}

/// POST /objects/mark {path, fmt: "keep"}: Echo found that this clip stays as it is (a smaller copy wouldn't save
/// enough) - its sweep doesn't try it again.
async function objectsMark(req, user, env) {
  const b = await body(req);
  const key = userKey(user, b.path);
  if (!key || b.fmt !== "keep") return fail("Bad request");
  await env.DB.prepare(`INSERT INTO objects (key, user_id, fmt) VALUES (?, ?, 'keep') ON CONFLICT(key) DO UPDATE SET fmt = 'keep' WHERE objects.user_id = excluded.user_id`)
    .bind(key, user.id).run();
  return json({ ok: true });
}

/// Daily: hidden originals whose grace time is over are deleted; a swap Echo never finished (closed, clip renamed
/// meanwhile) is finished here after a day - with the small copy if it got uploaded, else the original is kept.
async function cleanupSwaps(env) {
  await migrate(env);
  const t = now();
  let deleted = 0, finished = 0;
  // the hidden original goes after the grace time (tmp = "" from then on); the row itself stays SWAP_KEEP_ROW, so an
  // Echo that comes back late hears "done", not "swap: false"
  // all that are due, 500 at a time (one batch a day couldn't keep up with a client that swaps in a loop)
  for (let round = 0; round < 40; round++) {
    const old = (await env.DB.prepare("SELECT * FROM swaps WHERE done > 0 AND (done < ? OR stale = 1) AND tmp != '' LIMIT 500").bind(t - SWAP_GRACE).all()).results || [];
    if (!old.length) break;
    await env.BUCKET.delete(old.map((s) => s.tmp));
    await env.DB.batch(old.map((s) => env.DB.prepare("UPDATE swaps SET tmp = '' WHERE key = ?").bind(s.key)));
    deleted += old.length;
  }
  // a row whose original is still stored stays: it is what counts that original against the plan
  await env.DB.prepare("DELETE FROM swaps WHERE done > 0 AND done < ? AND tmp = ''").bind(t - SWAP_KEEP_ROW).run();
  const stuck = (await env.DB.prepare("SELECT * FROM swaps WHERE done = 0 AND created < ? LIMIT 50").bind(t - 86400).all()).results || [];
  for (const s of stuck) {
    const small = await env.BUCKET.head(s.key);
    if (small || (await promoteSwap(env, s))) {
      // kept as the original: counted in full against the plan, Echo's daily sweep makes it smaller when the clip
      // is still on one of the player's PCs
      if (!small) await env.DB.prepare("UPDATE objects SET fmt = 'orig' WHERE key = ?").bind(s.key).run();
      await env.DB.prepare("UPDATE swaps SET done = ? WHERE key = ?").bind(t, s.key).run();
      await endStale(env, s.key);
      finished++;
    } else {
      await env.DB.prepare("DELETE FROM swaps WHERE key = ?").bind(s.key).run();
    }
    await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(s.user_id).run();
  }
  console.log("cleanup: swaps - originals deleted", deleted, "unfinished swaps finished", finished);
  return { deleted, finished };
}

/// POST /upload/check {path, hash}: is this clip (same content) already in Echo Cloud under another name?
/// -> {dup: "Echo/…" | null}. Echo asks before it converts and uploads; on a dup it moves that one (renamed clip)
/// or leaves it (the same clip twice on the PC) instead of storing it twice.
async function uploadCheck(req, user, env) {
  const b = await body(req);
  const key = userKey(user, b.path), hash = cleanHash(b.hash);
  if (!key || !hash) return fail("Bad clip path");
  const dup = await sameContent(env, user, hash, key);
  // moved_from: that copy was moved there by an earlier dedup from this very path - Echo then keeps it as it is
  // share_first: this server knows "share first, shrink after" (Echo checks before it uses it)
  // parts: it takes a file in pieces while Echo is still making it (see "uploads in parts")
  return json({ dup: dup ? userPath(user, dup.key) : null, moved_from: dup && dup.moved_from ? userPath(user, dup.moved_from) : null, share_first: true, parts: true });
}

/// POST /keep {paths}: these clips are backed up on purpose now (favourite, auto upload, removed from the PC):
/// they stay when their share link expires.
async function keep(req, user, env) {
  const b = await body(req);
  const keys = (Array.isArray(b.paths) ? b.paths : [b.path]).slice(0, 500).map((p) => userKey(user, p));
  if (!keys.length || keys.some((k) => !k)) return fail("Bad clip path");
  let n = 0;
  for (let i = 0; i < keys.length; i += 90) {
    const part = keys.slice(i, i + 90);
    const r = await env.DB.prepare(`UPDATE objects SET share_only = 0 WHERE user_id = ? AND share_only = 1 AND key IN (${part.map(() => "?").join(",")})`).bind(user.id, ...part).run();
    n += (r && r.meta && r.meta.changes) || 0;
  }
  return json({ ok: true, kept: n });
}

/// A clip was played / downloaded (share page, Echo's player or a download): counted at most once an hour per clip.
/// The storage class job (tierObjects) moves clips nobody reads to cheaper storage and busy ones back.
const READ_WINDOW = 30 * 86400;
async function touchKeys(env, userId, keys) {
  const t = now();
  const stmts = keys.map((k) => env.DB.prepare(
    `INSERT INTO objects (key, user_id, last_read, reads, reads_since) VALUES (?, ?, ?, 1, ?)
     ON CONFLICT(key) DO UPDATE SET last_read = excluded.last_read,
       reads = CASE WHEN objects.reads_since < ? THEN 1 ELSE objects.reads + 1 END,
       reads_since = CASE WHEN objects.reads_since < ? THEN excluded.last_read ELSE objects.reads_since END
     WHERE objects.last_read < ?`).bind(k, userId, t, t, t - READ_WINDOW, t - READ_WINDOW, t - 3600));
  if (stmts.length) await env.DB.batch(stmts);
}

/// POST /touch {paths}: Echo streams or downloads these clips straight from R2 (rclone): tell the server they're in use.
async function touch(req, user, env) {
  const b = await body(req);
  const keys = (Array.isArray(b.paths) ? b.paths : [b.path]).slice(0, 50).map((p) => userKey(user, p)).filter(Boolean);
  await touchKeys(env, user.id, keys);
  return json({ ok: true });
}

/// the video types Echo's library knows (recorder.rs VIDEO_EXTS)
const VIDEO_EXT = /\.(mp4|mov|m4v|mkv|webm|avi|ts|flv|wmv|mpg|mpeg|3gp)$/i;

async function upload(req, user, env) {
  if (!env.CF_API_TOKEN || !env.ACCOUNT_ID || !env.PARENT_ACCESS_KEY_ID) return fail("Echo Cloud storage isn't set up yet", 503);
  const b = await body(req);
  const key = userKey(user, b.path);
  const size = Math.floor(Number(b.size));
  if (!key) return fail("Bad clip path");
  // the hidden originals of share-first uploads live there - only the server puts files in it
  if (key.startsWith(`u/${user.id}/Echo/.swap/`)) return fail("Bad clip path");
  if (!(size > 0) || size > 5e9) return fail("Clips over 5 GB can't be uploaded to Echo Cloud yet");
  if (user.plan === "device" && !isLassoKey(key)) return fail("Sign in to Echo Cloud to upload clips", 403);
  // Echo stores videos only (its clips, imported videos, share copies); any other file served from echoclip.link as
  // a "clip" (setup.exe, a zip) would be free hosting that hurts the site's name. Lasso pictures are checked below.
  if (!isLassoKey(key) && !VIDEO_EXT.test(key)) return fail("Only videos can be uploaded to Echo Cloud");
  // Lasso backup (26 Nov 2026, off by default in Lasso): pictures you chose to keep in Echo Cloud, under
  // u/<id>/Lasso/Backup/ - a normal (not share-only) object, so it stays without a link and counts against the plan.
  // Signed-in accounts only (a device session has no plan room). Echo itself only reads u/<id>/Echo/, so it never
  // sees these.
  if (b.kind === "backup") {
    if (user.plan === "device") return fail("Sign in to Echo Cloud to back up pictures", 403);
    if (!/^u\/[^/]+\/Lasso\/Backup\//.test(key) || !imageExtOf(key)) return fail("Only PNG, JPEG or WebP pictures can be backed up");
    if (size > IMAGE_MAX) return fail("Pictures over 25 MB aren't backed up");
    b.share_only = false;
    b.share_first = false;
  } else if (isLassoKey(key) || b.kind === "image") {
    // Lasso: only pictures (by name; /share checks the real bytes), up to IMAGE_MAX, always share-only
    if (!isLassoKey(key) || !imageExtOf(key)) return fail("Only PNG, JPEG or WebP pictures can be shared");
    if (size > IMAGE_MAX) return fail("Pictures over 25 MB can't be shared");
    b.share_only = true;
    b.share_first = false;
  }
  // cloud-savings: the same clip (content hash from Echo) is already stored under another name -> no second copy
  // (Echo asks /upload/check first; allow_dup = it knows and wants this one anyway). Older Echo sends no hash.
  const hash = cleanHash(b.hash);
  if (hash && !b.allow_dup) {
    const dup = await sameContent(env, user, hash, key);
    if (dup) return json({ error: "This clip is already in Echo Cloud under another name", dup: userPath(user, dup.key) }, 409);
  }
  if (!(await allow(env, `up:${user.id}`, 600, 3600))) return fail("Too many uploads - try again in a while", 429);
  // faster-share-links: share_first = the ORIGINAL of a long clip for its share link, to a hidden key (swapOf()).
  // Only for a clip that isn't in Echo Cloud yet; otherwise this is a normal upload (no "swap" in the answer).
  const existing = await env.BUCKET.head(key);
  const first = !!b.share_first && !existing;
  const target = first ? `u/${user.id}/Echo/.swap/${randomId()}${randomId()}.mp4` : key;
  // the small copy of a pending swap: the hidden original goes once it's in, so it doesn't count against the room
  const sw = first ? null : await swapOf(env, key);
  const freeing = sw && !sw.done && sw.user_id === user.id ? sw.size : 0;
  // uploads that got a link but aren't finished yet still count (else many links could be fetched first and
  // all used later); finished ones are in R2 and counted by usage(), expired ones are forgotten
  const pend = (await env.DB.prepare("SELECT key, size FROM uploads WHERE user_id = ? AND expires > ?").bind(user.id, now()).all()).results || [];
  if (pend.length > 50) return fail("Too many uploads at once - wait for some to finish", 429);
  let pending = 0;
  for (const p of pend) {
    if (p.key === target) continue;   // this file again (a retry): replaced below
    const o = await env.BUCKET.head(p.key);
    if (o && o.size === p.size) await env.DB.prepare("DELETE FROM uploads WHERE key = ?").bind(p.key).run();
    else pending += p.size;
  }
  await env.DB.prepare("DELETE FROM uploads WHERE expires <= ?").bind(now()).run();
  // a hidden original whose small copy took over isn't in what Echo shows (it goes after SWAP_GRACE), but it is still
  // stored: it counts here, else a loop of share-first + 1-byte copy + swap stored any amount without counting
  const hid = await env.DB.prepare("SELECT COALESCE(SUM(size), 0) AS n FROM swaps WHERE user_id = ? AND done > 0 AND tmp != ''").bind(user.id).first();
  const used = Math.max(0, (await usage(env, user, true)) - freeing) + Number((hid && hid.n) || 0);
  const old = first ? null : existing;
  const after = used + pending - (old ? old.size : 0) + size;
  if (after > user.quota_bytes)
    return json({ error: `Echo Cloud is full - this clip needs ${(size / GB).toFixed(2)} GB but only ${(Math.max(0, user.quota_bytes - used - pending) / GB).toFixed(2)} GB is left`, full: true, used: used + pending, quota: user.quota_bytes }, 413);
  // parts: the file comes in pieces (uploadPart), no link to R2 needed (a share-first original too). `size` = the most it can become.
  const inParts = !!b.parts && !isLassoKey(key);
  const part = Math.floor(Number(b.part));
  if (inParts && !(part >= PART_MIN && part <= PART_MAX)) return fail("Bad part size");
  let url = "";
  if (first && !inParts) await oldEcho(req, env, bump, "share-first-link");   // OLD-ECHO before 2.0.36: one-request original
  if (!inParts) {
    const k = await tempKeys(env, "object-read-write", [target], UPLOAD_SECONDS);
    if (!k) return fail("Echo Cloud couldn't prepare the upload - try again later", 502);
    url = await presign({
      method: "PUT", host: `${env.ACCOUNT_ID}.r2.cloudflarestorage.com`, path: `/${env.BUCKET_NAME}/${target}`,
      accessKey: k.accessKeyId, secretKey: k.secretAccessKey, sessionToken: k.sessionToken,
      expires: UPLOAD_SECONDS, headers: { "content-length": size },
    });
  }
  await env.DB.prepare("INSERT OR REPLACE INTO uploads (key, user_id, size, expires) VALUES (?, ?, ?, ?)")
    .bind(target, user.id, size, now() + UPLOAD_SECONDS).run();
  // many /upload calls at the same moment (a self-built client) could all pass the check above before
  // any of them was recorded. Now that this one is recorded, count all open uploads again; if together they're
  // over the plan, this one is taken back (in a tie both may be refused - the app simply retries later).
  const again = await env.DB.prepare("SELECT COALESCE(SUM(size), 0) AS n FROM uploads WHERE user_id = ? AND expires > ? AND key != ?")
    .bind(user.id, now(), target).first();
  if (used - (old ? old.size : 0) + Number((again && again.n) || 0) + size > user.quota_bytes) {
    await env.DB.prepare("DELETE FROM uploads WHERE key = ? AND user_id = ?").bind(target, user.id).run();
    return json({ error: "Echo Cloud is full - other uploads are already using the space left", full: true, used, quota: user.quota_bytes }, 413);
  }
  if (first) {
    // a share-first upload of this clip before (cancelled, made again): its hidden original goes
    const prev = await swapOf(env, key);
    if (prev && prev.tmp !== target) await env.BUCKET.delete(prev.tmp);
    await env.DB.prepare("INSERT OR REPLACE INTO swaps (key, user_id, tmp, size, created, done) VALUES (?, ?, ?, ?, ?, 0)")
      .bind(key, user.id, target, size, now()).run();
  }
  // share_only (cloud-savings): uploaded just for an expiring share link - deleted with the link (cleanupExpired).
  // Never for a clip that was already backed up here (a normal upload over it, or one from before this server).
  // A normal upload (no share_only) over a share-only one makes it a backup.
  const row = await env.DB.prepare("SELECT share_only, hash FROM objects WHERE key = ?").bind(key).first();
  // other content than before (a Replace trim): the links' Discord copies and a hidden original of the old one go
  if (!first && row) await oldContentGoes(env, key, row.hash, hash);
  const shareOnly = !!b.share_only && (!old || !!(row && row.share_only)) ? 1 : 0;
  // fmt (faster-share-links): what Echo uploads - "small" = its smaller copy, "orig" = the clip as it is (to be made
  // smaller later), "keep" = as it is on purpose (a copy wouldn't save enough / tiny clip). Older Echo: unknown (NULL).
  // A share-first upload is the original until its smaller copy takes over.
  const fmt = first ? "orig" : FMTS.has(b.fmt) ? b.fmt : null;
  await env.DB.prepare(`INSERT INTO objects (key, user_id, hash, share_only, fmt) VALUES (?, ?, ?, ?, ?)
    ON CONFLICT(key) DO UPDATE SET user_id = excluded.user_id, hash = excluded.hash, share_only = excluded.share_only, fmt = excluded.fmt`)
    .bind(key, user.id, hash, shareOnly, fmt).run();
  // Lasso: when the picture's upload started (the daily orphan cleanup only takes ones older than a day)
  if (isLassoKey(key)) await env.DB.prepare("UPDATE objects SET uploaded_at = ? WHERE key = ?").bind(now(), key).run();
  if (inParts) {
    const id = await startParts(env, user, target, size, part, dropMulti);
    return json({ id, part, size, share_only: !!shareOnly, ...(first ? { swap: userPath(user, target) } : {}) });
  }
  return json({ url, size, expires: now() + UPLOAD_SECONDS, share_only: !!shareOnly, ...(first ? { swap: userPath(user, target) } : {}) });
}

// ----- uploads in parts (1 Dec 2026, Echo 2.0.34+) -----
// Echo sends its smaller copy while it is still making it: POST /upload {parts: true, part: <bytes>} gives an id, then
// PUT /upload/part?id=&n= (1, 2, ... in any order, all `part` bytes but the last; the first comes last, it holds the
// video's index) and POST /upload/done {id, parts: [{n, etag}]}. Nothing is at the clip's key until done; /upload/abort
// throws it away. The pieces go through this Worker (R2 multipart), so the number and size of them are checked here.
const PART_MIN = 5 * 1024 * 1024, PART_MAX = 64 * 1024 * 1024;
const multiOf = (env, user, id) => env.DB.prepare("SELECT * FROM multi WHERE id = ? AND user_id = ?").bind(String(id || ""), user.id).first();
async function dropMulti(env, m) {
  await env.BUCKET.resumeMultipartUpload(m.key, m.upload_id).abort().catch(() => { });   // gone already
  await env.DB.prepare("DELETE FROM multi WHERE id = ?").bind(m.id).run();
}
async function uploadPart(req, user, env, url) {
  const m = await multiOf(env, user, url.searchParams.get("id"));
  if (!m) return fail("That upload is gone", 404);
  // its room was kept for UPLOAD_SECONDS (the uploads row): later parts could use room given to other uploads since
  if (m.created < now() - UPLOAD_SECONDS) return fail("That upload took too long - start it again", 404);
  const n = Number(url.searchParams.get("n")), len = Number(req.headers.get("content-length"));
  if (!Number.isInteger(n) || n < 1 || n > Math.ceil(m.size / m.part)) return fail("Bad part number");
  // never past the size reserved at /upload: part n holds at most what is left after the n-1 before it
  if (!(len > 0) || len > m.part || len > m.size - (n - 1) * m.part || !req.body) return fail("Bad part size");
  const p = await env.BUCKET.resumeMultipartUpload(m.key, m.upload_id).uploadPart(n, req.body);
  return json({ n, etag: p.etag });
}
async function uploadDone(req, user, env) {
  const b = await body(req);
  const m = await multiOf(env, user, b.id);
  if (!m) return fail("That upload is gone", 404);
  if (m.created < now() - UPLOAD_SECONDS) return fail("That upload took too long - start it again", 404);
  const parts = (Array.isArray(b.parts) ? b.parts : []).slice(0, 10000).map((p) => ({ partNumber: Number(p.n), etag: String(p.etag || "") }))
    .filter((p) => p.partNumber >= 1 && p.etag).sort((x, y) => x.partNumber - y.partNumber);
  if (!parts.length) return fail("No parts");
  const o = await env.BUCKET.resumeMultipartUpload(m.key, m.upload_id).complete(parts);
  // bigger than reserved (the part numbers / sizes were stretched): not kept
  if (o.size > m.size) {
    await env.BUCKET.delete(m.key);
    await env.DB.batch([env.DB.prepare("DELETE FROM multi WHERE id = ?").bind(m.id), env.DB.prepare("DELETE FROM uploads WHERE key = ? AND user_id = ?").bind(m.key, user.id)]);
    return fail("The upload came out bigger than it said");
  }
  await env.DB.batch([
    env.DB.prepare("DELETE FROM multi WHERE id = ?").bind(m.id),
    env.DB.prepare("DELETE FROM uploads WHERE key = ? AND user_id = ?").bind(m.key, user.id),
    env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(user.id),   // counted again next time
  ]);
  await bump(env, m.key.startsWith("pv/") ? "up:discord copy done" : "up:done").catch(() => { });
  return json({ ok: true, size: o.size });
}
async function uploadAbort(req, user, env) {
  const m = await multiOf(env, user, (await body(req)).id);
  if (!m) return json({ ok: true });
  await bump(env, "up:given up")   // next to the finished ones on the admin page.catch(() => { });
  await dropMulti(env, m);
  await env.DB.prepare("DELETE FROM uploads WHERE key = ? AND user_id = ?").bind(m.key, user.id).run();
  return json({ ok: true });
}
/// daily: parts of uploads that were never finished (R2 itself drops them after a week)
async function cleanupMulti(env) {
  await migrate(env);
  const rows = (await env.DB.prepare("SELECT * FROM multi WHERE created < ? LIMIT 500").bind(now() - 86400).all()).results || [];
  for (const m of rows) await dropMulti(env, m);
  if (rows.length) console.log("cleanup: unfinished uploads in parts dropped", rows.length);
}

async function deleteKeys(env, user, keys) {
  if (!keys.length) return;
  for (let i = 0; i < keys.length; i += 1000) await env.BUCKET.delete(keys.slice(i, i + 1000));
  // a share-first upload's hidden original goes too (faster-share-links)
  for (let i = 0; i < keys.length; i += 90) {
    const part = keys.slice(i, i + 90), q = part.map(() => "?").join(",");
    const sw = (await env.DB.prepare(`SELECT tmp FROM swaps WHERE user_id = ? AND key IN (${q})`).bind(user.id, ...part).all()).results || [];
    if (!sw.length) continue;
    const tmps = sw.map((s) => s.tmp).filter(Boolean);
    if (tmps.length) await env.BUCKET.delete(tmps);
    await env.DB.prepare(`DELETE FROM swaps WHERE user_id = ? AND key IN (${q})`).bind(user.id, ...part).run();
  }
  // their share links go too
  for (const key of keys) {
    const rows = (await env.DB.prepare("SELECT id FROM shares WHERE key = ? AND user_id = ?").bind(key, user.id).all()).results || [];
    for (const r of rows) await env.BUCKET.delete([`thumbs/${r.id}.jpg`, `pv/${r.id}.mp4`]);
    if (rows.length) await env.DB.prepare("DELETE FROM shares WHERE key = ? AND user_id = ?").bind(key, user.id).run();
  }
  for (let i = 0; i < keys.length; i += 90) {
    const part = keys.slice(i, i + 90);
    await env.DB.prepare(`DELETE FROM objects WHERE user_id = ? AND key IN (${part.map(() => "?").join(",")})`).bind(user.id, ...part).run();
  }
  await dropClipThumbs(env, user.id, keys);   // their card pictures (clip_thumbs.js)
  await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(user.id).run();   // recount next time
}

async function del(req, user, env) {
  const b = await body(req);
  const keys = (Array.isArray(b.paths) ? b.paths : [b.path]).slice(0, 1000).map((p) => userKey(user, p));
  if (!keys.length || keys.some((k) => !k)) return fail("Bad clip path");
  await deleteKeys(env, user, keys);
  return json({ ok: true, deleted: keys.length });
}

async function move(req, user, env) {
  const b = await body(req);
  const from = userKey(user, b.from), to = userKey(user, b.to);
  if (!from || !to) return fail("Bad clip path");
  if (from === to) return json({ ok: true });
  const o = await env.BUCKET.get(from);
  // faster-share-links: renamed while its smaller copy is still being made - only the names move (the hidden original
  // stays where it is; Echo's /upload/swap for the old name then says swap: false, the daily job finishes it)
  const sw = await swapOf(env, from);
  if (!o && sw && !sw.done && sw.user_id === user.id) {
    await env.DB.batch([
      env.DB.prepare("DELETE FROM swaps WHERE key = ?").bind(to),
      env.DB.prepare("UPDATE swaps SET key = ? WHERE key = ?").bind(to, from),
      env.DB.prepare("UPDATE shares SET key = ? WHERE key = ? AND user_id = ?").bind(to, from, user.id),
      env.DB.prepare("DELETE FROM objects WHERE key = ?").bind(to),
      env.DB.prepare("UPDATE objects SET key = ?, moved_from = ? WHERE key = ? AND user_id = ?").bind(to, b.dedup ? from : null, from, user.id),
    ]);
    await moveClipThumb(env, user.id, from, to);
    return json({ ok: true });
  }
  if (!o) return fail("That clip isn't in Echo Cloud", 404);
  // a finished swap's grace time moves with it (links that still play the original)
  if (sw && sw.user_id === user.id) await env.DB.batch([
    env.DB.prepare("DELETE FROM swaps WHERE key = ?").bind(to),
    env.DB.prepare("UPDATE swaps SET key = ? WHERE key = ?").bind(to, from),
  ]);
  // R2 has no server-side copy in Workers: stream it over (doesn't use more space for long: the old one is deleted)
  const { readable, writable } = new FixedLengthStream(o.size);
  const put = env.BUCKET.put(to, readable, { httpMetadata: o.httpMetadata, customMetadata: o.customMetadata });
  await o.body.pipeTo(writable);
  await put;
  // share links follow BEFORE the old file goes (12 Nov 2026): the other way round, a link opened (or a Discord preview
  // fetched - Discord keeps a failed one) in between got "clip removed"
  await env.DB.prepare("UPDATE shares SET key = ? WHERE key = ? AND user_id = ?").bind(to, from, user.id).run();
  await env.BUCKET.delete(from);
  // its hash / share-only mark / reads move with it
  await env.DB.batch([
    env.DB.prepare("DELETE FROM objects WHERE key = ?").bind(to),
    env.DB.prepare("UPDATE objects SET key = ?, moved_from = ? WHERE key = ? AND user_id = ?").bind(to, b.dedup ? from : null, from, user.id),
  ]);
  await moveClipThumb(env, user.id, from, to);
  return json({ ok: true });
}

// share copies (watermark / AV1 -> H.264, or clips that live on another cloud) only exist for their link
const isShareCopy = (key) => key.includes("/Echo/.shared/");

// ----- Lasso share links (Sonela Lasso screenshots, 13 Nov 2026): pictures at sonela.app/s/<id> -----
// Lasso uploads with Echo's flow (/upload share_only -> PUT -> /share kind=image) to u/<user>/Lasso/<yyyy>/<mm>/<name>.
// The sonela.app Worker (sonela-hub) forwards /s/* here through a service binding, so the request keeps its
// sonela.app host. Each link lives on one domain: an image id on echoclip.link -> 301 sonela.app, a clip id on
// sonela.app -> 301 echoclip.link. Var IMAGE_ORIGIN overrides https://sonela.app (tests: a workers.dev address).
const IMAGE_MAX = 25e6;                // bytes per picture (Lasso keeps them under 10 MB for Discord anyway)
const IMAGE_ONCE_SECONDS = 600;        // a view-once link: the picture works this long after the first real view
// /health "lasso": Lasso uploads only when the server says this (or more). 2 (26 Nov 2026) = backups (kind "backup")
const LASSO_PROTOCOL = 2;
const imageOrigin = (env) => String(env.IMAGE_ORIGIN || "https://sonela.app").replace(/\/+$/, "");
const SONELA_HOSTS = new Set(["sonela.app", "www.sonela.app"]);
/// u/<id>/Lasso/... - a Lasso picture (by its place in the account)
const isLassoKey = (key) => /^u\/[^/]+\/Lasso\//.test(key);
const IMAGE_EXT = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", webp: "image/webp" };
const imageExtOf = (key) => { const m = /\.(png|jpe?g|webp)$/i.exec(key); return m ? m[1].toLowerCase() : ""; };
/// What the uploaded file really is (first bytes): only PNG / JPEG / WebP are ever served as pictures
async function imageMime(env, key) {
  const o = await env.BUCKET.get(key, { range: { offset: 0, length: 16 } });
  if (!o) return "";
  const b = new Uint8Array(await o.arrayBuffer());
  if (b[0] === 0x89 && b[1] === 0x50 && b[2] === 0x4e && b[3] === 0x47) return "image/png";
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return "image/jpeg";
  if (String.fromCharCode(...b.slice(0, 4)) === "RIFF" && String.fromCharCode(...b.slice(8, 12)) === "WEBP") return "image/webp";
  return "";
}

/// a clip uploaded only for an expiring share link (cloud-savings) that no working link uses any more
async function shareOnlyUnused(env, key) {
  const o = await env.DB.prepare("SELECT share_only FROM objects WHERE key = ?").bind(key).first();
  if (!o || !o.share_only) return false;
  return !(await env.DB.prepare("SELECT 1 FROM shares WHERE key = ? AND (expires = 0 OR expires > ?) LIMIT 1").bind(key, now()).first());
}

/// "Stop sharing": the link stops working, the clip stays (a share copy made just for the link is deleted, and so is
/// a clip that was uploaded only for this link - cloud-savings)
async function unshare(req, user, env) {
  const key = userKey(user, (await body(req)).path);
  if (!key) return fail("Bad clip path");
  const rows = (await env.DB.prepare("SELECT id FROM shares WHERE key = ? AND user_id = ?").bind(key, user.id).all()).results || [];
  // a clip uploaded only for its link (cloud-savings): the link stops now (expired), the clip goes with the next daily
  // cleanup - a day for Echo to say it's kept (/keep: the PC copy was deleted meanwhile, it became a favourite…)
  const so = await env.DB.prepare("SELECT share_only FROM objects WHERE key = ?").bind(key).first();
  // Lasso: "Stop sharing" = the link dies and the picture is deleted now (it was only uploaded for the link)
  if (rows.length && isLassoKey(key)) {
    await env.DB.prepare("DELETE FROM shares WHERE key = ? AND user_id = ?").bind(key, user.id).run();
    await env.BUCKET.delete(key);
    await env.DB.prepare("DELETE FROM objects WHERE key = ?").bind(key).run();
    await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(user.id).run();
    return json({ ok: true, removed: rows.length, copy_deleted: true, upload_deleted: true });
  }
  if (rows.length && so && so.share_only && !isShareCopy(key)) {
    await env.DB.prepare("UPDATE shares SET expires = ? WHERE key = ? AND user_id = ?").bind(now() - 1, key, user.id).run();
    return json({ ok: true, removed: rows.length, copy_deleted: false });
  }
  for (const r of rows) await env.BUCKET.delete([`thumbs/${r.id}.jpg`, `pv/${r.id}.mp4`]);
  await env.DB.prepare("DELETE FROM shares WHERE key = ? AND user_id = ? AND hidden = 0").bind(key, user.id).run();
  let copyDeleted = false;
  if (isShareCopy(key) && (await env.BUCKET.head(key))) {
    await env.BUCKET.delete(key);
    await env.DB.prepare("DELETE FROM objects WHERE key = ?").bind(key).run();
    await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(user.id).run();   // recount next time
    copyDeleted = true;
  }
  return json({ ok: true, removed: rows.length, copy_deleted: copyDeleted });
}

/// Echo → Settings → About → "Send feedback": one email to support (Resend), the log as an attachment.
/// No account needed; limited per network and per day so nobody can flood the inbox or the Resend quota.
async function feedback(req, env, user) {
  const b = await body(req);
  const message = String(b.message || "").replace(/\r/g, "").trim().slice(0, 4000);
  if (!message) return fail("Write a few words first");
  if (!(await allow(env, `fb:ip:${netOf(req)}`, 5, 3600))) return fail("That's a lot of feedback at once - try again in an hour", 429);
  // signed-in players get their own daily count, so made-up feedback from many networks can't silence them
  const fbDay = user && user.id && user.plan !== "device" ? allow(env, `fb:user:${user.id}`, 10, 86400) : allow(env, "fb:day", Number(env.FEEDBACK_DAY_LIMIT || 40), 86400);
  if (!(await fbDay)) return fail("Feedback is paused for today - email support@echoclip.link", 429);
  const contact = cleanEmail(b.contact);
  const account = user && user.email ? user.email : "";
  const clip = (t, n) => String(t || "").replace(/[\u0000-\u001f]/g, " ").slice(0, n);
  const lines = [
    message, "", "---",
    `From: ${contact || "(no email given)"}`,
    `Echo Cloud account: ${account || "(not signed in)"}${user && user.plan ? " · " + user.plan : ""}`,
    `Echo ${clip(b.version, 40) || "?"} on ${clip(b.os, 20) || "?"}`,
    `Country: ${req.cf && req.cf.country ? req.cf.country : "?"}`,
  ];
  const log = typeof b.log === "string" ? b.log.slice(-200000) : "";
  if (!env.RESEND_KEY) { console.log("feedback:", lines.join("\n"), log ? `(+ log ${log.length} chars)` : ""); return json({ ok: true }); }
  const mail = {
    from: env.MAIL_FROM,
    to: [env.SUPPORT_TO || "support@echoclip.link"],
    subject: `Echo feedback: ${clip(message.split("\n")[0], 70)}`,
    text: lines.join("\n"),
  };
  const reply = contact || account;
  if (reply) mail.reply_to = reply;
  if (log) {
    const bytes = new TextEncoder().encode(log);
    let bin = ""; for (let i = 0; i < bytes.length; i += 8192) bin += String.fromCharCode(...bytes.subarray(i, i + 8192));
    mail.attachments = [{ filename: "echo-log.txt", content: btoa(bin) }];
  }
  const r = await fetch("https://api.resend.com/emails", {
    method: "POST",
    headers: { authorization: `Bearer ${env.RESEND_KEY}`, "content-type": "application/json" },
    body: JSON.stringify(mail),
  });
  if (!r.ok) { console.log("feedback mail failed", r.status, await r.text()); return fail("Couldn't send it right now - try again later", 502); }
  return json({ ok: true });
}

// ----- support logs: Echo → Settings → "Send log" uploads the log, the person pastes the link -----
// Echo strips passwords, keys and email addresses before uploading. Readable by anyone with the link (14 random
// characters, ~70 bits - can't be guessed), deleted after LOG_DAYS. Meant for me to read without
// passing files around.
const LOG_DAYS = 14;
const LOG_MAX = 400_000;
function logId() {
  const abc = "abcdefghijkmnpqrstuvwxyz23456789";
  return [...crypto.getRandomValues(new Uint8Array(14))].map((b) => abc[b % abc.length]).join("");
}
async function logUpload(req, env, origin) {
  if (!(await allow(env, `log:${netOf(req)}`, 10, 3600))) return fail("Too many logs from this network - try again in an hour", 429);
  if (!(await allow(env, "log:day", Number(env.LOG_DAY_LIMIT || 500), 86400))) return fail("Log uploads are paused for today", 429);
  const b = await body(req);
  const text = String(b.text || "");
  if (!text.trim()) return fail("Empty log");
  if (text.length > LOG_MAX) return fail("Log too big", 413);
  const id = logId();
  // who sent it (logref.js): a signed-in Echo (2.0.49+) gets a reference on top; a wrong token never stops the log
  const who = await logSender(env, await userFromToken(req, env).catch(() => null), text);
  await env.BUCKET.put(`logs/${id}.txt`, who.text, {
    httpMetadata: { contentType: "text/plain; charset=utf-8" },
    customMetadata: { v: String(b.version || "").slice(0, 20), os: String(b.os || "").slice(0, 20), ...who.meta },
  });
  console.log("log uploaded", id, text.length, b.version || "");
  // stats page: sent logs + logs that contain an Echo crash, per OS and version
  try {
    const v = String(b.version || "").replace(/[^0-9.]/g, "").slice(0, 12) || "?", os = /win/i.test(String(b.os)) ? "windows" : /linux/i.test(String(b.os)) ? "linux" : "other";
    await bump(env, `logs:${os}:${v}`);
    if (text.includes("APP CRASH")) await bump(env, `crash:${os}:${v}`);
  } catch { /* counting must never fail the upload */ }
  return json({ id, url: `${origin}/log/${id}` });
}
async function logRead(req, env, id) {
  if (!(await allow(env, `logread:${netOf(req)}`, 120, 3600))) return new Response("slow down", { status: 429 });
  const o = await env.BUCKET.get(`logs/${id}.txt`);
  if (!o || now() - Math.floor(o.uploaded.getTime() / 1000) > LOG_DAYS * 86400) return new Response("This log doesn't exist or has expired (logs are kept 14 days).", { status: 404, headers: { "content-type": "text/plain; charset=utf-8" } });
  return new Response(o.body, { headers: {
    "content-type": "text/plain; charset=utf-8", "cache-control": "private, no-store", "x-robots-tag": "noindex, nofollow",
    "x-content-type-options": "nosniff", "content-security-policy": "sandbox",
  } });
}
/// Daily (cron): logs older than LOG_DAYS go (logref.js dropOldLogs: every page of the list)
async function cleanupLogs(env) {
  console.log("logs: deleted", await dropOldLogs(env.BUCKET, LOG_DAYS, now()));
}

/// Daily (cron): a copy of the database (accounts, sessions, share links) in R2 under backups/, the last 14 kept.
/// Not reachable from outside (share links only serve objects listed in the shares table; user keys only see u/<id>/).
/// Restore: download the file in the Cloudflare dashboard (R2 → echo-cloud → backups/), the tables are JSON rows.
async function backupDb(env) {
  await migrate(env);
  const tables = (await env.DB.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_cf_%'").all()).results || [];
  const dump = { made: new Date().toISOString(), tables: {} };
  for (const { name } of tables) {
    if (name === "limits" || name === "codes") continue;   // short-lived, nothing to restore
    dump.tables[name] = (await env.DB.prepare(`SELECT * FROM "${name.replace(/"/g, "")}"`).all()).results || [];
  }
  const day = dump.made.slice(0, 10);
  const gz = new Response(new Blob([JSON.stringify(dump)]).stream().pipeThrough(new CompressionStream("gzip")));
  await env.BUCKET.put(`backups/db-${day}.json.gz`, await gz.arrayBuffer(), { httpMetadata: { contentType: "application/gzip" } });
  const list = await env.BUCKET.list({ prefix: "backups/db-" });
  const old = list.objects.map((o) => o.key).sort().slice(0, -14);
  if (old.length) await env.BUCKET.delete(old);
  console.log(`backup: ${day}, ${Object.keys(dump.tables).length} tables`);
}

/// Daily (cron in wrangler.toml): links that have expired lose their share copy, so the space comes back.
/// Links to the clip itself just stop working (the clip stays).
/// cloud-savings: also clips that were uploaded only for an expiring link ("Copy share link" on a clip that was only
/// on the PC, objects.share_only) - unless Echo said since that they're backed up on purpose (/keep, a normal upload).
/// Only expired links of share copies / share-only uploads are picked (links to backed-up clips stay in the table, so
/// sharing that clip again gives the same link - and 500 of those no longer block the rest).
async function cleanupExpired(env) {
  await migrate(env);
  const rows = (await env.DB.prepare(`SELECT s.id, s.key, s.user_id, COALESCE(o.share_only, 0) AS share_only FROM shares s LEFT JOIN objects o ON o.key = s.key
    WHERE s.expires > 0 AND s.expires < ? AND (s.key LIKE '%/Echo/.shared/%' OR o.share_only = 1) LIMIT 500`).bind(now()).all()).results || [];
  let copies = 0, uploads = 0, freed = 0;
  for (const r of rows) {
    await env.BUCKET.delete([`thumbs/${r.id}.jpg`, `pv/${r.id}.mp4`]);
    await env.DB.prepare("DELETE FROM shares WHERE id = ?").bind(r.id).run();
    // another link still plays it (share copies: any link left; share-only clips: a link that still works)
    const still = isShareCopy(r.key)
      ? await env.DB.prepare("SELECT 1 FROM shares WHERE key = ? LIMIT 1").bind(r.key).first()
      : !(await shareOnlyUnused(env, r.key));
    if (!still) {
      const o = (await env.BUCKET.head(r.key)) || (await liveSwap(env, r.key));   // (a swap row has .size too)
      await env.BUCKET.delete(r.key);
      await dropSwap(env, r.key);
      await env.DB.prepare("DELETE FROM objects WHERE key = ?").bind(r.key).run();
      await dropClipThumbs(env, r.user_id, [r.key]);
      await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(r.user_id).run();
      if (isShareCopy(r.key)) copies++; else uploads++;
      freed += (o && o.size) || 0;
    }
  }
  console.log("cleanup: expired links", rows.length, "share copies deleted", copies, "share-only uploads deleted", uploads, "bytes freed", freed);
  return { expired: rows.length, copies, uploads, freed };
}

// ----- cheaper storage for clips nobody watches (10 Nov 2026) -----
// R2 Infrequent Access: $0.010 per GB-month instead of $0.015, but $0.01 per GB read and 30 days minimum.
// A clip not read for TIER_IDLE_DAYS (share page plays, Echo's player / downloads via /touch; no row = never read
// since its upload) moves there; one read again 2+ times (an hour apart) within 30 days moves back to Standard.
// R2 can't change an object's class in place from a Worker: the
// object is written again (streamed inside Cloudflare, only if it didn't change meanwhile). The rewrite keeps the
// clip's date for Echo (customMetadata mtime, what rclone shows) and for the oldest-first rules (customMetadata up).
const TIER_IDLE_DAYS = 60;
const TIER_MIN_BYTES = 1e6;          // not worth it below
const TIER_RUN_BYTES = 200 * GB;     // per daily run (it carries on the next day)
const TIER_RUN_FILES = 2000;
const TIER_RUN_MS = 8 * 60 * 1000;   // cron runs may take 15 minutes
/// when the object was first uploaded (unix s): kept in customMetadata.up across rewrites
const firstUpload = (o) => Number(o.customMetadata && o.customMetadata.up) || (o.uploaded ? Math.floor(new Date(o.uploaded).getTime() / 1000) : 0);

async function setStorageClass(env, key, cls) {
  const src = await env.BUCKET.get(key);
  if (!src || !src.body) return 0;
  const up = firstUpload(src) || now();
  const meta = { ...(src.customMetadata || {}) };
  if (!meta.up) meta.up = String(up);
  if (!meta.mtime) meta.mtime = String(up);   // rclone (Echo's cloud listing) reads this as the file's date
  const { readable, writable } = new FixedLengthStream(src.size);
  // only if nobody uploaded a new version since the read (else that upload would be overwritten with the old one)
  const put = env.BUCKET.put(key, readable, { httpMetadata: src.httpMetadata, customMetadata: meta, storageClass: cls, onlyIf: { etagMatches: src.etag } });
  try {
    await src.body.pipeTo(writable);
    return (await put) ? src.size : 0;
  } catch (e) {
    console.log("tier: rewrite failed", key, e && e.message);
    return 0;
  }
}

async function tierObjects(env) {
  await migrate(env);
  const t0 = Date.now(), t = now(), idle = t - TIER_IDLE_DAYS * 86400;
  const users = (await env.DB.prepare("SELECT id FROM users").all()).results || [];
  const st = { checked: 0, toIA: 0, toStd: 0, bytesIA: 0, bytesStd: 0, stopped: false };
  outer: for (const u of users) {
    const reads = new Map((((await env.DB.prepare("SELECT key, last_read, reads, reads_since FROM objects WHERE user_id = ?").bind(u.id).all()).results) || []).map((r) => [r.key, r]));
    let cursor;
    do {
      const l = await env.BUCKET.list({ prefix: `u/${u.id}/Echo/`, cursor, limit: 1000, include: ["customMetadata"] });
      for (const o of l.objects) {
        if (Date.now() - t0 > TIER_RUN_MS || st.toIA + st.toStd >= TIER_RUN_FILES || st.bytesIA + st.bytesStd >= TIER_RUN_BYTES) { st.stopped = true; break outer; }
        st.checked++;
        if (o.size < TIER_MIN_BYTES) continue;
        const r = reads.get(o.key);
        const uploaded = o.uploaded ? Math.floor(new Date(o.uploaded).getTime() / 1000) : t;
        const last = Math.max(uploaded, (r && r.last_read) || 0);
        if (o.storageClass !== "InfrequentAccess") {
          if (last >= idle) continue;
          const n = await setStorageClass(env, o.key, "InfrequentAccess");
          if (n) {
            st.toIA++; st.bytesIA += n;
            // reads count again from now (2 reads after this move it back)
            await env.DB.prepare(`INSERT INTO objects (key, user_id, reads, reads_since) VALUES (?, ?, 0, ?)
              ON CONFLICT(key) DO UPDATE SET reads = 0, reads_since = excluded.reads_since`).bind(o.key, u.id, t).run();
          }
        } else if (r && r.reads >= 2 && r.reads_since >= t - READ_WINDOW && r.last_read >= uploaded) {
          const n = await setStorageClass(env, o.key, "Standard");
          if (n) { st.toStd++; st.bytesStd += n; }
        }
      }
      cursor = l.truncated ? l.cursor : undefined;
    } while (cursor);
  }
  console.log("tier:", JSON.stringify(st));
  return st;
}

// Share copies (Echo/.shared/…) that no link uses any more - left behind by app bugs (links forgotten
// after a delete / move) or crashes between upload and /share. Daily, a day's grace (a link being made right now
// uploads its copy first), at most 2000 deletions per run. Normal clips are never touched.
async function cleanupStrayCopies(env) {
  await migrate(env);
  const users = (await env.DB.prepare("SELECT id FROM users").all()).results || [];
  const old = Date.now() - 86400 * 1000;
  let checked = 0, deleted = 0, freed = 0;
  for (const u of users) {
    let cursor;
    let touched = false;
    do {
      const l = await env.BUCKET.list({ prefix: `u/${u.id}/Echo/.shared/`, cursor, limit: 1000 });
      for (const o of l.objects) {
        checked++;
        if (o.uploaded && o.uploaded.getTime() > old) continue;
        const used = await env.DB.prepare("SELECT 1 FROM shares WHERE key = ? LIMIT 1").bind(o.key).first();
        if (used) continue;
        await env.BUCKET.delete(o.key);
        deleted++; freed += o.size || 0; touched = true;
        if (deleted >= 2000) break;
      }
      cursor = l.truncated && deleted < 2000 ? l.cursor : undefined;
    } while (cursor);
    if (touched) await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(u.id).run();   // recount next time
    if (deleted >= 2000) break;
  }
  console.log("cleanup: stray share copies", { checked, deleted, freed });
  return { checked, deleted, freed };
}

// ----- over the plan (terms: email at least 30 days before clips above the plan are removed) -----
// A paid plan that ended leaves its clips in R2 (the developer pays for them). Daily: warn by email, remind after
// 23 days, after 30 days remove the oldest clips until the account fits its plan again (clips with a working
// share link last). Never touches accounts with a paid plan; nothing is removed unless the warning email went
// out. Freeing up space or paying again cancels it (next run / webhook).
const fmtGB = (b) => `${+(b / GB).toFixed(b < 100 * GB ? 1 : 0)} GB`;
const fmtDay = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

async function plainMail(env, to, subject, text) {
  if (!env.RESEND_KEY) { console.log("mail (no RESEND_KEY):", to, subject); return false; }
  const r = await fetch("https://api.resend.com/emails", {
    method: "POST",
    headers: { authorization: `Bearer ${env.RESEND_KEY}`, "content-type": "application/json" },
    body: JSON.stringify({ from: env.MAIL_FROM, to: [to], reply_to: env.SUPPORT_TO || "support@echoclip.link", subject, text }),
  });
  if (!r.ok) console.log("mail failed", r.status, await r.text());
  return r.ok;
}

async function enforceQuota(env) {
  await migrate(env);
  const day = 86400, t = now();
  // used_bytes is the last count; it's recounted below for every candidate
  const rows = (await env.DB.prepare("SELECT * FROM users WHERE (used_bytes > quota_bytes OR over_since > 0) AND plan != 'device' ORDER BY over_since DESC LIMIT 25").all()).results || [];
  const report = [];
  for (const u of rows) {
    const set = (sql, ...v) => env.DB.prepare(`UPDATE users SET ${sql} WHERE id = ?`).bind(...v, u.id).run();
    if (u.polar_sub) {   // paid plan running: never
      if (u.over_since) await set("over_since = 0, over_stage = 0, over_removed = 0");
      continue;
    }
    const used = await usage(env, { ...u, used_at: 0 });
    const quota = u.quota_bytes, limit = fmtGB(quota);
    if (used <= quota) {
      if (u.over_since) { await set("over_since = 0, over_stage = 0, over_removed = 0"); report.push([u.id, "back under"]); console.log("quota:", u.id, "back under the plan"); }
      continue;
    }
    if (!u.over_since) {
      const at = t + 30 * day;
      const ok = await plainMail(env, u.email, `Your Echo Cloud holds more than your ${limit} plan`,
        `Hi,\n\nYour Echo Cloud holds ${fmtGB(used)} of clips, more than your plan's ${limit} (this happens when a paid plan ends).\n\n`
        + `Nothing has been deleted. You can still watch, download, share and delete your clips - you just can't upload new ones.\n\n`
        + `On ${fmtDay(at)} we'll remove your oldest clips from Echo Cloud until you're under ${limit} (clips with a working share link go last), unless before then you:\n`
        + `- delete clips you don't need, or download the ones you want to keep (in Echo: Cloud), or\n`
        + `- pick a plan again (Echo: Settings > Cloud > Upgrade).\n\n`
        + `Clips on your PC are never touched. Questions? Just reply to this email.\n\nEcho - echoclip.link`);
      if (ok) { await set("over_since = ?, over_stage = 1, over_removed = 0", t); report.push([u.id, "warned"]); console.log("quota:", u.id, "warned", fmtGB(used), ">", limit); }
      continue;
    }
    const due = u.over_since + OVER_GRACE_DAYS * day;
    if (t < due) {
      if (u.over_stage < 2 && t >= u.over_since + OVER_REMIND_DAYS * day) {
        const ok = await plainMail(env, u.email, `Reminder: Echo Cloud removes clips on ${fmtDay(due)}`,
          `Hi,\n\nA reminder: your Echo Cloud holds ${fmtGB(used)}, more than your plan's ${limit}.\n\n`
          + `On ${fmtDay(due)} we'll remove your oldest clips until you're under ${limit}. To keep them, delete or download clips in Echo (Cloud), or pick a plan again (Settings > Cloud > Upgrade).\n\n`
          + `Clips on your PC are never touched.\n\nEcho - echoclip.link`);
        if (ok) { await set("over_stage = 2"); report.push([u.id, "reminded"]); }
      }
      continue;
    }
    if (u.over_stage < 1) continue;   // never remove without the warning email
    // remove: oldest first, clips with a working share link last
    const objs = [];
    let cursor;
    for (let page = 0; page < 200; page++) {
      const l = await env.BUCKET.list({ prefix: `u/${u.id}/`, cursor, limit: 1000, include: ["customMetadata"] });
      objs.push(...l.objects);
      if (!l.truncated) break;
      cursor = l.cursor;
    }
    const shared = new Set((((await env.DB.prepare("SELECT key FROM shares WHERE user_id = ? AND (expires = 0 OR expires > ?)").bind(u.id, t).all()).results) || []).map((r) => r.key));
    // the first upload (a storage class rewrite keeps it in customMetadata.up), not the last rewrite
    const ts = (o) => firstUpload(o);
    objs.sort((a, b) => (shared.has(a.key) - shared.has(b.key)) || (ts(a) - ts(b)));
    const keys = [];
    let left = objs.reduce((n, o) => n + o.size, 0), freed = 0;
    for (const o of objs) {
      if (left <= quota || keys.length >= OVER_DELETE_PER_RUN) break;
      keys.push(o.key); left -= o.size; freed += o.size;
    }
    if (keys.length) {
      await env.BUCKET.delete(keys);
      for (let i = 0; i < keys.length; i += 50) {
        const part = keys.slice(i, i + 50), q = part.map(() => "?").join(",");
        const ids = (((await env.DB.prepare(`SELECT id FROM shares WHERE user_id = ? AND key IN (${q})`).bind(u.id, ...part).all()).results) || []).map((r) => r.id);
        if (ids.length) {
          await env.BUCKET.delete(ids.flatMap((id) => [`thumbs/${id}.jpg`, `pv/${id}.mp4`]));
          await env.DB.prepare(`DELETE FROM shares WHERE user_id = ? AND key IN (${q})`).bind(u.id, ...part).run();
        }
        await env.DB.prepare(`DELETE FROM objects WHERE user_id = ? AND key IN (${q})`).bind(u.id, ...part).run();
        await dropClipThumbs(env, u.id, part);
      }
    }
    const removed = (u.over_removed || 0) + keys.length;
    await set("used_at = 0, over_stage = 3, over_removed = ?", removed);
    console.log("quota:", u.id, "removed", keys.length, "files,", fmtGB(freed), left <= quota ? "- now under the plan" : "- more next run");
    report.push([u.id, "removed", keys.length]);
    if (left <= quota) {
      await plainMail(env, u.email, "Echo Cloud: clips above your plan were removed",
        `Hi,\n\nAs announced, we removed ${removed} of your oldest files from Echo Cloud so it fits your plan's ${limit} again.\n\n`
        + `Clips on your PC were not touched. Want more space again? Echo: Settings > Cloud > Upgrade.\n\nEcho - echoclip.link`);
      await set("over_since = 0, over_stage = 0, over_removed = 0");
    }
  }
  return report;
}

/// Delete the account and everything in it. Big accounts take several calls: {done:false} = call again.
async function deleteAccount(req, user, env) {
  const b = await body(req);
  if (cleanEmail(b.confirm) !== user.email) return fail("Type your email address to confirm");
  if (user.polar_sub && !offPolar(user) && (user.plan_until || 0) > now())
    return fail("You still have a paid plan. Cancel it under Manage plan first - when the paid time ends you can delete the account, or email support@echoclip.link to delete it right away.", 409);
  let n = 0;
  for (let round = 0; round < 5; round++) {
    const l = await env.BUCKET.list({ prefix: `u/${user.id}/`, limit: 1000 });
    if (!l.objects.length) break;
    await env.BUCKET.delete(l.objects.map((o) => o.key));
    n += l.objects.length;
    if (!l.truncated) break;
  }
  const left = await env.BUCKET.list({ prefix: `u/${user.id}/`, limit: 1 });
  if (left.objects.length) return json({ done: false, deleted: n });
  await dropSocial(env, user.id);
  await env.BUCKET.delete(`avatars/${user.id}.jpg`);
  await lookDrop(env, user.id);   // profile background, banner, moving picture (look.js)
  await dropUserThumbs(env, user.id);   // clip card pictures (clip_thumbs.js)
  const shares = (await env.DB.prepare("SELECT id FROM shares WHERE user_id = ?").bind(user.id).all()).results || [];
  for (let i = 0; i < shares.length; i += 500) await env.BUCKET.delete(shares.slice(i, i + 500).flatMap((r) => [`thumbs/${r.id}.jpg`, `pv/${r.id}.mp4`]));
  await env.DB.batch([
    ...[roleGoes(env, user)].filter(Boolean),
    env.DB.prepare("DELETE FROM shares WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM sessions WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM codes WHERE email = ?").bind(user.email),
    env.DB.prepare("DELETE FROM uploads WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM multi WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM objects WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM swaps WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM users WHERE id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM pins WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM follows WHERE follower = ? OR followee = ?").bind(user.id, user.id),
    env.DB.prepare("DELETE FROM profiles WHERE user_id = ?").bind(user.id),
    ...["badges", "tips", "top_clips"].map((t) => env.DB.prepare(`DELETE FROM ${t} WHERE user_id = ?`).bind(user.id)),
    env.DB.prepare("UPDATE coinpays SET user_id = 'gone' WHERE user_id = ?").bind(user.id),   // the payment stays for the books, without the account
    env.DB.prepare("DELETE FROM webuse WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM mod_notes WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM suspended WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM supporters WHERE user_id = ? OR mail = ?").bind(user.id, await mailKey(user.email)),
    env.DB.prepare("DELETE FROM game_icons WHERE user_id = ?").bind(user.id),
  ]);
  // a change of email waiting for its code (the table exists once anyone asked for one)
  try { await env.DB.prepare("DELETE FROM email_change WHERE user_id = ?").bind(user.id).run(); } catch { /* no table yet */ }
  console.log("account deleted", user.id);
  return json({ done: true, deleted: n });
}

// ----- website counts for the stats page: no cookies, nothing personal kept -----
// The pages are static files, so site.js pings POST /hit {t:"view",p,r} or {t:"click",k}; downloads are counted
// in /download. Unique visitors: a scrambled code of day + IP + browser (kept 2 days in uv, only to not count anyone twice).
const BOT_UA = /bot|crawl|spider|slurp|preview|facebookexternalhit|embed|curl|wget|python|go-http|headless|lighthouse|monitor|scan/i;
const SITE_PAGES = new Set(["/", "/download", "/vs-medal", "/pricing", "/changelog", "/privacy", "/terms", "/code-signing", "/clip-games-on-linux", "/medalencoder-exe", "/low-end-pc", "/linux", "/medal-alternative", "/vs-steelseries-moments", "/compare", "/vs-obs", "/amd-adrenalin-alternative", "/nvidia-app-alternative", "/outplayed-alternative", "/xbox-game-bar-alternative", "/medal-on-linux", "/shadowplay-on-linux", "/steam-recording", "/guidelines", "/clips",
  "/features", "/help", "/guides", "/help/black-or-frozen", "/help/clip-stutters", "/help/game-name", "/help/key-does-nothing", "/help/no-sound", "/help/upload-or-link", "/help/voice-twice", "/help/where-are-my-clips", "/help/windows-protected-your-pc", "/guides/apex-legends", "/guides/clip-on-pc", "/guides/clips-for-tiktok", "/guides/counter-strike-2", "/guides/discord-without-nitro", "/guides/fortnite", "/guides/game-and-voice-apart", "/guides/genshin-impact", "/guides/gta-5-fivem", "/guides/league-of-legends", "/guides/minecraft", "/guides/overwatch-2", "/guides/roblox", "/guides/rocket-league", "/guides/star-wars-battlefront-2", "/guides/valorant"]);
// "store" = the "Get it from Microsoft" badge (12 Dec 2026)
const SITE_CLICKS = new Set(["plans", "storage", "features", "discord", "changelog", "github", "download", "store"]);
const utcDay = (t = now()) => new Date(t * 1000).toISOString().slice(0, 10);
const isBot = (req) => { const ua = req.headers.get("user-agent") || ""; return !ua || BOT_UA.test(ua); };
// counted for today in UTC and in each admin time zone (zonedays.js); unbump = one less, the row goes at 0
const bump = (env, k, n = 1, zones = ZONES) => bumpIn(env, zones, k, n);
const unbump = (env, k, zones = ZONES) => unbumpIn(env, zones, k);
async function hit(req, env) {
  const done = new Response(null, { status: 204 });
  if (isBot(req) || !(await allow(env, `hit:${netOf(req)}`, 300, 3600))) return done;
  const b = await body(req);
  if (b.t === "view") {
    let p = String(b.p || "/").split(/[?#]/)[0].replace(/\.html$/, "").replace(/\/+$/, "") || "/";
    if (p === "/index") p = "/";
    await bump(env, "view:" + (SITE_PAGES.has(p) ? p : "other"));
    await bump(env, "visitors", 1, await firstIn(env, async (d) => (await sha256(`${d}|${ipOf(req)}|${req.headers.get("user-agent")}|${env.ADMIN_KEY || "echo"}`)).slice(0, 24)));
    let ref = "";
    try { ref = new URL(String(b.r || "")).hostname.replace(/^www\./, "").slice(0, 60); } catch { /* none */ }
    if (ref && !/(^|\.)echoclip\.link$/.test(ref)) await bump(env, "ref:" + ref);
  } else if (b.t === "click" && SITE_CLICKS.has(b.k)) await bump(env, "click:" + b.k);
  // what people looked at on the Echo Premium page (interest.js), in one go
  else if (b.t === "look") {
    await bump(env, lookKeys(b).map((k) => "look:" + k));
  }
  return done;
}
// Only real clicks count, once per person per file per day (the same 5 hits on all four files in a day =
// link scanners / antivirus / prefetch, not people). Browsers mark a click on a link with Sec-Fetch-Mode "navigate";
// scanners and prefetchers don't (or send "no-cors"/"prefetch"). Anything without the header (old browser, script)
// isn't counted - better too low than made-up numbers. Also needs a real page visit first (see below).
async function countDownload(req, env, what) {
  try {
    if (isBot(req) || req.headers.get("sec-fetch-mode") !== "navigate") return;
    const pf = (req.headers.get("sec-purpose") || req.headers.get("purpose") || "").toLowerCase();
    if (pf.includes("prefetch") || pf.includes("prerender")) return;
    // downloads were ~92% of visitors (scanners that act like browsers). Count a download only when the
    // same person (IP + browser) also loaded a page with its script today or yesterday - a real visit first.
    const seen = async (day) => {
      const v = (await sha256(`${day}|${ipOf(req)}|${req.headers.get("user-agent")}|${env.ADMIN_KEY || "echo"}`)).slice(0, 24);
      return !!(await env.DB.prepare("SELECT 1 FROM uv WHERE day = ? AND h = ?").bind(day, v).first());
    };
    if (!(await seen(utcDay())) && !(await seen(utcDay(now() - 86400)))) return;
    await bump(env, "dl:" + what, 1, await firstIn(env, async (d) => (await sha256(`${d}|${ipOf(req)}|${req.headers.get("user-agent")}|dl:${what}|${env.ADMIN_KEY || "echo"}`)).slice(0, 24)));
  } catch (e) { console.log("download count error", e && e.message); }
}
// Echo apps checking for updates: every installed Echo (Windows, AppImage, tar.gz - not the Flatpak, which
// updates through flatpak) asks /update/<os>/<arch>/<version> every few hours. Counted once per computer per day:
// a scrambled code of day + IP + OS goes into uv (kept 2 days, like the website's), never the IP itself.
// Keys: app:<os> (copies that checked in that day) and appv:<os>:<version>.
// 18 Nov 2026: channel = the update channel this check was answered for (channelFor: stable / beta / dev), kept with the
// 15-day "different PCs" code so the admin page can show how many PCs use each channel
// the install number or the IP for the update check's counts (pcnum.js, 10 Dec 2026)
const pcKey = (req, env) => pcKeyOf(req, env, { migrate, allow, netOf, ipOf, sha256, utcDay });
// who = the key for one update check (pcKey), worked out once per request and shared by its counts
async function countApp(req, env, os, version, channel = "stable", who = () => pcKey(req, env)) {
  try {
    if (!UPDATE_FILES[os] || !/^\d{1,3}\.\d{1,3}\.\d{1,4}$/.test(version)) return;
    await migrate(env);
    const pcOf = await who();
    const code = async (d) => "a" + (await sha256(`${d}|${pcOf}|app:${os}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23);
    const fresh = await firstIn(env, code);
    await bump(env, "app:" + os, 1, fresh);
    await Promise.all(fresh.map((Z) => bump(env, `apph:${os}:${slotOf(Z)}`, 1, [Z])));
    // returning copies: this computer was also counted YESTERDAY - checked with yesterday's own daily
    // hash (uv keeps 2 days), so no lasting ID is stored. Sandboxes/one-off scans never show up here.
    const back = await Promise.all(fresh.map(async (Z) => { const y = Z.day(now() - 86400);
      return (await env.DB.prepare(`SELECT 1 AS x FROM uv${Z.s} WHERE day = ? AND h = ?`).bind(y, await code(y)).first()) ? Z : null; }));
    await bump(env, "appr:" + os, 1, back.filter(Boolean));
    // Versions + country (10 Nov 2026): each computer counts under its NEWEST version of the day - a computer that
    // updates moves from the old version's row to the new one (before, the first check of the day won and nobody who
    // updated showed as updated until the next day). The day's version sits in uv next to the daily hash
    // ("v<hash>:<version>|<country>", kept 2 days like the rest) - still no lasting ID, only the country is kept.
    const cc0 = String((req.cf && req.cf.country) || "").toUpperCase();
    const cc = /^[A-Z]{2}$/.test(cc0) ? cc0 : "";
    // each zone keeps its own day of this, like the counts (zonedays.js)
    await Promise.all(ZONES.map(async (Z) => { const day = Z.day(), one = [Z];
    const vk = "v" + (await sha256(`${day}|${pcOf}|appv:${os}|${env.ADMIN_KEY || "echo"}`)).slice(0, 22) + ":";
    const prev = await env.DB.prepare(`SELECT h FROM uv${Z.s} WHERE day = ? AND h LIKE ?`).bind(day, vk + "%").first();
    const asOld = (v) => (v === "2.0.72" ? "1.99.0" : v); // the 2.0.72 test build is older than 2.0.0
    // the 15-day code for "different PCs" (upc): same IP + OS = same code on every day
    const pc = "p" + (await sha256(`${pcOf}|pc:${os}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23);
    const pcRow = () => env.DB.prepare(`INSERT OR REPLACE INTO upc${Z.s} (day, h, os, ver, cc, ch) VALUES (?, ?, ?, ?, ?, ?)`).bind(day, pc, os, version, cc, channel).run();
    if (!prev) {
      await pcRow();
      await env.DB.prepare(`INSERT OR IGNORE INTO uv${Z.s} (day, h) VALUES (?, ?)`).bind(day, `${vk}${version}|${cc}`).run();
      await bump(env, `appv:${os}:${version}`, 1, one);
      if (cc) await bump(env, `appc:${os}:${version}:${cc}`, 1, one);
    } else {
      const [pv, pc] = String(prev.h).slice(vk.length).split("|");
      if (pv !== version && newer(asOld(version), asOld(pv))) {
        await env.DB.prepare(`DELETE FROM uv${Z.s} WHERE day = ? AND h = ?`).bind(day, prev.h).run();
        await env.DB.prepare(`INSERT OR IGNORE INTO uv${Z.s} (day, h) VALUES (?, ?)`).bind(day, `${vk}${version}|${cc}`).run();
        // the old version's row (and its country) goes down by one - and is removed at 0, so "Where" doesn't keep
        // showing a country nobody is on any more (11 Nov 2026: 2.0.1 showed 0 / 0 but "DK · US")
        await unbump(env, `appv:${os}:${pv}`, one); await bump(env, `appv:${os}:${version}`, 1, one);
        await pcRow();
        if (pc) await unbump(env, `appc:${os}:${pv}:${pc}`, one);
        if (cc) await bump(env, `appc:${os}:${version}:${cc}`, 1, one);
      } else if (pv === version) {
        await pcRow(); // same version again: keeps the channel current (switched in Settings without updating yet)
      }
    }
    }));
  } catch (e) { console.log("app count error", e && e.message); }
}

// Echo's performance report (perf.rs + specs.rs, 10 Nov 2026): rides along with the update check as query fields.
// Numbers + hardware model names only - nothing about the person; the PC is only told apart within one day.
// 10 Nov 2026: Echo with sv=1 also sends s_<state>=n,rn,m,mp,c,cp,rm,rc for each state it was in
// (tray / idle / active / player, perf.rs) -> one row per state. Older Echo: one row, state "mixed".
const PERF_STATES = ["tray", "idle", "active", "player"];
// Fresh start (11 Nov 2026): only reports from this version on count - older ones carried fixed problems
// (RGB theme CPU in the window, untrimmed tray memory) and made Echo look worse than it is. The old rows were deleted
// by hand. Dev builds (0.1.0) and the 2.0.72 test build never count.
// 18 Nov 2026: back to 2.0.6 - a 2.0.11-only filter hid my own ~190 h of recordings; the CPU-copy PCs (the ones that
// made the numbers look bad) are kept apart by the GPU / CPU encoder split instead (perfStats)
const PERF_MIN_VER = "2.0.6";
// 18 Nov 2026: some PCs send the encoder name with a stray "Â" before ® / © ("IntelÂ® Quick Sync ...", UTF-8 read as
// Latin-1 somewhere) - the same encoder must not show up twice
const cleanEnc = (s) => (s ? s.replace(/\u00c2(?=[\u00a9\u00ae])/g, "") : s);
async function countPerf(req, env, url, os, version) {
  try {
    const q = url.searchParams;
    if (!UPDATE_FILES[os] || !q.has("m") || !q.has("n")) return;
    if (String(version) === "2.0.72" || newer(PERF_MIN_VER, version)) return;
    const int = (k, max) => { const v = Math.round(Number(q.get(k))); return Number.isFinite(v) && v >= 0 ? Math.min(v, max) : null; };
    const str = (k) => { const v = String(q.get(k) || "").replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim().slice(0, 80); return v || null; };
    const n = int("n", 100000);
    if (!n) return;
    // without these, a script could write rows without end (D1 has a size limit: every write would fail then) and
    // fake the CPU / memory numbers. Echo reports a few times a day per PC.
    if (!(await allow(env, `perf:${netOf(req)}`, 24, 86400)) || !(await allow(env, "perf:all", Number(env.PERF_DAY_LIMIT || 50000), 86400))) return;
    await migrate(env);
    const h = "p" + (await sha256(`${utcDay()}|${ipOf(req)}|perf:${os}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23);
    const cc = String((req.cf && req.cf.country) || "").toUpperCase();
    // VRAM (12 Nov 2026, Echo 2.0.7+ on Windows): g / gp = graphics-card memory MB avg / peak (all states), v_<state>=g,gp
    // per state. Missing (Linux, older Echo) = NULL, never 0 - the averages only count rows that have it.
    const opt = (k) => (q.has(k) ? int(k, 1e6) : null);
    const pair = (k) => { const v = String(q.get(k) || "").split(",").map((x) => { const y = Math.round(Number(x)); return x !== "" && Number.isFinite(y) && y >= 0 ? Math.min(y, 1e6) : null; });
      return v.length === 2 && v.every((x) => x != null) ? v : [null, null]; };
    // [state, m, mp, c, cp, rm, rc, n, rn, g, gp]
    const rows = [];
    if (q.get("sv") === "1") {
      const lim = [100000, 100000, 1e6, 1e6, 1000, 1000, 1e6, 1000];
      for (const st of PERF_STATES) {
        const v = String(q.get("s_" + st) || "").split(",").map((x, i) => { const y = Math.round(Number(x)); return Number.isFinite(y) && y >= 0 ? Math.min(y, lim[i] ?? 0) : null; });
        if (v.length !== 8 || v.some((x) => x == null) || !v[0]) continue;
        const [sn, srn, m, mp, c, cp, rm, rc] = v;
        rows.push([st, m, mp, c, cp, rm, rc, sn, Math.min(srn, sn), ...pair("v_" + st), ...pair("e_" + st)]);
      }
    }
    if (!rows.length) rows.push(["mixed", int("m", 1e6), int("mp", 1e6), int("c", 1000), int("cp", 1000), int("rm", 1e6), int("rc", 1000), n, int("rn", 100000) || 0, opt("g"), opt("gp"), null, null]);
    const ins = env.DB.prepare(`INSERT INTO perf (at, day, h, os, ver, cpu, gpu, ram, cores, osname, res, fps, enc, m, mp, c, cp, rm, rc, n, rn, g, gp, cc, state, ce, rce, encn, xr, xj, xu, xc, xa, pdec, aud)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`);
    // 21 Nov 2026: x_<state>=rec,job,ui,cap,aud (perf.rs part_fields) - five numbers or none at all
    const parts = (st) => { const v = String(q.get("x_" + st) || "").split(",").map((x) => { const y = Math.round(Number(x)); return x !== "" && Number.isFinite(y) && y >= 0 ? Math.min(y, 1000) : null; });
      return v.length === 5 && v.every((x) => x != null) ? v : [null, null, null, null, null]; };
    const at = now(), base = [at, utcDay(), h, os, String(version).slice(0, 30), str("cpu"), str("gpu"), int("ram", 4096), int("k", 1024), str("os"), str("res"), int("fps", 1000), str("enc")];
    // ce / rce (2.0.11+) are for all states together. 18 Nov 2026: newer Echo also sends e_<state>=ce,rce per state, so
    // a state's split is its own; without it each state row carries the all-states numbers (right for "All" only)
    const ce = q.has("ce") ? int("ce", 1000) : null, rce = q.has("rce") ? int("rce", 1000) : null;
    const encn = cleanEnc(str("encn")), pdec = str("pdec"), aud = str("aud");
    await env.DB.batch(rows.map(([st, m, mp, c, cp, rm, rc, sn, srn, g, gp, se, sre]) => {
      const own = se != null ? [Math.min(se, 1000), srn ? Math.min(sre, 1000) : null] : [ce, rce];
      return ins.bind(...base, m, mp, c, cp, rm, rc, sn, srn, g, gp, /^[A-Z]{2}$/.test(cc) ? cc : null, st, ...own, encn, ...parts(st), pdec, aud);
    }));
    // 28 Nov 2026 (Echo 2.0.28+): why the graphics card's encoders failed at the recorder's start - ffmpeg's error lines,
    // paths taken out by the app (recorder.rs enc_fail_reason). Once per PC-day and text; admin "Why the graphics encoder failed"
    const encf = String(q.get("encf") || "").replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim().slice(0, 600);
    if (encf) await env.DB.prepare("INSERT OR IGNORE INTO encfail (at, day, h, os, ver, cpu, gpu, osname, enc, err) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
      .bind(at, utcDay(), h, os, String(version).slice(0, 30), str("cpu"), str("gpu"), str("os"), str("enc"), encf).run();
    // 7 Dec 2026 (Echo 2.0.48+): the worst stuttering minute of the zero-copy recorder, with the step that held it
    // (encsteps.rs) - same list, marked "slow:", so a 4K PC that pauses for seconds shows why without a log
    const slow = String(q.get("slow") || "").replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim().slice(0, 600);
    if (slow) await env.DB.prepare("INSERT OR IGNORE INTO encfail (at, day, h, os, ver, cpu, gpu, osname, enc, err) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
      .bind(at, utcDay(), h, os, String(version).slice(0, 30), str("cpu"), str("gpu"), str("os"), str("enc"), `slow: ${str("res") || "?"} ${int("fps", 1000) || "?"} fps - ${slow}`).run();
  } catch (e) { console.log("perf report error", e && e.message); }
}

// New installs (10 Nov 2026): Echo sends first=1 with its update check once per install (never again after a
// 200/204). Counted as inst:<os> in stats (never pruned, so SUM = all-time total); uv only stops a retry counting twice.
async function countInstall(req, env, os, version, who = () => pcKey(req, env)) {
  try {
    if (!UPDATE_FILES[os] || !/^\d{1,3}\.\d{1,3}\.\d{1,4}$/.test(version)) return;
    const pcOf = await who();
    await bump(env, "inst:" + os, 1, await firstIn(env, async (d) => "i" + (await sha256(`${d}|${pcOf}|inst:${os}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23)));
  } catch (e) { console.log("install count error", e && e.message); }
}
// admin page: all-time installs + new ones in the last 1 / 7 / 30 days (UTC days, today included)
async function installStats(env) {
  try {
    const r = (await env.DB.prepare(`SELECT SUM(n) AS total, SUM(CASE WHEN k = 'inst:windows' THEN n ELSE 0 END) AS windows,
        SUM(CASE WHEN k = 'inst:linux' THEN n ELSE 0 END) AS linux, SUM(CASE WHEN day >= ? THEN n ELSE 0 END) AS d1,
        SUM(CASE WHEN day >= ? THEN n ELSE 0 END) AS d7, SUM(CASE WHEN day >= ? THEN n ELSE 0 END) AS d30
      FROM stats WHERE k LIKE 'inst:%'`).bind(utcDay(), utcDay(now() - 6 * 86400), utcDay(now() - 29 * 86400)).first()) || {};
    return { total: r.total || 0, windows: r.windows || 0, linux: r.linux || 0, d1: r.d1 || 0, d7: r.d7 || 0, d30: r.d30 || 0 };
  } catch (e) { console.log("install stats error", e && e.message); return null; }
}

// admin page: Echo's CPU / memory on real PCs, last 30 days. Averages are weighted by minutes measured.
// perf-states: the same totals + tables per state too (by_state.tray / idle / active / player / mixed = older Echo).
// 18 Nov 2026: split by encoder: path "gpu" = the graphics card's own encoder
// (zero-copy, plus minutes with no recording), "cpu" = the recorder's CPU fallbacks (ffmpeg's CPU copy into a vendor
// encoder, or the software x264 encoder) - both have "(CPU copy)" in enc (specs.rs).
// 21 Nov 2026: the CPU parts of rows from newer Echo (x_<state>), averaged over only those rows: all, Echo's own process,
// its window thread, capture + encoder thread, audio mixer, recorder helpers, other jobs (admin.js "parts" line)
const PARTS = [["p_all", "c"], ["p_own", "ce"], ["p_ui", "xu"], ["p_cap", "xc"], ["p_aud", "xa"], ["p_rec", "xr"], ["p_job", "xj"]];
// Graphics cards with no video encoder at all (made without one): Echo can only use the CPU there, so the admin alert
// skips them. AMD Navi 24 (RX 6300 / 6400 / 6500 XT), NVIDIA GT 1030. Only cards that are sure; laptop chips (MX ...)
// usually sit next to Intel / AMD graphics that do have one, so those stay in the alert.
const NO_ENCODER_GPUS = ["RX 6300", "RX 6400", "RX 6500", "GT 1030"];
async function perfStats(env, path = "gpu") {
  try {
    await migrate(env);
    const from = utcDay(now() - 29 * 86400);
    const agg = `COUNT(DISTINCT day || h) AS pcs, SUM(n) AS mins, SUM(rn) AS rmins,
      ROUND(SUM(c * n) * 1.0 / NULLIF(SUM(n), 0) / 10, 2) AS cpu, ROUND(SUM(m * n) * 1.0 / NULLIF(SUM(n), 0)) AS mem,
      ROUND(SUM(rc * rn) * 1.0 / NULLIF(SUM(rn), 0) / 10, 2) AS rcpu, ROUND(SUM(rm * rn) * 1.0 / NULLIF(SUM(rn), 0)) AS rmem,
      ROUND(MAX(cp) / 10.0, 1) AS cpu_peak, MAX(mp) AS mem_peak,
      ROUND(SUM(g * n) * 1.0 / NULLIF(SUM(CASE WHEN g IS NOT NULL THEN n END), 0)) AS vram, MAX(gp) AS vram_peak,
      ROUND(SUM(ce * n) * 1.0 / NULLIF(SUM(CASE WHEN ce IS NOT NULL THEN n END), 0) / 10, 2) AS cpu_self,
      ROUND(SUM(CASE WHEN ce IS NOT NULL THEN c * n END) * 1.0 / NULLIF(SUM(CASE WHEN ce IS NOT NULL THEN n END), 0) / 10, 2) AS cpu_split,
      ROUND(SUM(rce * rn) * 1.0 / NULLIF(SUM(CASE WHEN rce IS NOT NULL THEN rn END), 0) / 10, 2) AS rcpu_self,
      ROUND(SUM(CASE WHEN rce IS NOT NULL THEN rc * rn END) * 1.0 / NULLIF(SUM(CASE WHEN rce IS NOT NULL THEN rn END), 0) / 10, 2) AS rcpu_split,
      ${PARTS.map(([k, col]) => `ROUND(SUM(CASE WHEN xr IS NOT NULL THEN ${col} * n END) * 1.0 / NULLIF(SUM(CASE WHEN xr IS NOT NULL THEN n END), 0) / 10, 2) AS ${k}`).join(", ")}`;
    const ramBucket = "CASE WHEN ram IS NULL THEN NULL WHEN ram < 12 THEN 'under 12 GB' WHEN ram < 24 THEN '16 GB' WHEN ram < 48 THEN '32 GB' ELSE '64 GB+' END";
    const cols = { gpu: "gpu", cpu: "cpu", enc: "enc", os: "osname", ver: "ver", ram: ramBucket, res: "res || ' @ ' || fps" };
    // 17 Nov 2026: PCs whose recorder fell back to ffmpeg's CPU copy (specs.rs adds "(CPU copy)" to the encoder name)
    // cost far more CPU - kept apart from the zero-copy numbers; the "Capture path" table shows both side by side.
    const NEW = "";
    const GPU = (path === "cpu" ? "AND enc LIKE '%(CPU copy)%'" : "AND (enc IS NULL OR enc NOT LIKE '%(CPU copy)%')") + NEW;
    const pathCol = "CASE WHEN enc LIKE '%(CPU copy)%' THEN 'CPU copy fallback' WHEN enc IS NULL OR enc = '' THEN 'Not recording / unknown' ELSE 'Zero-copy GPU' END";
    // one round trip: per table the all-states rows + the per-state rows, then the totals
    const qs = [];
    for (const col of Object.values(cols)) {
      qs.push(env.DB.prepare(`SELECT ${col} AS k, ${agg} FROM perf WHERE day >= ? ${GPU} GROUP BY ${col} ORDER BY pcs DESC, mins DESC LIMIT 20`).bind(from));
      qs.push(env.DB.prepare(`SELECT state AS st, ${col} AS k, ${agg} FROM perf WHERE day >= ? ${GPU} GROUP BY state, ${col}`).bind(from));
    }
    qs.push(env.DB.prepare(`SELECT ${agg} FROM perf WHERE day >= ? ${GPU}`).bind(from));
    qs.push(env.DB.prepare(`SELECT state AS st, ${agg} FROM perf WHERE day >= ? ${GPU} GROUP BY state`).bind(from));
    qs.push(env.DB.prepare(`SELECT at, os, ver, cpu, gpu, ram, cores, osname, res, fps, enc, m, mp, c, cp, rm, rc, n, rn, g, gp, cc, state, ce, rce, encn, xr, xj, xu, xc, xa, pdec, aud FROM perf WHERE 1 ${GPU} ORDER BY at DESC, rowid LIMIT 40`));
    // then the capture paths side by side (every 2.0.11+ row), then each PC-day's CPU (this path) for the typical-PC median
    qs.push(env.DB.prepare(`SELECT ${pathCol} AS k, ${agg} FROM perf WHERE day >= ?${NEW} GROUP BY k ORDER BY pcs DESC`).bind(from));
    qs.push(env.DB.prepare(`SELECT SUM(c * n) * 1.0 / NULLIF(SUM(n), 0) / 10 AS cpu, SUM(rc * rn) * 1.0 / NULLIF(SUM(rn), 0) / 10 AS rcpu FROM perf WHERE day >= ? ${GPU} GROUP BY day || h`).bind(from));
    // the admin Overview's "software encoder" alert (26 Nov 2026): only PC-days that could have had a graphics
    // encoder - cards that have none at all (NO_ENCODER_GPUS) are left out, nothing can be done for them
    qs.push(env.DB.prepare(`SELECT COUNT(DISTINCT day || h) AS pcs FROM perf WHERE day >= ? AND enc LIKE '%x264%'
      AND NOT (${NO_ENCODER_GPUS.map(() => "COALESCE(gpu, '') LIKE ?").join(" OR ")})`).bind(from, ...NO_ENCODER_GPUS.map((g) => `%${g}%`)));
    // 28 Nov 2026: why the graphics encoder failed (Echo 2.0.28+), the same text on several PCs counted together
    qs.push(env.DB.prepare(`SELECT gpu, cpu, enc, err, COUNT(DISTINCT day || h) AS pcs, MAX(at) AS at, MAX(ver) AS ver, MAX(osname) AS osname
      FROM encfail WHERE day >= ? GROUP BY gpu, err ORDER BY at DESC LIMIT 40`).bind(from));
    // 7 Dec 2026: PCs that use over 1 % CPU in the tray (an hour measured at least), the heaviest first - every number
    // of the report, so a heavy setup shows why without the player sending a log (admin "Heavy in the tray")
    qs.push(env.DB.prepare(`SELECT at, os, ver, cpu, gpu, ram, cores, osname, res, fps, enc, m, mp, c, cp, rm, rc, n, rn, g, gp, cc, state, ce, rce, encn, xr, xj, xu, xc, xa, pdec, aud
      FROM perf WHERE day >= ? AND state = 'tray' AND c >= 10 AND n >= 60 ORDER BY c DESC LIMIT 40`).bind(from));
    const res = (await env.DB.batch(qs)).map((r) => (r && r.results) || []);
    const median = (xs) => { const v = xs.filter((x) => x != null).sort((a, b) => a - b); if (!v.length) return null;
      const m = v.length >> 1; return Math.round((v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2) * 100) / 100; };
    const b = Object.keys(cols).length * 2; // the totals etc. come after the per-column tables
    const out = { total: res[b][0] || {}, from, min_ver: PERF_MIN_VER, enc_path: path, states: ["tray", "idle", "active", "player", "mixed"], by_state: {}, recent: res[b + 2],
      path: res[b + 3], median_cpu: median(res[b + 4].map((r) => r.cpu)), median_rcpu: median(res[b + 4].map((r) => r.rcpu)),
      soft_fixable: Number((res[b + 5][0] || {}).pcs || 0), enc_fails: res[b + 6], tray_heavy: res[b + 7] };
    for (const t of res[b + 1]) out.by_state[t.st || "mixed"] = { total: t };
    Object.keys(cols).forEach((name, i) => {
      out[name] = res[i * 2];
      for (const r of res[i * 2 + 1]) {
        const s = out.by_state[r.st || "mixed"] || (out.by_state[r.st || "mixed"] = { total: {} });
        (s[name] = s[name] || []).push(r);
      }
      for (const s of Object.values(out.by_state)) if (s[name]) s[name] = s[name].sort((a, b) => b.pcs - a.pcs || b.mins - a.mins).slice(0, 20);
    });
    return out;
  } catch (e) { console.log("perf stats error", e && e.message); return null; }
}
// what the update check answered, once per computer per day and answer: upd:offered (got an update offer) or
// upd:<reason> for "no update" although they're not on the newest (stale = the server's GitHub lookup was behind,
// paused / hidden / internal = the developer's choice, no-signature / no-release = a broken release)
async function countUpdAnswer(req, env, os, why) {
  try {
    await bump(env, `upd:${why}`, 1, await firstIn(env, async (d) => "u" + (await sha256(`${d}|${ipOf(req)}|upd:${os}:${why}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23)));
  } catch (e) { console.log("update answer count error", e && e.message); }
}
async function cleanupStats(env) {
  await env.DB.prepare("DELETE FROM uv WHERE day < ?").bind(utcDay(now() - 2 * 86400)).run();
  await env.DB.prepare("DELETE FROM upc WHERE day < ?").bind(utcDay(now() - 15 * 86400)).run().catch(() => { });
  await cleanupZones(env, now());
  // pins of share links that were removed or expired
  await env.DB.prepare("DELETE FROM pins WHERE share_id NOT IN (SELECT id FROM shares WHERE expires = 0 OR expires > ?)").bind(now()).run();
}
// span = days of daily numbers (29 Nov 2026: the admin page's date bar pages back); keys stay today / 7 / 30 days
async function siteStats(env, span = 30, Z = ZONES[0]) {
  const n = Math.max(30, span), days = [...Array(n)].map((_, i) => Z.day(now() - (n - 1 - i) * 86400)); // oldest .. today
  const rows = await rowsIn(env, Z, "stats", "day, k, n", days[0]);
  const keys = {}; // key -> [today, 7 days, 30 days]
  // 18 Nov 2026: downloads per platform too (dlw = Windows installer + zip, dll = Linux AppImage / tar.gz / Flatpak) for the admin chart
  const daily = days.map((day) => ({ day, visitors: 0, views: 0, downloads: 0, dlw: 0, dll: 0 }));
  const at = new Map(days.map((d, i) => [d, i]));
  for (const r of rows) {
    const i = at.get(r.day);
    if (i === undefined) continue;
    const age = n - 1 - i;
    if (age < 30) {
      const a = keys[r.k] || (keys[r.k] = [0, 0, 0]);
      if (age < 1) a[0] += r.n;
      if (age < 7) a[1] += r.n;
      a[2] += r.n;
    }
    if (r.k === "visitors") daily[i].visitors += r.n;
    else if (r.k.startsWith("view:")) daily[i].views += r.n;
    else if (r.k.startsWith("dl:")) { daily[i].downloads += r.n; daily[i][r.k.startsWith("dl:windows") ? "dlw" : "dll"] += r.n; }
  }
  return { keys, daily, looks: LOOKS, first: rows.reduce((a, r) => (!a || r.day < a ? r.day : a), null) };
}

// ----- light profiles: echoclip.link/u/<handle> (name, picture, bio, colour, pinned clips, followers) -----
// Uses the Echo Cloud account. Follower lists name only people who said yes (followers.js); the rest are counted. No feeds.
const HANDLE_RE = /^[a-z0-9_]{3,20}$/;
const RESERVED = new Set(["admin", "administrator", "echo", "echoclip", "echocloud", "support", "help", "api", "www", "staff", "mod",
  "moderator", "official", "team", "root", "system", "discord", "download", "downloads", "pricing", "privacy", "terms", "changelog",
  "settings", "profile", "profiles", "login", "signin", "signup", "account", "billing", "null", "undefined", "me", "you", "kimbo"]);
const PIN_MAX = 6;
const cleanText = (t, max) => String(t || "").replace(/[\u0000-\u0008\u000b-\u001f\u007f‪-‮⁦-⁩]/g, "").replace(/\s+\n/g, "\n").trim().slice(0, max);
const cleanColor = (c) => (/^#[0-9a-f]{6}$/i.test(String(c || "")) ? String(c).toLowerCase() : "#7c5cff");
const avatarUrl = (origin, p) => (p && p.avatar ? `${origin}/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "");
async function profileOf(env, userId) {
  return env.DB.prepare("SELECT * FROM profiles WHERE user_id = ?").bind(userId).first();
}
function publicProfile(origin, p, extra = {}) {
  return { handle: p.handle, name: p.name || p.handle, bio: p.bio || "", color: p.color || "#7c5cff", avatar: avatarUrl(origin, p),
    url: `${origin}/u/${p.handle}`, ...extra };
}
/// the address the way the supporters table keeps it
const mailKey = (email) => sha256("supporter:" + canonEmail(String(email || "").toLowerCase()));
const supporter = async (env, user) => supporterOf(env, user, user.email ? await mailKey(user.email) : "");
/// Echo Premium's profile perks: any plan (a 100 % code too), the admin, the moderation team (mods and helpers, 3 Dec
/// 2026) and testers (the Tester badge, 21 Dec 2026). A payment without a plan running gives nothing (the Early Premium and year badges stay, see badges.js).
/// Cloud space and the link extras stay with the plan.
const perks = async (env, user) => premium(env, user) || !!(await teamLevel(env, user.id)) || (await isTester(env, user.id));
/// views of all clips somebody shares, and how many there are
const viewsOf = (env, userId, t) => env.DB.prepare("SELECT COUNT(*) AS n, SUM(views) AS views FROM shares WHERE user_id = ? AND kind != 'image' AND hidden = 0 AND (expires = 0 OR expires > ?)").bind(userId, t).first();
async function profileMe(user, env, origin) {
  const p = await profileOf(env, user.id);
  const sup = await supporter(env, user), pro = await perks(env, user);
  const t = now();
  const shares = ((await env.DB.prepare(`SELECT s.id, s.title, s.key, s.created, s.expires, s.thumb, s.dur, s.hidden, s.hidden_why, s.slug, s.pw, s.max_views, s.opens, s.public, s.likes, s.comments, s.game, p.pos FROM shares s
      LEFT JOIN pins p ON p.share_id = s.id AND p.user_id = s.user_id
      WHERE s.user_id = ? AND (s.expires = 0 OR s.expires > ?) ORDER BY s.created DESC LIMIT 200`).bind(user.id, t).all()).results) || [];
  const following = ((await env.DB.prepare(`SELECT p.* FROM follows f JOIN profiles p ON p.user_id = f.followee
      WHERE f.follower = ? ORDER BY f.created DESC LIMIT 500`).bind(user.id).all()).results) || [];
  const fc = await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(user.id).first();
  const total = await viewsOf(env, user.id, t);
  const paused = await suspension(env, user.id);
  return json({
    ...(paused ? { paused: suspendedText(paused) } : {}),
    profile: p ? publicProfile(origin, p, { color2: p.color2 || "", ring: !!p.ring, created: p.created, badges: await badgesOf(env, p, sup) }) : null,
    supporter: pro, premium: pro, supporter_since: sup.since, discord: discordOf(env, user), views: (total && total.views) || 0, clips: (total && total.n) || 0,
    followers: (fc && fc.n) || 0,
    following: following.map((f) => publicProfile(origin, f)),
    shares: shares.map((x) => ({ id: x.id, title: x.title || x.key.split("/").pop().replace(/\.mp4$/i, ""), game: x.game || "", created: x.created, expires: x.expires,
      // a locked link's picture is locked too (403), so Echo shows its own copy of the picture instead
      thumb: x.thumb && !x.pw && !(x.max_views > 0) ? `${origin}/s/${x.id}.jpg` : "", dur: x.dur || 0, pinned: x.pos != null, url: `${origin}/s/${x.slug || x.id}`, ...(x.hidden ? { hidden: x.hidden_why || "Taken down" } : {}),
      // what's set on echoclip.link/links, so Echo can show it on the link: a name, a password, views left, on the Community page
      name: x.slug || "", password: !!x.pw, views_left: x.max_views > 0 ? Math.max(0, x.max_views - (x.opens || 0)) : null,
      public: x.public || 0, likes: x.likes || 0, comments: x.comments || 0,
      // 10 Nov 2026: the clip's cloud key, so the app can show its own picture when the share has none (owner only)
      key: x.key })),
    pin_max: pro ? PINS_PREMIUM : PIN_MAX,
    ...(p ? { look: lookMe(p) } : {}),
  });
}
/// GET /account: who's signed in on the website, for the menu in the header; ?u=<@name> also says whether they follow that person
async function account(req, user, env, url) {
  const p = await profileOf(env, user.id), mod = await modFrom(req, env);
  const open = mod ? await env.DB.prepare("SELECT COUNT(DISTINCT kind || target) AS n FROM reports WHERE status = 'open'").first() : null;
  const u = handleOf(url.searchParams.get("u"));
  const f = u ? await env.DB.prepare("SELECT 1 AS x FROM follows f JOIN profiles p ON p.user_id = f.followee WHERE f.follower = ? AND p.handle = ?").bind(user.id, u).first() : null;
  const bl = u ? await env.DB.prepare("SELECT 1 AS x FROM blocks b JOIN profiles p ON p.user_id = b.blocked WHERE b.user_id = ? AND p.handle = ?").bind(user.id, u).first() : null;
  return json({ clips: await enough(env), email: user.email, name: (p && (p.name || p.handle)) || "", handle: (p && p.handle) || "", color: cleanColor(p && p.color), fask: askLists(p), inlists: !!(p && p.fshow === 1),
    avatar: p && p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "", level: mod ? (mod.label === "admin" ? "admin" : mod.level) : "", admin: isStaffAdmin(mod), open: (open && open.n) || 0, ...(u ? { follows: !!f, blocked: !!bl } : {}),
    // the menu's Echo Premium row: the plan's size, and the day it stops when it won't renew
    ...(premium(env, user) ? { plan: /^[0-9.]+ [GT]B$/.test(user.plan) ? user.plan : "on", ends: me(user, 0).ends } : {}) });
}
async function profileSave(req, user, env, origin) {
  if (!(await allow(env, `prof:${user.id}`, 40, 3600))) return fail("Slow down a little - try again in a while", 429);
  const b = await body(req);
  const handle = String(b.handle || "").trim().toLowerCase().replace(/^@/, "");
  if (!HANDLE_RE.test(handle)) return fail("Your @name needs 3-20 letters, numbers or _");
  const paused = await suspension(env, user.id);
  if (paused) return fail(suspendedText(paused), 403);
  const old = await profileOf(env, user.id);
  // a reserved @name given by the admin can be kept when saving other changes
  const mine = old && old.handle === handle;
  if (!mine && (RESERVED.has(handle) || (await env.DB.prepare("SELECT 1 AS x FROM banned_handles WHERE handle = ?").bind(handle).first())))
    return fail("That @name is reserved - pick another");
  const taken = await env.DB.prepare("SELECT user_id FROM profiles WHERE handle = ?").bind(handle).first();
  if (taken && taken.user_id !== user.id) return fail("That @name is taken - pick another", 409);
  const name = cleanText(b.name, 32) || handle, bio = cleanText(b.bio, 160), color = cleanColor(b.color), t = now();
  const no = await checkProfile(env, { handle, old: mine, name, bio });
  if (no) return fail(no);
  if (old) await env.DB.prepare("UPDATE profiles SET handle = ?, name = ?, bio = ?, color = ?, updated = ? WHERE user_id = ?").bind(handle, name, bio, color, t, user.id).run();
  // reports follow somebody who changes their @name
  if (old && !mine) await env.DB.prepare("UPDATE reports SET target = ? WHERE kind = 'u' AND target = ?").bind(handle, old.handle).run();
  if (!old) await env.DB.prepare("INSERT INTO profiles (user_id, handle, name, bio, color, avatar, created, updated, fshow) VALUES (?, ?, ?, ?, ?, 0, ?, ?, 1)").bind(user.id, handle, name, bio, color, t, t).run();
  // the second banner colour and the ring come with Echo Premium
  if (b.color2 !== undefined || b.ring !== undefined) {
    const pro = await perks(env, user);
    const c2 = pro && /^#[0-9a-f]{6}$/i.test(String(b.color2 || "")) ? String(b.color2).toLowerCase() : "";
    // only what was sent changes: the website's Customise page leaves the ring to the theme (POST /profile/look)
    if (b.color2 !== undefined) await env.DB.prepare("UPDATE profiles SET color2 = ? WHERE user_id = ?").bind(c2, user.id).run();
    if (b.ring !== undefined) await env.DB.prepare("UPDATE profiles SET ring = ? WHERE user_id = ?").bind(pro && b.ring ? 1 : 0, user.id).run();
  }
  return json({ ok: true, profile: publicProfile(origin, await profileOf(env, user.id)) });
}
async function profileAvatar(req, user, env, origin) {
  const p = await profileOf(env, user.id);
  if (!p) return fail("Make your profile first");
  const paused = await suspension(env, user.id);
  if (paused) return fail(suspendedText(paused), 403);
  if (!(await allow(env, `avatar:${user.id}`, 20, 3600))) return fail("Slow down a little - try again in a while", 429);
  const b = await body(req);
  if (b.remove) {
    await env.BUCKET.delete(`avatars/${user.id}.jpg`);
    await env.DB.prepare("UPDATE profiles SET avatar = 0 WHERE user_id = ?").bind(user.id).run();
    return json({ ok: true, avatar: "" });
  }
  let bytes;
  try { bytes = Uint8Array.from(atob(String(b.img || "")), (c) => c.charCodeAt(0)); } catch { return fail("That picture didn't come through"); }
  if (bytes.length < 100 || bytes.length > 300000 || bytes[0] !== 0xff || bytes[1] !== 0xd8) return fail("That picture didn't come through");
  await env.BUCKET.put(`avatars/${user.id}.jpg`, bytes, { httpMetadata: { contentType: "image/jpeg" } });
  const v = picNo(p.avatar);
  await env.DB.prepare("UPDATE profiles SET avatar = ?, updated = ? WHERE user_id = ?").bind(v, now(), user.id).run();
  return json({ ok: true, avatar: avatarUrl(origin, { ...p, avatar: v }) });
}
async function profilePin(req, user, env) {
  const b = await body(req), id = String(b.id || "");
  const paused = await suspension(env, user.id);
  if (paused && b.on) return fail(suspendedText(paused), 403);
  const s = await env.DB.prepare("SELECT id, gate FROM shares WHERE id = ? AND user_id = ? AND hidden = 0").bind(id, user.id).first();
  if (!s) return fail("That share link isn't yours or is gone", 404);
  if (b.on && s.gate) return fail("That clip's link has a password or a number of views, so it can't be on your profile");
  if (!b.on) { await env.DB.prepare("DELETE FROM pins WHERE user_id = ? AND share_id = ?").bind(user.id, id).run(); return json({ ok: true }); }
  const c = await env.DB.prepare(`SELECT COUNT(*) AS n, MAX(p.pos) AS m FROM pins p JOIN shares s ON s.id = p.share_id
      WHERE p.user_id = ? AND (s.expires = 0 OR s.expires > ?)`).bind(user.id, now()).first();
  const max = (await perks(env, user)) ? PINS_PREMIUM : PIN_MAX;
  if ((c.n || 0) >= max) return fail(`You can pin up to ${max} clips - unpin one first`);
  await env.DB.prepare("INSERT OR IGNORE INTO pins (user_id, share_id, pos) VALUES (?, ?, ?)").bind(user.id, id, (c.m || 0) + 1).run();
  return json({ ok: true });
}
async function followSet(req, user, env, origin) {
  if (!(await allow(env, `follow:${user.id}`, 120, 3600))) return fail("Slow down a little - try again in a while", 429);
  const b = await body(req), handle = String(b.handle || "").trim().toLowerCase().replace(/^@/, "").replace(/^.*\/u\//, "").replace(/\/.*$/, "");
  const p = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handle).first();
  if (!p) return fail(`Nobody is called @${handle || "?"} on Echo`, 404);
  if (p.user_id === user.id) return fail("That's you!");
  if (b.on !== false && (await env.DB.prepare("SELECT 1 AS x FROM blocks WHERE (user_id = ?1 AND blocked = ?2) OR (user_id = ?2 AND blocked = ?1)").bind(p.user_id, user.id).first())) return fail("You can't follow @" + handle, 403);
  if (b.on === false) await env.DB.prepare("DELETE FROM follows WHERE follower = ? AND followee = ?").bind(user.id, p.user_id).run();
  else await env.DB.prepare("INSERT OR IGNORE INTO follows (follower, followee, created) VALUES (?, ?, ?)").bind(user.id, p.user_id, now()).run();
  return json({ ok: true, profile: publicProfile(origin, p) });
}
async function profileDelete(user, env) {
  await dropSocial(env, user.id);
  await env.BUCKET.delete(`avatars/${user.id}.jpg`);
  await lookDrop(env, user.id);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM pins WHERE user_id = ?").bind(user.id),
    env.DB.prepare("DELETE FROM follows WHERE follower = ? OR followee = ?").bind(user.id, user.id),
    env.DB.prepare("DELETE FROM profiles WHERE user_id = ?").bind(user.id),
  ]);
  return json({ ok: true });
}
async function avatarFile(env, handle) {
  const p = await env.DB.prepare("SELECT user_id, avatar FROM profiles WHERE handle = ?").bind(handle).first();
  const o = p && p.avatar ? await env.BUCKET.get(`avatars/${p.user_id}.jpg`) : null;
  if (!o) return new Response("no picture", { status: 404 });
  return new Response(o.body, { headers: { "content-type": "image/jpeg", "cache-control": "public, max-age=31536000, immutable", "x-content-type-options": "nosniff" } });
}

/// every badge as a small icon, for the line "by ..." on a share page (the same ones the profile shows)
async function smallBadges(env, prof) {
  if (!prof) return "";
  const owner = await env.DB.prepare("SELECT id, email, polar_sub, sub_cents, plan_until FROM users WHERE id = ?").bind(prof.user_id).first();
  if (!owner) return "";
  const sup = await supporter(env, owner);
  return (await badgesOf(env, prof, sup)).map((m) => badgeHtml1(m, sup.since, prof.created)).join("");
}

/// echoclip.link/u/<handle>: the public profile page
/// black or white, whichever reads better on this colour
// text on the page colour: the Echo app's rule (theme.js onColour)
const inkOn = (hex) => onColour(hex);
async function profilePage(req, env, handle) {
  const p = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handle).first();
  if (!p) return notFound(req, env);
  const paused = await suspension(env, p.user_id);
  if (paused && paused.hide) return notFound(req, env);
  const origin = new URL(req.url).origin, t = now();
  const fc = await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(p.user_id).first();
  const pins = ((await env.DB.prepare(`SELECT s.* FROM pins x JOIN shares s ON s.id = x.share_id
      WHERE x.user_id = ? AND s.user_id = x.user_id AND s.hidden = 0 AND s.gate IS NULL AND (s.expires = 0 OR s.expires > ?) ORDER BY x.pos LIMIT ?`).bind(p.user_id, t, PINS_PREMIUM).all()).results) || [];
  const owner = await env.DB.prepare("SELECT id, email, polar_sub, sub_cents, plan_until FROM users WHERE id = ?").bind(p.user_id).first();
  const sup = owner ? await supporter(env, owner) : { on: false, since: 0, early: false }, pro = !!owner && (await perks(env, owner));
  if (!pro) pins.length = Math.min(pins.length, PIN_MAX);
  const marks = await badgesOf(env, p, sup);
  const total = await viewsOf(env, p.user_id, t);
  const color2 = pro && p.color2 ? cleanColor(p.color2) : "", ring = pro && p.ring;
  const short = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1).replace(/\.0$/, "")}M` : n >= 10000 ? `${Math.round(n / 1000)}k` : n >= 1000 ? `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k` : String(n));
  const since = new Date(p.created * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
  const badgeHtml = marks.map((m) => badgeHtml1(m, sup.since, p.created)).join("");
  const color = cleanColor(p.color), ink = inkOn(color), name = p.name || p.handle, followers = (fc && fc.n) || 0;
  const av = p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "";
  const face = av ? `<img class="av" src="${av}" alt="">` : `<span class="av">${esc(name[0].toUpperCase())}</span>`;
  const avatar = `<span class="ring">${face}</span>`;
  const len = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
  // the featured clip isn't shown twice
  const cardsOf = (skip) => pins.filter((s) => s.id !== skip).map((s) => {
    const title = (s.title || s.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Clip", game = shareGame(s);
    return `<a class="clip" href="/s/${s.id}"><span class="th">${s.thumb ? `<img src="/s/${s.id}.jpg" alt="" loading="lazy">` : ""}<span class="play"><svg viewBox="0 0 24 24"><path d="M8.7 5.5v13l11-6.5z"/></svg></span>${s.dur ? `<b>${len(s.dur)}</b>` : ""}</span>
<span class="ct"><strong data-raw>${esc(title)}</strong>${game ? `<small>${esc(game)}</small>` : ""}</span></a>`;
  }).join("");
  const ask = clipAsk(new URL(req.url)), got = await clipsOf(env, p.user_id, ask), open = got.rows, byGame = new Map(await gamesOf(env, p.user_id, t)), nClips = await clipCount(env, p.user_id, t);
  // two buttons on the Clips row (21 Dec 2026): one opens every game as a chip with its icon, one sorts the clips
  const topGames = [...byGame].sort((a, b) => b[1] - a[1]), gIcons = await Promise.all(topGames.map(([g]) => gameIconOf(env, g)));
  const svg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`, DOWN = svg("M6 9l6 6 6-6"), TICK = svg("M5 12.5l4.5 4.5L19 7.5");
  const PAD = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7.5 7h9a5.5 5.5 0 0 1 5.2 7.3l-.9 2.6a2.2 2.2 0 0 1-3.7.7L15 15.5H9l-2.1 2.1a2.2 2.2 0 0 1-3.7-.7l-.9-2.6A5.5 5.5 0 0 1 7.5 7z M8 9.8v3.4 M6.3 11.5h3.4 M15.5 11h.1 M17.5 12.5h.1"/></svg>';
  // up to 5 games the chips stand in a row under the heading, one click each; with more, they sit behind the game button
  const gameChips = `<div class="gm" id="gm"><button${ask.g ? "" : ' class="on"'} data-g="" type="button">All games</button>${topGames.map(([g, n], i) => `<button data-g="${esc(g)}"${g === ask.g ? ' class="on"' : ""} type="button">${gIcons[i] ? `<img src="/g/${esc(gIcons[i])}.png" alt="">` : `<i aria-hidden="true">${esc(g.trim().charAt(0).toUpperCase())}</i>`}${esc(g)} <em>${n}</em></button>`).join("")}</div>`;
  const gameDD = byGame.size > 5 ? `<div class="dd"><button class="ddb" id="gmb" type="button" aria-haspopup="true" aria-expanded="false" aria-label="Show the clips of one game"><span class="ddl">${PAD}</span>${DOWN}</button><div class="ddm" hidden><p>Games</p>${gameChips}</div></div>` : "";
  const sortDD = open.length > 1 ? `<div class="dd"><button class="ddb" type="button" aria-haspopup="true" aria-expanded="false" aria-label="Sort the clips">${svg("M4 6h16 M7 12h10 M10 18h4")}${DOWN}</button><div class="ddm" id="srt" hidden>${[["new", "Newest"], ["old", "Oldest"], ["likes", "Likes"], ["views", "Views"]].map(([k, w], i) => `<button data-s="${k}" type="button"${k !== ask.s ? "" : ' class="on"'}>${w}${TICK}</button>`).join("")}</div></div>` : "";
  // each clip's game with its icon under the title (21 Dec 2026)
  const gIconOf = (g) => { const i = g ? topGames.findIndex(([x]) => x === g) : -1; return !g ? "" : i >= 0 && gIcons[i] ? `<img class="cgi" src="/g/${esc(gIcons[i])}.png" alt="">` : `<i class="cgi" aria-hidden="true">${esc(g.trim().charAt(0).toUpperCase())}</i>`; };
  const chips = (gameDD || sortDD ? `<div class="ctools">${gameDD}${sortDD}</div>` : "") + (byGame.size > 1 && byGame.size <= 5 ? gameChips.replace('class="gm"', 'class="gm inl"') : "");
  const clipCards = open.map((s) => clipCard(s, true).replace('<article class="cc"', `<article class="cc" data-g="${esc(s.game || "")}" data-l="${s.likes || 0}" data-v="${s.views || 0}"`).replace("<p><span>", `<p><span>${gIconOf(s.game)}`)).join(""), moreBtn = got.more ? `<a class="cmore" href="${esc(moreHref(p.handle, ask))}#clips" data-more>More clips</a>` : "";
  if (ask.part) return clipsOnly(clipCards, moreBtn);
  const desc = p.bio || `${name} clips with Echo, the lightweight, ad-free game clipper.`;
  // background, banner, moving picture, featured clip and the boxes (look.js); Premium parts only while the plan runs
  const look = await lookPage(env, p, { color, color2, ink, inkOf: inkOn, pro, open, total, esc,
    titleOf: (s) => (s.title || s.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Clip", gameOf: shareGame });
  const cards = cardsOf(look.featured);
  const html = `<!doctype html><html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(name)} (@${esc(p.handle)}) - Echo</title>
<meta name="description" content="${esc(desc)}">
<meta name="theme-color" content="${color}">
<meta property="og:site_name" content="Echo">
<meta property="og:title" content="${esc(name)} (@${esc(p.handle)})">
<meta property="og:description" content="${esc(desc)}">
<meta property="og:type" content="profile">
<meta property="og:url" content="${origin}/u/${p.handle}">
<meta property="og:image" content="${av ? origin + av : origin + "/og.png"}">
<meta name="twitter:card" content="summary">${p.listed === 0 ? `<meta name="robots" content="noindex">` : ""}
<link rel="icon" href="/favicon.svg?v=2" type="image/svg+xml">
${SHELL_HEAD}
<script src="/say.js"></script>
<style>
main.xp{--g:24px;max-width:1440px;margin:0 auto;padding:calc(var(--nav,72px) + 24px) var(--g) 72px}@media(min-width:640px){main.xp{--g:48px}}@media(min-width:1024px){main.xp{--g:80px}}main.xp>section{height:auto!important;min-height:0!important;padding-top:12px!important;padding-bottom:12px!important}main.xp a{color:inherit;text-decoration:none}
.banner{height:clamp(140px,16vw,220px);border-radius:20px;background:radial-gradient(60% 130% at 20% 0%,var(--ban1),transparent 70%),radial-gradient(60% 130% at 92% 120%,var(--ban2),transparent 70%),#16161a;border:1px solid #26262c}
.head{display:flex;align-items:flex-end;gap:20px;padding:0 32px;margin-top:-58px;flex-wrap:wrap}
.av{width:128px;height:128px;border-radius:50%;object-fit:cover;border:5px solid #0a0a0a;background:var(--pc);display:grid;place-items:center;font-size:44px;font-weight:700;color:#fff;flex:none}span.av:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
.who{padding-bottom:8px;min-width:0}
h1{font-weight:500;font-size:clamp(28px,3vw,38px);line-height:1.1;letter-spacing:-.03em;word-break:break-word}
.handle{color:#a0a0ab;font-size:15px}
.meta{margin-left:auto;padding-bottom:12px;display:flex;gap:10px;align-items:center}
/* the numbers are one quiet line centred on the buttons, the buttons stand on their own (21 Dec 2026: three stacked tiles with dividers next to two buttons read as a dashboard row and sat just off the name block) */.count{display:inline-flex;align-items:baseline;gap:6px;padding:0;margin:0 0 0 18px;min-width:0;border:0;background:none;font:inherit;font-size:15px;line-height:1.5;color:#a0a0ab;text-align:left}.count:first-child{margin-left:0}.meta .count:has(+.fbtn,+[hidden]){margin-right:14px}.count b{display:inline;font:500 14px/1 "JetBrains Mono",ui-monospace,monospace;color:#f5f5f7;font-variant-numeric:tabular-nums}/* one line under number and word together (a text underline broke at the gap between them) */button.count{cursor:pointer;padding:3px 0;margin-block:-3px;background:linear-gradient(var(--pc),var(--pc)) left bottom/0 1px no-repeat;transition:color .15s ease,background-size .2s ease}button.count:hover,button.count:focus-visible{color:#f5f5f7;background-size:100% 1px}.meta{align-items:center;padding-bottom:0}
.nm{display:flex;align-items:center;gap:10px;flex-wrap:wrap}/* the badges sit on the middle of the capitals; a name of only small letters (nosamayy) has no capitals, so there they sit on the middle of the small letters, else they float above it (21 Dec 2026) */.nm.low .bds{font-size:clamp(28px,3vw,38px);transform:translateY(.095em)}/* "yy" and the like hang below the line, so the word looks lower: the badges follow it, and the @ line moves down to keep its gap (21 Dec 2026) */.nm.low.dsc .bds{transform:translateY(.2em)}.nm.dsc{margin-bottom:5px}/* the counts' words sat 2 px above the @ line's: the row moves down onto the same line (21 Dec 2026) */@media(min-width:861px){.meta{position:relative;top:2px}}.nm.low .bds>*{font-size:1rem}.bds{display:flex;gap:5px}
.bd{position:relative;width:28px;height:28px;--s:28px;display:grid;place-items:center;cursor:default;transition:transform .2s cubic-bezier(.2,1.5,.4,1)}.bd:hover,.bd:focus-visible{transform:translateY(-2px);z-index:6}
.bd svg{stroke-width:2.1}
${BADGE_TIP_CSS}
@property --a{syntax:"<angle>";inherits:false;initial-value:0deg}@keyframes ring{to{--a:360deg}}
.ring{padding:4px;border-radius:50%;background:conic-gradient(from var(--a),var(--pc),var(--ring2) 35%,var(--pc) 70%,var(--ring4),var(--pc));animation:ring 6s linear infinite;flex:none}.ring .av{border-color:#0a0a0a}
@media(prefers-reduced-motion:reduce){.ring{animation:none}.bd,.tip{transition:opacity .15s}}
.fbtn{height:44px;padding:0 22px;border-radius:10px;border:0;font:inherit;font-weight:500;cursor:pointer;transition:filter .15s,transform .15s,background-color .15s ease,color .15s ease,box-shadow .15s ease}/* the icon and word sit in the exact middle (as a plain button they rode a few px high) */.fbtn{display:inline-flex;align-items:center;justify-content:center;line-height:1}.fbtn .fofx-t{display:inline-flex;align-items:center;gap:8px;line-height:1}.fbtn svg{flex:none}/* following is the quiet state: the coloured button is for the step still to take (21 Dec 2026) */.fbtn.fbtn[aria-pressed="true"]{background:#ffffff14;color:#f5f5f7}.fbtn.fbtn[aria-pressed="true"]:hover{background:#ffffff21;filter:none}main.xp .fbtn{color:var(--btn-ink,var(--pc-ink));background:var(--btn-fill,var(--pc-fill,var(--pc)))}
.fbtn:hover{filter:brightness(1.1)}.meta .mb__btn{background:#ffffff14;border-color:transparent;border-radius:10px}.meta .mb__btn:hover{background:#ffffff24}.meta #more svg{width:21px;height:21px;stroke-width:3.4}.info .mb__btn{transition:background-color .15s ease,border-color .15s ease}.fbtn:active{transform:scale(.98)}
.bio{margin:20px 32px 0;color:#d6d6d6;white-space:pre-wrap;overflow-wrap:anywhere;max-width:70ch}
h2{font-size:24px;font-weight:500;letter-spacing:-.02em;color:#efefef;margin:48px 0 20px}
.pgrid{display:grid;grid-template-columns:repeat(auto-fill,minmax(min(270px,100%),1fr));gap:24px 20px}
.clip{display:block;transition:transform .2s cubic-bezier(.2,.8,.2,1)}.clip:hover{transform:translateY(-2px)}
.th{position:relative;display:block;overflow:hidden;border-radius:14px;box-shadow:0 0 0 1px #ffffff1f;aspect-ratio:16/9;background:linear-gradient(135deg,var(--pc-20),#1e1e23)}
.th img{width:100%;height:100%;object-fit:cover;display:block;transition:transform .5s cubic-bezier(.2,.8,.2,1)}.clip:hover img{transform:scale(1.03)}.clip:hover .th{box-shadow:0 0 0 1px var(--pc)}
.th b{position:absolute;right:8px;bottom:8px;font-size:12.5px;background:#000c;padding:1px 6px;border-radius:6px}
.play{position:absolute;left:50%;top:50%;width:46px;height:46px;margin:-23px 0 0 -23px;border-radius:50%;background:#0009;display:grid;place-items:center;opacity:0;transition:opacity .15s}
.clip:hover .play{opacity:1}.play svg{width:22px;height:22px;fill:#fff;stroke:#fff;stroke-width:2;stroke-linejoin:round}
.ct{display:block;padding:12px 2px 0}.ct strong{display:block;font-size:15px;font-weight:500;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.ct small{color:#a3a3a3;font-size:12.5px}
.empty{margin-top:24px;color:#c4c4c4;padding:32px;border-radius:20px;border:1px dashed #ffffff2b}
.xp-foot{margin-top:64px;color:#a3a3a3;font-size:14px}.xp-foot a{color:#c4c4c4!important}.xp-foot button{transition:background-color .15s ease,color .15s ease,border-color .15s ease;font:inherit;color:#c4c4c4;background:none;border:0;padding:0;margin-left:6px;cursor:pointer}.xp-foot button::before{content:"· ";color:#a3a3a3}.xp-foot button:hover{color:#efefef}
${CARD_CSS}.cc__p:hover .th{outline-color:var(--pc)}.cc[hidden]{display:none}
.hr{display:flex;flex-wrap:wrap;gap:12px 24px;align-items:center;justify-content:space-between;margin:48px 0 20px}.hr h2{margin:0}.gm{display:flex;flex-wrap:wrap;gap:2px 22px}.gm button{font:inherit;font-size:15px;min-height:36px;padding:0;border:0;border-bottom:2px solid transparent;border-radius:0!important;background:none;color:#a0a0ab;cursor:pointer;transition:color .15s,border-color .15s}.gm button:hover{color:#efefef}.gm button.on{color:#efefef;border-color:var(--pc)}.gm em{font-style:normal;color:#8e8e98;margin-left:4px;font-size:12.5px}/* the Clips row's game and sort buttons and their menus (21 Dec 2026) */.ctools{display:flex;gap:8px}.dd{position:relative}.ddb{display:inline-flex;align-items:center;gap:6px;min-height:40px;padding:0 10px 0 12px;border:1px solid #ffffff12;border-radius:10px;background:#ffffff0d;-webkit-backdrop-filter:blur(14px) saturate(1.3);backdrop-filter:blur(14px) saturate(1.3);color:#e4e4ea;font:inherit;font-size:15px;cursor:pointer;transition:background-color .15s,border-color .15s}.ddb:hover,.ddb[aria-expanded="true"]{background:#ffffff14}.ddb.on{border-color:var(--pc);background:color-mix(in oklab,var(--pc) 18%,transparent)}.ddb svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}.ddb>svg:last-child{width:16px;height:16px;color:#a0a0ab;transition:transform .15s}.ddb[aria-expanded="true"]>svg:last-child{transform:rotate(180deg)}.ddl{display:inline-flex;align-items:center;gap:8px}.ddl img,.ddl i{width:22px;height:22px;border-radius:6px;object-fit:cover}.ddl i{display:grid;place-items:center;font-style:normal;font-size:11px;font-weight:600;background:color-mix(in oklab,var(--pc) 35%,#1a1a1f);color:#fff}.ddm{position:absolute;right:0;top:calc(100% + 8px);z-index:20;padding:8px;border:1px solid #ffffff14;border-radius:14px;background:#18181bb8;-webkit-backdrop-filter:blur(20px) saturate(1.3);backdrop-filter:blur(20px) saturate(1.3);box-shadow:0 16px 40px #0007;min-width:180px}.ddm>p{margin:4px 6px 10px;font-size:12.5px;color:#8e8e98}#srt button{display:flex;align-items:center;justify-content:space-between;gap:24px;width:100%;min-height:40px;padding:0 10px;border:0;border-radius:10px;background:none;color:#e4e4ea;font:inherit;font-size:15px;cursor:pointer;text-align:left}#srt button:hover{background:#ffffff0d}#srt button svg{width:18px;height:18px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round;visibility:hidden}#srt button.on{color:var(--pc)}#srt button.on svg{visibility:visible}#gm{display:flex;flex-wrap:wrap;gap:8px;width:min(440px,calc(100vw - 48px))}#gm.inl{order:3;flex-basis:100%;width:auto;margin-top:4px}/* on the profile a clip says its game with its icon, then its views, from the left edge like the picture above (21 Dec 2026) */.pgrid .cc p{justify-content:flex-start;gap:0}.pgrid .cc p span:first-child{display:inline-flex;align-items:center;gap:7px}.pgrid .cc p span:first-child:not(:empty)+span:before{content:"·";margin:0 7px}.cgi{width:18px;height:18px;border-radius:6px;flex:none}.cmore{display:flex;width:fit-content;margin:28px auto 0;padding:11px 22px;border-radius:10px;border:1px solid #ffffff14;background:#ffffff0d;color:#e4e4e7;font-weight:500;text-decoration:none;transition:background .15s}.cmore:hover{background:#ffffff17}.cmore.busy{opacity:.6;pointer-events:none}i.cgi{display:grid;place-items:center;font-style:normal;font-size:10px;font-weight:600;background:color-mix(in oklab,var(--pc) 35%,#1a1a1f);color:#fff}#gm button{display:inline-flex;align-items:center;gap:9px;min-height:40px;padding:0 14px 0 8px;border:1px solid #ffffff14;border-radius:10px!important;background:#ffffff08;color:#c4c4cc;font-size:15px;transition:background-color .15s,border-color .15s,color .15s}#gm button:first-child{padding-left:14px}#gm button:hover{background:#ffffff12;color:#f5f5f7}#gm button.on{background:color-mix(in oklab,var(--pc) 20%,transparent);border-color:var(--pc);color:#f5f5f7}#gm em{font:500 13px/1 "JetBrains Mono",ui-monospace,monospace;color:#8e8e98;margin-left:2px}#gm img,#gm i{width:24px;height:24px;border-radius:6px;flex:none;object-fit:cover}#gm i{display:grid;place-items:center;font-style:normal;font-size:12.5px;font-weight:600;background:color-mix(in oklab,var(--pc) 35%,#1a1a1f);color:#fff}
:focus-visible{outline:2px solid #a996ff;outline-offset:3px}
/* the header stays above the boxes after it: its entrance leaves a transform, which made its ... menu open under them (21 Dec 2026) */.hcard{position:relative;z-index:4}.hcard{animation:rise .5s cubic-bezier(.2,.8,.2,1) both}@keyframes rise{from{opacity:0;transform:translateY(10px)}}
@media(prefers-reduced-motion:reduce){.hcard{animation:none}.clip,.th img,.get,.fbtn{transition:none}.clip:hover,.clip:hover img{transform:none}}
@media(max-width:860px){.meta{margin-left:0;width:100%;padding-bottom:0}.meta .fbtn{margin-left:auto}.meta{align-items:center}}@media(max-width:400px){.meta{flex-wrap:wrap}}
@media(max-width:640px){.head{padding:0 8px}.bio{margin:16px 8px 0}}
${look.css}${FOLLOW_CSS}${new URL(req.url).searchParams.has("preview") ? "html{scrollbar-width:none}html::-webkit-scrollbar{display:none}" : ""}
</style><style id="look-theme">${look.theme}</style><link rel="stylesheet" href="/medal.css">${p.wall ? `<link rel="stylesheet" href="/talk.css">` : ""}</head><body>
${SHELL_HEADER}
${look.bg}
<main id="top" class="xp">
<div class="hcard"><div class="banner"></div>
<div class="head">${look.avatar ? `<span class="ring">${look.avatar}</span>` : avatar}<div class="who"><div class="nm${/^[acegmnopqrsuvwxyz .,_-]+$/.test(name) ? (/[gjpqy]/.test(name) ? " low dsc" : " low") : ""}"><h1 data-raw>${esc(name)}</h1>${badgeHtml ? `<div class="bds">${badgeHtml}</div>` : ""}</div><div class="handle"><span class="atc" title="Copy">@${esc(p.handle)}</span> · <span>here since ${since}</span></div></div>
<div class="meta">${p.counts === 0 ? "" : `<span class="count"><b>${short((total && total.views) || 0)}</b>view${total && total.views === 1 ? "" : "s"}</span>${nClips ? `<span class="count"><b>${short(nClips)}</b>clip${nClips === 1 ? "" : "s"}</span>` : ""}<button type="button" class="count fl" id="fl" aria-haspopup="dialog"><b>${short(followers)}</b>follower${followers === 1 ? "" : "s"}</button>`}<button class="fbtn" id="fbtn" data-h="${esc(p.handle)}"><span class="fofx-t"><svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M10 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M3.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6 M19 8v6 M16 11h6"/></svg>Follow</span></button><button id="more" type="button" aria-label="More"></button></div></div>
${p.bio ? `<p class="bio" data-raw>${esc(p.bio)}</p>` : ""}${look.links}${look.song}</div>
${look.boxes}
${cards ? `<h2>Pinned clips</h2><div class="pgrid">${cards}</div>` : ""}
${open.length || ask.g ? `<div class="hr"><h2>Clips</h2>${chips}</div><div class="pgrid" id="clips"${got.more || ask.p > 1 || ask.g || ask.s !== "new" ? " data-srv" : ""}>${clipCards}</div>${moreBtn}` : ""}
${cards || open.length ? "" : `<p class="empty">No clips here yet.</p>`}
${look.rest || ""}
${p.wall ? `<section class="talk wall" id="wall" data-h="${esc(p.handle)}" aria-label="Wall"><h2>Wall</h2></section>` : ""}
<p class="xp-foot">Echo profile · <a href="/terms">Terms</a></p>
</main>
${SHELL_FOOTER}
<script src="/ask.js" defer></script>
${p.wall ? `<script src="/talk.js" defer></script>` : ""}<script src="/followfx.js" defer></script><script src="/profile.js" defer></script>
</body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: {
    "content-type": "text/html; charset=utf-8", "cache-control": "public, max-age=60",
    // a linked song's player may load from its site, and only after a press (song.js)
    "content-security-policy": SITE_CSP + (look.frames ? `; frame-src ${SONG_FRAMES}` : ""),
    "x-content-type-options": "nosniff", "referrer-policy": "strict-origin-when-cross-origin",
  } });
}

/// Every admin route: the x-admin-key header must equal secret ADMIN_KEY (compared in constant time).
/// Wrong keys are limited to 10 tries per hour per network, so it can't be guessed; nothing is read or
/// changed before this passes. Returns null when allowed, else the error response.
async function adminDenied(req, env) {
  const key = req.headers.get("x-admin-key") || "", want = env.ADMIN_KEY || "";
  if (!(await allow(env, `admin:${netOf(req)}`, 120, 3600))) return fail("slow down", 429);
  if ((req.headers.get("authorization") || "").startsWith("Bearer adm_")) {
    const u = await userFromToken(req, env);
    if (u && isAdminEmail(env, u.email)) return null;
    return fail("Signed out - sign in again", 403);
  }
  let diff = want.length < 20 || key.length !== want.length ? 1 : 0;
  for (let i = 0; i < want.length; i++) diff |= want.charCodeAt(i) ^ (key.charCodeAt(i) || 0);
  if (!diff) return null;
  if (!(await allow(env, `adminbad:${netOf(req)}`, 10, 3600))) return fail("Too many wrong keys - try again in an hour", 429);
  return fail("Wrong admin key", 403);
}

/// The admin's stats page (echoclip.link/admin -> GET /admin/stats with header x-admin-key = secret ADMIN_KEY).
/// Storage numbers are the last counts Echo Cloud made per account (recounted whenever someone uses it).
// 29 Nov 2026: ?days= = how many days of daily numbers the page wants (its date bar pages back); 14..400, default 30.
// Both queries read the stats table by day (its primary key starts with day), so a longer range only reads those days.
const statSpan = (req) => Math.min(400, Math.max(14, parseInt(new URL(req.url).searchParams.get("days") || "", 10) || 30));

/// Remove a profile (admin or a moderator): the page, picture, pins and follows go (clips and share links stay);
/// block = the @name can't be used again. Returns {handle, removed, blocked, owner} or {error, status}.
async function profileRemove(env, handle, block) {
  const p = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handle).first();
  if (block && HANDLE_RE.test(handle)) await env.DB.prepare("INSERT OR IGNORE INTO banned_handles (handle, at) VALUES (?, ?)").bind(handle, now()).run();
  if (!p) return block && HANDLE_RE.test(handle) ? { handle, removed: false, blocked: true, owner: null } : { error: "No profile with that @name", status: 404 };
  const owner = await env.DB.prepare("SELECT email FROM users WHERE id = ?").bind(p.user_id).first();
  await profileDelete({ id: p.user_id }, env);
  console.log("profile takedown", handle, block ? "(blocked)" : "");
  return { handle, user: p.user_id, removed: true, blocked: !!block, owner: owner ? owner.email : null };
}
/// The admin removes a reported profile: POST /admin/profile-takedown {handle, block?} with header x-admin-key.
async function profileTakedown(req, env) {
  const denied = await adminDenied(req, env); if (denied) return denied;
  const b = await body(req);
  const r = await profileRemove(env, handleOf(b.handle), !!b.block);
  if (r.error) return fail(r.error, r.status);
  await closeReports(env, "u", r.handle, "admin");
  await modLog(env, "admin", "removed profile" + (r.blocked ? " (+ blocked @name)" : ""), "@" + r.handle);
  return json({ ok: true, ...r });
}

/// Change someone's @name (admin or a moderator). who = their @name, /u/ link or account email (email: admin only,
/// the moderator route refuses it); to = the new @name or "" = a random one (user_123456) they can change later.
/// An account without a profile gets one when `to` is given. blockOld = nobody can take the old @name again.
async function handleChange(env, who, toIn, blockOld) {
  who = String(who || "").trim();
  let p = null, userId = null;
  if (who.includes("@") && who.indexOf("@") > 0) {
    const u = await env.DB.prepare("SELECT id FROM users WHERE email = ?").bind(who.toLowerCase()).first();
    if (!u) return { error: "No account with that email", status: 404 };
    userId = u.id; p = await profileOf(env, u.id);
  } else {
    p = await env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(handleOf(who)).first();
    if (!p) return { error: "No profile with that @name", status: 404 };
    userId = p.user_id;
  }
  let to = String(toIn || "").trim().toLowerCase().replace(/^@/, "");
  if (to) {
    if (!HANDLE_RE.test(to)) return { error: "The new @name needs 3-20 letters, numbers or _", status: 400 };
    const taken = await env.DB.prepare("SELECT user_id FROM profiles WHERE handle = ?").bind(to).first();
    if (taken && taken.user_id !== userId) return { error: `@${to} belongs to someone else - change theirs first`, status: 409 };
  } else {
    if (!p) return { error: "That account has no profile - give a new @name to make one", status: 400 };
    for (let i = 0; i < 20 && !to; i++) {
      const c = "user_" + String(100000 + Math.floor(Math.random() * 900000));
      if (!(await env.DB.prepare("SELECT 1 AS x FROM profiles WHERE handle = ?").bind(c).first())) to = c;
    }
    if (!to) return { error: "Couldn't find a free random @name - try again", status: 500 };
  }
  const t = now(), from = p ? p.handle : null;
  // random name (usually an inappropriate one): the display name goes too; otherwise it only follows when it was the @name
  const resetName = !String(toIn || "").trim() ? 1 : 0;
  if (p) await env.DB.prepare("UPDATE profiles SET handle = ?, name = CASE WHEN name = handle OR ? = 1 THEN ? ELSE name END, updated = ? WHERE user_id = ?").bind(to, resetName, to, t, userId).run();
  else await env.DB.prepare("INSERT INTO profiles (user_id, handle, name, bio, color, avatar, created, updated, fshow) VALUES (?, ?, ?, '', '#7c5cff', 0, ?, ?, 1)").bind(userId, to, to, t, t).run();
  if (from && from !== to) await env.DB.prepare("UPDATE reports SET target = ? WHERE kind = 'u' AND target = ?").bind(to, from).run();
  const blocked = !!(blockOld && from && from !== to);
  if (blocked) await env.DB.prepare("INSERT OR IGNORE INTO banned_handles (handle, at) VALUES (?, ?)").bind(from, t).run();
  const owner = await env.DB.prepare("SELECT email FROM users WHERE id = ?").bind(userId).first();
  console.log("profile handle", from, "->", to, blocked ? "(old blocked)" : "");
  return { from, to, blocked, user: userId, owner: owner ? owner.email : null };
}
/// The admin changes someone's @name: POST /admin/profile-handle {who, to, block_old?} with header x-admin-key
/// (reserved names allowed, e.g. "echo" for the developer).
async function profileHandle(req, env) {
  const denied = await adminDenied(req, env); if (denied) return denied;
  const b = await body(req);
  const r = await handleChange(env, b.who, b.to, !!b.block_old);
  if (r.error) return fail(r.error, r.status);
  if (r.from) await closeReports(env, "u", r.to, "admin");
  await modLog(env, "admin", "changed @name" + (r.blocked ? " (+ blocked old)" : ""), "@" + (r.from || "?") + " -> @" + r.to, "", r.user);
  return json({ ok: true, ...r });
}

/// Remove a share link (admin or a moderator); deleteClip (admin only) also deletes the clip in Echo Cloud.
async function shareTakedown(env, id, deleteClip) {
  const row = await env.DB.prepare("SELECT * FROM shares WHERE id = ?").bind(id).first();
  if (!row) return { error: "No share link with that id", status: 404 };
  const owner = await env.DB.prepare("SELECT id, email FROM users WHERE id = ?").bind(row.user_id).first();
  await env.BUCKET.delete([`thumbs/${id}.jpg`, `pv/${id}.mp4`]);
  await env.DB.prepare("DELETE FROM shares WHERE id = ?").bind(id).run();
  if (deleteClip) { await env.BUCKET.delete(row.key); await dropSwap(env, row.key); await env.DB.prepare("DELETE FROM shares WHERE key = ?").bind(row.key).run(); await dropClipThumbs(env, row.user_id, [row.key]); }
  console.log("takedown", id, row.key, deleteClip ? "(clip deleted)" : "");
  return { id, user: row.user_id, clip: row.key, owner: owner ? owner.email : null, clip_deleted: !!deleteClip };
}
/// The admin removes a reported link: POST /admin/takedown {id, delete_clip?} with header x-admin-key
async function takedown(req, env) {
  const denied = await adminDenied(req, env); if (denied) return denied;
  const b = await body(req);
  const r = await shareTakedown(env, await realId(env, b.id), !!b.delete_clip);
  if (r.error) return fail(r.error, r.status);
  await closeReports(env, "s", r.id, "admin");
  await modLog(env, "admin", r.clip_deleted ? "removed share link + clip" : "removed share link", "/s/" + r.id);
  return json({ ok: true, ...r });
}

// ----- share links: /s/<id> streams a clip straight from R2 (plays in Discord / any browser) -----
// the table setup, once per Worker version (schema.js); one try at a time per Worker copy, again after a failure
let migrating = null;
function migrate(env) {
  if (!migrating) migrating = onceThisVersion(env, () => setUpTables(env)).catch((e) => { migrating = null; throw e; });
  return migrating;
}
async function setUpTables(env) {
  await env.DB.batch([
    env.DB.prepare("CREATE TABLE IF NOT EXISTS shares (id TEXT PRIMARY KEY, user_id TEXT NOT NULL, key TEXT NOT NULL, created INTEGER NOT NULL, expires INTEGER NOT NULL DEFAULT 0)"),
    env.DB.prepare("CREATE INDEX IF NOT EXISTS shares_key ON shares (key)"),
    env.DB.prepare("CREATE TABLE IF NOT EXISTS limits (k TEXT PRIMARY KEY, n INTEGER NOT NULL, reset INTEGER NOT NULL)"),
    // upload links handed out but not finished yet (they count toward the plan until done or expired)
    env.DB.prepare("CREATE TABLE IF NOT EXISTS uploads (key TEXT PRIMARY KEY, user_id TEXT NOT NULL, size INTEGER NOT NULL, expires INTEGER NOT NULL)"),
    // 1 Dec 2026: uploads in parts that aren't finished yet (upload_id = R2's)
    env.DB.prepare("CREATE TABLE IF NOT EXISTS multi (id TEXT PRIMARY KEY, key TEXT NOT NULL, user_id TEXT NOT NULL, upload_id TEXT NOT NULL, size INTEGER NOT NULL, part INTEGER NOT NULL, created INTEGER NOT NULL)"),
    env.DB.prepare("CREATE TABLE IF NOT EXISTS stats (day TEXT NOT NULL, k TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, k))"),
    // 10 Nov 2026: per clip in R2 - the SHA-256 of the clip on the PC (same clip uploaded twice
    // after a rename is stored once), share_only = uploaded only for an expiring share link (goes when the link
    // does), and reads for the storage class job (last_read, reads counted since reads_since; once an hour at most).
    // No row = an upload from an older Echo: not share-only, never read since its upload.
    env.DB.prepare(`CREATE TABLE IF NOT EXISTS objects (key TEXT PRIMARY KEY, user_id TEXT NOT NULL, hash TEXT, share_only INTEGER NOT NULL DEFAULT 0,
      last_read INTEGER NOT NULL DEFAULT 0, reads INTEGER NOT NULL DEFAULT 0, reads_since INTEGER NOT NULL DEFAULT 0, moved_from TEXT)`),
    env.DB.prepare("CREATE INDEX IF NOT EXISTS objects_hash ON objects (user_id, hash)"),
    // 11 Nov 2026: "share first, shrink after" for long clips - see swapOf()
    env.DB.prepare("CREATE TABLE IF NOT EXISTS swaps (key TEXT PRIMARY KEY, user_id TEXT NOT NULL, tmp TEXT NOT NULL, size INTEGER NOT NULL, created INTEGER NOT NULL, done INTEGER NOT NULL DEFAULT 0)"),
    env.DB.prepare("CREATE INDEX IF NOT EXISTS swaps_user ON swaps (user_id)"),
    // 12 Nov 2026: each game's icon once per account (gamesList / gamesIconSave below), png = base64
    env.DB.prepare("CREATE TABLE IF NOT EXISTS game_icons (user_id TEXT NOT NULL, k TEXT NOT NULL, name TEXT NOT NULL, hash TEXT NOT NULL, png TEXT NOT NULL, updated INTEGER NOT NULL, PRIMARY KEY (user_id, k))"),
    // 2 Dec 2026: the Community page looks icons up by game and by hash
    env.DB.prepare("CREATE INDEX IF NOT EXISTS game_icons_k ON game_icons (k, hash)"),
    env.DB.prepare("CREATE INDEX IF NOT EXISTS game_icons_hash ON game_icons (hash)"),
    // 12 Nov 2026: the card picture of each clip in Echo Cloud (clip_thumbs.js)
    ...CLIP_THUMB_TABLES.map((q) => env.DB.prepare(q)),
    ...[...BADGE_TABLES, ...EARNED_TABLES, ...TIP_TABLES, ...COIN_TABLES].map((q) => env.DB.prepare(q)),
    ...LINK_TABLES.map((q) => env.DB.prepare(q)),
    ...SOCIAL_TABLES.map((q) => env.DB.prepare(q)),
    ...DISCORD_TABLES.map((q) => env.DB.prepare(q)),
    ...HAND_TABLES.map((q) => env.DB.prepare(q)), ...[...WEBUSE_TABLES, ...ERR_TABLES].map((q) => env.DB.prepare(q)),
    ...DISCORD_AUTH_TABLES.map((q) => env.DB.prepare(q)), ...ZONE_TABLES.map((q) => env.DB.prepare(q)),
    // light profiles: a name, picture, bio and colour, up to 6 pinned share links, and who you follow
    env.DB.prepare("CREATE TABLE IF NOT EXISTS profiles (user_id TEXT PRIMARY KEY, handle TEXT NOT NULL UNIQUE, name TEXT, bio TEXT, color TEXT, avatar INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, updated INTEGER NOT NULL)"),
    env.DB.prepare("CREATE TABLE IF NOT EXISTS pins (user_id TEXT NOT NULL, share_id TEXT NOT NULL, pos INTEGER NOT NULL, PRIMARY KEY (user_id, share_id))"),
    env.DB.prepare("CREATE TABLE IF NOT EXISTS follows (follower TEXT NOT NULL, followee TEXT NOT NULL, created INTEGER NOT NULL, PRIMARY KEY (follower, followee))"),
    env.DB.prepare("CREATE INDEX IF NOT EXISTS follows_followee ON follows (followee)"),
    // @names the admin removed and blocked (can't be taken again)
    env.DB.prepare("CREATE TABLE IF NOT EXISTS banned_handles (handle TEXT PRIMARY KEY, at INTEGER NOT NULL)"),
    env.DB.prepare("CREATE TABLE IF NOT EXISTS uv (day TEXT NOT NULL, h TEXT NOT NULL, PRIMARY KEY (day, h))"),
    // different PCs per version over 7 / 14 days (18 Nov 2026): one row per computer per day with its newest version
    // that day. h = a scrambled code from the IP address that stays the same across days, so a computer is counted
    // once over a week; rows are deleted after 15 days (privacy page says so). No IP address is stored.
    env.DB.prepare("CREATE TABLE IF NOT EXISTS upc (day TEXT NOT NULL, h TEXT NOT NULL, os TEXT NOT NULL, ver TEXT NOT NULL, cc TEXT, PRIMARY KEY (day, h))"),
    // Echo's own CPU / memory on real PCs + the PC's specs (10 Nov 2026, perf.rs / specs.rs): one row per report
    // (sent with the update check). h = that day's scrambled code (like uv), so one PC can be told apart within a
    // day but never followed across days. m/mp/rm = MB, c/cp/rc = CPU % of the whole PC x10, n/rn = minutes.
    env.DB.prepare(`CREATE TABLE IF NOT EXISTS perf (at INTEGER NOT NULL, day TEXT NOT NULL, h TEXT NOT NULL, os TEXT, ver TEXT,
      cpu TEXT, gpu TEXT, ram INTEGER, cores INTEGER, osname TEXT, res TEXT, fps INTEGER, enc TEXT,
      m INTEGER, mp INTEGER, c INTEGER, cp INTEGER, rm INTEGER, rc INTEGER, n INTEGER, rn INTEGER, cc TEXT)`),
    // (the state column - tray / idle / active / player, "mixed" = older Echo - is added below)
    env.DB.prepare("CREATE INDEX IF NOT EXISTS perf_day ON perf (day)"),
    // (old perf rows and used-up limits are deleted by the daily job: dailyTidy in schema.js)
    // quotas used to be counted in GiB (10 GB showed as 10.74 GB)
    env.DB.prepare("UPDATE users SET quota_bytes = ? WHERE plan = 'free' AND quota_bytes = ?").bind(Number(env.FREE_GB || 5) * GB, Number(env.FREE_GB || 5) * 1024 ** 3),
  ]);
  // paid plans (Polar): which subscription gave the quota, and until when it's paid
  const cols = new Set(((await env.DB.prepare("PRAGMA table_info(users)").all()).results || []).map((c) => c.name));
  for (const [c, type] of [["polar_sub", "TEXT"], ["plan_until", "INTEGER NOT NULL DEFAULT 0"], ["polar_at", "INTEGER NOT NULL DEFAULT 0"],
    // over the plan: since when (0 = not), which email went out (1 = warning, 2 = reminder, 3 = removing), files removed so far
    ["over_since", "INTEGER NOT NULL DEFAULT 0"], ["over_stage", "INTEGER NOT NULL DEFAULT 0"], ["over_removed", "INTEGER NOT NULL DEFAULT 0"],
    // what the subscription really pays per month after discounts, in cents (-1 = not known yet: older subscription)
    ["sub_cents", "INTEGER NOT NULL DEFAULT -1"], ["sub_currency", "TEXT"],
    // a cancelled plan: the day it stops (0 = it renews)
    ["plan_ends", "INTEGER NOT NULL DEFAULT 0"], ...USER_COLUMNS, ...DISCORD_COLUMNS, ...PLAN_COLUMNS]) {
    if (!cols.has(c)) await env.DB.prepare(`ALTER TABLE users ADD COLUMN ${c} ${type}`).run();
  }
  for (const q of PLAN_BACKFILL) await env.DB.prepare(q).run();
  const dacols = new Set(((await env.DB.prepare("PRAGMA table_info(discord_auth)").all()).results || []).map((c) => c.name));
  for (const [c, type] of DISCORD_AUTH_COLUMNS) if (!dacols.has(c)) await env.DB.prepare(`ALTER TABLE discord_auth ADD COLUMN ${c} ${type}`).run();
  const docols = new Set(((await env.DB.prepare("PRAGMA table_info(discord_out)").all()).results || []).map((r) => r.name));
  for (const [c, type] of OUT_COLUMNS) if (!docols.has(c)) await env.DB.prepare(`ALTER TABLE discord_out ADD COLUMN ${c} ${type}`).run();
  const sucols = new Set(((await env.DB.prepare("PRAGMA table_info(supporters)").all()).results || []).map((c) => c.name));
  const cocols = new Set(((await env.DB.prepare("PRAGMA table_info(coinpays)").all()).results || []).map((r) => r.name));
  for (const [c, type] of COIN_COLUMNS) if (!cocols.has(c)) await env.DB.prepare(`ALTER TABLE coinpays ADD COLUMN ${c} ${type}`).run();
  for (const [c, type] of SUPPORTER_COLUMNS) if (!sucols.has(c)) await env.DB.prepare(`ALTER TABLE supporters ADD COLUMN ${c} ${type}`).run();
  const bdcols = new Set(((await env.DB.prepare("PRAGMA table_info(badges)").all()).results || []).map((c) => c.name));
  for (const [c, type] of BADGE_COLUMNS) if (!bdcols.has(c)) await env.DB.prepare(`ALTER TABLE badges ADD COLUMN ${c} ${type}`).run();
  const prcols = new Set(((await env.DB.prepare("PRAGMA table_info(profiles)").all()).results || []).map((c) => c.name));
  for (const [c, type] of [...PROFILE_COLUMNS, ...LOOK_COLUMNS, ...WALL_COLUMNS, ...SETTINGS_COLUMNS]) if (!prcols.has(c)) await env.DB.prepare(`ALTER TABLE profiles ADD COLUMN ${c} ${type}`).run();
  const cmcols = new Set(((await env.DB.prepare("PRAGMA table_info(comments)").all()).results || []).map((c) => c.name));
  for (const [c, type] of COMMENT_COLUMNS) if (!cmcols.has(c)) await env.DB.prepare(`ALTER TABLE comments ADD COLUMN ${c} ${type}`).run();
  // share pages (Discord / browser embeds): clip title, size, length and whether a thumbnail was uploaded
  const scols = new Set(((await env.DB.prepare("PRAGMA table_info(shares)").all()).results || []).map((c) => c.name));
  for (const [c, type] of [["title", "TEXT"], ["w", "INTEGER NOT NULL DEFAULT 0"], ["h", "INTEGER NOT NULL DEFAULT 0"], ["dur", "REAL NOT NULL DEFAULT 0"], ["thumb", "INTEGER NOT NULL DEFAULT 0"], ["wm", "TEXT"],
    // how often the share page's video was played (once per viewer per day; Discord's inline player can't be counted)
    ["views", "INTEGER NOT NULL DEFAULT 0"],
    // Lasso (13 Nov 2026): kind = clip / image, once = view-once link, mime = what the picture really is
    ["kind", "TEXT NOT NULL DEFAULT 'clip'"], ["once", "INTEGER NOT NULL DEFAULT 0"], ["mime", "TEXT"],
    // view-once: when a viewer pressed "View" (0 = not yet); from then on the link's short window can't be reset
    ["viewed_at", "INTEGER NOT NULL DEFAULT 0"], ...SHARE_COLUMNS, ...LINK_COLUMNS, ...SOCIAL_COLUMNS, ...FACT_COLUMNS]) {
    if (!scols.has(c)) await env.DB.prepare(`ALTER TABLE shares ADD COLUMN ${c} ${type}`).run();
  }
  if (!scols.has("slug")) await env.DB.prepare(LINK_INDEX).run();
  if (!scols.has("public")) await env.DB.prepare(SOCIAL_INDEX).run();
  // 10 Nov 2026: what Echo was doing in those minutes; rows from before = "mixed"
  const pcols = new Set(((await env.DB.prepare("PRAGMA table_info(perf)").all()).results || []).map((c) => c.name));
  if (!pcols.has("state")) await env.DB.prepare("ALTER TABLE perf ADD COLUMN state TEXT NOT NULL DEFAULT 'mixed'").run();
  // 18 Nov 2026: update channel per PC (countApp); NULL = counted before this
  const ucols = new Set(((await env.DB.prepare("PRAGMA table_info(upc)").all()).results || []).map((c) => c.name));
  if (!ucols.has("ch")) await env.DB.prepare("ALTER TABLE upc ADD COLUMN ch TEXT").run();
  // VRAM (12 Nov 2026): graphics-card memory MB, average / peak; NULL = not measured (Linux, Echo before 2.0.7)
  for (const c of ["g", "gp"]) if (!pcols.has(c)) await env.DB.prepare(`ALTER TABLE perf ADD COLUMN ${c} INTEGER`).run();
  // 17 Nov 2026 (Echo 2.0.11+): Echo's own process CPU % x10 (all / recording minutes; the rest is its ffmpeg) and the
  // exact encoder of the zero-copy pipeline (Windows). NULL = older Echo
  for (const [c, type] of [["ce", "INTEGER"], ["rce", "INTEGER"], ["encn", "TEXT"]]) if (!pcols.has(c)) await env.DB.prepare(`ALTER TABLE perf ADD COLUMN ${c} ${type}`).run();
  // 21 Nov 2026 (newer Echo, x_<state>): where that state's CPU went, % x10 - recorder helpers (ffmpeg / gpu-screen-recorder),
  // other child processes (jobs), and in Echo's own process the window thread, capture + encoder thread, audio mixer
  for (const c of ["xr", "xj", "xu", "xc", "xa"]) if (!pcols.has(c)) await env.DB.prepare(`ALTER TABLE perf ADD COLUMN ${c} INTEGER`).run();
  // ... and how its player decoded the last clip ("d3d11va h264", "no hevc" = on the processor)
  if (!pcols.has("pdec")) await env.DB.prepare("ALTER TABLE perf ADD COLUMN pdec TEXT").run();
  // 22 Nov 2026: the recorder ffmpeg's audio work ("48000 Hz, 2 ch, 3 tracks, no mic filter") - its CPU on some PCs
  if (!pcols.has("aud")) await env.DB.prepare("ALTER TABLE perf ADD COLUMN aud TEXT").run();
  // 28 Nov 2026: the recorder's failed encoder tries (countPerf "encf"), one row per PC-day and error text
  await env.DB.prepare(`CREATE TABLE IF NOT EXISTS encfail (at INTEGER NOT NULL, day TEXT NOT NULL, h TEXT NOT NULL, os TEXT, ver TEXT,
    cpu TEXT, gpu TEXT, osname TEXT, enc TEXT, err TEXT NOT NULL, UNIQUE (day, h, err))`).run();
  // (18-21 Nov 2026 a one-off repair of encoder names with a stray "\u00c2" ran here at every Worker start and read the
  // whole perf table each time, 1.2M rows a day; the old rows are fixed and cleanEnc keeps new ones clean - removed)
  // faster-share-links: what kind of file Echo uploaded (upload(): small / orig / keep; NULL = older Echo, unknown)
  const ocols = new Set(((await env.DB.prepare("PRAGMA table_info(objects)").all()).results || []).map((c) => c.name));
  if (!ocols.has("fmt")) await env.DB.prepare("ALTER TABLE objects ADD COLUMN fmt TEXT").run();
  // Lasso (13 Nov 2026): when a picture's upload started (unix seconds; 0 = not a Lasso picture / unknown)
  if (!ocols.has("uploaded_at")) await env.DB.prepare("ALTER TABLE objects ADD COLUMN uploaded_at INTEGER NOT NULL DEFAULT 0").run();
  // 16 Dec 2026: a swap whose clip changed while it was pending (stalecopy.js)
  const swcols = new Set(((await env.DB.prepare("PRAGMA table_info(swaps)").all()).results || []).map((c) => c.name));
  if (!swcols.has(SWAP_STALE_COLUMN)) await env.DB.prepare(`ALTER TABLE swaps ADD COLUMN ${SWAP_STALE_COLUMN} INTEGER NOT NULL DEFAULT 0`).run();
  await modTables(env);
}

async function share(req, user, env, origin) {
  const b = await body(req);
  const path = String(b.path || "").replace(/^\/+/, "");
  if (!path || path.length > 1000 || path.split("/").some((p) => p === ".." || p === "")) return fail("Bad clip path");
  const key = `u/${user.id}/${path}`;
  // (faster-share-links: or its original is up while the smaller copy is made)
  if (!(await env.BUCKET.head(key)) && !(await liveSwap(env, key))) return fail("This clip isn't in Echo Cloud yet - upload it first", 404);
  // Lasso: a picture link - only for a real PNG / JPEG / WebP under Lasso/ (checked on its first bytes)
  const image = b.kind === "image" || isLassoKey(key);
  let mime = "";
  if (image) {
    if (!isLassoKey(key)) return fail("Only Lasso pictures can be shared as pictures");
    mime = await imageMime(env, key);
    if (!mime) return fail("That file isn't a PNG, JPEG or WebP picture");
    // view-once that someone already opened: its short window stays as it is ("Update link" / a new expiry can't
    // give it a new life). Once that window is over, sharing again makes a new link (the old one stays dead).
    const seen = await env.DB.prepare("SELECT id, expires FROM shares WHERE key = ? AND user_id = ? AND once = 1 AND viewed_at > 0")
      .bind(key, user.id).first();
    if (seen && seen.expires > now()) return json({ url: `${imageOrigin(env)}/s/${seen.id}`, id: seen.id, expires: seen.expires, viewed: true });
    if (seen) await env.DB.prepare("DELETE FROM shares WHERE id = ?").bind(seen.id).run();
  }
  const paused = await suspension(env, user.id);
  if (paused) return fail(suspendedText(paused), 403);
  let days = Math.max(0, Math.min(3650, Number(b.days) || 0));
  if (user.plan === "device") {
    if (!image) return fail("Sign in to Echo Cloud to share clips", 403);
    // no account: a year at most ("never" too) - signing in keeps links for good
    if (!days || days > DEVICE_DAYS) days = DEVICE_DAYS;
    if (!(await allow(env, `devshare:${user.id}`, Number(env.DEVICE_SHARES_PER_DAY || 100), 86400))) return fail("That's a lot of links today - try again tomorrow", 429);
  }
  const expires = days ? now() + days * 86400 : 0;
  const old = await env.DB.prepare("SELECT id, hidden, hidden_why FROM shares WHERE key = ? AND user_id = ?").bind(key, user.id).first();
  if (old && old.hidden) return fail(`This clip's link was taken down: ${old.hidden_why || "it broke the rules"}. Questions: support@echoclip.link`, 403);
  let id = old && old.id;
  if (id) {
    await env.DB.prepare("UPDATE shares SET expires = ? WHERE id = ?").bind(expires, id).run();
  } else {
    id = randomId();
    await env.DB.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES (?, ?, ?, ?, ?)")
      .bind(id, user.id, key, now(), expires).run();
  }
  await checkTitle(env, id, String(b.title || ""));
  // what the share page and Discord show: name, video size, length and a small thumbnail (all optional)
  const title = String(b.title || "").replace(/[\u0000-\u001f]/g, " ").trim().slice(0, 120);
  const w = Math.max(0, Math.min(8192, Math.round(Number(b.width) || 0)));
  const h = Math.max(0, Math.min(8192, Math.round(Number(b.height) || 0)));
  const dur = Math.max(0, Math.min(86400, Number(b.duration) || 0));
  let thumb = 0;
  if (typeof b.thumb === "string" && b.thumb.length < 400000) {
    try {
      const bytes = Uint8Array.from(atob(b.thumb), (c) => c.charCodeAt(0));
      // thumbnails don't count against the plan: one far bigger than its clip (a 1-byte "clip") was free storage
      const c = await env.BUCKET.head(key), sw = c ? null : await liveSwap(env, key);
      const clipSize = c ? c.size : (sw && sw.size) || 0;
      if (bytes[0] === 0xff && bytes[1] === 0xd8 && clipSize >= bytes.length * 10) {   // a JPEG
        await env.BUCKET.put(`thumbs/${id}.jpg`, bytes, { httpMetadata: { contentType: "image/jpeg" } });
        thumb = 1;
      }
    } catch { /* bad base64: no thumbnail */ }
  }
  // Echo watermark the page lays over the video ("kimbo" / "link" / "echo"; none = no logo). The clip itself stays as uploaded.
  const wm = b.wm === "kimbo" || b.wm === "echo" || b.wm === "link" ? b.wm : null;
  // fps / kbps: an update that doesn't know them (a new thumbnail for an older link) keeps the ones there
  const { fps, kbps } = factsFrom(b);
  await env.DB.prepare("UPDATE shares SET title = CASE WHEN named > 0 THEN title ELSE ? END, w = ?, h = ?, dur = ?, thumb = MAX(thumb, ?), wm = ?, fps = COALESCE(NULLIF(?, 0), fps), kbps = COALESCE(NULLIF(?, 0), kbps) WHERE id = ?")
    .bind(title || null, w, h, dur, thumb, wm, fps, kbps, id).run();
  if (image) {
    await env.DB.prepare("UPDATE shares SET kind = 'image', once = ?, mime = ? WHERE id = ?").bind(b.once ? 1 : 0, mime, id).run();
    return json({ url: `${imageOrigin(env)}/s/${id}`, id, expires });
  }
  return json({ url: `${origin}/s/${id}`, expires });
}

const esc = (t) => String(t).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const BOTS = /discordbot|twitterbot|facebookexternalhit|slackbot|telegrambot|whatsapp|linkedinbot|redditbot|skypeuripreview|embedly|mastodon/i;

/// /s/<id> in a browser or a chat app's link preview: a small player page with Open Graph tags
/// (Discord plays og:video inline, like Medal links). Video players and downloads use /s/<id>.mp4.
/// the game of a shared clip: its folder in Echo (Echo/<year>/<month>/<day>/<game>/<clip>.mp4), if it isn't a date
const shareGame = (row) => row.game ?? folderGame(row.key);
/// oEmbed for a share link: Discord shows provider_name as the small line on top and author_name under it
/// (like Medal's "Medal - Record what just happened…" / "player · game")
async function shareOembed(req, env, id) {
  const row = await env.DB.prepare("SELECT * FROM shares WHERE id = ?").bind(id).first();
  if (!row || row.hidden || row.gate || (row.expires && row.expires < now())) return json({ error: "gone" }, 404);
  const origin = new URL(req.url).origin, prof = await profileOf(env, row.user_id);
  const name = (row.title || row.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Echo clip";
  return new Response(JSON.stringify({
    version: "1.0", type: "link", title: name,
    // one line on top (two lines was too much); clicking it opens the download page
    // with a profile the same line credits the clipper and links to their page
    provider_name: prof ? `${prof.name || prof.handle} (@${prof.handle}) on Echo · lightweight, ad-free clipping` : "Echo · lightweight, ad-free game clipping",
    provider_url: prof ? `${origin}/u/${prof.handle}` : `${origin}/download`,
  }), { headers: { "content-type": "application/json", "cache-control": "public, max-age=3600", "access-control-allow-origin": "*" } });
}

/// POST /s/<id>/view from player.js when someone starts the video on the share page: one view per viewer
/// (IP + browser, scrambled, kept 2 days) per clip per day; bots and link previews don't count
async function shareView(req, env, id) {
  const done = new Response(null, { status: 204 });
  try {
    if (isBot(req) || !(await allow(env, `view:${netOf(req)}`, 120, 3600))) return done;
    // once per network a day (with the User-Agent in it, a script counted again for every name it made up)
    const h = (await sha256(`${utcDay()}|${netOf(req)}|v:${id}|${env.ADMIN_KEY || "echo"}`)).slice(0, 24);
    const r = await env.DB.prepare("INSERT OR IGNORE INTO uv (day, h) VALUES (?, ?)").bind(utcDay(), h).run();
    if (((r && r.meta) ? r.meta.changes : r && r.changes) > 0)
    {
      const up = await env.DB.prepare("UPDATE shares SET views = views + 1 WHERE id = ? AND (expires = 0 OR expires > ?)").bind(id, now()).run();
      if ((up.meta || up).changes > 0) await countDay(env, id, (await req.text()).slice(0, 100));
      await bump(env, "sview");
    }
  } catch (e) { console.log("view count error", e && e.message); }
  return done;
}
/// POST /s/<id>/open: the page in front of a private link. A form (goes back to the link), or a call with a sign-in:
/// the owner and moderators get in without the password.
async function shareOpen(req, env, id) {
  const form = /form/.test(req.headers.get("content-type") || "");
  const f = form ? await req.formData().catch(() => null) : null;
  let pass = false;
  if (!form) {
    const who = await userFromToken(req, env).catch(() => null);
    const row = who && (await env.DB.prepare("SELECT user_id FROM shares WHERE id = ?").bind(id).first());
    pass = !!who && ((row && row.user_id === who.id) || !!(await modFrom(req, env)));
    if (!pass) return fail("Not your clip", 403);
  }
  const r = await openLink(env, allow, req, id, f && f.get("pw"), netOf(req), pass);
  const h = { "cache-control": "no-store", ...(r.cookie ? { "set-cookie": r.cookie } : {}) };
  if (!form) return new Response(JSON.stringify({ ok: !!r.ok }), { status: r.ok ? 200 : 410, headers: { ...h, "content-type": "application/json" } });
  return new Response(null, { status: 303, headers: { ...h, location: `/s/${id}${r.ok ? "" : `?no=${r.no}`}` } });
}
/// Echo Premium = a paid plan. The admin has it too, to try things.
/// a plan given by hand on the admin page that has run out counts as over even before the daily job sets it back to free
const premium = (env, user) => (!!user.polar_sub && !giftOver(user)) || isAdminEmail(env, user.email);
/// POST /shares/views {ids} -> {views: {id: n}, names: {id: {title, at}}} for the caller's own links (Echo shows the views on
/// its clip cards; names = titles typed on the site, so Echo can rename the clip)
async function shareViews(req, user, env) {
  const b = await body(req);
  const ids = (Array.isArray(b.ids) ? b.ids : []).map(String).filter((x) => /^[a-z0-9]{6,20}$/.test(x)).slice(0, 500);
  const views = {}, names = {};
  for (let i = 0; i < ids.length; i += 90) {
    const part = ids.slice(i, i + 90);
    const rows = ((await env.DB.prepare(`SELECT id, views, title, named FROM shares WHERE user_id = ? AND id IN (${part.map(() => "?").join(",")})`)
      .bind(user.id, ...part).all()).results) || [];
    for (const r of rows) { views[r.id] = r.views || 0; if (r.named > 0) names[r.id] = { title: r.title, at: r.named }; }
  }
  return json({ views, names });
}
/// 26 Nov 2026: Discord plays a link's video only up to about 100 MB (users' reports, not documented) - over it a
/// 465 MB share-first original got NO preview at all. Bigger files: a picture card (title + thumbnail) instead.
const SHARE_EMBED_MAX = 100e6;
/// 29 Nov 2026: a clip over SHARE_EMBED_MAX can still play in Discord through a Discord-size copy Echo makes (under
/// ~95 MB, kept at pv/<share id>.mp4 next to the link's thumbnail; it doesn't count against the plan and goes when the
/// link goes). Only link previews get it (og:video ...?v=pv); the share page itself plays the full clip.
const PREVIEW_MAX = 95e6;
/// POST /share/preview {path, size?}: without size: {need} = does this clip's link want a Discord-size copy (its file
/// is over SHARE_EMBED_MAX and none is there yet). With size (bytes, <= PREVIEW_MAX): {url} = a presigned PUT for it.
async function sharePreview(req, user, env) {
  const b = await body(req);
  const key = userKey(user, b.path);
  if (!key) return fail("Bad clip path");
  const row = await env.DB.prepare("SELECT id FROM shares WHERE key = ? AND user_id = ? AND (expires = 0 OR expires > ?)").bind(key, user.id, now()).first();
  if (!row) return fail("This clip has no link", 404);
  const pv = `pv/${row.id}.mp4`;
  if (b.size === undefined) {
    const sw = await liveSwap(env, key);
    const o = (sw && (await env.BUCKET.head(sw.tmp))) || (await env.BUCKET.head(key));
    const big = !!o && o.size > SHARE_EMBED_MAX;
    return json({ need: big && !(await env.BUCKET.head(pv)), max: PREVIEW_MAX });
  }
  const size = Math.round(Number(b.size) || 0);
  if (size <= 0 || size > PREVIEW_MAX) return fail(`The Discord copy must be under ${PREVIEW_MAX / 1e6} MB`);
  // only for a clip Discord can't play itself, and one copy per link: else any link (a 1-byte clip) could store
  // 95 MB copies that don't count against the plan
  const sw = await liveSwap(env, key);
  const o = (sw && (await env.BUCKET.head(sw.tmp))) || (await env.BUCKET.head(key));
  if (!o || o.size <= SHARE_EMBED_MAX) return fail("This clip plays in Discord as it is");
  if (await env.BUCKET.head(pv)) return fail("This link has its Discord copy already", 409);
  if (!(await allow(env, `pv:${user.id}`, 60, 86400))) return fail("That's a lot of Discord copies today - try again tomorrow", 429);
  // {parts: true, part} (Echo 2.0.36+): the copy comes in parts like a clip (one request to R2 was slow); older Echo: the link
  if (b.parts) {
    const part = Math.floor(Number(b.part));
    if (!(part >= PART_MIN && part <= PART_MAX)) return fail("Bad part size");
    return json({ id: await startParts(env, user, pv, size, part, dropMulti), part, size });
  }
  await oldEcho(req, env, bump, "discord-copy-link");   // OLD-ECHO before 2.0.36: the Discord copy in one request
  const k = await tempKeys(env, "object-read-write", [pv], UPLOAD_SECONDS);
  if (!k) return fail("Echo Cloud couldn't prepare the upload - try again later", 502);
  const url = await presign({
    method: "PUT", host: `${env.ACCOUNT_ID}.r2.cloudflarestorage.com`, path: `/${env.BUCKET_NAME}/${pv}`,
    accessKey: k.accessKeyId, secretKey: k.secretAccessKey, sessionToken: k.sessionToken,
    expires: UPLOAD_SECONDS, headers: { "content-length": size },
  });
  return json({ url });
}
/// orig (faster-share-links): the link plays a share-first original right now - the player keeps asking for that one
/// size (bytes, link previews only): over SHARE_EMBED_MAX the preview has no video (see there)
/// pv: the link preview plays the Discord-size copy (sharePreview) instead of the clip
function sharePage(req, row, id, prof, orig = false, size = 0, pv = false, marks = "", side = "", fans = 0, gi = "") {
  const u = new URL(req.url), base = `${u.origin}/s/${id}`, link = row.slug ? `${u.origin}/s/${row.slug}` : base;
  const vid = `${base}.mp4${pv ? "?v=pv" : orig ? "?v=o" : ""}`;
  if (pv) size = 0;
  const name = (row.title || row.key.split("/").pop().replace(/\.mp4$/i, "")).trim() || "Echo clip";
  const w = row.w || 1920, h = row.h || 1080;
  const mins = row.dur ? `${Math.floor(row.dur / 60)}:${String(Math.round(row.dur % 60)).padStart(2, "0")}` : "";
  const img = row.thumb ? `${base}.jpg` : `${u.origin}/og.png`;
  const game = shareGame(row);
  const desc = [mins, game, (row.about || "").replace(/\s+/g, " ").slice(0, 200) || "Clipped with Echo, the lightweight clipping app"].filter(Boolean).join(" · ");
  const logo = `<svg viewBox="0 0 64 64" width="20" height="20" aria-hidden="true"><g opacity=".72"><path d="M11.8 40 A21.75 21.75 0 1 1 35.6 53.5 A1.75 1.75 0 0 1 35 50 A18.25 18.25 0 1 0 15 38.7 A1.75 1.75 0 0 1 11.8 40Z" fill="#fff" stroke-width="0"/><path d="M18 16.7 L9.4 21.2 L17.7 26.4Z" fill="#fff" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></g><path d="M27.6 21.4 L43.2 31.9 L27.6 42.4Z" fill="#fff" stroke="#fff" stroke-width="2" stroke-linejoin="round"/></svg>`;
  const html = `<!doctype html><html lang="en" data-type="software" data-radius="round" data-ground="sage" data-buttons="arrow" data-motion><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${esc(name)} - Echo</title>
<meta name="description" content="${esc(desc)}">
<meta name="theme-color" content="#7c5cff">
<meta property="og:site_name" content="Echo">
<meta property="og:title" content="${esc(name)}">
<meta property="og:description" content="${esc(desc)}">
${size > SHARE_EMBED_MAX ? `<meta property="og:type" content="website">
<meta property="og:url" content="${link}">
<meta property="og:image" content="${img}">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="${esc(name)}">
<meta name="twitter:image" content="${img}">` : `<meta property="og:type" content="video.other">
<meta property="og:url" content="${link}">
<meta property="og:image" content="${img}">
<meta property="og:video" content="${vid}">
<meta property="og:video:url" content="${vid}">
<meta property="og:video:secure_url" content="${vid}">
<meta property="og:video:type" content="video/mp4">
<meta property="og:video:width" content="${w}">
<meta property="og:video:height" content="${h}">
<meta name="twitter:card" content="player">
<meta name="twitter:title" content="${esc(name)}">
<meta name="twitter:image" content="${img}">
<meta name="twitter:player" content="${vid}">
<meta name="twitter:player:width" content="${w}">
<meta name="twitter:player:height" content="${h}">`}
<link rel="icon" href="/favicon.svg?v=2" type="image/svg+xml">
<link rel="alternate" type="application/json+oembed" href="${u.origin}/oembed/${id}" title="${esc(name)}">
${clipVideoData(row, { name, link, video: `${base}.mp4`, picture: img, desc, game })}
<link rel="stylesheet" href="/talk.css"><link rel="stylesheet" href="/medal.css">
${SHELL_HEAD}
<script src="/say.js"></script>
<style>
main.xp>section{height:auto!important;min-height:0!important;padding-top:12px!important;padding-bottom:12px!important}main.xp a{color:#efefef;text-decoration:underline;text-underline-offset:3px;text-decoration-color:#efefef44}main.xp a:hover{text-decoration-color:currentColor}
.logo{width:30px;height:30px;border-radius:10px;background:#7c5cff;display:grid;place-items:center}
main.xp{--g:24px;max-width:1440px;margin:0 auto;padding:calc(var(--nav,72px) + 32px) var(--g) 72px}@media(min-width:640px){main.xp{--g:48px}}@media(min-width:1024px){main.xp{--g:80px}}
.player{position:relative;border-radius:20px;overflow:hidden;background:#000}.player::after{content:"";position:absolute;inset:0;border-radius:inherit;box-shadow:inset 0 0 0 1px #ffffff21;pointer-events:none;z-index:4}.player:fullscreen::after{display:none}
video{width:100%;aspect-ratio:${w}/${h};max-height:76vh;display:block;background:#000}
.wm{position:absolute;right:2.5%;bottom:3.5%;height:7.5%;max-height:64px;pointer-events:none;user-select:none}
.player:fullscreen .wm,.player:-webkit-full-screen .wm{max-height:none}
.info{display:grid;grid-template-columns:minmax(0,1fr) auto;grid-template-areas:"tx spec" "who acts";column-gap:24px;align-items:start;margin-top:18px}.info>.tx{grid-area:tx}.info>.who{grid-area:who}.info>.acts{grid-area:acts;align-self:center;margin-top:18px}.info .tx .fa{display:flex;flex-wrap:wrap;align-items:center;gap:6px 8px}.fa__d{opacity:.6}/* the recording facts beside the title, stacked like a small spec sheet; on narrow screens a line under the views */.spec{grid-area:spec;align-self:end;display:flex;flex-direction:column;align-items:flex-end;gap:3px;padding-bottom:3px}.spec span{color:#9c9c9c;font:500 12.5px/1.45 "JetBrains Mono",ui-monospace,monospace;letter-spacing:.08em;text-transform:uppercase}
@media(max-width:640px){.spec{flex-direction:row;flex-wrap:wrap;gap:4px 18px;align-items:center;padding:0}}
.info .gm{display:inline-flex;align-items:center;gap:8px;margin:0 0 8px;color:#bdbdbd;font-size:14px;font-weight:500;text-decoration:none}.info a.gm:hover{color:#fff}.info .gm img{width:20px;height:20px;border-radius:6px}.info .gm+h1{margin-top:0}
@media(max-width:1100px){.info{grid-template-areas:"tx spec" "who acts"}.info>.acts{align-self:center;margin-top:18px}}
@media(max-width:640px){.info{grid-template-columns:minmax(0,1fr);grid-template-areas:"tx" "spec" "who" "acts"}.info>.acts{margin-top:14px}}
h1{font-weight:500;font-size:28px;line-height:1.15;letter-spacing:-.03em;word-break:break-word}
.abt{margin-top:12px;max-width:72ch;color:#d4d4d8;font-size:16px;line-height:1.55;overflow-wrap:anywhere}.fa{color:#a3a3a3;font-size:15px;margin-top:6px}.fa a{color:#c4c4c4}main h1+p.fa a:not([class]){--m-rest:transparent}
.who{display:flex;gap:12px 16px;flex-wrap:wrap;align-items:center;margin-top:18px}.acts{display:flex;gap:8px;flex-wrap:nowrap}
main.xp button.btn{font:inherit;font-weight:500;cursor:pointer}main.xp .btn.sq{width:44px;padding:0;justify-content:center}main.xp .btn.on{border-color:var(--p-accent,#7c5cff);background:rgba(var(--accent-rgb,124,92,255),.15);color:var(--ec-link,#cdbfff)}main.xp .btn.on svg{fill:currentColor}[hidden]{display:none!important}
.fa{font-variant-numeric:tabular-nums}.by>a:has([style*="box-shadow"]){margin-left:4px}.fa .st.bad{color:#ff8b84}.fa .sh{padding:4px 0;border:0;background:none;color:var(--ec-link,#cdbfff);font:inherit;cursor:pointer}.fa .sh:hover{text-decoration:underline;text-underline-offset:3px}

main.xp .btn{display:inline-flex;align-items:center;gap:8px;height:44px;padding:0 20px;border-radius:999px;font-weight:500;border:1px solid #ffffff33;background:transparent;color:#efefef;text-decoration:none;transition:transform .15s,filter .15s}
main.xp .btn svg{width:17px;height:17px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}
main.xp .btn.p{background:var(--p-action,#6a4cf5);border-color:transparent;color:var(--p-action-ink,#fff)}
main.xp .btn:hover{text-decoration:none;transform:translateY(-1px);filter:brightness(1.1)}/* a little see-through, so the clip's glow behind the page shows in them too (21 Dec 2026) */.info .btn.btn{border-color:#ffffff12;border-radius:10px;background:#ffffff0d;transition:background-color .15s ease,border-color .15s ease,transform .15s;-webkit-backdrop-filter:blur(14px) saturate(1.3);backdrop-filter:blur(14px) saturate(1.3);font-size:15px}/* main.xp .btn svg (17px) used to win over this, so the icons looked small next to their words (21 Dec 2026) */main.xp .info .btn svg{width:20px;height:20px;stroke-width:2.1}main.xp .acts #li svg{width:22px;height:22px}.info .btn.btn.on:hover{background:rgba(var(--accent-rgb,124,92,255),.30)}.acts #more svg{width:21px;height:21px;stroke-width:3.4}.acts #li span{font-variant-numeric:tabular-nums}.info .btn.btn:hover{background:#ffffff1f;border-color:#ffffff1f;filter:none;transform:none}.info .btn.btn:active{transform:scale(.97)}.info .btn.btn.on{border-color:transparent;background:rgba(var(--accent-rgb,124,92,255),.20)}.who #fo.btn:not(.on){background:#ffffff1f}@media(max-width:640px){.who #fo{margin-left:auto}}
.promo{margin-top:40px;display:flex;gap:20px;align-items:center;flex-wrap:wrap;background:#151515;border:1px solid #ffffff1f;border-radius:20px;padding:24px}
.promo .logo{width:46px;height:46px;border-radius:14px;flex:none}.promo .logo svg{width:28px;height:28px}
.promo b{display:block;font-size:17px;font-weight:500}.promo p{color:#c4c4c4;font-size:15px;margin-top:2px}
.promo .btn{margin-left:auto}
.pts{display:flex;gap:10px;flex-wrap:wrap;margin-top:6px;color:#a3a3a3;font-size:14px}.pts span+span::before{content:"·";margin-right:10px}
.xp-foot{margin-top:48px;color:#a3a3a3;font-size:14px}
.ep video{cursor:pointer}
.epui{position:absolute;inset:0;pointer-events:none}
.epbig{position:absolute;left:50%;top:50%;width:54px;height:54px;margin:-27px 0 0 -27px;border-radius:50%;background:#1a1a1f8c;backdrop-filter:blur(6px);-webkit-backdrop-filter:blur(6px);display:grid;place-items:center;pointer-events:auto;cursor:pointer;opacity:0;transform:scale(.85);transition:opacity .2s,transform .2s,background .15s}.epbig:hover{background:#1a1a1fb3}
/* the triangle is drawn on its centre of weight, so it needs no nudge; the stroke rounds its corners */
.epbig svg{width:35px;height:35px;fill:#fff;stroke:#fff;stroke-width:2;stroke-linejoin:round}
.ep.paused .epbig{opacity:1;transform:none}
.epbar{position:absolute;left:0;right:0;bottom:0;padding:34px 16px 10px;background:linear-gradient(transparent,#000c);pointer-events:auto;transition:opacity .25s;-webkit-user-select:none;user-select:none}
.ep.idle .epbar{opacity:0}.ep.idle{cursor:none}
.eptl{position:relative;height:18px;display:flex;align-items:center;cursor:pointer;touch-action:none;outline:none}
.eptrack{position:relative;width:100%;height:6px;border-radius:6px;background:#ffffff33;overflow:hidden;transition:height .12s}
.eptl:hover .eptrack,.ep.seeking .eptrack{height:9px}
.eptrack i{position:absolute;inset:0;transform-origin:0 50%;transform:scaleX(0)}
.epbuf{background:#ffffff40}.epdone{background:var(--p-accent,#7c5cff)}
/* the Echo editor's knob: a ring in the accent colour around the dark panel, a soft ring around it while dragging */.epknob{position:absolute;top:50%;width:16px;height:16px;margin:-8px 0 0 -8px;box-sizing:border-box;border-radius:50%;background:#151518;border:2.5px solid rgb(var(--accent-rgb,124,92,255));box-shadow:0 2px 6px #0007;transform:scale(0);transition:transform .15s ease,box-shadow .15s ease}.ep.seeking .epknob{box-shadow:0 0 0 5px rgba(var(--accent-rgb,124,92,255),.2),0 2px 6px #0007}
.eptl:hover .epknob,.ep.seeking .epknob,.eptl:focus-visible .epknob{transform:scale(1)}
.eptip{position:absolute;bottom:22px;transform:translateX(-50%);background:#16161ae6;border:1px solid #26262c;border-radius:6px;padding:2px 7px;font-size:12.5px;font-weight:600;opacity:0;pointer-events:none;transition:opacity .12s;white-space:nowrap}
.eptl:hover .eptip,.eptk:hover .epvtip,.eptk:focus-visible .epvtip{opacity:1}.eptk{position:relative}.epvtip{left:50%;bottom:30px;font-family:"JetBrains Mono",ui-monospace,monospace;font-variant-numeric:tabular-nums}
.eprow{display:flex;align-items:center;gap:6px;margin-top:4px}
.epb{width:38px;height:38px;border:0;border-radius:10px;background:none;color:#fff;display:grid;place-items:center;cursor:pointer;transition:background .15s}
.epb:hover{background:#ffffff1f}.epb svg{width:22px;height:22px;fill:#fff}
.epb svg .w{fill:none;stroke:#fff;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}
.eptime{font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px;font-weight:600;font-variant-numeric:tabular-nums;color:#f5f5f7;margin-left:6px;white-space:nowrap}.eptime i,.eptime span{font-style:normal;color:#ffffff99;font-weight:400}
.epgrow{flex:1}
.epsp,.eplbl{height:34px;border:0;border-radius:10px;background:none;color:#fff;cursor:pointer;white-space:nowrap;font:inherit;transition:background .15s}.epsp{display:flex;align-items:center;gap:6px;padding:0 10px}.epsp:hover,.eplbl:hover{background:#ffffff14}
.epsp span,.eplbl{font-size:11px;font-weight:600;letter-spacing:1.4px;text-transform:uppercase;color:#ffffffb3}.eplbl{padding:0 6px;min-width:44px}.eplbl:hover{color:#fff}
.epsp b{font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px;font-weight:600;font-variant-numeric:tabular-nums}.epsp.on b{color:var(--ec-link,#9d85ff)}
.epvol{display:flex;align-items:center;gap:2px;margin:0 2px 0 0;padding-right:8px;height:34px;border-radius:10px;transition:background .15s}.epvol:hover{background:#ffffff14}.epvol .eplbl:hover{background:none}
.eptk{display:flex;align-items:center;height:28px;cursor:pointer;touch-action:none;outline:none;border-radius:6px}.eptk:focus-visible{box-shadow:0 0 0 2px var(--p-accent,#7c5cff)}
.eptk svg{display:block;overflow:visible}.eptk path{fill:#ffffff2e;transition:fill .12s}.eptk:hover path{fill:#ffffff42}.epvol .eptk path.on{fill:#ffffffeb}.epvol .eptk.muted path.on{fill:#ffffff52}
.epsm{position:absolute;z-index:3;right:16px;bottom:72px;width:200px;max-width:calc(100% - 32px);max-height:calc(100% - 84px);overflow:auto;box-sizing:border-box;padding:6px;border-radius:14px;background:#16161a;border:1px solid #26262c;box-shadow:0 14px 40px #000000aa;pointer-events:auto;font-family:Cantarell,system-ui,sans-serif}
.epsm.over{bottom:8px;max-height:calc(100% - 16px)}
.epsm p{margin:0;height:30px;line-height:30px;padding:0 10px;font-size:12.5px;font-weight:600;color:#a0a0ab}
.eplist button{display:flex;align-items:center;gap:8px;width:100%;height:32px;padding:0 10px 0 8px;border:0;border-radius:10px;background:none;color:#f5f5f7;font:inherit;font-size:14px;cursor:pointer;transition:background .15s}
.eplist button:hover{background:#ffffff0f}.eplist svg{width:16px;height:16px;fill:none;stroke:var(--ec-link,#9d85ff);stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round;visibility:hidden}
.eplist button.on{color:var(--ec-link,#9d85ff);font-weight:600}.eplist button.on svg{visibility:visible}.eplist em{margin-left:auto;font-style:normal;font-size:12.5px;color:#6b6b76;font-weight:400}
.epother{display:flex;align-items:center;gap:6px;margin-top:6px;padding:6px 4px 0 10px;border-top:1px solid #26262c}
.epother span{flex:1;font-size:12.5px;color:#a0a0ab}
.epother button{transition:background-color .15s ease,color .15s ease,border-color .15s ease;display:grid;place-items:center;width:28px;height:28px;padding:0;border:0;border-radius:6px;background:#1e1e23;cursor:pointer}.epother button:hover{background:#34343c}
.epother button svg{width:14px;height:14px;fill:none;stroke:#f5f5f7;stroke-width:1.8;stroke-linecap:round}
.epother input{width:60px;height:28px;box-sizing:border-box;padding:0 4px;border:1px solid transparent;border-radius:6px;background:none;color:#f5f5f7;font:inherit;font-size:14px;font-weight:600;text-align:center;outline:none}
.epother input:hover{border-color:#26262c}.epother input:focus{border-color:var(--p-accent,#7c5cff);background:#1e1e23}
.epline{position:relative;height:26px;margin:0 10px;cursor:pointer;touch-action:none;outline:none}
.epline i,.epline b{position:absolute;left:0;top:11px;height:4px;border-radius:2px}.epline i{right:0;background:#26262c}.epline b{background:var(--p-accent,#7c5cff)}.epline:hover b{background:var(--ec-link,#9d85ff)}
.epline u{position:absolute;top:11.5px;width:3px;height:3px;margin-left:-1.5px;border-radius:50%;background:#f5f5f759}
.epline s{position:absolute;top:6px;width:14px;height:14px;margin-left:-7px;border-radius:50%;background:#fff;border:1px solid #00000024;box-sizing:border-box;box-shadow:0 1px 4px #0006}
.epline:focus-visible s{outline:2px solid var(--ec-link,#9d85ff);outline-offset:2px}
@media(max-width:520px){.epsp span{display:none}}
/* full screen: the page may be zoomed (--z, big screens), so the screen height is divided back */
.ep:is(:fullscreen,:-webkit-full-screen){border-radius:0;border:0;display:flex;align-items:center}.ep:is(:fullscreen,:-webkit-full-screen) video{max-height:none;width:100%;height:calc(100vh / var(--z, 1));aspect-ratio:auto;object-fit:contain}
.ep.touch .epbig{opacity:0;pointer-events:none;z-index:2;width:50px;height:50px;margin:-25px 0 0 -25px}.ep.touch .epbig svg{width:32px;height:32px}.ep.touch .epbar{padding-top:18px}
.ep.touch:not(.idle) .epbig,.ep.touch.paused .epbig{opacity:1;transform:none;pointer-events:auto}

.ep.touch.idle .epui{pointer-events:none}.ep.touch.idle .epbar{pointer-events:none}
.ep.touch .eptrack{height:8px}.ep.touch .epknob{transform:scale(1)}
.ep.touch .epvol .eptk{display:none}.ep.touch .eptip{display:none}
.ep:-webkit-full-screen{border-radius:0;border:0;width:100%;height:100%}
.ep:-webkit-full-screen video{max-height:none;height:100vh}
.by{display:inline-flex;align-items:center;gap:12px;color:#f5f5f7;text-decoration:none}main.xp .by a{color:inherit;text-decoration:none}.by>a{display:flex;border-radius:50%}.by>a :is(img,i){transition:box-shadow .15s}.by>a:hover :is(img,i){box-shadow:0 0 0 2px #0a0a0a,0 0 0 4px var(--p-accent,#7c5cff)}main.xp .by .by__n:hover{text-decoration:underline;text-underline-offset:3px}.by span{min-width:0}.by__n{font-weight:500}.by .bd{position:relative;width:20px;height:20px;--s:20px;display:inline-grid;place-items:center;flex:none;cursor:default}.by__r{display:flex;flex-wrap:wrap;align-items:center;gap:4px 6px}.by .bd svg{stroke-width:2.3}${BADGE_TIP_CSS}.by .bd .ti{width:42px;height:42px;border-radius:10px}.by .bd .tip span{min-width:auto}
.by img,.by i{width:44px;height:44px;border-radius:50%;object-fit:cover;flex:none}.by i{display:grid;place-items:center;font-style:normal;font-size:17px;color:#fff}.by a>i:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}.by small{display:block;color:#a3a3a3;font-size:14px}
@media(max-width:640px){main.xp{padding-top:calc(var(--nav,72px) + 16px)}h1{font-size:20px}.acts{width:100%;flex-wrap:nowrap}.acts .btn:not(.sq){flex:1 1 auto;min-width:0;justify-content:center;padding:0 12px;white-space:nowrap}.acts #li.btn{flex:none;min-width:44px}.acts #li.none span{display:none}.acts #cp.btn{padding:0 8px;font-size:15px}.acts .btn span{overflow:hidden;text-overflow:ellipsis}.acts svg{flex:none}.acts .dl.dl{flex:none;width:44px;padding:0}.acts .dl span{display:none}.promo .btn{margin-left:0;width:100%;justify-content:center}.top{display:none}}
${SIDE_CSS}
</style></head><body>
${SHELL_HEADER}
<main id="top" class="xp">${row.thumb ? `<div class="xp-bk" aria-hidden="true"><img src="${base}.jpg" alt=""></div>` : ""}
<div class="lay${side ? "" : " one"}"><div>
<div class="player" data-id="${id}"${isPublic(row) ? ' data-public="1"' : ""}><video src="${vid}" ${row.thumb ? `poster="${base}.jpg"` : ""} controls autoplay playsinline preload="metadata"></video>${row.wm === "kimbo" || row.wm === "echo" || row.wm === "link" ? `<img class="wm" src="/wm/${row.wm}.png" alt="">` : ""}</div>
<div class="info"><div class="tx">${game ? (isPublic(row) ? `<a class="gm" href="/clips?game=${encodeURIComponent(game)}">${gi ? `<img src="/g/${esc(gi)}.png" alt="">` : ""}${esc(game)}</a>` : `<span class="gm">${esc(game)}</span>`) : ""}<h1 data-raw>${esc(name)}</h1><p class="fa">${[row.views > 0 ? `${short(row.views)} view${row.views === 1 ? "" : "s"}` : "", ago(isPublic(row) ? row.public_at : row.created)].filter(Boolean).map((x) => `<span class="fa__t">${x}</span>`).join(`<span class="fa__d" aria-hidden="true">·</span>`)}</p>${aboutHtml(row, esc)}</div>
${recChips(row).replace('class="rec"', 'class="spec"')}
<div class="who">${prof ? `<div class="by"><a href="/u/${prof.handle}" tabindex="-1" aria-hidden="true">${prof.avatar ? `<img src="/u/${prof.handle}/avatar.jpg?v=${prof.avatar}" alt=""${prof.look && prof.look.face ? ` style="${prof.look.face}"` : ""}>` : `<i style="background:${cleanColor(prof.color)}${prof.look && prof.look.face ? `;${prof.look.face}` : ""}">${esc((prof.name || prof.handle)[0].toUpperCase())}</i>`}</a><span><span class="by__r"><a class="by__n" data-raw href="/u/${prof.handle}"${prof.look && prof.look.name ? ` style="${prof.look.name}"` : ""}>${esc(prof.name || prof.handle)}</a>${marks}</span><small>${fans ? `${short(fans)} follower${fans === 1 ? "" : "s"}` : `@${esc(prof.handle)}`}</small></span></div><button class="btn" id="fo" data-h="${esc(prof.handle)}" hidden>Follow</button>` : ""}</div>
<div class="acts">${isPublic(row) ? `<button class="btn${row.likes ? "" : " none"}" id="li" aria-pressed="false" aria-label="Like"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 20.3 4.6 13A4.9 4.9 0 0 1 12 6.6a4.9 4.9 0 0 1 7.4 6.4z"/></svg><span>${row.likes || "Like"}</span></button>` : ""}<button class="btn" id="cp" data-u="${link}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1"/></svg><span>Copy link</span></button><a class="btn dl" href="${vid}" download title="Download"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11m0 0-4-4m4 4 4-4M5 20h14"/></svg><span>Download</span></a><button class="btn sq" id="more" type="button" aria-label="More"></button></div></div>
${isPublic(row) ? `<section class="talk" id="talk" aria-label="Comments"></section>` : ""}
</div>${side ? `<aside class="side">${side}` : ""}
<div class="promo"><span class="logo">${logo.replace('width="20" height="20"', 'width="28" height="28"')}</span>
<div><b>Clip your own moments with Echo</b><p>Free and light enough for low-end PCs. Press one key to save what just happened.</p>
<div class="pts"><span>No ads</span><span>No account needed</span><span>Copy straight into Discord</span><span>Windows &amp; Linux</span></div></div>
<a class="btn p" href="https://echoclip.link/download">Get Echo, it's free</a></div>
${side ? "</aside>" : ""}</div>
<p class="xp-foot">Shared with <a href="/">Echo</a> · <a href="/guidelines">Guidelines</a> · <a href="/terms">Terms</a></p>
</main>
${SHELL_FOOTER}
<script src="/player.js" defer></script>
<script src="/ask.js" defer></script>
<script src="/talk.js" defer></script><script src="/postclip.js" defer></script><script src="/followfx.js" defer></script><script src="/clip.js" defer></script><script src="/namecard.js" defer></script><script src="/upnext.js" defer></script>
</body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: {
    "content-type": "text/html; charset=utf-8", "cache-control": row.gate ? "private, no-store" : `public, max-age=${isPublic(row) ? 60 : 300}`,
    // only our own player script (/player.js); the video and poster come from this site
    "content-security-policy": SITE_CSP,
    "x-content-type-options": "nosniff", "referrer-policy": "no-referrer",
  } });
}


// ----- paid plans through Polar (merchant of record: handles payment, VAT, invoices, cancelling) -----
/// Polar's API version, pinned (7 Dec 2026): without the header Polar uses its current version, which moves on its
/// own each quarter (2027-01 on 11 Jan 2027, with checkout changes). 2026-10 is what requests already got since 1 Oct,
/// so pinning it changed nothing; Polar retires it in early July 2027 - move it on before then (Echo CLAUDE.md
/// reminder). An unknown or retired version answers 404.
const POLAR_VERSION = "2026-10";

async function polar(env, method, path, b) {
  if (!env.POLAR_TOKEN) throw new Error("POLAR_TOKEN missing");
  const r = await fetch(`${env.POLAR_API || "https://api.polar.sh"}${path}`, {
    method,
    headers: { authorization: `Bearer ${env.POLAR_TOKEN}`, "content-type": "application/json", accept: "application/json", "polar-version": POLAR_VERSION },
    body: b ? JSON.stringify(b) : undefined,
  });
  const t = await r.text();
  if (!r.ok) {
    console.log("polar", method, path, r.status, t.slice(0, 800));
    throw new Error(`polar ${r.status}`);
  }
  try { return JSON.parse(t); } catch { return {}; }
}


// ----- Echo Premium given by hand (admin page) -----
// It lives in its own columns (gift_gb, gift_until; 0 = until taken away) next to a Polar plan's (paid_*), and
// planstate.js works out the plan from both: the bigger one counts, and when one ends the other is still there.
// polar_sub = "gift:admin" while the given plan is the only one, so everything that asks "has Premium?" gives the same answer.
const isGift = (user) => String((user && user.polar_sub) || "").startsWith("gift:");
const giftOver = (user) => isGift(user) && user.plan_until > 0 && user.plan_until < now();
const freeBytes = (env) => Number(env.FREE_GB || 5) * GB;
async function userOfWho(env, who) {
  who = String(who || "").trim();
  if (who.includes("@") && who.indexOf("@") > 0) return env.DB.prepare("SELECT * FROM users WHERE email = ?").bind(who.toLowerCase()).first();
  return env.DB.prepare("SELECT u.* FROM users u JOIN profiles p ON p.user_id = u.id WHERE p.handle = ?").bind(handleOf(who)).first();
}
/// { who: email / @name / profile link, gb: 250 | 500 | 1000, or 0 = take it away, days: 0 = until taken away }
async function premiumGive(env, b) {
  const u = await userOfWho(env, b.who);
  if (!u) return { error: "No account with that email or @name", status: 404 };
  const gb = Math.round(Number(b.gb) || 0), days = Math.max(0, Math.min(3650, Math.round(Number(b.days) || 0)));
  const p = await profileOf(env, u.id), name = p ? `@${p.handle}` : u.email;
  if (!gb) {
    if (!(u.gift_gb > 0)) return { error: u.polar_sub ? "That's a plan they pay for - it ends on Polar" : "They don't have Echo Premium", status: 409 };
    await env.DB.prepare("UPDATE users SET gift_gb = 0, gift_until = 0 WHERE id = ?").bind(u.id).run();
    const s = await settle(env, u.id, freeBytes(env));
    await modLog(env, "admin", "took Echo Premium away", name, `${planName(u.gift_gb)}${s && s.gb ? ` · ${s.plan} paid plan stays` : ""}`, u.id);
    return { ok: true };
  }
  if (![250, 500, 1000].includes(gb)) return { error: "Pick 250 GB, 500 GB or 1 TB" };
  // next to a paid plan it only counts while it's bigger; the paid plan is never touched (it ends on Polar)
  const until = days ? now() + days * 86400 : 0;
  await env.DB.prepare("UPDATE users SET gift_gb = ?, gift_until = ? WHERE id = ?").bind(gb, until, u.id).run();
  await settle(env, u.id, freeBytes(env));
  await modLog(env, "admin", `gave Echo Premium ${planName(gb)}`, name, (until ? `until ${new Date(until * 1000).toISOString().slice(0, 10)}` : "until taken away") + (u.paid_sub ? ` · they also pay for ${planName(u.paid_gb)}` : ""), u.id);
  return { ok: true };
}
/// who has Echo Premium given by hand right now
async function premiumGifts(env) {
  const r = await env.DB.prepare("SELECT u.email, u.gift_gb, u.gift_until, p.handle FROM users u LEFT JOIN profiles p ON p.user_id = u.id WHERE u.gift_gb > 0 ORDER BY u.email LIMIT 200").all();
  return (r.results || []).map((x) => ({ email: x.email, handle: x.handle || "", plan: planName(x.gift_gb), until: x.gift_until || 0 }));
}
/// once a day: given plans whose time is up end - back to a paid plan if there is one, else free (the files then
/// follow the new limit, like an ended paid plan)
async function endGifts(env) {
  await migrate(env);   // the daily job can come before any visit has added the plan columns
  const r = await env.DB.prepare("SELECT id, gift_gb FROM users WHERE gift_gb > 0 AND gift_until > 0 AND gift_until < ?").bind(now()).all();
  for (const u of r.results || []) {
    await env.DB.prepare("UPDATE users SET gift_gb = 0, gift_until = 0 WHERE id = ?").bind(u.id).run();
    const s = await settle(env, u.id, freeBytes(env));
    await modLog(env, "server", "Echo Premium ran out", u.id, `${planName(u.gift_gb)} -> ${s ? s.plan : "free"}`, u.id);
  }
}
let plansCache = null, plansAt = 0;
/// products for sale: [{id, name, gb, interval, price, currency}], small first, monthly before yearly
async function plans(env) {
  if (plansCache && now() - plansAt < 600) return plansCache;
  const j = await polar(env, "GET", "/v1/products/?is_recurring=true&is_archived=false&limit=100");
  plansCache = (j.items || []).map((p) => {
    const pr = (p.prices || []).find((x) => x.amount_type === "fixed" && !x.is_archived);
    const gb = Number(p.metadata && p.metadata.quota_gb);
    if (!pr || !gb) return null;
    return { id: p.id, name: p.name, gb, interval: p.recurring_interval, price: pr.price_amount / 100, currency: pr.price_currency };
  }).filter(Boolean).sort((a, b) => a.gb - b.gb || (a.interval === "month" ? -1 : 1));
  plansAt = now();
  return plansCache;
}

async function portal(user, env) {
  if (coinPaid(user)) return fail(`You paid Echo Premium ${user.plan} with crypto until ${fmtDay(user.plan_until)}. It ends by itself, there's nothing to cancel.`, 409);
  if (isGift(user)) return fail(user.plan_until ? `Echo gave you Echo Premium ${user.plan} until ${new Date(user.plan_until * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" })}. There's nothing to pay or manage.` : `Echo gave you Echo Premium ${user.plan}. There's nothing to pay or manage.`, 409);
  const j = await polar(env, "POST", "/v1/customer-sessions/", { external_customer_id: user.id });
  return json({ url: j.customer_portal_url, portal: true });
}

async function checkout(req, user, env, origin) {
  const b = await body(req);
  const p = (await plans(env)).find((x) => x.id === b.product_id);
  if (!p) return fail("That plan isn't available");
  // already paying: switching plan or cancelling happens on Polar's subscription page
  // a plan given by hand doesn't stop anyone from buying one (the paid plan then takes its place)
  if (user.polar_sub && !offPolar(user)) return portal(user, env);
  const page = await pickPage(env, req, p, isAdminEmail(env, user.email), b.way);
  if (page) return json({ url: (await handMake(env, user, origin, page)).url });
  if (coinPaid(user) && p.gb <= user.coin_gb) return fail(`You paid for ${planName(user.coin_gb)} with crypto until ${fmtDay(user.coin_until)}. A card plan of this size would be paid twice.`, 409);
  const j = await polar(env, "POST", "/v1/checkouts/", {
    products: [p.id],
    external_customer_id: user.id,
    customer_email: user.email,
    metadata: { echo_user: user.id },
    success_url: `${origin}/thanks?gb=${p.gb}&checkout_id={CHECKOUT_ID}`,   // Polar puts the number in (thanks.js)
  });
  return json({ url: j.url });
}

/// Standard Webhooks signature (Polar): polarsig.js
const polarVerify = (req, env, raw) => polarSigOk(req, env, raw, now());

async function polarWebhook(req, env) {
  const raw = await req.text();
  if (!(await polarVerify(req, env, raw))) return fail("bad signature", 403);
  let ev;
  try { ev = JSON.parse(raw); } catch { return fail("bad json"); }
  const type = String(ev.type || ""), s = ev.data || {};
  if (type.startsWith("order.")) { await orderEvent(env, type, s, mailKey); return json({ ok: true }, 202); }
  if (!type.startsWith("subscription.")) return json({ ok: true }, 202);
  const uid = (s.customer && s.customer.external_id) || (s.metadata && s.metadata.echo_user);
  const user = uid && (await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(uid).first());
  if (!user) { console.log("polar: no Echo user for", type, s.id, uid); return json({ ok: true }, 202); }
  // a late retry of an older event must not undo a newer one (e.g. "active" arriving after "revoked")
  const at = Date.parse(s.modified_at || ev.timestamp || "") || 0;
  if (!(await newerEvent(env, uid, at))) { console.log("polar: old event skipped", type, s.id); return json({ ok: true }, 202); }
  let gb = Number(s.product && s.product.metadata && s.product.metadata.quota_gb);
  if (!gb && s.product_id) {
    try { const p = await polar(env, "GET", `/v1/products/${s.product_id}`); gb = Number(p.metadata && p.metadata.quota_gb); } catch { /* logged */ }
  }
  // active until the paid period ends (also after cancelling); "revoked" = access is over
  const live = type !== "subscription.revoked" && ["active", "trialing", "past_due"].includes(s.status);
  if (live && gb) {
    const until = s.current_period_end ? Math.floor(Date.parse(s.current_period_end) / 1000) || 0 : 0;
    // real monthly amount after discounts (stats page): a 100% code like FREETEST = 0; "once" discounts only
    // lower the first payment, so they count at full price
    const cur = String(s.currency || "eur").toLowerCase();
    let cents = Number(s.amount) || 0;
    const dc = s.discount;
    if (dc && dc.duration !== "once") {
      if (dc.type === "percentage") cents = Math.round(cents * (1 - (Number(dc.basis_points) || 0) / 10000));
      else if (dc.type === "fixed") cents = Math.max(0, cents - (Number((dc.amounts && dc.amounts[cur]) ?? dc.amount) || 0));
    }
    if (s.recurring_interval === "year") cents = Math.round(cents / 12);
    // the paid plan goes in its own place; a given plan next to it stays (planstate.js: the bigger one counts)
    await env.DB.prepare("UPDATE users SET paid_sub = ?, paid_gb = ?, paid_until = ?, paid_ends = ?, sub_cents = ?, sub_currency = ? WHERE id = ?")
      .bind(s.id, gb, until, s.cancel_at_period_end ? until : 0, cents, cur.toUpperCase(), uid).run();
    const p = await settle(env, uid, freeBytes(env));
    console.log("polar:", type, uid, "paid", planName(gb), "->", p && p.plan);
  } else if (!live && (user.paid_sub === s.id || (!user.paid_sub && user.polar_sub === s.id))) {   // another subscription ending leaves this one
    await env.DB.prepare("UPDATE users SET paid_sub = NULL, paid_gb = 0, paid_until = 0, paid_ends = 0, sub_cents = -1, sub_currency = NULL WHERE id = ?").bind(uid).run();
    const p = await settle(env, uid, freeBytes(env));
    console.log("polar:", type, uid, "paid plan over ->", p && p.plan);
  }
  return json({ ok: true }, 202);
}

// ----- downloads: the GitHub repo is private, so /download/<what> redirects to a short-lived signed GitHub link -----
// Secret GITHUB_TOKEN = fine-grained token, only repo Resister0/echo, permission "Contents: Read-only".
const DOWNLOADS = {
  "windows": "Echo-Setup.exe",
  // 2.0 (10 Nov 2026): the native app + libmpv-2.dll + tools/ as one zip. No fallback to the old EchoClip.exe / Echo.exe
  // files: those are the old Tauri app (native Echo only)
  "windows-portable": "Echo-Windows-portable.zip",
  "linux": "Echo-x86_64.AppImage",
  "linux-tar": "Echo-linux-x86_64.tar.gz",
};
// Releases are built in two places: the PUBLIC repo Resister0/echoclip (traceable builds, needed for code
// signing later; its files download without a token) and, as a fallback, the private repo Resister0/echo
// (needs GITHUB_TOKEN). Both publish a release "latest" titled "Echo 1.0.<n>" with the same number;
// for each file the newest release that has it wins, the public one on a tie.
const releaseCache = new Map();   // repo -> { at, rel }
const relSaved = new Map();       // repo -> when this Worker copy last saved the release to D1 (table lastrel)
const ghFetch = (env, url, accept, auth = true) => fetch(url, {
  headers: { ...(auth && env.GITHUB_TOKEN ? { authorization: `Bearer ${env.GITHUB_TOKEN}` } : {}), accept, "user-agent": "echo-cloud", "x-github-api-version": "2022-11-28" },
  redirect: "manual",
});
const publicRepo = (env) => env.PUBLIC_REPO || "Resister0/echoclip";
const privateRepo = (env) => env.GITHUB_REPO || "Resister0/echo";
// ----- update channels (17 Nov 2026): stable (default) / beta / dev -----
// stable = the release "latest" exactly as before. beta / dev = their own GitHub releases (tags "beta" / "dev",
// built from the public repo's beta / dev branches) that the release job pushes here with {channel}. Echo asks
// /update/...?ch=beta|dev; dev also needs the header x-echo-code = the dev code (devcode.js: the admin page's, else
// secret DEV_CODE). A wrong / missing code, an unknown channel or no code set = stable.
const CHANNELS = ["stable", "beta", "dev"];
const CHANNEL_ROW = { stable: 1, beta: 2, dev: 3 };   // pushedrel.id (stable keeps id 1 = the old row)
const CHANNEL_TAG = { stable: "latest", beta: "beta", dev: "dev" };
/// the channels whose builds a channel is offered: each channel + every more stable one (nobody gets stuck behind)
const channelsFor = (ch) => ch === "dev" ? ["dev", "beta"] : ch === "beta" ? ["beta"] : [];
/// POST /channel/check {code} -> {ok} (Settings > Update channel checks the dev code before saving it)
async function channelCheck(req, env) {
  if (!(await allow(env, `chcheck:${netOf(req)}`, 10, 3600))) return fail("Too many tries - wait an hour", 429);
  const b = await body(req);
  return json({ ok: sameSecret(String(b.code || "").trim(), await devCode(env)) });
}

/// the GitHub release "latest" of one repo (cached 2 min), or null
async function releaseOf(env, repo, isPublic) {
  // the public build tells us about each release itself (POST /release/push) - no GitHub lookup needed
  // (some Cloudflare locations couldn't read GitHub and kept offering 1.0.37)
  if (isPublic) { const p = await pushedRelease(env); if (p) return p; }
  const c = releaseCache.get(repo);
  // 2 min: right after a release, Cloudflare locations kept saying "newest version" for up to 5 min
  if (c && now() - c.at < (c.rel ? 120 : 15)) return c.rel;
  const url = `https://api.github.com/repos/${repo}/releases/tags/latest`;
  let r = null;
  try {
    r = isPublic || env.GITHUB_TOKEN ? await ghFetch(env, url, "application/vnd.github+json") : null;
    // the token may only be allowed for the private repo: public releases can be read without it
    if (r && !r.ok && isPublic && env.GITHUB_TOKEN) r = await ghFetch(env, url, "application/vnd.github+json", false);
  } catch (e) { console.log("github: release lookup error", repo, e && e.message); r = { ok: false, status: 0, text: async () => "" }; }
  // last good answer, shared by all Worker copies in this Cloudflare location (survives a GitHub hiccup /
  // rate limit, which used to make /update say "up to date" now and then)
  const ck = new Request(`https://echoclip.link/_cache/release/${repo}`);
  let rel = null;
  if (r && r.ok) {
    rel = await r.json();
    rel.public = isPublic;
    try { await caches.default.put(ck, new Response(JSON.stringify(rel), { headers: { "content-type": "application/json", "cache-control": "max-age=604800" } })); } catch {}
    // and in D1 (one copy for every Cloudflare location), at most every 10 min per Worker copy
    if (now() - (relSaved.get(repo) || 0) > 600 && env.DB) {
      relSaved.set(repo, now());
      try {
        await env.DB.prepare("CREATE TABLE IF NOT EXISTS lastrel (repo TEXT PRIMARY KEY, rel TEXT NOT NULL, at INTEGER NOT NULL)").run();
        const slim = { name: rel.name, body: rel.body, published_at: rel.published_at, created_at: rel.created_at, public: rel.public,
          assets: (rel.assets || []).map((a) => ({ id: a.id, name: a.name, url: a.url, browser_download_url: a.browser_download_url })) };
        await env.DB.prepare("INSERT OR REPLACE INTO lastrel (repo, rel, at) VALUES (?, ?, ?)").bind(repo, JSON.stringify(slim), now()).run();
      } catch (e) { console.log("github: saving last release failed", e && e.message); }
    }
  } else {
    if (r && r.status !== 404) console.log("github: release lookup failed", repo, r.status, (await r.text()).slice(0, 200));
    // 404 = the release is being rebuilt right now (its files are gone too): nothing to offer, like before.
    // Any other failure (rate limit, bad token): public releases can be read from github.com itself (no API
    // limit - the API kept failing and /update offered the stale 1.0.37 while 1.0.43 was out),
    // else the last good release
    if (r && r.status !== 404 && isPublic) rel = await releaseFromWeb(repo).catch((e) => { console.log("github: web lookup error", e && e.message); return null; });
    const fromWeb = !!rel;
    if (r && r.status !== 404 && !rel) rel = (c && c.rel) || null;
    if (r && r.status !== 404 && !rel) try { const hit = await caches.default.match(ck); if (hit) rel = await hit.json(); } catch {}
    if (r && r.status !== 404 && !rel && env.DB) try {
      const row = await env.DB.prepare("SELECT rel FROM lastrel WHERE repo = ?").bind(repo).first();
      if (row) rel = JSON.parse(row.rel);
    } catch {}
    if (rel && !fromWeb) console.log("github: using the last known release of", repo, relVersion(rel));
  }
  releaseCache.set(repo, { at: now(), rel });
  return rel;
}
/// the public release "latest" without the GitHub API: title + notes from the releases feed, files checked
/// with HEAD on their github.com download links (302 = there). Same shape as the API answer.
async function releaseFromWeb(repo) {
  const feed = await fetch(`https://github.com/${repo}/releases.atom`, { headers: { "user-agent": "echo-cloud", accept: "application/atom+xml" } });
  if (!feed.ok) { console.log("github: releases feed failed", repo, feed.status); return null; }
  const xml = await feed.text();
  const entry = (xml.match(/<entry>([\s\S]*?)<\/entry>/) || [])[1] || "";
  const unesc = (t) => t.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
  const name = unesc(((entry.match(/<title[^>]*>([\s\S]*?)<\/title>/) || [])[1] || "").trim());
  const tag = (((entry.match(/<link[^>]*href="([^"]+)"/) || [])[1] || "").match(/\/releases\/tag\/([^"/?#]+)/) || [])[1];
  if (!/\d+\.\d+\.\d+/.test(name) || tag !== "latest") { console.log("github: releases feed has no usable entry", repo, name, tag); return null; }
  const html = unesc((entry.match(/<content[^>]*>([\s\S]*?)<\/content>/) || [])[1] || "");
  const body = unesc(html.replace(/<br\s*\/?>/gi, "\n").replace(/<\/(p|li|div|h\d)>/gi, "\n").replace(/<[^>]+>/g, ""));
  const updated = ((entry.match(/<updated>([^<]+)<\/updated>/) || [])[1] || "").trim();
  const v = (name.match(/\d+\.\d+\.\d+/) || [])[0];
  const names = [];
  for (const f of [...Object.values(DOWNLOADS), "Echo.exe"]) names.push(f, `${f}.sig`);
  const have = await Promise.all(names.map(async (n) => {
    try {
      const h = await fetch(`https://github.com/${repo}/releases/download/latest/${encodeURIComponent(n)}`, { method: "HEAD", redirect: "manual", headers: { "user-agent": "echo-cloud" } });
      return h.status >= 300 && h.status < 400;
    } catch { return false; }
  }));
  const assets = names.filter((n, i) => have[i]).map((n) => ({ id: `web:${v}:${n}`, name: n,
    browser_download_url: `https://github.com/${repo}/releases/download/latest/${encodeURIComponent(n)}` }));
  if (!assets.length) { console.log("github: no release files found on the web for", repo, v); return null; }
  console.log("github: API failed, read", repo, v, "from github.com (", assets.length, "files)");
  return { name, body, published_at: updated, created_at: updated, public: true, assets };
}
const relVersion = (rel) => rel && ((rel.name || "").match(/\d+\.\d+\.\d+(?:-[a-z]+\.\d+)?/) || [])[0];
/// the release the public build pushed last (D1 table pushedrel, cached 30 s per Worker copy), or null.
/// While a new build is replacing "latest" its files are briefly gone - the push only arrives once they're up.
// one entry per channel ("stable" = pushedrel id 1, the row it always used)
const pushedCache = new Map();
async function pushedRelease(env, channel = "stable") {
  const c = pushedCache.get(channel);
  if (c && now() - c.at < 30) return c.rel;
  let rel = null;
  try {
    const row = await env.DB.prepare("SELECT rel FROM pushedrel WHERE id = ?").bind(CHANNEL_ROW[channel] || 1).first();
    if (row) rel = JSON.parse(row.rel);
  } catch { /* table not there yet = never pushed */ }
  pushedCache.set(channel, { at: now(), rel });
  return rel;
}
/// POST /release/push from the public repo's release job, header x-release-key = secret RELEASE_KEY
/// (also a GitHub secret in Resister0/echoclip). Body {version, notes, files: [names], sigs: {name: text}}.
async function releasePush(req, env) {
  const key = req.headers.get("x-release-key") || "", want = env.RELEASE_KEY || "";
  if (!(await allow(env, `relpush:${netOf(req)}`, 30, 3600))) return fail("slow down", 429);
  let diff = want.length < 20 || key.length !== want.length ? 1 : 0;
  for (let i = 0; i < want.length; i++) diff |= want.charCodeAt(i) ^ (key.charCodeAt(i) || 0);
  if (diff) return fail("Wrong release key", 403);
  const b = await req.json().catch(() => null);
  const v = b && String(b.version || "");
  // update channels (17 Nov 2026): no channel = stable = exactly the old behaviour
  const channel = b.channel === undefined || b.channel === "" ? "stable" : String(b.channel);
  if (!CHANNELS.includes(channel)) return fail("bad channel", 400);
  // Stable = 2.0.25; beta / dev = 2.0.25-dev.3 (24 Nov 2026), the label must be the channel's own
  const verOk = channel === "stable" ? /^\d+\.\d+\.\d+$/.test(v) : new RegExp(`^\\d+\\.\\d+\\.\\d+(-${channel}\\.\\d+)?$`).test(v);
  if (!verOk || !Array.isArray(b.files)) return fail("bad release", 400);
  const repo = publicRepo(env), sigs = b.sigs || {}, tag = CHANNEL_TAG[channel];
  const notes = String(b.notes || "").split("\n")[0].trim().slice(0, 600);
  const assets = b.files.map(String).filter((n) => /^[A-Za-z0-9._-]{1,80}$/.test(n)).map((n) => ({
    id: `push:${channel}:${v}:${n}`, name: n, sig_text: typeof sigs[n] === "string" ? sigs[n].trim().slice(0, 4000) : undefined,
    browser_download_url: `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(n)}` }));
  if (channel === "stable") for (const a of assets) a.id = `push:${v}:${a.name}`;   // same ids as before
  const at = now();
  const rel = { name: `Echo ${v}`, body: `Built from: ${notes}`, published_at: new Date(at * 1000).toISOString(),
    created_at: new Date(at * 1000).toISOString(), public: true, pushed: true, channel, fixed: fixedFlag(b, channel), assets };
  await env.DB.prepare("CREATE TABLE IF NOT EXISTS pushedrel (id INTEGER PRIMARY KEY, rel TEXT NOT NULL, at INTEGER NOT NULL)").run();
  if (channel !== "stable") { pushedCache.delete(channel); await keepBuilds(env, [await pushedRelease(env, channel), rel]); }   // "What's new" on Beta / Dev
  await env.DB.prepare("INSERT OR REPLACE INTO pushedrel (id, rel, at) VALUES (?, ?, ?)").bind(CHANNEL_ROW[channel], JSON.stringify(rel), at).run();
  pushedCache.set(channel, { at: now(), rel });
  // beta / dev builds stay out of the changelog, What's new and the admin's "newest version"
  if (channel !== "stable") {
    console.log("release: pushed", channel, v, assets.length, "files");
    return json({ ok: true, version: v, files: assets.length, channel });
  }
  try {
    await env.DB.prepare("CREATE TABLE IF NOT EXISTS releases (version TEXT PRIMARY KEY, notes TEXT NOT NULL, at INTEGER NOT NULL, sha TEXT)").run();
    if (notes) await env.DB.prepare("INSERT OR IGNORE INTO releases (version, notes, at, sha) VALUES (?, ?, ?, NULL)").bind(v, notes, at).run();
    await releaseCols(env);
    await env.DB.prepare("UPDATE releases SET built = 1 WHERE version = ?").bind(v).run();   // it came out
  } catch {}
  console.log("release: pushed", v, assets.length, "files");
  return json({ ok: true, version: v, files: assets.length });
}
/// newest release that has `file` (and its .sig when `withSig`); "private" = only the private repo
async function release(env, file, withSig, only, channel = "stable") {
  const rels = [];
  if (only !== "private") rels.push(await releaseOf(env, publicRepo(env), true));
  rels.push(await releaseOf(env, privateRepo(env), false));
  // beta / dev: their own builds compete with stable's - the newest one wins (stable newer = back on stable)
  for (const ch of channelsFor(channel)) rels.push(await pushedRelease(env, ch));
  const has = (rel, n) => (rel.assets || []).some((a) => a.name === n);
  let best = null;
  for (const rel of rels) {
    if (!rel || !relVersion(rel) || !has(rel, file) || (withSig && !has(rel, `${file}.sig`))) continue;
    if (!best || newer(relVersion(rel), relVersion(best))) best = rel;
  }
  return best;
}
/// download address of a release file: public files directly, private ones as a short-lived signed address
async function assetLink(env, rel, asset) {
  if (rel.public) return asset.browser_download_url;
  const r = await ghFetch(env, asset.url, "application/octet-stream");
  const to = r.headers.get("location");
  if (!to) console.log("github: no redirect for", asset.name, r.status);
  return to;
}

async function download(env, what, from) {
  // 10 Nov 2026: downloads paused until 2.0 is out. While the newest public release is still the old
  // app (below 2.0.0, or the 2.0.72 test build, which was the old Tauri Echo) every download link shows this page
  // instead. Resumes by itself once 2.0.0 or newer is out - no second deploy needed. Unknown release = not paused.
  if (DOWNLOADS[what] || what === "flatpak" || what === "flatpakref") {
    const v = relVersion(await releaseOf(env, publicRepo(env), true).catch(() => null));
    if (v && (v === "2.0.72" || !newer(v, "1.99.99"))) {
      return messageHtml("Echo 2.0 is almost here", "Downloads are paused for a moment while Echo 2.0 gets its finishing touches. Check back soon.", [["Go to the home page", "/"]], 503);
    }
  }
  // Linux Flatpak: the single-file bundle echo.flatpak from Echo's own Flatpak repo (ci/flatpak-repo.sh in the public
  // repo writes it to the R2 bucket echo-flatpak, served on flatpak.echoclip.link). the bundle, not the
  // .flatpakref - Bazaar (Bazzite / Bluefin) only opens a .flatpakref for apps it already knows; Bazaar, Discover and
  // GNOME Software all install the bundle and keep it updated from the repo. /download/flatpakref = the old file.
  if (what === "flatpak") {
    return new Response(null, { status: 302, headers: { location: env.FLATPAK_REF || "https://flatpak.echoclip.link/echo.flatpak", "cache-control": "no-store" } });
  }
  if (what === "flatpakref") {
    return new Response(null, { status: 302, headers: { location: "https://flatpak.echoclip.link/echo.flatpakref", "cache-control": "no-store" } });
  }
  let file = DOWNLOADS[what];
  if (!file) return null;
  let rel = await release(env, file, false, from);
  if (!rel) {
    releaseCache.clear();
    return messageHtml("This download isn't ready", "A new version may be building. Try again in about 10 minutes, or take the last one from GitHub.", [["Get it from GitHub", "https://github.com/Resister0/echoclip/releases/latest"], ["See all downloads", "/download"]], 503);
  }
  const to = await assetLink(env, rel, rel.assets.find((a) => a.name === file));
  if (!to) return messageHtml("This download isn't ready", "Try again in a few minutes, or take it from GitHub.", [["Get it from GitHub", "https://github.com/Resister0/echoclip/releases/latest"], ["See all downloads", "/download"]], 503);
  return new Response(null, { status: 302, headers: { location: to, "cache-control": "no-store" } });
}

/// Releases for the stats page: every version with its text (also hidden ones) + whether updates to it are paused.
async function releaseList(env, ctx) {
  try {
    await releaseCols(env);
    // pick up a just-published version (its commit) even if nobody opened the changelog yet - so it can be paused
    // while GitHub is still building it. With ctx (the admin page) it runs after the answer: the page never waits on GitHub.
    if (now() - changesSynced > 60) {
      changesSynced = now();
      const p = syncReleases(env).catch(() => { /* GitHub down */ });
      if (ctx && ctx.waitUntil) ctx.waitUntil(p); else await p;
    }
    const out = ((await env.DB.prepare("SELECT version, notes, at, paused FROM releases ORDER BY at DESC LIMIT 40").all()).results) || [];
    // newest version that really came out (signed files on GitHub); newer rows = still building, or the build failed
    const latest = relVersion(await releaseOf(env, publicRepo(env), true).catch(() => null));
    for (const r of out) r.out = !latest || !newer(r.version, latest);
    return out;
  } catch { return []; }
}
/// The admin edits a release: POST /admin/release {version, notes?, paused?} with header x-admin-key.
/// notes "" = hidden (changelog, What's new, not offered as an update); paused 1 = not offered as an update.
async function adminRelease(req, env) {
  const denied = await adminDenied(req, env); if (denied) return denied;
  const b = await body(req);
  const v = String(b.version || "");
  if (!/^\d+\.\d+\.\d+$/.test(v)) return fail("Which version?");
  await releaseCols(env);
  const row = await env.DB.prepare("SELECT version FROM releases WHERE version = ?").bind(v).first();
  if (!row) return fail("Version not found", 404);
  if (typeof b.notes === "string") await env.DB.prepare("UPDATE releases SET notes = ? WHERE version = ?").bind(b.notes.trim().slice(0, 600), v).run();
  if (b.paused !== undefined) await env.DB.prepare("UPDATE releases SET paused = ? WHERE version = ?").bind(b.paused ? 1 : 0, v).run();
  changesSynced = 0;
  return json({ ok: true });
}

/// Echo apps for the stats page: per day (UTC, the last `span` days) how many copies checked in, per OS and version, plus
/// the newest real release (a "#" internal build isn't offered as an update, so it doesn't count as "newest").
async function appStats(env, span = 14, Z = ZONES[0]) {
  const from = Z.day(now() - (span - 1) * 86400), utcDay = Z.day; // the days of the zone the page shows (zonedays.js)
  const rows = await rowsIn(env, Z, "stats", "day, k, n", from, "AND (k LIKE 'app:%' OR k LIKE 'appv:%' OR k LIKE 'appc:%' OR k LIKE 'appr:%' OR k LIKE 'apph:%' OR k LIKE 'inst:%')");
  let latest = null;
  try {
    const r = ((await env.DB.prepare("SELECT * FROM releases ORDER BY at DESC LIMIT 30").all()).results) || [];
    // newest version users are actually OFFERED: skip "#" internal builds, hidden (empty text) and paused releases
    // (1.0.63-66 were "#" builds and the page called everyone on 1.0.62 "outdated")
    const offered = (x) => { const n = String(x.notes || "").trim(); return n && !n.startsWith("#") && !x.paused; };
    // ...and only once it's really out (signed files released on GitHub), not while its build is still running
    const out = relVersion(await releaseOf(env, publicRepo(env), true).catch(() => null));
    const real = r.find((x) => offered(x) && (!out || !newer(String(x.version).replace(/[^0-9.]/g, ""), out)));
    latest = real ? String(real.version).replace(/[^0-9.]/g, "") : null;
  } catch { /* table not there yet */ }
  // different PCs per version (upc): each computer once, under the newest version it used in the range
  let uniq = null;
  try {
    const pcs = await rowsIn(env, Z, "upc", "day, h, os, ver, cc, ch", utcDay(now() - 14 * 86400));
    const asOld = (v) => (v === "2.0.72" ? "1.99.0" : v);
    const today = utcDay(), yest = utcDay(now() - 86400), d7 = utcDay(now() - 6 * 86400), d14 = utcDay(now() - 13 * 86400);
    const ranges = { "2": (d) => d >= yest, "7": (d) => d >= d7, "14": (d) => d >= d14 };
    // 29 Nov 2026: every day the server still knows (15 days) on its own, so the page can show any one of them
    for (const r of pcs) ranges[r.day] = ranges[r.day] || ((d) => d === r.day);
    ranges[today] = ranges[today] || ((d) => d === today); ranges[yest] = ranges[yest] || ((d) => d === yest);
    uniq = { since: pcs.reduce((a, r) => (!a || r.day < a ? r.day : a), null), back: pcBack(pcs) }; // back = came back within 14 days
    for (const [key, inRange] of Object.entries(ranges)) {
      const best = new Map();
      for (const r of pcs) {
        if (!inRange(r.day)) continue;
        const b = best.get(r.h);
        if (!b || newer(asOld(r.ver), asOld(b.ver)) || (r.ver === b.ver && r.day > b.day)) best.set(r.h, r);
      }
      const v = {};
      for (const r of best.values()) {
        const x = (v[r.ver] = v[r.ver] || { windows: 0, linux: 0, c: {} });
        x[r.os === "linux" ? "linux" : "windows"]++;
        if (r.cc) x.c[r.cc] = (x.c[r.cc] || 0) + 1;
      }
      // 18 Nov 2026: the same PCs by update channel (the channel of their newest row; "" = counted before channels were kept)
      const ch = {};
      for (const r of best.values()) { const y = (ch[r.ch || ""] = ch[r.ch || ""] || { windows: 0, linux: 0 }); y[r.os === "linux" ? "linux" : "windows"]++; }
      uniq[key] = { v, ch, total: best.size };
    }
  } catch { /* table not there yet */ }
  let first = null;
  try { first = ((await env.DB.prepare("SELECT MIN(day) AS d FROM stats").first()) || {}).d || null; } catch { /* empty */ }
  return { rows, latest, today: utcDay(), uniq, first };
}

// ----- updates for Echo (Tauri updater): GET /update/<windows|linux>/<arch>/<current version> -----
// 204 = up to date; otherwise {version, notes, pub_date, url, signature}. The version comes from the
// release title "Echo 1.0.<n>" (ci/build.yml), the signature from the <file>.sig next to the installer.
const UPDATE_FILES = { windows: "windows", linux: "linux" };
// 24 Nov 2026: beta / dev builds are 2.0.25-dev.3 (the Stable they lead up to + one count for beta and dev,
// ci/build.yml) and count as OLDER than that Stable, newer than 2.0.24 - same as Echo's ver_gt (setup.rs)
const verNum = (v) => {
  const s = String(v || "").trim().replace(/^v/, "").split("+")[0], i = s.indexOf("-");
  const n = (i < 0 ? s : s.slice(0, i)).split(".").slice(0, 3).map((x) => parseInt(x, 10) || 0);
  while (n.length < 3) n.push(0);
  n.push(i < 0 ? Infinity : parseInt(s.slice(i + 1).split(".").pop(), 10) || 0);
  return n;
};
function newer(a, b) {
  const x = verNum(a), y = verNum(b);
  for (let i = 0; i < 4; i++) if (x[i] !== y[i]) return x[i] > y[i];
  return false;
}
const sigCache = new Map();
// the app's language packs on the site: /app-lang/<code>.json + versions.json {code: version}
// (prototype-native/i18n/publish.py copies them there; read once per 10 min per Worker)
let LANG_VERSIONS = null, LANG_AT = 0;
async function langOffer(env, url) {
  const code = String(url.searchParams.get("lang") || "").toLowerCase();
  if (!/^[a-z]{2,3}$/.test(code) || !env.ASSETS) return null;
  const have = parseInt(url.searchParams.get("lv") || "0", 10) || 0;
  if (!LANG_VERSIONS || Date.now() - LANG_AT > 600000) {
    try {
      const r = await env.ASSETS.fetch(new Request("https://echoclip.link/app-lang/versions.json"));
      LANG_VERSIONS = r.ok ? await r.json() : {};
    } catch { LANG_VERSIONS = {}; }
    LANG_AT = Date.now();
  }
  const v = Number(LANG_VERSIONS[code] || 0);
  return v > have ? { code, version: v, url: `/app-lang/${code}.json` } : null;
}

async function update(env, target, current, channel = "stable") {
  const what = UPDATE_FILES[target];
  // 9 Nov 2026: 2.0.72 was an internal test build (downloadable for a few hours) before the real 2.0.0 - the
  // numbering restarted at 2.0.0, so treat that one build as older or it would never be offered 2.0.x
  if (String(current).replace(/^v/, "") === "2.0.72") current = "1.99.0";
  // every "no update" says why (header x-echo-why) so the stats page can show people who were told
  // "up to date" while a newer version exists
  const none = (why) => new Response(null, { status: 204, headers: { "x-echo-why": why || "current" } });
  if (!what) return none("unknown-os");
  const file = DOWNLOADS[what];
  const rel = await release(env, file, true, undefined, channel);   // still building / unsigned build -> not offered
  const version = relVersion(rel);
  // 7 Dec 2026, the kill switch for every channel: the admin page's switch "hold-updates@<version>" stops offering that
  // version within a minute (stable versions can also be paused on the releases list)
  if (version && (await flagsFor(env, version)).includes("hold-updates")) return none("paused");
  // a beta / dev build: offered as it is (the changelog table, pause / hide and "#" internal texts are stable's)
  if (rel && rel.channel && rel.channel !== "stable" && newer(version, current)) {
    const sig = rel.assets.find((a) => a.name === `${file}.sig`);
    if (!sig || !sig.sig_text) return none("no-signature");
    const notes = ((rel.body || "").match(/Built from: (.*)/) || [])[1] || "";
    const url = rel.assets.find((a) => a.name === file).browser_download_url;
    return json({ version, notes: notes.replace(/^#\s*/, ""), pub_date: rel.published_at || rel.created_at, url, signature: sig.sig_text.trim(), channel: rel.channel });
  }
  if (!version || !newer(version, current)) {
    // is there a newer real release in the changelog table than what GitHub's lookup gave us? = stale answer
    let why = !version ? "no-release" : "current";
    try {
      const r = ((await env.DB.prepare("SELECT version, notes, paused, built FROM releases ORDER BY at DESC LIMIT 10").all()).results) || [];
      const real = r.find((x) => !x.paused && x.notes && !String(x.notes).trim().startsWith("#"));
      if (real && newer(real.version, current) && (!version || newer(real.version, version))) why = real.built === 0 ? "building" : "stale";
    } catch { /* table missing */ }
    return none(why);
  }
  const sig = rel.assets.find((a) => a.name === `${file}.sig`);
  let signature = sig.sig_text || sigCache.get(sig.id);
  if (!signature) {
    const to = await assetLink(env, rel, sig);
    const r = to && (await fetch(to));
    if (!r || !r.ok) return none("no-signature");
    signature = (await r.text()).trim();
    sigCache.set(sig.id, signature);
  }
  let notes = ((rel.body || "").match(/Built from: (.*)/) || [])[1] || "";
  // the admin can fix the text, hide or pause a release on echoclip.link/admin - the database row wins
  let row = null;
  try { await releaseCols(env); row = await env.DB.prepare("SELECT notes, paused FROM releases WHERE version = ?").bind(version).first(); } catch { /* table missing */ }
  if (row) { if (row.paused) return none("paused"); notes = row.notes || ""; if (!notes.trim()) return none("hidden"); }
  // "#…" publish text = internal build (e.g. a CI fix): not offered as an update - people get it with the next
  // real release (downloads from the website still are the newest build)
  // but an internal build published right after a real one REPLACES "latest" (one release on GitHub), so
  // 1.0.68 (light themes) was never offered once "# AppImage update info" (1.0.69) followed it. If a real release
  // newer than this PC's version is part of this build, offer the build with that release's text.
  if (notes.trim().startsWith("#")) {
    let real = null;
    try {
      const r = ((await env.DB.prepare("SELECT version, notes, paused FROM releases ORDER BY at DESC LIMIT 20").all()).results) || [];
      real = r.find((x) => !x.paused && x.notes && !String(x.notes).trim().startsWith("#")
        && newer(x.version, current) && !newer(x.version, version));
    } catch { /* table missing */ }
    if (!real) return none("internal");
    notes = String(real.notes).trim();
  }
  // optional: a new release waits UPDATE_HOLD_MIN minutes before it's offered. OFF by default (the developer tests new
  // builds with friends through auto-update right away) - "Pause updates" on /admin is the brake instead
  const hold = Number(env.UPDATE_HOLD_MIN || 0), pub = Math.floor(Date.parse(rel.published_at || rel.created_at || "") / 1000) || 0;
  if (hold > 0 && pub && now() - pub < 60 * hold) return none("hold");
  // the installer from the SAME release as the signature
  const url = rel.public ? updateUrl(rel, file, version, publicRepo(env)) : `https://echoclip.link/download/${what}?from=private`;
  return json({ version, notes, pub_date: rel.published_at || rel.created_at, url, signature });
}

// ----- changelog: every published version + its "What changed?" text -----
// Each publish is one commit in the public repo that changes ci/version.txt; its message is the developer's
// "What changed?" text. Read from GitHub (no extra keys), kept in D1 table releases. Used by Echo's "What's new"
// card (earlier updates you skipped) and echoclip.link/changelog.
let changesSynced = 0;
let releaseColsOk = false;
async function releaseCols(env) {
  if (releaseColsOk) return;
  await env.DB.prepare("CREATE TABLE IF NOT EXISTS releases (version TEXT PRIMARY KEY, notes TEXT NOT NULL, at INTEGER NOT NULL, sha TEXT)").run();
  try { await env.DB.prepare("ALTER TABLE releases ADD COLUMN paused INTEGER NOT NULL DEFAULT 0").run(); } catch { /* already there */ }
  // built: 1 = the release job finished, 0 = only its version commit was seen (a cancelled build), NULL = from before
  // Dec 2026 (all came out). 2.0.41 and 2.0.43 were cancelled builds that showed up in What's new.
  try {
    await env.DB.prepare("ALTER TABLE releases ADD COLUMN built INTEGER").run();
    await env.DB.prepare("UPDATE releases SET built = 0 WHERE version IN ('2.0.41', '2.0.43')").run();
  } catch { /* already there */ }
  releaseColsOk = true;
}
// the release rows from the public repo's version commits (relsync.js)
function syncReleases(env) {
  return syncReleasesIn(env, { releaseCols, publicRepo, ghFetch, now });
}
async function changes(env, q) {
  const since = asked(q.get("since")), to = asked(q.get("to")), bad = since.bad || to.bad;
  const { latest, list } = await changesList(env, bad ? "" : since.v);
  const now = since.v && !bad ? [await pushedRelease(env, "beta"), await pushedRelease(env, "dev")] : [];
  const releases = bad ? [] : since.v ? (await withBuilds(env, { since: since.v, to: to.v, list, latest, now, newer })).slice(0, 60) : list;
  return new Response(JSON.stringify({ latest: latest || null, releases }), {
    headers: { "content-type": "application/json", "cache-control": "public, max-age=60" },
  });
}
/// the versions /changes and /changelog show, newest first
async function changesList(env, since) {
  // the 2.0.72 test build counts as older than 2.0.0 (see update())
  if (since && String(since).replace(/^v/, "") === "2.0.72") since = "1.99.0";
  if (now() - changesSynced > 120) {
    changesSynced = now();
    try { await syncReleases(env); } catch (e) { console.log("changes: sync failed", e && e.message); }
  }
  let rows = [];
  try { await releaseCols(env); rows = ((await env.DB.prepare("SELECT version, notes, at, built FROM releases ORDER BY at DESC LIMIT 200").all()).results) || []; } catch { /* table not there yet */ }
  // only versions that really came out (a build can fail after its commit)
  const latestRel = await releaseOf(env, publicRepo(env), true).catch(() => null);
  const latest = relVersion(latestRel);
  // the commit list (GitHub API) can fail; the newest release's own notes keep the changelog current
  if (latest && !rows.some((x) => x.version === latest)) {
    const notes = (((latestRel.body || "").match(/Built from: (.*)/) || [])[1] || "").trim().slice(0, 600);
    const at = Math.floor(Date.parse(latestRel.published_at || latestRel.created_at || "") / 1000) || now();
    if (notes) {
      rows.push({ version: latest, notes, at });
      try { await env.DB.prepare("INSERT OR IGNORE INTO releases (version, notes, at, sha) VALUES (?, ?, ?, NULL)").bind(latest, notes, at).run(); } catch {}
    }
  }
  // hidden from "What's new" / the changelog: an emptied text (D1: UPDATE releases SET notes='' WHERE version='…'),
  // or a "What changed?" text starting with "#" (internal builds)
  // and not a build that was cancelled (built = 0; the newest release counts as built even if its job's call got lost)
  let list = rows.filter((x) => x.notes && !String(x.notes).trim().startsWith("#") && (!latest || !newer(x.version, latest)) && (x.built !== 0 || x.version === latest));
  list.sort((a, b) => (newer(a.version, b.version) ? -1 : newer(b.version, a.version) ? 1 : 0));
  // the newest build is an internal "#" one (e.g. 1.0.69 right after 1.0.68) = the version people actually
  // have and download, with the newest real release's changes in it -> show those changes under that number
  // Only when every version in between is a "#" build (a hidden/emptied one in between = leave it alone), and the
  // "since" filter (Echo's What's new) still uses the real number, so a PC already on 1.0.68 isn't shown it again.
  if (latest && list.length && newer(latest, list[0].version)) {
    const top = list[0];
    const between = rows.filter((x) => newer(x.version, top.version) && !newer(x.version, latest));
    if (between.length && between.every((x) => String(x.notes || "").trim().startsWith("#")))
      list[0] = { ...top, version: latest, real: top.version };
  }
  if (since) list = list.filter((x) => newer(x.real || x.version, since));
  return { latest, list: list.slice(0, 60) };
}

async function notFound(req, env) {
  // browsers get the site's 404 page, Echo gets JSON
  if (req.method === "GET" && env.ASSETS && (req.headers.get("accept") || "").includes("text/html")) {
    const p = await env.ASSETS.fetch(new Request(new URL("/404.html", req.url)));
    if (p.ok) return new Response(p.body, { status: 404, headers: p.headers });
  }
  return fail("not found", 404);
}

/// `ext` = asked for the video or picture itself (a player, Discord): one plain line, they don't show a page
function gone(ext) {
  if (!ext) return goneHtml();
  return new Response("This clip link has expired or the clip was removed.", { status: 404, headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store" } });
}

// ----- Lasso picture links (13 Nov 2026) -----
function imageGone() {
  const html = `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex"><title>Screenshot gone - Sonela Lasso</title>
<style>body{margin:0;min-height:100vh;display:grid;place-items:center;background:#0a0a0a;color:#efefef;font:16px/1.5 system-ui,-apple-system,"Segoe UI",sans-serif;text-align:center}
a{color:#36c9a8}h1{font-weight:500;font-size:24px;margin:0 0 8px}p{color:#a3a3a3;margin:0}</style></head>
<body><main><h1>This screenshot is gone.</h1><p>The link expired or was taken down. <a href="https://sonela.app/lasso">Sonela Lasso</a></p></main></body></html>`;
  return new Response(html, { status: 404, headers: { "content-type": "text/html; charset=utf-8", "cache-control": "no-store", "x-robots-tag": "noindex", "x-content-type-options": "nosniff" } });
}

/// /s/<id> of a Lasso picture: the page (browsers + link previews) or, with an extension, the picture itself
async function serveImage(req, env, row, id, ext, ctx) {
  const u = new URL(req.url), origin = imageOrigin(env);
  // each link lives on one domain: a picture link opened on echoclip.link goes to sonela.app
  if (u.hostname === "echoclip.link") return Response.redirect(`${origin}${u.pathname}${u.search}`, 301);
  const ua = req.headers.get("user-agent") || "", bot = BOTS.test(ua);
  const fext = imageExtOf(row.key) || "png";
  if (!ext) {
    if (bot) { try { await bump(env, /discordbot/i.test(ua) ? "lembed:discord" : "lembed:other"); } catch { /* ignore */ } }
    // view-once: a GET never uses the view up (mail link scanners, antivirus and Safe Links open every link): until
    // someone presses "View" (a POST from the page's script, startOnce) the page only shows that button
    return imagePage(req, row, id, origin, fext, bot);
  }
  // view-once: the picture only inside the window a "View" started (never to a preview bot or a bare .png link)
  if (row.once && !row.viewed_at) return imageGone();
  const h = new Headers({
    "content-type": row.mime || IMAGE_EXT[fext] || "image/png",
    // "Update link" puts a fixed picture under the same link: browsers / Discord fetch it again after a few minutes
    "cache-control": row.once ? "no-store" : "public, max-age=300",
    "content-disposition": `${u.searchParams.has("dl") ? "attachment" : "inline"}; filename="Lasso ${id}.${fext}"`,
    ...(row.gate ? {} : { "access-control-allow-origin": "*" }),
    // users upload whatever they like: never let a browser run it as a page
    "x-content-type-options": "nosniff",
    "content-security-policy": "sandbox",
    "x-robots-tag": "noindex",
  });
  if (req.method === "HEAD") {
    const o = await env.BUCKET.head(row.key);
    if (!o) return imageGone();
    h.set("content-length", String(o.size));
    h.set("etag", o.httpEtag);
    return new Response(null, { headers: h });
  }
  const p = touchKeys(env, row.user_id, [row.key]).catch(() => {});
  if (ctx && ctx.waitUntil) ctx.waitUntil(p); else await p;
  const o = await env.BUCKET.get(row.key);
  if (!o) return imageGone();
  h.set("content-length", String(o.size));
  h.set("etag", o.httpEtag);
  return new Response(o.body, { headers: h });
}

/// POST /s/<id>: a viewer pressed "View" on a view-once picture page. The first one starts the short window (or
/// keeps the link's own expiry if that is sooner); later ones change nothing. A plain GET never gets here.
async function startOnce(env, id) {
  const row = await env.DB.prepare("SELECT kind, once, expires, viewed_at, hidden FROM shares WHERE id = ?").bind(id).first();
  const t = now();
  if (!row || row.hidden || row.kind !== "image" || !row.once || (row.expires && row.expires < t)) return json({ error: "This screenshot is gone." }, 410);
  if (!row.viewed_at) {
    const end = t + IMAGE_ONCE_SECONDS;
    await env.DB.prepare("UPDATE shares SET viewed_at = ?, expires = CASE WHEN expires > 0 AND expires < ? THEN expires ELSE ? END WHERE id = ? AND viewed_at = 0")
      .bind(t, end, end, id).run();
  }
  return json({ ok: true });
}

/// The picture page: dark, Lasso teal, the picture full width (click = 100 %), Download + Copy image, Report.
/// Open Graph: og:image = the picture itself -> Discord / X / WhatsApp show it big. noindex: screenshots stay out of Google.
function imagePage(req, row, id, origin, fext, bot) {
  const base = `${origin}/s/${id}`, img = `${base}.${fext}`;
  const name = String(row.title || "").trim() || "Screenshot";
  const w = row.w || 0, h = row.h || 0;
  // a view-once picture never goes into a chat app's preview, and stays behind "View" until someone presses it
  const hidden = !!row.once, tap = !!row.once && !row.viewed_at;
  const desc = row.once ? "A view-once screenshot: it can be opened once, then it's gone." : "Shared with Sonela Lasso, the free screenshot tool for Windows and Linux.";
  const nonce = randomHex(16);
  const og = hidden ? "" : `<meta property="og:image" content="${img}">
<meta property="og:image:type" content="${esc(row.mime || IMAGE_EXT[fext] || "image/png")}">${w && h ? `
<meta property="og:image:width" content="${w}">
<meta property="og:image:height" content="${h}">` : ""}
<meta name="twitter:image" content="${img}">`;
  const html = `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="robots" content="noindex">
<title>${esc(name)} - Sonela Lasso</title>
<meta name="description" content="${esc(desc)}">
<meta name="theme-color" content="#14a38b">
<meta property="og:site_name" content="Sonela Lasso">
<meta property="og:title" content="${esc(name)}">
<meta property="og:description" content="${esc(desc)}">
<meta property="og:type" content="website">
<meta property="og:url" content="${base}">
${og}
<meta name="twitter:card" content="${hidden ? "summary" : "summary_large_image"}">
<meta name="twitter:title" content="${esc(name)}">
<link rel="icon" href="/lasso.svg" type="image/svg+xml">
<style>
@font-face{font-family:"Host Grotesk";font-weight:400 700;font-display:swap;src:url(/fonts/host-grotesk.woff2) format("woff2")}
*{box-sizing:border-box;margin:0}
[hidden]{display:none!important}
body{min-height:100vh;background:#0a0a0a;color:#efefef;font:16px/1.5 "Host Grotesk",system-ui,-apple-system,"Segoe UI",sans-serif;-webkit-font-smoothing:antialiased}
a{color:#efefef;text-decoration:underline;text-underline-offset:3px;text-decoration-color:#efefef44}a:hover{text-decoration-color:currentColor}
header{max-width:1280px;margin:0 auto;padding:0 24px;height:64px;display:flex;align-items:center;gap:10px;border-bottom:1px solid #ffffff14}
.brand{display:flex;align-items:center;gap:10px;font-weight:500;font-size:20px;letter-spacing:-.02em;text-decoration:none}
.brand img{width:28px;height:28px}
main{max-width:1280px;margin:0 auto;padding:28px 24px 40px}
.pic{border-radius:14px;overflow:auto;background:#151515;border:1px solid #ffffff1f;max-height:80vh;display:flex;justify-content:center}
.pic img{display:block;max-width:100%;height:auto;cursor:zoom-in}
body.full .pic{max-height:none}body.full .pic img{max-width:none;cursor:zoom-out}
.info{display:flex;gap:16px;flex-wrap:wrap;align-items:center;justify-content:space-between;margin-top:16px}
h1{font-weight:500;font-size:24px;line-height:1.2;letter-spacing:-.02em;word-break:break-word}
.once{color:#36c9a8;font-size:14px;margin-top:4px}
.tap{padding:72px 24px;text-align:center;display:flex;flex-direction:column;align-items:center;gap:16px;color:#a3a3a3}
.acts{display:flex;gap:8px;flex-wrap:wrap}
.btn{display:inline-flex;align-items:center;gap:8px;height:42px;padding:0 18px;border-radius:999px;font:inherit;font-weight:500;border:1px solid #ffffff33;background:transparent;color:#efefef;text-decoration:none;cursor:pointer}
.btn.p{background:#14a38b;border-color:transparent;color:#fff}
.btn:hover{text-decoration:none;filter:brightness(1.12)}
.btn svg{width:17px;height:17px;fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round}
footer{max-width:1280px;margin:0 auto;padding:12px 24px 36px;color:#a3a3a3;font-size:14px}
@media(max-width:640px){h1{font-size:20px}.acts{width:100%}.acts .btn{flex:1;justify-content:center}}
</style></head><body>
<header><a class="brand" href="https://sonela.app/lasso"><img src="/lasso.svg" alt="">Sonela Lasso</a></header>
<main>
<div class="pic">${tap ? `<div class="tap" id="tap"><p>This screenshot can be viewed once. It's gone a few minutes after you open it.</p>
<button class="btn p" id="view" type="button">View screenshot</button></div>` : ""}<img id="pic"${tap ? " hidden" : ` src="${img}"`}${w && h ? ` width="${w}" height="${h}"` : ""} alt="${esc(name)}"></div>
<div class="info"><div><h1>${esc(name)}</h1>${row.once ? `<div class="once">View-once: this picture is gone a few minutes after it was first opened.</div>` : ""}</div>
<div class="acts"><button class="btn" id="copy" type="button" hidden><svg viewBox="0 0 24 24"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a1 1 0 0 1 1-1h10"/></svg><span>Copy image</span></button>
<a class="btn p" id="dl" href="${img}?dl=1" download${tap ? " hidden" : ""}><svg viewBox="0 0 24 24"><path d="M12 4v11m0 0-4-4m4 4 4-4M5 20h14"/></svg>Download</a></div></div>
</main>
<footer>Made with <a href="https://sonela.app/lasso">Sonela Lasso</a> · <a href="https://echoclip.link/terms">Terms</a> · <a href="https://echoclip.link/report?s=${id}">Report this screenshot</a></footer>
<script nonce="${nonce}">
(function () {
  var im = document.getElementById("pic"), b = document.getElementById("copy"), v = document.getElementById("view");
  var canCopy = !!(navigator.clipboard && window.ClipboardItem);
  im.addEventListener("click", function () { document.body.classList.toggle("full"); });
  // view-once: only this button (a POST) uses the view up - a link scanner's GET doesn't
  if (v) v.addEventListener("click", function () {
    v.disabled = true;
    fetch(location.pathname.replace(/\\/+$/, ""), { method: "POST", cache: "no-store", credentials: "omit" }).then(function (r) {
      if (r.status === 410) { v.textContent = "This screenshot is gone."; return; }
      if (!r.ok) throw 0;
      im.src = ${JSON.stringify(img)}; im.hidden = false;
      document.getElementById("tap").hidden = true;
      document.getElementById("dl").hidden = false;
      b.hidden = !canCopy;
    }).catch(function () { v.disabled = false; v.textContent = "Couldn't open it - try again"; });
  });
  if (!canCopy) return;
  b.hidden = !!v;
  b.addEventListener("click", function () {
    var c = document.createElement("canvas");
    c.width = im.naturalWidth; c.height = im.naturalHeight;
    c.getContext("2d").drawImage(im, 0, 0);
    var png = new Promise(function (res) { c.toBlob(res, "image/png"); });
    navigator.clipboard.write([new ClipboardItem({ "image/png": png })]).then(function () { b.lastChild.textContent = "Copied"; }, function () { b.lastChild.textContent = "Couldn't copy"; });
  });
})();
</script>
</body></html>`;
  return new Response(req.method === "HEAD" ? null : html, { headers: {
    "content-type": "text/html; charset=utf-8", "cache-control": row.once ? "no-store" : "public, max-age=60",
    "content-security-policy": `default-src 'none'; script-src 'nonce-${nonce}'; connect-src 'self'; img-src 'self' ${origin}; font-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'`,
    "x-content-type-options": "nosniff", "referrer-policy": "no-referrer", "x-robots-tag": "noindex",
  } });
}

/// Daily: Lasso pictures that were uploaded but never got a link (the link call failed, Lasso was closed) - gone after a day.
/// Never one whose upload is still open (its presigned PUT may still come: dropping the share-only mark then would
/// leave the picture for good). Oldest first, so 500 a day always makes progress.
async function cleanupLassoOrphans(env) {
  await migrate(env);
  const t = now();
  const rows = (await env.DB.prepare(`SELECT o.key, o.user_id FROM objects o WHERE o.share_only = 1 AND o.key LIKE 'u/%/Lasso/%'
    AND o.uploaded_at < ?
    AND NOT EXISTS (SELECT 1 FROM shares s WHERE s.key = o.key)
    AND NOT EXISTS (SELECT 1 FROM uploads p WHERE p.key = o.key AND p.expires > ?)
    ORDER BY o.uploaded_at LIMIT 500`).bind(t - 86400, t).all()).results || [];
  let deleted = 0;
  for (const r of rows) {
    await env.BUCKET.delete(r.key);
    await env.DB.prepare("DELETE FROM objects WHERE key = ?").bind(r.key).run();
    await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(r.user_id).run();
    deleted++;
  }
  console.log("cleanup: Lasso pictures without a link deleted", deleted);
  return { deleted };
}

async function serveShare(req, env, id, ext, ctx) {
  const row = await env.DB.prepare("SELECT * FROM shares WHERE id = ? OR slug = ?").bind(id, id).first();
  const u = new URL(req.url);
  if (row) id = row.id;   // the link may be its own name
  if (!row || row.hidden || (row.expires && row.expires < now())) return SONELA_HOSTS.has(u.hostname) ? imageGone() : gone(ext);
  if (row.kind === "image") return await serveImage(req, env, row, id, ext, ctx);
  // an Echo clip opened on sonela.app: its home is echoclip.link
  if (SONELA_HOSTS.has(u.hostname)) return Response.redirect(`https://echoclip.link${u.pathname}${u.search}`, 301);
  // a password or a number of views: the page in front of it. A link preview shows that there's a clip, nothing of it.
  if (!(await opened(req, row))) {
    if (ext) return new Response("This clip is private.", { status: 403, headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store" } });
    return gateHtml(id, { pw: !!row.pw, views: row.max_views > 0, left: Math.max(0, row.max_views - row.opens), used: usedUp(row), why: u.searchParams.get("no") || "" });
  }
  if (ext === ".jpg") {
    const t = row.thumb && (await env.BUCKET.get(`thumbs/${id}.jpg`));
    if (!t) return new Response("no thumbnail", { status: 404 });
    return new Response(req.method === "HEAD" ? null : t.body, { headers: { "content-type": "image/jpeg", "cache-control": row.gate ? "private, no-store" : "public, max-age=86400", "x-content-type-options": "nosniff" } });
  }
  // while the smaller copy is made the link plays the hidden original; "?v=o" (what the share page
  // asked for while that was so) keeps getting it for SWAP_GRACE after the swap, so nobody's playback breaks
  const sw = await swapOf(env, row.key);
  let key = row.key;
  // (16 Dec 2026: never one whose clip changed since, once the new upload is in - stalecopy.js)
  if (sw && sw.tmp && (!sw.done || new URL(req.url).searchParams.get("v") === "o") && (await hiddenPlays(env, sw, row.key)) && (await env.BUCKET.head(sw.tmp))) key = sw.tmp;
  // a link preview's Discord-size copy (sharePreview); none = the clip itself
  const pvKey = ext === ".mp4" && u.searchParams.get("v") === "pv" && (await env.BUCKET.head(`pv/${id}.mp4`)) ? `pv/${id}.mp4` : "";
  if (pvKey) key = pvKey;
  // the bare link: a page for browsers and link previews (Discord, …); video players get the file as before
  if (!ext) {
    const ua = req.headers.get("user-agent") || "", acc = req.headers.get("accept") || "";
    // stats page: a link pasted into Discord & co = the chat app fetching its preview
    if (BOTS.test(ua)) { try { await bump(env, /discordbot/i.test(ua) ? "sembed:discord" : "sembed:other"); } catch { /* ignore */ } }
    if (BOTS.test(ua) || (acc.includes("text/html") && !req.headers.has("range"))) {
      const size = BOTS.test(ua) ? ((await env.BUCKET.head(key)) || {}).size || 0 : 0;
      const pv = size > SHARE_EMBED_MAX && !!(await env.BUCKET.head(`pv/${id}.mp4`));
      const prof = await profileOf(env, row.user_id);
      // the name and the picture's frame look like on the profile page (the frame with Echo Premium)
      const owner = prof && await env.DB.prepare("SELECT id, email, polar_sub, sub_cents, plan_until FROM users WHERE id = ?").bind(prof.user_id).first();
      if (prof) prof.look = nameLook(prof, !!owner && (await perks(env, owner)));
      const pub = isPublic(row) && !BOTS.test(ua), fans = prof && !BOTS.test(ua) ? ((await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(prof.user_id).first()) || {}).n || 0 : 0;
      return sharePage(req, row, id, prof, key !== row.key, size, pv, await smallBadges(env, prof), pub ? await clipSide(env, row, prof) : "", fans, pub ? await gameIconOf(env, row.game) : "");
    }
  }
  const name = row.key.split("/").pop();
  const ascii = name.replace(/[^\x20-\x7e]/g, "_").replace(/["\\]/g, "");
  const h = new Headers({
    "content-type": "video/mp4",
    "accept-ranges": "bytes",
    // the same address can play another file after a swap: not kept by browsers / caches then
    "cache-control": sw || row.gate ? "private, no-store" : "public, max-age=3600",
    "content-disposition": `inline; filename="${ascii}"; filename*=UTF-8''${encodeURIComponent(name)}`,
    "access-control-allow-origin": "*",
    // users upload whatever they like: never let a browser run it as a page on echoclip.link
    "x-content-type-options": "nosniff",
    // (only "sandbox": a stricter policy also blocks the browser's own video player)
    "content-security-policy": "sandbox",
  });
  if (req.method === "HEAD") {
    const o = await env.BUCKET.head(key);
    if (!o) return gone(ext);
    h.set("content-length", String(o.size));
    h.set("etag", o.httpEtag);
    return new Response(null, { headers: h });
  }
  const wantsRange = req.headers.has("range");
  // cloud-savings: a play (not every range request of it) counts as a read for the storage class job
  if (!pvKey && (!wantsRange || /^bytes=0-/.test(req.headers.get("range") || ""))) {
    const p = touchKeys(env, row.user_id, [row.key]).catch(() => {});
    if (ctx && ctx.waitUntil) ctx.waitUntil(p); else await p;
  }
  let o;
  try { o = await env.BUCKET.get(key, wantsRange ? { range: req.headers } : {}); }
  catch { o = await env.BUCKET.get(key); }
  if (!o) return gone(ext);
  h.set("etag", o.httpEtag);
  const r = wantsRange && o.range;
  if (r) {
    let off, len;
    if ("suffix" in r) { len = Math.min(r.suffix, o.size); off = o.size - len; }
    else { off = r.offset || 0; len = r.length ?? o.size - off; }
    h.set("content-range", `bytes ${off}-${off + len - 1}/${o.size}`);
    h.set("content-length", String(len));
    return new Response(o.body, { status: 206, headers: h });
  }
  h.set("content-length", String(o.size));
  return new Response(o.body, { headers: h });
}

/// what clip_thumbs.js uses from here
const THUMB_LIB = { body, allow, userKey, randomId };
/// what look.js (profile backgrounds, boxes) borrows from here
const LOOK_LIB = { body, allow, fail, json, profileOf, supporter, perks, suspension, suspendedText, checkProfile, cleanText, cleanColor, inkOn };
// routes answered by their own module (more routes move in here over time); SIGNED = with the signed-in user
const { open: DISCORD_OPEN, signed: DISCORD_SIGNED } = discordRoutes({ cleanEmail, accountFor, emailProblem, allow, netOf, makeAccount, safeNext, shell, body, json, fail, meOf: async (env, u) => me(u, await usage(env, u)) });
// /plans: Echo's and the pricing page's price list; a browser opening it as a page goes to /pricing (3 Dec 2026: the
// redirect for typed addresses had caught Echo's list too)
// the admin page's code only goes out through sonela.app, to a signed-in admin (HubStats.adminFiles reads it directly)
const ADMIN_JS_GONE = Object.fromEntries(["/admin.js", "/admin-pages.js"].flatMap((p) => ["GET", "HEAD"].map((m) => [`${m} ${p}`, (req, env) => notFound(req, env)])));
const EARLY_ROUTES = healthRoutes({ json, migrate, LASSO_PROTOCOL });
const ROUTES = { ...thanksRoutes({ polar, planName, allow, netOf }), ...tipRoutes({ userFromToken, isAdminEmail, allow, netOf, body, json, fail }), ...coinRoutes({ userFromToken, isAdminEmail, adminDenied, allow, netOf, body, json, fail, plans, freeBytes, log: modLog }), ...DISCORD_OPEN, ...errorRoutes({ json, fail, allow, netOf }), ...ADMIN_JS_GONE, ...adminStatsRoutes({ adminDenied, migrate, statSpan, zoneOf, peopleList, siteStats, appStats, zoneFirst, perfStats, installStats, releaseList, webUse, json, GB, ghFetch }), ...switchRoutes({ adminDenied, body, json, fail }), ...devCodeRoutes({ adminDenied, body, json, fail }), ...peopleRoutes({ adminDenied, userFromToken, body, json, fail, modLog, discordUnlink, deleteAccount, isAdminEmail, reasons: () => REPORT_REASONS }), ...staffRoutes({ modFrom, json, fail, body, allow, modLog, discordUnlink, deleteAccount, isAdminEmail }), "GET /plans": async (req, env, url) => (/text\/html/.test(req.headers.get("accept") || "") ? Response.redirect(`${url.origin}/pricing`, 302) : json({ plans: await plans(env) })) };
// the change-email mails: plainMail (reply goes to support); without RESEND_KEY (dev) a code is only logged and counts as sent
const settingsMail = async (env, to, subject, text, code) => (!env.RESEND_KEY && code ? (console.log(`email change code for ${to}: ${code}`), true) : plainMail(env, to, subject, text));
const SIGNED_ROUTES = { ...DISCORD_SIGNED, ...settingsRoutes({ body, json, fail, sha256, meOf: async (env, u) => me(u, await usage(env, u)),
  cleanEmail, canonEmail, emailProblem, accountFor, isAdminEmail, allow, sixDigits, mail: settingsMail, netOf }),
  ...profileRoutes({ me: profileMe, save: profileSave, avatar: profileAvatar, media: (req, user, env, url) => lookMedia(req, user, env, url, LOOK_LIB) }) };
const AUTHED = new Set([...Object.keys(SIGNED_ROUTES), "POST /auth/hand", "POST /discord/link", "POST /discord/unlink", "GET /account", "GET /my/links", "GET /my/numbers", "POST /my/links", "POST /my/public", "POST /my/age", "GET /my/feed", "POST /block", "GET /profile/me", "POST /profile", "POST /profile/avatar", "POST /profile/look", "POST /profile/media", "POST /profile/pin", "POST /profile/delete", "POST /follow", "GET /me", "POST /creds", "POST /share", "POST /share/preview", "POST /shares/views", "POST /checkout", "POST /portal", "POST /auth/logout",
  "POST /upload", "PUT /upload/part", "POST /upload/done", "POST /upload/abort", "POST /upload/check", "POST /upload/swap", "POST /objects/fmt", "POST /objects/mark", "POST /keep", "POST /touch", "POST /delete", "POST /move", "POST /share/remove", "POST /account/delete",
  "GET /games", "POST /games/icons", "POST /games/icon", "POST /thumbs/have", "POST /thumbs/get", "POST /thumbs/put"]);

/// sonela.app/admin (Worker "sonela-hub") = this same admin page (site/admin.html + admin.js) with an app switcher. The hub
/// reaches Echo through two service bindings (its wrangler.toml): ECHO_WEB = this Worker's normal fetch (the page's own
/// calls - /auth/start, /admin/stats, ... - passed on unchanged, so every check here still applies) and ECHO = this
/// entrypoint, which has no web address (only Workers in this Cloudflare account can call it): the page files, and
/// whether an admin session is valid (the hub's own numbers for Aimdot / Lasso are only shown to the admin).
export class HubStats extends WorkerEntrypoint {
  async isAdmin(token) {
    if (!/^adm_[0-9a-f]{64}$/.test(String(token || ""))) return false;
    await migrate(this.env);
    const u = await userFromToken(new Request("https://echoclip.link/", { headers: { authorization: `Bearer ${token}` } }), this.env);
    return !!u && isAdminEmail(this.env, u.email);
  }
  async adminFiles() {
    const get = async (p) => { const r = await this.env.ASSETS.fetch(new Request(`https://echoclip.link${p}`)); return r.ok ? r.text() : ""; };
    // one script for the hub: the pages and the sidebar, then the rest
    const [html, pages, js] = await Promise.all([get("/admin"), get("/admin-pages.js"), get("/admin.js")]);
    return { html, js: js && pages ? `${pages}\n${js}` : "" };
  }
}

/// The Echo bot (Worker echo-discord-bot) calls these through its CLOUD service binding; no web address, so only Workers
/// in this Cloudflare account can. Linking, badges from Discord roles and the Echo Premium role (discord.js).
export class BotLink extends WorkerEntrypoint {
  async link(code, discordId, name, roles) { await migrate(this.env); return botLink(this.env, code, discordId, name, roles, (u) => premium(this.env, u)); }
  async roles(discordId, roles) { await migrate(this.env); return botRoles(this.env, discordId, roles); }
  async pending() { await migrate(this.env); return botPending(this.env, (u) => premium(this.env, u)); }
  async done(discordId, on) { await migrate(this.env); return botDone(this.env, discordId, on); }
  async rolesDue() { await migrate(this.env); return rolesDue(this.env, (u) => premium(this.env, u)); }
  async roleDone(discordId, role, on) { await migrate(this.env); return roleDone(this.env, discordId, role, on); }
}

const app = {
  async fetch(req, env, ctx) {
    const url = new URL(req.url);
    const route = `${req.method} ${url.pathname.replace(/\/+$/, "") || "/"}`;
    try {
      // Yandex Webmaster's site check (26 Nov 2026). A plain site/*.html file would be redirected to the address
      // without ".html" by the static assets, and Yandex wants this exact address to answer 200.
      if (url.pathname === "/yandex_d540c03a9a2e3c57.html")
        return new Response('<html>\n    <head>\n        <meta http-equiv="Content-Type" content="text/html; charset=UTF-8">\n    </head>\n    <body>Verification: d540c03a9a2e3c57</body>\n</html>\n',
          { headers: { "content-type": "text/html; charset=utf-8" } });
      // /health and /health/db answer before the table setup (schema.js)
      if (EARLY_ROUTES[route]) return await EARLY_ROUTES[route](req, env);
      await migrate(env);
      if (ROUTES[route]) return await ROUTES[route](req, env, url, ctx);
      const sm = url.pathname.match(new RegExp(`^/s/(${SHARE_NAME})(\\.mp4|\\.jpg|\\.jpeg|\\.png|\\.webp)?/?$`, "i"));
      if (sm && (req.method === "GET" || req.method === "HEAD")) return await serveShare(req, env, sm[1].toLowerCase(), (sm[2] || "").toLowerCase(), ctx);
      // Lasso view-once: "View" on the picture page (the only thing that uses the view up)
      if (sm && !sm[2] && req.method === "POST") return await startOnce(env, sm[1]);
      // GET / and the other website pages come from site/ (static assets, answered before this code runs)
      // the admin page moved to sonela.app/admin (every Sonela app, Echo first); its calls (/admin/stats ...) stay here
      const dm = url.pathname.match(/^\/download\/([a-z-]+)\/?$/);
      if (dm && req.method === "GET") {
        const r = await download(env, dm[1], url.searchParams.get("from") === "private" ? "private" : "");
        if (r && r.status === 302) await countDownload(req, env, dm[1]);
        return r || (await notFound(req, env));
      }
      // the Microsoft Store's installer: no redirect allowed (storedl.js); counted once per address a day as dl:store
      const stm = url.pathname.match(STORE_PATH);
      if (stm) {
        const r = await storeInstaller(req, stm[1], { repo: publicRepo(env) });
        if (req.method === "GET" && r.status === 200) ctx.waitUntil((async () => bump(env, "dl:store", 1, await firstIn(env, async (d) => (await sha256(`${d}|${ipOf(req)}|dl:store|${env.ADMIN_KEY || "echo"}`)).slice(0, 24))))().catch(() => { }));
        return r;
      }
      if (route === "POST /hit") return await hit(req, env);
      const vm = url.pathname.match(/^\/s\/([a-z0-9]{6,20})\/view\/?$/);
      if (vm && req.method === "POST") return await shareView(req, env, vm[1]);
      const tk = url.pathname.match(/^\/s\/([a-z0-9]{6,20})\/talk\/?$/);
      if (tk && req.method === "GET") {
        const r = await talk(env, tk[1], req.headers.has("authorization") ? await userFromToken(req, env).catch(() => null) : null);
        const x = r.error ? fail(r.error, r.status) : json(r);
        x.headers.set("cache-control", "no-store");
        return x;
      }
      const wl = url.pathname.match(/^\/u\/([a-z0-9_]{3,20})\/wall$/);
      if (wl && req.method === "GET") {
        const r = await wallTalk(env, wl[1], req.headers.has("authorization") ? await userFromToken(req, env).catch(() => null) : null);
        const x = r.error ? fail(r.error, r.status) : json(r);
        x.headers.set("cache-control", "no-store");
        return x;
      }
      if (route === "GET /clips" || route === "HEAD /clips") return await clipsPage(req, env);
      // the Community search box's suggestions while somebody types
      if (route === "GET /clips/find") {
        if (!(await allow(env, `find:${netOf(req)}`, 600, 3600))) return fail("Slow down a little - try again in a while", 429);
        const r = json(await findJson(env, url.searchParams.get("q") || ""));
        r.headers.set("cache-control", "public, max-age=60");
        return r;
      }
      const gi_m = url.pathname.match(/^\/g\/([a-f0-9]{64})\.png$/);
      if (gi_m && (req.method === "GET" || req.method === "HEAD")) return await gameIconFile(req, env, gi_m[1]);
      const opm = url.pathname.match(/^\/s\/([a-z0-9]{6,20})\/open\/?$/);
      if (opm && req.method === "POST") return await shareOpen(req, env, opm[1]);
      const look_m = url.pathname.match(/^\/u\/([a-z0-9_]{3,20})\/(bg|bgstill|banner|av|ncard|song|bp-[a-z]{4,8})$/);
      if (look_m && (req.method === "GET" || req.method === "HEAD")) return await lookFile(req, env, look_m[1], look_m[2]);
      const card_m = url.pathname.match(/^\/u\/([a-z0-9_]{3,20})\/card$/);
      if (card_m && req.method === "GET") return await lookCard(env, card_m[1], LOOK_LIB);
      const fl_m = url.pathname.match(/^\/u\/([a-z0-9_]{3,20})\/followers$/);
      if (fl_m && req.method === "GET") { const l = await followersOf(env, fl_m[1]); return l ? json(l) : fail("No list here", 404); }
      const pm = url.pathname.match(/^\/u\/([a-z0-9_]{3,20})(\/avatar\.jpg)?\/?$/);
      if (pm && (req.method === "GET" || req.method === "HEAD")) return pm[2] ? await avatarFile(env, pm[1]) : await profilePage(req, env, pm[1]);
      const om = url.pathname.match(/^\/oembed\/([a-z0-9]{6,20})\/?$/);
      if (om && req.method === "GET") return await shareOembed(req, env, om[1]);
      const um = url.pathname.match(/^\/update\/([a-z]+)\/([a-z0-9_]+)\/([0-9][0-9a-z.+-]{0,30})\/?$/);
      if (um && req.method === "GET") {
        const { ch, reset } = await channelFor(req, url, env);
        // 29 Nov 2026: a check by hand (curl / wget / a script - the release checks, server tests) is answered but never
        // counted: a test for "9.9.9" showed up as a real Linux PC on the admin page. Echo sends "Echo", old Echos their
        // own updater's agent - none of these.
        const byHand = /^(curl|wget|python|httpie|powershell|go-http|node)/i.test(req.headers.get("user-agent") || "");
        const count = (p) => { if (byHand) return; if (ctx && ctx.waitUntil) ctx.waitUntil(p()); else return p(); };
        let whoP; const who = () => (whoP ||= pcKey(req, env)); // the install number or the IP (pcKey), once
        await count(() => countApp(req, env, um[1], um[3], ch, who));
        if (url.searchParams.has("m")) await count(() => countPerf(req, env, url, um[1], um[3]));
        if (url.searchParams.get("first") === "1") await count(() => countInstall(req, env, um[1], um[3], who));
        // 7 Dec 2026: Echo 2.0.48+ sends cr=1 once after it crashed (crashmark.rs) - the crash-free rate per version
        if (url.searchParams.get("cr") === "1") await count(() => countCrash(req, env, um[1], um[3], { bump, allow, netOf }));
        const res = await update(env, um[1], um[3], ch);
        const why = res.status === 200 ? "offered" : res.headers.get("x-echo-why") || "current";
        if (why !== "current") await count(() => countUpdAnswer(req, env, um[1], why));
        // live language packs (29 Nov 2026): Echo sends ?lang=de&lv=<its pack version>; a newer pack rides along as
        // "lang" (with no update the answer is 200 {lang} instead of 204). Older Echos never send lang = unchanged.
        const lang = await langOffer(env, url);
        // 2 Dec 2026: Echo 2.0.34+ sends fl=1 and gets "flags" = the games the server allows (FLAGS in wrangler.toml,
        // e.g. "lol" once Riot approved League auto-clips); the answer is then always 200, never 204
        // 7 Dec 2026: + the admin page's switches, "off:<feature>" turns a feature off (switches.js)
        const flags = url.searchParams.get("fl") === "1" ? await flagsFor(env, um[3]) : null;
        if (lang || flags || reset) {
          const body = res.status === 200 ? await res.json() : {};
          if (lang) body.lang = lang;
          if (flags) body.flags = flags;
          if (reset) body.channel_reset = "stable"; // 8 Dec 2026: a dev code that isn't right (any more) - Echo goes to Stable
          return json(body);
        }
        return res;
      }
      if (route === "GET /changes") {
        return await changes(env, url.searchParams);
      }
      // the changelog page with its versions in it (the file alone only says "Loading…")
      if (/^(GET|HEAD) \/changelog(\.html)?$/.test(route)) return await changelogPage(req, env, (await changesList(env, "")).list);
      if (route === "GET /support") return Response.redirect(`${url.origin}/pricing#extras`, 302);
      // typed by hand: /premium, /plans, /plus all mean the plans page
      if (route === "GET /premium" || route === "GET /plans" || route === "GET /plus") return Response.redirect(`${url.origin}/pricing`, 302);
      // people type the plan's name as an address: /premium, /echo-premium, /echopremium all open the plans page
      if (/^\/(echo-?)?premium\/?$/i.test(url.pathname) && (req.method === "GET" || req.method === "HEAD"))
        return new Response(null, { status: 301, headers: { location: `${url.origin}/pricing${url.search}` } });
      if (route === "GET /plans") return json({ plans: await plans(env) });
      if (route === "POST /polar/webhook") return await polarWebhook(req, env);
      if (route === "POST /auth/start") return await authStart(req, env);
      if (route === "POST /auth/verify") return await authVerify(req, env);
      if (route === "POST /auth/device") return await authDevice(req, env);
      if (route === "GET /auth/hand") return handPage();
      if (route === "POST /auth/hand/use") {
        if (!(await allow(env, `hand:${netOf(req)}`, 30, 3600))) return fail("Too many tries - wait a while", 429);
        const r = await handUse(env, (await body(req)).c);
        return r.error ? fail(r.error, r.status) : json(r);
      }
      if (route === "POST /release/push") return await releasePush(req, env);
      if (route === "POST /channel/check") return await channelCheck(req, env);
      if (route === "POST /admin/takedown") return await takedown(req, env);
      if (route === "POST /admin/release") return await adminRelease(req, env);
      if (route === "POST /admin/profile-takedown") return await profileTakedown(req, env);
      if (route === "POST /admin/badge") { const no = await adminDenied(req, env); if (no) return no; const r = await badgeSet(env, await body(req)); return r.error ? fail(r.error, r.status) : json(r); }
      if (route === "POST /admin/profile-handle") return await profileHandle(req, env);
      if (route === "POST /admin/premium" || route === "GET /admin/premium") {
        const no = await adminDenied(req, env); if (no) return no;
        const r = req.method === "POST" ? await premiumGive(env, await body(req)) : { gifts: await premiumGifts(env) };
        const x = r.error ? fail(r.error, r.status) : json(req.method === "POST" ? { ...r, gifts: await premiumGifts(env) } : r);
        x.headers.set("cache-control", "no-store");
        return x;
      }
      if (route === "GET /admin/mods" || route === "POST /admin/mods") { const r = await adminMods(req, env); r.headers.set("cache-control", "no-store"); return r; }
      if (route === "GET /report") return await reportPage(req, env);
      if (route === "POST /report") return await reportSend(req, env);
      if (route.startsWith("GET /mod/") || route.startsWith("POST /mod/")) { const r = await modApi(req, env, route); r.headers.set("cache-control", "no-store"); return r; }
      if (route === "POST /log") return await logUpload(req, env, url.origin);
      const lm = url.pathname.match(/^\/log\/([a-z2-9]{14})\/?$/);
      if (lm && req.method === "GET") return await logRead(req, env, lm[1]);
      if (route === "POST /feedback") return await feedback(req, env, await userFromToken(req, env).catch(() => null));
      const user = await userFromToken(req, env);
      if (!user) return AUTHED.has(route) || req.headers.has("authorization")
        ? fail("Signed out - sign in to Echo Cloud again", 401) : await notFound(req, env);
      // a Lasso device account (no sign-in): only its picture links
      if (user.plan === "device" && !DEVICE_OK.has(route)) return fail("Sign in to Echo Cloud for this", 403);
      if (SIGNED_ROUTES[route]) return await SIGNED_ROUTES[route](req, env, url, user);
      if (route === "GET /account") { const r = await account(req, user, env, url); r.headers.set("cache-control", "no-store"); return r; }
      if (route === "GET /me") return json({ ...me(user, await usage(env, user, url.searchParams.has("fresh"))), premium: premium(env, user) });
      if (route === "POST /creds") return await creds(user, env);
      if (route === "POST /share") return await share(req, user, env, url.origin);
      if (route === "POST /share/preview") return await sharePreview(req, user, env);
      if (route === "POST /share/remove") return await unshare(req, user, env);
      if (route === "POST /shares/views") return await shareViews(req, user, env);
      if (route === "GET /my/links") { const r = json(await myLinks(env, user, premium(env, user))); r.headers.set("cache-control", "no-store"); return r; }
      if (route === "GET /my/numbers") { const r = await linkNumbers(env, user, premium(env, user), url.searchParams.get("id") || ""); return r.error ? fail(r.error, r.status) : json(r); }
      if (route === "POST /my/age") return json(await setAge(env, user));
      if (route === "GET /my/feed") { const r = json({ html: (await following(env, user.id)).map((s) => clipCard(s)).join("") }); r.headers.set("cache-control", "no-store"); return r; }
      const said = (r) => (r.error ? json({ error: r.error, ...(r.need ? { need: r.need } : {}) }, r.status || 400) : json(r));
      if (route === "POST /block") { const b = await body(req); return said(await setBlock(env, user, handleOf(b.handle), b.on)); }
      if (route === "POST /my/public") {
        if (!(await allow(env, `links:${user.id}`, 120, 3600))) return fail("Slow down a little - try again in a while", 429);
        return said(await setPublic(env, user, await body(req), (row) => folderGame(row.key), allow));
      }
      const tm = url.pathname.match(/^\/s\/([a-z0-9]{6,20})\/(like|comment)\/?$/);
      if (tm && req.method === "POST") {
        const b = await body(req);
        if (tm[2] === "comment") return said(await comment(env, user, tm[1], b, allow));
        if (!(await allow(env, `like:${user.id}`, 200, 3600))) return fail("Slow down a little - try again in a while", 429);
        return said(await like(env, user, tm[1], b.on));
      }
      const wp = url.pathname.match(/^\/u\/([a-z0-9_]{3,20})\/wall$/);
      if (wp && req.method === "POST") return said(await wallWrite(env, user, wp[1], await body(req), allow));
      const cm = url.pathname.match(/^\/c\/(\d{1,12})\/(like|remove)\/?$/);
      if (cm && req.method === "POST") {
        if (cm[2] === "remove") return said(await commentRemove(env, user, Number(cm[1])));
        if (!(await allow(env, `like:${user.id}`, 200, 3600))) return fail("Slow down a little - try again in a while", 429);
        return said(await commentLike(env, user, Number(cm[1]), (await body(req)).on));
      }
      if (route === "POST /my/links") {
        if (!(await allow(env, `links:${user.id}`, 120, 3600))) return fail("Slow down a little - try again in a while", 429);
        const r = await linkSave(env, user, premium(env, user), await body(req), RESERVED);
        return r.error ? fail(r.error, r.status || 400) : json(r);
      }
      if (route === "POST /upload") return await upload(req, user, env);
      if (route === "PUT /upload/part") return await uploadPart(req, user, env, url);
      if (route === "POST /upload/done") return await uploadDone(req, user, env);
      if (route === "POST /upload/abort") return await uploadAbort(req, user, env);
      if (route === "POST /upload/check") return await uploadCheck(req, user, env);
      if (route === "POST /upload/swap") return await uploadSwap(req, user, env);
      if (route === "POST /objects/fmt") return await objectsFmt(req, user, env);
      if (route === "POST /objects/mark") return await objectsMark(req, user, env);
      if (route === "POST /keep") return await keep(req, user, env);
      if (route === "POST /touch") return await touch(req, user, env);
      if (route === "POST /delete") return await del(req, user, env);
      if (route === "POST /move") return await move(req, user, env);
      if (route === "POST /account/delete") return await deleteAccount(req, user, env);
      if (route === "GET /games") return await gamesList(user, env);
      if (route === "POST /games/icons") return await gamesIcons(req, user, env);
      if (route === "POST /games/icon") return await gamesIconSave(req, user, env);
      if (route === "POST /thumbs/have") return await thumbsHave(req, user, env, THUMB_LIB);
      if (route === "POST /thumbs/get") return await thumbsGet(req, user, env, THUMB_LIB);
      if (route === "POST /thumbs/put") return await thumbsPut(req, user, env, THUMB_LIB);
      if (route === "POST /auth/hand") return json(await handMake(env, user, url.origin, (await body(req)).next));
      if (route === "POST /discord/link") return json(await discordStart(env, user));
      if (route === "POST /discord/unlink") return json(await discordUnlink(env, user));
      if (route === "POST /profile/look") return await lookSave(req, user, env, LOOK_LIB);
      if (route === "POST /profile/pin") return await profilePin(req, user, env);
      if (route === "POST /profile/delete") return await profileDelete(user, env);
      if (route === "POST /follow") return await followSet(req, user, env, url.origin);
      if (route === "POST /checkout") return await checkout(req, user, env, url.origin);
      if (route === "POST /portal") return await portal(user, env);
      if (route === "POST /auth/logout") {
        const t = (req.headers.get("authorization") || "").slice(7).trim();
        await env.DB.prepare("DELETE FROM sessions WHERE token_hash = ?").bind(await sha256(t)).run();
        return json({ ok: true });
      }
      return await notFound(req, env);
    } catch (e) {
      console.log("error", e && e.stack);
      return fail("Echo Cloud had a problem - try again", 500);
    }
  },
  async scheduled(event, env, ctx) {
    // the storage class job after the cleanups (no point moving a copy that is about to be deleted)
    ctx.waitUntil(cleanupExpired(env).then(() => cleanupSwaps(env)).then(() => cleanupStrayCopies(env)).then(() => cleanupLassoOrphans(env)).then(() => tierObjects(env)).catch((e) => console.log("cleanup error", e && e.stack)));
    ctx.waitUntil(backupDb(env).catch((e) => console.log("backup error", e && e.stack)));
    ctx.waitUntil(syncReleases(env).catch((e) => console.log("changes sync error", e && e.stack)));
    ctx.waitUntil(liftOld(env).catch((e) => console.log("suspensions error", e && e.stack)));
    ctx.waitUntil(cleanSocial(env).catch((e) => console.log("comments cleanup error", e && e.stack)));
    ctx.waitUntil(cleanNumbers(env).catch((e) => console.log("numbers cleanup error", e && e.stack)));
    ctx.waitUntil(cleanupMulti(env).catch((e) => console.log("parts cleanup error", e && e.stack)));
    ctx.waitUntil(cleanupLogs(env).catch((e) => console.log("logs cleanup error", e && e.stack)));
    ctx.waitUntil(cleanupStats(env).catch((e) => console.log("stats cleanup error", e && e.stack)));
    ctx.waitUntil(migrate(env).then(() => dailyTidy(env)).catch((e) => console.log("tidy error", e && e.stack)));
    ctx.waitUntil(migrate(env).then(() => tipsDaily(env)).catch((e) => console.log("tips error", e && e.stack)));
    ctx.waitUntil(migrate(env).then(() => pickTops(env)).catch((e) => console.log("best clips error", e && e.stack)));
    ctx.waitUntil(migrate(env).then(() => coinsDaily(env, freeBytes(env), (to, subject, text) => plainMail(env, to, subject, text))).catch((e) => console.log("coins error", e && e.stack)));
    ctx.waitUntil(endGifts(env).then(() => enforceQuota(env)).catch((e) => console.log("quota error", e && e.stack)));
    ctx.waitUntil(indexNow(env).catch((e) => console.log("indexnow error", e && e.stack)));
    ctx.waitUntil(runAlerts(env).catch((e) => console.log("alerts error", e && e.stack)));
    ctx.waitUntil(runNewAccWatch(env).catch((e) => console.log("new accounts watch error", e && e.stack)));
    ctx.waitUntil(runErrors(env).catch((e) => console.log("errors alert error", e && e.stack)));
    ctx.waitUntil(runBackupDrill(env).catch((e) => console.log("backup drill error", e && e.stack)));
    ctx.waitUntil(runWeekly(env).catch((e) => console.log("weekly report error", e && e.stack)));
  },
};

// every 500+ answer is counted per route group for the daily error alert (watch.js)
export default watched(app, (env, k) => bump(env, k, 1, [ZONES[0]]), () => fail("Echo Cloud had a problem - try again", 500));


// ----- cloud games (12 Nov 2026) -----
// A game folder with clips in Echo Cloud shows in Echo's sidebar on every PC signed in to the account, also where the
// game was never played. The folder itself comes with the clips (they're stored as Echo/<folder>/<clip>.mp4 - old
// uploads too, so nothing per clip is needed here); only the game's icon is kept here: once per game per account,
// k = the folder name in lower case. Echo's icons are 64x64 PNGs of ~1-5 KB, so they live in D1 as base64 (no R2
// request, gone with the account). Echo sends one only when the account has none for that game or its icon changed.
// a 64x64 PNG is at most ~17 KB even when nothing compresses; more was room to store anything in D1 (500 games x
// 64 KB per account, and D1 has a size limit for everything)
const GAME_ICON_MAX = 20 * 1024;   // bytes of PNG
const GAME_ICONS_TOTAL = 2 * 1024 * 1024;   // bytes of PNG per account, all games together
const GAMES_MAX = 500;             // games per account
const gameKey = (v) => String(v || "").normalize("NFC").trim().toLowerCase();
/// a sidebar top folder name: no slashes / control characters, not hidden, not too long ("" = not usable)
function gameName(v) {
  const n = String(v || "").normalize("NFC").trim();
  return n && n.length <= 120 && !/[\\/\u0000-\u001f]/.test(n) && !n.startsWith(".") ? n : "";
}

/// GET /games -> {games: [{k, name, hash, updated}]} (the pictures come with POST /games/icons)
async function gamesList(user, env) {
  const rows = (await env.DB.prepare("SELECT k, name, hash, updated FROM game_icons WHERE user_id = ? ORDER BY k LIMIT ?")
    .bind(user.id, GAMES_MAX).all()).results || [];
  return json({ games: rows });
}

/// POST /games/icons {keys} -> {icons: {k: base64 PNG}, hashes: {k: hash}} (games without an icon are left out)
async function gamesIcons(req, user, env) {
  const b = await body(req);
  const keys = [...new Set((Array.isArray(b.keys) ? b.keys : []).map(gameKey).filter(Boolean))].slice(0, 100);
  const icons = {}, hashes = {};
  for (let i = 0; i < keys.length; i += 90) {
    const part = keys.slice(i, i + 90);
    const rows = (await env.DB.prepare(`SELECT k, hash, png FROM game_icons WHERE user_id = ? AND k IN (${part.map(() => "?").join(",")})`)
      .bind(user.id, ...part).all()).results || [];
    for (const r of rows) { icons[r.k] = r.png; hashes[r.k] = r.hash; }
  }
  return json({ icons, hashes });
}

/// GET /g/<hash>.png: a game's icon on the Community page. The page only names the icon most players of that game share
/// (one person's odd picture can't take over a game), so the address is its hash and never changes.
async function gameIconFile(req, env, hash) {
  const r = await env.DB.prepare("SELECT png FROM game_icons WHERE hash = ? LIMIT 1").bind(hash).first();
  if (!r) return new Response("Not found", { status: 404 });
  let bin;
  try { bin = Uint8Array.from(atob(r.png), (c) => c.charCodeAt(0)); } catch { return new Response("Not found", { status: 404 }); }
  return new Response(req.method === "HEAD" ? null : bin, { headers: { "content-type": "image/png", "cache-control": "public, max-age=31536000, immutable", "x-content-type-options": "nosniff" } });
}

/// POST /games/icon {name, png: base64}: the icon of game folder `name` for this account (the same picture again = no write)
async function gamesIconSave(req, user, env) {
  const b = await body(req);
  const name = gameName(b.name), k = gameKey(name);
  const png = String(b.png || "").replace(/\s+/g, "");
  if (!k) return fail("Bad game name");
  if (!png || png.length > Math.ceil(GAME_ICON_MAX / 3) * 4 || !/^[A-Za-z0-9+/]+={0,2}$/.test(png)) return fail("Bad game icon");
  let head = "";
  try { head = atob(png.slice(0, 12)); } catch { /* not base64: refused below */ }
  if (!head.startsWith("\x89PNG\r\n\x1a\n")) return fail("Bad game icon");
  const hash = await sha256(png);
  const old = await env.DB.prepare("SELECT hash FROM game_icons WHERE user_id = ? AND k = ?").bind(user.id, k).first();
  if (old && old.hash === hash) return json({ ok: true, k, hash, same: true });
  if (!(await allow(env, `gicon:${user.id}`, 100, 3600))) return fail("Too many game icons - try again later", 429);
  if (!old) {
    const n = await env.DB.prepare("SELECT COUNT(*) AS n FROM game_icons WHERE user_id = ?").bind(user.id).first();
    if (Number((n && n.n) || 0) >= GAMES_MAX) return fail("Too many games", 409);
  }
  const all = await env.DB.prepare("SELECT COALESCE(SUM(LENGTH(png)), 0) AS n FROM game_icons WHERE user_id = ? AND k != ?").bind(user.id, k).first();
  if (Number((all && all.n) || 0) + png.length > Math.ceil(GAME_ICONS_TOTAL / 3) * 4) return fail("Too many game icons", 409);
  await env.DB.prepare(`INSERT INTO game_icons (user_id, k, name, hash, png, updated) VALUES (?, ?, ?, ?, ?, ?)
    ON CONFLICT(user_id, k) DO UPDATE SET name = excluded.name, hash = excluded.hash, png = excluded.png, updated = excluded.updated`)
    .bind(user.id, k, name, hash, png, now()).run();
  return json({ ok: true, k, hash });
}

// ----- moderators + reports -----
// The admin adds moderators in /admin (by the email of an existing Echo Cloud account). They sign in at echoclip.link/mod
// with the normal Echo sign-in code (no account is made there) and can: see reports people sent from share pages and
// profiles, remove share links (not the clip itself), remove profiles, change @names (not to reserved names); the rest
// (hide, clear, suspend, notes, words) is in mod.js.
// Everything a moderator does is written to mod_log (shown in /admin). Moderators never see account emails.
const REPORT_REASONS = { stolen: "Not theirs / copyright", hate: "Hate or harassment", sexual: "Sexual content", minor: "Harms a child",
  gore: "Violence or gore", privacy: "Shows private information", fake: "Pretends to be someone else", spam: "Spam or scam", other: "Something else" };
const URGENT = "minor"; // always on top of the list

async function modTables(env) {
  await env.DB.batch([
    env.DB.prepare("CREATE TABLE IF NOT EXISTS mods (user_id TEXT PRIMARY KEY, email TEXT NOT NULL, added INTEGER NOT NULL)"),
    env.DB.prepare("CREATE TABLE IF NOT EXISTS mod_log (at INTEGER NOT NULL, who TEXT NOT NULL, action TEXT NOT NULL, target TEXT NOT NULL, detail TEXT)"),
    env.DB.prepare("CREATE TABLE IF NOT EXISTS reports (id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL, target TEXT NOT NULL, reason TEXT NOT NULL, "
      + "details TEXT, contact TEXT, created INTEGER NOT NULL, h TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'open', handled_by TEXT, handled_at INTEGER NOT NULL DEFAULT 0)"),
    env.DB.prepare("CREATE INDEX IF NOT EXISTS reports_open ON reports (status, kind, target)"),
    ...MOD_TABLES.map((q) => env.DB.prepare(q)),
  ]);
  for (const table of new Set(MOD_COLUMNS.map((c) => c[0]))) {
    const have = new Set(((await env.DB.prepare(`PRAGMA table_info(${table})`).all()).results || []).map((c) => c.name));
    for (const [t, c, type] of MOD_COLUMNS) if (t === table && !have.has(c)) await env.DB.prepare(`ALTER TABLE ${t} ADD COLUMN ${c} ${type}`).run();
  }
}

async function modLog(env, who, action, target, detail = "", userId = null) {
  await env.DB.prepare("INSERT INTO mod_log (at, who, action, target, detail, user_id) VALUES (?, ?, ?, ?, ?, ?)").bind(now(), who, action, target, String(detail).slice(0, 300), userId).run();
}
/// open reports about something are closed when a moderator / the admin acts on it
async function closeReports(env, kind, target, who, status = "done") {
  await env.DB.prepare("UPDATE reports SET status = ?, handled_by = ?, handled_at = ? WHERE kind = ? AND target = ? AND status = 'open'")
    .bind(status, who, now(), kind, target).run();
}
const shareIdOf = (v) => String(v || "").replace(/^.*\/s\//, "").replace(/\.(mp4|jpg)$/, "").replace(/[/?#].*$/, "").trim().toLowerCase();
/// the same for a link with a name of its own
const realId = async (env, v) => {
  const id = shareIdOf(v), r = id && (await env.DB.prepare("SELECT id FROM shares WHERE id = ? OR slug = ?").bind(id, id).first());
  return r ? r.id : id;
};
/// what a report is about: "s" a share link, "c" a comment, "u" a profile
const reportKey = (kind, target) => (kind === "s" ? ["s", shareIdOf(target)] : kind === "c" ? ["c", String(target || "").replace(/\D/g, "")] : ["u", handleOf(target)]);
const handleOf = (v) => String(v || "").trim().toLowerCase().replace(/^.*\/u\//, "").replace(/^@/, "").replace(/[/?#].*$/, "");

/// The moderator behind this request (session token from /mod), or null.
async function modFrom(req, env) {
  const user = await userFromToken(req, env).catch(() => null);
  if (!user) return null;
  // the admin (signed in on the website or on /admin) can use /mod too, logged as "admin"; the app's own token can't
  if (/^Bearer (adm_|site_)/.test(req.headers.get("authorization") || "") && isAdminEmail(env, user.email)) return { user, label: "admin" };
  const m = await env.DB.prepare("SELECT * FROM mods WHERE user_id = ?").bind(user.id).first();
  if (!m) return null;
  // the @name, never a piece of the email address: the other moderators read it in the log
  const p = await profileOf(env, user.id);
  // level "admin" (19 Dec 2026): a full moderator on /mod who also has echoclip.link/admin (staff.js)
  return { user, label: p ? "@" + p.handle : "moderator " + user.id.slice(0, 4), ...rightsOf(m.level) };
}

// --- the report page: /report?s=<share id> or /report?u=<@name>, plain HTML form (works without JavaScript) ---
async function reportTarget(env, kind, target) {
  if (kind === "s") {
    if (!/^[a-z0-9]{6,20}$/.test(target)) return null;
    const r = await env.DB.prepare("SELECT id, title, kind, thumb, hidden FROM shares WHERE id = ?").bind(target).first();
    if (r && r.kind === "image") return { what: "this screenshot", name: r.title || "A shared screenshot", back: `/s/${r.id}` };
    return r ? { what: "this clip", name: r.title || "A shared clip", back: `/s/${r.id}`, thumb: r.thumb && !r.hidden ? `/s/${r.id}.jpg` : "" } : null;
  }
  if (kind === "c") {
    const c = await commentOf(env, target);
    return c && !c.hidden ? { what: "this comment", kind: "comment", name: c.text, back: c.wall ? `/u/${c.wall}#wall` : `/s/${c.slug || c.share_id}` } : null;
  }
  if (!HANDLE_RE.test(target)) return null;
  const p = await env.DB.prepare("SELECT handle, name, avatar, color FROM profiles WHERE handle = ?").bind(target).first();
  return p ? { what: "this profile", kind: "profile", name: `${p.name || p.handle} (@${p.handle})`, back: `/u/${p.handle}`, color: cleanColor(p.color),
    avatar: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "" } : null;
}
async function reportPage(req, env) {
  const u = new URL(req.url);
  const kind = u.searchParams.get("s") ? "s" : u.searchParams.get("c") ? "c" : "u";
  const target = kind === "s" ? await realId(env, u.searchParams.get("s")) : reportKey(kind, u.searchParams.get(kind))[1];
  const t = await reportTarget(env, kind, target);
  if (!t) return reportResult("Nothing to report here", "This link or profile doesn't exist anymore.", [["Go to the home page", "/"]], 404);
  return reportForm(kind, target, t, Object.entries(REPORT_REASONS).filter(([k]) => kind === "u" || k !== "fake"));
}
async function reportSend(req, env) {
  let f;
  try { f = await req.formData(); } catch { return reportResult("The report didn't arrive", "Go back and try again.", [["Go to the home page", "/"]], 400); }
  const [kind, target] = reportKey(f.get("kind"), f.get("target"));
  const reason = REPORT_REASONS[f.get("reason")] ? String(f.get("reason")) : "";
  const t = await reportTarget(env, kind, target);
  if (!t || !reason) return reportResult("The report wasn't sent", t ? "Pick what's wrong, then send it again." : "This link or profile doesn't exist anymore.", [t ? ["Try again", `/report?${kind}=${encodeURIComponent(target)}`] : ["Go to the home page", "/"]], 400);
  const thanks = reportResult("Report sent, thank you", `Echo's moderators will look at ${t.what}.`, [[`Back to ${t.what}`, t.back], ["Read the guidelines", "/guidelines"]]);
  if (kind !== "u" && ["fake"].includes(reason)) return reportResult("The report wasn't sent", "That reason is for profiles. Pick another one.", [["Try again", `/report?${kind}=${encodeURIComponent(target)}`]], 400);
  // one report per person (network) per thing per day; limited per network and in total so nobody can flood the list
  const h = await sha256(`${new Date().toISOString().slice(0, 10)}:${netOf(req)}:${kind}:${target}`);
  if (await env.DB.prepare("SELECT 1 AS x FROM reports WHERE h = ?").bind(h).first()) return thanks;
  if (!(await allow(env, `rep:${netOf(req)}`, 10, 3600)) || !(await allow(env, "rep:day", 300, 86400)))
    return reportResult("Too many reports for now", "Try again later, or email support@echoclip.link.", [[`Back to ${t.what}`, t.back]], 429);
  await env.DB.prepare("INSERT INTO reports (kind, target, reason, details, contact, created, h) VALUES (?, ?, ?, ?, ?, ?, ?)")
    .bind(kind, target, reason, String(f.get("details") || "").replace(/\r/g, "").trim().slice(0, 1000), cleanEmail(f.get("contact")), now(), h).run();
  await reported(env, { kind, target, reason: REPORT_REASONS[reason], urgent: reason === URGENT }, modLog).catch((e) => console.log("report follow-up", e && e.message));
  return thanks;
}

// --- moderator API (/mod/*, session token of a moderator's account) ---
async function modReports(env, withContact) {
  const all = async (sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
  const open = await all(`SELECT kind, target, COUNT(*) AS n, MIN(created) AS first, MAX(created) AS last, MAX(taken_by) AS taken, MAX(reason = 'minor') AS urgent FROM reports WHERE status = 'open'
      GROUP BY kind, target ORDER BY urgent DESC, n DESC, last DESC LIMIT 100`);
  for (const o of open) {
    o.items = (await all("SELECT reason, details, created" + (withContact ? ", contact" : "") + " FROM reports WHERE status = 'open' AND kind = ? AND target = ? ORDER BY created DESC LIMIT 10", o.kind, o.target))
      .map((x) => ({ ...x, reason: REPORT_REASONS[x.reason] || x.reason }));
    if (o.kind === "s") {
      const s = await env.DB.prepare("SELECT s.title, s.about, s.views, s.created, s.hidden, s.thumb, s.dur, s.kind AS type, p.handle FROM shares s LEFT JOIN profiles p ON p.user_id = s.user_id WHERE s.id = ?").bind(o.target).first();
      o.exists = !!s; if (s) { o.title = [s.title, s.about].filter(Boolean).join(" · "); o.views = s.views || 0; o.hidden = s.hidden; o.thumb = s.thumb; o.dur = s.dur; o.type = s.type; o.by = s.handle || ""; }
    } else if (o.kind === "c") {
      const c = await commentOf(env, o.target);
      o.exists = !!c; if (c) { o.title = c.text; o.hidden = c.hidden; o.by = c.handle || ""; o.on = c.share_id; o.clip = c.title || ""; o.wall = c.wall || ""; }
    } else {
      const p = await env.DB.prepare("SELECT name, bio, avatar FROM profiles WHERE handle = ?").bind(o.target).first();
      o.exists = !!p; if (p) { o.title = p.name || ""; o.bio = p.bio || ""; o.avatar = p.avatar || 0; }
    }
  }
  // who's a moderator is logged with the address: only the admin reads those lines
  const log = await all(`SELECT at, who, action, target, detail FROM mod_log ${withContact ? "" : `WHERE ${NO_MAIL}`} ORDER BY at DESC LIMIT 40`);
  const week = await env.DB.prepare("SELECT COUNT(*) AS n, SUM(status != 'open') AS done, SUM(status = 'dismissed') AS fine, AVG(CASE WHEN status != 'open' THEN handled_at - created END) AS wait FROM reports WHERE created > ?").bind(now() - 7 * 86400).first();
  return { open, log, week: { reports: week.n || 0, done: week.done || 0, fine: week.fine || 0, wait: Math.round(week.wait || 0) } };
}
async function modApi(req, env, route) {
  const mod = await modFrom(req, env);
  if (!mod) return (await userFromToken(req, env).catch(() => null)) ? fail("This account isn't a moderator (anymore)", 403) : fail("Sign in first", 401);
  if (!(await allow(env, `modact:${mod.user.id}`, 300, 3600))) return fail("Slow down a little", 429);
  const who = mod.label, what = route.replace(/^\w+ \/mod\//, "");
  if (!allowedTo(mod, what)) return fail("Only moderators can do that - ask one", 403);
  const b = req.method === "POST" ? await body(req) : {};
  const more = await modMore({ modReports, reportKey, shareIdOf, realId, handleOf, modLog, closeReports, badgesOf, badgeSet, REASONS: REPORT_REASONS, isAdminUser: (u) => !!u && isAdminEmail(env, u.email),
    mailUser: async (e, id, subject, text) => {
      const u = await e.DB.prepare("SELECT email, plan FROM users WHERE id = ?").bind(id).first();
      if (!u || !u.email || u.plan === "device" || !(await allow(e, "mail:mod", 25, 86400))) return false;
      return plainMail(e, u.email, subject, `Hi,\n\n${text}\n\nThink this is wrong? Answer this mail.\n\nEcho`);
    } }, env, mod, what, b, new URL(req.url));
  if (more) return more.error ? fail(more.error, more.status) : json(more);
  if (route === "POST /mod/dismiss") {
    const [kind, target] = reportKey(b.kind, b.target);
    await closeReports(env, kind, target, who, "dismissed");
    await modLog(env, who, "dismissed reports", (kind === "s" ? "/s/" : kind === "c" ? "comment " : "@") + target, b.note || "");
    return json({ ok: true });
  }
  if (route === "POST /mod/takedown") {
    const r = await shareTakedown(env, shareIdOf(b.id), false);
    if (r.error) return fail(r.error, r.status);
    await closeReports(env, "s", r.id, who);
    await modLog(env, who, "removed share link", "/s/" + r.id, b.note || "", r.user);
    return json({ ok: true, id: r.id });
  }
  if (route === "POST /mod/profile-takedown") {
    const r = await profileRemove(env, handleOf(b.handle), !!b.block);
    if (r.error) return fail(r.error, r.status);
    await closeReports(env, "u", r.handle, who);
    await modLog(env, who, "removed profile" + (r.blocked ? " (+ blocked @name)" : ""), "@" + r.handle, b.note || "", r.user || null);
    return json({ ok: true, handle: r.handle, blocked: r.blocked });
  }
  if (route === "POST /mod/profile-handle") {
    if (String(b.who || "").includes("@") && String(b.who).indexOf("@") > 0) return fail("Use their @name or /u/ link");
    const to = String(b.to || "").trim().toLowerCase().replace(/^@/, "");
    if (to && RESERVED.has(to)) return fail("That @name is reserved");
    const r = await handleChange(env, String(b.who || ""), to, !!b.block_old);
    if (r.error) return fail(r.error, r.status);
    if (r.from) await closeReports(env, "u", r.to, who);
    await modLog(env, who, "changed @name" + (r.blocked ? " (+ blocked old)" : ""), "@" + (r.from || "?") + " -> @" + r.to, b.note || "", r.user);
    return json({ ok: true, from: r.from, to: r.to, blocked: r.blocked });
  }
  return fail("Unknown", 404);
}

// --- admin: moderators list + reports in /admin ---
async function adminMods(req, env) {
  const denied = await adminDenied(req, env); if (denied) return denied;
  if (req.method === "POST") {
    const b = await body(req);
    const email = cleanEmail(b.email);
    if (!email) return fail("Enter the email of their Echo Cloud account");
    if (b.remove) {
      const was = await env.DB.prepare("SELECT level FROM mods WHERE email = ? OR user_id = (SELECT id FROM users WHERE email = ?)").bind(email, email).first();
      await env.DB.prepare("DELETE FROM mods WHERE email = ? OR user_id = (SELECT id FROM users WHERE email = ?)").bind(email, email).run();
      await modLog(env, "admin", `removed ${ROLE_NAMES[was && was.level] || "moderator"}`, email);
    } else {
      const u = await accountFor(env, email);
      if (!u) return fail("No Echo Cloud account with that email - they need to sign in to Echo Cloud once first", 404);
      const level = ["helper", "admin"].includes(b.level) ? b.level : "mod", had = await env.DB.prepare("SELECT added FROM mods WHERE user_id = ?").bind(u.id).first();
      await env.DB.prepare("INSERT OR REPLACE INTO mods (user_id, email, added, level) VALUES (?, ?, ?, ?)").bind(u.id, u.email, had ? had.added : now(), level).run();
      await modLog(env, "admin", `${had ? "made" : "added"} ${ROLE_NAMES[level]}`, u.email);
    }
  }
  const mods = ((await env.DB.prepare("SELECT m.email, m.added, m.level, (SELECT MAX(last_seen) FROM sessions s WHERE s.user_id = m.user_id) AS seen FROM mods m ORDER BY m.added").all()).results) || [];
  return json({ mods, ...(await modReports(env, true)) });
}
