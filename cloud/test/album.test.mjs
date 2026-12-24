// An album: one link for the clips of a whole evening (src/album.js, src/albumpage.js).
import { test } from "node:test";
import assert from "node:assert/strict";
import { testSite, signIn } from "./testsite.mjs";
import { ALBUM_DROPS, albumClips, albumRow } from "../src/album.js";

const { get, db, env } = await testSite();
const T = Math.floor(Date.now() / 1000);
for (const [id, o] of [["amy", {}], ["ben", {}], ["cat", {}], ["dan", { polar_sub: "s1", paid_sub: "s1", paid_gb: 250, plan: "250 GB" }]])
  db.prepare("INSERT INTO users (id, email, created, quota_bytes, plan, polar_sub, paid_sub, paid_gb) VALUES (?, ?, 1, 5000000000, ?, ?, ?, ?)").run(id, `${id}@example.com`, o.plan || "free", o.polar_sub || null, o.paid_sub || null, o.paid_gb || 0);
db.prepare("INSERT INTO profiles (user_id, handle, name, created, updated) VALUES ('amy', 'amy', 'Amy <b>', 1, 1), ('ben', 'ben_b', 'Ben', 1, 1)").run();
let n = 0;
const link = (user, o = {}) => { const id = o.id || `clip${String(++n).padStart(6, "0")}`; db.prepare("INSERT INTO shares (id, user_id, key, title, created, expires, hidden, gate, kind, game) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'Rust')")
  .run(id, user, `u/${user}/Echo/2026/12/23/Rust/${id}.mp4`, o.title || id, T - n, o.expires || 0, o.hidden || 0, o.gate || null, o.kind || "video"); return id; };
const H = {}; for (const u of ["amy", "ben", "cat", "dan"]) H[u] = await signIn(db, u);
const call = async (who, method, path, b) => { const r = await get(path, { method, headers: H[who], body: b ? JSON.stringify(b) : undefined }); return { status: r.status, cookie: r.headers.get("set-cookie"), ...(await r.json()) }; };
const make = async (who, clips = []) => (await call(who, "POST", "/my/album/new", { clips })).id;
const page = async (id, headers) => { const r = await get(`/a/${id}`, { headers }); return { status: r.status, text: await r.text(), h: r.headers }; };
const on = (id) => db.prepare("SELECT share_id FROM album_clips WHERE album = ? ORDER BY at, share_id").all(id).map((r) => r.share_id);

test("friends put their own clips on one page, and only their own", async () => {
  const a1 = link("amy", { title: "Amy ace" }), b1 = link("ben", { title: "Ben <i>clutch" }), c1 = link("cat");
  const id = await make("amy", [a1, b1]);
  assert.match(id, /^[a-z0-9]{10}$/);
  assert.deepEqual(on(id), [a1], "somebody else's link is left out");
  assert.deepEqual(await call("ben", "POST", "/my/album/add", { id, clips: [b1, a1, "nothere123"] }), { status: 200, cookie: null, ok: true, added: 1, left_out: 2, full: false });
  assert.equal((await call("cat", "POST", "/my/album/add", { id, clips: [c1] })).added, 1, "no profile needed");
  const p = await page(id);
  assert.ok(p.text.includes("3 clips from 3 people") && p.text.includes("Amy ace") && p.text.includes("Ben &lt;i&gt;clutch") && p.text.includes("Amy &lt;b&gt;"));
  assert.ok(!p.text.includes("<i>clutch") && !p.text.includes("/u/null") && p.text.includes('content="noindex"') && p.h.get("x-robots-tag") === "noindex");
  assert.equal((await get(`/a/${id}`, { method: "HEAD" })).status, 200);
  assert.equal((await get("/my/album?id=" + id)).status, 401);
  assert.equal((await get("/a/zzzzzzzzzz")).status, 404);
});

test("a clip is on it for as long as its link works for everybody", async () => {
  const good = link("amy"), gone = link("amy"), id = await make("amy", [good, gone, link("amy", { gate: "x" }), link("amy", { hidden: 1 }), link("amy", { expires: T - 5 }), link("amy", { kind: "image" })]);
  const seen = async () => (await albumClips(env, id)).map((c) => c.id);
  assert.deepEqual(await seen(), [good, gone]);
  db.prepare("UPDATE shares SET gate = 'pw' WHERE id = ?").run(gone);
  assert.deepEqual(await seen(), [good], "a password on the link");
  db.prepare("DELETE FROM shares WHERE id = ?").run(good);
  assert.deepEqual(await seen(), []);
  assert.ok((await page(id)).text.includes("Nobody has added a clip yet"));
});

test("who may do what", async () => {
  const a1 = link("amy"), b1 = link("ben"), b2 = link("ben"), id = await make("amy", [a1]);
  await call("ben", "POST", "/my/album/add", { id, clips: [b1, b2] });
  assert.equal((await call("cat", "POST", "/my/album/out", { id, clip: b1 })).status, 404);
  assert.equal((await call("ben", "POST", "/my/album/out", { id, clip: a1 })).status, 404);
  assert.equal((await call("ben", "POST", "/my/album/out", { id, clip: b1 })).ok, true, "their own");
  assert.equal((await call("amy", "POST", "/my/album/out", { id, clip: b2 })).ok, true, "the one who made it: any");
  for (const [m, b] of [["set", { open: false }], ["end", {}]]) assert.equal((await call("ben", "POST", "/my/album/" + m, { id, ...b })).status, 404, m);
  await call("amy", "POST", "/my/album/set", { id, open: false });
  assert.equal((await call("ben", "POST", "/my/album/add", { id, clips: [b1] })).status, 403);
  assert.equal((await call("amy", "POST", "/my/album/add", { id, clips: [link("amy")] })).added, 1);
  await call("amy", "POST", "/my/album/set", { id, open: true });
  db.prepare("INSERT INTO blocks (user_id, blocked, at) VALUES ('amy', 'ben', 1)").run();
  assert.equal((await call("ben", "POST", "/my/album/add", { id, clips: [b1] })).error, "You can't add clips here");
  assert.equal((await call("ben", "GET", "/my/album?id=" + id)).links.length, 0);
  db.exec("DELETE FROM blocks");
  db.prepare("INSERT INTO suspended (user_id, until, why, who, at) VALUES ('ben', 0, 'x', 'admin', 1)").run();
  for (const [m, b] of [["add", { id, clips: [b1] }], ["new", { clips: [] }]]) assert.equal((await call("ben", "POST", "/my/album/" + m, b)).status, 403, m);
  db.exec("DELETE FROM suspended");
  assert.equal((await call("amy", "POST", "/my/album/end", { id })).ok, true);
  assert.equal(on(id).length + ((await albumRow(env, id)) ? 1 : 0), 0);
});

test("a name, a password and a picture are Echo Premium; an open album isn't", async () => {
  const mine = link("amy"), id = await make("amy", [mine]);
  for (const b of [{ name: "Friday" }, { password: "hunter22" }, { head: mine }]) assert.equal((await call("amy", "POST", "/my/album/set", { id, ...b })).status, 402);
  const d1 = link("dan"), did = await make("dan", [d1]);
  assert.equal((await call("dan", "POST", "/my/album/set", { id: did, name: "x".repeat(61) })).status, 400);
  assert.equal((await call("dan", "POST", "/my/album/set", { id: did, head: mine })).status, 404, "a clip that's on it");
  const r = await call("dan", "POST", "/my/album/set", { id: did, name: "  Friday <night> ", head: d1, password: "hunter22" });
  assert.ok(r.ok && /^ea_[a-z0-9]{10}=[0-9a-f]{64}; Path=\/a; /.test(r.cookie), "whoever sets it is in");
  assert.ok(!JSON.stringify(r).includes("\"cookie\":{"));
  const shut = await page(did);
  assert.ok(shut.text.includes("A private album") && !shut.text.includes("Friday") && !shut.text.includes(d1), "nothing about it before the password");
  assert.ok((await page(did, { cookie: r.cookie.split(";")[0] })).text.includes("Friday &lt;night&gt;"));
  const door = async (pw) => { const f = new FormData(); f.set("pw", pw); const x = await get(`/a/${did}/open`, { method: "POST", body: f, headers: { "cf-connecting-ip": "10.0.0.9" } }); return [x.status, x.headers.get("location"), x.headers.get("set-cookie")]; };
  assert.deepEqual(await door("wrong"), [303, `/a/${did}?no=wrong`, null]);
  const [, , c] = await door("hunter22");
  assert.equal((await page(did, { cookie: c.split(";")[0] })).status, 200);
  for (let i = 0; i < 12; i++) await door("wrong");
  assert.equal((await door("hunter22"))[1], `/a/${did}?no=slow`);
  // a new password shuts out who knew the old one, and it can go without a plan
  await call("dan", "POST", "/my/album/set", { id: did, password: "another1" });
  assert.ok((await page(did, { cookie: c.split(";")[0] })).text.includes("A private album"));
  db.exec("UPDATE users SET polar_sub = NULL WHERE id = 'dan'");
  assert.equal((await call("dan", "POST", "/my/album/set", { id: did, password: "" })).ok, true);
  assert.ok((await page(did)).text.includes("Friday &lt;night&gt;"), "the name stays");
  assert.equal((await call("dan", "POST", "/my/album/set", { id: did, name: "Other" })).status, 402);
  db.exec("UPDATE users SET polar_sub = 's1' WHERE id = 'dan'");
});

test("limits: 50 of one person, 200 on an album, 50 albums", async () => {
  const id = await make("amy"), l = Array.from({ length: 60 }, () => link("ben"));
  assert.equal((await call("ben", "POST", "/my/album/add", { id, clips: l })).added, 50);
  assert.equal((await call("ben", "POST", "/my/album/add", { id, clips: l.slice(55) })).status, 400);
  // links that ended make room again
  db.prepare(`DELETE FROM shares WHERE id IN (${l.slice(0, 5).map(() => "?").join(",")})`).run(...l.slice(0, 5));
  assert.equal((await call("ben", "POST", "/my/album/add", { id, clips: l.slice(55) })).added, 5);
  const add = db.prepare("INSERT INTO album_clips (album, share_id, user_id, at) VALUES (?, ?, 'x', 1)"), left = db.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES (?, 'x', 'u/x/Echo/a.mp4', 1, 0)");
  for (let i = 0; i < 150; i++) { left.run("full" + i + "aa"); add.run(id, "full" + i + "aa"); }
  assert.equal((await call("amy", "POST", "/my/album/add", { id, clips: [link("amy")] })).status, 400);
  db.exec("DELETE FROM albums WHERE user_id = 'cat'");
  for (let i = 0; i < 50; i++) db.prepare("INSERT INTO albums (id, user_id, created) VALUES (?, 'cat', 1)").run("many" + String(i).padStart(6, "0"));
  assert.equal((await call("cat", "POST", "/my/album/new", {})).status, 400);
  assert.equal((await call("cat", "GET", "/my/albums")).albums.length, 50);
});

test("reported, taken down, brought back", async () => {
  const c = link("ben"), id = await make("ben", [c]), f = new FormData();
  const form = await (await get(`/report?a=${id}`)).text();
  assert.ok(form.includes("Report this album") && form.includes(`value="${id}"`));
  f.set("kind", "a"); f.set("target", id); f.set("reason", "hate");
  assert.equal((await get("/report", { method: "POST", body: f })).status, 200);
  db.prepare("INSERT INTO mods (user_id, email, added, level) VALUES ('cat', 'cat@example.com', 1, 'helper')").run();
  const o = (await call("cat", "GET", "/mod/me")).open.find((x) => x.kind === "a");
  assert.deepEqual([o.target, o.exists, o.n, o.holds, o.by, o.clips], [id, true, 1, 1, "ben_b", [c]]);
  assert.equal((await call("cat", "POST", "/mod/hidea", { id })).status, 400, "a reason is needed");
  assert.equal((await call("cat", "POST", "/mod/hidea", { id, why: "x" })).ok, true);
  assert.equal((await page(id)).status, 404);
  assert.equal((await call("ben", "POST", "/my/album/add", { id, clips: [c] })).status, 404);
  assert.equal((await call("ben", "GET", "/my/albums")).albums.find((x) => x.id === id).hidden, true);
  assert.equal(db.prepare("SELECT status FROM reports WHERE target = ?").get(id).status, "done");
  assert.equal((await call("cat", "POST", "/mod/showa", { id })).ok, true);
  assert.equal((await page(id)).status, 200);
  db.exec("DELETE FROM mods");
});

test("an account that goes takes its albums and its clips on others along", async () => {
  const a = await make("amy", [link("amy")]), b = await make("ben", [link("ben")]);
  await call("ben", "POST", "/my/album/add", { id: a, clips: [link("ben")] });
  assert.ok(JSON.parse(await (await get("/my/data", { headers: H.ben })).text()).albums.some((x) => x.id === b));
  for (const q of ALBUM_DROPS) await env.DB.prepare(q).bind("ben").run();
  assert.equal(on(b).length, 0);
  assert.equal(on(a).length, 1);
  assert.equal(await albumRow(env, b), null);
});
