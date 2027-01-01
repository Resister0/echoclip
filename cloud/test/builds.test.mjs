// The newest build on the admin page: building, out as soon as the release part is done, failed, and never waiting for GitHub twice.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { state, lastBuild, pick } from "../src/builds.js";

const job = (name, status, conclusion = null, completed_at = "2026-12-19T07:09:38Z") => ({ name, status, conclusion, completed_at });
const run = (status, conclusion = null) => ({ id: 7, name: "Build Echo", head_branch: "beta", head_sha: "abc", status, conclusion, run_started_at: "2026-12-19T06:37:44Z", updated_at: "2026-12-19T07:24:00Z" });

test("building: which parts are done", () => {
  const s = state(run("in_progress"), [job("linux", "completed", "success"), job("windows", "in_progress"), job("release", "queued"), job("something", "queued")], "2.0.59-beta.4");
  assert.equal(s.state, "building"); assert.equal(s.version, "2.0.59-beta.4");
  assert.deepEqual(s.parts, [{ name: "Windows", s: "running" }, { name: "Linux", s: "done" }, { name: "Release", s: "waiting" }]);
});

test("out when the release part is done, also while a test still runs; failed when it never was", () => {
  const out = state(run("in_progress"), [job("release", "completed", "success"), job("update-test", "in_progress")], "2.0.59");
  assert.equal(out.state, "out"); assert.equal(out.done, Date.parse("2026-12-19T07:09:38Z") / 1000);
  assert.equal(state(run("completed", "failure"), [job("windows", "completed", "failure"), job("release", "completed", "skipped")], "2.0.59").state, "failed");
});

test("cancelled by hand isn't failed, unless a part broke first", () => {
  const all = ["windows", "linux", "release"].map((n) => job(n, "completed", "cancelled"));
  const s = state(run("completed", "cancelled"), all, "2.0.61-beta.8");
  assert.equal(s.state, "cancelled"); assert.equal(s.done, Date.parse("2026-12-19T07:24:00Z") / 1000);
  assert.ok(s.parts.every((p) => p.s === "skipped"));
  assert.equal(state(run("completed", "cancelled"), [job("windows", "completed", "failure"), ...all.slice(1)], "2.0.61").state, "failed");
});

test("a build that waits behind another: the running one is shown and the other is named", async () => {
  const a = { ...run("in_progress"), id: 1, head_sha: "one" }, b = { ...run("pending"), id: 2, head_sha: "two", created_at: "2026-12-19T06:40:00Z" }, old = { ...run("completed", "success"), id: 0 };
  assert.deepEqual(pick([b, a, old]), { run: a, next: b });
  assert.deepEqual(pick([b, old]), { run: b, next: null });      // it starts any moment, the old one is long out
  assert.deepEqual(pick([old, a]), { run: old, next: null });
  assert.deepEqual(pick([{ ...a, name: "Other" }]), { run: null, next: null });
  assert.equal(state(b, [], "2.0.67-dev.2").state, "waiting"); assert.equal(state(b, [], "2.0.67-dev.2").done, 0);
  assert.equal(state(run("queued"), [job("linux", "completed", "success"), job("windows", "queued")], "2.0.67").state, "building");
  const d = new DatabaseSync(":memory:");
  const wrap = (sql) => { let v = []; const q = { bind: (...x) => { v = x; return q; }, first: async () => d.prepare(sql).get(...v) ?? null, run: async () => d.prepare(sql).run(...v) }; return q; };
  const env = { DB: { prepare: wrap, batch: async (qs) => { for (const q of qs) await q.run(); } } };
  const gh = async (_e, u) => ({ ok: true, text: async () => (u.includes("two") ? "2.0.67-dev.2" : "2.0.67-dev.1"), json: async () => (u.includes("/runs/1/jobs") ? { jobs: [job("linux", "completed", "success"), job("windows", "in_progress")] } : { workflow_runs: [b, a, old] }) });
  const s = await lastBuild(env, { waitUntil() {} }, gh, 1000);
  assert.deepEqual([s.version, s.state, s.parts.length, s.next.version], ["2.0.67-dev.1", "building", 3, "2.0.67-dev.2"]);
  assert.deepEqual(s.parts[2], { name: "Release", s: "waiting" });
  // it began when its first part did, not when it was sent
  const began = (t) => state(a, [{ ...job("linux", "in_progress"), started_at: "2026-12-19T07:30:00Z" }, { ...job("windows", "queued"), started_at: t }], "2.0.67").since;
  assert.equal(began("2026-12-19T06:40:00Z"), Date.parse("2026-12-19T07:30:00Z") / 1000);
  assert.equal(state(a, [], "2.0.67").since, Date.parse(a.run_started_at) / 1000);
  // everything is through but the update test: it's the one that still turns
  assert.deepEqual(state(a, [job("linux", "completed", "success"), job("update-test", "in_progress")], "2.0.67-dev.1").parts.map((p) => p.s), ["done", "running", "waiting"]);
});

test("an hour later the page gets the build as it is now, and the old copy with its age only when GitHub is slow", async () => {
  const d = new DatabaseSync(":memory:");
  const wrap = (sql) => { let v = []; const q = { bind: (...x) => { v = x; return q; }, first: async () => d.prepare(sql).get(...v) ?? null, run: async () => d.prepare(sql).run(...v) }; return q; };
  const env = { DB: { prepare: wrap, batch: async (qs) => { for (const q of qs) await q.run(); } } };
  let jobs = [job("windows", "in_progress")], slow = 0; const later = [], ctx = { waitUntil: (p) => later.push(p) };
  const gh = async (_e, u) => { if (slow) await new Promise((r) => { setTimeout(r, slow); });
    return { ok: true, text: async () => "2.0.67-dev.2", json: async () => (u.includes("/jobs") ? { jobs } : { workflow_runs: [run("in_progress")] }) }; };
  await lastBuild(env, ctx, gh, 1000);
  jobs = [job("windows", "completed", "success"), job("update-test", "in_progress")];
  const now = await lastBuild(env, ctx, gh, 4600);
  assert.deepEqual([now.age, now.parts[0].s, now.parts.length], [0, "done", 3]);
  jobs = [job("release", "completed", "success")]; slow = 60;
  const old = await lastBuild(env, ctx, gh, 8200, 20);
  assert.deepEqual([old.state, old.age], ["building", 3600]);
  // a page with nothing on it yet doesn't wait at all (30 Dec 2026: GitHub was over half of the time until it was there)
  const at = Date.now(), first = await lastBuild(env, ctx, gh, 8200, 0); assert.deepEqual([first.state, first.age, Date.now() - at < 40], ["building", 3600, true]);
  await Promise.all(later);
  assert.equal((await lastBuild(env, ctx, gh, 8210)).state, "out", "the slow answer is there for the next look");
});

test("read once a minute, the kept copy while GitHub is down", async () => {
  const d = new DatabaseSync(":memory:");
  const wrap = (sql) => { let a = []; const q = { bind: (...x) => { a = x; return q; }, first: async () => d.prepare(sql).get(...a) ?? null, run: async () => d.prepare(sql).run(...a) }; return q; };
  const env = { DB: { prepare: wrap, batch: async (qs) => { for (const q of qs) await q.run(); } } };
  let asked = 0, up = true; const later = [];
  const gh = async (_e, u) => { asked++; if (!up) return { ok: false, status: 502 };
    return { ok: true, text: async () => "2.0.59-beta.4\n", json: async () => (u.includes("/jobs") ? { jobs: [job("release", "completed", "success")] } : { workflow_runs: [{ ...run("completed", "success"), name: "Other" }, run("completed", "success")] }) }; };
  const ctx = { waitUntil: (p) => later.push(p) };
  const one = await lastBuild(env, ctx, gh, 1000);
  assert.deepEqual([one.version, one.state, one.age, asked], ["2.0.59-beta.4", "out", 0, 3]);
  await lastBuild(env, ctx, gh, 1030); assert.equal(asked, 3);
  up = false; const old = await lastBuild(env, ctx, gh, 5000); await Promise.all(later);
  assert.deepEqual([old.version, old.age], ["2.0.59-beta.4", 4000]);
  assert.equal(await lastBuild({ DB: null }, ctx, gh, 1), null);
});
