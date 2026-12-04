// Settings: what the page shows for a profile, which changes it accepts, and that signing out elsewhere keeps this browser.
import { test } from "node:test";
import assert from "node:assert/strict";
import { privacyChanges, privacyOf, signOutOthers } from "../src/settings.js";

test("a profile from before the settings: found, counted, everybody comments, wall off", () => {
  assert.deepEqual(privacyOf({}), { listed: true, counts: true, clips: "all", wall: "off" });
  assert.deepEqual(privacyOf({ listed: 0, counts: 0, clipcm: 2, wall: 1 }), { listed: false, counts: false, clips: "follow", wall: "all" });
  assert.equal(privacyOf({ clipcm: 0 }).clips, "off");
});

test("only real changes get through", () => {
  assert.deepEqual(privacyChanges({ listed: false, counts: true, clips: "off", wall: "follow" }), { listed: 0, counts: 1, clipcm: 0, wall: 2 });
  assert.deepEqual(privacyChanges({ listed: "no", clips: "friends", wall: "constructor", handle: "x" }), {});
});

test("signing out elsewhere keeps the session it came from", async () => {
  const hashes = ["a", "b", "c"].map((t) => ({ user: "u", hash: "h" + t })).concat([{ user: "v", hash: "hz" }]);
  const env = { DB: { prepare: (sql) => ({ bind: (user, keep) => ({ async run() {
    assert.match(sql, /^DELETE FROM sessions WHERE user_id = \? AND token_hash != \?/);
    const before = hashes.length;
    for (let i = hashes.length - 1; i >= 0; i--) if (hashes[i].user === user && hashes[i].hash !== keep) hashes.splice(i, 1);
    return { meta: { changes: before - hashes.length } };
  } }) }) } };
  const r = await signOutOthers(env, { id: "u" }, "b", async (t) => "h" + t);
  assert.equal(r.gone, 2);
  assert.deepEqual(hashes.map((h) => h.hash), ["hb", "hz"]);
});
