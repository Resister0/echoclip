// The moderation menu that the website and Echo share: who gets which line, and that an answer does no more than its line says.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { signIn, testSite } from "./testsite.mjs";
import { actionsOf, callsOf } from "../src/modmenu.js";
import { FORMS } from "../site/modforms.js";
import { rightsOf } from "../src/mod.js";

const S = await testSite(), NOW = Math.floor(Date.now() / 1000);
S.env.ADMIN_EMAIL = "u5@example.com";
S.db.exec(`INSERT INTO mods (user_id, email, added, level) VALUES ('u1', 'u1@example.com', 1, 'helper'), ('u2', 'u2@example.com', 1, 'mod')`);
const H = { helper: await signIn(S.db, "u1", "echo_u1"), mod: await signIn(S.db, "u2", "echo_u2"), nobody: await signIn(S.db, "u4", "echo_u4"), ownerInEcho: await signIn(S.db, "u5", "echo_u5"), owner: await signIn(S.db, "u5", "site_u5") };
S.db.exec("SAVEPOINT start");
const again = () => S.db.exec("ROLLBACK TO start");
const menu = async (who, kind, target) => { const r = await S.get(`/mod/menu?kind=${kind}&target=${encodeURIComponent(target)}`, { headers: H[who] }); return { status: r.status, ...(await r.json()) }; };
const act = async (who, kind, target, act, v = {}) => { const r = await S.get("/mod/do", { method: "POST", headers: H[who], body: JSON.stringify({ kind, target, act, v }) }); return { status: r.status, ...(await r.json()) }; };
const ids = (m) => m.items.map((i) => i.id);
const one = (sql) => S.db.prepare(sql).get();

test("a helper hides and clears, a moderator also suspends and gives badges, only the owner sets roles", async () => {
  again();
  assert.deepEqual(ids(await menu("helper", "s", "longn001")), ["page", "hide", "unlist"]);
  assert.deepEqual(ids(await menu("mod", "s", "longn001")), ["page", "hide", "unlist", "suspend"]);
  assert.deepEqual(ids(await menu("helper", "u", "german")), ["page", "clean"]);
  assert.deepEqual(ids(await menu("mod", "u", "german")), ["badges", "page", "clean", "suspend"]);
  assert.deepEqual(ids(await menu("owner", "u", "longnames_with_20ch")), ["badges", "role", "page", "clean", "suspend"]);
});

test("in Echo the owner is a moderator, never more; for anybody else there's no menu at all", async () => {
  again();
  const m = await menu("ownerInEcho", "u", "longnames_with_20ch");
  assert.deepEqual(ids(m), ["badges", "page", "clean", "suspend"]);
  assert.ok(!m.items.find((i) => i.id === "suspend").form.fields[0].options.some((o) => o[0] === "-1"), "for good is only on the website");
  assert.equal((await act("ownerInEcho", "u", "longnames_with_20ch", "role", { role: "mod" })).status, 400);
  assert.equal((await S.get("/mod/role", { method: "POST", headers: H.ownerInEcho, body: JSON.stringify({ who: "@german", role: "mod" }) })).status, 403);
  assert.equal((await S.get("/staff/me", { headers: H.ownerInEcho })).status, 403);
  assert.equal((await S.get("/staff/me", { headers: H.owner })).status, 200);
  assert.equal((await menu("nobody", "s", "plain001")).status, 403);
  assert.equal((await act("nobody", "s", "plain001", "hide", { why: "x" })).status, 403);
  assert.equal((await (await S.get("/mod/menu?kind=s&target=plain001")).json()).error, "Sign in first");
});

test("hiding a link needs a reason, then the link is down and the log says who", async () => {
  again();
  assert.match((await act("helper", "s", "longn001", "hide", { why: " " })).error, /Say why/);
  assert.deepEqual(await act("helper", "s", "longn001", "hide", { why: "Spam or scam" }), { status: 200, ok: true, gone: true, off: false });
  assert.deepEqual({ ...one("SELECT hidden, hidden_why FROM shares WHERE id = 'longn001'") }, { hidden: 1, hidden_why: "Spam or scam" });
  assert.equal(one("SELECT who FROM mod_log ORDER BY at DESC LIMIT 1").who, "@empty");
});

test("a comment: hidden, and its writer can be suspended from there", async () => {
  again();
  S.db.exec("INSERT INTO comments (id, share_id, user_id, text, at) VALUES (900, 'every001', 'u4', 'spam', 1)");
  const m = await menu("mod", "c", "900");
  assert.deepEqual(ids(m), ["page", "hidec", "suspend"]);
  assert.equal(m.items[2].label, "Suspend @longnames_with_20ch…");
  assert.equal((await act("mod", "c", "900", "hidec", { why: "Spam or scam" })).ok, true);
  assert.equal(one("SELECT hidden FROM comments WHERE id = 900").hidden, 1);
  assert.equal((await act("mod", "c", "900", "suspend", { days: "3", why: "Spam or scam", hide: false })).ok, true);
  assert.ok(one("SELECT until FROM suspended WHERE user_id = 'u4'").until > NOW + 2 * 86400);
  assert.deepEqual(ids(await menu("mod", "c", "900")), ["page", "hidec", "lift"]);
  assert.equal((await act("mod", "c", "900", "lift")).ok, true);
  assert.equal(one("SELECT 1 AS x FROM suspended WHERE user_id = 'u4'"), undefined);
});

test("who it's about comes from the server: another name, id or a longer time in the answer does nothing", async () => {
  again();
  const r = await act("mod", "u", "longnames_with_20ch", "suspend", { days: "3", why: "x", who: "@german", id: "plain001" });
  assert.equal(r.ok, true);
  assert.equal(one("SELECT COUNT(*) AS n FROM suspended WHERE user_id = 'u4'").n, 1);
  assert.equal(one("SELECT COUNT(*) AS n FROM suspended").n, 1);
  again();
  assert.match((await act("mod", "u", "longnames_with_20ch", "suspend", { days: "-1", why: "x" })).error, /30 days/);
  assert.equal((await act("mod", "u", "longnames_with_20ch", "lift")).status, 400, "not suspended: the line isn't there");
  assert.match((await act("mod", "u", "empty", "suspend", { days: "1", why: "x" })).error, /staff/);
  for (const bad of ["page", "takedown", "constructor", "", null, 5]) assert.equal((await act("mod", "s", "longn001", bad)).status, 400, String(bad));
  assert.equal((await act("mod", "s", "longn001", "hide", "text")).status, 400);
  assert.equal((await menu("mod", "c", "77777")).status, 404);
});

test("badges: only the changed ones, only those a moderator may give", async () => {
  again();
  const f = (await menu("mod", "u", "german")).items[0].form, keys = f.fields.map((x) => x.k);
  assert.ok(keys.includes("tester") && !keys.includes("admin"));
  assert.equal((await act("mod", "u", "german", "badges", { tester: true, admin: true, clipper: false })).ok, true);
  assert.deepEqual(S.db.prepare("SELECT badge FROM badges WHERE user_id = 'u5'").all().map((r) => r.badge), ["tester"]);
  assert.equal((await act("mod", "u", "german", "badges", { tester: false })).ok, true);
  assert.equal(one("SELECT COUNT(*) AS n FROM badges WHERE user_id = 'u5'").n, 0);
});

test("open reports: said with their reasons, and gone with one press", async () => {
  again();
  S.db.exec("INSERT INTO reports (kind, target, reason, created, h) VALUES ('u', 'german', 'spam', 1, 'a'), ('u', 'german', 'spam', 2, 'b')");
  const m = await menu("helper", "u", "german");
  assert.deepEqual([m.open, m.reasons.length, m.items[0].id, m.items[0].form], [2, 1, "dismiss", undefined]);
  assert.equal((await act("helper", "u", "german", "dismiss")).ok, true);
  assert.equal((await menu("helper", "u", "german")).open, 0);
});

test("Echo hears who is on the team and how much is reported; nobody else does", async () => {
  again();
  S.db.exec("INSERT INTO reports (kind, target, reason, created, h) VALUES ('s', 'plain001', 'spam', 1, 'a')");
  const me = async (who) => (await (await S.get("/app/community/me", { headers: H[who] })).json()).mod;
  assert.deepEqual([await me("helper"), await me("mod"), await me("ownerInEcho"), await me("nobody")], [{ level: "helper", open: 1 }, { level: "mod", open: 1 }, { level: "mod", open: 1 }, undefined]);
});

test("every line with a form can be answered, and every form Echo gets uses fields it can draw", () => {
  const person = { given: ["tester"], givable: [["tester", "Tester"], ["clipper", "Clipper"]], role: "" };
  for (const kind of ["s", "c", "u"]) for (const suspended of [false, true]) {
    const x = { kind, target: "1", handle: "abc", self: false, suspended, open: 1, listed: true, ...(kind === "u" ? { person } : {}) };
    for (const m of [{ label: "admin" }, { label: "@m", ...rightsOf("mod") }]) for (const i of actionsOf(x, m)) {
      if (i.href) continue;
      assert.ok(callsOf(i.id, x, { why: "x", days: "1", role: "", clipper: true }), i.id);
      for (const f of i.form ? i.form.fields : []) assert.ok([undefined, "check", "select"].includes(f.type) && f.k && f.label, i.id);
    }
  }
  // the website's own buttons use the same forms: a name that isn't there would only show on a click
  const used = [...readFileSync(new URL("../site/modkit.js", import.meta.url), "utf8").matchAll(/FORMS\.(\w+)/g)].map((m) => m[1]);
  assert.ok(used.length > 12 && used.every((k) => typeof FORMS[k] === "function"), used.join());
});

const mod = async (who, what, b) => { const r = await S.get("/mod/" + what, { method: "POST", headers: H[who], body: JSON.stringify(b) }); return { status: r.status, ...(await r.json()) }; };

test("nobody on the team changes somebody else on the team; the owner does", async () => {
  again();
  // u1 (@empty) is a helper, u5 (@german) the owner
  S.db.exec("INSERT INTO shares (id, user_id, key, created) VALUES ('team0001', 'u1', 'u/u1/a.mp4', 1), ('boss0001', 'u5', 'u/u5/a.mp4', 1)");
  for (const at of ["@german", "@empty"]) {
    const name = at.slice(1), id = name === "empty" ? "team0001" : "boss0001";
    for (const [what, b] of [["clean", { who: at, parts: ["bio"] }], ["name", { who: at, name: "x" }], ["profile-handle", { who: at, to: "newname" }], ["profile-handle", { who: "https://echoclip.link/u/" + name, to: "newname" }], ["profile-takedown", { handle: name }], ["takedown", { id }]]) {
      const r = await mod("mod", what, b);
      assert.deepEqual([r.status, /staff/.test(r.error)], [403, true], what + " " + at);
    }
  }
  assert.equal((await mod("helper", "clean", { who: "@german", parts: ["bio"] })).status, 403);
  assert.equal((await act("mod", "u", "german", "clean", { bio: true })).status, 403, "the menu goes the same way");
  assert.equal(one("SELECT COUNT(*) AS n FROM profiles WHERE handle IN ('german', 'empty')").n, 2);
  assert.equal((await mod("owner", "clean", { who: "@empty", parts: ["bio"] })).ok, true);
  assert.equal((await mod("mod", "clean", { who: "@longnames_with_20ch", parts: ["bio"] })).ok, true, "everybody else as before");
  assert.equal((await mod("helper", "clean", { who: "@empty", parts: ["bio"] })).ok, true, "and their own profile");
});

test("the person in the address, or behind a link, is the same one that's checked", async () => {
  again();
  S.db.exec("INSERT INTO shares (id, user_id, key, created, slug) VALUES ('mine0002', 'u2', 'u/u2/b.mp4', 1, 'empty')");
  const bio = one("SELECT bio FROM profiles WHERE user_id = 'u5'").bio;
  for (const [who, what, b] of [["helper", "clean?who=@german", { parts: ["bio", "name"] }], ["mod", "name?who=@empty", { name: "x" }],
    ["mod", "profile-handle", { who: "/s/mine0002/u/german", to: "zzz1" }], ["mod", "profile-handle", { who: "empty", to: "zzz2" }]]) {
    const r = await mod(who, what, b);
    assert.deepEqual([r.status, /staff/.test(r.error)], [403, true], what);
  }
  assert.equal(one("SELECT bio FROM profiles WHERE user_id = 'u5'").bio, bio);
  assert.equal(one("SELECT COUNT(*) AS n FROM profiles WHERE handle IN ('german', 'empty')").n, 2);
  assert.equal((await mod("mod", "clean?who=@longnames_with_20ch", { parts: ["bio"] })).ok, true);
});

test("your own clean-up leaves the reports about you open", async () => {
  again();
  S.db.exec("INSERT INTO reports (kind, target, reason, created, h) VALUES ('u', 'plain', 'spam', 1, 'a'), ('u', 'longnames_with_20ch', 'spam', 1, 'b')");
  assert.equal((await mod("mod", "clean", { who: "@plain", parts: ["color"] })).ok, true);
  assert.equal(one("SELECT status FROM reports WHERE h = 'a'").status, "open");
  await mod("mod", "clean", { who: "@longnames_with_20ch", parts: ["color"] });
  assert.equal(one("SELECT status FROM reports WHERE h = 'b'").status, "done");
});

test("nobody decides about their own link, comment, profile or badges", async () => {
  again();
  S.db.exec(`INSERT INTO shares (id, user_id, key, created, hidden, hidden_why) VALUES ('mine0001', 'u2', 'u/u2/a.mp4', 1, 1, 'x');
    INSERT INTO comments (id, share_id, user_id, text, at, hidden) VALUES (901, 'every001', 'u2', 'spam', 1, 1);
    INSERT INTO reports (kind, target, reason, created, h) VALUES ('s', 'mine0001', 'spam', 1, 'a'), ('c', '901', 'spam', 1, 'b'), ('u', 'plain', 'spam', 1, 'c')`);
  const own = one("SELECT handle FROM profiles WHERE user_id = 'u2'").handle;
  assert.equal(own, "plain");
  for (const [what, b] of [["restore", { id: "mine0001" }], ["showc", { id: 901 }], ["dismiss", { kind: "s", target: "mine0001" }], ["dismiss", { kind: "c", target: "901" }], ["take", { kind: "u", target: "@plain", on: true }], ["badge", { who: "@plain", badge: "tester", on: true }]]) {
    const r = await mod("mod", what, b);
    assert.deepEqual([r.status, /about you/.test(r.error)], [403, true], what);
  }
  assert.ok(!ids(await menu("mod", "s", "mine0001")).includes("dismiss"));
  assert.equal(one("SELECT COUNT(*) AS n FROM reports WHERE status = 'open'").n, 3);
  assert.equal((await mod("helper", "restore", { id: "mine0001" })).ok, true, "somebody else does");
});

test("a suspension by the developer is theirs to end", async () => {
  again();
  assert.equal((await mod("owner", "suspend", { who: "@longnames_with_20ch", days: -1, why: "x" })).ok, true);
  assert.equal((await mod("mod", "suspend", { who: "@longnames_with_20ch", days: 0 })).status, 403);
  assert.equal((await mod("mod", "suspend", { who: "@longnames_with_20ch", days: 1, why: "y" })).status, 403);
  assert.equal(one("SELECT until FROM suspended WHERE user_id = 'u4'").until, 0);
  assert.equal((await mod("owner", "suspend", { who: "@longnames_with_20ch", days: 0 })).ok, true);
  assert.equal((await mod("mod", "suspend", { who: "@longnames_with_20ch", days: 1, why: "y" })).ok, true);
  assert.equal((await mod("mod", "suspend", { who: "@longnames_with_20ch", days: 0 })).ok, true, "their own as before");
});

test("a deleted account leaves the team, and its address leaves the log", async () => {
  again();
  S.db.exec("INSERT INTO mod_log (who, action, target, at) VALUES ('admin', 'added moderator', 'u2@example.com', 1)");
  const r = await S.get("/account/delete", { method: "POST", headers: H.mod, body: JSON.stringify({ confirm: "u2@example.com" }) });
  assert.equal((await r.json()).done, true);
  assert.equal(one("SELECT COUNT(*) AS n FROM mods WHERE user_id = 'u2'").n, 0);
  assert.equal(one("SELECT COUNT(*) AS n FROM mod_log WHERE target LIKE '%u2@%'").n, 0);
});
