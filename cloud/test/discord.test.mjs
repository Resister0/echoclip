// Discord through the Echo bot: a /link code works once, roles give and take badges (one given by hand stays),
// the Premium role list says who is out of date, and unlinking hands the role back to the bot to take away.
// A real SQLite stands in for D1.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { DISCORD_TABLES, OUT_COLUMNS, botDone, botLink, botPending, botRoles, discordStart, discordUnlink, roleDone, rolesDue } from "../src/discord.js";

function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE users (id TEXT PRIMARY KEY, email TEXT, plan TEXT, discord_id TEXT, discord_name TEXT, discord_prem INTEGER NOT NULL DEFAULT 0, discord_tip INTEGER NOT NULL DEFAULT 0, pro INTEGER DEFAULT 0)");
  db.exec("CREATE TABLE badges (user_id TEXT NOT NULL, badge TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user_id, badge))");
  db.exec("CREATE TABLE tips (user_id TEXT, state TEXT)"); db.exec("CREATE TABLE coinpays (user_id TEXT, kind TEXT, state TEXT)");
  for (const q of DISCORD_TABLES) db.exec(q);
  for (const [c, type] of OUT_COLUMNS) db.exec(`ALTER TABLE discord_out ADD COLUMN ${c} ${type}`);
  const stmt = (sql, args = []) => ({
    bind: (...a) => stmt(sql, a),
    first: async () => db.prepare(sql).get(...args) ?? null,
    all: async () => ({ results: db.prepare(sql).all(...args) }),
    run: async () => db.prepare(sql).run(...args),
  });
  return { prepare: (sql) => stmt(sql), batch: async (list) => { for (const s of list) await s.run(); return []; }, raw: db };
}
const premiumOf = (u) => !!u.pro;
const badges = (env, id) => env.DB.raw.prepare("SELECT badge FROM badges WHERE user_id = ? ORDER BY badge").all(id).map((r) => r.badge);

test("a code links once, and the Supporter role gives the badge", async () => {
  const env = { DB: d1() };
  env.DB.raw.exec("INSERT INTO users (id, email, plan, pro) VALUES ('u1', 'a@x', 'free', 1)");
  const { code } = await discordStart(env, { id: "u1" });
  assert.match(code, /^[A-Z2-9]{6}$/);
  const r = await botLink(env, code.toLowerCase(), "123456789", "Ann", ["supporter", "member"], premiumOf);
  assert.deepEqual(r, { ok: true, premium: true, tipped: false });
  assert.deepEqual(badges(env, "u1"), ["supporter"]);
  // the same code a second time does nothing
  assert.equal((await botLink(env, code, "987654321", "Bob", [], premiumOf)).ok, false);
  // Premium runs but the role isn't on yet: the bot is asked to give it
  assert.deepEqual(await botPending(env, premiumOf), [{ id: "123456789", on: true }]);
  await botDone(env, "123456789", true);
  assert.deepEqual(await botPending(env, premiumOf), []);
});

test("a role taken away takes its badge, a badge given by hand stays", async () => {
  const env = { DB: d1() };
  env.DB.raw.exec("INSERT INTO users (id, email, plan, discord_id) VALUES ('u2', 'b@x', 'free', '222222222')");
  env.DB.raw.exec("INSERT INTO badges (user_id, badge, at) VALUES ('u2', 'tester', 1)");
  await botRoles(env, "222222222", ["supporter", "tester"]);
  assert.deepEqual(badges(env, "u2"), ["supporter", "tester"]);
  await botRoles(env, "222222222", []);
  assert.deepEqual(badges(env, "u2"), ["tester"]);
  // someone who never linked: nothing happens
  assert.deepEqual(await botRoles(env, "333333333", ["supporter"]), { linked: false });
});

test("unlinking drops the badges from roles and hands the Premium role back to the bot", async () => {
  const env = { DB: d1() };
  env.DB.raw.exec("INSERT INTO users (id, email, plan, discord_id, discord_prem, pro) VALUES ('u3', 'c@x', 'free', '444444444', 1, 1)");
  await botRoles(env, "444444444", ["supporter"]);
  await discordUnlink(env, { id: "u3", discord_id: "444444444", discord_prem: 1 });
  assert.deepEqual(badges(env, "u3"), []);
  assert.deepEqual(await botPending(env, premiumOf), [{ id: "444444444", on: false }]);
  await botDone(env, "444444444", false);
  assert.deepEqual(await botPending(env, premiumOf), []);
});

test("the Tipper role follows the badge: a tip, crypto or by hand gives it, a tip paid back takes it", async () => {
  const env = { DB: d1() }, run = (q) => env.DB.raw.exec(q);
  for (const [id, d] of [["a", "11111"], ["b", "22222"], ["c", "33333"], ["d", "44444"], ["e", "55555"]]) run(`INSERT INTO users (id, email, plan, discord_id) VALUES ('${id}', '${id}@x', 'free', '${d}')`);
  run("INSERT INTO users (id, email, plan) VALUES ('nolink', 'n@x', 'free')");
  run("INSERT INTO tips VALUES ('a', 'paid'), ('d', 'new'), (NULL, 'paid'), ('nolink', 'paid')");
  run("INSERT INTO coinpays VALUES ('b', 'tip', 'paid'), ('e', 'plan', 'paid'), ('e', 'tip', 'review')");
  run("INSERT INTO badges (user_id, badge, at) VALUES ('c', 'tipped', 1)");
  const due = await rolesDue(env, premiumOf);
  assert.deepEqual(due, ["11111", "22222", "33333"].map((id) => ({ id, role: "tipped", on: true })));
  assert.deepEqual(await botPending(env, premiumOf), [], "the bot from before must not give them Echo Premium");
  for (const x of due) await roleDone(env, x.id, x.role, x.on);
  assert.deepEqual(await rolesDue(env, premiumOf), []);
  run("UPDATE tips SET state = 'back' WHERE user_id = 'a'"); run("DELETE FROM badges WHERE user_id = 'c'");
  assert.deepEqual(await rolesDue(env, premiumOf), [{ id: "11111", role: "tipped", on: false }, { id: "33333", role: "tipped", on: false }]);
});

test("a plan that ended takes the Premium role, and only that one", async () => {
  const env = { DB: d1() };
  env.DB.raw.exec("INSERT INTO users (id, email, plan, discord_id, discord_prem, discord_tip, pro) VALUES ('u', 'u@x', 'free', '66666', 1, 1, 0)"); env.DB.raw.exec("INSERT INTO tips VALUES ('u', 'paid')");
  assert.deepEqual(await rolesDue(env, premiumOf), [{ id: "66666", role: "premium", on: false }]);
});

test("left the server and came back: the roles are given again", async () => {
  const env = { DB: d1() };
  env.DB.raw.exec("INSERT INTO users (id, email, plan, discord_id, discord_prem, discord_tip, pro) VALUES ('u', 'u@x', 'free', '77777', 1, 1, 1)"); env.DB.raw.exec("INSERT INTO tips VALUES ('u', 'paid')");
  await botRoles(env, "77777", ["echo premium", "tipper", "member"]);
  assert.deepEqual(await rolesDue(env, premiumOf), [], "nothing to do while they're on");
  await botRoles(env, "77777", []);
  assert.deepEqual((await rolesDue(env, premiumOf)).map((x) => [x.role, x.on]), [["premium", true], ["tipped", true]]);
});

test("unlinking takes both roles, one after the other, and linking again elsewhere knows them", async () => {
  const env = { DB: d1() };
  env.DB.raw.exec("INSERT INTO users (id, email, plan, discord_id, discord_prem, discord_tip, pro) VALUES ('u', 'u@x', 'free', '88888', 1, 1, 1), ('v', 'v@x', 'free', NULL, 0, 0, 0)");
  await discordUnlink(env, { id: "u", discord_id: "88888", discord_prem: 1, discord_tip: 1 });
  assert.deepEqual(await rolesDue(env, premiumOf), [{ id: "88888", role: "premium", on: false }, { id: "88888", role: "tipped", on: false }]);
  await roleDone(env, "88888", "premium", false);
  assert.deepEqual(await rolesDue(env, premiumOf), [{ id: "88888", role: "tipped", on: false }]);
  const { code } = await discordStart(env, { id: "v" });
  await botLink(env, code, "88888", "V", ["tipper"], premiumOf);
  assert.deepEqual(await rolesDue(env, premiumOf), [{ id: "88888", role: "tipped", on: false }], "the new account never tipped, so the role goes");
  await roleDone(env, "88888", "tipped", false);
  assert.deepEqual(await rolesDue(env, premiumOf), []);
});
