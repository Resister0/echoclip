// Error reports: what is kept, what is cleaned out of it, the limit, and how the admin page gets them.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { ERR_TABLES, clean, report, grouped, errorList, errorRoutes } from "../src/errreports.js";

test("folders, emails and addresses never stay", () => {
  assert.equal(clean("couldn't write C:\\Users\\Anna Berg\\Videos\\EchoClips\\My clip.mp4: No space"), "couldn't write <path>: No space");
  assert.equal(clean("open '/home/anna/Videos/x y.mp4' failed"), "open '<path>' failed");
  assert.equal(clean("mail a.b@example.com from 10.0.0.4"), "mail <email> from <ip>");
  assert.equal(clean("[h264_amf] encoder->Init() failed with error 1\n"), "[h264_amf] encoder->Init() failed with error 1");
  assert.equal(clean("x".repeat(900)).length, 400);
});

test("only real reports", () => {
  const ok = { kind: "record", err: "no encoder", v: "2.0.59-beta.5", os: "windows", sys: "Windows 11", gpu: "RTX 3060" };
  assert.equal(report(ok).ver, "2.0.59-beta.5");
  for (const bad of [null, {}, { ...ok, kind: "other" }, { ...ok, v: "0.1.0" }, { ...ok, v: "<b>" }, { ...ok, os: "mac" }, { ...ok, err: " " }]) assert.equal(report(bad), null);
});

test("the same error from several PCs is one line", () => {
  const r = { day: "2026-12-20", kind: "record", err: "E", ver: "2.0.59", os: "windows", sys: "Windows 11", gpu: "A", n: 2 };
  const g = grouped([r, { ...r, gpu: "B", ver: "2.0.58", n: 1, day: "2026-12-19" }, { ...r, err: "F", n: 1 }]);
  assert.equal(g.length, 2);
  assert.deepEqual([g[0].n, g[0].vers, g[0].gpus, g[0].last], [3, { "2.0.59": 2, "2.0.58": 1 }, { A: 2, B: 1 }, "2026-12-20"]);
  assert.deepEqual(g[0].by["2.0.58"], { os: { "Windows 11": 1 }, gpus: { B: 1 }, last: "2026-12-19" }, "each version with its own cards");
});

test("the route counts, limits and refuses", async () => {
  const d = new DatabaseSync(":memory:"); ERR_TABLES.forEach((q) => d.exec(q));
  const st = (sql) => { const s = d.prepare(sql); let a = []; const q = { bind: (...x) => { a = x; return q; }, run: async () => s.run(...a), all: async () => ({ results: s.all(...a) }) }; return q; };
  const env = { DB: { prepare: st, batch: async (qs) => { for (const q of qs) await q.run(); } } };
  let left = 3;
  const route = errorRoutes({ json: (o) => ({ status: 200, o }), fail: (msg, status = 400) => ({ status, msg }), allow: async () => left-- > 0, netOf: () => "n" })["POST /app/error"];
  const send = (b, len = 100) => route({ headers: { get: () => String(len) }, text: async () => b }, env);
  const good = JSON.stringify({ kind: "player", err: "libmpv: not found", v: "2.0.59", os: "linux", sys: "Arch", gpu: "AMD" });
  assert.equal((await send(good)).status, 200);
  assert.equal((await send(good)).status, 200);
  assert.equal((await send("{")).status, 400);
  assert.equal((await send(good)).status, 429);
  assert.equal((await send(good, 9999)).status, 413);
  assert.deepEqual((await errorList(env)).map((x) => [x.kind, x.n]), [["player", 2]]);
});
