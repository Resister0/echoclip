// Version alerts (7 Dec 2026, standards A1 / R7): once a day the newest real release is compared with the one before
// it over the last 7 days, and so are the ones from the days before it (two Stables within a day were never looked at) - PCs that crashed (Echo 2.0.48+ says so in its next update check), crash logs sent,
// PCs whose recorder had encoder failures, clips that couldn't be saved and recordings that couldn't start, memory and CPU while recording in the background. When it is clearly worse,
// or below the crash-free target, one message goes to the private Discord alert channel (secret ALERT_WEBHOOK).
// Each finding is sent once per version.

import { once, say } from "./tell.js";

export const CRASH_FREE_TARGET = 0.995;
const MIN_PCS = 30;
const LOOK_DAYS = 5, LOOK_MOST = 6;   // older ones have only the PCs left that never update: no fair comparison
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
  // reports of errors (a PC sends each one once a day, five at most, so different PCs have to say it). 2.0.53 couldn't save AV1
  // clips for two versions and nothing said so
  for (const [k, words] of [["saveErrs", "clips that couldn't be saved"], ["recordErrs", "recordings that couldn't start"]]) {
    const n = rate(cur, k), was = rate(prev, k);
    if (cur[k] >= 5 && cur[k + "Pcs"] >= 3 && n > was * 2 && n - was > 0.01)
      out.push({ what: k, text: `${words}: ${cur[k]} reports from ${cur.pcs} PCs, was ${prev[k]} from ${prev.pcs}` });
  }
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
  // pcs = kinds of PC (system + graphics card): the reports have no number for a PC, on purpose
  const errs = async (kind) => { const r = await one("SELECT SUM(n) AS n, COUNT(DISTINCT sys || '|' || gpu) AS pcs FROM errrep WHERE ver = ? AND day >= ? AND kind = ?", ver, since, kind); return [r.n || 0, r.pcs || 0]; };
  const [[saveErrs, saveErrsPcs], [recordErrs, recordErrsPcs]] = [await errs("save"), await errs("record")];
  const p = await one("SELECT SUM(m * n) * 1.0 / SUM(n) AS m, SUM(c * n) * 1.0 / SUM(n) AS c FROM perf WHERE ver = ? AND day >= ? AND state = 'tray' AND m IS NOT NULL AND n > 0", ver, since);
  return { pcs, crashPcs, crashLogs, encPcs, saveErrs, saveErrsPcs, recordErrs, recordErrsPcs, mem: p.m || 0, cpu: p.c || 0 };
}

/// the cron's part: compare, keep what was said, post the new findings. Returns what was posted (for tests).
export async function runAlerts(env, nowS = Math.floor(Date.now() / 1000), post = fetch) {
  let rel;
  try {
    rel = (await env.DB.prepare("SELECT version, notes, at, paused FROM releases ORDER BY at DESC LIMIT 20").all()).results || [];
  } catch { return []; }
  const real = rel.filter((r) => !r.paused && r.notes && !String(r.notes).trim().startsWith("#"));
  const since = day(nowS - 7 * 86400), all = [], known = new Map();
  const numbers = async (v) => { if (!known.has(v)) known.set(v, await numbersOf(env, v, since)); return known.get(v); };
  for (const [i, r] of real.slice(0, LOOK_MOST).entries()) {
    if (nowS - r.at < 86400) continue;                       // the first hours are the ones that update first
    if (i > 0 && nowS - r.at > LOOK_DAYS * 86400) break;     // the newest one is always looked at
    const cur = await numbers(r.version);
    if (cur.pcs < MIN_PCS) continue;
    // the last one before it that enough people had
    let prev = null, was = null;
    for (const p of real.slice(i + 1, i + 5)) { const n = await numbers(p.version); if (n.pcs >= MIN_PCS) { prev = n; was = p.version; break; } }
    const fresh = [];
    for (const f of judge(cur, prev)) if (await once(env, r.version, f.what, nowS)) fresh.push(f);
    if (!fresh.length) continue;
    all.push(...fresh);
    await say(env, post, "Echo alerts", `**Echo ${r.version}** ${was ? `looks worse than ${was} (last 7 days, ${cur.pcs} / ${prev.pcs} PCs)` : `(last 7 days, ${cur.pcs} PCs)`}:\n`
      + fresh.map((f) => `- ${f.text}`).join("\n") + (i === 0 ? "\nAdmin page: https://sonela.app/admin - pause the release there if it has to stop." : `\nIt isn't the newest any more: is this still so in ${real[0].version}?`));
  }
  return all;
}
