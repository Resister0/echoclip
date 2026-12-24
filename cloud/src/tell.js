// Messages to the private Discord alert channel (secret ALERT_WEBHOOK), and what happens when Discord doesn't take one. Until
// 23 Dec 2026 such a message was only a line in the log, and it already counted as said: a failed backup check or a bad version
// would have looked like a quiet day. Now it waits in the table `unsent`, both runs of the night try again, and what is still
// there after half a day goes to the support address by mail (the webhook or its channel is gone then).

const TABLES = ["CREATE TABLE IF NOT EXISTS alerts (ver TEXT NOT NULL, what TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (ver, what))"];
const UNSENT = "CREATE TABLE IF NOT EXISTS unsent (id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, username TEXT NOT NULL, content TEXT NOT NULL)";
const MAIL_AFTER = 12 * 3600, KEEP = 50;
const changed = (r) => ((r && r.meta) ? r.meta.changes : r && r.changes) > 0;

/// true the first time only
export async function once(env, ver, what, nowS) {
  await env.DB.batch(TABLES.map((q) => env.DB.prepare(q)));
  return changed(await env.DB.prepare("INSERT OR IGNORE INTO alerts (ver, what, at) VALUES (?, ?, ?)").bind(ver, what, nowS).run());
}

/// was it once() already
export async function had(env, ver, what) {
  await env.DB.batch(TABLES.map((q) => env.DB.prepare(q)));
  return !!(await env.DB.prepare("SELECT 1 AS x FROM alerts WHERE ver = ? AND what = ?").bind(ver, what).first());
}

async function toDiscord(env, post, username, content) {
  let r = null;
  try {
    r = await post(env.ALERT_WEBHOOK, { method: "POST", headers: { "content-type": "application/json" },
      body: JSON.stringify({ username, content: content.slice(0, 1900), allowed_mentions: { parse: [] } }) });
  } catch (e) { console.log("alert: no answer", e && e.message); }
  if (!r || !r.ok) console.log("alert: not taken", r && r.status);
  return !!(r && r.ok);
}

/// true = Discord has it. Never throws: a job isn't broken because its message didn't get out
export async function say(env, post, username, content) {
  if (!env.ALERT_WEBHOOK) return false;
  if (await toDiscord(env, post, username, content)) return true;
  try {
    await env.DB.prepare(UNSENT).run();
    await env.DB.prepare("INSERT INTO unsent (at, username, content) VALUES (?, ?, ?)").bind(Math.floor(Date.now() / 1000), username, content.slice(0, 1900)).run();
  } catch (e) { console.log("alert: not kept either", e && e.message); }
  return false;
}

/// What still waits, oldest first. mail = (subject, text) => true when it went out
export async function sendWaiting(env, mail, { nowS = Math.floor(Date.now() / 1000), post = fetch } = {}) {
  if (!env.ALERT_WEBHOOK) return { sent: 0, mailed: 0 };
  await env.DB.prepare(UNSENT).run();
  const rows = (await env.DB.prepare(`SELECT * FROM unsent ORDER BY id LIMIT ${KEEP}`).all()).results || [];
  const gone = async (list) => { if (list.length) await env.DB.prepare(`DELETE FROM unsent WHERE id IN (${list.map(() => "?").join(",")})`).bind(...list.map((r) => r.id)).run(); };
  const done = [];
  for (const r of rows) {
    if (!(await toDiscord(env, post, r.username, `(from ${new Date(r.at * 1000).toISOString().slice(0, 16).replace("T", " ")} UTC, sent late)\n${r.content}`))) break;
    done.push(r);
  }
  await gone(done);
  const old = rows.slice(done.length).filter((r) => r.at < nowS - MAIL_AFTER);
  let mailed = 0;
  if (old.length && await mail("Echo: the alert channel doesn't take messages", `Discord refused these. Is the webhook or its channel gone? A new address goes in with: npx wrangler secret put ALERT_WEBHOOK (in cloud/, and in the sonela.app folder)\n\n${old.map((r) => r.content).join("\n\n")}`)) {
    await gone(old);
    mailed = old.length;
  }
  return { sent: done.length, mailed };
}
