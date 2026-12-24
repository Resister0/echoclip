// The nightly backup can really be put back: a filled database, its backup as the server makes it, an empty database, the same rows.
import test from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { testSite } from "./testsite.mjs";
import { LEFT_OUT, statements } from "../tools/restore-db.mjs";

const S = await testSite();
const tables = (db) => db.prepare("SELECT name, sql FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").all();
const rows = (db, t) => db.prepare(`SELECT * FROM "${t}"`).all().map((r) => JSON.stringify(r)).sort();
const backup = (db) => JSON.parse(JSON.stringify({ made: "2026-12-23T03:00:00Z", tables: Object.fromEntries(tables(db).map((t) => [t.name, db.prepare(`SELECT * FROM "${t.name}"`).all()])) }));
const empty = () => { const db = new DatabaseSync(":memory:"); for (const t of tables(S.db)) db.exec(t.sql); return db; };

S.db.exec("INSERT INTO comments (id, share_id, user_id, text, at) VALUES (77, 'every001', 'u4', 'it''s \"fine\"; -- DROP TABLE users\nåäö 🎮', 1)");
S.db.prepare("UPDATE profiles SET bio = ? WHERE user_id = 'u1'").run("a\0b");
S.db.exec("INSERT INTO limits (k, n, reset) VALUES ('x', 1, 1)");

test("everything comes back as it was", () => {
  const db = empty(), dump = backup(S.db);
  for (const q of statements(dump)) db.exec(q);
  let n = 0;
  for (const { name } of tables(S.db)) {
    if (LEFT_OUT.includes(name)) { assert.equal(rows(db, name).length, 0, name); continue; }
    assert.deepEqual(rows(db, name), rows(S.db, name), name); n += rows(db, name).length;
  }
  assert.ok(n > 20, `${n} rows`);
});

test("into a database with nothing in it: the server's own backup brings the tables and indexes too", async () => {
  // as backupDb asks for them
  const dump = backup(S.db);
  dump.schema = S.db.prepare("SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%'").all().map((x) => ({ ...x }));
  const db = new DatabaseSync(":memory:");
  for (const twice of [0, 1]) for (const q of statements(dump)) db.exec(q);
  const names = (d) => d.prepare("SELECT type, name FROM sqlite_master WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite_%' ORDER BY type, name").all().map((x) => `${x.type} ${x.name}`);
  assert.deepEqual(names(db), names(S.db));
  assert.deepEqual(rows(db, "users"), rows(S.db, "users"));
});

test("rows that are there stay, unless they're to be replaced; one table alone", () => {
  const db = empty(), dump = backup(S.db);
  for (const q of statements(dump, { only: ["profiles"] })) db.exec(q);
  assert.equal(rows(db, "users").length, 0);
  db.exec("UPDATE profiles SET name = 'newer' WHERE user_id = 'u4'");
  const name = () => db.prepare("SELECT name FROM profiles WHERE user_id = 'u4'").get().name;
  for (const q of statements(dump, { only: ["profiles"] })) db.exec(q);
  assert.equal(name(), "newer");
  for (const q of statements(dump, { only: ["profiles"], replace: true })) db.exec(q);
  assert.notEqual(name(), "newer");
  assert.throws(() => statements(dump, { only: ["profile"] }), /not in this backup: profile/);
});

test("no statement is longer than D1 takes", () => {
  const dump = { tables: { t: Array.from({ length: 5000 }, (_, i) => ({ a: i, b: "ø".repeat(60) })) } };
  const q = statements(dump);
  assert.ok(q.length > 5 && q.every((x) => Buffer.byteLength(x) < 100000));
  assert.equal(q.join("").match(/\('?\d+/g).length, 5000);
});
