// Kept copies of slow admin-page numbers (7 Dec 2026). The 30-day performance tables read every perf row of the last
// month - most of the 10-20 s the admin page took. A copy is kept in D1 for a while: a load gets the kept copy at once,
// and an old one is made again in the background (ctx.waitUntil), so the next load has fresh numbers. Only the very first
// load (or one after a long pause) waits for the real thing. 22 Dec 2026: the performance tables and PayPal's tips never
// make the page wait again, however old their copy is (tooOld: Infinity); the page says how old the numbers are.

export const CACHE_TABLES = ["CREATE TABLE IF NOT EXISTS statcache (k TEXT PRIMARY KEY, at INTEGER NOT NULL, v TEXT NOT NULL)"];
const made = new WeakSet();
async function ensure(env) {
  if (made.has(env.DB)) return;
  await env.DB.batch(CACHE_TABLES.map((q) => env.DB.prepare(q)));
  made.add(env.DB);
}
// one remake at a time per Worker and key. One that began over a minute ago is taken for dead: the server stops what a visitor
// left behind after half a minute, and it would never say so
const running = new Map(), DEAD = 60e3;

/// the kept copy as it is, { v, age }, or null
export async function peek(env, k, nowS = Math.floor(Date.now() / 1000)) {
  await ensure(env);
  const row = await env.DB.prepare("SELECT at, v FROM statcache WHERE k = ?").bind(k).first();
  return row ? { v: JSON.parse(row.v), age: nowS - row.at } : null;
}

export async function remake(env, k, compute, nowS) {
  const had = running.get(k);
  if (had && Date.now() - had.since < DEAD) return had.p;
  const p = (async () => {
    const v = await compute();
    // nothing came back (the question took too long): the copy from before is still the best there is
    if (v === null || v === undefined) { const old = await peek(env, k, nowS); return old ? old.v : v; }
    await env.DB.prepare("INSERT INTO statcache (k, at, v) VALUES (?, ?, ?) ON CONFLICT(k) DO UPDATE SET at = excluded.at, v = excluded.v")
      .bind(k, nowS, JSON.stringify(v)).run();
    return v;
  })().finally(() => { if (running.get(k) === mine) running.delete(k); });
  const mine = { p, since: Date.now() };
  running.set(k, mine);
  return p;
}

/// May this call make key k again? One in `wait` seconds may, over all copies of the server. A remake that failed left the copy old, so every
/// look at the page started the whole count again next to the ones still running (26 Dec 2026: one question asked 172 times instead of 96
/// at most, and "overloaded" for everybody else). The database not answering is a no: it has enough to do.
async function turn(env, k, wait, nowS) {
  try {
    return !!(await env.DB.prepare("INSERT INTO statcache (k, at, v) VALUES (?, ?, '1') ON CONFLICT(k) DO UPDATE SET at = excluded.at WHERE statcache.at <= excluded.at - ? RETURNING at")
      .bind(`${k}:turn`, nowS, wait).first());
  } catch { return false; }
}

/// the numbers for key k: a copy younger than maxAge seconds as it is; an older copy now + a remake in the background;
/// none (or one older than `tooOld`) = made now. `after` ms: the remake waits that long, so its queries don't hold up the
/// answer that's being put together. Returns { v, age } (age in seconds, 0 = just made).
export async function kept(env, ctx, k, maxAge, compute, { tooOld = 6 * 3600, after = 0, nowS = Math.floor(Date.now() / 1000) } = {}) {
  await ensure(env);
  let row = null;
  try { row = await env.DB.prepare("SELECT at, v FROM statcache WHERE k = ?").bind(k).first(); } catch { /* made below */ }
  const age = row ? nowS - row.at : Infinity;
  if (row && age < maxAge) return { v: JSON.parse(row.v), age };
  if (row && age < tooOld) {
    if (!(await turn(env, k, Math.min(maxAge, 600), nowS))) return { v: JSON.parse(row.v), age };
    const p = (after ? new Promise((r) => { setTimeout(r, after); }) : Promise.resolve()).then(() => remake(env, k, compute, nowS)).catch((e) => console.log("statcache:", k, e && e.message));
    if (ctx && ctx.waitUntil) ctx.waitUntil(p);
    return { v: JSON.parse(row.v), age };
  }
  return { v: await remake(env, k, compute, nowS), age: 0 };
}

/// Numbers another service gives us (PayPal, Polar), never while the page waits (22 Dec 2026: each call may take 8 s, and two in a row held up the
/// whole admin page). The page gets the ones from last time; what went wrong is kept too, and the service gets 5 minutes' peace then.
/// { state: "loading" } the first time | { state: "error", why } | { state: "ok", v, age, why: only when they're over 6 h old because it says no }
export async function asked(env, ctx, k, maxAge, read, nowS = Math.floor(Date.now() / 1000)) {
  try {
    let [had, no] = await Promise.all([peek(env, k, nowS), peek(env, `${k}:no`, nowS)]);
    if (no && had && had.age <= no.age) no = null;   // it worked again since
    if ((!had || had.age >= maxAge) && !(no && no.age < 300)) {
      const job = remake(env, k, read, nowS).catch((e) => remake(env, `${k}:no`, async () => String((e && e.message) || e).slice(0, 160), nowS));
      if (ctx && ctx.waitUntil) ctx.waitUntil(job); else { await job; return asked(env, { waitUntil() { } }, k, maxAge, read, nowS); }
    }
    if (had) return { state: "ok", v: had.v, age: had.age, ...(no && had.age > 6 * 3600 ? { why: no.v } : {}) };
    return no ? { state: "error", why: no.v } : { state: "loading" };
  } catch (e) {
    return { state: "error", why: String((e && e.message) || e).slice(0, 160) };
  }
}

/// Questions that read a whole month, one at a time with a gap. The database answers one question at a time, and a batch counts as one: the 22 of
/// the performance tables held everybody else up for 3 to 5 seconds, and what waited got "overloaded" (25 Dec 2026: 80 % of all its work)
export async function apart(qs, gap = 150) {
  const out = [];
  for (const q of qs) {
    if (out.length) await new Promise((r) => { setTimeout(r, gap); });
    out.push(((await q.all()) || {}).results || []);
  }
  return out;
}

/// timing for the Server-Timing header: await timed(t, "perf", promise)
export async function timed(t, name, p) {
  const at = Date.now();
  try { return await p; } finally { t.push(`${name};dur=${Date.now() - at}`); }
}
