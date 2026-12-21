// echoclip.link/admin: who may use it, what the search matches, and share links pasted in any form.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { isStaffAdmin, findWhere, shareKeyOf, DELETES_A_DAY } from "../src/staff.js";
import { allowedTo, rightsOf } from "../src/mod.js";

test("only the owner and Admins get the page, not moderators or helpers", () => {
  assert.equal(isStaffAdmin({ label: "admin" }), true);
  assert.equal(isStaffAdmin({ label: "@buke", level: "mod", staff: true }), true);
  assert.equal(isStaffAdmin({ label: "@x", level: "mod", staff: false }), false);
  assert.equal(isStaffAdmin({ label: "@x", level: "helper" }), false);
  assert.equal(isStaffAdmin(null), false);
});

test("an Admin may do everything a Moderator may, and is never taken for the owner", () => {
  // every call /mod knows, read from the code, so a new one is in here by itself
  const src = ["mod.js", "index.js"].map((f) => readFileSync(new URL("../src/" + f, import.meta.url), "utf8")).join("\n");
  const calls = [...new Set([...src.matchAll(/what === "([a-z]+)"|"(?:GET|POST) \/mod\/([a-z-]+)"/g)].map((m) => m[1] || m[2]))];
  assert.ok(calls.length > 18 && calls.includes("suspend") && calls.includes("profile-handle"), calls.join());
  const admin = { label: "@buke", ...rightsOf("admin") }, mod = { label: "@x", ...rightsOf("mod") }, helper = { label: "@y", ...rightsOf("helper") };
  for (const c of calls) assert.equal(allowedTo(admin, c), allowedTo(mod, c), c);
  assert.ok(calls.every((c) => allowedTo(admin, c)));
  assert.equal(allowedTo(helper, "suspend"), false);
  assert.deepEqual([admin, mod, helper].map(isStaffAdmin), [true, false, false]);
  assert.notEqual(admin.level, "admin"); // the pages read that level as the owner's
});

test("search: @name looks at @names only, other text at names and Discord names too; % and _ are plain letters", () => {
  assert.equal(findWhere("a"), null);
  const at = findWhere("@buke");
  assert.match(at.sql, /^p\.handle LIKE/);
  assert.deepEqual(at.args, ["%buke%"]);
  const any = findWhere("Sebas");
  assert.equal(any.args.length, 3);
  // a Discord ID is looked up exactly; shorter numbers stay a plain search
  assert.deepEqual(findWhere(" 123456789012345678 "), { sql: "u.discord_id = ?", args: ["123456789012345678"] });
  assert.deepEqual(findWhere("<@123456789012345678>").args, ["123456789012345678"]);
  assert.equal(findWhere("12345").args.length, 3);
  assert.deepEqual(findWhere("50%_off").args[0], "%50\\%\\_off%");
});

test("a share link in any form", () => {
  assert.equal(shareKeyOf("https://echoclip.link/s/AbC123?x=1"), "abc123");
  assert.equal(shareKeyOf("echoclip.link/s/my-clip.mp4"), "my-clip");
  assert.equal(shareKeyOf("  abc123 "), "abc123");
});

test("five deletes a day", () => assert.equal(DELETES_A_DAY, 5));

test("list previews: a clip's picture, a picture's own file, never a view-once picture, no storage key", async () => {
  const { forPage } = await import("../src/staff.js");
  assert.deepEqual(forPage({ id: "a", kind: "clip", thumb: 1, key: "u/x/a.mp4" }), { id: "a", kind: "clip", thumb: 1, pic: "/s/a.jpg" });
  assert.equal(forPage({ id: "b", kind: "clip", thumb: 0, key: "u/x/b.mp4" }).pic, "");
  assert.equal(forPage({ id: "c", kind: "image", key: "u/x/Lasso/c.PNG" }).pic, "/s/c.png");
  assert.equal(forPage({ id: "d", kind: "image", once: 1, key: "u/x/Lasso/d.png" }).pic, "");
});
