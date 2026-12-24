// The night's two runs with 3,000 accounts: they stay far below what Cloudflare lets one run ask, delete only
// what has to go, and say in the alert channel what went wrong.
import { test } from "node:test";
import assert from "node:assert/strict";
import { gunzipSync, gzipSync } from "node:zlib";
import { readFileSync } from "node:fs";
import { testSite } from "./testsite.mjs";
import { FIRST, LATER, counting, mailWatch, nightRun, plainError, runJobs } from "../src/nightly.js";
import { tonight } from "../src/nightclean.js";
import { NOT_KEPT, backupDb, backupKey, readBackup } from "../src/backup.js";
import { backupProblems } from "../src/watch.js";

const { db, env, get } = await testSite(), worker = (await import("../src/index.js")).default;
const DAY = 86400, now = Math.floor(Date.now() / 1000), today = new Date().toISOString().slice(0, 10);
globalThis.FixedLengthStream ??= class extends TransformStream { constructor() { super(); } };

// a file store: key -> { size, uploaded, body }
const files = new Map(), old = new Date((now - 90 * DAY) * 1000);
const file = (key, o = {}) => files.set(key, { key, size: 5e6, uploaded: old, customMetadata: {}, storageClass: "Standard", etag: key, ...o });
let sorted = null;
Object.assign(env.BUCKET, {
  head: async (k) => files.get(k) || null,
  get: async (k) => { const f = files.get(k); return f ? { ...f, body: new Response(f.data || "x").body } : null; },
  put: async (k, data, o = {}) => { const b = data instanceof ArrayBuffer ? data : await new Response(data).arrayBuffer(), was = files.get(k); files.set(k, { ...(was || { uploaded: new Date() }), key: k, etag: k, size: was ? was.size : b.byteLength, data: b, ...o }); sorted = null; return files.get(k); },
  delete: async (k) => { for (const x of [].concat(k)) files.delete(x); sorted = null; },
  list: async ({ prefix }) => {   // R2's order; looked up, or 3,000 accounts take minutes
    sorted ??= [...files.keys()].sort();
    let a = 0, b = sorted.length;
    while (a < b) { const m = (a + b) >> 1; if (sorted[m] < prefix) a = m + 1; else b = m; }
    const objects = [];
    for (; a < sorted.length && sorted[a].startsWith(prefix); a++) objects.push(files.get(sorted[a]));
    return { objects, truncated: false };
  },
});

const posts = [];
env.ALERT_WEBHOOK = "https://alerts.example.com/hook";
globalThis.fetch = async (u, o = {}) => { if (String(u).startsWith("https://sonela.app/")) return new Response("{}"); if (String(u) !== env.ALERT_WEBHOOK) throw new Error("no line out"); posts.push(JSON.parse(o.body).content); return new Response(""); };
const night = async (cron) => { const wait = []; posts.length = 0; await worker.scheduled({ cron }, env, { waitUntil: (p) => wait.push(p) }); await Promise.all(wait); return db.prepare("SELECT * FROM nights WHERE day = ? AND part = ?").get(today, cron === FIRST ? "first" : "later"); };

const N = 3000, id = (i) => `n${String(i).padStart(4, "0")}`;
const clip = (i) => `u/${id(i)}/Echo/Minecraft/clip.mp4`, copy = (i) => `u/${id(i)}/Echo/.shared/copy.mp4`, bin = (i) => `u/${id(i)}/Echo/.bin/b${i}.mp4`;
db.exec("BEGIN");
for (let i = 0; i < N; i++) {
  db.prepare("INSERT INTO users (id, email, created, quota_bytes, used_bytes, used_at) VALUES (?, ?, 1, 5000000000, 10000000, ?)").run(id(i), `${id(i)}@example.com`, now);
  file(clip(i)); db.prepare("INSERT INTO objects (key, user_id) VALUES (?, ?)").run(clip(i), id(i));
  file(copy(i)); db.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES (?, ?, ?, ?, 0)").run(`s${i}`, id(i), copy(i), now);
  if (i < 1500) { file(bin(i)); db.prepare("INSERT INTO bin (id, user_id, key, size, at, ready) VALUES (?, ?, ?, 5000000, ?, 1)").run(`b${i}`, id(i), clip(i), now - 2 * DAY); }
}
// 3,000 accounts take turns (tonight): the files nobody has are in accounts whose turn it is
const turn = tonight(db.prepare("SELECT id FROM users WHERE plan != 'device'").all()).map((u) => u.id), [A, B] = turn.filter((x) => /^n\d{4}$/.test(x));
file(`u/${A}/Echo/.shared/nobody.mp4`); file(`u/${A}/Echo/.shared/new.mp4`, { uploaded: new Date() }); file(`u/${B}/Echo/.bin/nobody.mp4`);
db.exec("COMMIT");

test("with many accounts everybody has their turn, about 500 a night", () => {
  const all = Array.from({ length: 3000 }, (_, i) => ({ id: id(i) })), seen = new Set();
  for (let d = 0; d < 6; d++) { const l = tonight(all, now + d * DAY); assert.ok(l.length > 350 && l.length < 650, `${l.length}`); l.forEach((u) => seen.add(u.id)); }
  assert.equal(seen.size, 3000);
  assert.equal(tonight(all.slice(0, 500), now).length, 500);
});

test("3,000 accounts: both runs ask a few hundred questions, and only files nobody has go", async () => {
  const before = files.size, first = await night(FIRST);
  assert.ok(first.asked < 400, `the first run asked ${first.asked}`);
  assert.deepEqual(posts, [], "a good night says nothing");
  const later = await night(LATER);
  assert.ok(later.asked < 400, `the second run asked ${later.asked}`);
  assert.deepEqual(posts, []);
  assert.equal(later.stored, db.prepare("SELECT SUM(used_bytes) AS n FROM users").get().n);
  for (const k of [`u/${A}/Echo/.shared/nobody.mp4`, `u/${B}/Echo/.bin/nobody.mp4`]) assert.equal(files.has(k), false, k);
  assert.ok(files.has(`u/${A}/Echo/.shared/new.mp4`), "a copy whose link is being made right now stays");
  assert.equal(files.size, before - 2 + 1, "nothing else went, and one backup came");
  // clips nobody watched for 60 days moved, those of tonight's accounts, and each is written down
  const moved = [...files.values()].filter((f) => f.storageClass === "InfrequentAccess").map((f) => f.key);
  assert.ok(moved.length > 700, `${moved.length}`);
  assert.ok(moved.every((k) => turn.includes(k.split("/")[1])));
  assert.equal(db.prepare("SELECT COUNT(*) AS n FROM objects WHERE reads_since > 0").get().n, moved.length);
});

test("600 clips that were only up for their link: 500 a night go with everything they had, the rest is said", async () => {
  for (let i = 0; i < 600; i++) {
    const k = `u/${id(i)}/Echo/Minecraft/link.mp4`, tmp = `u/${id(i)}/Echo/.orig/${i}.mp4`;
    file(k); file(tmp); file(`thumbs/x${i}.jpg`); file(`cthumbs/${id(i)}/p${i}.jpg`);
    db.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES (?, ?, ?, 1, ?)").run(`x${i}`, id(i), k, 1000 + i);
    db.prepare("INSERT INTO objects (key, user_id, share_only) VALUES (?, ?, 1)").run(k, id(i));
    db.prepare("INSERT INTO swaps (key, user_id, tmp, size, created, done) VALUES (?, ?, ?, 1, ?, ?)").run(k, id(i), tmp, now, now);
    db.prepare("INSERT INTO clip_thumbs (key, user_id, id, hash, updated) VALUES (?, ?, ?, 'h', 1)").run(k, id(i), `p${i}`);
  }
  // these three stay: one has another link that works, one was backed up on purpose since, one is a clip with an expired link
  db.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES ('works', ?, ?, 1, 0)").run(id(0), `u/${id(0)}/Echo/Minecraft/link.mp4`);
  db.prepare("UPDATE objects SET share_only = 0 WHERE key = ?").run(`u/${id(1)}/Echo/Minecraft/link.mp4`);
  db.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES ('old', ?, ?, 1, 900)").run(id(2), clip(2));
  const kept = files.has(clip(2)), r = await night(FIRST);
  assert.ok(r.asked < 200, `${r.asked}`);
  assert.equal(posts.length, 1); assert.match(posts[0], /expired links: there are more than one night/); assert.doesNotMatch(posts[0], /failed/);
  assert.ok(kept && files.has(clip(2)) && db.prepare("SELECT 1 FROM shares WHERE id = 'old'").get());
  assert.ok(files.has(`u/${id(0)}/Echo/Minecraft/link.mp4`) && files.has(`u/${id(1)}/Echo/Minecraft/link.mp4`));
  assert.equal(db.prepare("SELECT COUNT(*) AS n FROM shares WHERE id = 'x0'").get().n, 0, "its link that ran out is gone");
  await night(FIRST); assert.deepEqual(posts, [], "the second night does the rest");
  const left = (t) => db.prepare(`SELECT COUNT(*) AS n FROM ${t} WHERE key LIKE '%/link.mp4'`).get().n;
  assert.deepEqual([left("objects"), left("swaps"), left("clip_thumbs"), left("shares")], [2, 2, 2, 2]);
  assert.deepEqual([[...files.keys()].filter((k) => /link\.mp4$|\/\.orig\//.test(k)).length, files.has("thumbs/x5.jpg"), files.has(`cthumbs/${id(5)}/p5.jpg`)], [4, false, false]);
  assert.equal(db.prepare("SELECT used_at FROM users WHERE id = ?").get(id(5)).used_at, 0, "its space is counted again");
});

test("1,000 deleted clips of 1,000 accounts run out on one night", async () => {
  db.prepare("UPDATE bin SET at = ? WHERE user_id < 'n1000'").run(now - 20 * DAY);
  const r = await night(LATER);
  assert.ok(r.asked < 300, `${r.asked}`);
  assert.equal(db.prepare("SELECT COUNT(*) AS n FROM bin").get().n, 500);
  assert.equal([...files.keys()].filter((k) => k.includes("/.bin/")).length, 500);
});

test("20 accounts far over their plan and little room: it takes some nights, and nothing is left half deleted", async () => {
  for (let u = 2000; u < 2020; u++) {
    db.prepare("UPDATE users SET quota_bytes = 10000000, used_bytes = 5000000000, over_since = ?, over_stage = 2 WHERE id = ?").run(now - 31 * DAY, id(u));
    for (let i = 0; i < 1000; i++) { const k = `u/${id(u)}/Echo/Doom/${i}.mp4`; file(k); db.prepare("INSERT INTO objects (key, user_id) VALUES (?, ?)").run(k, id(u)); }
  }
  let asked = 0, nights = 0;
  env.NIGHT_ROOM = 600;
  for (let n = 0; n < 4; n++) { const r = await night(FIRST); asked = Math.max(asked, r.asked); nights++; if (!posts.length) break; assert.match(posts[0], /rest waits for the next/); }
  delete env.NIGHT_ROOM;
  assert.ok(asked < 800 && nights > 1, `${asked} in ${nights}`);
  const mine = (k) => /^u\/n20[01]\d\/Echo\/Doom/.test(k);
  assert.equal([...files.keys()].filter(mine).length, db.prepare("SELECT key FROM objects").all().filter((r) => mine(r.key)).length, "a row for every file, a file for every row");
  assert.ok([...files.keys()].filter(mine).length <= 40);
});

test("a run that is full stops the loops, not the jobs", async () => {
  const c = counting(env);
  assert.equal(c.env.nightFull(), false); assert.equal(c.full(), false);
  for (let i = 0; i < 3000; i++) await c.env.DB.prepare("SELECT 1").first();
  assert.equal(c.env.nightFull(), true); assert.equal(c.full(), true);
  const f = counting(env); await f.env.BUCKET.list({ prefix: "nothing/" }); await f.env.BUCKET.head("nothing");
  assert.equal(f.files(), 2);
});

test("a job that throws or hangs is named, and the next ones still run", async () => {
  const ran = [];
  const bad = await runJobs(env, [["a", () => { throw new Error("D1_ERROR: somebody@example.com wants u/abcdefghijklmnop1234/x"); }], ["b", () => new Promise(() => { })], ["c", () => { throw new Error("away"); }, { quiet: true }], ["d", () => ran.push("d")]], 30);
  assert.deepEqual(bad.map((b) => b.name), ["a", "b"]);
  assert.deepEqual(ran, ["d"]);
  assert.equal(bad[0].error, "D1_ERROR: (address) wants (id)");
  assert.equal(plainError(null), "no reason given");
});

test("a run that was cut off, a missing backup and a jump in space are said", async () => {
  const said = [], post = async (_u, o) => { said.push(JSON.parse(o.body).content); return new Response(""); };
  const jobs = { first: [["ok", () => 1]], later: [["ok", () => 1]] }, at = now + 40 * DAY;
  db.exec("DELETE FROM nights");
  await nightRun(FIRST, env, jobs, { nowS: at, post });
  await nightRun(LATER, env, jobs, { nowS: at, post });
  assert.equal(said.length, 1); assert.match(said[0], /no backup of the database for/); assert.doesNotMatch(said[0], /didn't finish|grew/);
  said.length = 0;
  file(backupKey(new Date((at + DAY) * 1000).toISOString().slice(0, 10))); sorted = null;
  db.prepare("UPDATE users SET used_bytes = used_bytes + 60000000000 WHERE id = ?").run(id(1));
  await nightRun(LATER, env, jobs, { nowS: at + DAY, post });
  assert.match(said[0], /tonight's first run .* didn't finish/); assert.match(said[0], /stored clips grew by 60 GB/); assert.doesNotMatch(said[0], /no backup/);
  said.length = 0;
  await nightRun(FIRST, env, jobs, { nowS: at + 3 * DAY, post });
  assert.match(said[0], /last night's second run/);
  db.prepare("UPDATE users SET used_bytes = 10000000 WHERE id = ?").run(id(1));
});

test("a batch counts as one question, and what is kept per database still finds the real one", async () => {
  const c = counting(env);
  await c.env.DB.batch([c.env.DB.prepare("SELECT 1"), c.env.DB.prepare("SELECT ? AS x").bind(2)]);
  assert.equal((await c.env.DB.prepare("SELECT ? AS x").bind(3).first()).x, 3);
  assert.equal(c.asked(), 2);
  assert.equal(c.env.DB.real, env.DB);
  assert.equal(c.env.ALERT_WEBHOOK, env.ALERT_WEBHOOK);
});

test("the backup holds every table but the numbers, reads back whole, and 14 are kept", async () => {
  for (let i = 10; i < 30; i++) file(`backups/db-2026-01-${i}.json.gz`);
  sorted = null;
  db.exec("INSERT INTO comments (share_id, user_id, text, at) VALUES ('s1', 'n0001', 'æøå \"quoted\" 🎮 \\ \n end', 1)");
  const r = await backupDb(env), dump = JSON.parse(gunzipSync(Buffer.from(files.get(r.key).data)).toString("utf8"));
  const live = Object.fromEntries(db.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").all().map(({ name }) => [name, db.prepare(`SELECT COUNT(*) AS n FROM "${name}"`).get().n]));
  for (const [t, n] of Object.entries(live)) if (NOT_KEPT.includes(t)) assert.equal(t in dump.tables, false, t); else assert.equal(dump.tables[t].length, n, t);
  // the check reads it piece by piece, and sees the same as somebody who reads it whole
  const packed = Buffer.from(files.get(r.key).data), back = await readBackup(new Blob([packed]).stream());
  assert.deepEqual(back, { made: dump.made, schema: dump.schema, whole: true, tables: Object.fromEntries(Object.entries(dump.tables).map(([k, v]) => [k, v.length])) });
  assert.deepEqual(backupProblems(back, live, now, now), []);
  const half = gzipSync(gunzipSync(packed).subarray(0, 200000)), cut = await readBackup(new Blob([half]).stream()).catch(() => ({ schema: [{}], tables: {} }));
  assert.ok(backupProblems(cut, live, now, now).includes("the backup breaks off before its end"));
  assert.deepEqual(dump.tables.users, db.prepare("SELECT * FROM users").all().map((x) => ({ ...x })));
  assert.equal(dump.tables.comments.at(-1).text, 'æøå "quoted" 🎮 \\ \n end');
  assert.ok(dump.schema.some((x) => x.name === "perf"), "a restore still makes the left-out tables");
  assert.equal([...files.keys()].filter((k) => k.startsWith("backups/")).length, 14);
  // a question that fails: no half file
  const kept = files.get(r.key), broken = Object.create(env, { DB: { value: { ...env.DB, prepare: (q) => { if (/FROM "shares"/.test(q)) throw new Error("gone"); return env.DB.prepare(q); } } } });
  await assert.rejects(backupDb(broken), /gone/);
  assert.equal(files.get(r.key), kept);
});

test("sign-in mails: said once at 70 of 100, once when they are used up", async () => {
  const said = [], o = { nowS: now, post: async (_u, x) => { said.push(JSON.parse(x.body).content); return new Response(""); } };
  const used = (n) => db.prepare("INSERT OR REPLACE INTO limits (k, n, reset) VALUES ('mail:all', ?, ?)").run(n, now + DAY);
  used(62); await mailWatch(env, 90, "", o); assert.equal(said.length, 0);
  used(63); await mailWatch(env, 90, "", o); used(64); await mailWatch(env, 90, "", o); assert.equal(said.length, 1);
  await mailWatch(env, 90, "all", o); await mailWatch(env, 90, "all", o); assert.equal(said.length, 2); assert.match(said[1], /are all used up/);
  await mailWatch(env, 90, "new", o); assert.match(said[2], /share for new accounts/);
  used(90);
  const r = await get("/auth/start", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ email: "n0001@example.com" }) });
  assert.equal(r.status, 429); assert.match((await r.json()).error, /Continue with Discord works right away/);
  const l = await get("/auth/start", { method: "POST", headers: { "content-type": "application/json", "cf-connecting-ip": "203.0.113.9" }, body: JSON.stringify({ email: "n0002@example.com", app: "lasso" }) });
  assert.equal(l.status, 429); assert.match((await l.json()).error, /today\. Try again tomorrow\.$/);
});

test("Cloudflare starts it at the two times the code knows", () => {
  const crons = readFileSync(new URL("../wrangler.toml", import.meta.url), "utf8").match(/^crons = \[(.*)\]/m)[1];
  assert.deepEqual([...crons.matchAll(/"([^"]+)"/g)].map((m) => m[1]), [FIRST, LATER]);
});
