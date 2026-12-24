// Accounts over their plan: the emails, the 30 days, what goes and what stays. Also for somebody who switched to a smaller plan and pays on.
import { test } from "node:test";
import assert from "node:assert/strict";
import { enforceQuota } from "../src/overplan.js";
import { settle } from "../src/planstate.js";
import { testSite } from "./testsite.mjs";

const DAY = 86400, NOW = Math.floor(Date.now() / 1000), G = 1e9;
const { db, env } = await testSite(), files = new Map(), mails = [];
env.BUCKET = { list: async () => ({ objects: [...files].map(([key, o]) => ({ key, ...o })), truncated: false }), delete: async (k) => { for (const x of [k].flat()) files.delete(x); }, head: async () => null, get: async () => null, put: async () => { } };
const run = (mailed = true) => enforceQuota(env, { migrate: async () => { }, firstUpload: (o) => o.up, mail: async (e, to, subject, text) => { mails.push(`${subject}\n${text}`); return mailed; },
  usage: async (e, u) => { const n = [...files.values()].reduce((a, o) => a + o.size, 0); db.prepare("UPDATE users SET used_bytes = ? WHERE id = ?").run(n, u.id); return n; } });
const me = () => db.prepare("SELECT * FROM users WHERE id = 'u2'").get();
const start = (paid, used) => {
  mails.length = 0; files.clear(); db.prepare("DELETE FROM shares WHERE id = 'over0001'").run();
  for (let i = 0; i < 4; i++) files.set(`u/u2/Echo/Game/c${i}.mp4`, { size: used * G / 4, up: NOW - (90 - i) * DAY });
  db.prepare("UPDATE users SET paid_sub = ?, paid_gb = ?, polar_sub = ?, plan = ?, quota_bytes = ?, used_bytes = ?, over_since = 0, over_stage = 0 WHERE id = 'u2'").run(paid ? "s1" : null, paid, paid ? "s1" : null, paid ? `${paid} GB` : "free", (paid || 5) * G, used * G);
};
const wait = (days) => db.prepare("UPDATE users SET over_since = over_since - ? WHERE id = 'u2'").run(days * DAY);

test("a smaller plan that is paid for: an email, a reminder, and after 30 days the oldest go until it fits", async () => {
  start(50, 80);
  await run();
  assert.ok(me().over_since >= NOW && files.size === 4 && mails.length === 1);
  assert.match(mails[0], /more than your 50 GB plan[^]*switch to a smaller one[^]*switch to a bigger plan at echoclip\.link\/pricing/);
  await run(); assert.equal(mails.length, 1, "once");
  wait(24); await run();
  assert.equal(mails.length, 2); assert.match(mails[1], /^Reminder[^]*switch to a bigger plan/); assert.equal(files.size, 4);
  wait(6); await run();
  assert.deepEqual([...files.keys()], ["u/u2/Echo/Game/c2.mp4", "u/u2/Echo/Game/c3.mp4"]);
  assert.equal(me().over_since, 0);
});
test("a clip with a working link goes last", async () => {
  start(50, 80); db.prepare("INSERT INTO shares (id, user_id, key, created, expires) VALUES ('over0001', 'u2', 'u/u2/Echo/Game/c0.mp4', ?, 0)").run(NOW);
  await run(); wait(31); db.prepare("UPDATE users SET over_stage = 2 WHERE id = 'u2'").run(); await run();
  assert.ok(files.has("u/u2/Echo/Game/c0.mp4") && files.size === 2);
});
test("a plan that fits, or is over by a hair, is left alone", async () => {
  for (const used of [49, 50, 50.9]) { start(50, used); await run(); assert.deepEqual([mails.length, me().over_since, files.size], [0, 0, 4], String(used)); }
});
test("no email, no countdown", async () => {
  start(50, 80); await run(false);
  assert.deepEqual([me().over_since, files.size], [0, 4]);
});
test("making room stops it, and so does another size: a smaller one starts its own 30 days", async () => {
  start(50, 80); await run(); files.delete("u/u2/Echo/Game/c0.mp4"); files.delete("u/u2/Echo/Game/c1.mp4"); await run();
  assert.equal(me().over_since, 0);
  for (const gb of [250, 0]) {
    start(50, 80); await run(); wait(29);
    db.prepare("UPDATE users SET paid_gb = ?, paid_sub = ? WHERE id = 'u2'").run(gb, gb ? "s1" : null);
    await settle(env, "u2", 5 * G);
    assert.equal(me().over_since, 0);
    await run();
    assert.equal(files.size, 4, "nothing goes that night");
    assert.equal(me().over_since > 0, gb === 0);
  }
});
test("an ended plan works as before", async () => {
  start(0, 20); await run();
  assert.match(mails[0], /more than your 5 GB plan[^]*get a plan again/);
  wait(31); await run(); assert.deepEqual([...files.keys()], ["u/u2/Echo/Game/c3.mp4"], "the newest stays");
});
