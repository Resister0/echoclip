// The night's work, in two runs half an hour apart, and a message to the alert channel when something in it went wrong.
// Cloudflare answers one run at most 10,000 questions to the database and as many to R2, and stops it after 15 minutes (the
// limits page, read 23 Dec 2026; it was 1,000 before). Until that day everything ran in one go, side by side, with two
// questions for every account: a few thousand accounts would have been the end of it, and only the log would have said so.
//   ctx.waitUntil(nightRun(event.cron, env, { first: [[name, job], ...], later: [...] }))
// A job is (env) => anything. One that throws or hangs doesn't stop the next one.
import { say, once } from "./tell.js";
import { backupKey } from "./backup.js";

/// the same times stand in wrangler.toml
export const FIRST = "23 3 * * *", LATER = "53 3 * * *";
export const MOST = 10000;                      // questions one run may ask
const ROOM = 3000;                              // from here on the jobs that go row by row stop: the rest is for the ones that ask once
const FILES = 10000, FILE_ROOM = 7000;          // the same for R2: lists, reads, writes and deletes in one run
const WARN = 5000, JOB_MS = 9 * 60 * 1000;       // the slowest job stops itself after 8 minutes
const JUMP = 50e9;                              // stored bytes more than the night before
const NIGHTS = "CREATE TABLE IF NOT EXISTS nights (part TEXT NOT NULL, day TEXT NOT NULL, asked INTEGER NOT NULL, stored INTEGER, PRIMARY KEY (part, day))";
const dayOf = (s) => new Date(s * 1000).toISOString().slice(0, 10);

/// for a job's loop: the run has done enough tonight, the rest waits for the next night (and that is said, see onePart).
/// Outside the night there's always room
export const noRoom = (env) => !!env.nightFull && env.nightFull();

/// env that counts what the database (a batch is one question, however much is in it) and R2 are asked
export function counting(env) {
  const db = env.DB, c = { asked: 0, files: 0, full: false }, room = env.NIGHT_ROOM || ROOM;   // a test makes it smaller
  const wrap = (st) => ({
    st, bind: (...v) => wrap(st.bind(...v)),
    ...Object.fromEntries(["first", "all", "run", "raw"].map((k) => [k, (...a) => { c.asked++; return st[k](...a); }])),
  });
  const DB = { real: db.real || db, prepare: (q) => wrap(db.prepare(q)), batch: (l) => { c.asked++; return db.batch(l.map((s) => s.st || s)); }, exec: (q) => { c.asked++; return db.exec(q); } };
  const b = env.BUCKET, BUCKET = b && new Proxy(b, { get: (o, k) => typeof o[k] === "function" ? (...a) => { c.files++; return o[k](...a); } : o[k] });
  const nightFull = () => { const yes = c.asked >= room || c.files >= FILE_ROOM; c.full = c.full || yes; return yes; };
  return { env: Object.create(env, { DB: { value: DB, enumerable: true }, BUCKET: { value: BUCKET, enumerable: true }, nightFull: { value: nightFull } }), asked: () => c.asked, files: () => c.files, full: () => c.full };
}

/// an error's text without anybody in it: no address, no long id
export const plainError = (e) => String((e && e.message) || e || "no reason given").replace(/\S+@\S+/g, "(address)").replace(/[A-Za-z0-9_/-]{16,}/g, "(id)").replace(/\s+/g, " ").trim().slice(0, 160);

function inTime(work, ms) {
  let t;
  const late = new Promise((_, no) => { t = setTimeout(() => no(new Error(`not done after ${Math.round(ms / 60000)} minutes`)), ms); });
  return Promise.race([work, late]).finally(() => clearTimeout(t));
}

/// One after the other: [{ name, error }] of the ones that failed, { name, more } of the ones that had more to do than one night takes
export async function runJobs(env, jobs, ms = JOB_MS) {
  const bad = [];
  for (const [name, job, o = {}] of jobs) {
    try {
      const r = await inTime(Promise.resolve().then(() => job(env)), ms);
      if (r && r.more) bad.push({ name, more: String(r.more) });
    } catch (e) {
      console.log(`night: ${name} failed`, e && e.stack);
      if (!o.quiet) bad.push({ name, error: plainError(e) });   // quiet = another website didn't answer, the next night asks again
    }
  }
  return bad;
}

/// What the two runs find out about each other: did the one before finish, is there a backup, did the space jump
async function lookBack(env, part, nowS) {
  const out = [], today = dayOf(nowS), yesterday = dayOf(nowS - 86400);
  const has = async (p, day) => !!(await env.DB.prepare("SELECT 1 AS x FROM nights WHERE part = ? AND day = ?").bind(p, day).first());
  const any = async (p) => !!(await env.DB.prepare("SELECT 1 AS x FROM nights WHERE part = ? AND day < ?").bind(p, today).first());
  let stored = null;
  if (part === "first") {
    if ((await any("later")) && !(await has("later", yesterday))) out.push("last night's second run (deleted clips, cheaper storage, alerts) never finished");
  } else {
    if (!(await has("first", today))) out.push("tonight's first run (clean-up, backup, plans) didn't finish");
    if (!(await env.BUCKET.head(backupKey(today)))) out.push(`no backup of the database for ${today}`);
    stored = Number(((await env.DB.prepare("SELECT SUM(used_bytes) AS n FROM users").first()) || {}).n || 0);
    const was = await env.DB.prepare("SELECT stored FROM nights WHERE part = 'later' AND day < ? AND stored IS NOT NULL ORDER BY day DESC LIMIT 1").bind(today).first();
    if (was && stored - was.stored > JUMP) out.push(`stored clips grew by ${Math.round((stored - was.stored) / 1e9)} GB since the last night (now ${Math.round(stored / 1e9)} GB)`);
  }
  return { out, stored };
}

async function onePart(env0, part, jobs, nowS, post) {
  const c = counting(env0), env = c.env;
  try { await env.DB.prepare(NIGHTS).run(); } catch (e) { console.log("night: no table", e && e.message); }
  const bad = (await runJobs(env, jobs)).map((b) => b.more ? `${b.name}: ${b.more}` : `${b.name} failed: ${b.error}`);
  let stored = null;
  try {
    const l = await lookBack(env, part, nowS);
    bad.push(...l.out); stored = l.stored;
  } catch (e) { bad.push(`looking back at the night failed: ${plainError(e)}`); }
  const asked = c.asked(), files = c.files();
  if (c.full()) bad.push(`the ${part} run had more to do than fits in one night, the rest waits for the next`);
  if (asked >= WARN) bad.push(`the ${part} run asked the database ${asked} questions, at ${MOST} Cloudflare stops it`);
  if (files >= FILES * 0.8) bad.push(`the ${part} run asked the file store ${files} times, at ${FILES} Cloudflare stops it`);
  console.log(`night: ${part} run, ${asked} questions, ${files} file calls, ${bad.length} problems`);
  try {
    if (bad.length) await say(env, post, "Echo alerts", `**Night jobs** (echo-cloud):\n${bad.map((b) => `- ${b}`).join("\n")}`);
  } catch (e) { console.log("night: message not sent", e && e.message); }
  // only now: a run that was cut off before this leaves no row, and the next one says so
  try {
    await env.DB.batch([
      env.DB.prepare("INSERT OR REPLACE INTO nights (part, day, asked, stored) VALUES (?, ?, ?, ?)").bind(part, dayOf(nowS), asked, stored),
      env.DB.prepare("DELETE FROM nights WHERE day < ?").bind(dayOf(nowS - 60 * 86400)),
    ]);
  } catch (e) { console.log("night: not written down", e && e.message); }
  return { part, asked, bad };
}

/// cron = which of the two times it is; none (a test server) = both, one after the other
export async function nightRun(cron, env, jobs, { nowS = Math.floor(Date.now() / 1000), post = fetch } = {}) {
  const out = [];
  for (const part of cron === LATER ? ["later"] : cron === FIRST ? ["first"] : ["first", "later"]) out.push(await onePart(env, part, jobs[part], nowS, post));
  return out;
}

/// Sign-in mails: said once a day when most of them are gone, and once when somebody didn't get one.
/// refused = "" | "new" (the share for new accounts is used up, everybody else still gets theirs) | "all" | "sender" (the mail
/// service didn't take it: too many wrong addresses, its own limit, an old key)
export async function mailWatch(env, most, refused, { nowS = Math.floor(Date.now() / 1000), post = fetch } = {}) {
  try {
    const n = refused ? 0 : Number(((await env.DB.prepare("SELECT n FROM limits WHERE k = 'mail:all'").first()) || {}).n || 0);
    if (!refused && n < Math.ceil(most * 0.7)) return false;
    if (!(await once(env, "mail", `${dayOf(nowS)} ${refused || "most"}`, nowS))) return false;
    if (refused === "sender") return await say(env, post, "Echo alerts", "**Sign-in mails**: Resend didn't take one, so somebody got no code (Discord sign-in still works). Why: resend.com > Emails and > Metrics.");
    return await say(env, post, "Echo alerts", refused
      ? `**Sign-in mails**: today's ${refused === "new" ? "share for new accounts is" : "are all"} used up, somebody didn't get one.`
      : `**Sign-in mails**: ${n} of today's ${most} are used.`);
  } catch (e) { console.log("mail watch:", e && e.message); return false; }
}
