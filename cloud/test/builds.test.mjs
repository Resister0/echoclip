// The newest build on the admin page: building, out as soon as the release part is done, failed, and never waiting for GitHub twice.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { state, lastBuild } from "../src/builds.js";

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
