import test from "node:test";
import assert from "node:assert/strict";
import { personOf, peopleList } from "../src/people.js";

test("personOf: paid, given and free plans", () => {
  assert.equal(personOf({ email: "a@x.io", plan: "500 GB", polar_sub: "sub_1" }, {}).pay, "paid");
  const g = personOf({ email: "b@x.io", plan: "1 TB", polar_sub: "gift:admin", plan_until: 99 }, {});
  assert.equal(g.pay, "gift"); assert.equal(g.until, 99);
  // a left-over subscription id on a free plan isn't paying
  assert.equal(personOf({ email: "c@x.io", plan: "free", polar_sub: "sub_2" }, {}).pay, "");
});

test("personOf: profile bits, suspension and avatar", () => {
  const p = personOf({ email: "d@x.io", plan: "free", handle: "dee", avatar: 3, listed: 0, counts: 1 }, { badges: { clipper: 5 }, mod: "helper", susp: -1 });
  assert.equal(p.avatar, "/u/dee/avatar.jpg?v=3");
  assert.equal(p.listed, false); assert.equal(p.counts, true);
  assert.deepEqual(p.badges, { clipper: 5 }); assert.equal(p.mod, "helper"); assert.equal(p.susp, -1);
  const n = personOf({ email: "e@x.io", plan: "free" }, {});
  assert.equal(n.handle, ""); assert.equal(n.avatar, ""); assert.equal(n.listed, true); assert.equal(n.susp, null);
});

test("peopleList: joins badges, moderators and suspensions by account", async () => {
  const answers = {
    users: [{ id: "u1", email: "a@x.io", plan: "free", handle: "aa" }, { id: "u2", email: "b@x.io", plan: "free" }],
    badges: [{ user_id: "u1", badge: "clipper", at: 7 }], mods: [{ user_id: "u2", level: "mod" }], suspended: [{ user_id: "u1", until: 0 }],
  };
  const DB = { prepare: (sql) => ({ bind: () => ({ all: async () => ({ results: /FROM users/.test(sql) ? answers.users : /FROM badges/.test(sql) ? answers.badges : /FROM mods/.test(sql) ? answers.mods : answers.suspended }) }) }) };
  const r = await peopleList({ DB });
  assert.deepEqual(r.list[0].badges, { clipper: 7 }); assert.equal(r.list[0].susp, -1);
  assert.equal(r.list[1].mod, "mod"); assert.equal(r.list[1].susp, null);
  assert.ok(r.badges.find((b) => b.id === "clipper" && b.name === "Clipper of the week"));
});
