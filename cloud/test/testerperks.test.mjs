// What testers get of Echo Premium: two ticks on the admin page (Switches), asked by everything that shows or gives it.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { flagsFor } from "../src/switches.js";
import { forgetLooks, lookFree } from "../src/badges.js";
import { signIn, testSite } from "./testsite.mjs";

test("testers have the profile extras and not the link extras, until a tick says otherwise", async () => {
  const S = await testSite();
  const { id: user } = S.db.prepare("SELECT u.id FROM users u JOIN shares s ON s.user_id = u.id AND s.kind != 'image' AND s.hidden = 0 AND s.expires = 0 LIMIT 1").get();
  const link = S.db.prepare("SELECT id FROM shares WHERE user_id = ? AND kind != 'image' AND hidden = 0 AND expires = 0 LIMIT 1").get(user).id;
  S.db.prepare("UPDATE users SET polar_sub = NULL WHERE id = ?").run(user);
  for (const t of ["badges", "mods"]) S.db.prepare(`DELETE FROM ${t} WHERE user_id = ?`).run(user);
  const mine = await signIn(S.db, user);
  const me = (path, b) => S.get(path, { method: b ? "POST" : "GET", headers: mine, ...(b ? { body: JSON.stringify(b) } : {}) });
  const tick = async (name, on) => { const r = await S.get("/admin/switches", { method: "POST", headers: { authorization: `Bearer ${"k".repeat(32)}`, "x-admin-key": "k".repeat(32), "content-type": "application/json" }, body: JSON.stringify({ name, on }) }); assert.equal(r.status, 200); forgetLooks(S.env); };
  const has = async () => {
    const page = await (await me("/profile/me")).json(), save = (await me("/my/links", { id: link, name: "tester-ace" })).status;
    forgetLooks(S.env);
    return { looks: page.premium, drawn: (await lookFree(S.env)).has(user), pins: page.pin_max, links: (await (await me("/my/links")).json()).premium, save, numbers: (await me("/my/numbers?id=" + link)).status };
  };
  const none = { looks: false, drawn: false, pins: 6, links: false, save: 402, numbers: 402 };
  assert.deepEqual(await has(), none, "nobody special");
  await tick("tester_links", true);
  assert.deepEqual(await has(), none, "the tick is for testers only");
  await tick("tester_links", false);
  S.db.prepare("INSERT INTO badges (user_id, badge, at) VALUES (?, 'tester', 1)").run(user);
  assert.deepEqual(await has(), { ...none, looks: true, drawn: true, pins: 12 }, "as it was before there were ticks");
  await tick("off:tester_looks", true);
  assert.deepEqual(await has(), none);
  await tick("tester_links", true);
  assert.deepEqual(await has(), { ...none, links: true, save: 200, numbers: 200 });
  // off again: the name stays, a new one isn't given
  await tick("tester_links", false);
  assert.equal(S.db.prepare("SELECT slug FROM shares WHERE id = ?").get(link).slug, "tester-ace");
  assert.equal((await me("/my/links", { id: link, name: "another-ace" })).status, 402);
  // cloud space is never part of it, and somebody who pays keeps everything
  await tick("tester_links", true);
  assert.equal((await (await me("/me")).json()).premium, false);
  await tick("tester_links", false);
  S.db.prepare("UPDATE users SET polar_sub = 'gift:x' WHERE id = ?").run(user);
  const paid = await has();
  assert.ok(paid.looks && paid.links && paid.save === 200);
  // the ticks are the website's own: no Echo is told
  assert.deepEqual((await flagsFor(S.env, "2.0.63")).filter((n) => n.includes("tester")), []);
  assert.ok((await flagsFor(S.env, "")).includes("off:tester_looks"));
  await tick("off:tester_looks", false);
});

test("the admin page's ticks send the names the server asks for", () => {
  const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8"), page = read("../site/admin-pages.js"), badges = read("../src/badges.js");
  for (const k of ["off:tester_looks", "tester_links"]) assert.ok(page.includes(`swTick("${k}"`) && badges.includes(`"${k.replace("off:", "")}"`), k);
});
