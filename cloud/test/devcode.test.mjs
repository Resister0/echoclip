// The Dev channel's code: the admin page changes it, the secret is the fallback, and a wrong code sends Echo to Stable.
import { test } from "node:test";
import assert from "node:assert/strict";
import { channelFor, devCode, devCodeRoutes, validDevCode, sameSecret } from "../src/devcode.js";

function db(box) {
  return {
    prepare(sql) {
      const st = { args: [] };
      st.bind = (...a) => ({ ...st, args: a });
      st.first = async () => (box.row ? { ...box.row } : null);
      st.run = async function () { if (/INSERT/.test(sql)) box.row = { code: this.args[0], at: this.args[1] }; return {}; };
      return st;
    },
    async batch() { },
  };
}
const L = {
  adminDenied: async (req) => (req.admin ? null : new Response("no", { status: 403 })),
  body: async (req) => req.b,
  json: (o) => new Response(JSON.stringify(o)),
  fail: (m) => new Response(JSON.stringify({ error: m }), { status: 400 }),
};
const ask = (ch, code) => ({ req: { headers: new Headers(code ? { "x-echo-code": code } : {}) }, url: new URL(`https://x/update/linux/x86_64/2.0.49${ch ? "?ch=" + ch : ""}`) });

test("code shape and compare", () => {
  for (const ok of ["tester1", "A-b_9xyz", "x".repeat(40)]) assert.ok(validDevCode(ok), ok);
  for (const no of ["", "short", "has space1", "x".repeat(41), "<script>"]) assert.ok(!validDevCode(no), no);
  assert.ok(sameSecret("tester1", "tester1"));
  assert.ok(!sameSecret("", ""), "no code set: nobody matches");
  assert.ok(!sameSecret("tester2", "tester1"));
});

test("the admin page's code wins over the secret, only the admin sets it", async () => {
  const box = {};
  const env = { DB: db(box), DEV_CODE: "oldsecret" };
  assert.equal(await devCode(env, Date.now() + 120000), "oldsecret");
  const R = devCodeRoutes(L);
  assert.equal((await R["POST /admin/devcode"]({ admin: false, b: { code: "newcode1" } }, env)).status, 403);
  assert.equal((await R["POST /admin/devcode"]({ admin: true, b: { code: "bad" } }, env)).status, 400);
  const r = await (await R["POST /admin/devcode"]({ admin: true, b: { code: "newcode1" } }, env)).json();
  assert.equal(r.code, "newcode1");
  assert.equal(r.from, "admin");
  assert.equal(await devCode(env), "newcode1");
});

test("a wrong or old dev code goes to Stable and says so; beta and stable never reset", async () => {
  const env = { DB: db({ row: { code: "newcode1", at: 1 } }), DEV_CODE: "oldsecret" };
  const go = (ch, code) => { const { req, url } = ask(ch, code); return channelFor(req, url, env); };
  assert.deepEqual(await go("dev", "newcode1"), { ch: "dev", reset: false });
  assert.deepEqual(await go("dev", "oldsecret"), { ch: "stable", reset: true });
  assert.deepEqual(await go("dev", ""), { ch: "stable", reset: true });
  assert.deepEqual(await go("beta", ""), { ch: "beta", reset: false });
  assert.deepEqual(await go("", ""), { ch: "stable", reset: false });
});
