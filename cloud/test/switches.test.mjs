// Server switches: names are checked, "@<version>" reaches only that version, and the admin routes need the admin.
import { test } from "node:test";
import assert from "node:assert/strict";
import { pickFlags, validSwitch, switchRoutes, flagsFor } from "../src/switches.js";

test("switch names", () => {
  for (const ok of ["lol", "off:auto_shout", "off:smart-bitrate@2.0.48", "hold-updates@2.0.48-beta.2"]) assert.ok(validSwitch(ok), ok);
  for (const no of ["", "Off:x", "off:", "a b", "x@", "<script>", "off:x@2.0.48;drop", "x".repeat(41)]) assert.ok(!validSwitch(no), no);
});

test("a version switch reaches only that version, without the @", () => {
  const names = ["lol", " off:a ", "off:b@2.0.48", "hold-updates@2.0.47", "bad name"];
  assert.deepEqual(pickFlags(names, "2.0.48"), ["lol", "off:a", "off:b"]);
  assert.deepEqual(pickFlags(names, "2.0.47"), ["hold-updates", "lol", "off:a"]);
});

function db(rows) {
  return {
    prepare(sql) {
      const st = { args: [] };
      st.bind = (...a) => ({ ...st, args: a });
      st.all = async () => ({ results: /FROM switches/.test(sql) ? [...rows.values()].map((name) => ({ name, at: 1, note: "" })) : [] });
      st.run = async function () { if (/INSERT/.test(sql)) rows.add(this.args[0]); if (/DELETE/.test(sql)) rows.delete(this.args[0]); return {}; };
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

test("only the admin changes switches, and Echo sees them", async () => {
  const rows = new Set();
  const env = { DB: db(rows), FLAGS: "lol" };
  const R = switchRoutes(L);
  assert.equal((await R["POST /admin/switches"]({ admin: false, b: { name: "off:x", on: true } }, env)).status, 403);
  assert.equal((await R["POST /admin/switches"]({ admin: true, b: { name: "no good", on: true } }, env)).status, 400);
  const r = await (await R["POST /admin/switches"]({ admin: true, b: { name: "off:x", on: true } }, env)).json();
  assert.deepEqual(r.switches.map((s) => s.name), ["off:x"]);
  assert.deepEqual(await flagsFor(env, "2.0.48", Date.now() + 120000), ["lol", "off:x"]);
  await R["POST /admin/switches"]({ admin: true, b: { name: "off:x", on: false } }, env);
  assert.deepEqual(await flagsFor(env, "2.0.48", Date.now() + 240000), ["lol"]);
});
