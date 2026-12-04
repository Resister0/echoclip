// The moderation team on profiles: moderators get the Moderator badge by themselves, helpers don't, and a missing mods
// table means nobody is on the team.
import { test } from "node:test";
import assert from "node:assert/strict";
import { badgesOf, teamLevel } from "../src/badges.js";

// a stand-in for D1 that knows the mods table and nothing given by hand
function db(mods, { noTable = false } = {}) {
  return {
    prepare(sql) {
      return {
        args: [],
        bind(...a) { return { ...this, args: a }; },
        async first() {
          if (/FROM mods/.test(sql)) { if (noTable) throw new Error("no such table: mods"); return mods[this.args[0]] || null; }
          return null;
        },
        async all() { return { results: [] }; },
      };
    },
  };
}
const sup = { on: false, since: 0, early: false, years: 0 };
const prof = (id) => ({ user_id: id, created: Date.UTC(2027, 5, 1) / 1000 });
const ids = async (env, id) => (await badgesOf(env, prof(id), sup)).map((b) => b.id);

test("team level", async () => {
  const env = { DB: db({ a: { level: "mod" }, b: { level: "helper" }, c: { level: null } }) };
  assert.equal(await teamLevel(env, "a"), "mod");
  assert.equal(await teamLevel(env, "b"), "helper");
  assert.equal(await teamLevel(env, "c"), "mod");
  assert.equal(await teamLevel(env, "x"), "");
  assert.equal(await teamLevel({ DB: db({}, { noTable: true }) }, "a"), "");
});

test("moderators get the badge, helpers and others don't", async () => {
  const env = { DB: db({ a: { level: "mod" }, b: { level: "helper" } }) };
  assert.deepEqual(await ids(env, "a"), ["mod"]);
  assert.deepEqual(await ids(env, "b"), []);
  assert.deepEqual(await ids(env, "x"), []);
});
