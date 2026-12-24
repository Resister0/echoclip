// The mail before a cancelled plan ends (src/planend.js): once, only to those who lose something, with the right day and size.
import { test } from "node:test";
import assert from "node:assert/strict";
import { testSite } from "./testsite.mjs";
import { endMail, planEndDaily } from "../src/planend.js";

const { db, env } = await testSite();
const T = 1_798_000_000, DAY = 86400;
const user = (id, o) => { const r = { id, email: `${id}@example.com`, created: 1, quota_bytes: 25e10, paid_sub: "s-" + id, paid_gb: 250, ...o }, k = Object.keys(r); db.prepare(`INSERT INTO users (${k}) VALUES (${k.map(() => "?")})`).run(...Object.values(r)); };

test("one mail in the last week, and none to who keeps the space", async () => {
  user("ends", { paid_ends: T + 5 * DAY, used_bytes: 9e9 });
  user("later", { paid_ends: T + 20 * DAY });
  user("renews", { paid_until: T + 5 * DAY });
  user("gift", { paid_ends: T + 5 * DAY, gift_gb: 500, gift_until: 0 });
  user("shortgift", { paid_ends: T + 5 * DAY, gift_gb: 500, gift_until: T + DAY });
  user("invites", { paid_ends: T + 5 * DAY, invite_n: 3, used_bytes: 7e9 });
  user("old", { paid_ends: T + 5 * DAY, free_gb: 10, used_bytes: 9e9 });
  const out = [], mail = async (...m) => { out.push(m); return true; };
  assert.equal(await planEndDaily(env, 5, async () => false, T), 0, "not sent = tried again tomorrow");
  assert.equal(await planEndDaily(env, 5, mail, T), 4);
  assert.deepEqual(out.map((m) => m[0]).sort(), ["ends@example.com", "invites@example.com", "old@example.com", "shortgift@example.com"]);
  const of = (id) => out.find((m) => m[0].startsWith(id + "@"))[2];
  assert.ok(of("ends").includes("goes back to 5 GB") && of("ends").includes("take more than 5 GB"));
  assert.ok(of("invites").includes("goes back to 8 GB") && !of("invites").includes("take more"), "with the GB from invites");
  assert.ok(of("old").includes("goes back to 10 GB") && !of("old").includes("take more"), "9 GB fit in their 10");
  assert.equal(await planEndDaily(env, 5, mail, T + DAY), 0, "once");
  // resumed and cancelled again for a later day: that one is told too
  db.prepare("UPDATE users SET paid_ends = ? WHERE id = 'ends'").run(T + 40 * DAY);
  assert.equal(await planEndDaily(env, 5, mail, T + 35 * DAY), 1);
});

test("the mail names the day, and no discount", () => {
  const m = endMail({ gb: 1000, ends: Date.UTC(2027, 0, 9) / 1000, free: 5, over: false });
  assert.equal(m.subject, "Your Echo Premium ends on 9 January 2027");
  assert.ok(m.text.includes("(1 TB)") && !/discount|% off|offer/i.test(m.text));
});
