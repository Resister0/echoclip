// The release sync fetches each version commit once: Stable ones become rows, beta / dev / "[skip ci]" ones are
// remembered so the next sync doesn't fetch them again (they used to be fetched one by one at every sync).
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { syncReleasesIn } from "../src/relsync.js";

function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec("CREATE TABLE releases (version TEXT PRIMARY KEY, notes TEXT NOT NULL, at INTEGER NOT NULL, sha TEXT, built INTEGER)");
  const wrap = (sql) => { const st = db.prepare(sql); let a = []; const q = { bind: (...x) => { a = x; return q; }, first: async () => st.get(...a) ?? null, run: async () => st.run(...a), all: async () => ({ results: st.all(...a) }) }; return q; };
  return { db, prepare: wrap, batch: async (qs) => { for (const q of qs) await q.run(); } };
}
const commit = (sha, msg, date) => ({ sha, commit: { message: msg, committer: { date } } });
const COMMITS = [
  commit("s3", "Editor: lanes", "2026-12-06T20:00:00Z"),
  commit("b1", "Beta: editor fixes", "2026-12-06T16:00:00Z"),
  commit("k1", "Back to 2.0.46 [skip ci]", "2026-12-06T15:00:00Z"),
  commit("s2", "AV1 saves", "2026-12-06T14:00:00Z"),
];
const FILES = { s3: "2.0.47", b1: "2.0.47-beta.1", k1: "2.0.46", s2: "2.0.46" };

test("each commit is fetched once; only Stable versions become rows", async () => {
  const env = { DB: d1() };
  const h = { releaseCols: async () => {}, publicRepo: () => "Resister0/echoclip", now: () => 1000,
    ghFetch: async () => new Response(JSON.stringify(COMMITS), { status: 200 }) };
  const fetched = [];
  const raw = async (url) => { const sha = url.split("/")[5]; fetched.push(sha); return new Response(FILES[sha]); };
  await syncReleasesIn(env, h, raw);
  assert.deepEqual(fetched.sort(), ["b1", "k1", "s2", "s3"]);
  assert.deepEqual(env.DB.db.prepare("SELECT version, notes FROM releases ORDER BY at").all().map((r) => [r.version, r.notes]),
    [["2.0.46", "AV1 saves"], ["2.0.47", "Editor: lanes"]]);
  fetched.length = 0;
  await syncReleasesIn(env, h, raw);
  assert.deepEqual(fetched, [], "nothing fetched again");
});

test("a commit GitHub didn't answer for is tried again next time", async () => {
  const env = { DB: d1() };
  const h = { releaseCols: async () => {}, publicRepo: () => "r/x", now: () => 1,
    ghFetch: async () => new Response(JSON.stringify([commit("s9", "Thing", "2026-12-07T10:00:00Z")]), { status: 200 }) };
  let n = 0;
  await syncReleasesIn(env, h, async () => { n++; return new Response("", { status: 503 }); });
  await syncReleasesIn(env, h, async () => { n++; return new Response("2.0.48"); });
  assert.equal(n, 2);
  assert.equal(env.DB.db.prepare("SELECT version FROM releases").get().version, "2.0.48");
});
