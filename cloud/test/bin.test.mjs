// Deleted clips come back for 14 days (src/bin.js): a file store in memory, so every way a call can break off can be tried.
import { test } from "node:test";
import assert from "node:assert/strict";
import { testSite, signIn } from "./testsite.mjs";
import { counting } from "../src/nightly.js";
import { BIN_DAYS, binDaily, isBinned, toBin } from "../src/bin.js";

const { get, db, env } = await testSite();
const now = () => Math.floor(Date.now() / 1000), DAY = 86400, GB = 1e9;
const files = new Map();   // key -> { size, uploaded, customMetadata }
const file = (k, size, o = {}) => files.set(k, { key: k, size, uploaded: new Date(), customMetadata: {}, ...o });
Object.assign(env.BUCKET, {
  head: async (k) => files.get(k) || null,
  delete: async (k) => { for (const x of [].concat(k)) files.delete(x); },
  list: async ({ prefix }) => ({ objects: [...files.values()].filter((f) => f.key.startsWith(prefix)), truncated: false }),
});
// Cloudflare's keys and R2's copy
Object.assign(env, { ACCOUNT_ID: "acc", BUCKET_NAME: "clips", CF_API_TOKEN: "t", PARENT_ACCESS_KEY_ID: "p" });
let broken = false, copies = 0, half = false;
const realFetch = globalThis.fetch;
globalThis.fetch = async (u, o = {}) => {
  const url = new URL(String(u));
  if (url.pathname.endsWith("/temp-access-credentials")) return Response.json({ success: true, result: { accessKeyId: "a", secretAccessKey: "b", sessionToken: "c" } });
  if (!url.host.startsWith("acc.r2.")) return realFetch(u, o);
  if (broken) return new Response("<Error/>", { status: 500 });
  const from = decodeURIComponent(o.headers["x-amz-copy-source"]).slice("/clips/".length), to = decodeURIComponent(url.pathname).slice("/clips/".length), f = files.get(from);
  copies++;
  file(to, half ? f.size - 1 : f.size, { customMetadata: Object.fromEntries(Object.entries(o.headers).filter(([k]) => k.startsWith("x-amz-meta-")).map(([k, v]) => [k.slice(11), v])) });
  return new Response("<CopyObjectResult/>");
};
db.prepare("INSERT INTO users (id, email, created, quota_bytes) VALUES ('b1', 'b1@example.com', 1, 5000000000), ('b2', 'b2@example.com', 1, 5000000000)").run();
const h1 = await signIn(db, "b1"), h2 = await signIn(db, "b2");
const call = async (h, method, path, b) => { const r = await get(path, { method, headers: h, body: b ? JSON.stringify(b) : undefined }); return { status: r.status, ...(await r.json()) }; };
const K = (n) => `u/b1/Echo/2026/12/01/Counter-Strike 2/${n}.mp4`, P = (n) => K(n).slice(5), binned = () => [...files.keys()].filter((k) => k.includes("/.bin/"));
const rows = () => db.prepare("SELECT * FROM bin ORDER BY at, id").all();
const clean = () => { files.clear(); db.exec("DELETE FROM bin; DELETE FROM objects; DELETE FROM shares; DELETE FROM uploads; DELETE FROM swaps; DELETE FROM limits; UPDATE users SET used_at = 0, used_bytes = 0, quota_bytes = 5000000000"); broken = half = false; };
const lib = { dropClipThumbs: async () => { }, moveClipThumb: async () => { }, usage: async (_e, u) => [...files.values()].filter((f) => f.key.startsWith(`u/${u.id}/`) && !f.key.includes("/.bin/")).reduce((n, f) => n + f.size, 0) };
/// every file in the bin has its row and every row its file
const inStep = () => assert.deepEqual(binned().map((k) => k.split("/").pop().replace(".mp4", "")).sort(), rows().map((r) => r.id).sort());

test("a deleted clip is off the list and out of the space at once, and comes back as it was", async () => {
  clean();
  file(K("a"), GB, { uploaded: new Date(1700000000e3) });
  db.prepare("INSERT INTO objects (key, user_id, hash, fmt) VALUES (?, 'b1', 'h1', 'small')").run(K("a"));
  db.prepare("INSERT INTO shares (id, user_id, key, created) VALUES ('sh1', 'b1', ?, 1)").run(K("a"));
  const d = await call(h1, "POST", "/delete", { paths: [P("a")] });
  assert.deepEqual([d.ok, d.deleted, d.kept], [true, 1, 1]);
  assert.ok(!files.has(K("a")) && binned().length === 1);
  assert.equal(db.prepare("SELECT COUNT(*) AS n FROM shares").get().n + db.prepare("SELECT COUNT(*) AS n FROM objects").get().n, 0, "its links end, and the same clip can be uploaded again");
  assert.equal((await call(h1, "GET", "/me?fresh=1")).used, 0);
  const l = await call(h1, "GET", "/bin");
  assert.deepEqual([l.days, l.clips.length, l.clips[0].name, l.clips[0].game, l.clips[0].until - l.clips[0].at], [14, 1, "a", "Counter-Strike 2", 14 * DAY]);
  inStep();
  // somebody else can't see, restore or empty it
  assert.equal((await call(h2, "GET", "/bin")).clips.length, 0);
  assert.equal((await call(h2, "POST", "/bin/restore", { ids: [l.clips[0].id] })).status, 404);
  assert.equal((await call(h2, "POST", "/bin/empty", { ids: [l.clips[0].id] })).deleted, 0);
  assert.equal((await call(h1, "POST", "/bin/restore", { ids: [l.clips[0].id] })).restored.length, 1);
  const o = db.prepare("SELECT * FROM objects").get();
  assert.deepEqual([o.key, o.hash, o.fmt, files.get(K("a")).size, files.get(K("a")).customMetadata.mtime, binned().length, rows().length], [K("a"), "h1", "small", GB, "1700000000", 0, 0]);
});

test("a clip with its name there again stays, the old one comes back beside it", async () => {
  clean();
  file(K("a"), 10); await call(h1, "POST", "/delete", { paths: [P("a")] });
  file(K("a"), 20);
  await call(h1, "POST", "/bin/restore", { ids: [rows()[0].id] });
  assert.deepEqual([files.get(K("a")).size, files.get(K("a (restored)")).size], [20, 10]);
});

test("the bin only has the room nobody needs: the oldest go for an upload, and after a delete", async () => {
  clean();
  for (const [n, s] of [["a", 2], ["b", 2], ["c", 1]]) file(K(n), s * GB);
  await call(h1, "POST", "/delete", { paths: [P("a")] });
  db.prepare("UPDATE bin SET at = at - 100").run();
  await call(h1, "POST", "/delete", { paths: [P("b")] });
  assert.equal(rows().length, 2, "1 GB there, 4 in the bin: 5 of 5");
  const up = await call(h1, "POST", "/upload", { path: P("new"), size: GB });
  assert.ok(up.url, JSON.stringify(up));
  assert.deepEqual(rows().map((r) => r.key), [K("b")], "the older one went");
  inStep();
  // an account over its plan keeps nothing in the bin
  clean(); file(K("big"), 6 * GB); file(K("x"), GB);
  await call(h1, "POST", "/delete", { paths: [P("x")] });
  assert.equal(rows().length + binned().length, 0);
});

test("a copy that fails or comes out short: the clip is deleted as before and nothing is left over", async () => {
  for (const how of ["broken", "half"]) {
    clean(); if (how === "broken") broken = true; else half = true;
    file(K("a"), 100);
    const d = await call(h1, "POST", "/delete", { paths: [P("a")] });
    assert.deepEqual([d.ok, d.deleted, d.kept, files.size, rows().length], [true, 1, 0, 0, 0], how);
  }
});

test("what isn't a clip of its own is gone at once, and everything with now", async () => {
  clean();
  const paths = ["Echo/.shared/s.mp4", "Echo/.swap/o.mp4", "Lasso/2026/12/p.png", P("only"), P("huge")];
  for (const p of paths) file(`u/b1/${p}`, p === P("huge") ? 5.1e9 : 10);
  db.prepare("INSERT INTO objects (key, user_id, share_only) VALUES (?, 'b1', 1)").run(K("only"));
  assert.equal((await call(h1, "POST", "/delete", { paths })).kept, 0);
  file(K("a"), 10);
  assert.equal((await call(h1, "POST", "/delete", { paths: [P("a")], now: true })).kept, 0);
  assert.equal(files.size + rows().length, 0);
});

test("the daily job: 14 days, calls that broke off, files without a row, a smaller plan", async () => {
  clean();
  for (const n of ["old", "new", "half", "done"]) file(K(n), GB);
  await call(h1, "POST", "/delete", { paths: [P("old"), P("new")] });
  db.prepare("UPDATE bin SET at = ? WHERE key = ?").run(now() - BIN_DAYS * DAY - 5, K("old"));
  // broken off before the original went, and after it
  const put = (id, key, size = GB) => { db.prepare("INSERT INTO bin (id, user_id, key, size, at, ready) VALUES (?, 'b1', ?, ?, ?, 0)").run(id, key, size, now() - 7200); file(`u/b1/Echo/.bin/${id}.mp4`, size); };
  put("h", K("half")); put("d", K("done")); files.delete(K("done"));
  db.prepare("INSERT INTO bin (id, user_id, key, size, at, ready) VALUES ('nofile', 'b1', 'u/b1/Echo/n.mp4', 1, ?, 0)").run(now() - 7200);
  file("u/b1/Echo/.bin/nobody.mp4", 1, { uploaded: new Date(Date.now() - 2 * DAY * 1e3) });
  file("u/b1/Echo/.bin/justnow.mp4", 1);
  const st = await binDaily(env, lib);
  assert.deepEqual([st.old, st.back, st.done, st.stray, st.cut], [1, 1, 1, 1, 0]);
  assert.ok(files.has(K("half")) && !files.has(K("old")));
  assert.deepEqual(rows().map((r) => [r.key, r.ready]).sort(), [[K("done"), 1], [K("new"), 1]]);
  files.delete("u/b1/Echo/.bin/justnow.mp4"); inStep();
  db.prepare("UPDATE users SET quota_bytes = 1000000000 WHERE id = 'b1'").run();
  assert.equal((await binDaily(env, lib)).cut, 2);
  assert.equal(binned().length + rows().length, 0);
});

test("only the server puts files into the bin, and a folder that only looks like it counts as space", async () => {
  clean();
  const bad = async (path, b) => assert.equal((await call(h1, "POST", path, b)).error, "Bad clip path", path);
  await bad("/upload", { path: "Echo/.bin/free.mp4", size: GB });
  file(K("a"), GB); file("u/b1/x/Echo/.bin/b.mp4", GB);
  await bad("/move", { from: P("a"), to: "Echo/.bin/free.mp4" });
  await call(h1, "POST", "/delete", { paths: [P("a")] });
  const own = (await call(h1, "GET", "/bin")).clips[0].path;
  await bad("/move", { from: own, to: P("back") });
  await bad("/share", { path: own });
  await bad("/delete", { paths: [own] });
  assert.equal(await lib.usage(env, { id: "b1" }), 0, "the test's own count leaves every .bin out");
  assert.ok(!isBinned("u/b1/x/Echo/.bin/b.mp4") && isBinned("u/b1/Echo/.bin/b.mp4"));
});

test("a clip whose link was taken down can't come back with a fresh one", async () => {
  clean(); file(K("a"), 10); file(K("b"), 10);
  db.prepare("INSERT INTO shares (id, user_id, key, created, expires, hidden) VALUES ('takendown1', 'b1', ?, 1, 0, 1), ('fine000001', 'b1', ?, 1, 0, 0)").run(K("a"), K("b"));
  assert.equal((await call(h1, "POST", "/delete", { paths: [P("a"), P("b")] })).kept, 1);
  assert.deepEqual(rows().map((r) => r.key), [K("b")]);
});

test("a new clip with the same name that comes up while the old one is copied stays", async () => {
  clean(); file(K("a"), 10, { etag: "one" });
  const slow = async (from, to, o) => { file(to, o.size); file(K("a"), 10, { etag: "two" }); return true; };
  const deleted = [];
  await toBin(env, { id: "b1", quota_bytes: GB }, [K("a")], { ...lib, randomId: () => "r" + Math.random().toString(36).slice(2), allow: async () => true, deleteKeys: async (_e, _u, k) => { deleted.push(...k); }, copier: async () => slow });
  assert.deepEqual([deleted, files.get(K("a")).etag, rows()[0].ready], [[], "two", 1]);
  // and the daily job, when a call broke off and the name was used again: the row is about the old one
  db.exec("UPDATE bin SET ready = 0, at = 1000");
  await binDaily(env, lib, 1000 + 7200);
  assert.equal(rows()[0].ready, 1);
  assert.equal(binned().length, 1);
});

test("at most 25 GB, over several calls too", async () => {
  clean(); db.exec("UPDATE users SET quota_bytes = 1000000000000 WHERE id = 'b1'");
  for (let i = 0; i < 7; i++) { file(K("c" + i), 4 * GB); await call(h1, "POST", "/delete", { paths: [P("c" + i)] }); }
  assert.equal(rows().length, 6); inStep();
});

test("a clip whose original still plays for its link isn't moved", async () => {
  clean(); file(K("a"), 10);
  db.prepare("INSERT INTO swaps (key, user_id, tmp, size, created) VALUES (?, 'b1', 'u/b1/Echo/.swap/x.mp4', 10, 1)").run(K("a"));
  assert.deepEqual(await toBin(env, { id: "b1", quota_bytes: GB }, [K("a")], { ...lib, deleteKeys: async () => { }, copier: async () => async () => true }), [K("a")]);
});

test("500 clips with 100 links deleted in one call: fewer than 700 questions to the database, and nothing is left", async () => {
  clean(); db.exec("UPDATE users SET quota_bytes = 1000000000000 WHERE id = 'b1'");
  const all = Array.from({ length: 500 }, (_, i) => `m${i}`);
  for (const [i, n] of all.entries()) {
    file(K(n), 10); db.prepare("INSERT OR IGNORE INTO objects (key, user_id) VALUES (?, 'b1')").run(K(n));
    if (i < 100) db.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES (?, 'b1', ?, 1, 0)").run(`many${String(i).padStart(6, "0")}`, K(n));
  }
  const c = counting(env), DB = env.DB;
  env.DB = c.env.DB;
  let r; try { r = await call(h1, "POST", "/delete", { paths: all.map(P) }); } finally { env.DB = DB; }
  assert.deepEqual([r.ok, r.deleted, r.kept], [true, 500, 60]);
  assert.ok(c.asked() < 700, `asked ${c.asked()}`);
  assert.equal(all.filter((n) => files.has(K(n))).length, 0);
  for (const t of ["shares", "objects"]) assert.equal(db.prepare(`SELECT COUNT(*) AS n FROM ${t}`).get().n, 0, t);
  inStep();
});
