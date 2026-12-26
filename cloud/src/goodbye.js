// Why somebody removed Echo: the small window its uninstaller opens on Windows (goodbye.rs in the app). GET /goodbye = may it ask
// (switch off:goodbye), POST /goodbye = one answer. Both open, no account. No install number and no address is kept; rows go after 90 days.
import { clean } from "./errreports.js";
import { isOff } from "./switches.js";

export const BYE_TABLES = [`CREATE TABLE IF NOT EXISTS goodbyes (id INTEGER PRIMARY KEY, day TEXT NOT NULL, why TEXT NOT NULL, said TEXT NOT NULL, had TEXT NOT NULL,
  ver TEXT NOT NULL, sys TEXT NOT NULL, gpu TEXT NOT NULL, log TEXT NOT NULL)`];
export const WHY = ["broken", "quality", "slow", "hard", "other"], HAD = ["day", "week", "month", "more"];
/// answers a network and everybody together may send in a day: nobody removes Echo more often than that
export const NET_DAY = 3, ALL_DAY = 300, KEEP_DAYS = 90, SHOWN = 100;

const DAY = 86400, dayOf = (s) => new Date(s * 1000).toISOString().slice(0, 10);
const word = (x, n) => String(x == null ? "" : x).replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim().slice(0, n);

/// an answer worth keeping, or null. The log is only ever a link of ours
export function answer(j) {
  const s = (k, n) => word(j && j[k], n), log = /\/log\/([a-z2-9]{14})$/.exec(s("log", 200));
  const a = { why: WHY.includes(s("why", 20)) ? s("why", 20) : "", said: clean(j && j.said, 500), had: HAD.includes(s("had", 10)) ? s("had", 10) : "", ver: s("v", 30), sys: s("sys", 60), gpu: s("gpu", 80), log: log ? log[1] : "" };
  if (!a.why && !a.said && !a.log) return null;
  return /^\d{1,2}\.\d{1,3}\.\d{1,4}(-(beta|dev)\.\d{1,4})?$/.test(a.ver) && a.ver !== "0.1.0" ? a : null;
}

/// for the admin page: how many gave each reason, by how long Echo was there, and the newest answers with a text or a log
export async function goodbyes(env, nowS = Math.floor(Date.now() / 1000)) {
  const rows = ((await env.DB.prepare("SELECT day, why, said, had, ver, sys, gpu, log FROM goodbyes WHERE day >= ? ORDER BY id DESC LIMIT 5000").bind(dayOf(nowS - (KEEP_DAYS - 1) * DAY)).all()).results) || [];
  const by = {};
  for (const r of rows) { const b = by[r.why || "none"] ||= { n: 0, had: {} }; b.n++; if (r.had) b.had[r.had] = (b.had[r.had] || 0) + 1; }
  return { n: rows.length, by, said: rows.filter((r) => r.said || r.log).slice(0, SHOWN) };
}

/// every night: nobody may answer for months, and the privacy page says 90 days
export const oldGoodbyes = (env, nowS = Math.floor(Date.now() / 1000)) => env.DB.prepare("DELETE FROM goodbyes WHERE day < ?").bind(dayOf(nowS - KEEP_DAYS * DAY)).run();

export function goodbyeRoutes({ json, fail, allow, netOf }) {
  const on = async (env) => !(await isOff(env, "goodbye"));
  return {
    "GET /goodbye": async (req, env) => { const r = json({ ask: await on(env) }); r.headers.set("cache-control", "no-store"); return r; },
    "POST /goodbye": async (req, env) => {
      const t = Math.floor(Date.now() / 1000);
      if (Number(req.headers.get("content-length") || 0) > 8192) return fail("Too long", 413);
      if (!(await on(env))) return fail("Nobody asked", 409);
      if (!(await allow(env, `bye:${netOf(req)}`, NET_DAY, DAY)) || !(await allow(env, "bye:all", ALL_DAY, DAY))) return fail("Enough for today", 429);
      let j = null;
      try { j = JSON.parse((await req.text()).slice(0, 8192)); } catch { /* refused below */ }
      const a = answer(j);
      if (!a) return fail("Nothing was said", 400);
      await env.DB.batch([
        env.DB.prepare("INSERT INTO goodbyes (day, why, said, had, ver, sys, gpu, log) VALUES (?, ?, ?, ?, ?, ?, ?, ?)").bind(dayOf(t), a.why, a.said, a.had, a.ver, a.sys, a.gpu, a.log),
        env.DB.prepare("DELETE FROM goodbyes WHERE day < ?").bind(dayOf(t - KEEP_DAYS * DAY)),
      ]);
      return json({ ok: true });
    },
  };
}
