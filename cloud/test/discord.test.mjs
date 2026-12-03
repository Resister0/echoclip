// Discord through the Echo bot: a /link code works once, roles give and take badges (one given by hand stays),
// the Premium role list says who is out of date, and unlinking hands the role back to the bot to take away.
// A real SQLite stands in for D1.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { DISCORD_TABLES, botDone, botLink, botPending, botRoles, discordStart, discordUnlink } from "../src/discord.js";

function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE users (id TEXT PRIMARY KEY, email TEXT, plan TEXT, discord_id TEXT, discord_name TEXT, discord_prem INTEGER NOT NULL DEFAULT 0, pro INTEGER DEFAULT 0)");
  db.exec("CREATE TABLE badges (user_id TEXT NOT NULL, badge TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user_id, badge))");
  for (const q of DISCORD_TABLES) db.exec(q);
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
  assert.deepEqual(r, { ok: true, premium: true });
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
