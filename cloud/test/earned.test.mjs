// The badges people earn by themselves: views and likes on their best clip, months on the Community page, and the
// most liked Community clip of a game in a month.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { EARNED_TABLES, earnedOf, pickTops, lastMonth } from "../src/earned.js";

// D1 on node's own SQLite: prepare / bind / first / all / run / batch
function env() {
  const db = new DatabaseSync(":memory:");
  const stmt = (sql, args = []) => ({
    bind: (...a) => stmt(sql, a),
    first: async () => db.prepare(sql).get(...args) ?? null,
    all: async () => ({ results: db.prepare(sql).all(...args) }),
    run: async () => { const r = db.prepare(sql).run(...args); return { meta: { changes: Number(r.changes) } }; },
  });
  db.exec(`CREATE TABLE shares (id TEXT PRIMARY KEY, user_id TEXT NOT NULL, key TEXT NOT NULL, created INTEGER NOT NULL DEFAULT 0,
    expires INTEGER NOT NULL DEFAULT 0, views INTEGER NOT NULL DEFAULT 0, kind TEXT NOT NULL DEFAULT 'clip', public INTEGER NOT NULL DEFAULT 0,
    public_at INTEGER NOT NULL DEFAULT 0, game TEXT, hidden INTEGER NOT NULL DEFAULT 0, gate TEXT);
    CREATE TABLE likes (share_id TEXT NOT NULL, user_id TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (share_id, user_id));`);
  db.exec("CREATE TABLE users (id TEXT PRIMARY KEY, invite_n INTEGER NOT NULL DEFAULT 0)");
  for (const q of EARNED_TABLES) db.exec(q);
  return { DB: { raw: db, prepare: (sql) => stmt(sql), batch: async (l) => { for (const s of l) await s.run(); } } };
}
let n = 0;
const clip = (e, o) => { const id = o.id || `c${++n}`; e.DB.raw.prepare("INSERT INTO shares (id, user_id, key, views, kind, public, public_at, game, hidden) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)")
  .run(id, o.user || "u1", o.key || `u1/Echo/${o.game || "Minecraft"}/x.mp4`, o.views || 0, o.kind || "clip", o.pub ? 1 : 0, o.at || 0, o.game ?? null, o.hidden ? 1 : 0); return id; };
const like = (e, id, who) => e.DB.raw.prepare("INSERT INTO likes VALUES (?, ?, 1)").run(id, who);
const ids = async (e, u = "u1") => (await earnedOf(e, u)).map((b) => b.id);
const T = (y, m, d = 10) => Date.UTC(y, m - 1, d) / 1000;

test("the view badge comes at 1,000, 10,000 and 100,000 views on one clip, and only the highest shows", async () => {
  const e = env();
  clip(e, { views: 999 }); clip(e, { views: 600 });
  assert.deepEqual(await ids(e), [], "views of two clips don't add up");
  clip(e, { views: 1000 });
  assert.deepEqual(await ids(e), ["spotted"]);
  clip(e, { views: 10000 });
  assert.deepEqual(await ids(e), ["on_fire"]);
  clip(e, { views: 100000 });
  assert.deepEqual(await ids(e), ["legendary"]);
  const b = (await earnedOf(e, "u1"))[0];
  assert.equal(b.note, "Best clip: 100,000 views");
});

test("hidden clips, expired links, clips behind a password and pictures don't count", async () => {
  const e = env();
  clip(e, { views: 5000, hidden: true });
  clip(e, { views: 5000, kind: "image" });
  e.DB.raw.prepare("INSERT INTO shares (id, user_id, key, views, expires) VALUES ('old', 'u1', 'k', 5000, 5)").run();
  e.DB.raw.prepare("INSERT INTO shares (id, user_id, key, views, gate) VALUES ('pw', 'u1', 'k', 5000, 'x')").run();
  assert.deepEqual(await ids(e), []);
});

test("Crowd favourite needs 100 likes from other people on one clip; your own like doesn't count", async () => {
  const e = env();
  const a = clip(e, {});
  like(e, a, "u1");
  for (let i = 0; i < 99; i++) like(e, a, `p${i}`);
  assert.deepEqual(await ids(e), []);
  like(e, a, "p99");
  assert.deepEqual(await ids(e), ["crowd"]);
  assert.equal((await earnedOf(e, "u1"))[0].note, "Best clip: 100 likes");
});

test("All year round counts different months with a clip on the Community page, not clips", async () => {
  const e = env();
  for (let m = 1; m <= 11; m++) { clip(e, { pub: true, at: T(2026, m) }); clip(e, { pub: true, at: T(2026, m, 20) }); }
  clip(e, { pub: false, at: T(2026, 12) });
  assert.deepEqual(await ids(e), [], "11 months, and a clip that isn't on the Community page");
  clip(e, { pub: true, at: T(2027, 3) });
  assert.deepEqual(await ids(e), ["year_round"], "months needn't be in a row");
});

test("the month's best clip of each game is picked once, with at least 5 likes from others", async () => {
  const e = env();
  const nov = (o) => clip(e, { pub: true, at: T(2026, 11), ...o });
  const a = nov({ user: "u1", game: "CS2" }), b = nov({ user: "u2", game: "CS2" }), c = nov({ user: "u3", game: "Minecraft" });
  const d = clip(e, { user: "u4", pub: true, at: T(2026, 12, 2), game: "CS2" });   // December: not this round
  for (let i = 0; i < 6; i++) like(e, a, `p${i}`);
  for (let i = 0; i < 8; i++) like(e, b, `p${i}`);
  like(e, b, "u2");
  for (let i = 0; i < 4; i++) like(e, c, `p${i}`);
  for (let i = 0; i < 20; i++) like(e, d, `p${i}`);
  await pickTops(e, T(2026, 12, 1));
  await pickTops(e, T(2026, 12, 2));
  const rows = e.DB.raw.prepare("SELECT * FROM top_clips").all();
  assert.equal(rows.length, 1, "Minecraft had only 4 likes; run twice, one row");
  assert.deepEqual({ ...rows[0] }, { month: "2026-11", game: "CS2", share_id: b, user_id: "u2", likes: 8 });
  assert.deepEqual(await ids(e, "u2"), ["top"]);
  const t = (await earnedOf(e, "u2"))[0];
  assert.equal(t.name, "Best of CS2, November 2026");
});

test("the game comes from the folder when the clip has none, and clips without a game are left out", async () => {
  const e = env();
  const a = clip(e, { pub: true, at: T(2026, 11), key: "u1/Echo/Valorant/x.mp4" });
  const b = clip(e, { user: "u2", pub: true, at: T(2026, 11), key: "u2/Echo/2026-11/x.mp4" });
  for (let i = 0; i < 5; i++) { like(e, a, `p${i}`); like(e, b, `p${i}`); }
  await pickTops(e, T(2026, 12, 3));
  assert.deepEqual(e.DB.raw.prepare("SELECT game, user_id FROM top_clips").all().map((r) => `${r.game}:${r.user_id}`), ["Valorant:u1"]);
});

test("last month is worked out in UTC, January back to December", () => {
  assert.deepEqual(lastMonth(T(2027, 1, 1)), { month: "2026-12", from: T(2026, 12, 1), to: T(2027, 1, 1) });
});

test("closing an account takes its monthly best clips with it", async () => {
  const { readFileSync } = await import("node:fs");
  const src = readFileSync(new URL("../src/index.js", import.meta.url), "utf8");
  const del = src.slice(src.indexOf("async function deleteAccount"), src.indexOf("async function avatarFile"));
  assert.match(del, /"top_clips"\]\.map\(\(t\) => env\.DB\.prepare\(`DELETE FROM \$\{t\} WHERE user_id = \?`\)/);
});
