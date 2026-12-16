// A Replace trim of a shared clip (16 Dec 2026): the links' Discord copies and the hidden share-first original of the
// untrimmed clip must not stay watchable; a smaller copy of the same clip (same hash) keeps them.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { contentChanged, endStale, hiddenPlays, oldContentGoes } from "../src/stalecopy.js";

function world() {
  const db = new DatabaseSync(":memory:");
  db.exec(`CREATE TABLE shares (id TEXT PRIMARY KEY, key TEXT NOT NULL);
    CREATE TABLE swaps (key TEXT PRIMARY KEY, tmp TEXT NOT NULL, done INTEGER NOT NULL DEFAULT 0, stale INTEGER NOT NULL DEFAULT 0)`);
  const stmt = (sql) => ({
    bind: (...v) => ({
      all: async () => ({ results: db.prepare(sql).all(...v) }),
      first: async () => db.prepare(sql).get(...v) ?? null,
      run: async () => db.prepare(sql).run(...v),
    }),
  });
  const r2 = new Set();
  const env = {
    DB: { prepare: stmt },
    BUCKET: { delete: async (keys) => [].concat(keys).forEach((k) => r2.delete(k)), head: async (k) => (r2.has(k) ? { size: 1 } : null) },
  };
  return { db, r2, env };
}

test("only a changed hash counts as new content", () => {
  assert.equal(contentChanged("a", "b"), true);
  assert.equal(contentChanged("a", "a"), false, "the same clip made smaller");
  assert.equal(contentChanged(null, "b"), false, "uploaded by an Echo without hashes");
  assert.equal(contentChanged("a", null), false);
});

test("a Replace trim drops every link's Discord copy of the old clip", async () => {
  const { db, r2, env } = world();
  db.exec("INSERT INTO shares VALUES ('s1', 'u/1/Echo/a.mp4'), ('s2', 'u/1/Echo/a.mp4'), ('s3', 'u/1/Echo/b.mp4')");
  ["pv/s1.mp4", "pv/s2.mp4", "pv/s3.mp4"].forEach((k) => r2.add(k));
  assert.equal(await oldContentGoes(env, "u/1/Echo/a.mp4", "old", "same-again"), true);
  assert.deepEqual([...r2], ["pv/s3.mp4"], "another clip's copy stays");
});

test("the same clip made smaller keeps its links' Discord copies", async () => {
  const { db, r2, env } = world();
  db.exec("INSERT INTO shares VALUES ('s1', 'u/1/Echo/a.mp4')");
  r2.add("pv/s1.mp4");
  assert.equal(await oldContentGoes(env, "u/1/Echo/a.mp4", "h", "h"), false);
  assert.equal(await oldContentGoes(env, "u/1/Echo/a.mp4", null, "h"), false);
  assert.ok(r2.has("pv/s1.mp4"));
});

test("after a finished swap the untrimmed original isn't played for the grace time", async () => {
  const { db, r2, env } = world();
  db.exec("INSERT INTO swaps VALUES ('u/1/Echo/a.mp4', 'u/1/Echo/.swap/x.mp4', 1000, 0)");
  r2.add("u/1/Echo/.swap/x.mp4");
  await oldContentGoes(env, "u/1/Echo/a.mp4", "old", "new");
  assert.ok(!r2.has("u/1/Echo/.swap/x.mp4"));
  assert.equal(db.prepare("SELECT tmp FROM swaps").get().tmp, "", "the row stays for a late Echo");
});

test("a pending swap keeps playing its original until the trimmed clip is in, then it goes at the swap's end", async () => {
  const { db, r2, env } = world();
  const key = "u/1/Echo/a.mp4", tmp = "u/1/Echo/.swap/x.mp4";
  db.exec(`INSERT INTO swaps VALUES ('${key}', '${tmp}', 0, 0)`);
  r2.add(tmp);
  await oldContentGoes(env, key, "old", "new");
  let sw = db.prepare("SELECT * FROM swaps").get();
  assert.equal(sw.stale, 1);
  assert.ok(r2.has(tmp), "nothing else to play yet");
  assert.equal(await hiddenPlays(env, sw, key), true, "the trimmed upload isn't in yet");
  r2.add(key);   // the trimmed clip is in
  assert.equal(await hiddenPlays(env, sw, key), false, "never the old one next to the new one");
  db.exec("UPDATE swaps SET done = 2000");   // /upload/swap
  await endStale(env, key);
  assert.ok(!r2.has(tmp));
  sw = db.prepare("SELECT * FROM swaps").get();
  assert.equal(sw.tmp, "");
});

test("an ordinary swap keeps its original for the grace time", async () => {
  const { db, r2, env } = world();
  const key = "u/1/Echo/a.mp4", tmp = "u/1/Echo/.swap/x.mp4";
  db.exec(`INSERT INTO swaps VALUES ('${key}', '${tmp}', 2000, 0)`);
  r2.add(tmp); r2.add(key);
  await endStale(env, key);
  assert.ok(r2.has(tmp));
  assert.equal(await hiddenPlays(env, db.prepare("SELECT * FROM swaps").get(), key), true);
});
