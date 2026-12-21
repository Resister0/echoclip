// "Continue with Discord": which account a Discord account opens, a new one needs a verified email, a token made for another
// app is refused, Echo gets its token once, and a link from the Customise page never takes a Discord account away from
// another Echo account.
import { test } from "node:test";
import assert from "node:assert/strict";
import { authorizeUrl, DISCORD_APP, discordDone, discordLinkStart, discordPoll, discordAuthStart, echoCode, pickAccount, sha256 } from "../src/discordauth.js";

test("which account", () => {
  const a = { id: "a" }, b = { id: "b" };
  assert.equal(pickAccount({ byDiscord: a, byEmail: b, email: "x@y.dk", verified: true }).user, a);
  assert.equal(pickAccount({ byEmail: b, email: "x@y.dk", verified: true }).user, b);
  // an unverified Discord email never opens an account that has that email
  assert.ok(pickAccount({ byEmail: b, email: "x@y.dk", verified: false }).error);
  assert.ok(pickAccount({ email: "x@y.dk", verified: true }).make);
  assert.ok(pickAccount({ email: "x@y.dk", verified: false }).error);
});

test("Discord's page: Echo's app, the registered way back, only id + email, no secret", () => {
  const u = new URL(authorizeUrl("https://echoclip.link", "s"));
  assert.equal(u.searchParams.get("client_id"), DISCORD_APP);
  assert.equal(u.searchParams.get("redirect_uri"), "https://echoclip.link/discord/back");
  assert.equal(u.searchParams.get("scope"), "identify email");
  assert.equal(u.searchParams.get("response_type"), "token");
});

// a small stand-in for the tables this uses
function fakeEnv(users) {
  const auth = new Map(), sessions = [];
  const run = (sql, a) => {
    if (/^DELETE FROM discord_auth WHERE at </.test(sql)) return null;
    if (/^INSERT INTO discord_auth \(state, next, app, at, link, bind\)/.test(sql)) { auth.set(a[0], { state: a[0], next: a[1], app: a[2], at: a[3], link: a[4], bind: a[5] }); return null; }
    if (/^UPDATE discord_auth SET next = 'busy' WHERE state = \? AND next != 'busy' RETURNING/.test(sql)) { const r = auth.get(a[0]); if (!r || r.next === "busy") return null; r.next = "busy"; return { state: r.state }; }
    if (/^UPDATE discord_auth SET token = \?, user_id = \?, at = \? WHERE state/.test(sql)) { const r = auth.get(a[3]); if (r) Object.assign(r, { token: a[0], user_id: a[1], at: a[2] }); return null; }
    if (/^SELECT \* FROM discord_auth WHERE state/.test(sql)) return auth.get(a[0]) || null;
    if (/^SELECT \* FROM discord_auth WHERE app/.test(sql)) return [...auth.values()].find((r) => r.app === a[0]) || null;
    if (/^DELETE FROM discord_auth WHERE state = \? AND token/.test(sql)) { const r = auth.get(a[0]); if (!r || !r.token) return null; auth.delete(a[0]); return { token: r.token, user_id: r.user_id }; }
    if (/^DELETE FROM discord_auth WHERE state/.test(sql)) { auth.delete(a[0]); return null; }
    if (/^INSERT INTO sessions/.test(sql)) { sessions.push(a); return null; }
    if (/^SELECT \* FROM users WHERE discord_id/.test(sql)) return users.find((u) => u.discord_id === a[0]) || null;
    if (/^SELECT \* FROM users WHERE id/.test(sql)) return users.find((u) => u.id === a[0]) || null;
    if (/^SELECT 1 AS x FROM users WHERE discord_id = \? AND id !=/.test(sql)) return users.find((u) => u.discord_id === a[0] && u.id !== a[1]) ? { x: 1 } : null;
    if (/^SELECT 1 AS x FROM users WHERE discord_id/.test(sql)) return users.find((u) => u.discord_id === a[0]) ? { x: 1 } : null;
    if (/^UPDATE users SET discord_made = 1 WHERE id/.test(sql)) { const u = users.find((x) => x.id === a[0]); if (u) u.discord_made = 1; return null; }
    if (/^UPDATE users SET discord_id/.test(sql)) { const u = users.find((x) => x.id === a[2]); if (u && (!/IS NULL/.test(sql) || !u.discord_id)) Object.assign(u, { discord_id: a[0], discord_name: a[1] }); return null; }
    // newacc.js (10 Dec 2026): the new-accounts-per-network table - none made before in these tests
    if (/newacc/.test(sql)) return /^SELECT COUNT/.test(sql) ? { n: 0 } : null;
    throw new Error("unknown sql: " + sql);
  };
  const stmt = (sql) => ({ args: [], bind(...a) { return { ...this, args: a }; },
    async first() { return run(sql, this.args); }, async run() { run(sql, this.args); return {}; } });
  return { auth, sessions, DB: { prepare: stmt, async batch(l) { for (const s of l) await s.run(); } } };
}
const L = (users) => ({
  cleanEmail: (e) => e.toLowerCase(), emailProblem: () => "", allow: async () => true, netOf: () => "n",
  accountFor: async (env, e) => users.find((u) => u.email === e) || null,
  makeAccount: async (env, email) => { const u = { id: "new", email }; users.push(u); return u; },
  meOf: async (env, user) => ({ id: user.id, email: user.email }),
});
// Discord's answers for a token: which app it was made for, and the person
const discord = (who, app = DISCORD_APP) => async (u) => (u.endsWith("/oauth2/@me")
  ? new Response(JSON.stringify({ application: { id: app }, scopes: ["identify", "email"] })) : new Response(JSON.stringify(who)));
// the starting tab's value (discord-go.js); every test's tab keeps this one unless it says otherwise
const TAB = "1".repeat(32);
const start = async (env, q, bind = TAB) => new URL((await discordAuthStart(env, "https://echoclip.link", { ...Object.fromEntries(new URLSearchParams(q)), bind }, (n) => n || "/customize")).url).searchParams.get("state");
// the way back in the starting tab; Echo's sign-ins say yes to the code
const come = (env, state, users, who, app, extra = {}) => discordDone(new Request("https://echoclip.link/"), env, { state, token: "t", bind: TAB, sure: true, ...extra }, L(users), discord(who, app));

test("the website: the email's account, a website session, and the Discord account gets linked", async () => {
  const users = [{ id: "a", email: "x@y.dk" }], env = fakeEnv(users);
  const r = await come(env, await start(env, "next=/clips"), users, { id: "55555", username: "x", email: "X@y.dk", verified: true });
  assert.match(r.token, /^site_[0-9a-f]{64}$/);
  assert.equal(r.next, "/clips");
  assert.equal(users[0].discord_id, "55555");
  assert.equal(env.auth.size, 0);
});

test("a token another app got for the same person is refused", async () => {
  const users = [{ id: "a", email: "x@y.dk" }], env = fakeEnv(users);
  const r = await come(env, await start(env, "next=/"), users, { id: "55555", email: "x@y.dk", verified: true }, "999999999");
  assert.equal(r.status, 502);
  assert.equal(r.token, undefined);
});

test("the website: somebody new gets an account and goes on where they were, never without a verified email", async () => {
  const users = [], env = fakeEnv(users);
  const no = await come(env, await start(env, "next=/"), users, { id: "55555", email: "new@y.dk", verified: false });
  assert.equal(no.status, 400);
  assert.equal(users.length, 0);
  const r = await come(env, await start(env, `next=${encodeURIComponent("/pricing?buy=250-year")}`), users, { id: "55555", email: "new@y.dk", verified: true });
  assert.match(r.token, /^site_[0-9a-f]{64}$/);
  assert.equal(r.next, "/pricing?buy=250-year");
  assert.equal(users.length, 1);
  // not on the way anywhere: their profile first
  const other = await come(env, await start(env, "next=/"), users, { id: "77777", email: "other@y.dk", verified: true });
  assert.equal(other.next, "/customize");
});

test("Echo: a new account, and its token handed out once", async () => {
  const users = [], env = fakeEnv(users), secret = "ab".repeat(32);
  const state = await start(env, `app=${await sha256(secret)}`);
  assert.deepEqual(await discordPoll(env, secret, L(users)), { waiting: true });
  const r = await come(env, state, users, { id: "66666", email: "new@y.dk", verified: true });
  assert.equal(r.status, 200);
  assert.equal(r.token, undefined);
  const got = await discordPoll(env, secret, L(users));
  assert.equal(got.id, "new");
  assert.equal(users[0].discord_made, 1, "marked as made with Discord");
  assert.match(got.token, /^[0-9a-f]{64}$/);
  assert.equal((await discordPoll(env, secret, L(users))).status, 410);
});

test("Echo asking while the account is being made is told to wait, not that it ran out", async () => {
  const users = [], env = fakeEnv(users), secret = "cd".repeat(32), seen = [];
  const state = await start(env, `app=${await sha256(secret)}`);
  const ask = async () => seen.push(await discordPoll(env, secret, L(users)));
  const slow = { ...L(users), makeAccount: async (e, email) => { await ask(); const u = { id: "new", email }; users.push(u); return u; } };
  const who = discord({ id: "66666", email: "new@y.dk", verified: true });
  const done = (l, w) => discordDone(new Request("https://echoclip.link/"), env, { state, token: "t", bind: TAB, sure: true }, l, w);
  const r = await done(slow, async (u) => { await ask(); return who(u); });
  assert.equal(r.status, 200);
  assert.deepEqual(seen, [{ waiting: true }, { waiting: true }, { waiting: true }]);
  assert.equal((await done(L(users), who)).status, 410, "the same way back a second time");
  assert.match((await discordPoll(env, secret, L(users))).token, /^[0-9a-f]{64}$/);
});

test("Echo: a sign-in that can't go on ends the waiting", async () => {
  const users = [], env = fakeEnv(users), secret = "ef".repeat(32);
  const state = await start(env, `app=${await sha256(secret)}`);
  assert.equal((await come(env, state, users, { id: "66666", email: "new@y.dk", verified: false })).status, 400);
  assert.equal((await discordPoll(env, secret, L(users))).status, 410);
});

test("a used or unknown way back doesn't sign in", async () => {
  const users = [{ id: "a", email: "x@y.dk" }], env = fakeEnv(users);
  const state = await start(env, "next=/");
  await come(env, state, users, { id: "55555", email: "x@y.dk", verified: true });
  assert.equal((await come(env, state, users, { id: "55555", email: "x@y.dk", verified: true })).status, 410);
  assert.equal((await come(env, "f".repeat(32), users, { id: "55555", email: "x@y.dk", verified: true })).status, 410);
});

test("Link Discord: links when free, never takes it from another Echo account", async () => {
  const users = [{ id: "a", email: "a@y.dk" }, { id: "b", email: "b@y.dk", discord_id: "77777" }], env = fakeEnv(users);
  const go = async (user) => new URL((await discordLinkStart(env, user, "https://echoclip.link", TAB)).url).searchParams.get("state");
  assert.equal((await come(env, await go(users[0]), users, { id: "77777", verified: true })).status, 409);
  assert.equal(users[0].discord_id, undefined);
  const r = await come(env, await go(users[0]), users, { id: "88888", username: "a", verified: false });
  assert.equal(r.go, "/settings");
  assert.equal(users[0].discord_id, "88888");
});

// 15 Dec 2026: someone starts a sign-in (Echo's, the website's or Link Discord) and sends Discord's page to someone else.
// Before, that person's account (or Discord) went to the one who started it.
test("a sign-in started in one tab can't be finished in another", async () => {
  const users = [{ id: "victim", email: "v@y.dk", discord_id: "55555" }, { id: "att", email: "a@y.dk" }], env = fakeEnv(users), secret = "aa".repeat(32);
  const who = { id: "55555", email: "v@y.dk", verified: true };
  const echo = await start(env, `app=${await sha256(secret)}`);
  for (const bind of [undefined, "", "2".repeat(32)]) {
    const r = await come(env, echo, users, who, undefined, { bind });
    assert.equal(r.status, 403);
    assert.deepEqual(await discordPoll(env, secret, L(users)), { waiting: true }, "nothing for the one who started it");
  }
  assert.equal(env.sessions.length, 0);
  assert.ok(env.auth.has(echo), "the row stays for its own tab");
  const link = new URL((await discordLinkStart(env, users[1], "https://echoclip.link", TAB)).url).searchParams.get("state");
  assert.equal((await come(env, link, users, { id: "99999" }, undefined, { bind: "2".repeat(32) })).status, 403);
  assert.equal(users[1].discord_id, undefined, "the other person's Discord isn't linked to this account");
  assert.equal((await come(env, await start(env, "next=/"), users, who, undefined, { bind: "2".repeat(32) })).status, 403);
  // a start without a tab value isn't made at all
  assert.equal((await discordAuthStart(env, "https://echoclip.link", { next: "/" }, (n) => n)).status, 400);
  assert.equal((await discordLinkStart(env, users[1], "https://echoclip.link", "")).status, 400);
});

test("Echo: the code is checked before Echo gets the account", async () => {
  const users = [{ id: "a", email: "x@y.dk", discord_id: "55555" }], env = fakeEnv(users), secret = "bc".repeat(32);
  const app = await sha256(secret), state = await start(env, `app=${app}`);
  const who = { id: "55555", email: "x@y.dk", verified: true };
  const ask = await come(env, state, users, who, undefined, { sure: undefined });
  assert.equal(ask.confirm, echoCode(app));
  assert.match(ask.confirm, /^[0-9A-F]{4}-[0-9A-F]{4}$/);
  assert.equal(env.sessions.length, 0);
  assert.deepEqual(await discordPoll(env, secret, L(users)), { waiting: true });
  assert.equal((await come(env, state, users, who)).status, 200);
  assert.match((await discordPoll(env, secret, L(users))).token, /^[0-9a-f]{64}$/);
});
