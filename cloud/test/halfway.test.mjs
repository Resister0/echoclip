// An error in the middle of something leaves it as it was, or done: a like with its number, a sign-in with its code, a
// comment that is there. And the numbers under a clip are the ones a visitor can count.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { shaky, signIn, testSite } from "./testsite.mjs";
import { liftOld } from "../src/mod.js";
import { recountBy } from "../src/social.js";
import { addColumns } from "../src/schema.js";
import { writeProfile } from "../src/profilewrite.js";

const { get, env, db } = await testSite();
env.DB = shaky(env.DB);
const now = Math.floor(Date.now() / 1000), sha = (s) => createHash("sha256").update(s).digest("hex");
db.exec("UPDATE users SET age_at = 1");
const plain = await signIn(db, "u2"), mira = await signIn(db, "u3"), jurgen = await signIn(db, "u5");
const post = (path, who, body = {}) => get(path, { method: "POST", headers: who, body: JSON.stringify(body) });
const one = (sql, ...v) => db.prepare(sql).get(...v);
const quiet = async (work) => { const log = console.log, said = []; console.log = (...a) => said.push(a.join(" ")); try { return [await work(), said]; } finally { console.log = log; } };
beforeEach(() => env.DB.calm());

test("a sign-in check that failed is an error and not 'signed out'", async () => {
  env.DB.shake(/FROM sessions/);
  for (const [p, o] of [["/s/every001/talk", {}], ["/u/everything/wall", {}], ["/account", {}], ["/s/every001/like", { method: "POST", body: "{}" }]]) {
    const [r] = await quiet(() => get(p, { ...o, headers: plain }));
    assert.equal(r.status, 500, p);
  }
  env.DB.calm();
  assert.equal((await get("/account", { headers: { authorization: "Bearer nobody" } })).status, 401);
  assert.equal((await get("/s/every001/talk")).status, 200, "without a token nobody has to be signed in");
});

test("the session is touched once an hour, and a touch that fails stops nothing", async () => {
  const touched = () => env.DB.asked.filter((q) => /UPDATE sessions/.test(q)).length;
  await get("/account", { headers: plain });
  assert.equal(touched(), 0);
  db.prepare("UPDATE sessions SET last_seen = ? WHERE user_id = 'u2'").run(now - 4000);
  env.DB.shake(/UPDATE sessions/);
  const [r] = await quiet(() => get("/account", { headers: plain }));
  assert.equal(r.status, 200);
  env.DB.calm();
  await get("/account", { headers: plain });
  assert.equal(touched(), 1);
  assert.ok(one("SELECT last_seen FROM sessions WHERE user_id = 'u2'").last_seen >= now);
});

test("a sign-in that fails on the way leaves the code good for the next try", async () => {
  db.prepare("INSERT INTO codes (email, code_hash, expires, sent) VALUES ('u5@example.com', ?, ?, 1)").run(sha("u5@example.com:123456"), now + 600);
  const go = () => post("/auth/verify", { "content-type": "application/json" }, { email: "u5@example.com", code: "123456" });
  env.DB.shake(/INSERT INTO sessions/);
  assert.equal((await quiet(go))[0].status, 500);
  env.DB.calm(); env.DB.shake(/FROM swaps/);   // the space used isn't worth losing a token for
  const [r] = await quiet(go), x = await r.json();
  assert.equal(r.status, 200);
  assert.match(x.token, /^[0-9a-f]{64}$/);
  env.DB.calm();
  assert.match((await (await go()).json()).error, /expired/, "and then it's used up");
});

test("a like and the clip's number happen together", async () => {
  const like = (on) => post("/s/every002/like", plain, { on }), n = () => one("SELECT COUNT(*) AS n FROM likes WHERE share_id = 'every002'").n;
  env.DB.shake(/UPDATE shares SET likes/);
  assert.equal((await quiet(() => like(true)))[0].status, 500);
  assert.equal(n(), 0);
  env.DB.calm();
  assert.deepEqual(await (await like(true)).json(), { ok: true, liked: true, likes: 1 });
  assert.deepEqual(await (await like(true)).json(), { ok: true, liked: true, likes: 1 });
  assert.deepEqual(await (await like(false)).json(), { ok: true, liked: false, likes: 0 });
});

test("a comment that was written is answered as written, also when its number can't be counted", async () => {
  env.DB.shake(/UPDATE shares SET comments/);
  const [r, said] = await quiet(() => post("/s/every003/comment", plain, { text: "What a save" }));
  assert.equal(r.status, 200);
  assert.equal(one("SELECT COUNT(*) AS n FROM comments WHERE share_id = 'every003'").n, 1);
  assert.equal(said.filter((s) => /comments without the clip's number/.test(s)).length, 1);
});

test("somebody the owner blocked can't like comments there either", async () => {
  const c = Number(db.prepare("INSERT INTO comments (share_id, user_id, text, at) VALUES ('every004', 'u3', 'mine', ?)").run(now).lastInsertRowid);
  db.exec(`INSERT INTO blocks (user_id, blocked, at) VALUES ('u3', 'u5', 1); INSERT INTO comment_likes (comment_id, user_id, at) VALUES (${c}, 'u5', 1)`);
  assert.equal((await post(`/c/${c}/like`, jurgen, { on: true })).status, 403);
  assert.equal((await post(`/c/${c}/like`, plain, { on: true })).status, 200);
  assert.equal((await post(`/c/${c}/like`, jurgen, { on: false })).status, 200, "taking one back always works");
  assert.equal(one("SELECT likes FROM comments WHERE id = ?", c).likes, 1);
  db.exec("DELETE FROM blocks");
});

test("posting a clip saves everything or nothing", async () => {
  db.exec("UPDATE shares SET public = 0, talk = 1, title = 'Old' WHERE id = 'plain002'; UPDATE users SET age_at = 0 WHERE id = 'u2'");
  const b = { id: "plain002", public: true, talk: false, title: "New" }, row = () => ({ ...one("SELECT public, talk, title FROM shares WHERE id = 'plain002'") });
  assert.equal((await (await post("/my/public", plain, b)).json()).need, "age");
  assert.deepEqual(row(), { public: 0, talk: 1, title: "Old" }, "refused: comments stay on too");
  db.exec("UPDATE users SET age_at = 1");
  env.DB.shake(/UPDATE shares SET title/);
  assert.equal((await quiet(() => post("/my/public", plain, b)))[0].status, 500);
  assert.deepEqual(row(), { public: 0, talk: 1, title: "Old" });
  env.DB.calm();
  const r = await (await post("/my/public", plain, b)).json();
  assert.deepEqual([r.public, r.talk, r.title], [true, false, "New"]);
});

test("an @name somebody took in that moment is an answer, not an error; two first saves at once are one profile", async () => {
  const p = (handle) => ({ handle, name: "N", bio: "", color: "#7c5cff" });
  assert.equal(await writeProfile(env, "u1", { handle: "empty" }, p("plain"), now), false);
  assert.equal(one("SELECT handle FROM profiles WHERE user_id = 'u1'").handle, "empty");
  db.prepare("INSERT INTO reports (kind, target, reason, created, h) VALUES ('u', 'empty', 'x', 1, 'h')").run();
  assert.equal(await writeProfile(env, "u1", { handle: "empty" }, p("fuller"), now), true);
  assert.equal(one("SELECT target FROM reports WHERE kind = 'u' AND reason = 'x'").target, "fuller");
  db.exec("INSERT INTO users (id, email, created, quota_bytes) VALUES ('u9', 'u9@example.com', 1, 0)");
  assert.deepEqual(await Promise.all([writeProfile(env, "u9", null, p("ninth"), now), writeProfile(env, "u9", null, p("ninth"), now)]), [true, true]);
  assert.equal(one("SELECT COUNT(*) AS n FROM profiles WHERE user_id = 'u9'").n, 1);
  env.DB.shake(/INSERT INTO profiles/);
  await assert.rejects(writeProfile(env, "u1", { handle: "fuller" }, p("fuller"), now), /something else/);
});

test("two copies of the server that add the same column at once both finish", async () => {
  db.exec("CREATE TABLE two (a TEXT)");
  const all = env.DB.prepare;
  const late = { DB: { prepare: (q) => (/PRAGMA/.test(q) ? { all: async () => ({ results: [{ name: "a" }] }) } : all(q)) } };
  await addColumns(env, "two", [["a", "TEXT"], ["b", "TEXT"]]);
  await addColumns(late, "two", [["b", "TEXT"], ["c", "INTEGER NOT NULL DEFAULT 0"]]);
  assert.deepEqual(db.prepare("SELECT name FROM pragma_table_info('two')").all().map((x) => x.name), ["a", "b", "c"]);
  await assert.rejects(addColumns(env, "two", [["d", "TEXT )"]]));
});

test("the two indexes on share links are there after every setup", () => {
  const src = db.prepare("SELECT sql FROM sqlite_master WHERE type = 'index' AND tbl_name = 'shares' AND sql IS NOT NULL").all().map((x) => x.sql).join("\n");
  assert.match(src, /slug/);
  assert.match(src, /public/);
});

test("the number of comments leaves out people whose suspension hides them, and gets them back", async () => {
  db.exec("DELETE FROM comments WHERE share_id IN ('every006', 'every007')");
  for (const [s, u] of [["every006", "u2"], ["every006", "u5"], ["every007", "u2"]]) db.prepare("INSERT INTO comments (share_id, user_id, text, at) VALUES (?, ?, 'hi', ?)").run(s, u, now);
  const n = () => ["every006", "every007"].map((id) => one("SELECT comments AS n FROM shares WHERE id = ?", id).n);
  await recountBy(env, "u2");
  assert.deepEqual(n(), [2, 1]);
  db.prepare("INSERT INTO suspended (user_id, until, why, hide, who, at) VALUES ('u2', ?, 'x', 1, 'admin', 1)").run(now + 600);
  await recountBy(env, "u2");
  assert.deepEqual(n(), [1, 0]);
  db.prepare("UPDATE suspended SET until = ? WHERE user_id = 'u2'").run(now - 10);
  await liftOld(env);   // ran out: the daily run ends it
  assert.deepEqual(n(), [2, 1]);
  await post("/block", mira, { handle: "plain" });
  assert.deepEqual(n(), [1, 0], "blocked by the clips' owner");
  await post("/block", mira, { handle: "plain", on: false });
  assert.deepEqual(n(), [2, 1]);
});

test("a deleted profile leaves no numbers behind: likes, comments, likes on comments", async () => {
  const c = Number(db.prepare("INSERT INTO comments (share_id, user_id, text, at) VALUES ('every006', 'u3', 'thanks', ?)").run(now).lastInsertRowid);
  const mine = one("SELECT id FROM comments WHERE share_id = 'every006' AND user_id = 'u2'").id;
  db.prepare("INSERT INTO comments (share_id, user_id, parent, text, at) VALUES ('every006', 'u3', ?, 'an answer to it', ?)").run(mine, now);
  await post("/s/every006/like", plain, { on: true });
  await post("/s/every006/like", jurgen, { on: true });
  await post(`/c/${c}/like`, plain, { on: true });
  await post(`/c/${c}/like`, jurgen, { on: true });
  const { dropSocial } = await import("../src/social.js");
  await dropSocial(env, "u2");
  const s = one("SELECT likes, comments FROM shares WHERE id = 'every006'");
  assert.deepEqual({ ...s }, { likes: 1, comments: one("SELECT COUNT(*) AS n FROM comments WHERE share_id = 'every006'").n });
  assert.equal(s.comments, 2, "jurgen's and the owner's");
  assert.equal(one("SELECT likes FROM comments WHERE id = ?", c).likes, 1);
});

test("the setup goes on when the visitor who started it leaves", async () => {
  const { default: worker } = await import("../src/index.js");
  const held = [];
  await worker.fetch(new Request("https://echoclip.link/s/every001/talk"), env, { waitUntil: (p) => held.push(p) });
  assert.ok(held.length >= 1);
  assert.equal((await worker.fetch(new Request("https://echoclip.link/s/every001/talk"), env, {})).status, 200, "a caller without waitUntil works too");
});
