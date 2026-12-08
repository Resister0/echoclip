// Kept copies of slow admin-page numbers (7 Dec 2026). The 30-day performance tables read every perf row of the last
// month - most of the 10-20 s the admin page took. A copy is kept in D1 for a while: a load gets the kept copy at once,
// and an old one is made again in the background (ctx.waitUntil), so the next load has fresh numbers. Only the very first
// load (or one after a long pause) waits for the real thing.

export const CACHE_TABLES = ["CREATE TABLE IF NOT EXISTS statcache (k TEXT PRIMARY KEY, at INTEGER NOT NULL, v TEXT NOT NULL)"];
const made = new WeakSet();
async function ensure(env) {
  if (made.has(env.DB)) return;
  await env.DB.batch(CACHE_TABLES.map((q) => env.DB.prepare(q)));
  made.add(env.DB);
}
// one remake at a time per Worker and key
const running = new Map();

async function remake(env, k, compute, nowS) {
  if (running.has(k)) return running.get(k);
  const p = (async () => {
    const v = await compute();
    await env.DB.prepare("INSERT INTO statcache (k, at, v) VALUES (?, ?, ?) ON CONFLICT(k) DO UPDATE SET at = excluded.at, v = excluded.v")
      .bind(k, nowS, JSON.stringify(v)).run();
    return v;
  })().finally(() => running.delete(k));
  running.set(k, p);
  return p;
}

/// the numbers for key k: a copy younger than maxAge seconds as it is; an older copy now + a remake in the background;
/// none (or one older than `tooOld`) = made now. Returns { v, age } (age in seconds, 0 = just made).
export async function kept(env, ctx, k, maxAge, compute, { tooOld = 6 * 3600, nowS = Math.floor(Date.now() / 1000) } = {}) {
  await ensure(env);
  let row = null;
  try { row = await env.DB.prepare("SELECT at, v FROM statcache WHERE k = ?").bind(k).first(); } catch { /* made below */ }
  const age = row ? nowS - row.at : Infinity;
  if (row && age < maxAge) return { v: JSON.parse(row.v), age };
  if (row && age < tooOld) {
    const p = remake(env, k, compute, nowS).catch((e) => console.log("statcache:", k, e && e.message));
    if (ctx && ctx.waitUntil) ctx.waitUntil(p);
    return { v: JSON.parse(row.v), age };
  }
  return { v: await remake(env, k, compute, nowS), age: 0 };
}

/// timing for the Server-Timing header: await timed(t, "perf", promise)
export async function timed(t, name, p) {
  const at = Date.now();
  try { return await p; } finally { t.push(`${name};dur=${Date.now() - at}`); }
}
