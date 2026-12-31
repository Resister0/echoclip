// The performance tables: sums kept per finished day say the same as one question over the whole month, and a remake reads only today.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { COLS, dayOf, month, perfMonth } from "../src/perfdays.js";
import { CACHE_TABLES } from "../src/statcache.js";

const DAYS = ["2026-12-26", "2026-12-27", "2026-12-28"];
// the same numbers every run: many empty fields, few names, so every case is in there
function rowsOf(n) {
  let s = 7; const rnd = (m) => { s = (s * 48271) % 2147483647; return s % m; }, maybe = (v) => (rnd(5) ? v : null), pick = (...l) => l[rnd(l.length)];
  return [...Array(n)].map(() => ({ day: DAYS[rnd(3)], h: "pc" + rnd(40), ver: pick("2.0.69", "2.0.68", null), cpu: "Ryzen " + rnd(9), gpu: maybe(pick("RTX 4070", "RX 6600", "AMD RX 6400")), ram: maybe(pick(8, 12, 16, 32, 64)),
    osname: pick("Windows 11", "Nobara"), res: maybe("2560x1440"), fps: maybe(pick(60, 120)), enc: pick("h264_nvenc", "h264_amf (cpu copy)", "libx264 (CPU copy)", "", null), state: pick("tray", "active", "mixed"),
    n: pick(0, 5, 60, 100, 7), rn: maybe(rnd(90)), c: maybe(rnd(300)), m: maybe(rnd(900)), rc: maybe(rnd(300)), rm: maybe(rnd(900)), g: maybe(rnd(500)), ce: maybe(rnd(200)), rce: maybe(rnd(200)),
    xu: maybe(rnd(9)), xc: maybe(rnd(9)), xa: maybe(rnd(9)), xr: maybe(rnd(9)), xj: maybe(rnd(9)), cp: maybe(rnd(900)), mp: maybe(rnd(3000)), gp: maybe(rnd(900)) }));
}
function dbOf(rows) {
  const db = new DatabaseSync(":memory:"), cols = ["day", ...COLS], asked = [];
  db.exec(`CREATE TABLE perf (${cols.map((c) => (/^(day|h|ver|cpu|gpu|osname|res|enc|state)$/.test(c) ? `${c} TEXT` : `${c} INTEGER`)).join(", ")}); ${CACHE_TABLES.join("; ")}`);
  const ins = db.prepare(`INSERT INTO perf (${cols}) VALUES (${cols.map(() => "?")})`); for (const r of rows) ins.run(...cols.map((c) => r[c]));
  const prepare = (sql) => { let a = []; const st = db.prepare(sql), q = { bind: (...x) => { a = x; return q; }, first: async () => st.get(...a) ?? null, run: async () => st.run(...a), all: async () => { if (/FROM perf\b/.test(sql)) asked.push(a[0]); return { results: st.all(...a) }; } }; return q; };
  return { db, asked, env: { DB: { prepare, batch: async (l) => { for (const q of l) await q.run(); } } } };
}
const near = (a, b, at) => assert.ok((a === null && b === null) || (a !== null && b !== null && Math.abs(a - b) <= 0.0101), `${at}: ${a} and ${b}`);

test("three days added up = one question over all of them", async () => {
  const rows = rowsOf(900), { db, env } = dbOf(rows), got = await perfMonth(env, DAYS, ["RX 6400"], 1000, 0);
  const per = (a, w, only = "1", by = 1) => `SUM(CASE WHEN ${only} THEN ${a} * ${w} END) * 1.0 / NULLIF(SUM(CASE WHEN ${only} THEN ${w} END), 0) / ${by}`;
  // the old question's own words: what isn't known in a row counts as no CPU for `cpu` and `mem`, but is left out of the split ones
  const agg = `COUNT(DISTINCT day || h) AS pcs, SUM(n) AS mins, SUM(rn) AS rmins, SUM(c * n) * 1.0 / NULLIF(SUM(n), 0) / 10 AS cpu, SUM(m * n) * 1.0 / NULLIF(SUM(n), 0) AS mem, SUM(rc * rn) * 1.0 / NULLIF(SUM(rn), 0) / 10 AS rcpu,
    SUM(rm * rn) * 1.0 / NULLIF(SUM(rn), 0) AS rmem, MAX(cp) / 10.0 AS cpu_peak, MAX(mp) AS mem_peak, ${per("g", "n", "g IS NOT NULL")} AS vram, MAX(gp) AS vram_peak, ${per("ce", "n", "ce IS NOT NULL", 10)} AS cpu_self,
    ${per("rce", "rn", "rce IS NOT NULL", 10)} AS rcpu_self, SUM(CASE WHEN xr IS NOT NULL THEN xc * n END) * 1.0 / NULLIF(SUM(CASE WHEN xr IS NOT NULL THEN n END), 0) / 10 AS p_cap`;
  const same = (want, line, at) => { for (const k of Object.keys(want)) if (!["k", "st"].includes(k)) near(["mem", "rmem", "vram"].includes(k) && want[k] !== null ? Math.round(want[k]) : want[k], line[k], `${at} ${k}`); };
  let lines = 0;
  for (const [way, where] of [["gpu", "(enc IS NULL OR enc NOT LIKE '%(CPU copy)%')"], ["cpu", "enc LIKE '%(CPU copy)%'"]]) {
    same(db.prepare(`SELECT ${agg} FROM perf WHERE ${where}`).get(), got[way].total, way);
    for (const [t, col] of [["gpu", "gpu"], ["cpu", "cpu"], ["ver", "ver"], ["enc", "enc"], ["res", "res || ' @ ' || fps"]]) {
      const want = db.prepare(`SELECT ${col} AS k, ${agg} FROM perf WHERE ${where} GROUP BY ${col}`).all(); assert.equal(want.length, got[way][t].length);
      for (const w of want) { same(w, got[way][t].find((x) => x.k === w.k), `${way} ${t} ${w.k}`); lines++; }
      for (const w of db.prepare(`SELECT state AS st, ${col} AS k, ${agg} FROM perf WHERE ${where} GROUP BY state, ${col}`).all()) { same(w, got[way].by_state[w.st][t].find((x) => x.k === w.k), `${way} ${w.st} ${t} ${w.k}`); lines++; }
    }
    const rc = db.prepare(`SELECT SUM(rc * rn) * 1.0 / NULLIF(SUM(rn), 0) / 10 AS x FROM perf WHERE ${where} GROUP BY day || h`).all().map((r) => r.x).filter((x) => x !== null).sort((a, b) => a - b), m = rc.length >> 1;
    near(rc.length % 2 ? rc[m] : (rc[m - 1] + rc[m]) / 2, got[way].median_rcpu, "the typical PC");
  }
  assert.ok(lines > 60);
  const soft = db.prepare("SELECT ver, COUNT(DISTINCT day || h) AS n FROM perf WHERE enc LIKE '%x264%' AND COALESCE(gpu, '') NOT LIKE '%RX 6400%' GROUP BY ver").all();
  assert.deepEqual(got.gpu.soft_vers, Object.fromEntries(soft.map((r) => [r.ver || "", r.n])));
  assert.equal(got.gpu.path.length, 3);
});

test("a finished day is read once, today every time, and days that fell out of the month go", async () => {
  const { db, asked, env } = dbOf(rowsOf(60));
  const a = await perfMonth(env, DAYS, [], 1000, 0); assert.deepEqual(asked.splice(0), DAYS);
  const b = await perfMonth(env, DAYS, [], 5000, 0); assert.deepEqual(asked.splice(0), [DAYS[2]]); assert.deepEqual(b, a);
  await perfMonth(env, [...DAYS.slice(1), "2026-12-29"], [], 9000, 0); assert.deepEqual(asked, [DAYS[2], "2026-12-29"]);
  assert.deepEqual(db.prepare("SELECT k FROM statcache ORDER BY k").all().map((r) => r.k), ["perfday:a:2026-12-27", "perfday:a:2026-12-28"]);
});

test("the database gives up half-way: the days until then are kept, the next try goes on from there", async () => {
  const { asked, env } = dbOf(rowsOf(60)), real = env.DB.prepare; let left = 2;
  env.DB.prepare = (sql) => { if (/FROM perf\b/.test(sql) && left-- <= 0) throw new Error("D1 DB is overloaded"); return real(sql); };
  await assert.rejects(perfMonth(env, DAYS, [], 1000, 0), /overloaded/); assert.deepEqual(asked.splice(0), DAYS.slice(0, 2));
  env.DB.prepare = real; await perfMonth(env, DAYS, [], 1000, 0); assert.deepEqual(asked, [DAYS[2]]);
});

test("no rows at all", () => {
  const m = month("gpu"); m.add(dayOf([])); const o = m.out();
  assert.deepEqual([o.total.pcs, o.total.cpu, o.gpu, o.by_state, o.median_rcpu], [0, null, [], {}, null]);
});
