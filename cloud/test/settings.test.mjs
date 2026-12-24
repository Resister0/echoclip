// Settings: what the page shows for a profile, which changes it accepts, that signing out elsewhere keeps this browser,
// and changing the email (who may take an address, the code, the note to the old address).
import { test } from "node:test";
import assert from "node:assert/strict";
import { hideOf } from "../src/linkcard.js";
import { emailChangeProblem, emailStart, emailVerify, privacyChanges, privacyOf, signOutOthers } from "../src/settings.js";

const ALL = { who: true, game: true, time: true, about: true, follow: true, echo: true };
test("a profile from before the settings: found, counted, everybody comments, wall off", () => {
  assert.deepEqual(privacyOf({}), { listed: true, counts: true, follows: false, clips: "all", wall: "off", card: "banner", parts: ALL, button: "" });
  assert.deepEqual(privacyOf({ listed: 0, counts: 0, clipcm: 2, wall: 1, fshow: 1 }), { listed: false, counts: false, follows: true, clips: "follow", wall: "all", card: "banner", parts: ALL, button: "" });
  assert.equal(privacyOf({ fshow: null }).follows, false, "not asked yet = not in lists");
  assert.equal(privacyOf({ clipcm: 0 }).clips, "off");
});

test("only real changes get through", () => {
  assert.deepEqual(privacyChanges({ listed: false, counts: true, follows: true, clips: "off", wall: "follow", card: "colours" }), { listed: 0, counts: 1, fshow: 1, clipcm: 0, wall: 2, linkcard: 0 });
  assert.deepEqual(hideOf({ ...ALL, about: false, echo: false }), { mask: 63, hide: 40 });
  assert.deepEqual([hideOf({ game: false }), hideOf({ game: true }), hideOf({ game: "no", constructor: false })], [{ mask: 2, hide: 2 }, { mask: 2, hide: 0 }, null]);
  assert.deepEqual(privacyOf({ cardhide: 40 }).parts, { ...ALL, about: false, echo: false });
  for (const parts of [null, "x", [], 3, {}]) assert.equal(hideOf(parts), null);
  assert.deepEqual(privacyChanges({ listed: "no", clips: "friends", wall: "constructor", handle: "x" }), {});
});

test("GET /my/settings answers for somebody with a profile, with what the drawn card needs", async () => {
  const { testSite } = await import("./testsite.mjs"), { createHash } = await import("node:crypto");
  const S = await testSite(), token = "ec_" + "c".repeat(64), now = Math.floor(Date.now() / 1000);
  const p = S.db.prepare("SELECT p.user_id, p.handle, p.name FROM profiles p JOIN shares s ON s.user_id = p.user_id LIMIT 1").get();
  S.db.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, ?, ?, ?)").run(createHash("sha256").update(token).digest("hex"), p.user_id, now, now);
  S.db.prepare("UPDATE shares SET thumb = 1, gate = NULL, title = 'The newest', created = ? WHERE id = (SELECT id FROM shares WHERE user_id = ? LIMIT 1)").run(now + 9, p.user_id);
  const r = await S.get("/my/settings", { headers: { authorization: `Bearer ${token}` } }), v = await r.json();
  assert.equal(r.status, 200);
  const m = v.profile.mine;
  assert.equal(m.name, p.name || p.handle);
  assert.match(m.strip, /^\/(u|glow)\//); assert.match(m.bare, /^\/(u|glow)\//);
  assert.equal(m.clip.title, "The newest"); assert.match(m.clip.pic, /^\/s\/.+\.jpg$/);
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

test("an address another account has, the admin's or the current one can't be taken", () => {
  assert.equal(emailChangeProblem({ email: "" }), "Enter a valid email address");
  assert.equal(emailChangeProblem({ email: "a@b.dk", same: true }), "That's already your email");
  // taken and admin give the same answer: the page doesn't tell who has an account
  assert.equal(emailChangeProblem({ email: "a@b.dk", taken: true }), emailChangeProblem({ email: "a@b.dk", admin: true }));
  assert.equal(emailChangeProblem({ email: "a@mailinator.com", problem: "Use a real email" }), "Use a real email");
  assert.equal(emailChangeProblem({ email: "new@b.dk" }), "");
});

test("the right code moves the account and tells the old address; a wrong one counts a try", async () => {
  const db = { change: { user_id: "u", email: "new@b.dk", code_hash: "h:u:new@b.dk:123456", expires: Math.floor(Date.now() / 1000) + 600, tries: 0 }, email: "old@b.dk", tries: 0 };
  const env = { DB: {
    batch: async () => [],
    prepare: (sql) => ({ bind: (...v) => ({
      first: async () => (/FROM email_change/.test(sql) ? (db.change ? { ...db.change, tries: db.tries } : null) : null),
      run: async () => {
        if (/UPDATE email_change SET tries/.test(sql)) db.tries++;
        if (/UPDATE users SET email/.test(sql)) db.email = v[0];
        if (/DELETE FROM email_change/.test(sql)) db.change = null;
        return { meta: { changes: 1 } };
      },
    }) }),
  } };
  const mails = [];
  const L = { allow: async () => true, sha256: async (t) => "h:" + t, accountFor: async () => null, isAdminEmail: () => false, emailProblem: () => "",
    mail: async (e, to, subject) => { mails.push([to, subject]); return true; } };
  assert.equal((await emailVerify(env, { id: "u", email: "old@b.dk" }, { code: "111111" }, L)).error, "Wrong code");
  assert.equal(db.tries, 1);
  assert.equal(db.email, "old@b.dk");
  const r = await emailVerify(env, { id: "u", email: "old@b.dk" }, { code: "123 456" }, L);
  assert.deepEqual(r, { ok: true, email: "new@b.dk" });
  assert.equal(db.email, "new@b.dk");
  assert.equal(db.change, null);
  assert.deepEqual(mails, [["old@b.dk", "The email of your Echo account was changed"]]);
  // the same code again: nothing waits any more
  assert.match((await emailVerify(env, { id: "u", email: "new@b.dk" }, { code: "123456" }, L)).error, /expired/);
});

test("the code step checks the address again like a sign-up: a throwaway one is refused and its code thrown away", async () => {
  let gone = false, moved = false;
  const env = { DB: {
    batch: async () => [],
    prepare: (sql) => ({ bind: () => ({
      first: async () => (/FROM email_change/.test(sql) ? { user_id: "u", email: "x@trash.dk", code_hash: "h:u:x@trash.dk:123456", expires: Math.floor(Date.now() / 1000) + 600, tries: 0 } : null),
      run: async () => { if (/DELETE FROM email_change/.test(sql)) gone = true; if (/UPDATE users/.test(sql)) moved = true; return {}; },
    }) }),
  } };
  const L = { allow: async () => true, sha256: async (t) => "h:" + t, accountFor: async () => null, isAdminEmail: () => false,
    emailProblem: () => "Throwaway email addresses can't be used for Echo Cloud - please use your normal email", mail: async () => true };
  const r = await emailVerify(env, { id: "u", email: "old@b.dk" }, { code: "123456" }, L, "1.2.3");
  assert.match(r.error, /Throwaway/);
  assert.ok(gone && !moved);
});

test("asking for a code counts the same network and daily limits as a sign-up", async () => {
  const keys = [];
  const env = { DB: { batch: async () => [], prepare: () => ({ bind: () => ({ first: async () => null, run: async () => ({}) }) }) } };
  const L = { cleanEmail: (e) => e, canonEmail: (e) => e, accountFor: async () => null, isAdminEmail: () => false, emailProblem: () => "",
    allow: async (env, k) => { keys.push(k); return true; }, sixDigits: () => "123456", sha256: async (t) => t, mail: async () => true };
  const r = await emailStart(env, { id: "u", email: "old@b.dk", plan: "free" }, { email: "new@b.dk" }, L, "1.2.3");
  assert.equal(r.ok, true);
  for (const k of ["chg:u", "mail:new@b.dk", "ip:1.2.3", "ipday:1.2.3", "mail:new", "mail:all"]) assert.ok(keys.includes(k), k);
});
