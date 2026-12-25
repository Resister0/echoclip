// An alarm that Discord doesn't take isn't lost: it waits, goes out later, and after half a day it comes by mail. And the
// checks that used to stay quiet: a fault that never stops, versions replaced within a day, a dead sonela.app, a plan that is over.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { say, sendWaiting, once } from "../src/tell.js";
import { errorFindings, runErrors, weeklyText } from "../src/watch.js";
import { runAlerts } from "../src/alerts.js";
import { hubProblem } from "../src/hubwatch.js";
import { latePlans, unseenPayments } from "../src/planend.js";
import { mailWatch } from "../src/nightly.js";

function d1(setup = "") {
  const db = new DatabaseSync(":memory:");
  if (setup) db.exec(setup);
  const stmt = (sql, args = []) => ({
    bind: (...a) => stmt(sql, a),
    first: async () => db.prepare(sql).get(...args) ?? null,
    all: async () => ({ results: db.prepare(sql).all(...args) }),
    run: async () => { const r = db.prepare(sql).run(...args); return { meta: { changes: Number(r.changes) } }; },
  });
  return { raw: db, prepare: (sql) => stmt(sql), batch: async (list) => { for (const s of list) await s.run(); } };
}
const hook = "https://discord.example/hook";
const left = (env) => env.DB.raw.prepare("SELECT COUNT(*) AS n FROM unsent").get().n;
const now = () => Math.floor(Date.now() / 1000);

test("Discord is down for a moment: the alarm goes out with the next run, once", async () => {
  const env = { DB: d1(), ALERT_WEBHOOK: hook }, sent = [];
  let up = false;
  const post = async (_u, o) => { if (!up) return { ok: false, status: 503 }; sent.push(JSON.parse(o.body)); return { ok: true }; };
  const mail = async () => { throw new Error("too early for a mail"); };
  assert.equal(await say(env, post, "Echo alerts", "backup failed"), false);
  assert.equal(await say(env, async () => { throw new Error("no net"); }, "Echo weekly", "the week"), false);
  assert.deepEqual(await sendWaiting(env, mail, { post }), { sent: 0, mailed: 0 });
  assert.equal(left(env), 2);
  up = true;
  assert.deepEqual(await sendWaiting(env, mail, { post }), { sent: 2, mailed: 0 });
  assert.equal(left(env), 0);
  assert.equal(sent[0].username, "Echo alerts");
  assert.match(sent[0].content, /UTC, sent late\)\nbackup failed/);
  assert.deepEqual(await sendWaiting(env, mail, { post }), { sent: 0, mailed: 0 });
});

test("the webhook is gone: after half a day a mail with all of them, and they stay when the mail fails too", async () => {
  const env = { DB: d1(), ALERT_WEBHOOK: hook }, mails = [], post = async () => ({ ok: false, status: 404 });
  await say(env, post, "Echo alerts", "one");
  await say(env, post, "Echo alerts", "two");
  const later = { post, nowS: now() + 13 * 3600 };
  assert.deepEqual(await sendWaiting(env, async () => false, later), { sent: 0, mailed: 0 });
  assert.equal(left(env), 2);
  assert.deepEqual(await sendWaiting(env, async (s, t) => { mails.push([s, t]); return true; }, later), { sent: 0, mailed: 2 });
  assert.equal(left(env), 0);
  assert.match(mails[0][1], /ALERT_WEBHOOK[\s\S]*one[\s\S]*two/);
  assert.match(mails[0][1], /HTTP 404.*is gone\./, "says what Discord answered");
  // Discord only slowing us down isn't a webhook that is gone
  const busy = { DB: d1(), ALERT_WEBHOOK: hook }, slow = async () => ({ ok: false, status: 429 });
  await say(busy, slow, "Echo alerts", "three");
  await sendWaiting(busy, async (s, t) => { mails.push([s, t]); return true; }, { ...later, post: slow });
  assert.match(mails[1][1], /HTTP 429.*still there/);
});

test("without a webhook (a test server) nothing is posted or kept", async () => {
  const env = { DB: d1() };
  assert.equal(await say(env, async () => assert.fail("posted"), "x", "y"), false);
  assert.deepEqual(await sendWaiting(env, async () => assert.fail("mailed")), { sent: 0, mailed: 0 });
});

test("an error alarm that Discord refused waits, though it counts as said", async () => {
  const env = { DB: d1("CREATE TABLE stats (day TEXT, k TEXT, n INTEGER); INSERT INTO stats VALUES ('2026-12-08', 'err:POST /upload', 20)"), ALERT_WEBHOOK: hook };
  assert.equal((await runErrors(env, Date.parse("2026-12-09T03:53:00Z") / 1000, async () => ({ ok: false, status: 500 }))).length, 1);
  assert.equal(left(env), 1);
  assert.equal(await once(env, "errors", "2026-12-08 err:POST /upload", 1), false);
});

test("a fault on every day of a week is said once a month, one with a quiet day isn't", async () => {
  const rows = (k, n, days) => days.map((d) => ({ day: `2026-12-${String(d).padStart(2, "0")}`, k, n }));
  const week = [9, 10, 11, 12, 13, 14, 15];
  const f = (r) => errorFindings(r, "2026-12-16").map((x) => x.what);
  assert.deepEqual(f(rows("err:GET /x", 2, week)), ["2026-12 stays err:GET /x"]);
  assert.deepEqual(f(rows("err:GET /x", 2, [8, ...week.filter((d) => d !== 12)])), [], "the 12th was quiet");
  assert.deepEqual(f(rows("err:GET /x", 2, [8, 9, 10, 11, 12, 13, 14])), [], "yesterday was quiet, the 8th is too long ago");
});

test("buying is said from the first failure, storage keys from three, other routes from six", async () => {
  const r = (k) => [{ day: "2026-12-15", k, n: 1 }];
  assert.match(errorFindings(r("err:POST /polar"), "2026-12-16")[0].text, /POST \/polar failed once/);
  assert.equal(errorFindings(r("err:POST /creds"), "2026-12-16").length, 0);
  assert.equal(errorFindings([{ ...r("err:POST /creds")[0], n: 3 }], "2026-12-16").length, 1);
  assert.equal(errorFindings(r("err:POST /polarx"), "2026-12-16").length, 0);
  assert.equal(errorFindings(r("err:GET /clips"), "2026-12-16").length, 0);
});

test("the weekly report names the most common errors", () => {
  const base = { to: "2026-12-13", installs: 0, inst: {}, installsBefore: 0, versions: [], heaviest: "", errors: 12, ci: [] };
  assert.match(weeklyText({ ...base, worst: [{ k: "err:GET /s", n: 10, days: 6 }, { k: "err:POST /creds", n: 2, days: 1 }] }), /server errors: 12 \(most: GET \/s 10 on 6 days, POST \/creds 2 on 1 day\)/);
  assert.match(weeklyText(base), /server errors: 12\n/);
});

// three Stables within two days: the middle one is bad and has been replaced long before its first night
function versions(t) {
  const day = new Date((t - 86400) * 1000).toISOString().slice(0, 10);
  const DB = d1(`CREATE TABLE releases (version TEXT, notes TEXT, at INTEGER, paused INTEGER);
    CREATE TABLE upc (day TEXT, ver TEXT, h TEXT); CREATE TABLE stats (day TEXT, k TEXT, n INTEGER);`);
  for (const [v, ago] of [["2.0.53", 3600], ["2.0.52", 30 * 3600], ["2.0.51", 60 * 3600], ["2.0.30", 20 * 86400]]) DB.raw.prepare("INSERT INTO releases VALUES (?, 'text', ?, 0)").run(v, t - ago);
  const pcs = (v, n) => { for (let i = 0; i < n; i++) DB.raw.prepare("INSERT INTO upc VALUES (?, ?, ?)").run(day, v, `${v}-${i}`); };
  pcs("2.0.52", 100); pcs("2.0.51", 100); pcs("2.0.30", 100);
  DB.raw.prepare("INSERT INTO stats VALUES (?, 'crashpc:windows:2.0.52', 9)").run(day);
  DB.raw.prepare("INSERT INTO stats VALUES (?, 'crashpc:windows:2.0.30', 40)").run(day);
  return DB;
}

test("a version that was replaced within a day is still judged, an old one isn't", async () => {
  const t = Date.parse("2026-12-16T03:53:00Z") / 1000, sent = [];
  const env = { DB: versions(t), ALERT_WEBHOOK: hook }, post = async (_u, o) => { sent.push(JSON.parse(o.body).content); return { ok: true }; };
  const f = await runAlerts(env, t, post);
  assert.deepEqual(f.map((x) => x.what).sort(), ["crash", "crash-target"]);
  assert.equal(sent.length, 1);
  assert.match(sent[0], /Echo 2\.0\.52\*\* looks worse than 2\.0\.51[\s\S]*still so in 2\.0\.53\?/);
  assert.deepEqual(await runAlerts(env, t + 86400, post), []);
});

test("sonela.app: fine, dead, its watch asleep, no answer about the watch", async () => {
  const wait = async () => { };
  const hub = (home, alive) => async (u) => { const x = u.endsWith("/alive") ? alive : home; if (!x) throw new Error("no net"); return { status: x[0], json: async () => x[1] }; };
  assert.equal(await hubProblem(hub([200], [200, { ago: 200 }]), wait), "");
  assert.match(await hubProblem(hub([200], [404]), wait), /alive doesn't answer \(HTTP 404\)/);
  assert.match(await hubProblem(hub([200], [200, { ago: 7200 }]), wait), /hasn't run for 120 minutes/);
  assert.match(await hubProblem(hub([530]), wait), /HTTP 530/);
  assert.match(await hubProblem(hub(null), wait), /nothing came back/);
  let n = 0;
  assert.equal(await hubProblem(async (u) => { if (n++ === 0) throw new Error("lost"); return hub([200], [200, { ago: 200 }])(u); }, wait), "", "one lost packet is no news");
});

test("a paid plan that is over for days and still on is said, without a name", async () => {
  const t = 1_800_000_000, env = { DB: d1(`CREATE TABLE users (id TEXT, paid_sub TEXT, paid_until INTEGER);
    INSERT INTO users VALUES ('a', 's1', ${t + 9e5}), ('b', NULL, 5), ('c', 's2', ${t - 3 * 86400}), ('d', 's3', 0)`) };
  assert.equal(await latePlans(env, t), null);
  env.DB.raw.exec(`INSERT INTO users VALUES ('e', 's4', ${t - 6 * 86400})`);
  assert.match((await latePlans(env, t)).more, /^1 paid plan is still on/);
  let said = 0;
  for (let d = 1; d <= 14; d++) if (await latePlans(env, t + d * 86400)) said++;
  assert.equal(said, 2, "once a week, not every night");
});

test("a paid time without a payment is said: Polar isn't sending its payment events", async () => {
  const t = 1_800_000_000, D = 86400, old = (t - 3 * D) * 1000, until = t + 20 * D, env = { DB: d1(`CREATE TABLE users (id TEXT, paid_sub TEXT, sub_cents INTEGER, polar_at INTEGER, paid_until INTEGER, paid_due INTEGER);
    CREATE TABLE supporters (id TEXT, user_id TEXT, at INTEGER, months INTEGER);
    INSERT INTO supporters VALUES ('o1', 'paid', ${t - 10 * D}, 1), ('o0', 'paid', ${t - 41 * D}, 1), ('o2', 'yearly', ${t - 345 * D}, 12), ('o3', 'odd', ${t - 400 * D}, 0), ('o4', 'refused', ${t - 41 * D}, 1);
    INSERT INTO users VALUES ('paid', 's1', 495, ${old}, ${until}, 0), ('yearly', 's2', 400, ${old}, ${until}, 0), ('odd', 's3', -1, ${old}, ${until}, 0), ('refused', 's4', 495, ${old}, ${until}, ${t}),
      ('free code', 's5', 0, ${old}, ${until}, 0), ('no plan', NULL, -1, ${old}, 0, 0), ('just now', 's6', 495, ${(t - 600) * 1000}, ${until}, 0)`) };
  assert.equal(await unseenPayments(env, t), null, "all of these are normal");
  env.DB.raw.exec(`INSERT INTO users VALUES ('x', 's7', 232, ${old}, ${until}, 0), ('y', 's8', 495, ${old}, ${until}, 0); INSERT INTO supporters VALUES ('o5', 'y', ${t - 41 * D}, 1)`);
  assert.match((await unseenPayments(env, t)).more, /^no payment on record for s7, s8\. .*order\.paid/, "never paid, and the renewal not");
  assert.equal(await unseenPayments(env, t + 3600), null, "once for each paid time"); assert.match((await unseenPayments(env, t + 9 * D)).more, /for s6\. /, "the new one after its day");
});

test("the mail service refuses a code: said once a day", async () => {
  const env = { DB: d1("CREATE TABLE limits (k TEXT, n INTEGER)"), ALERT_WEBHOOK: hook }, sent = [];
  const o = { nowS: 1_800_000_000, post: async (_u, r) => { sent.push(JSON.parse(r.body).content); return { ok: true }; } };
  await mailWatch(env, 90, "sender", o);
  await mailWatch(env, 90, "sender", o);
  assert.equal(sent.length, 1);
  assert.match(sent[0], /Resend didn't take one/);
});
