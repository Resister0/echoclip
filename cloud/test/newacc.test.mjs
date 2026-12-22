// New accounts from one network: the 30-day cap, the 7-day watch (admin page + alert channel, each once) and that the
// network is only kept as a keyed hash.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { monthProblem, noteNew, clusters, runNewAccWatch, netKey } from "../src/newacc.js";

// D1 on node's own SQLite: prepare / bind / first / all / run / batch
function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE users (id TEXT PRIMARY KEY, email TEXT)");
  const stmt = (sql, args = []) => ({
    bind: (...a) => stmt(sql, a),
    first: async () => db.prepare(sql).get(...args) ?? null,
    all: async () => ({ results: db.prepare(sql).all(...args) }),
    run: async () => { const r = db.prepare(sql).run(...args); return { meta: { changes: Number(r.changes) } }; },
  });
  return { raw: db, prepare: (sql) => stmt(sql), batch: async (list) => { for (const s of list) await s.run(); } };
}
const T = 1_800_000_000, DAY = 86400;
function setup(extra = {}) {
  const env = { DB: d1(), ADMIN_KEY: "k", ...extra };
  const add = async (id, email, net, at) => { env.DB.raw.prepare("INSERT INTO users VALUES (?, ?)").run(id, email); await noteNew(env, net, id, at); };
  return { env, add };
}

test("a network may make 5 new accounts in 30 days, then no more", async () => {
  const { env, add } = setup();
  for (let i = 0; i < 4; i++) await add(`u${i}`, `a${i}@x.io`, "203.0.113.7", T - i * 5 * DAY);
  assert.equal(await monthProblem(env, "203.0.113.7", T), "");
  await add("u4", "a4@x.io", "203.0.113.7", T - DAY);
  assert.match(await monthProblem(env, "203.0.113.7", T), /this month/);
  assert.equal(await monthProblem(env, "10.0.0.1", T), "", "another network is not touched");
  assert.equal(await monthProblem(env, "203.0.113.7", T + 31 * DAY), "", "after 30 days the network can again");
});

test("the network is kept only as a keyed hash", async () => {
  const { env, add } = setup();
  await add("u1", "x@x.io", "203.0.113.7", T);
  const row = env.DB.raw.prepare("SELECT net FROM newacc").get();
  assert.ok(!row.net.includes("203.0") && /^[0-9a-f]{24}$/.test(row.net), row.net);
  assert.equal(row.net, await netKey(env, "203.0.113.7"));
  assert.notEqual(await netKey({ ADMIN_KEY: "other" }, "203.0.113.7"), row.net);
});

test("rows older than 30 days go when a new one comes", async () => {
  const { env, add } = setup();
  await add("old", "o@x.io", "1.1.1.1", T - 40 * DAY);
  await add("new", "n@x.io", "2.2.2.2", T);
  assert.deepEqual(env.DB.raw.prepare("SELECT user_id FROM newacc").all().map((r) => r.user_id), ["new"]);
});

test("3 accounts from one network in 7 days show, 2 don't, deleted ones drop out", async () => {
  const { env, add } = setup();
  await add("a", "p1@x.io", "203.0.113.7", T - 300);
  await add("b", "p12@x.io", "203.0.113.7", T - 200);
  await add("c", "p123@x.io", "203.0.113.7", T - 100);
  await add("d", "one@x.io", "5.5.5.5", T - 100);
  await add("e", "two@x.io", "5.5.5.5", T - 50);
  const c = await clusters(env, T);
  assert.equal(c.length, 1);
  assert.deepEqual(c[0].emails, ["p1@x.io", "p12@x.io", "p123@x.io"]);
  assert.deepEqual(await clusters(env, T + 8 * DAY), [], "older than 7 days");
  env.DB.raw.prepare("DELETE FROM users WHERE id = 'a'").run();
  assert.deepEqual(await clusters(env, T), [], "two left after a delete");
});

test("the alert channel hears about a cluster once", async () => {
  const { env, add } = setup({ ALERT_WEBHOOK: "https://discord.test/hook" });
  for (const id of ["a", "b", "c"]) await add(id, `${id}@x.io`, "9.9.9.9", T - 10);
  const posts = [];
  const post = async (url, init) => { posts.push(JSON.parse(init.body)); return { ok: true }; };
  assert.equal((await runNewAccWatch(env, T, post)).length, 1);
  assert.match(posts[0].content, /3 new Echo Cloud accounts from one network.*a@x.io, b@x.io, c@x.io/);
  assert.deepEqual(posts[0].allowed_mentions, { parse: [] });
  assert.equal((await runNewAccWatch(env, T + 3600, post)).length, 0);
  assert.equal(posts.length, 1);
});
