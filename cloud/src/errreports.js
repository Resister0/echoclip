// Serious errors Echo tells about by itself (errsend.rs in the app): it couldn't record, save a clip or start its player,
// or it crashed. POST /app/error (open, no account) adds one to a row per day, error, version, system and graphics card;
// the admin page shows them grouped. No install number, address or account is kept. Rows go after 90 days.
// One short cleaned line per error, never a log.

export const ERR_TABLES = [`CREATE TABLE IF NOT EXISTS errrep (day TEXT NOT NULL, kind TEXT NOT NULL, err TEXT NOT NULL, ver TEXT NOT NULL,
  os TEXT NOT NULL, sys TEXT NOT NULL, gpu TEXT NOT NULL, n INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (day, kind, err, ver, os, sys, gpu))`];
export const KINDS = ["record", "save", "player", "crash"];

const DAY = 86400;
const dayOf = (s) => new Date(s * 1000).toISOString().slice(0, 10);
const line = (x, n) => String(x == null ? "" : x).replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim().slice(0, n);

/// the app takes folders and names out; an old or changed app might not, so it happens here again
export const clean = (x, most = 400) => line(x, 2000)
  .replace(/(?:[A-Za-z]:\\|\\\\|~\/|\/(?:home|Users|tmp|run|var|mnt|media)\/)[^"'|:]*?(?=\s[-|(]|["'|:]|$)/g, "<path>")
  .replace(/[^\s@]+@[^\s@]+\.[a-z]{2,}/gi, "<email>").replace(/\b\d{1,3}(?:\.\d{1,3}){3}\b/g, "<ip>").slice(0, most);

/// a report worth keeping, or null
export function report(j) {
  const r = { kind: String((j && j.kind) || ""), err: clean(j && j.err), ver: line(j && j.v, 30), os: String((j && j.os) || ""), sys: line(j && j.sys, 60), gpu: line(j && j.gpu, 80) };
  if (!KINDS.includes(r.kind) || !["windows", "linux"].includes(r.os) || !r.err) return null;
  return /^[1-9]\d?\.\d{1,3}\.\d{1,4}(-(beta|dev)\.\d{1,4})?$/.test(r.ver) ? r : null;
}

/// the rows of the last 7 days as errors: the same words in any version or on any card are one. `by` = the same per version, so the page can
/// show what the newest one does with its own systems and cards
export function grouped(rows) {
  const by = new Map();
  for (const r of rows) {
    const k = `${r.kind}|${r.err}`, g = by.get(k) || { kind: r.kind, err: r.err, n: 0, vers: {}, os: {}, gpus: {}, last: "", by: {} };
    const b = g.by[r.ver] || (g.by[r.ver] = { os: {}, gpus: {}, last: "" });
    g.n += r.n;
    for (const [m, v] of [[g.vers, r.ver], [g.os, r.sys || r.os], [g.gpus, r.gpu || "unknown"], [b.os, r.sys || r.os], [b.gpus, r.gpu || "unknown"]]) m[v] = (m[v] || 0) + r.n;
    for (const x of [g, b]) if (r.day > x.last) x.last = r.day;
    by.set(k, g);
  }
  return [...by.values()].sort((a, b) => b.n - a.n || (a.last < b.last ? 1 : -1)).slice(0, 200); // 60 was full of one-time errors of old versions, and the newest one's fell off the end
}

export async function errorList(env, nowS = Math.floor(Date.now() / 1000)) {
  const rows = ((await env.DB.prepare("SELECT day, kind, err, ver, os, sys, gpu, n FROM errrep WHERE day >= ? ORDER BY day DESC LIMIT 3000").bind(dayOf(nowS - 6 * DAY)).all()).results) || [];
  return grouped(rows);
}

export function errorRoutes({ json, fail, allow, netOf }) {
  return {
    "POST /app/error": async (req, env) => {
      const t = Math.floor(Date.now() / 1000);
      if (Number(req.headers.get("content-length") || 0) > 4096) return fail("Too long", 413);
      if (!(await allow(env, `apperr:${netOf(req)}`, 20, DAY))) return fail("Enough for today", 429);
      let j = null;
      try { j = JSON.parse((await req.text()).slice(0, 4096)); } catch { /* refused below */ }
      const r = report(j);
      if (!r) return fail("Not an error report", 400);
      await env.DB.batch([
        env.DB.prepare("INSERT INTO errrep (day, kind, err, ver, os, sys, gpu, n) VALUES (?, ?, ?, ?, ?, ?, ?, 1) ON CONFLICT DO UPDATE SET n = n + 1").bind(dayOf(t), r.kind, r.err, r.ver, r.os, r.sys, r.gpu),
        env.DB.prepare("DELETE FROM errrep WHERE day < ?").bind(dayOf(t - 90 * DAY)),
      ]);
      return json({ ok: true });
    },
  };
}
