// "Continue with Discord" (3 Dec 2026): sign in with a Discord account instead of an email code. No passwords, and no
// Discord secret on this server: Discord's page hands a short-lived token to my own page (after the "#", so no server
// log sees it), the page passes it here once, and I ask Discord who it is and whether it was made for Echo's own app.
//  - the website: /signin -> GET /auth/discord?next=... -> Discord asks "allow Echo?" -> /discord/back (a small page,
//    discord-back.js) -> POST /auth/discord/done. The account is found by its linked Discord id, else by the Discord
//    account's verified email; that browser gets a website session ("site_"). The website still never makes accounts.
//  - Echo: it makes a secret, opens /auth/discord?app=<sha-256 of the secret> in the browser and asks
//    POST /auth/discord/poll {secret} until the token is there. Echo may make an account, like the email code in Echo.
//  - already signed in (the Customise page): POST /auth/discord/link gives the address; coming back links the Discord
//    account to that Echo account, the same as typing /link in the Discord, without the code.
// A Discord account that isn't linked to any Echo account yet gets linked to the one it signed in to, so the Premium
// role follows the plan like after /link. The way back /discord/back is already registered for Echo's Discord app.

/// Echo's Discord app (the same one as the bot and Rich Presence); an application id is public
import { monthProblem, noteNew } from "./newacc.js";
import { noteSigned } from "./webuse.js";
export const DISCORD_APP = "1568425616208953395";
export const DISCORD_AUTH_TABLES = [
  // state = the random value Discord hands back; app = hash of Echo's secret ("" on the website); link = the account a
  // Customise "Link Discord" is for; token = Echo's session once signed in, picked up once by /auth/discord/poll
  "CREATE TABLE IF NOT EXISTS discord_auth (state TEXT PRIMARY KEY, next TEXT NOT NULL, app TEXT NOT NULL, at INTEGER NOT NULL, token TEXT, user_id TEXT, link TEXT)",
  "CREATE INDEX IF NOT EXISTS discord_auth_app ON discord_auth (app)",
];
const WAIT = 600;
const API = "https://discord.com/api/v10";
const now = () => Math.floor(Date.now() / 1000);

function hex(bytes) {
  const b = new Uint8Array(bytes);
  crypto.getRandomValues(b);
  return [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
}
export async function sha256(s) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s));
  return [...new Uint8Array(d)].map((x) => x.toString(16).padStart(2, "0")).join("");
}

/// on unless switched off with DISCORD_SIGNIN = "off" (a deploy, no new Echo)
export const discordReady = (env) => env.DISCORD_SIGNIN !== "off";

/// Discord's "allow Echo?" page. identify = id and name, email = to find the account. The answer comes after the "#".
export function authorizeUrl(origin, state) {
  const q = new URLSearchParams({ client_id: DISCORD_APP, response_type: "token", redirect_uri: `${origin}/discord/back`, scope: "identify email", state, prompt: "none" });
  return `https://discord.com/oauth2/authorize?${q}`;
}

/// which Echo account a Discord account signs in to: its linked one first, else the verified email's.
/// make = may a new account be made (only from Echo, and only with a verified email)
export function pickAccount({ byDiscord, byEmail, email, verified, app }) {
  if (byDiscord) return { user: byDiscord };
  if (verified && email && byEmail) return { user: byEmail };
  if (!app) return { none: true };
  if (!verified || !email) return { error: "Your Discord account has no verified email. Verify it in Discord, or sign in with your email." };
  return { make: true };
}

async function newState(env, next, app, link) {
  const state = hex(16);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM discord_auth WHERE at < ?").bind(now() - WAIT),
    env.DB.prepare("INSERT INTO discord_auth (state, next, app, at, link) VALUES (?, ?, ?, ?, ?)").bind(state, next, app, now(), link),
  ]);
  return state;
}

/// GET /auth/discord: start. ?next= a page of this site (the website), or ?app=<64 hex> (Echo)
export async function discordGo(env, url, safeNext) {
  if (!discordReady(env)) return redirect("/signin");
  const app = /^[0-9a-f]{64}$/.test(url.searchParams.get("app") || "") ? url.searchParams.get("app") : "";
  return redirect(authorizeUrl(url.origin, await newState(env, app ? "" : safeNext(url.searchParams.get("next")), app, null)));
}

/// POST /auth/discord/link (signed in): the address that links a Discord account to this Echo account
export async function discordLinkStart(env, user, origin) {
  if (!discordReady(env)) return { error: "Discord isn't set up here yet", status: 503 };
  return { url: authorizeUrl(origin, await newState(env, "/settings", "", user.id)) };
}

/// POST /auth/discord/done {state, token} from the /discord/back page. Answers what the page does next:
/// {token, next} (the website: keep the session, go on), {go} (open this page), or {title, text, acts, status}.
/// L = the sign-in helpers of index.js
export async function discordDone(req, env, b, L, send = fetch) {
  const state = String(b.state || ""), access = String(b.token || "");
  const row = /^[0-9a-f]{32}$/.test(state) ? await env.DB.prepare("SELECT * FROM discord_auth WHERE state = ?").bind(state).first() : null;
  const runOut = () => say("This sign-in has run out", "Start again from the sign-in page.", 410, [["Sign in", "/signin"]]);
  if (!row || row.at < now() - WAIT || row.token) return runOut();
  const again = row.app ? "Start again from Echo, under Settings → Cloud." : row.link ? "Start again from the Customise page." : "Start again from the sign-in page.";
  // "Cancel" on Discord's page: back where they came from
  if (!access) { await forget(env, state); return row.app ? say("Signing in was cancelled", again, 400) : { go: row.link ? "/settings" : `/signin?next=${encodeURIComponent(row.next)}` }; }
  // each way back counts once. The website's row goes now. Echo's stays until its token is in it: Echo asks every 2
  // seconds, and while a new account was being made it found no row and gave up with "run out" (13 Dec 2026)
  if (!row.app) await forget(env, state);
  else if (!(await hold(env, state))) return runOut();
  let signedIn = false;
  try {
    const r = await finish(req, env, row, again, await discordUser(access, send), L);
    signedIn = r.status === 200;
    return r;
  } finally {
    if (row.app && !signedIn) await forget(env, state);
  }
}

/// who it is -> their account, a session, and for Echo the token in its waiting row
async function finish(req, env, row, again, who, L) {
  if (!who) return say("Discord didn't answer", `Something went wrong on the way. ${again}`, 502);
  if (row.link) return await linkTo(env, row.link, who);
  const email = who.email ? L.cleanEmail(who.email) : "";
  const byDiscord = await env.DB.prepare("SELECT * FROM users WHERE discord_id = ? AND plan != 'device'").bind(who.id).first();
  const byEmail = email && who.verified ? await L.accountFor(env, email) : null;
  const pick = pickAccount({ byDiscord, byEmail, email, verified: who.verified, app: !!row.app });
  if (pick.error) return say("Can't sign you in", pick.error, 400);
  if (pick.none) return say("No Echo account yet", "No Echo account uses this Discord account or its email. Make one in Echo, under Settings → Cloud: you can sign in with Discord there too.", 404,
    [["Download Echo", "/download"], ["Sign in with your email", `/signin?next=${encodeURIComponent(row.next)}`]]);
  let user = pick.user;
  if (pick.make) {
    const problem = L.emailProblem(email);
    if (problem) return say("Can't sign you in", problem, 400);
    const month = await monthProblem(env, L.netOf(req));   // newacc.js: 5 new accounts per network in 30 days
    if (month) return say("Too many new accounts", month, 429);
    if (!(await L.allow(env, `newacc:${L.netOf(req)}`, Number(env.NEW_ACCOUNTS_PER_DAY || 3), 86400)))
      return say("Too many new accounts", "Too many new Echo Cloud accounts from this network today. Try again tomorrow.", 429);
    user = await L.makeAccount(env, email);
    await noteNew(env, L.netOf(req), user.id);
    await env.DB.prepare("UPDATE users SET discord_made = 1 WHERE id = ?").bind(user.id).run();
  }
  await linkIfFree(env, user, who);
  const token = (row.app ? "" : "site_") + hex(32);
  await env.DB.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, ?, ?, ?)").bind(await sha256(token), user.id, now(), now()).run();
  if (!row.app) { await noteSigned(env, user.id, "discord"); return { token, next: row.next }; }
  // Echo picks it up with /auth/discord/poll; the row lives on until then (or 10 minutes)
  await env.DB.prepare("UPDATE discord_auth SET token = ?, user_id = ?, at = ? WHERE state = ?").bind(token, user.id, now(), row.state).run();
  return say("You're signed in", "Go back to Echo: it's signed in to Echo Cloud now. You can close this tab.", 200);
}

/// POST /auth/discord/poll {secret} (Echo): {waiting} until the browser is done, then the token once
export async function discordPoll(env, secret, L) {
  if (!/^[0-9a-f]{64}$/.test(String(secret || ""))) return { error: "Bad request", status: 400 };
  const app = await sha256(secret);
  const row = await env.DB.prepare("SELECT * FROM discord_auth WHERE app = ? AND at > ? ORDER BY at DESC LIMIT 1").bind(app, now() - WAIT).first();
  if (!row) return { error: "This sign-in has run out. Try again.", status: 410 };
  if (!row.token) return { waiting: true };
  // read and gone in one step: the token is handed out once
  const got = await env.DB.prepare("DELETE FROM discord_auth WHERE state = ? AND token IS NOT NULL RETURNING token, user_id").bind(row.state).first();
  if (!got) return { error: "This sign-in has run out. Try again.", status: 410 };
  const user = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(got.user_id).first();
  return { token: got.token, ...(await L.meOf(env, user)) };
}

/// the token from Discord's page -> {id, name, email, verified}, or null. A token another app got for the same person
/// is refused: it has to be one Discord made for Echo's app.
async function discordUser(access, send) {
  try {
    const auth = { headers: { authorization: `Bearer ${access}` } };
    const me = await send(`${API}/oauth2/@me`, auth);
    if (!me.ok) return null;
    const info = await me.json();
    if (!info.application || String(info.application.id) !== DISCORD_APP || !(info.scopes || []).includes("identify")) return null;
    const u = await send(`${API}/users/@me`, auth);
    if (!u.ok) return null;
    const x = await u.json();
    if (!/^\d{5,25}$/.test(String(x.id || ""))) return null;
    return { id: String(x.id), name: String(x.global_name || x.username || "").replace(/[\u0000-\u001f]/g, "").slice(0, 40), email: x.email || "", verified: !!x.verified };
  } catch { return null; }
}

/// the Customise page's "Link Discord": this Echo account gets the Discord account, unless another one has it
async function linkTo(env, userId, who) {
  const user = await env.DB.prepare("SELECT * FROM users WHERE id = ?").bind(userId).first();
  if (!user) return say("This sign-in has run out", "Start again from the Customise page.", 410);
  const other = await env.DB.prepare("SELECT 1 AS x FROM users WHERE discord_id = ? AND id != ?").bind(who.id, user.id).first();
  if (other) return say("Discord account already linked", "This Discord account is linked to another Echo account. Unlink it there first, or type /link in the Echo Discord to move it here.", 409, [["Back to Customise", "/customize"]]);
  if (user.discord_id !== who.id) {
    if (user.discord_id && user.discord_prem) await env.DB.prepare("INSERT OR IGNORE INTO discord_out (discord_id) VALUES (?)").bind(user.discord_id).run();
    await env.DB.prepare("UPDATE users SET discord_id = ?, discord_name = ?, discord_prem = 0 WHERE id = ?").bind(who.id, who.name, user.id).run();
  }
  return { go: "/settings" };
}

/// links the Discord account when neither side is linked yet (a link to another Echo account is left alone)
async function linkIfFree(env, user, who) {
  if (user.discord_id) return;
  const taken = await env.DB.prepare("SELECT 1 AS x FROM users WHERE discord_id = ?").bind(who.id).first();
  if (taken) return;
  await env.DB.prepare("UPDATE users SET discord_id = ?, discord_name = ?, discord_prem = 0 WHERE id = ? AND discord_id IS NULL").bind(who.id, who.name, user.id).run();
}

const say = (title, text, status, acts = []) => ({ title, text, acts, status });
/// Echo's row is being worked on: true for the first one only, so the same way back can't be used twice
const hold = (env, state) => env.DB.prepare("UPDATE discord_auth SET next = 'busy' WHERE state = ? AND next != 'busy' RETURNING state").bind(state).first();
const forget = (env, state) => env.DB.prepare("DELETE FROM discord_auth WHERE state = ?").bind(state).run();
const redirect = (to) => new Response(null, { status: 302, headers: { location: to, "cache-control": "no-store" } });

/// the routes, for index.js. L = its sign-in helpers (accountFor, makeAccount, ...) and body / json / fail / shell
export function discordRoutes(L) {
  const answer = (r) => (r.error ? L.fail(r.error, r.status) : L.json(r));
  return {
    open: {
      "GET /auth/discord": (req, env, url) => discordGo(env, url, L.safeNext),
      // Discord's way back: a short page, discord-back.js reads the answer after the "#"
      "GET /discord/back": () => {
        const r = L.shell("Signing in", `<div class="card"><h1 id="db-h">Signing you in…</h1><p class="lead" id="db-p">One moment.</p><div class="acts" id="db-acts" hidden></div></div>`, { script: "/discord-back.js" });
        r.headers.set("cache-control", "no-store");
        return r;
      },
      "GET /auth/discord/ready": (req, env) => L.json({ ready: discordReady(env) }),
      "POST /auth/discord/done": async (req, env) => {
        const r = await discordDone(req, env, await L.body(req), L);
        return L.json(r, r.status && r.status !== 200 ? r.status : 200);
      },
      "POST /auth/discord/poll": async (req, env) => answer(await discordPoll(env, (await L.body(req)).secret, L)),
    },
    signed: {
      "POST /auth/discord/link": async (req, env, url, user) => answer(await discordLinkStart(env, user, url.origin)),
    },
  };
}
