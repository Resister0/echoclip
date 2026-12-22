// Polar's webhook signature: a right one passes (both secret forms), a wrong, old or missing one doesn't.
import { test } from "node:test";
import assert from "node:assert/strict";
import { polarSigOk } from "../src/polarsig.js";

const SECRET_BYTES = new TextEncoder().encode("a test secret, 32 bytes long....");
const SECRET = "whsec_" + btoa(String.fromCharCode(...SECRET_BYTES));
async function sign(keyBytes, id, ts, body) {
  const key = await crypto.subtle.importKey("raw", keyBytes, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode(`${id}.${ts}.${body}`)))));
}
const req = (id, ts, sigs) => new Request("https://echoclip.link/polar/webhook", { method: "POST", headers: { "webhook-id": id, "webhook-timestamp": String(ts), "webhook-signature": sigs } });

test("a right signature passes, among others and with the older secret form", async () => {
  const body = '{"type":"order.paid"}', t = 1_800_000_000;
  const good = await sign(SECRET_BYTES, "m1", t, body);
  assert.equal(await polarSigOk(req("m1", t, `v1,${good}`), { POLAR_WEBHOOK_SECRET: SECRET }, body, t + 5), true);
  assert.equal(await polarSigOk(req("m1", t, `v1,AAAA v1,${good}`), { POLAR_WEBHOOK_SECRET: SECRET }, body, t), true);
  // older secrets: the whole whsec_ text is the key
  const old = await sign(new TextEncoder().encode("whsec_plain"), "m2", t, body);
  assert.equal(await polarSigOk(req("m2", t, `v1,${old}`), { POLAR_WEBHOOK_SECRET: "whsec_plain" }, body, t), true);
});

test("a wrong, changed, old or missing signature fails", async () => {
  const body = '{"type":"order.paid"}', t = 1_800_000_000, env = { POLAR_WEBHOOK_SECRET: SECRET };
  const good = await sign(SECRET_BYTES, "m1", t, body);
  assert.equal(await polarSigOk(req("m1", t, `v1,${good}`), env, body + " ", t), false, "body changed");
  assert.equal(await polarSigOk(req("m1", t, `v1,${good}`), env, body, t + 601), false, "too old");
  assert.equal(await polarSigOk(req("m1", t, "v1,not-base64!!"), env, body, t), false);
  assert.equal(await polarSigOk(req("m1", t, ""), env, body, t), false);
  assert.equal(await polarSigOk(req("m1", t, `v1,${good}`), {}, body, t), false, "no secret set");
});
