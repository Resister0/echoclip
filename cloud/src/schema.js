// Table setup once per deploy, a database check for the uptime watch, and the daily tidy (18 Dec 2026).
//
// The table setup (migrate in index.js: CREATE TABLE IF NOT EXISTS ..., PRAGMA table_info + ALTER for new columns) ran
// on every fresh copy of the Worker: about 25 trips to the database before the first answer, ~43,000 times a week (D1
// insights, PRAGMA table_info(profiles)). Every route waited for it, /health too, so a few slow minutes of the database
// showed as "echoclip.link health: no answer in 10 s". Now each Worker version runs the setup once and writes its
// version id down; a fresh copy of the same version only reads that row. No version id (tests, wrangler dev) = the
// setup runs as before.

export const DONE_TABLE = "CREATE TABLE IF NOT EXISTS schema_done (id TEXT PRIMARY KEY, at INTEGER NOT NULL)";

export async function onceThisVersion(env, setUp, nowS = Math.floor(Date.now() / 1000)) {
  const id = env.CF_VERSION_METADATA && env.CF_VERSION_METADATA.id;
  if (!id) return setUp();
  try {
    if (await env.DB.prepare("SELECT 1 AS x FROM schema_done WHERE id = ?").bind(id).first()) return;
  } catch { /* no table yet: the first deploy with this code */ }
  await setUp();
  await env.DB.prepare(DONE_TABLE).run();
  await env.DB.batch([
    env.DB.prepare("INSERT OR IGNORE INTO schema_done (id, at) VALUES (?, ?)").bind(id, nowS),
    env.DB.prepare("DELETE FROM schema_done WHERE at < ?").bind(nowS - 90 * 86400),
  ]);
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
    "GET /health/db": async (_req, env) => {
      const r = await dbCheck(() => migrate(env).then(() => env.DB.prepare("SELECT 1 AS x").first()));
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
  ]);
}
