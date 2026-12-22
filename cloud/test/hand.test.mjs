// The app-to-website code: works once, runs out after 60 seconds, and the website gets its own "site_" session.
import { test } from "node:test";
import assert from "node:assert/strict";
import { handMake, handUse, safeNext } from "../src/hand.js";

function fakeDb() {
  const codes = new Map(), sessions = [];
  const stmt = (sql, a = []) => ({
    bind: (...x) => stmt(sql, x),
    run: async () => {
      if (sql.startsWith("INSERT INTO hand_codes")) codes.set(a[0], { user_id: a[1], until: a[2] });
      if (sql.startsWith("INSERT INTO sessions")) sessions.push({ hash: a[0], user: a[1] });
      return {};
    },
    first: async () => {
      if (!sql.startsWith("DELETE FROM hand_codes WHERE code_hash")) return null;
      const r = codes.get(a[0]); codes.delete(a[0]); return r || null;
    },
  });
  return { prepare: (sql) => stmt(sql), batch: async (list) => { for (const s of list) await s.run(); }, codes, sessions };
}
const codeOf = (url) => new URLSearchParams(new URL(url).hash.slice(1)).get("c");

test("a code works once and gives a website session", async () => {
  const db = fakeDb(), env = { DB: db };
  const r = await handMake(env, { id: "u1" }, "https://echoclip.link");
  assert.match(r.url, /^https:\/\/echoclip\.link\/auth\/hand#c=[0-9a-f]{48}$/);
  assert.match((await handMake(env, { id: "u1" }, "https://echoclip.link", "/links")).url, /^https:\/\/echoclip\.link\/auth\/hand\?next=%2Flinks#c=[0-9a-f]{48}$/);
  const code = codeOf(r.url);
  assert.ok(![...db.codes.keys()].includes(code), "only the hash is stored");
  const a = await handUse(env, code);
  assert.match(a.token, /^site_[0-9a-f]{64}$/);
  assert.equal(db.sessions[0].user, "u1");
  const b = await handUse(env, code);
  assert.equal(b.status, 410);
});

test("an old code doesn't work, nor a made-up one", async () => {
  const db = fakeDb(), env = { DB: db };
  const r = await handMake(env, { id: "u1" }, "https://echoclip.link");
  for (const v of db.codes.values()) v.until -= 61;
  assert.equal((await handUse(env, codeOf(r.url))).status, 410);
  assert.equal((await handUse(env, "abc")).status, 400);
  assert.equal(db.sessions.length, 0);
});

test("next is only ever a page of this site", () => {
  assert.equal(safeNext("/u/someone"), "/u/someone");
  assert.equal(safeNext("//evil.example"), "/customize");
  assert.equal(safeNext("https://evil.example"), "/customize");
  assert.equal(safeNext("/signin"), "/customize");
  assert.equal(safeNext(""), "/customize");
});
