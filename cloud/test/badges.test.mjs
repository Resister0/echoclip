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

// The share page and the profile draw the same hover box: name, what it's for, and since when.
test("a badge carries its hover box", async () => {
  const { badgeHtml } = await import("../src/badges.js");
  const given = badgeHtml({ id: "admin", name: "Admin", about: "Runs Echo & its community", icon: "M1 1", color: "#e0483f", at: Date.UTC(2026, 11, 2) / 1000 }, 0, 0);
  assert.match(given, /class="tip"/);
  assert.match(given, /<b>Admin<\/b>Runs Echo &amp; its community<em>Given December 2026<\/em>/);
  const prem = badgeHtml({ id: "premium", name: "Echo Premium", about: "Has Echo Premium", icon: "M1 1", color: "#ff5c9a" }, Date.UTC(2026, 10, 5) / 1000, 0);
  assert.match(prem, /bd shine/);
  assert.match(prem, /Since November 2026/);
  assert.doesNotMatch(badgeHtml({ id: "tester", name: "Tester", about: "x", icon: "M1 1", color: "#000" }, 0, 0), /<em>/);
});

test("Tipped Echo is given by the admin, not by moderators", async () => {
  const { BADGES, GIVEN } = await import("../src/badges.js"), { MOD_BADGES } = await import("../src/mod.js");
  assert.ok(GIVEN.includes("tipped") && !MOD_BADGES.includes("tipped"));
  assert.ok(GIVEN.every((k) => BADGES[k] && BADGES[k].length === 4));
  assert.equal(new Set(Object.values(BADGES).map((b) => b[3])).size, Object.keys(BADGES).length, "every badge has a colour of its own");
});
