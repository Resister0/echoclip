// Table setup once per deploy, a database check for the uptime watch, and the daily tidy (18 Dec 2026).
//
// The table setup (migrate in index.js: CREATE TABLE IF NOT EXISTS ..., PRAGMA table_info + ALTER for new columns) ran
// on every fresh copy of the Worker: about 25 trips to the database before the first answer, ~43,000 times a week (D1
// insights, PRAGMA table_info(profiles)). Every route waited for it, /health too, so a few slow minutes of the database
// showed as "echoclip.link health: no answer in 10 s". Now each Worker version runs the setup once and writes its
// version id down; a fresh copy of the same version only reads that row. No version id (tests, wrangler dev) = the
// setup runs as before.
// 24 Dec 2026: a database that was gone for a moment made every visitor waiting here an error: the question for that row failed, the whole setup
// started, and its first failed step ended it for all of them. Now the row is asked for again, and every step of the setup gets more tries.
import { firm } from "./dbretry.js";

export const DONE_TABLE = "CREATE TABLE IF NOT EXISTS schema_done (id TEXT PRIMARY KEY, at INTEGER NOT NULL)";

export async function onceThisVersion(env, setUp, nowS = Math.floor(Date.now() / 1000), waits = [300, 1000, 2000]) {
  const id = env.CF_VERSION_METADATA && env.CF_VERSION_METADATA.id;
  const sure = firm(env);
  if (!id) return setUp(sure);
  for (let i = 0; ; i++) {
    try {
      if (await env.DB.prepare("SELECT 1 AS x FROM schema_done WHERE id = ?").bind(id).first()) return;
      break;
    } catch (e) {
      if (/no such table/i.test(String(e && e.message))) break;   // the first deploy with this code
      // no answer isn't "not set up yet": thirty more questions would only hold up a database in trouble
      if (i >= waits.length) throw e;
      await new Promise((r) => setTimeout(r, waits[i]));
    }
  }
  await setUp(sure);
  try {
    await sure.DB.prepare(DONE_TABLE).run();
    await sure.DB.batch([
      sure.DB.prepare("INSERT OR IGNORE INTO schema_done (id, at) VALUES (?, ?)").bind(id, nowS),
      sure.DB.prepare("DELETE FROM schema_done WHERE at < ?").bind(nowS - 90 * 86400),
    ]);
  } catch (e) { console.log("setup done, but not written down", e && e.message); }   // the next copy runs it once more
}

/// One piece of work for everybody on this copy of the server (the table setup), which nobody waits for longer than `wait` ms at a time.
/// What one visitor started belongs to their request: when that ends while the database doesn't answer, the work never finishes and never fails
/// either. Until 2 Jan 2027 everybody after them waited for it, so every page of that copy was an error until Cloudflare took it away (three
/// times in one night, 5 to 10 minutes each). Now the next one starts it again, and once it's done nobody waits for anybody.
export function forAll(work, wait = 4000, tries = 3) {
  let done = false, run = null;
  const begin = (env) => {
    const r = { since: Date.now() };
    // an error comes back as a word, so what is thrown while waiting can only mean that the one who started it is gone
    r.p = (async () => { try { await work(env); done = true; return {}; } catch (e) { if (run === r) run = null; return { e }; } })();
    return r;
  };
  return async (env) => {
    for (let i = 0; i < tries; i++) {
      if (done) return;
      if (!run || Date.now() - run.since >= wait) run = begin(env);
      const r = run;
      let timer;
      const late = new Promise((ok) => { timer = setTimeout(() => ok({}), Math.max(20, r.since + wait - Date.now())); });
      let said = {};
      try { said = await Promise.race([r.p, late]); } catch { if (run === r) run = null; } finally { clearTimeout(timer); }
      if (said.e) throw said.e;
    }
    if (done) return;
    throw new Error("the table setup timed out");
  };
}

/// The columns of `list` ([name, type]) a table doesn't have yet. Two fresh copies of the server can both see one missing
/// right after a deploy: the second to add it is told "duplicate column name", and that is fine - every other error isn't.
export async function addColumns(env, table, list) {
  const have = new Set(((await env.DB.prepare(`PRAGMA table_info(${table})`).all()).results || []).map((c) => c.name));
  for (const [c, type] of list) {
    if (have.has(c)) continue;
    try { await env.DB.prepare(`ALTER TABLE ${table} ADD COLUMN ${c} ${type}`).run(); }
    catch (e) { if (!/duplicate column name/i.test(String(e && e.message))) throw e; }
  }
}

/// /health/db: does the database answer within `ms`? {ok, ms} or {ok: false, why}. /health itself no longer touches
/// the database, so the uptime alert can tell "the server is down" from "the database is slow".
export async function dbCheck(ask, ms = 8000, clock = () => Date.now()) {
  const t = clock();
  let timer;
  const late = new Promise((r) => { timer = setTimeout(() => r("late"), ms); });
  try {
    if (await Promise.race([ask().then(() => "ok"), late]) === "late") return { ok: false, why: `database: no answer in ${ms / 1000} s` };
    return { ok: true, ms: clock() - t };
  } catch (e) {
    return { ok: false, why: "database: " + String((e && e.message) || e).slice(0, 100) };
  } finally {
    clearTimeout(timer);
  }
}

/// The routes that answer before the table setup. /health = the server runs ("lasso": Lasso's share links work here, Lasso
/// asks before it uploads anything); /health/db = the database answers.
export function healthRoutes({ json, migrate, LASSO_PROTOCOL }) {
  return {
    "GET /health": async () => json({ service: "echo-cloud", ok: true, lasso: LASSO_PROTOCOL }),
    "GET /health/db": async (_req, env, ctx) => {
      // the setup may have started here: it goes on when this answer is out, or everybody after it waits for nothing
      const setup = migrate(env);
      if (ctx && ctx.waitUntil) ctx.waitUntil(setup.catch(() => { /* said by the one who waits for it */ }));
      const r = await dbCheck(() => setup.then(() => env.DB.prepare("SELECT 1 AS x").first()));
      return json(r, r.ok ? 200 : 503);
    },
  };
}

const day = (s) => new Date(s * 1000).toISOString().slice(0, 10);

/// The deletes that rode along with every table setup, now in the daily job: perf rows after 180 days, used-up limits,
/// failed encoder tries after 90 days (the privacy page's times).
export async function dailyTidy(env, nowS = Math.floor(Date.now() / 1000)) {
  await env.DB.batch([
    env.DB.prepare("DELETE FROM perf WHERE day < ?").bind(day(nowS - 180 * 86400)),
    env.DB.prepare("DELETE FROM limits WHERE reset < ?").bind(nowS - 86400),
    env.DB.prepare("DELETE FROM encfail WHERE day < ?").bind(day(nowS - 90 * 86400)),
    env.DB.prepare("DELETE FROM codes WHERE expires < ?").bind(nowS - 86400),
    env.DB.prepare("DELETE FROM sessions WHERE last_seen < ?").bind(nowS - 180 * 86400),
  ]);
  // an address change nobody finished, and an alarm that neither Discord nor the mail took; both tables are only made when needed
  for (const [q, t] of [["DELETE FROM email_change WHERE expires < ?", nowS - 86400], ["DELETE FROM unsent WHERE at < ?", nowS - 30 * 86400]])
    try { await env.DB.prepare(q).bind(t).run(); } catch { /* no table yet */ }
}
