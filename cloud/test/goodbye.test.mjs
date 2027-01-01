// Why Echo was removed: what counts as an answer, what is cleaned out of it, the limits, the switch and what the admin page gets.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { DatabaseSync } from "node:sqlite";
import { BYE_TABLES, WHY, answer, goodbyes, goodbyeRoutes, oldGoodbyes } from "../src/goodbye.js";
import { SWITCH_TABLES } from "../src/switches.js";
import { testSite } from "./testsite.mjs";

const ok = { why: "broken", said: "no key worked", had: "day", v: "2.0.66", sys: "Windows 11", gpu: "RTX 3060" };
const newEnv = () => {
  const d = new DatabaseSync(":memory:"); [...BYE_TABLES, ...SWITCH_TABLES].forEach((q) => d.exec(q));
  const st = (sql) => { const s = d.prepare(sql); let a = []; const q = { bind: (...x) => { a = x; return q; }, run: async () => s.run(...a), first: async () => s.get(...a) || null, all: async () => ({ results: s.all(...a) }) }; return q; };
  return { d, DB: { prepare: st, batch: async (qs) => { for (const q of qs) await q.run(); } } };
};
const routes = (allow = async () => true) => goodbyeRoutes({ json: (o) => ({ status: 200, o, headers: new Headers() }), fail: (msg, status = 400) => ({ status, msg }), allow, netOf: () => "n" });
const req = (b, len = 100) => ({ headers: { get: () => String(len) }, text: async () => (typeof b === "string" ? b : JSON.stringify(b)) });

test("only something that was said is an answer", () => {
  assert.equal(answer(ok).why, "broken");
  assert.equal(answer({ ...ok, why: "", said: " " }), null);
  assert.equal(answer({ ...ok, why: "again", said: "" }), null, "a new install is nobody leaving");
  assert.equal(answer({ ...ok, why: "<b>", said: "x" }).why, "", "an unknown reason goes, the words stay");
  for (const v of ["0.1.0", "", "<b>", "2.0"]) assert.equal(answer({ ...ok, v }), null, v);
  assert.equal(answer({ ...ok, v: "2.0.66-beta.2" }).ver, "2.0.66-beta.2");
});

test("folders, emails and addresses are taken out, and it stays short", () => {
  assert.equal(answer({ ...ok, said: "mail me at a.b@example.com, it broke in C:\\Users\\Anna\\Videos" }).said, "mail me at <email>, it broke in <path>");
  assert.equal(answer({ ...ok, said: "x".repeat(900) }).said.length, 500);
});

test("the log is only ever a link of ours", () => {
  assert.equal(answer({ ...ok, log: "https://echoclip.link/log/abcdefgh234567" }).log, "abcdefgh234567");
  for (const log of ["https://evil.example/x", "javascript:alert(1)", "/log/ab", 7]) assert.equal(answer({ ...ok, log }).log, "");
});

test("the route keeps one, limits and refuses", async () => {
  const env = newEnv(); let left = 4;
  const post = routes(async () => left-- > 0)["POST /goodbye"];
  assert.equal((await post(req(ok), env)).status, 200);
  assert.equal((await post(req("{"), env)).status, 400);
  assert.equal((await post(req(ok), env)).status, 429);
  assert.equal((await post(req(ok, 9999), env)).status, 413);
  assert.equal(env.d.prepare("SELECT COUNT(*) AS n FROM goodbyes").get().n, 1);
});

test("switched off, nobody is asked and nothing is kept", async () => {
  const env = newEnv(), r = routes();
  assert.equal((await r["GET /goodbye"](req(""), env)).o.ask, true);
  env.FLAGS = "off:goodbye";
  assert.equal((await r["GET /goodbye"](req(""), env)).o.ask, false);
  assert.equal((await r["POST /goodbye"](req(ok), env)).status, 409);
  assert.equal(env.d.prepare("SELECT COUNT(*) AS n FROM goodbyes").get().n, 0);
});

test("the admin page gets the reasons and the words, and old ones go", async () => {
  const env = newEnv(), post = routes()["POST /goodbye"];
  env.d.exec("INSERT INTO goodbyes (day, why, said, had, ver, sys, gpu, log) VALUES ('2026-01-01', 'slow', 'old', '', '2.0.1', '', '', '')");
  for (const a of [ok, { ...ok, said: "" }, { ...ok, why: "", said: "just because", had: "" }]) await post(req(a), env);
  const g = await goodbyes(env);
  assert.deepEqual([g.n, g.by.broken, g.by.none.n], [3, { n: 2, had: { day: 2 } }, 1]);
  assert.deepEqual(g.said.map((x) => x.said), ["just because", "no key worked"]);
});

test("the app, the server and the admin page know the same reasons", () => {
  const app = readFileSync(new URL("../../prototype-native/src/setup/goodbye.rs", import.meta.url), "utf8"), page = readFileSync(new URL("../site/admin-pages.js", import.meta.url), "utf8");
  const inApp = [...app.slice(app.indexOf("const REASONS"), app.indexOf("];", app.indexOf("const REASONS"))).matchAll(/\("([a-z]+)", "([^"]+)"\)/g)];
  assert.deepEqual(inApp.map((m) => m[1]), [...WHY, "again"]);
  for (const [, key, text] of inApp) if (key !== "again") assert.ok(page.includes(`${key}: "${text}"`), key);
});

test("the whole way: an answer comes in and the admin page's numbers have it", async () => {
  const S = await testSite();
  assert.deepEqual(await (await S.get("/goodbye", {})).json(), { ask: true });
  const r = await S.get("/goodbye", { method: "POST", headers: { "cf-connecting-ip": "203.0.113.7", "content-type": "application/json" }, body: JSON.stringify(ok) });
  assert.equal(r.status, 200);
  const j = await (await S.get("/admin/stats", { headers: { "x-admin-key": S.env.ADMIN_KEY, "cf-connecting-ip": "203.0.113.81" } })).json();
  assert.deepEqual([j.byes.n, j.byes.said[0].said], [1, "no key worked"]);
});

test("every night the old ones go, also when nobody answers any more", async () => {
  const env = newEnv(), t = Date.UTC(2026, 11, 25) / 1000;
  for (const day of ["2026-09-25", "2026-09-26", "2026-09-27", "2026-12-24"]) env.d.exec(`INSERT INTO goodbyes (day, why, said, had, ver, sys, gpu, log) VALUES ('${day}', 'slow', '', '', '2.0.66', '', '', '')`);
  await oldGoodbyes(env, t);
  assert.deepEqual(env.d.prepare("SELECT day FROM goodbyes ORDER BY day").all().map((r) => r.day), ["2026-09-26", "2026-09-27", "2026-12-24"]);
});
