// Badges made and changed on the admin page: what may be saved, that a changed one keeps the code's other fields, that one
// taken away comes back with everybody who had it, that rules count, and that nothing changes while the table is empty.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { BADGES, BADGE_ORDER, BADGE_TABLES, GIVEN, MOD_BADGES, autoBadges, badgeHtml, badgeSet, badgesOf, staffBadges } from "../src/badges.js";
import { KEPT, KIND_TABLES, PIC_MAX, badgePic, badgeRoutes, book, bookOf, cleanKind, kindSet, picOf } from "../src/badgebook.js";
import { EARNED_TABLES, reached } from "../src/earned.js";
import { COIN_TABLES } from "../src/coinpay.js";
import { TIP_TABLES } from "../src/tip.js";

function env({ table = true } = {}) {
  const sql = new DatabaseSync(":memory:"), files = new Map();
  const P = (q, a = []) => ({ bind: (...b) => P(q, b), first: async () => sql.prepare(q).get(...a) || null, all: async () => ({ results: sql.prepare(q).all(...a) }), run: async () => sql.prepare(q).run(...a) });
  sql.exec(`CREATE TABLE shares (id TEXT PRIMARY KEY, user_id TEXT, key TEXT, expires INTEGER DEFAULT 0, views INTEGER DEFAULT 0, kind TEXT DEFAULT 'clip', public INTEGER DEFAULT 0, public_at INTEGER DEFAULT 0, game TEXT, hidden INTEGER DEFAULT 0, gate TEXT);
    CREATE TABLE likes (share_id TEXT, user_id TEXT, at INTEGER); CREATE TABLE profiles (user_id TEXT, handle TEXT); INSERT INTO profiles VALUES ('u1', 'ann'), ('u2', 'bo');
    CREATE TABLE users (id TEXT, invite_n INTEGER DEFAULT 0); INSERT INTO users (id) VALUES ('u1'), ('u2')`);
  for (const t of [...BADGE_TABLES, ...(table ? KIND_TABLES : []), ...EARNED_TABLES, ...COIN_TABLES, ...TIP_TABLES]) sql.exec(t);
  return { sql, files, DB: { prepare: (q) => P(q) }, BUCKET: { put: async (k, b, o) => files.set(k, { body: b, ...o }), get: async (k) => files.get(k) || null } };
}
const sup = { on: false, since: 0, early: false, years: 0 };
const on = (e, u = "u1") => badgesOf(e, { user_id: u, created: Date.UTC(2027, 5, 1) / 1000 }, sup);
const ids = async (e, u) => (await on(e, u)).map((b) => b.id);
const ICON = "M4 4h16v16H4z", NEW = { act: "save", name: "Beta wizard", about: "Tried every beta", icon: ICON, color: "#12abef", tier: 2, shape: "round", how: "hand" };
const PNG = "data:image/png;base64," + Buffer.from([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10, ...Array(120).fill(1)]).toString("base64");

test("an empty table is the badges in the code, and so is a missing one", async () => {
  for (const b of [bookOf([]), await book(env({ table: false }))]) {
    assert.deepEqual(b.order, BADGE_ORDER);
    assert.deepEqual([...b.hand].sort(), [...GIVEN].sort());
    assert.deepEqual([...b.mods].sort(), [...MOD_BADGES].sort());
    for (const k of BADGE_ORDER) assert.deepEqual([b.defs[k].name, b.defs[k].about, b.defs[k].icon, b.defs[k].color], BADGES[k]);
  }
});

test("a badge called Constructor doesn't take the name every object already has", async () => {
  const e = env(), r = await kindSet(e, { ...NEW, name: "Constructor" });
  assert.equal(r.id, "constructor_2");
  assert.equal((await book(e)).defs.constructor_2.name, "Constructor");
  assert.ok(r.kinds.some((k) => k.id === "founder"));
});

test("a new badge can be given at once and shows up with its date", async () => {
  const e = env(), r = await kindSet(e, NEW);
  assert.equal(r.id, "beta_wizard");
  assert.deepEqual(await badgeSet(e, { handle: "ann", badge: "beta_wizard" }), { ok: true });
  const [b] = await on(e);
  assert.deepEqual([b.id, b.name, b.shape, b.tier, b.when.text], ["beta_wizard", "Beta wizard", "round", 2, "Given {}"]);
  assert.match(badgeHtml(b, 0, 0), /class="bd b-round t2".*Given /);
  assert.equal((await badgeSet(e, { handle: "ann", badge: "nothing" })).status, 404);
  // before Early, which stays last
  assert.deepEqual((await book(e)).order.slice(-2), ["beta_wizard", "early"]);
});

test("a changed badge keeps the rest from the code, and goes back to how it was", async () => {
  const e = env();
  const r = await kindSet(e, { act: "save", id: "supporter", name: "Helper", shape: "wide" });
  assert.deepEqual(JSON.parse(e.sql.prepare("SELECT def FROM badge_kinds WHERE id = 'supporter'").get().def), { name: "Helper", shape: "wide" });
  assert.ok(r.kinds.find((k) => k.id === "supporter").changed);
  await badgeSet(e, { handle: "ann", badge: "supporter" });
  const [b] = await on(e);
  assert.deepEqual([b.name, b.about, b.color], ["Helper", BADGES.supporter[1], BADGES.supporter[3]]);
  assert.match(badgeHtml(b, 0, 0), /b-wide.*<b aria-hidden="true">Helper<\/b>/);
  await kindSet(e, { act: "reset", id: "supporter" });
  assert.equal((await on(e))[0].name, "Supporter");
  assert.match((await kindSet(e, { act: "reset", id: (await kindSet(e, NEW)).id })).error, /first version/);
});

test("taken away: nobody shows it, brought back: everybody who had it has it again", async () => {
  const e = env(), { id } = await kindSet(e, NEW);
  for (const h of ["ann", "bo"]) await badgeSet(e, { handle: h, badge: id });
  await kindSet(e, { act: "gone", id });
  assert.deepEqual([await ids(e), await ids(e, "u2")], [[], []]);
  assert.equal((await badgeSet(e, { handle: "ann", badge: id })).status, 404);
  assert.ok((await book(e)).list.find((k) => k.id === id).gone > 0, "the admin page still lists it");
  // a new one with the same name doesn't take over its people
  const again = await kindSet(e, NEW);
  assert.equal(again.id, "beta_wizard_2");
  assert.deepEqual(await ids(e), []);
  await kindSet(e, { act: "gone", id: again.id });
  await kindSet(e, { act: "back", id });
  assert.deepEqual([await ids(e), await ids(e, "u2")], [[id], [id]]);
});

test("the ones Echo uses can be changed but not taken away", async () => {
  const e = env();
  for (const id of KEPT) assert.match((await kindSet(e, { act: "gone", id })).error, /Echo uses/, id);
  // even when a row says so
  e.sql.prepare("INSERT INTO badge_kinds VALUES ('mod', '{}', 5, 5)").run();
  assert.ok(bookOf(e.sql.prepare("SELECT * FROM badge_kinds").all()).defs.mod);
  assert.ok((await kindSet(e, { act: "save", id: "mod", color: "#112233", mods: true })).ok);
  assert.ok(!(await book(e)).mods.includes("mod"), "a moderator can never make moderators' badges");
  e.sql.exec("INSERT INTO badges (user_id, badge, at) VALUES ('u1', 'mod', 1)");
  assert.equal((await staffBadges(e)).u1.color, "#112233");
});

test("rules: views, likes and months, of each kind only the highest", async () => {
  const e = env();
  e.sql.exec("INSERT INTO shares (id, user_id, key, views) VALUES ('a', 'u1', 'k', 6000)");
  assert.deepEqual(await ids(e), ["spotted"]);
  const { id } = await kindSet(e, { ...NEW, name: "Five thousand", how: "rule", kind: "views", n: 5000 });
  const [b, ...rest] = await on(e);
  assert.deepEqual([b.id, b.note, b.when, rest.length], [id, "Best clip: 6,000 views", { text: "Best clip: {} views", n: "6,000" }, 0]);
  assert.match((await badgeSet(e, { handle: "ann", badge: id })).error, /by itself/);
  // the number can change, also of a badge from the code, but not what that one counts
  await kindSet(e, { act: "save", id, n: 7000 });
  await kindSet(e, { act: "save", id: "spotted", n: 6500, kind: "likes" });
  assert.deepEqual(await ids(e), []);
  assert.deepEqual((await book(e)).rules.spotted, ["views", 6500]);
  // the admin's list of accounts goes by the same rules
  assert.deepEqual(autoBadges({}, { views: 7000 }, 1e9, await book(e)), [id]);
  e.sql.exec("UPDATE users SET invite_n = 11 WHERE id = 'u2'");
  assert.deepEqual((await on(e, "u2")).map((x) => [x.id, x.note]), [["crew_leader", "11 friends joined"]]);
  assert.deepEqual(Object.keys(reached({ views: 12000, likes: 100, months: 11 })), ["on_fire", "crowd"]);
});

test("what isn't right isn't saved", async () => {
  const e = env();
  for (const [bad, why] of [[{ name: " " }, /name/], [{ about: "" }, /line/], [{ icon: "M4 4\"><script>" }, /icon/], [{ icon: "4 4" }, /icon/], [{ icon: "M1 1" + " l1 1".repeat(200) }, /icon/],
    [{ color: "red" }, /colour/], [{ tier: 9 }, /rare/], [{ shape: "star" }, /shape/], [{ shape: "pic" }, /picture/], [{ how: "self" }, /hand/], [{ how: "rule", kind: "sql", n: 5 }, /counts/],
    [{ how: "rule", kind: "views", n: 0 }, /number/], [{ how: "rule", kind: "views", n: 1.5 }, /number/], [{ name: "tester" }, /already/]]) assert.match((await kindSet(e, { ...NEW, ...bad })).error || "", why, JSON.stringify(bad));
  assert.equal(e.sql.prepare("SELECT COUNT(*) AS n FROM badge_kinds").get().n, 0);
  assert.equal((await kindSet(e, { act: "save", id: "nope", name: "x" })).status, 404);
  assert.equal(cleanKind({ ...NEW, name: "a".repeat(99) }, null).d.name.length, 30);
  // Echo takes an id with "premium" in it for a badge that runs with the plan
  assert.doesNotMatch((await kindSet(e, { ...NEW, name: "Premium pal" })).id, /premium/);
  assert.equal((await kindSet(e, { ...NEW, name: "日本" })).id, "badge");
});

test("the name and text of a badge are text on the page", async () => {
  const e = env();
  const { id } = await kindSet(e, { ...NEW, name: "<b>x</b>", about: "\"><img src=x>", shape: "wide" });
  await badgeSet(e, { handle: "ann", badge: id });
  assert.doesNotMatch(badgeHtml((await on(e))[0], 0, 0), /<b>x|<img/);
});

test("a picture of its own: checked, kept under a new address, served", async () => {
  const e = env();
  assert.ok(picOf("data:image/svg+xml;base64,PHN2Zz4=").error);
  assert.ok(picOf("data:image/png;base64," + Buffer.from("<svg onload=x>".repeat(20)).toString("base64")).error, "the bytes count, not the name");
  assert.match(picOf("data:image/png;base64," + "A".repeat(PIC_MAX * 1.4 + 9)).error, /too big/);
  const r = await kindSet(e, { ...NEW, shape: "pic", picdata: PNG }), pic = r.kinds.find((k) => k.id === r.id).pic;
  assert.match(pic, /^\/badge\/beta_wizard-[0-9a-f]{12}$/);
  await badgeSet(e, { handle: "ann", badge: r.id });
  const [b] = await on(e);
  assert.equal(b.pic, pic);
  assert.match(badgeHtml(b, 0, 0), new RegExp(`class="bd b-pic t2".*<img src="${pic}"`));
  const got = await badgePic(e, pic);
  assert.deepEqual([got.status, got.headers.get("content-type"), got.headers.get("x-content-type-options")], [200, "image/png", "nosniff"]);
  for (const p of ["/badge/x", "/badge/../look/u1/bg", "/badge/beta_wizard-000000000000"]) assert.equal((await badgePic(e, p)).status, 404);
  // the picture stays when the shape goes back to a medal, but isn't sent
  await kindSet(e, { act: "save", id: r.id, shape: "medal" });
  assert.equal((await on(e))[0].pic, undefined);
});

test("the order is the admin's, and a list from an old page isn't taken", async () => {
  const e = env(), { id } = await kindSet(e, NEW), order = (await book(e)).list.map((b) => b.id);
  await kindSet(e, { act: "order", ids: [id, ...order.filter((k) => k !== id)] });
  assert.equal((await book(e)).order[0], id);
  assert.equal((await kindSet(e, { act: "order", ids: [id, id] })).status, 409);
  assert.equal((await kindSet(e, { act: "order", ids: ["gone_long_ago"] })).status, 409);
  // a badge that comes into the code later stands after the one it follows there
  assert.deepEqual(bookOf([{ id: "*order", def: JSON.stringify(BADGE_ORDER.filter((k) => k !== "mod").reverse()) }]).order.length, BADGE_ORDER.length);
});

test("only the admin, and one address for giving and changing", async () => {
  const e = env(), logged = [];
  const R = (denied) => badgeRoutes({ adminDenied: async () => denied, body: (r) => r.json(), json: (o) => ({ status: 200, ...o }), fail: (error, status = 400) => ({ error, status }), badgeSet, log: async (...a) => logged.push(a.slice(1)) })["POST /admin/badge"];
  const ask = (b, h = {}) => new Request("https://x/admin/badge", { method: "POST", body: JSON.stringify(b), headers: h });
  assert.equal((await R({ status: 403 })(ask(NEW), e)).status, 403);
  assert.equal((await book(e)).list.length, BADGE_ORDER.length);
  assert.ok((await R(null)(ask(NEW), e)).kinds);
  assert.deepEqual(logged[0].slice(0, 3), ["admin", "made badge", "Beta wizard"]);
  assert.ok((await R(null)(ask({ handle: "ann", badge: "beta_wizard" }), e)).ok);
  assert.deepEqual(await ids(e), ["beta_wizard"]);
  assert.equal((await R(null)(ask(NEW, { "content-length": "9999999" }), e)).status, 413);
});
