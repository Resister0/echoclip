// Polar's webhook signature (Standard Webhooks): HMAC-SHA256 of "<id>.<timestamp>.<body>" with the webhook secret,
// at most 10 minutes old. Moved out of index.js on 7 Dec 2026 so it has tests; the compare is crypto.subtle.verify.

export async function polarSigOk(req, env, raw, now) {
  const id = req.headers.get("webhook-id"), ts = req.headers.get("webhook-timestamp");
  const given = (req.headers.get("webhook-signature") || "").split(" ").map((x) => x.split(",")[1]).filter(Boolean);
  const secret = String(env.POLAR_WEBHOOK_SECRET || "").trim();
  if (!id || !ts || !secret || !given.length || Math.abs(now - Number(ts)) > 600) return false;
  const keys = [new TextEncoder().encode(secret)]; // older Polar secrets: the whole whsec_ string
  try { keys.unshift(Uint8Array.from(atob(secret.replace(/^whsec_/, "")), (c) => c.charCodeAt(0))); } catch { /* not base64 */ }
  const msg = new TextEncoder().encode(`${id}.${ts}.${raw}`);
  // 7 Dec 2026: crypto.subtle.verify compares in constant time (includes() on the text could leak by its timing)
  const bytes = given.map((g) => { try { return Uint8Array.from(atob(g), (c) => c.charCodeAt(0)); } catch { return null; } }).filter(Boolean);
  for (const k of keys) {
    const key = await crypto.subtle.importKey("raw", k, { name: "HMAC", hash: "SHA-256" }, false, ["verify"]);
    for (const b of bytes) if (await crypto.subtle.verify("HMAC", key, b, msg)) return true;
  }
  return false;
}
