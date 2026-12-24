// The server watching itself: error counts per route group and when they're news, the backup drill's checks, the
// weekly report's text, and each posted once.
import { test } from "node:test";
import { because, reasonOf, setupError, whyKey } from "../src/whyerr.js";
import assert from "node:assert/strict";
import { watched, routeGroup, errorFindings, backupProblems, weeklyText, runErrors, runBackupDrill, runWeekly, REPOS } from "../src/watch.js";

test("route groups stay few", () => {
  assert.equal(routeGroup("post", "/upload/part"), "POST /upload");
  assert.equal(routeGroup("GET", "/"), "GET /");
  assert.equal(routeGroup("GET", "/s/abc123"), "GET /s");
  assert.equal(routeGroup("GET", "/%E2%80%AE.php"), "GET /other");
});

test("errors: only a clear jump yesterday is news", () => {
  const rows = [];
  for (let d = 1; d <= 7; d++) rows.push({ day: `2026-12-0${d}`, k: "err:POST /upload", n: 2 });
  rows.push({ day: "2026-12-08", k: "err:POST /upload", n: 9 });           // 9 > 5 and > 3 x 2
  rows.push({ day: "2026-12-08", k: "err:GET /s", n: 5 });                 // not over 5
  rows.push({ day: "2026-12-08", k: "err:GET /clips", n: 6 });             // new, over 5
  rows.push({ day: "2026-12-09", k: "err:GET /clips", n: 50 });            // today: not judged yet
  const f = errorFindings(rows, "2026-12-09");
  assert.deepEqual(f.map((x) => x.what), ["2026-12-08 err:GET /clips", "2026-12-08 err:POST /upload"]);
  assert.match(f[1].text, /POST \/upload failed 9 times \(a usual day: 2.0\)/);
  // a steady high level is news once a month, not every day (tell.test.mjs has the rest)
  const steady = [];
  for (let d = 1; d <= 8; d++) steady.push({ day: `2026-12-0${d}`, k: "err:GET /x", n: 10 });
  assert.deepEqual(errorFindings(steady, "2026-12-09").map((x) => x.what), ["2026-12 stays err:GET /x"]);
});

test("backup: what a restore would miss", () => {
  const now = Date.parse("2026-12-01T04:00:00Z") / 1000, made = now - 3600;
  const dump = { made: "x", schema: [{ type: "table", name: "users", sql: "CREATE TABLE users (id)" }], tables: { users: 100, shares: 10 }, whole: true };
  assert.deepEqual(backupProblems(dump, { users: 110, shares: 12, limits: 5000 }, made, now), []);
  assert.deepEqual(backupProblems(dump, { users: 300, shares: 10, comments: 4 }, made, now),
    ["table users: 100 rows in the backup, 300 live", "table comments is missing in the backup"]);
  assert.deepEqual(backupProblems(dump, { users: 100 }, now - 5 * 86400, now), ["the newest backup is 5 days old"]);
  assert.deepEqual(backupProblems({ ...dump, schema: undefined }, { users: 100 }, made, now), ["the backup has no table definitions"]);
  assert.deepEqual(backupProblems({ ...dump, whole: false }, { users: 100 }, made, now), ["the backup breaks off before its end"]);
  assert.deepEqual(backupProblems(null, {}, made, now), ["the backup can't be read"]);
});

test("the weekly text", () => {
  const t = weeklyText({ to: "2026-12-13", installs: 40, inst: { windows: 30, linux: 10 }, installsBefore: 35, errors: 3, heaviest: "2.0.48",
    versions: [{ version: "2.0.48", pcs: 200, crashPcs: 1, cpu: 1.2, mem: 81 }, { version: "2.0.47", pcs: 0, crashPcs: 0 }],
    ci: [{ repo: "Resister0/echoclip", state: "success" }] });
  assert.match(t, /installs: 40 \(Windows 30, Linux 10\), the week before 35/);
  assert.match(t, /2\.0\.48: 200 PCs, 99\.5 % crash-free, 1\.2 % CPU, 81 MB/);
  assert.match(t, /2\.0\.47: 0 PCs, no PCs yet/);
  assert.match(t, /CI: echoclip success/);
});

// a D1 + R2 stand-in
function env({ stats = [], tables = {}, backup = null, made = "2026-12-01T03:23:00.000Z" } = {}) {
  const said = new Set();
  const DB = {
    said,
    batch: async () => [],
    prepare(sql) {
      const st = { sql, args: [] };
      st.bind = (...a) => { st.args = a; return st; };
      st.run = async () => {
        if (/INSERT OR IGNORE INTO alerts/.test(sql)) { const k = st.args.slice(0, 2).join("|"); const n = said.has(k) ? 0 : 1; said.add(k); return { meta: { changes: n } }; }
        return { meta: { changes: 0 } };
      };
      st.all = async () => {
        if (/FROM stats WHERE k LIKE 'err:%'/.test(sql)) return { results: stats };
        if (/sqlite_master/.test(sql)) return { results: Object.keys(tables).map((name) => ({ name })) };
        if (/FROM releases/.test(sql)) return { results: [{ version: "2.0.48", notes: "x", paused: 0 }] };
        return { results: [] };
      };
      st.first = async () => {
        const m = sql.match(/SELECT COUNT\(\*\) AS n FROM "(\w+)"/);
        if (m) return { n: tables[m[1]] || 0 };
        if (/FROM alerts WHERE/.test(sql)) return said.has(st.args.join("|")) ? { x: 1 } : null;
        return {};
      };
      return st;
    },
  };
  const gz = async (obj) => new Response(new Blob([JSON.stringify(obj)]).stream().pipeThrough(new CompressionStream("gzip"))).arrayBuffer();
  const BUCKET = {
    list: async () => ({ objects: backup ? [{ key: "backups/db-2026-11-30.json.gz" }, { key: "backups/db-2026-12-01.json.gz" }] : [] }),
    get: async () => ({ body: new Response(await gz(backup ? { ...backup, made } : {})).body }),
  };
  return { DB, BUCKET, ALERT_WEBHOOK: "https://discord.example/hook" };
}
const poster = () => { const sent = []; const post = async (_u, o) => { sent.push(JSON.parse(o.body).content); return { ok: true }; }; return { sent, post }; };

test("errors are posted once", async () => {
  const e = env({ stats: [{ day: "2026-12-08", k: "err:POST /upload", n: 20 }] });
  const { sent, post } = poster();
  const now = Date.parse("2026-12-09T03:23:00Z") / 1000;
  assert.equal((await runErrors(e, now, post)).length, 1);
  assert.equal((await runErrors(e, now, post)).length, 0);
  assert.equal(sent.length, 1);
  assert.match(sent[0], /POST \/upload failed 20 times/);
});

test("the backup drill reads the newest backup back once a month, and again the next night when it failed", async () => {
  const e = env({ backup: { schema: [{}], tables: { users: Array(50).fill({ id: 1 }), shares: [] } }, tables: { users: 52, shares: 3 } });
  const { sent, post } = poster();
  assert.equal(await runBackupDrill(e, Date.parse("2026-12-08T03:23:00Z") / 1000, post), null, "not in the middle of a month");
  const r = await runBackupDrill(e, Date.parse("2026-12-01T03:23:00Z") / 1000, post);
  assert.deepEqual(r, { ok: true, problems: [], tables: 2, rows: 50 });
  assert.match(sent[0], /Backup drill OK.*db-2026-12-01.*2 tables, 50 rows/);
  assert.equal(await runBackupDrill(e, Date.parse("2026-12-01T05:00:00Z") / 1000, post), null, "once a month");
  assert.equal(await runBackupDrill(e, Date.parse("2026-12-02T03:23:00Z") / 1000, post), null, "fine on the 1st: the 2nd has nothing to do");
  const bad = env({ backup: { schema: [{}], tables: { users: [] } }, tables: { users: 400, shares: 3 } });
  const r2 = await runBackupDrill(bad, Date.parse("2026-12-01T03:23:00Z") / 1000, poster().post);
  assert.equal(r2.ok, false);
  assert.equal((await runBackupDrill(bad, Date.parse("2026-12-02T03:23:00Z") / 1000, poster().post)).ok, false, "failed on the 1st: asked again");
  assert.deepEqual(r2.problems, ["table users: 0 rows in the backup, 400 live", "table shares is missing in the backup"]);
});

test("the weekly report on Mondays, with the public repos' CI", async () => {
  const e = env();
  const { sent, post } = poster();
  const asked = [];
  const get = async (u) => { asked.push(u); return { ok: true, json: async () => ({ workflow_runs: [{ conclusion: "success" }] }) }; };
  assert.equal(await runWeekly(e, Date.parse("2026-12-08T03:23:00Z") / 1000, post, get), null, "a Tuesday");
  const r = await runWeekly(e, Date.parse("2026-12-14T03:23:00Z") / 1000, post, get);
  assert.equal(r.to, "2026-12-13");
  assert.equal(asked.length, REPOS.length);
  assert.match(sent[0], /CI: echoclip success, lasso success, aimdot success/);
  assert.equal(await runWeekly(e, Date.parse("2026-12-14T04:00:00Z") / 1000, post, get), null, "once");
});

test("every 500+ answer and every throw is counted, other answers aren't", async () => {
  const counted = [];
  const bump = async (_e, k) => { counted.push(k); };
  const app = { fetch: async (req) => {
    if (req.url.endsWith("/boom")) throw new Error("x");
    return new Response("", { status: req.url.endsWith("/bad") ? 502 : 200 });
  } };
  const w = watched(app, bump, () => new Response("", { status: 500 }));
  assert.equal((await w.fetch(new Request("https://x/ok"), {}, null)).status, 200);
  assert.equal((await w.fetch(new Request("https://x/bad", { method: "POST" }), {}, null)).status, 502);
  assert.equal((await w.fetch(new Request("https://x/boom"), {}, null)).status, 500);
  assert.deepEqual(counted, [["err:POST /bad", "why:said:502:10s:old"], ["err:GET /boom", "why:route:other:10s:old"]]);
});

test("an error says why, in words from a list, and never with what the error said", () => {
  const says = { "D1_ERROR: Network connection lost.": "lost", "D1 DB is overloaded. Too many requests queued.": "overloaded", "D1 DB storage operation exceeded timeout which caused object to be reset.": "timeout",
    "Cannot perform I/O on behalf of a different request.": "ended", "Worker exceeded CPU time limit.": "limit", "D1_ERROR: no such column: x": "column", "D1_ERROR: UNIQUE constraint failed: users.email": "sql",
    "internal error; reference = abc": "internal", "nobody@example.com is wrong": "other", "": "other" };
  for (const [t, r] of Object.entries(says)) assert.equal(reasonOf(new Error(t)), r, t);
  const res = () => new Response("", { status: 500 }), made = "2026-12-24T01:00:00Z", t = Date.parse(made);
  const e = setupError(new Error("D1_ERROR: Network connection lost."));
  assert.equal(whyKey(because(res(), e), { CF_VERSION_METADATA: { timestamp: made } }, t + 60_000, t + 58_000), "why:setup:lost:10s:new");
  assert.equal(whyKey(because(res(), new Error("x")), {}, t + 900_000, t), "why:route:other:old:old");
});

test("errors that couldn't be counted while the database was gone are in the next count that works", async () => {
  let gone = true; const counted = {}, late = [], log = console.log; console.log = () => { };
  const bump = async (_e, k) => { if (gone) throw new Error("no database"); for (const x of [k].flat()) counted[x] = (counted[x] || 0) + 1; };
  const w = watched({ fetch: async () => { throw new Error("D1_ERROR: Network connection lost."); } }, bump, () => new Response("", { status: 500 }), 1), ask = () => w.fetch(new Request("https://x/s/a"), {}, { waitUntil: (p) => late.push(p) });
  try {
    await ask(); await ask(); await ask(); await Promise.all(late);
    gone = false; await ask(); await Promise.all(late); await ask(); await Promise.all(late);
  } finally { console.log = log; }
  assert.deepEqual(counted, { "err:GET /s": 5, "why:route:lost:10s:old": 5 });
});

test("the database check has a name of its own", () => {
  assert.equal(routeGroup("GET", "/health/db"), "GET /health/db"); assert.equal(routeGroup("GET", "/health"), "GET /health");
});
