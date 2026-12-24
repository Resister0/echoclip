// Do new people keep Echo, and do their clips save? Daily totals from the anonymous numbers of the update check (23 Dec 2026), nothing
// about who. Only PCs with an install number (pcnum.js), so with the numbers switched off in Echo nothing of this arrives.
//   day:new          new installs of a version that tells the rest (first=1&nd=1)
//   day:again        PCs that saved a clip on a later day than the one Echo was set up on, once per install (again=1). Per 100 of
//                    day:new this is the number to steer by: a PC that only starts with Windows doesn't count
//   day:boot1 / boot0  PCs by whether Echo starts with them (boot=1 / 0), once a day
//   day:ok / day:bad   clips that were saved, and saves that failed (cs=<saved>,<failed>); why one failed comes with the error messages
import { ZONES, bumpIn, firstIn, rowsIn } from "./zonedays.js";

const now = () => Math.floor(Date.now() / 1000);
/// more than anybody saves between two checks, and more checks than Echo makes in a day
const CLIPS_MAX = 300, CHECKS_MAX = 60;

/// what one update check says: { fresh, again, boot, ok, bad }
export function said(params) {
  const cs = /^(\d{1,4}),(\d{1,4})$/.exec(params.get("cs") || ""), n = (i) => (cs ? Math.min(CLIPS_MAX, Number(cs[i])) : 0);
  const boot = params.get("boot");
  return { fresh: params.get("first") === "1" && params.get("nd") === "1", again: params.get("again") === "1", boot: boot === "1" || boot === "0" ? boot : "", ok: n(1), bad: n(2) };
}

/// who = the PC's key ("n:..." with an install number). L = index.js's { sha256, allow }. Counting never stops an answer
export async function noteDayOne(env, req, url, who, L) {
  const s = said(url.searchParams);
  if (!s.fresh && !s.again && !s.boot && !s.ok && !s.bad) return;
  if (!/^Echo\b/.test(req.headers.get("user-agent") || "") || !/^\/update\/(windows|linux)\/[a-z0-9_]+\/\d+\.\d+\.\d+(-(beta|dev)\.\d+)?\/?$/.test(url.pathname)) return;
  try {
    const pc = await who();
    if (!pc.startsWith("n:")) return;
    const once = async (what, key) => bumpIn(env, await firstIn(env, async (d) => "d" + (await L.sha256(`${d}|${pc}|day:${what}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23)), `day:${key}`);
    if (s.fresh) await once("new", "new");
    if (s.again) await once("again", "again");
    if (s.boot) await once("boot", `boot${s.boot}`);
    if ((s.ok || s.bad) && (await L.allow(env, `cs:${(await L.sha256(pc)).slice(0, 23)}`, CHECKS_MAX, 86400))) {
      if (s.ok) await bumpIn(env, ZONES, "day:ok", s.ok);
      if (s.bad) await bumpIn(env, ZONES, "day:bad", s.bad);
    }
  } catch (e) { console.log("first days not counted", String(e)); }
}

/// for the admin page: { since: the first day anything was counted, days: { day: { new, again, boot1, boot0, ok, bad } } }
export async function dayOne(env, span, Z, t = now()) {
  const out = {};
  for (const r of await rowsIn(env, Z, "stats", "day, k, n", Z.day(t - (span - 1) * 86400), "AND k LIKE 'day:%'")) (out[r.day] ||= {})[r.k.slice(4)] = r.n;
  const first = await env.DB.prepare("SELECT MIN(day) AS d FROM stats WHERE k LIKE 'day:%'").first();
  return { since: (first && first.d) || "", days: out };
}

/// the weekly report's lines; t = { new, again, ok, bad } of the week ("" = nothing counted yet)
export function weekLines(t) {
  const out = [];
  // below 20 new PCs a share says nothing
  if (t.new >= 20) out.push(`Saved a clip on a later day: ${t.again || 0} PCs, ${t.new} new ones this week (${Math.round((t.again || 0) / t.new * 100)} per 100)`);
  const all = (t.ok || 0) + (t.bad || 0);
  if (all) out.push(`Clips saved well: ${(t.ok || 0).toLocaleString("en")} of ${all.toLocaleString("en")} (${Math.floor((t.ok || 0) / all * 1000)} of 1,000)`);
  return out;
}
export async function weekOf(env, from, to) {
  const t = {};
  try { for (const r of (await env.DB.prepare("SELECT k, SUM(n) AS n FROM stats WHERE k LIKE 'day:%' AND day >= ? AND day < ? GROUP BY k").bind(from, to).all()).results || []) t[r.k.slice(4)] = r.n; } catch { /* none */ }
  return t;
}
