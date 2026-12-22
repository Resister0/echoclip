import test from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { WEBUSE_TABLES, countSave, noteSigned, noteUse, webUse } from "../src/webuse.js";

function setup() {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE users (id TEXT PRIMARY KEY, email TEXT, plan TEXT); CREATE TABLE profiles (user_id TEXT PRIMARY KEY, theme TEXT)");
  for (const q of WEBUSE_TABLES) db.exec(q);
  const env = { DB: { prepare: (sql) => { let v = []; const s = { bind: (...x) => { v = x; return s; },
    run: async () => db.prepare(sql).run(...v), all: async () => ({ results: db.prepare(sql).all(...v) }) }; return s; } } };
  const user = (id, theme = null, plan = "free") => {
    db.prepare("INSERT INTO users VALUES (?, ?, ?)").run(id, `${id}@x.example`, plan);
    db.prepare("INSERT INTO profiles VALUES (?, ?)").run(id, theme);
  };
  return { db, env, user };
}
const req = (token) => new Request("https://x.example/", { headers: token ? { authorization: `Bearer ${token}` } : {} });
const ok = () => new Response("{}", { status: 200 });

test("sign in, open Customize, save: one person, each step once", async () => {
  const { env, user } = setup(); user("ana");
  await noteSigned(env, "ana", "discord");
  await noteSigned(env, "ana", "email");
  for (let i = 0; i < 3; i++) await noteUse(env, req("site_1"), "ana", "opened");
  await countSave(env, req("site_1"), "ana", ok());
  const r = await webUse(env);
  assert.deepEqual([r.people, r.new_7d, r.opened, r.saved, r.saved_7d], [1, 1, 1, 1, 1]);
  assert.deepEqual(r.how, { email: 0, discord: 1, echo: 0, before: 0 }, "the first way in counts");
});

test("Echo's own calls and failed saves don't count", async () => {
  const { env, user } = setup(); user("bo");
  await noteUse(env, req("abc"), "bo", "opened");
  await noteUse(env, req(""), "bo", "opened");
  await countSave(env, req("abc"), "bo", ok());
  const no = await countSave(env, req("site_1"), "bo", new Response("{}", { status: 400 }));
  assert.equal(no.status, 400, "the answer goes through unchanged");
  assert.equal((await webUse(env)).people, 0);
});

test("people from before the counting: a saved theme, or an old sign-in that comes back", async () => {
  const { env, user } = setup(); user("cy", "{}"); user("di"); user("no"); user("pc", "{}", "device");
  await noteUse(env, req("site_1"), "di", "opened");
  const r = await webUse(env);
  assert.deepEqual([r.people, r.new_7d, r.opened, r.saved, r.saved_7d, r.how.before], [2, 0, 2, 1, 0, 2]);
  assert.equal(r.list.find((x) => x.email.startsWith("cy")).saved, 0, "no made-up date");
});

test("counting that fails never stops a sign-in or a save", async () => {
  const env = { DB: { prepare: () => { throw new Error("no database"); } } };
  await assert.doesNotReject(async () => {
    await noteSigned(env, "x", "email");
    assert.equal((await countSave(env, req("site_1"), "x", ok())).status, 200);
  });
});
