// The whole server inside a test: a database in memory, an empty file store, and five profiles that cover what a profile
// page can hold - empty, plain, everything, long names, German. parts.test.mjs reads their pages; the pictures of the site
// and of Echo next to each other are made from the same five.
import { registerHooks } from "node:module";
import { DatabaseSync } from "node:sqlite";

// the one import that only exists on Cloudflare becomes an empty class
registerHooks({ resolve: (s, c, next) => (s === "cloudflare:workers"
  ? { url: "data:text/javascript,export class WorkerEntrypoint{constructor(c,e){this.ctx=c;this.env=e}}", shortCircuit: true } : next(s, c)) });

/// D1's prepare / bind / first / all / run / batch on top of node's own SQLite. A batch runs in one go, nothing comes in between
export function d1(db) {
  const st = (sql, args = []) => ({
    bind: (...a) => st(sql, a),
    first: async (col) => { const r = db.prepare(sql).get(...args) ?? null; return col && r ? r[col] : r; },
    all: async () => ({ results: db.prepare(sql).all(...args) }),
    run: async () => { const r = db.prepare(sql).run(...args); return { meta: { changes: Number(r.changes), last_row_id: Number(r.lastInsertRowid) } }; },
  });
  return { prepare: (sql) => st(sql), batch: async (l) => Promise.all(l.map((s) => s.all())), exec: async (q) => db.exec(q) };
}

/// The same database, but it answers the questions that match with an error: shake(/FROM badges/, "D1_ERROR: internal error", 1).
/// Without a number every time. asked = how often each question ran
export function shaky(db) {
  const wrong = [], asked = [];
  const hit = (sql) => { asked.push(sql); const w = wrong.find((x) => x.left > 0 && x.re.test(sql)); if (w) { w.left--; throw new Error(w.text); } };
  const st = (sql, s) => ({ sql, s, bind: (...a) => st(sql, s.bind(...a)), first: async (c) => { hit(sql); return s.first(c); }, all: async () => { hit(sql); return s.all(); }, run: async () => { hit(sql); return s.run(); } });
  return { prepare: (sql) => st(sql, db.prepare(sql)), exec: (q) => db.exec(q), asked,
    // all or nothing, as on D1
    batch: async (l) => { for (const x of l) hit(x.sql); await db.exec("SAVEPOINT b"); try { const r = await db.batch(l.map((x) => x.s)); await db.exec("RELEASE b"); return r; } catch (e) { await db.exec("ROLLBACK TO b"); await db.exec("RELEASE b"); throw e; } },
    shake: (re, text = "D1_ERROR: something else", left = Infinity) => wrong.push({ re, text, left }), calm: () => { wrong.length = 0; asked.length = 0; } };
}
/// signs somebody in: the header a page sends with its calls
export async function signIn(db, userId, token = `site_${userId}`) {
  const { createHash } = await import("node:crypto");
  const t = Math.floor(Date.now() / 1000);
  db.prepare("INSERT OR REPLACE INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, ?, ?, ?)").run(createHash("sha256").update(token).digest("hex"), userId, t, t);
  return { authorization: `Bearer ${token}`, "content-type": "application/json" };
}

const T = 1_764_000_000, DAY = 86400;   // a fixed day (24 Nov 2025), so the pages say the same dates every time
const put = (db, table, row) => { const k = Object.keys(row); db.prepare(`INSERT INTO ${table} (${k.join(", ")}) VALUES (${k.map(() => "?").join(", ")})`).run(...Object.values(row)); };

const THEME = {
  page: { bg: "#07060d", dim: 40, blur: 6, full: true, fixed: true }, col: { width: "wide", panel: "#0b0a14", alpha: 70, glass: 10 },
  head: { height: "tall", c1: "#ff2bd6", c2: "#22e4ff", panel: "#101018", alpha: 60 }, av: { frame: "ring", c1: "#ff2bd6", c2: "#22e4ff", glow: 60, turn: true },
  name: { ink: "", style: "grad", g1: "#ff2bd6", g2: "#22e4ff", g3: "#ffd27f", angle: 120, glow: 40, weight: "700" }, badges: { chip: true },
  box: { panel: "#0e0c1a", alpha: 85, border: "#ff2bd6", bw: 2, glow: "#ff2bd6", gs: 45, corner: "m", title: "#22e4ff", text: "#f0e8ff" },
  btn: { bg: "#ff2bd6", ink: "", corner: "round" }, fx: { pulse: true, shimmer: true, shift: true, speed: "fast" },
  boxes: { note: { panel: "#221133", border: "#22e4ff", corner: "s" }, setup: { alpha: 40 } },
};
export const FIVE = ["empty", "plain", "everything", "longnames", "german"];

/// fills the tables (they must exist)
export function fill(db) {
  const user = (id, o = {}) => put(db, "users", { id, email: `${id}@example.com`, created: T - 90 * DAY, quota_bytes: 0, ...o });
  const profile = (id, handle, o = {}) => put(db, "profiles", { user_id: id, handle, name: handle, bio: "", color: "#7c5cff", avatar: 0, created: T - 60 * DAY, updated: T, ...o });
  const clip = (user_id, id, o = {}) => put(db, "shares", { id, user_id, key: `u/${user_id}/Echo/${o.game || "Desktop"}/${id}.mp4`, created: T - 5 * DAY, public_at: T - 5 * DAY, expires: 0, public: 1, views: 0, thumb: 1, dur: 30, ...o });
  user("u1"); profile("u1", "empty");
  user("u2"); profile("u2", "plain", { bio: "I play after work.", avatar: 3, color: "#e0609e" });
  clip("u2", "plain001", { title: "First goal", game: "Rocket League", views: 1, likes: 1, comments: 1, dur: 72 });
  clip("u2", "plain002", { title: "", game: "Rocket League", views: 12, dur: 9, public_at: T - 4 * DAY });
  user("u3", { polar_sub: "sub_1", sub_cents: 499, plan_until: T + 4000 * DAY });
  const cases = { order: ["featured", "numbers", "moments", "setup", "note", "favgame", "toplike", "games"], off: [], note: { title: "Hours", text: "Fri 20-23\nSat all day <3" }, favgame: "Counter-Strike 2",
    moments: [{ id: "every001", label: "Ace" }, { id: "every002", label: "Clutch" }, { id: "every003", label: "Funny" }], setup: { gpu: "RX 9070 XT", cpu: "9800X3D", mouse: "Viper V3", records: "1440p 120" },
    about: { links: [{ k: "twitch", v: "mira" }, { k: "discord", v: "mira.x" }] }, song: { site: "youtube", id: "dQw4w9WgXcQ", title: "Night drive" } };
  profile("u3", "everything", { name: "Mira & <Co>", bio: "Line one\nLine two", avatar: 5, color: "#ff2bd6", color2: "#22e4ff", ring: 1, ringstyle: "turn", grad: 1, theme: JSON.stringify(THEME), cases: JSON.stringify(cases),
    featured: "every001", bg: "image/webp", bgv: 2, banner: "image/webp", bannerv: 4, av: "video/webm", avv: 1, bpnote: "image/webp", bpv: 3, wall: 1, listed: 1 });
  const G = ["Counter-Strike 2", "Rocket League", "Minecraft", "VALORANT", "Dota 2", "Hades II", ""];
  for (let i = 1; i <= 14; i++) clip("u3", `every${String(i).padStart(3, "0")}`, { title: i % 5 ? `Clip ${i} & "more"` : "", about: i === 1 ? "Last round, <one> bullet left." : "", game: G[i % 7], views: i * 731, likes: i * 3, comments: i, dur: 8 + i * 13, w: 2560, h: 1440, fps: 120, kbps: 45000, public_at: T - i * DAY, talk: 1 });
  for (const [i, s] of ["every004", "every005"].entries()) put(db, "pins", { user_id: "u3", share_id: s, pos: i });
  put(db, "badges", { user_id: "u3", badge: "founder", at: T - 30 * DAY, note: "" });
  put(db, "game_icons", { user_id: "u3", k: "counter-strike 2", name: "Counter-Strike 2", hash: "a".repeat(64), png: "", updated: T });
  put(db, "comments", { share_id: "every001", user_id: "u2", text: "How <b>did</b> you hit that", at: T - DAY });
  for (const f of ["u1", "u2"]) put(db, "follows", { follower: f, followee: "u3", created: T });
  user("u4"); profile("u4", "longnames_with_20ch", { name: "Wilhelmina Featherstonehaugh III", bio: "w".repeat(160), color: "#53fc18", counts: 0 });
  clip("u4", "longn001", { title: "The one where everybody ran the wrong way and it still worked out somehow in the end", game: "Kingdom Come: Deliverance II - Royal Edition", views: 1234567, dur: 3725 });
  user("u5"); profile("u5", "german", { name: "Jürgen Groß", bio: "Überraschungsangriffe und Schlüsselmomente", color: "#ffb347", theme: JSON.stringify({ name: { style: "plain", ink: "#f3e3cf", weight: "600" }, box: { panel: "#211913", corner: "s" }, btn: { bg: "#e08a4f" } }), wall: 2,
    cases: JSON.stringify({ order: ["numbers", "note", "toplike"], off: ["games"], note: { title: "", text: "Ich spiele meistens abends." } }) });
  for (let i = 1; i <= 3; i++) clip("u5", `germa00${i}`, { title: `Überraschung ${i}`, game: i < 3 ? "Anno 1800" : "Minecraft", views: i, likes: i === 2 ? 4 : 0, public_at: T - i * DAY });
}
export const handleOf = (k) => (k === "longnames" ? "longnames_with_20ch" : k);

/// the server with those profiles in it: { get(path) -> Response, db, env, settle() }
export async function testSite() {
  const { default: worker } = await import("../src/index.js");
  const db = new DatabaseSync(":memory:"), none = { get: async () => null, put: async () => { }, delete: async () => { }, head: async () => null, list: async () => ({ objects: [] }) };
  const env = { DB: d1(db), BUCKET: none, ASSETS: { fetch: async () => new Response("", { status: 404 }) }, ADMIN_KEY: "k".repeat(32) }, late = new Set();
  const ctx = { waitUntil: (p) => { const x = Promise.resolve(p).catch(() => { }).finally(() => late.delete(x)); late.add(x); } };
  // users is the one table made from schema.sql, not by the server itself
  const { readFileSync, existsSync } = await import("node:fs");
  const sql = new URL("../schema.sql", import.meta.url);
  if (existsSync(sql)) db.exec(readFileSync(sql, "utf8"));
  const get = (path, o = {}) => worker.fetch(new Request(`https://echoclip.link${path}`, { ...o, headers: { "user-agent": "node", ...(o.headers || {}) } }), env, ctx);
  await get("/u/nobody_here");   // the first call makes the tables
  fill(db);
  // everything the server went on with after its answers is done: a fixed wait was too short on a busy PC
  const settle = async () => { while (late.size) await Promise.all(late); };
  return { get, db, env, settle };
}
