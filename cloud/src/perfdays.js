// The admin page's performance tables (Echo's CPU and memory on real PCs, last 30 days), added up once per finished day.
// They used to be 44 questions over the whole month, asked again every hour while the page was open. The month grew to 90,000
// rows, D1 answered "overloaded" from 29 Dec 2026 on, and everything else on the site that asked in those seconds failed too:
// the admin page then stayed blank. Now a day is read once, its sums are kept (statcache, "perfday:<version>:<day>"), and a
// remake reads only today's rows. Everything in here adds up over days: a PC is only told apart within one day anyway.
import { peek, remake } from "./statcache.js";

/// the shape of a kept day. A new one (or rows that were changed by hand) = the next letter, then every day is added up again
const SHAPE = "a";
/// which part of Echo used how much CPU: the name on the page, its column
const PARTS = [["p_all", "c"], ["p_own", "ce"], ["p_ui", "xu"], ["p_cap", "xc"], ["p_aud", "xa"], ["p_rec", "xr"], ["p_job", "xj"]];
/// what a table line is made of: [name, value column ("" = the minutes themselves), minutes column, only rows that have this column]
const SUMS = [["mins", "", "n"], ["rmins", "", "rn"], ["c", "c", "n"], ["m", "m", "n"], ["rc", "rc", "rn"], ["rm", "rm", "rn"], ["g", "g", "n"], ["g_n", "", "n", "g"],
  ["ce", "ce", "n"], ["ce_n", "", "n", "ce"], ["ce_c", "c", "n", "ce"], ["rce", "rce", "rn"], ["rce_n", "", "rn", "rce"], ["rce_c", "rc", "rn", "rce"],
  ["x_n", "", "n", "xr"], ...PARTS.map(([k, col]) => [k, col, "n", "xr"])];
const TOPS = ["cp", "mp", "gp"];
const AT = Object.fromEntries([...SUMS.map((s) => s[0]), ...TOPS].map((k, i) => [k, i + 1]));   // 0 = the PCs
const FIRST_TOP = SUMS.length + 1;

/// the columns a day is added up from
export const COLS = ["h", "ver", "cpu", "gpu", "ram", "osname", "res", "fps", "enc", "state", "n", "rn", "c", "m", "rc", "rm", "g", "ce", "rce", "xu", "xc", "xa", "xr", "xj", ...TOPS];
const ram = (r) => (r.ram === null ? null : r.ram < 12 ? "under 12 GB" : r.ram < 24 ? "16 GB" : r.ram < 48 ? "32 GB" : "64 GB+");
const TABLES = { gpu: (r) => r.gpu, cpu: (r) => r.cpu, enc: (r) => r.enc, os: (r) => r.osname, ver: (r) => r.ver, ram, res: (r) => (r.res === null || r.fps === null ? null : `${r.res} @ ${r.fps}`) };
const has = (t, part) => String(t || "").toLowerCase().includes(part.toLowerCase());

const lineOf = (map, k) => { let l = map.get(k); if (!l) map.set(k, l = { pcs: new Set(), v: Array(FIRST_TOP + TOPS.length).fill(null) }); return l; };
function add(line, r) {
  line.pcs.add(r.h);
  const v = line.v;
  for (let i = 0; i < SUMS.length; i++) {
    const [, val, min, only] = SUMS[i], x = val ? r[val] : 1, n = r[min];
    if (x === null || n === null || (only && r[only] === null)) continue;
    v[i + 1] = (v[i + 1] || 0) + x * n;
  }
  for (let i = 0; i < TOPS.length; i++) { const x = r[TOPS[i]]; if (x !== null && (v[FIRST_TOP + i] === null || x > v[FIRST_TOP + i])) v[FIRST_TOP + i] = x; }
}
const packed = (map) => [...map].map(([k, l]) => { l.v[0] = l.pcs.size; return [k, l.v]; });

/// one day's rows -> its sums. gpu / cpu = the two ways to record (enc has "(CPU copy)" = the slow one); in each: total, state,
/// all (table -> lines), by (state -> table -> lines), rc = every PC's CPU while recording, for the typical PC
export function dayOf(rows, noEncoder = []) {
  const way = () => ({ total: new Map(), state: new Map(), all: {}, by: {}, rc: new Map() }), ways = { gpu: way(), cpu: way() }, path = new Map(), soft = new Map();
  for (const r of rows) {
    const slow = has(r.enc, "(CPU copy)"), w = ways[slow ? "cpu" : "gpu"], by = (w.by[r.state] ||= {});
    add(lineOf(w.total, ""), r); add(lineOf(w.state, r.state), r);
    for (const [name, of] of Object.entries(TABLES)) { const k = of(r); add(lineOf(w.all[name] ||= new Map(), k), r); add(lineOf(by[name] ||= new Map(), k), r); }
    add(lineOf(path, slow ? "CPU copy fallback" : r.enc ? "Zero-copy GPU" : "Not recording / unknown"), r);
    if (r.rn !== null) { const p = w.rc.get(r.h) || [null, 0]; if (r.rc !== null) p[0] = (p[0] || 0) + r.rc * r.rn; p[1] += r.rn; w.rc.set(r.h, p); }
    if (has(r.enc, "x264") && !noEncoder.some((g) => has(r.gpu, g))) { const s = soft.get(r.ver) || new Set(); s.add(r.h); soft.set(r.ver, s); }
  }
  const out = (w) => ({
    total: packed(w.total), state: packed(w.state), all: Object.fromEntries(Object.entries(w.all).map(([t, m]) => [t, packed(m)])),
    by: Object.fromEntries(Object.entries(w.by).map(([s, o]) => [s, Object.fromEntries(Object.entries(o).map(([t, m]) => [t, packed(m)]))])),
    rc: [...w.rc.values()].filter(([a, n]) => a !== null && n).map(([a, n]) => Math.round(a / n * 100) / 1000),
  });
  return { gpu: out(ways.gpu), cpu: out(ways.cpu), path: packed(path), soft: [...soft].map(([v, s]) => [v, s.size]) };
}

/// more of the same lines on top of those in `map`
function join(map, lines) {
  for (const [k, v] of lines || []) {
    const had = map.get(k);
    if (!had) { map.set(k, [...v]); continue; }
    for (let i = 0; i < v.length; i++) if (v[i] !== null) had[i] = had[i] === null ? v[i] : i < FIRST_TOP ? had[i] + v[i] : Math.max(had[i], v[i]);
  }
  return map;
}
const round = (x, d) => { const p = 10 ** d; return Math.round(x * p) / p; };
/// a line as the page reads it
function shown(v) {
  const s = (k) => v[AT[k]], per = (a, b, d, by = 1) => (s(a) === null || !s(b) ? null : round(s(a) / s(b) / by, d));
  return { pcs: v[0], mins: s("mins"), rmins: s("rmins"), cpu: per("c", "mins", 2, 10), mem: per("m", "mins", 0), rcpu: per("rc", "rmins", 2, 10), rmem: per("rm", "rmins", 0),
    cpu_peak: s("cp") === null ? null : round(s("cp") / 10, 1), mem_peak: s("mp"), vram: per("g", "g_n", 0), vram_peak: s("gp"),
    cpu_self: per("ce", "ce_n", 2, 10), cpu_split: per("ce_c", "ce_n", 2, 10), rcpu_self: per("rce", "rce_n", 2, 10), rcpu_split: per("rce_c", "rce_n", 2, 10),
    ...Object.fromEntries(PARTS.map(([k]) => [k, per(k, "x_n", 2, 10)])) };
}
const EMPTY = Array(FIRST_TOP + TOPS.length).fill(null).fill(0, 0, 1);
const table = (map, extra = {}, max = 20) => [...map].map(([k, v]) => ({ ...extra, k, ...shown(v) })).sort((a, b) => b.pcs - a.pcs || b.mins - a.mins).slice(0, max);
const median = (l) => { if (!l.length) return null; const v = l.sort((a, b) => a - b), m = v.length >> 1; return round(v.length % 2 ? v[m] : (v[m - 1] + v[m]) / 2, 2); };

/// Days one after the other -> the tables of one way. add(day), then out()
export function month(way) {
  const total = new Map(), state = new Map(), all = {}, by = {}, path = new Map(), soft = {}, rc = [];
  return {
    add(d) {
      const w = d[way];
      join(total, w.total); join(state, w.state); join(path, d.path);
      for (const [t, l] of Object.entries(w.all)) join(all[t] ||= new Map(), l);
      for (const [s, o] of Object.entries(w.by)) for (const [t, l] of Object.entries(o)) join((by[s] ||= {})[t] ||= new Map(), l);
      for (const [v, n] of d.soft) soft[v || ""] = (soft[v || ""] || 0) + n;
      for (const x of w.rc) rc.push(x);
    },
    out: () => ({
      total: shown(total.get("") || EMPTY),
      by_state: Object.fromEntries([...state].map(([s, v]) => [s, { total: { st: s, ...shown(v) }, ...Object.fromEntries(Object.entries(by[s]).map(([t, m]) => [t, table(m, { st: s })])) }])),
      ...Object.fromEntries(Object.keys(TABLES).map((t) => [t, table(all[t] || new Map())])),
      path: table(path), median_rcpu: median(rc), soft_vers: soft,
    }),
  };
}

/// Both ways' tables of `days` (oldest first, today last). A finished day is read once; the rest of the days come from their kept sums,
/// one small question each. A remake that stops half-way has kept the days it got to, so the next one goes on from there.
export async function perfMonth(env, days, noEncoder, nowS = Math.floor(Date.now() / 1000), gap = 250) {
  const ways = { gpu: month("gpu"), cpu: month("cpu") }, today = days[days.length - 1];
  const read = async (day) => dayOf((await env.DB.prepare(`SELECT ${COLS.join(", ")} FROM perf WHERE day = ?`).bind(day).all()).results || [], noEncoder);
  for (const day of days) {
    let d = null;
    if (day !== today) {
      const k = `perfday:${SHAPE}:${day}`, had = await peek(env, k, nowS);
      d = had ? had.v : await remake(env, k, () => read(day), nowS);
      if (!had) await new Promise((r) => { setTimeout(r, gap); });   // room for everybody else between two days
    } else d = await read(day);
    ways.gpu.add(d); ways.cpu.add(d);
  }
  await env.DB.prepare("DELETE FROM statcache WHERE k LIKE 'perfday:%' AND (k NOT LIKE ? OR k < ?)").bind(`perfday:${SHAPE}:%`, `perfday:${SHAPE}:${days[0]}`).run();
  return { gpu: ways.gpu.out(), cpu: ways.cpu.out() };
}
