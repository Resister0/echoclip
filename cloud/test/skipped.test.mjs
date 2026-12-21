// The "+ N more updates included" line for somebody on Beta or Dev: only what they skipped, never the whole list.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { asked, keepBuilds, withBuilds } from "../src/skipped.js";

function d1() {
  const db = new DatabaseSync(":memory:");
  const prepare = (sql) => { let a = []; const q = { bind: (...x) => { a = x; return q; }, run: async () => db.prepare(sql).run(...a), all: async () => ({ results: db.prepare(sql).all(...a) }) }; return q; };
  return { db, prepare };
}
// the server's own compare (index.js newer): a beta is older than the Stable it leads up to
const num = (v) => { const [c, p] = v.split("-"); return [...c.split(".").map(Number), p ? Number(p.split(".").pop()) : Infinity]; };
const newer = (a, b) => { const x = num(a), y = num(b); for (let i = 0; i < 4; i++) if (x[i] !== y[i]) return x[i] > y[i]; return false; };
const build = (v, notes, day) => ({ name: `Echo ${v}`, body: `Built from: ${notes}`, published_at: `2026-12-${day}T10:00:00Z` });
const STABLE = [{ version: "2.0.58", notes: "s58", at: 3 }, { version: "2.0.57", notes: "s57", at: 2 }, { version: "2.0.56", notes: "s56", at: 1 }];
async function shown(since, to, over = {}) {
  const env = { DB: d1() };
  await keepBuilds(env, [build("2.0.58-beta.9", "old", 15), build("2.0.59-beta.3", "b3", 17), build("2.0.59-beta.4", "b4", 18), build("2.0.59-dev.6", "d6", 20)]);
  const { latest = "2.0.58", stable = STABLE } = over;
  const list = stable.filter((x) => newer(x.version, since));
  return (await withBuilds(env, { since, to, list, latest, now: [build("2.0.59-beta.5", "b5", 19), null], newer })).map((x) => x.version);
}

test("a beta or dev number is a version; anything else asks for nothing", () => {
  for (const v of ["2.0.58", "v2.0.58", "2.0.59-beta.4", "2.0.59-dev.12"]) assert.equal(asked(v).v, v.replace(/^v/, ""));
  assert.equal(asked(null).v, "");
  for (const v of ["2.0.59-rc.1", "2.0", "x", "2.0.59-beta", "2.0.59-beta.4' OR 1"]) assert.ok(asked(v).bad, v);
});

test("on Beta only the betas in between count, also for an Echo that doesn't say what it's going to", async () => {
  assert.deepEqual(await shown("2.0.59-beta.4", "2.0.59-beta.5"), ["2.0.59-beta.5"]);
  assert.deepEqual(await shown("2.0.59-beta.3", ""), ["2.0.59-beta.5", "2.0.59-beta.4"]);
  assert.deepEqual(await shown("2.0.59-beta.5", ""), []);
});

test("from Stable to a beta: the Stables and the betas in between, no dev builds, no betas of a Stable that is out", async () => {
  assert.deepEqual(await shown("2.0.57", "2.0.59-beta.5"), ["2.0.59-beta.5", "2.0.59-beta.4", "2.0.59-beta.3", "2.0.58"]);
  assert.deepEqual(await shown("2.0.58", "2.0.59-dev.6"), ["2.0.59-dev.6", "2.0.59-beta.5", "2.0.59-beta.4", "2.0.59-beta.3"]);
});

test("Stable stays as it was, and so does a beta that gets its Stable", async () => {
  assert.deepEqual(await shown("2.0.57", ""), ["2.0.58"]);
  assert.deepEqual(await shown("2.0.57", "2.0.58"), ["2.0.58"]);
  const out = { latest: "2.0.59", stable: [{ version: "2.0.59", notes: "s59", at: 4 }, ...STABLE] };
  assert.deepEqual(await shown("2.0.59-beta.3", "", out), ["2.0.59"]);
});
