import test from "node:test";
import assert from "node:assert/strict";
import { personOf, peopleList } from "../src/people.js";

test("personOf: paid, given and free plans", () => {
  assert.equal(personOf({ email: "a@x.io", plan: "500 GB", polar_sub: "sub_1" }, {}).pay, "paid");
  const g = personOf({ email: "b@x.io", plan: "1 TB", polar_sub: "gift:admin", plan_until: 99 }, {});
  assert.equal(g.pay, "gift"); assert.equal(g.until, 99);
  // a left-over subscription id on a free plan isn't paying
  assert.equal(personOf({ email: "c@x.io", plan: "free", polar_sub: "sub_2" }, {}).pay, "");
  assert.equal(personOf({ email: "a@x.io", plan: "500 GB", polar_sub: "sub_1", sub_cents: 499 }, {}).cents, 499);
  assert.equal(g.cents, undefined, "Premium given by hand has no price");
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

test("personOf: Discord linked, and made with Discord (6 Dec 2026 on)", () => {
  const made = personOf({ email: "f@x.io", plan: "free", discord_name: "kimbo", discord_id: "123456789012345678", discord_made: 1 }, {});
  assert.equal(made.did, "123456789012345678"); assert.equal(made.discord, "kimbo"); assert.equal(made.dmade, true);
  const linked = personOf({ email: "g@x.io", plan: "free", discord_name: "kimbo", discord_made: 0 }, {});
  assert.equal(linked.dmade, false);
});

test("personOf: a given plan next to a paid one shows as given too", () => {
  const p = personOf({ email: "h@x.io", plan: "1 TB", polar_sub: "sub_1", gift_gb: 500, gift_until: 0 }, {});
  assert.equal(p.pay, "paid"); assert.equal(p.given, 500);
  assert.equal(personOf({ email: "i@x.io", plan: "500 GB", polar_sub: "gift:admin", gift_gb: 500 }, {}).given, 0, "the given plan itself isn't 'too'");
  assert.equal(personOf({ email: "j@x.io", plan: "1 TB", polar_sub: "sub_1", gift_gb: 500, gift_until: 1 }, {}).given, 0, "run out");
});

test("POST /admin/person about: an account without a profile still shows its links, and only to the admin", async () => {
  const { peopleRoutes } = await import("../src/people.js");
  const DB = { prepare: (sql) => {
    const q = { first: async () => (/FROM users WHERE email/.test(sql) ? { id: "u9", email: "n@x.io", plan: "free" } : /FROM users WHERE id/.test(sql) ? { created: 5 } : null),
      all: async () => ({ results: /FROM shares/.test(sql) ? [{ id: "abc12345", title: "Unfair", created: 9, views: 1 }] : [] }) };
    return { ...q, bind: () => q };
  } };
  let admin = false;
  const L = { adminDenied: async () => (admin ? null : new Response("no", { status: 403 })), body: async (r) => r.b, json: (x) => x,
    fail: (e, status = 400) => ({ error: e, status }), reasons: () => ({}) };
  const R = peopleRoutes(L)["POST /admin/person"];
  assert.equal((await R({ b: { who: "n@x.io", what: "about" } }, { DB })).status, 403, "not the admin");
  admin = true;
  const x = await R({ b: { who: "n@x.io", what: "about" } }, { DB });
  assert.equal(x.handle, ""); assert.deepEqual(x.shares.map((s) => s.title), ["Unfair"]); assert.deepEqual(x.notes, []);
});
