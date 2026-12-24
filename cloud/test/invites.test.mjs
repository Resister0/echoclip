// Invite a friend: when an invite counts, what both get, and what doesn't count.
import { test } from "node:test";
import assert from "node:assert/strict";
import { shaky, testSite, signIn } from "./testsite.mjs";
import { addInvite, codeOf, countInvite, dueInvite, inviteBoard, inviteForApp, invitesDaily, letCount, takeBack } from "../src/invites.js";
import { earnedOf } from "../src/earned.js";
import { PLAN_BACKFILL, settle } from "../src/planstate.js";

const { get, db, env } = await testSite();
const DAY = 86400, now = () => Math.floor(Date.now() / 1000), FREE = 5e9;
const row = (sql, ...v) => db.prepare(sql).get(...v), put = (sql, ...v) => db.prepare(sql).run(...v);
const user = (id) => row("SELECT * FROM users WHERE id = ?", id);
let n = 0;
/// a person with a profile (or without), made `age` days ago; calls go out from a network of their own
async function person({ age = 1, handle = true } = {}) {
  const id = `inv${++n}`, h = await (put("INSERT INTO users (id, email, created, quota_bytes) VALUES (?, ?, ?, ?)", id, `${id}@example.com`, now() - age * DAY, FREE), signIn(db, id));
  if (handle) put("INSERT INTO profiles (user_id, handle, name, created, updated) VALUES (?, ?, ?, ?, 1)", id, id, `Person ${n}`, now() - age * DAY);
  const net = `10.0.${n}.1`;
  const call = async (method, path, b, ip = net) => { const r = await get(path, { method, headers: { ...h, "cf-connecting-ip": ip }, body: b ? JSON.stringify(b) : undefined }); return { status: r.status, x: await r.json() }; };
  return { id, net, call, mine: async () => (await call("GET", "/my/invites")).x, take: (code, ip) => call("POST", "/invite/take", { code }, ip) };
}
const clip = (id) => put("INSERT INTO shares (id, user_id, key, created) VALUES (?, ?, 'k', 1)", `clip${id}`, id);
/// what the server does on the first call of a later day
const day = async (id, k) => { const u = user(id), t = now() + k * DAY; return dueInvite(u, t) && countInvite(env, u, FREE, t); };
const use = async (p) => { clip(p.id); await day(p.id, 1); return day(p.id, 2); };

test("the code is read from the code itself and from the link", () => {
  for (const s of ["abcd2345", " ABCD2345 ", "https://echoclip.link/i/abcd2345", "echoclip.link/i/abcd2345/"]) assert.equal(codeOf(s), "abcd2345", s);
  for (const s of ["", null, "abcd234", "abcd23456", "abcd234'", "abcdl345", "/u/abcd2345x"]) assert.equal(codeOf(s), "", String(s));
});

test("it counts on the third day with a clip, once, and both get 1 GB", async () => {
  const a = await person({ age: 90 }), b = await person();
  const m = await a.mine();
  assert.match(m.url, /^https:\/\/echoclip\.link\/i\/[a-z2-9]{8}$/);
  assert.equal((await a.mine()).code, m.code, "the link stays the same");
  assert.deepEqual(m.me, { name: "Person 1", color: "#7c5cff", pic: "" }, "the page shows the next badge next to my own name");
  assert.deepEqual([(await b.take(m.url)).x.ok, (await a.mine()).waiting, (await a.mine()).joined], [true, 1, 0]);
  const app = (await inviteForApp(env, user(a.id), true)).invite;
  assert.deepEqual([app.joined, app.waiting], [0, 1], "Echo's settings know about a friend on the way");
  assert.equal(await day(b.id, 0), false, "the same day doesn't count twice");
  assert.equal(await day(b.id, 1), false);
  assert.equal(await day(b.id, 2), false, "three days, no clip");
  assert.deepEqual((await b.mine()).mine, { by: "Person 1", used: true, clip: false, held: false });
  clip(b.id);
  assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes], [FREE, FREE]);
  assert.equal(await day(b.id, 3), true);
  assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes], [6e9, 6e9]);
  assert.equal(await day(b.id, 4), false);
  const after = await a.mine();
  assert.deepEqual([after.joined, after.waiting, after.extra], [1, 0, 1]);
  assert.ok(!JSON.stringify(after).includes("Person 2"), "never who it was");
  const r = row("SELECT days, last_day, counted FROM invites WHERE friend_id = ?", b.id);
  assert.deepEqual([r.days, r.last_day, r.counted > 0], [0, 0, true], "the day counter is emptied");
});

test("two calls at the same moment count a friend once", async () => {
  const a = await person(), b = await person();
  await b.take((await a.mine()).code); clip(b.id); await day(b.id, 1);
  const u = user(b.id), t = now() + 2 * DAY;
  await Promise.all([countInvite(env, u, FREE, t), countInvite(env, u, FREE, t)]);
  assert.deepEqual([user(a.id).invite_n, user(a.id).quota_bytes], [1, 6e9]);
});

test("a picture or a hidden clip is not a clip, a file in Echo Cloud is", async () => {
  const a = await person(), b = await person();
  await b.take((await a.mine()).code);
  put("INSERT INTO shares (id, user_id, key, created, kind) VALUES ('pic1', ?, 'k', 1, 'image')", b.id);
  put("INSERT INTO shares (id, user_id, key, created, hidden) VALUES ('hid1', ?, 'k', 1, 1)", b.id);
  await day(b.id, 1); assert.equal(await day(b.id, 2), false);
  put("INSERT INTO objects (key, user_id) VALUES ('u/x/1.mp4', ?)", b.id);
  assert.equal(await day(b.id, 3), true);
});

test("who can't take an invite", async () => {
  const a = await person({ age: 90 }), b = await person(), old = await person({ age: 15 });
  const code = (await a.mine()).code, no = async (p, c, ip) => { const r = await p.take(c, ip); assert.ok(r.status >= 400, JSON.stringify(r)); return r.x.error; };
  assert.match(await no(a, code), /your own/);
  assert.match(await no(old, code), /first 14 days/);
  assert.match(await no(b, "zzzz2222"), /doesn't exist/);
  assert.ok((await b.take(code)).x.ok);
  assert.match(await no(b, (await old.mine()).code), /already used/);
  const c = await person();
  assert.match(await no(await person({ age: 90 }), (await b.mine()).code), /first 14 days/);
  const d = await person(); await d.take((await c.mine()).code);
  assert.match(await no(c, (await d.mine()).code), /someone you invited/);
  assert.equal((await get("/invite/take", { method: "POST", body: "{}" })).status, 401);
  assert.equal((await get("/my/invites")).status, 401);
});

test("it counts without anybody coming back: in the daily job, or when one of the two looks", async () => {
  const a = await person(), b = await person(), c = await person(), code = (await a.mine()).code;
  await b.take(code); await c.take(code);
  // the clip comes on the third day, after that day's first call, and the friend never returns
  for (const p of [b, c]) { await day(p.id, 1); assert.equal(await day(p.id, 2), false); clip(p.id); }
  assert.deepEqual([(await b.mine()).extra, (await b.mine()).mine], [1, undefined], "the friend looks at the page");
  assert.equal(user(a.id).quota_bytes, 6e9);
  await invitesDaily(env, FREE, now() + 3 * DAY);
  assert.deepEqual([user(a.id).quota_bytes, user(c.id).quota_bytes, user(a.id).invite_n], [7e9, 6e9, 2], "the daily job");
  await invitesDaily(env, FREE, now() + 4 * DAY);
  assert.equal(user(a.id).invite_n, 2, "once");
});

test("a clip whose link ran out still counts, and the last day of 60 does too", async () => {
  const a = await person(), b = await person(), c = await person(), code = (await a.mine()).code;
  await b.take(code); await c.take(code);
  clip(b.id); await invitesDaily(env, FREE); put("DELETE FROM shares WHERE user_id = ?", b.id);
  await day(b.id, 5); assert.equal(await day(b.id, 9), true);
  clip(c.id); put("UPDATE invites SET days = 3, clip = 0 WHERE friend_id = ?", c.id);
  await invitesDaily(env, FREE, now() + 61 * DAY);
  assert.deepEqual([user(c.id).invite_own, user(a.id).invite_n], [1, 2]);
});

test("a friend from the same home waits for the admin, and can take another friend's invite instead", async () => {
  const a = await person(), b = await person(), c = await person(), d = await person(), e = await person(), code = (await a.mine()).code;
  assert.equal((await b.take(code, a.net)).x.held, true, "the inviter's own network");
  assert.ok(!(await c.take(code)).x.held);
  assert.equal((await d.take(code, c.net)).x.held, true, "a second friend from one network");
  assert.deepEqual([(await a.mine()).waiting, (await a.mine()).held, (await b.mine()).mine.held], [1, 2, true]);
  await use(b); await invitesDaily(env, FREE, now() + 3 * DAY);
  assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes], [FREE, FREE], "never by itself");
  assert.equal((await inviteBoard(env)).open.find((r) => r.friend === `${b.id}@example.com`).held, true);
  assert.deepEqual(await letCount(env, b.id, FREE), { ok: true, counted: true });
  assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes], [6e9, 6e9]);
  assert.equal((await letCount(env, c.id, FREE)).status, 404);
  assert.equal((await d.take(code)).status, 409, "the same invite again changes nothing");
  assert.ok((await d.take((await e.mine()).code)).x.ok);
  assert.deepEqual([(await d.mine()).mine.held, (await a.mine()).held], [false, 0]);
});

test("an invite added by hand still needs the friend to use Echo", async () => {
  const a = await person({ age: 90 }), b = await person({ age: 40 }), add = (p, from) => addInvite(env, user(p.id), from);
  assert.equal((await add(b, "nobody_here")).status, 404);
  assert.equal((await add(b, `@${b.id}`)).status, 400);
  assert.deepEqual(await add(b, `@${a.id}`), { ok: true });
  assert.equal((await add(b, `${a.id}@example.com`)).status, 409);
  assert.equal((await add(a, b.id)).status, 409, "not both ways");
  assert.equal(user(a.id).quota_bytes, FREE);
  await use(b); assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes], [6e9, 6e9]);
});

test("added by hand and with the link: one friend never counts twice", async () => {
  const a = await person({ age: 90 }), other = await person({ age: 90 }), old = await person({ age: 40 }), fresh = await person();
  const code = (await a.mine()).code, refused = async (f) => assert.ok((await addInvite(env, user(f.id), a.id)).error && (await addInvite(env, user(f.id), other.id)).error && !(await f.take(code)).x.ok && !(await f.take((await other.mine()).code)).x.ok);
  // by hand first, for an account that's too old for the link
  assert.equal((await old.take(code)).x.ok, undefined);
  assert.equal((await addInvite(env, user(old.id), a.id)).ok, true);
  await refused(old);
  // the link first, then by hand
  assert.equal((await fresh.take(code)).x.ok, true);
  await refused(fresh);
  assert.deepEqual([await use(old), await use(fresh)], [true, true]);
  await refused(old); await refused(fresh);
  await invitesDaily(env, FREE, now() + 3 * DAY); await invitesDaily(env, FREE, now() + 90 * DAY);
  await refused(old);
  assert.deepEqual([user(a.id).invite_n, user(a.id).quota_bytes, user(other.id).invite_n, user(old.id).quota_bytes], [2, 7e9, 0, 6e9]);
});

test("if the server stops halfway nobody loses a friend", async () => {
  const a = await person(), b = await person();
  await b.take((await a.mine()).code); clip(b.id); await day(b.id, 1);
  const s = shaky(env.DB); s.shake(/UPDATE invites SET counted/, "D1_ERROR: internal error", 1);
  await assert.rejects(countInvite({ ...env, DB: s }, user(b.id), FREE, now() + 2 * DAY));
  assert.deepEqual([user(a.id).invite_n, user(b.id).invite_own], [0, 0], "all or nothing");
  await invitesDaily(env, FREE, now() + 2 * DAY);
  assert.deepEqual([user(a.id).invite_n, user(b.id).quota_bytes], [1, 6e9]);
});

test("10 GB at most, the friends go on counting, and a plan keeps the extra", async () => {
  const a = await person();
  put("UPDATE users SET invite_n = 9, invite_own = 1 WHERE id = ?", a.id);
  await settle(env, a.id, FREE); assert.equal(user(a.id).quota_bytes, 15e9);
  const b = await person(); await b.take((await a.mine()).code); await use(b);
  assert.deepEqual([user(a.id).invite_n, user(a.id).quota_bytes, user(b.id).quota_bytes], [10, 15e9, 6e9]);
  put("UPDATE users SET gift_gb = 100 WHERE id = ?", a.id); await settle(env, a.id, FREE);
  assert.deepEqual([user(a.id).quota_bytes, user(a.id).plan], [110e9, "100 GB"]);
  put("UPDATE users SET gift_gb = 0 WHERE id = ?", a.id); await settle(env, a.id, FREE);
  assert.deepEqual([user(a.id).quota_bytes, user(a.id).plan], [15e9, "free"]);
});

test("taking an invite back takes the space from both", async () => {
  const a = await person(), b = await person();
  await b.take((await a.mine()).code); await use(b);
  assert.deepEqual(await takeBack(env, b.id, FREE), { ok: true, counted: true });
  assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes, user(a.id).invite_n], [FREE, FREE, 0]);
  assert.equal((await takeBack(env, b.id, FREE)).status, 404);
  assert.equal(user(a.id).invite_n, 0);
});

test("an account that goes: the friend's leaves the number, the inviter's leaves the GB", async () => {
  const a = await person(), b = await person(), c = await person();
  await b.take((await a.mine()).code); await use(b); await c.take((await a.mine()).code);
  const gone = (p) => p.call("POST", "/account/delete", { confirm: `${p.id}@example.com` });
  assert.ok((await gone(b)).x.done);
  assert.deepEqual([user(a.id).invite_n, row("SELECT COUNT(*) AS n FROM invites WHERE friend_id = ?", b.id).n], [1, 0]);
  const code = (await a.mine()).code, data = await a.call("GET", "/my/data");
  assert.deepEqual([data.x.invites.code, data.x.invites.friends], [code, 1]);
  assert.ok((await gone(a)).x.done);
  assert.equal(row("SELECT COUNT(*) AS n FROM invites WHERE by_id = ?", a.id).n + row("SELECT COUNT(*) AS n FROM invite_codes WHERE user_id = ?", a.id).n, 0);
  assert.equal((await get(`/i/${code}`)).status, 404);
  assert.equal(await use(c), false);
  assert.equal(user(c.id).invite_wait, 0, "nothing is waiting anymore");
});

test("the daily job: open invites go after 60 days, the networks after 30", async () => {
  const a = await person(), b = await person();
  await b.take((await a.mine()).code);
  await invitesDaily(env, FREE, now() + 31 * DAY);
  assert.deepEqual([row("SELECT net FROM invites WHERE friend_id = ?", b.id).net, row("SELECT net FROM invite_codes WHERE user_id = ?", a.id).net], [null, null]);
  await invitesDaily(env, FREE, now() + 61 * DAY);
  assert.deepEqual([row("SELECT COUNT(*) AS n FROM invites WHERE friend_id = ?", b.id).n, user(b.id).invite_wait], [0, 0]);
});

test("the page says who invites, keeps names as text, and a wrong code gets a plain page", async () => {
  const a = await person();
  put("UPDATE profiles SET name = '<b>Ann</b>' WHERE user_id = ?", a.id);
  const r = await get(`/i/${(await a.mine()).code}`), h = await r.text();
  assert.equal(r.status, 200);
  assert.ok(h.includes("&lt;b&gt;Ann&lt;/b&gt; invites you") && !h.includes("<b>Ann"));
  assert.match(r.headers.get("content-security-policy"), /script-src 'self'/);
  assert.match(h, /<meta name="robots" content="noindex">/);
  assert.equal((await get("/i/zzzz2222")).status, 404);
  assert.equal((await get("/i/%27%3Cscript")).status, 404);
});

test("an account without a profile has a link too, and it gives away nothing about it", async () => {
  const a = await person({ age: 90, handle: false }), b = await person(), m = await a.mine();
  assert.match(m.url, /\/i\/[a-z2-9]{8}$/); assert.equal(m.me, undefined);
  for (const ua of ["Mozilla/5.0", "Mozilla/5.0 (compatible; Discordbot/2.0)"]) {
    const r = await get(`/i/${m.code}`, { headers: { "user-agent": ua } }), h = await r.text();
    assert.equal(r.status, 200);
    assert.ok(h.includes("A friend invites you</span>") && h.includes("<title>A friend invites you to Echo"));
    for (const x of [a.id, "example.com", "/u/", "null", "undefined"]) assert.ok(!h.includes(x), `${x} (${ua})`);
    assert.equal(h.includes("discord:component-embed"), ua.includes("Discordbot"));
  }
  assert.deepEqual([(await b.take(m.code)).x.by, (await b.mine()).mine.by], ["", ""]);
  await use(b);
  assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes, (await a.mine()).joined], [6e9, 6e9, 1]);
  // the menu on the site has the row, and once there is a profile the same link shows it
  assert.equal((await a.call("GET", "/account")).x.invites, true);
  put("INSERT INTO profiles (user_id, handle, name, created, updated) VALUES (?, 'late_one', 'Late One', 1, 1)", a.id);
  assert.ok((await (await get(`/i/${m.code}`)).text()).includes("Late One invites you"));
  assert.equal((await a.mine()).code, m.code);
  // paused: the link doesn't work for anybody, so the page says that instead of giving it
  put("INSERT INTO suspended (user_id, why, until, who, at) VALUES (?, 'spam', 0, 'admin', 1)", a.id);
  const p = await a.mine(); assert.equal(p.url, undefined); assert.match(p.paused, /paused for good: spam/);
  assert.equal((await get(`/i/${m.code}`)).status, 404);
  put("INSERT INTO users (id, email, created, plan, quota_bytes) VALUES ('pc1', 'pc1', 1, 'device', 1)");
  assert.equal((await inviteForApp(env, user("pc1"))).invites, false, "a PC that only shares links has no account to invite with");
});

test("Echo hears about invites, and about its one note only when it is due", async () => {
  const young = await person({ age: 2 }), old = await person({ age: 9 }), none = await person({ age: 9, handle: false });
  for (const p of [young, old, none]) clip(p.id);
  const app = async (p) => { const x = (await p.call("GET", "/app/community/me")).x; return [x.invites, !!x.invite_note]; };
  assert.deepEqual([await app(young), await app(old), await app(none)], [[true, false], [true, true], [true, true]], "an account of 5 days with a clip, also without a profile");
  assert.equal((await app(await person({ age: 9, handle: false })))[1], false, "nothing shared yet");
  put("INSERT INTO users (id, email, created, plan, quota_bytes) VALUES ('pc2', 'pc2', 1, 'device', 1)"); clip("pc2");
  assert.equal((await inviteForApp(env, user("pc2"))).invite_note, undefined, "a PC that only shares links has no account to invite with");
  await old.call("POST", "/invite/note", {});
  assert.deepEqual(await app(old), [true, false], "said once");
  const me = async (p) => (await p.call("GET", "/me")).x;
  assert.deepEqual([(await me(young)).invites, (await me(young)).invite_ask, (await me(none)).invites, (await me(none)).invite_note], [true, true, true, true]);
  await young.take((await old.mine()).code);
  assert.equal((await me(young)).invite_ask, undefined, "took one");
  assert.equal((await me(await person({ age: 15 }))).invite_ask, undefined);
});

test("the site and Echo get the friend badges as steps, and a profile shows only the highest", async () => {
  const a = await person({ age: 90 });
  put("UPDATE users SET invite_n = 10 WHERE id = ?", a.id);
  const m = await a.mine(), me = (await a.call("GET", "/me")).x.invite;
  assert.deepEqual(m.badges.map((b) => [b.name, b.n]), [["Crew builder", 3], ["Crew leader", 10], ["Crew legend", 25]]);
  assert.deepEqual([me.joined, me.badges], [10, m.badges]);
  assert.equal(new Set(m.badges.map((b) => b.icon)).size, 3, "each has its own drawing");
  assert.deepEqual((await earnedOf(env, a.id)).map((b) => b.id), ["crew_leader"]);
});

test("the switch off:invites stops new ones and leaves the space", async () => {
  const a = await person(), b = await person(), code = (await a.mine()).code;
  put("UPDATE users SET invite_n = 2 WHERE id = ?", a.id); await settle(env, a.id, FREE);
  env.FLAGS = "off:invites";
  try {
    assert.deepEqual(await a.mine(), { on: false });
    assert.equal((await b.take(code)).status, 503);
    assert.equal((await get(`/i/${code}`)).status, 404);
    await settle(env, a.id, FREE); assert.equal(user(a.id).quota_bytes, 7e9);
  } finally { delete env.FLAGS; }
});

test("the admin's page: who is on the way and what's missing, and the note has a switch of its own", async () => {
  const a = await person({ age: 90 }), b = await person(), c = await person();
  clip(a.id);
  assert.equal((await a.mine()).note, true, "an account older than 5 days with a clip hears of it");
  await b.take((await a.mine()).code); await day(b.id, 1); await c.take((await a.mine()).code); clip(c.id);
  const v = await inviteBoard(env), of = (p) => v.open.find((r) => r.friend === `${p.id}@example.com`);
  assert.deepEqual([of(b).days, of(b).clip, of(b).by_at, of(c).days, of(c).clip], [2, false, a.id, 1, true]);
  assert.ok(v.on && v.note && v.waiting >= 2 && of(b).ends > now() + 59 * DAY);
  await day(c.id, 1); await day(c.id, 2);
  // the page's visits come from the site's own counts: today, 10 days ago (30 days only) and 40 days ago (neither)
  await env.DB.prepare("CREATE TABLE IF NOT EXISTS stats (day TEXT NOT NULL, k TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, k))").run();
  const seen = (ago, k, n) => env.DB.prepare("INSERT OR REPLACE INTO stats (day, k, n) VALUES (date('now', ?), ?, ?)").bind(`-${ago} days`, k, n).run();
  await seen(0, "view:/invite", 5); await seen(10, "view:/invite", 3); await seen(40, "view:/invite", 9); await seen(0, "view:/i", 2); await seen(6, "click:invite", 1);
  const w = await inviteBoard(env);
  assert.deepEqual([w.page, w.opened, w.copied], [[5, 8], [2, 2], [1, 1]]); assert.ok(w.links >= 1);
  assert.ok(w.done.some((r) => r.friend === `${c.id}@example.com` && r.by_at === a.id));
  const own = (p) => { const r = w.tree.find((x) => x.who === `${p.id}@example.com`); return [r.by, r.n, r.gb, r.open]; };
  assert.deepEqual([own(a), own(b), own(c)], [[null, 1, 1, false], [`${a.id}@example.com`, 0, 0, true], [`${a.id}@example.com`, 0, 1, false]]);
  env.FLAGS = "off:invite_note";
  try { const m = await a.mine(); assert.deepEqual([m.on, m.note, (await inviteBoard(env)).note], [true, false, false]); } finally { delete env.FLAGS; }
  await a.call("POST", "/invite/note", {}); assert.equal((await a.mine()).note, false, "only once in a lifetime");
});

test("the space given in total still has what a deleted account got", async () => {
  const a = await person({ age: 90 }), b = await person(), c = await person();
  await b.take((await a.mine()).code); await use(b);
  await c.take((await b.mine()).code); await use(c);
  const was = await inviteBoard(env), sum = (v) => v.gb + v.gb_gone;
  const of = (v, p) => v.tree.find((r) => r.who === `${p.id}@example.com`);
  assert.deepEqual([of(was, b).by, of(was, b).gb, of(was, c).by], [`${a.id}@example.com`, 2, `${b.id}@example.com`], "a friend who brought a friend");
  assert.equal((await b.call("POST", "/account/delete", { confirm: `${b.id}@example.com` })).status, 200);
  const v = await inviteBoard(env);
  assert.deepEqual([sum(v), v.gb_gone - was.gb_gone], [sum(was), 2]);
  assert.deepEqual([of(v, b), of(v, c).by, of(v, a).n], [undefined, null, 1], "the ones around it stay, with their space");
});

test("an account from the time of 10 GB keeps them, with the extra on top and after a plan", async () => {
  const a = await person(), b = await person();
  put("UPDATE users SET created = ?, quota_bytes = 10e9 WHERE id = ?", Date.UTC(2026, 10, 20) / 1000, a.id);
  for (const q of PLAN_BACKFILL) db.exec(q);
  assert.deepEqual([user(a.id).free_gb, user(b.id).free_gb], [10, 0]);
  await b.take((await a.mine()).code); await use(b);
  assert.deepEqual([user(a.id).quota_bytes, user(b.id).quota_bytes], [11e9, 6e9]);
  put("UPDATE users SET gift_gb = 250 WHERE id = ?", a.id); await settle(env, a.id, FREE); assert.equal(user(a.id).quota_bytes, 251e9);
  put("UPDATE users SET gift_gb = 0 WHERE id = ?", a.id); await settle(env, a.id, FREE); assert.equal(user(a.id).quota_bytes, 11e9);
});

test("signed out, the invite page says what it is instead of sending people away, with the real numbers", async () => {
  const { readFileSync } = await import("node:fs"); const { EXTRA_EACH, EXTRA_MAX } = await import("../src/extra.js");
  const js = readFileSync(new URL("../site/invite.js", import.meta.url), "utf8"), out = js.slice(js.indexOf("if (!token) {"), js.indexOf("const api ="));
  assert.ok(out.includes(`You both get ${EXTRA_EACH} GB`) && out.includes(`up to ${EXTRA_MAX} GB`) && out.includes("/signin?next=%2Finvite"));
  assert.ok(!/signin\(\)/.test(out));
});

test("an account deleted while its invite page loads leaves no code behind", async () => {
  const { mine } = await import("../src/invites.js");
  const a = await person(), was = user(a.id);
  assert.ok((await a.call("POST", "/account/delete", { confirm: `${a.id}@example.com` })).x.done);
  assert.equal((await mine(env, was, "10.9.9.9", "https://echoclip.link", FREE)).url, undefined);
  assert.equal(row("SELECT COUNT(*) AS n FROM invite_codes WHERE user_id = ?", a.id).n, 0);
});
