// New free accounts from one network (10 Dec 2026). Someone made three Gmail inboxes and three Echo Cloud accounts in
// three minutes, for three times the free storage (the terms say one free account per person). Two parts:
// - guard: 3 new accounts per network a day already (index.js / discordauth.js, limits table); on top of that at most
//   NEW_ACCOUNTS_PER_MONTH (5) in 30 days, so the same person can't come back for three more every day
// - watch: 3 or more new accounts from one network in 7 days show on the admin page (Overview > Needs attention, with
//   their emails) and go once to the private alert channel (ALERT_WEBHOOK) from the daily cron
// The network is never kept as it is: only an HMAC of it with ADMIN_KEY, deleted after 30 days (privacy page).

export const NEWACC_TABLES = [
  "CREATE TABLE IF NOT EXISTS newacc (user_id TEXT PRIMARY KEY, net TEXT NOT NULL, at INTEGER NOT NULL)",
  "CREATE INDEX IF NOT EXISTS newacc_net ON newacc (net, at)",
];
const DAY = 86400, KEEP = 30 * DAY, WATCH = 7 * DAY, CLUSTER = 3;
const now = () => Math.floor(Date.now() / 1000);

/// the network as kept: HMAC with ADMIN_KEY, so the table can't be read back into addresses
export async function netKey(env, net) {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(String(env.ADMIN_KEY || "echo-newacc")), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const sig = new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(String(net))));
  return [...sig.slice(0, 12)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function tables(env) {
  await env.DB.batch(NEWACC_TABLES.map((q) => env.DB.prepare(q)));
}

/// why this network can't make another free account this month, or ""
export async function monthProblem(env, net, t = now()) {
  await tables(env);
  const max = Number(env.NEW_ACCOUNTS_PER_MONTH || 5);
  const r = await env.DB.prepare("SELECT COUNT(*) AS n FROM newacc WHERE net = ? AND at > ?").bind(await netKey(env, net), t - KEEP).first();
  return (r && r.n) >= max ? "Too many new Echo Cloud accounts from this network this month - sign in to the account you have, or write to support@echoclip.link" : "";
}

/// a new account was made from `net`: keep it 30 days (older rows go at the same time)
export async function noteNew(env, net, userId, t = now()) {
  await tables(env);
  await env.DB.batch([
    env.DB.prepare("INSERT OR REPLACE INTO newacc (user_id, net, at) VALUES (?, ?, ?)").bind(userId, await netKey(env, net), t),
    env.DB.prepare("DELETE FROM newacc WHERE at < ?").bind(t - KEEP),
  ]);
}

/// networks with 3+ new accounts in the last 7 days: [{key, at, emails}] - accounts deleted since are left out
export async function clusters(env, t = now()) {
  await tables(env);
  const rows = (await env.DB.prepare(`SELECT n.net, n.at, u.email FROM newacc n JOIN users u ON u.id = n.user_id
    WHERE n.at > ? ORDER BY n.at`).bind(t - WATCH).all()).results || [];
  const by = new Map();
  for (const r of rows) (by.get(r.net) || by.set(r.net, []).get(r.net)).push(r);
  return [...by.values()].filter((g) => g.length >= CLUSTER)
    .map((g) => ({ key: `${g[0].net}:${g[0].at}`, at: g[g.length - 1].at, emails: g.map((r) => r.email) }))
    .sort((a, b) => b.at - a.at);
}

/// the cron's part: each new cluster once to the alert channel. Returns what was posted (for tests).
export async function runNewAccWatch(env, t = now(), post = fetch) {
  const found = await clusters(env, t);
  if (!found.length) return [];
  await env.DB.prepare("CREATE TABLE IF NOT EXISTS alerts (ver TEXT NOT NULL, what TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (ver, what))").run();
  const fresh = [];
  for (const c of found) {
    const r = await env.DB.prepare("INSERT OR IGNORE INTO alerts (ver, what, at) VALUES ('newacc', ?, ?)").bind(c.key, t).run();
    if (((r && r.meta) ? r.meta.changes : r && r.changes) > 0) fresh.push(c);
  }
  if (!fresh.length || !env.ALERT_WEBHOOK) return fresh;
  const content = fresh.map((c) => `**${c.emails.length} new Echo Cloud accounts from one network** in 7 days: ${c.emails.join(", ")}`).join("\n")
    + "\nOne free account per person - admin page > People to look or remove: https://sonela.app/admin#people";
  const r = await post(env.ALERT_WEBHOOK, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ username: "Echo alerts", content, allowed_mentions: { parse: [] } }) });
  if (!r || !r.ok) console.log("newacc watch: post failed", r && r.status);
  return fresh;
}
