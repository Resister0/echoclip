// Which of Echo's links the server says are gone, and stopping one from the clip's own page.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { endLinks, goneLinks, keyOfLink, openAgain } from "../src/links.js";

function db() {
  const d = new DatabaseSync(":memory:");
  d.exec("CREATE TABLE shares (id TEXT, user_id INTEGER, key TEXT, expires INTEGER DEFAULT 0, hidden INTEGER DEFAULT 0)");
  const add = d.prepare("INSERT INTO shares VALUES (?,?,?,?,?)");
  const t = Math.floor(Date.now() / 1000);
  add.run("live0001", 1, "u/1/Echo/a.mp4", 0, 0);
  add.run("later001", 1, "u/1/Echo/b.mp4", t + 900, 0);
  add.run("ended001", 1, "u/1/Echo/c.mp4", t - 5, 0);
  add.run("other001", 2, "u/2/Echo/d.mp4", 0, 0);
  add.run("otherend", 2, "u/2/Echo/e.mp4", t - 5, 0);
  add.run("taken001", 1, "u/1/Echo/f.mp4", 0, 1);
  return { DB: { prepare: (q) => ({ bind: (...a) => ({ all: async () => ({ results: d.prepare(q).all(...a) }), first: async () => d.prepare(q).get(...a) || null }) }) } };
}

test("gone = ended or nobody's any more; another account's link and one a moderator took down are not", async () => {
  const env = db();
  const ids = ["live0001", "later001", "ended001", "other001", "otherend", "taken001", "never001"];
  assert.deepEqual(await goneLinks(env, { id: 1 }, ids), ["ended001", "never001"]);
  assert.deepEqual(await goneLinks(env, { id: 1 }, []), []);
  // more than one question's worth
  assert.equal((await goneLinks(env, { id: 1 }, Array.from({ length: 200 }, (_, i) => `x${i}`))).length, 200);
});

test("a clip's page stops only a link of the person who asks", async () => {
  const env = db();
  assert.equal(await keyOfLink(env, { id: 1 }, "live0001"), "u/1/Echo/a.mp4");
  assert.equal(await keyOfLink(env, { id: 1 }, "other001"), "");
  assert.equal(await keyOfLink(env, { id: 1 }, "taken001"), "");
  assert.equal(await keyOfLink(env, { id: 1 }, "' OR 1=1"), "");
});

test("a clip that isn't shared any more doesn't come back to the Community page with its next link", async () => {
  const d = new DatabaseSync(":memory:");
  d.exec("CREATE TABLE shares (id TEXT, user_id INTEGER, expires INTEGER, public INTEGER); CREATE TABLE likes (share_id TEXT); CREATE TABLE comments (share_id TEXT)");
  for (const [id, end, pub] of [["mine", 0, 1], ["mod", 0, -1], ["ranout", 50, 1], ["running", 900, 1]]) d.prepare("INSERT INTO shares VALUES (?, 1, ?, ?)").run(id, end, pub);
  d.exec("INSERT INTO likes VALUES ('mine'), ('running'); INSERT INTO comments VALUES ('mine'), ('running')");
  const stmt = (q) => ({ bind: (...a) => ({ run: async () => d.prepare(q).run(...(q.includes("?1") ? [Object.fromEntries(a.map((v, i) => [String(i + 1), v]))] : a)) }) });
  const env = { DB: { prepare: stmt, batch: async (l) => { for (const x of l) await x.run(); } } };
  const pub = (id) => d.prepare("SELECT public FROM shares WHERE id = ?").get(id).public;
  await endLinks(env, { id: 2 }, [], 99);
  await endLinks(env, { id: 1 }, ["mine", "mod"], 99);
  assert.deepEqual([pub("mine"), pub("mod")], [0, -1]);
  assert.deepEqual([d.prepare("SELECT COUNT(*) n FROM likes").get().n, d.prepare("SELECT COUNT(*) n FROM comments").get().n], [1, 1]);
  for (const id of ["mine", "mod", "ranout", "running"]) await openAgain(env, id, 0, 100);
  assert.deepEqual(["mine", "mod", "ranout", "running"].map(pub), [0, -1, 0, 1]);
});
