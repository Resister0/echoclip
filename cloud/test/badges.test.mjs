// The moderation team on profiles: moderators get the Moderator badge by themselves, helpers don't, and a missing mods
// table means nobody is on the team.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { badgesOf, isTester, teamLevel } from "../src/badges.js";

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
  assert.match(prem, /bd medal t2 shine|bd edge t2 shine/);
  assert.match(prem, /Since November 2026/);
  assert.doesNotMatch(badgeHtml({ id: "tester", name: "Tester", about: "x", icon: "M1 1", color: "#000" }, 0, 0), /<em>/);
});

test("Tipped Echo is given by the admin, not by moderators", async () => {
  const { BADGES, GIVEN } = await import("../src/badges.js"), { MOD_BADGES } = await import("../src/mod.js");
  assert.ok(GIVEN.includes("tipped") && !MOD_BADGES.includes("tipped"));
  assert.ok(GIVEN.every((k) => BADGES[k] && BADGES[k].length === 4));
  assert.equal(new Set(Object.values(BADGES).map((b) => b[3])).size, Object.keys(BADGES).length, "every badge has a colour of its own");
});

test("every badge has a medal tier, and its markup has the part that gets the shape", async () => {
  const { BADGES, BADGE_TIER, BADGE_LOOK, badgeHtml } = await import("../src/badges.js");
  for (const k of Object.keys(BADGES)) assert.ok([1, 2, 3].includes(BADGE_TIER[k]), k);
  assert.ok(["medal", "edge"].includes(BADGE_LOOK));
  const h = badgeHtml({ id: "founder", name: "Founder", about: "Started Echo", icon: "M4 4h16", color: "#e3b341" }, 0, 0);
  assert.match(h, new RegExp(`class="bd ${BADGE_LOOK} t3"`));
  assert.equal((h.match(/<span class="m">/g) || []).length, 2);   // the badge and the big one in its hover box
});

test("badges show special ones first and the join-date badge last, and every badge has a place", async () => {
  const { BADGES, BADGE_ORDER } = await import("../src/badges.js");
  assert.deepEqual([...BADGE_ORDER].sort(), Object.keys(BADGES).sort(), "every badge once in the order");
  const at = (k) => BADGE_ORDER.indexOf(k);
  assert.equal(BADGE_ORDER[BADGE_ORDER.length - 1], "early");
  assert.ok(at("founder") < at("legendary") && at("legendary") < at("premium") && at("translator") < at("early"));
});

test("the admin list finds the badges that come by themselves, as the profile does", async () => {
  const { autoBadges, EARLY_SUPPORT, EARLY_PROFILE } = await import("../src/badges.js");
  const t = EARLY_SUPPORT + 100;
  const none = { polar_sub: "", sub_cents: 0, plan_until: 0, pcreated: EARLY_PROFILE + 10 };
  assert.deepEqual(autoBadges(none, {}, t), [], "a new free account has none");
  const early = { polar_sub: "sub_1", sub_cents: 500, plan_until: 0, pcreated: EARLY_PROFILE - 10 };
  assert.deepEqual(autoBadges(early, { since: EARLY_SUPPORT - 50, months: 12, tipped: true, views: 12000, likes: 100, shown: 12, top: true }, t),
    ["top", "on_fire", "crowd", "year_round", "early_premium", "years", "premium", "tipped", "early"]);
  const gone = { polar_sub: "gift:x", sub_cents: 0, plan_until: t - 1, pcreated: 0 };
  assert.deepEqual(autoBadges(gone, {}, t), [], "a given plan that ran out is no Premium, and no profile is no Early");
  assert.deepEqual(autoBadges({ ...none, polar_sub: "sub_2", sub_cents: 500 }, { since: t - 10 }, t), ["premium"], "paid first after the early date");
  assert.deepEqual(autoBadges(none, { views: 999, likes: 99, shown: 11 }, t), [], "just under every step");
});

// Testers get the profile perks of Echo Premium (21 Dec 2026): the Tester badge, given by hand or from the Discord role
test("a tester is someone with the Tester badge", async () => {
  const badgeDb = (rows) => ({ prepare(sql) { return { args: [], bind(...a) { return { ...this, args: a }; },
    async first() { if (!/FROM badges/.test(sql)) return null; return rows.some((r) => r[0] === this.args[0] && r[1] === "tester" && /'tester'/.test(sql)) ? { x: 1 } : null; } }; } });
  const env = { DB: badgeDb([["a", "tester"], ["b", "supporter"]]) };
  assert.equal(await isTester(env, "a"), true);
  assert.equal(await isTester(env, "b"), false);
  assert.equal(await isTester(env, "x"), false);
  assert.equal(await isTester({ DB: { prepare() { throw new Error("no such table: badges"); } } }, "a"), false);
});

// Hat-trick is the next step of Clipper of the week (23 Dec 2026): both showed, while views and friends only show their highest
test("a higher step takes the place of the lower one", async () => {
  const { BADGES, STEPS } = await import("../src/badges.js");
  const env = (given, kinds = []) => ({ DB: { prepare: (sql) => ({ bind() { return this; }, async first() { return null; },
    async all() { return { results: /badge_kinds/.test(sql) ? kinds : /FROM badges/.test(sql) ? given.map((badge) => ({ badge, at: 5, note: "" })) : [] }; } }) } });
  assert.deepEqual(await ids(env(["clipper", "tester"]), "u"), ["clipper", "tester"]);
  assert.deepEqual(await ids(env(["clipper", "hattrick", "tester"]), "u"), ["hattrick", "tester"]);
  assert.deepEqual(await ids(env(["clipper", "hattrick"], [{ id: "hattrick", def: "{}", gone: 9 }]), "u"), ["clipper"], "a step that's gone hides nothing");
  const early = (await badgesOf(env([]), prof("u"), { on: true, since: 5, early: true, years: 1 })).map((b) => b.id);
  assert.deepEqual(early, ["early_premium", "years", "premium"], "those say different things and all stay");
  for (const [high, low] of Object.entries(STEPS)) assert.ok(BADGES[high] && BADGES[low], high);
});

// the medals of the three best clips are drawn twice, by medal.css and by Echo's badge_tip.slint: the same gold, silver and bronze
test("the site and Echo have the same metals, and a medal on a clip never moves by itself", () => {
  const css = readFileSync(new URL("../site/medal.css", import.meta.url), "utf8"), app = readFileSync(new URL("../../prototype-native/ui/badge_tip.slint", import.meta.url), "utf8");
  for (const p of [1, 2, 3]) {
    const [, light, dark] = css.match(new RegExp(`\\.place\\.p${p}\\{--m1:(#\\w{6});--m2:(#\\w{6})\\}`));
    for (const [m, c] of [["m1", light], ["m2", dark]]) assert.match(app, new RegExp(`<color> ${m}: .*root\\.place == ${p} \\? ${c} `), `${m} of place ${p}`);
  }
  for (const r of css.match(/[^{}]*\{[^}]*animation:bd-[^}]*\}/g)) for (const one of r.split("{")[0].split(",")) assert.ok(!one.includes(".place") || one.includes(":hover"), one);
});
