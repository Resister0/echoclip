// Version alerts (7 Dec 2026, standards A1 / R7): once a day the newest real release is compared with the one before
// it over the last 7 days - PCs that crashed (Echo 2.0.48+ says so in its next update check), crash logs sent,
// PCs whose recorder had encoder failures, memory and CPU while recording in the background. When it is clearly worse,
// or below the crash-free target, one message goes to the private Discord alert channel (secret ALERT_WEBHOOK).
// Each finding is sent once per version.

export const ALERT_TABLES = ["CREATE TABLE IF NOT EXISTS alerts (ver TEXT NOT NULL, what TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (ver, what))"];
export const CRASH_FREE_TARGET = 0.995;
const MIN_PCS = 30;
const pct = (x) => `${(x * 100).toFixed(1)} %`;

/// what is clearly worse in `cur` than in `prev`: [{what, text}]. Few PCs = nothing (one bad PC isn't a trend).
export function judge(cur, prev) {
  const out = [];
  if (!cur || cur.pcs < MIN_PCS) return out;
  const rate = (o, k) => (o && o.pcs ? o[k] / o.pcs : 0);
  const crash = rate(cur, "crashPcs");
  if (cur.crashPcs >= 2 && 1 - crash < CRASH_FREE_TARGET)
    out.push({ what: "crash-target", text: `crash-free ${pct(1 - crash)} of ${cur.pcs} PCs (target ${pct(CRASH_FREE_TARGET)})` });
  const okPrev = prev && prev.pcs >= MIN_PCS;
  if (!okPrev) return out;
  const was = rate(prev, "crashPcs");
  if (cur.crashPcs >= 3 && crash > was * 1.5 + 0.002)
    out.push({ what: "crash", text: `PCs that crashed ${pct(crash)}, was ${pct(was)}` });
  const logs = rate(cur, "crashLogs"), logsWas = rate(prev, "crashLogs");
  if (cur.crashLogs >= 3 && logs > logsWas * 2 + 0.002)
    out.push({ what: "crash-logs", text: `crash logs sent per PC ${pct(logs)}, was ${pct(logsWas)}` });
  const enc = rate(cur, "encPcs"), encWas = rate(prev, "encPcs");
  if (cur.encPcs >= 3 && enc > encWas * 1.5 && enc - encWas > 0.02)
    out.push({ what: "encoder", text: `PCs with encoder failures ${pct(enc)}, was ${pct(encWas)}` });
  if (cur.mem && prev.mem && cur.mem > prev.mem * 1.1)
    out.push({ what: "memory", text: `memory while recording in the background +${Math.round((cur.mem / prev.mem - 1) * 100)} % (${Math.round(cur.mem)} MB, was ${Math.round(prev.mem)} MB)` });
  if (cur.cpu && prev.cpu && cur.cpu > prev.cpu * 1.25 && cur.cpu - prev.cpu >= 3)
    out.push({ what: "cpu", text: `CPU while recording in the background +${Math.round((cur.cpu / prev.cpu - 1) * 100)} %` });
  return out;
}

/// the update check's cr=1 (Echo 2.0.48+, once after a crash): "crashpc:<os>:<version>" for today. At most 3 a day per
/// network, so a script can't make a version look broken.
export async function countCrash(req, env, os, version, { bump, allow, netOf }) {
  if (!["windows", "linux"].includes(os) || !/^\d{1,3}\.\d{1,3}\.\d{1,4}([-.][0-9a-z.]{1,20})?$/.test(String(version))) return;
  if (!(await allow(env, `crashpc:${netOf(req)}`, 3, 86400))) return;
  await bump(env, `crashpc:${os}:${version}`);
}

const day = (t) => new Date(t * 1000).toISOString().slice(0, 10);

/// the numbers of one version over the days from `since` (UTC tables)
export async function numbersOf(env, ver, since) {
  const one = async (sql, ...v) => {
    try { return (await env.DB.prepare(sql).bind(...v).first()) || {}; } catch { return {}; }
  };
  const keys = (p) => ["windows", "linux"].map((os) => `${p}:${os}:${ver}`);
  const [a, b] = keys("crashpc"), [c, d] = keys("crash");
  const pcs = (await one("SELECT COUNT(DISTINCT h) AS n FROM upc WHERE ver = ? AND day >= ?", ver, since)).n || 0;
  const crashPcs = (await one("SELECT SUM(n) AS n FROM stats WHERE day >= ? AND k IN (?, ?)", since, a, b)).n || 0;
  const crashLogs = (await one("SELECT SUM(n) AS n FROM stats WHERE day >= ? AND k IN (?, ?)", since, c, d)).n || 0;
  const encPcs = (await one("SELECT COUNT(DISTINCT h) AS n FROM encfail WHERE ver = ? AND day >= ?", ver, since)).n || 0;
  const p = await one("SELECT SUM(m * n) * 1.0 / SUM(n) AS m, SUM(c * n) * 1.0 / SUM(n) AS c FROM perf WHERE ver = ? AND day >= ? AND state = 'tray' AND m IS NOT NULL AND n > 0", ver, since);
  return { pcs, crashPcs, crashLogs, encPcs, mem: p.m || 0, cpu: p.c || 0 };
}

/// the cron's part: compare, keep what was said, post the new findings. Returns what was posted (for tests).
export async function runAlerts(env, nowS = Math.floor(Date.now() / 1000), post = fetch) {
  let rel;
  try {
    rel = (await env.DB.prepare("SELECT version, notes, at, paused FROM releases ORDER BY at DESC LIMIT 20").all()).results || [];
  } catch { return []; }
  const real = rel.filter((r) => !r.paused && r.notes && !String(r.notes).trim().startsWith("#"));
  if (real.length < 2 || nowS - real[0].at < 86400) return [];
  const since = day(nowS - 7 * 86400);
  const cur = await numbersOf(env, real[0].version, since), prev = await numbersOf(env, real[1].version, since);
  const found = judge(cur, prev);
  if (!found.length) return [];
  await env.DB.batch(ALERT_TABLES.map((q) => env.DB.prepare(q)));
  const fresh = [];
  for (const f of found) {
    const r = await env.DB.prepare("INSERT OR IGNORE INTO alerts (ver, what, at) VALUES (?, ?, ?)").bind(real[0].version, f.what, nowS).run();
    if (((r && r.meta) ? r.meta.changes : r && r.changes) > 0) fresh.push(f);
  }
  if (!fresh.length || !env.ALERT_WEBHOOK) return fresh;
  const content = `**Echo ${real[0].version}** looks worse than ${real[1].version} (last 7 days, ${cur.pcs} / ${prev.pcs} PCs):\n`
    + fresh.map((f) => `- ${f.text}`).join("\n") + "\nAdmin page: https://sonela.app/admin - pause the release there if it has to stop.";
  const r = await post(env.ALERT_WEBHOOK, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ username: "Echo alerts", content, allowed_mentions: { parse: [] } }) });
  if (!r || !r.ok) console.log("alerts: post failed", r && r.status);
  return fresh;
}
