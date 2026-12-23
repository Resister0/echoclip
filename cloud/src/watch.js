// The server watching itself (7 Dec 2026, company workflow "Next: six more", items 2, 4 and 6). All three post to the
// private Discord alert channel (secret ALERT_WEBHOOK) from the daily cron, each at most once (the alerts table):
// - server errors: every answer of 500+ or a thrown error counts under "err:<route group>"; a group clearly up
//   yesterday against the week before gets a line;
// - backup drill, on the 1st of the month: the newest backups/db-<day>.json.gz is read back the way a restore would
//   read it, and checked against the live database;
// - weekly report, Mondays: installs, crash-free per version, the heaviest version, the public repos' last CI runs.

import { ALERT_TABLES, numbersOf } from "./alerts.js";
import { sturdy } from "./dbretry.js";

const day = (t) => new Date(t * 1000).toISOString().slice(0, 10);
const changed = (r) => ((r && r.meta) ? r.meta.changes : r && r.changes) > 0;

/// "POST /upload", "GET /s", "GET /update" ... - the method and the first part of the path only, so the keys stay few
export function routeGroup(method, pathname) {
  const first = String(pathname || "/").split("/").filter(Boolean)[0] || "";
  const part = /^[a-z0-9_-]{1,24}$/i.test(first) ? first.toLowerCase() : first ? "other" : "";
  return `${String(method || "GET").toUpperCase()} /${part}`;
}

/// Counts one failed answer (UTC day only). Never throws: counting must not change the answer. The count goes into the
/// same database that may just have failed, so a count that didn't work stands in the log and is tried once more after
/// `later` ms (0 = not: somebody is still waiting for the answer).
export async function countError(env, method, pathname, bump, later = 0) {
  const k = `err:${routeGroup(method, pathname)}`;
  for (const wait of later ? [0, later] : [0]) {
    if (wait) await new Promise((r) => setTimeout(r, wait));
    try { return await bump(env, k); } catch (e) { console.log(`error not counted${wait ? ", not the second time either" : ""}: ${k}`, e && e.message); }
  }
}

/// The Worker's handlers with two things around them: every route gets the database that asks a failed read again
/// (dbretry.js), and every answer of 500 or more (and anything that throws past the routes, answered with `failed(req)`)
/// is counted after the answer is made - the count can't change it.
export function watched(app, bump, failed, later = 4000) {
  return {
    async fetch(req, env0, ctx) {
      const env = sturdy(env0);
      let res;
      try {
        res = await app.fetch(req, env, ctx);
      } catch (e) {
        console.log("error", e && e.stack);
        res = failed(req);
      }
      if (res && res.status >= 500) {
        const path = new URL(req.url).pathname;
        if (ctx && ctx.waitUntil) ctx.waitUntil(countError(env, req.method, path, bump, later)); else await countError(env, req.method, path, bump);
      }
      return res;
    },
    scheduled: (event, env, ctx) => app.scheduled(event, sturdy(env), ctx),
  };
}

/// rows = [{day, k, n}] of err:* for the days before `today`; findings for yesterday: over 5 and over 3x the week's
/// daily average before it (a new kind of error with no history counts from 6)
export function errorFindings(rows, today) {
  const y = day(Date.parse(today + "T00:00:00Z") / 1000 - 86400);
  const groups = new Map();
  for (const r of rows) {
    if (r.day >= today) continue;
    const g = groups.get(r.k) || { y: 0, before: 0 };
    if (r.day === y) g.y += r.n; else g.before += r.n;
    groups.set(r.k, g);
  }
  const out = [];
  for (const [k, g] of groups) {
    const avg = g.before / 7;
    if (g.y > 5 && g.y > 3 * avg) out.push({ what: `${y} ${k}`, text: `${k.slice(4)} failed ${g.y} times (a usual day: ${avg.toFixed(1)})` });
  }
  return out.sort((a, b) => a.what.localeCompare(b.what));
}

async function once(env, ver, what, nowS) {
  await env.DB.batch(ALERT_TABLES.map((q) => env.DB.prepare(q)));
  return changed(await env.DB.prepare("INSERT OR IGNORE INTO alerts (ver, what, at) VALUES (?, ?, ?)").bind(ver, what, nowS).run());
}

async function say(env, post, username, content) {
  if (!env.ALERT_WEBHOOK) return false;
  const r = await post(env.ALERT_WEBHOOK, { method: "POST", headers: { "content-type": "application/json" },
    body: JSON.stringify({ username, content: content.slice(0, 1900), allowed_mentions: { parse: [] } }) });
  if (!r || !r.ok) console.log("watch: post failed", r && r.status);
  return !!(r && r.ok);
}

export async function runErrors(env, nowS = Math.floor(Date.now() / 1000), post = fetch) {
  const today = day(nowS);
  let rows;
  try {
    rows = (await env.DB.prepare("SELECT day, k, n FROM stats WHERE k LIKE 'err:%' AND day >= ? AND day < ?").bind(day(nowS - 8 * 86400), today).all()).results || [];
  } catch { return []; }
  const fresh = [];
  for (const f of errorFindings(rows, today)) if (await once(env, "errors", f.what, nowS)) fresh.push(f);
  if (fresh.length) await say(env, post, "Echo alerts", `**Server errors yesterday** (echo-cloud):\n${fresh.map((f) => `- ${f.text}`).join("\n")}\nLogs: \`npx wrangler tail\` in cloud/`);
  return fresh;
}

/// what a restore would find in a backup, against the live row counts: problems (empty = fine)
export function backupProblems(dump, live, madeS, nowS) {
  const out = [];
  if (!dump || typeof dump !== "object" || !dump.tables) return ["the backup can't be read"];
  const age = (nowS - madeS) / 86400;
  if (!(age < 2)) out.push(`the newest backup is ${Math.floor(age)} days old`);
  for (const [name, n] of Object.entries(live)) {
    if (name === "limits" || name === "codes") continue;
    const rows = dump.tables[name];
    if (!Array.isArray(rows)) { out.push(`table ${name} is missing in the backup`); continue; }
    // rows come and go (sessions, cleanups): only a backup with clearly less than the live table is wrong
    if (n >= 20 && rows.length < n * 0.5) out.push(`table ${name}: ${rows.length} rows in the backup, ${n} live`);
  }
  return out;
}

/// the 1st of every month (UTC) - or `force` - the newest backup is read back and checked; the result is posted
export async function runBackupDrill(env, nowS = Math.floor(Date.now() / 1000), post = fetch, force = false) {
  if (!force && new Date(nowS * 1000).getUTCDate() !== 1) return null;
  if (!force && !(await once(env, "backup", day(nowS).slice(0, 7), nowS))) return null;
  let problems = [], tables = 0, rows = 0, key = "";
  try {
    const list = await env.BUCKET.list({ prefix: "backups/db-" });
    key = list.objects.map((o) => o.key).sort().pop() || "";
    if (!key) problems = ["no backup at all in R2 (backups/)"];
    else {
      const o = await env.BUCKET.get(key);
      const text = await new Response(o.body.pipeThrough(new DecompressionStream("gzip"))).text();
      const dump = JSON.parse(text);
      const live = {};
      const names = (await env.DB.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name NOT LIKE '_cf_%'").all()).results || [];
      for (const { name } of names) live[name] = ((await env.DB.prepare(`SELECT COUNT(*) AS n FROM "${name.replace(/"/g, "")}"`).first()) || {}).n || 0;
      problems = backupProblems(dump, live, Math.floor(Date.parse(dump.made) / 1000), nowS);
      tables = Object.keys(dump.tables || {}).length;
      rows = Object.values(dump.tables || {}).reduce((a, r) => a + (Array.isArray(r) ? r.length : 0), 0);
    }
  } catch (e) {
    problems = [`reading it back failed: ${e && e.message}`];
  }
  const ok = !problems.length;
  await say(env, post, "Echo alerts", ok
    ? `**Backup drill OK**: ${key.replace("backups/", "")} reads back - ${tables} tables, ${rows} rows, nothing missing against the live database.`
    : `**Backup drill FAILED** (${key.replace("backups/", "") || "no file"}):\n${problems.map((p) => `- ${p}`).join("\n")}\nWhat to do: see the runbook`);
  return { ok, problems, tables, rows };
}

/// the public repos whose last CI run the weekly report shows (private ones would need a token)
export const REPOS = ["Resister0/echoclip", "Resister0/lasso", "Resister0/aimdot"];

export function weeklyText(r) {
  const lines = [`**Week to ${r.to}** (Echo):`];
  lines.push(`- installs: ${r.installs} (Windows ${r.inst.windows || 0}, Linux ${r.inst.linux || 0}), the week before ${r.installsBefore}`);
  for (const v of r.versions) {
    const free = v.pcs ? `${((1 - v.crashPcs / v.pcs) * 100).toFixed(1)} % crash-free` : "no PCs yet";
    lines.push(`- ${v.version}: ${v.pcs} PCs, ${free}${v.cpu ? `, ${v.cpu.toFixed(1)} % CPU, ${Math.round(v.mem)} MB in the background` : ""}`);
  }
  if (r.heaviest) lines.push(`- heaviest of these: ${r.heaviest}`);
  lines.push(`- server errors: ${r.errors}`);
  lines.push(`- CI: ${r.ci.map((c) => `${c.repo.split("/")[1]} ${c.state}`).join(", ")}`);
  return lines.join("\n");
}

/// Mondays (UTC): the week's report, once
export async function runWeekly(env, nowS = Math.floor(Date.now() / 1000), post = fetch, get = fetch, force = false) {
  if (!force && new Date(nowS * 1000).getUTCDay() !== 1) return null;
  if (!force && !(await once(env, "weekly", day(nowS), nowS))) return null;
  const since = day(nowS - 7 * 86400), before = day(nowS - 14 * 86400), to = day(nowS - 86400);
  const one = async (sql, ...v) => { try { return (await env.DB.prepare(sql).bind(...v).first()) || {}; } catch { return {}; } };
  const inst = {};
  for (const os of ["windows", "linux"]) inst[os] = (await one("SELECT SUM(n) AS n FROM stats WHERE k = ? AND day >= ? AND day < ?", `inst:${os}`, since, day(nowS))).n || 0;
  const installs = inst.windows + inst.linux;
  const installsBefore = (await one("SELECT SUM(n) AS n FROM stats WHERE k IN ('inst:windows', 'inst:linux') AND day >= ? AND day < ?", before, since)).n || 0;
  const errors = (await one("SELECT SUM(n) AS n FROM stats WHERE k LIKE 'err:%' AND day >= ? AND day < ?", since, day(nowS))).n || 0;
  let rel = [];
  try { rel = (await env.DB.prepare("SELECT version, notes, paused FROM releases ORDER BY at DESC LIMIT 20").all()).results || []; } catch { /* none */ }
  const real = rel.filter((x) => !x.paused && x.notes && !String(x.notes).trim().startsWith("#")).slice(0, 3);
  const versions = [];
  for (const x of real) versions.push({ version: x.version, ...(await numbersOf(env, x.version, since)) });
  const withCpu = versions.filter((v) => v.cpu && v.pcs >= 10);
  const heaviest = withCpu.length > 1 ? withCpu.reduce((a, b) => (b.cpu > a.cpu ? b : a)).version : "";
  const ci = [];
  for (const repo of REPOS) {
    try {
      const r = await get(`https://api.github.com/repos/${repo}/actions/runs?branch=main&per_page=1`, { headers: { "user-agent": "echo-cloud-weekly", accept: "application/vnd.github+json" } });
      const j = r && r.ok ? await r.json() : null;
      const run = j && j.workflow_runs && j.workflow_runs[0];
      ci.push({ repo, state: run ? (run.conclusion || run.status) : "?" });
    } catch { ci.push({ repo, state: "?" }); }
  }
  const report = { to, installs, inst, installsBefore, versions, heaviest, errors, ci };
  await say(env, post, "Echo weekly", weeklyText(report));
  return report;
}
