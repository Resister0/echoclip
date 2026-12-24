// Reads from the database get another chance. D1 now and then answers one question with an error that is over a moment
// later (the database moved, restarted, or the line to it broke); until 22 Dec 2026 one such answer was enough to turn a
// whole page into an error. Only questions that change nothing are asked again: a write may have gone through although an
// error came back. An overloaded or timed out database isn't asked again either, more questions make that worse.
//   env = sturdy(env);  then ask as always: first / all / raw / run / batch

/// the short-lived errors, as Cloudflare lists them, and two its list misses ("internal error", seen by others in Dec 2026)
const SHORT = /network connection lost|reset because its code was updated|storage caused object to be reset|internal error|cannot resolve d1|replica disconnected/i;
const NEVER = /overloaded|timeout|timed out|exceeded/i;
export function shortLived(e) {
  const t = `${(e && e.message) || e} ${(e && e.cause && e.cause.message) || ""}`;
  return SHORT.test(t) && !NEVER.test(t);
}

/// does this SQL only read? Anything not clearly a read counts as a write
export function onlyReads(sql) {
  const q = String(sql || "").replace(/^(\s|--[^\n]*(\n|$)|\/\*[^]*?\*\/)+/, "");
  if (/;\s*\S/.test(q)) return false;
  return /^(select|explain)\b/i.test(q) || (/^with\b/i.test(q) && !/\b(insert|update|delete|replace)\b/i.test(q));
}

const WAITS = [50, 200, 900];
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
/// asks; after a short-lived error up to three more times, about 50, 200 and 900 ms later (never quite the same, so that many
/// requests that failed together don't come back together). reads() is only looked at after an error
export async function again(ask, reads) {
  for (let i = 0; ; i++) {
    try { return await ask(); } catch (e) {
      if (i >= WAITS.length || !shortLived(e) || !reads()) throw e;
      console.log(`database: read asked again (${i + 1})`, e.message);
      await pause(WAITS[i] * (0.5 + Math.random()));
    }
  }
}

class Asked {
  constructor(st, sql) { this.st = st; this.sql = sql; }
  bind(...v) { return new Asked(this.st.bind(...v), this.sql); }
  first(...a) { return again(() => this.st.first(...a), () => onlyReads(this.sql)); }
  all(...a) { return again(() => this.st.all(...a), () => onlyReads(this.sql)); }
  raw(...a) { return again(() => this.st.raw(...a), () => onlyReads(this.sql)); }
  run(...a) { return again(() => this.st.run(...a), () => onlyReads(this.sql)); }
}

// One of these per database and not one per request: other modules remember things by env.DB ("the tables are made",
// the kept Community page) and would start over with every visitor. It keeps nothing of a request itself.
const made = new WeakMap(), ours = new WeakMap();
const yes = () => true;
class Firm {
  constructor(st) { this.st = st; }
  bind(...v) { return new Firm(this.st.bind(...v)); }
  first(...a) { return again(() => this.st.first(...a), yes); }
  all(...a) { return again(() => this.st.all(...a), yes); }
  run(...a) { return again(() => this.st.run(...a), yes); }
}
/// env whose database asks everything again after a short-lived error, writes too. Only for the table setup, where every step may run twice
/// (IF NOT EXISTS, a column that is there already, an UPDATE that finds nothing left to do)
export function firm(env) {
  const db = dbKey(env), d = { prepare: (sql) => new Firm(db.prepare(sql)), batch: (list) => again(() => db.batch(list.map((s) => (s instanceof Firm ? s.st : s))), yes), exec: (sql) => db.exec(sql) };
  ours.set(d, db);
  return Object.create(env, { DB: { value: d, enumerable: true } });
}
function dbOf(db) {
  let d = made.get(db);
  if (d) return d;
  d = {
    prepare: (sql) => new Asked(db.prepare(sql), sql),
    // the database gets its own statements back. A batch is asked again only when every part of it reads
    batch: (list) => again(() => db.batch(list.map((s) => (s instanceof Asked ? s.st : s))), () => list.every((s) => s instanceof Asked && onlyReads(s.sql))),
    exec: (sql) => db.exec(sql),
  };
  made.set(db, d); ours.set(d, db);
  return d;
}

/// the database itself, under this wrapper and under together.js's: what is remembered per database hangs on this one,
/// so it is found again whichever way somebody came
export function dbKey(env) {
  const d = (env.DB && env.DB.real) || env.DB;
  return ours.get(d) || d;
}

/// env with that database in it; everything else of env stays as it is
export function sturdy(env) {
  if (!env || !env.DB || ours.has(env.DB)) return env;
  return Object.create(env, { DB: { value: dbOf(env.DB), enumerable: true } });
}
