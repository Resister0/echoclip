// Tips through PayPal that end on our own thank-you page and give the Tipped Echo badge. The server makes the payment at
// PayPal, the person pays on PayPal's page, and on the way back the server asks PayPal whether the money came: the address
// somebody comes back with proves nothing. Nothing of PayPal runs on the website. Off until the switch "site_tips" is on
// (the button opens PayPal's plain link then); the owner can try it before that with PayPal's play money (Sandbox).
// Money page: paypal.js reads these payments from PayPal's own list, so nothing here is added up there.
import { flagsFor } from "./switches.js";
import { noRoom } from "./nightly.js";

const profileOf = (env, id) => env.DB.prepare("SELECT handle FROM profiles WHERE user_id = ?").bind(id).first();
const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;
/// PayPal takes refunds for this long, so a tip is looked up again until then
export const REFUND_DAYS = 180;
export const MIN = 200, MAX = 50000;   // cents
const CUR = "EUR";
const ID = /^[0-9a-f]{32}$/;

/// One row per tip. state: new = sent to PayPal, pending = PayPal still checks it, paid. One that was paid back loses its row.
export const TIP_TABLES = [
  `CREATE TABLE IF NOT EXISTS tips (id TEXT PRIMARY KEY, user_id TEXT, pp_order TEXT NOT NULL, capture TEXT, cents INTEGER NOT NULL, currency TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'new', test INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL, looked INTEGER NOT NULL DEFAULT 0)`,
  "CREATE INDEX IF NOT EXISTS tips_user ON tips (user_id)",
];

/// the amount somebody picked, in cents, or 0
export function centsOf(x) {
  const c = Math.round(Number(String(x ?? "").trim().replace(",", ".")) * 100);
  return Number.isFinite(c) && c >= MIN && c <= MAX ? c : 0;
}

const keysOf = (env, test) => (test ? { api: "https://api-m.sandbox.paypal.com", id: env.PAYPAL_SANDBOX_ID, secret: env.PAYPAL_SANDBOX_SECRET }
  : { api: "https://api-m.paypal.com", id: env.PAYPAL_LIVE_ID, secret: env.PAYPAL_LIVE_SECRET });
const ready = (env, test) => { const k = keysOf(env, test); return !!(k.id && k.secret); };

/// a signed-in way to ask PayPal: ask(method, path, body, the number that makes a repeated call count once)
async function paypal(env, test) {
  const k = keysOf(env, test);
  const r = await fetch(`${k.api}/v1/oauth2/token`, { method: "POST", body: "grant_type=client_credentials", signal: AbortSignal.timeout(8000),
    headers: { authorization: "Basic " + btoa(`${k.id}:${k.secret}`), "content-type": "application/x-www-form-urlencoded" } });
  if (!r.ok) throw new Error(`paypal token ${r.status}`);
  const tok = (await r.json()).access_token;
  return async (method, path, b, once) => {
    const a = await fetch(k.api + path, { method, signal: AbortSignal.timeout(15000), body: b ? JSON.stringify(b) : undefined,
      headers: { authorization: `Bearer ${tok}`, "content-type": "application/json", prefer: "return=representation", ...(once ? { "paypal-request-id": once } : {}) } });
    const j = await a.json().catch(() => ({}));
    if (!a.ok) console.log("paypal", method, path.replace(/[A-Z0-9]{12,}/g, "…"), a.status, String(j.name || ""), String((j.details && j.details[0] && j.details[0].issue) || ""));
    return { ok: a.ok, status: a.status, j };
  };
}

/// What an order's payment says about our tip: { state: paid / pending / gone / new, capture }. Only a payment with our number,
/// our currency and the amount we asked for counts.
export function paidOf(order, tip) {
  const unit = (order && order.purchase_units && order.purchase_units[0]) || {};
  const c = ((unit.payments && unit.payments.captures) || [])[0];
  if (!c) return { state: "new" };
  const a = c.amount || {}, number = c.custom_id || unit.custom_id;
  if (number !== tip.id || a.currency_code !== tip.currency || Math.round(Number(a.value) * 100) !== tip.cents) return { state: "new" };
  return { state: captureState(c.status), capture: String(c.id || "") };
}
export const captureState = (s) => (s === "COMPLETED" || s === "PARTIALLY_REFUNDED" ? "paid" : s === "PENDING" ? "pending" : "gone");

async function keep(env, tip, p) {
  if (p.state === "new") return tip;
  if (p.state === "gone") { await env.DB.prepare("DELETE FROM tips WHERE id = ?").bind(tip.id).run(); return { ...tip, state: "gone" }; }
  await env.DB.prepare("UPDATE tips SET state = ?, capture = ?, looked = ? WHERE id = ?").bind(p.state, p.capture, now(), tip.id).run();
  return { ...tip, ...p };
}

/// Takes the payment the person said yes to on PayPal's page, and writes down what PayPal says.
async function take(env, tip) {
  const ask = await paypal(env, tip.test);
  const r = await ask("POST", `/v2/checkout/orders/${tip.pp_order}/capture`, {}, `${tip.id}-c`);
  // already taken (the page was opened twice), or not paid: the order itself says which
  const o = r.ok ? r : await ask("GET", `/v2/checkout/orders/${tip.pp_order}`);
  if (!o.ok) throw new Error(`paypal order ${o.status}`);
  return keep(env, tip, paidOf(o.j, tip));
}

/// The daily look at every tip: paid back = it goes, and the badge with it. Also finds one that was paid while the tab was
/// closed. Play money goes after a day, an unpaid one after two, one nobody put on an account after the refund time.
export async function tipsDaily(env, nowS = now()) {
  await env.DB.batch([
    env.DB.prepare("DELETE FROM tips WHERE test = 1 AND at < ?").bind(nowS - DAY),
    env.DB.prepare("DELETE FROM tips WHERE user_id IS NULL AND at < ?").bind(nowS - REFUND_DAYS * DAY),
  ]);
  if (!ready(env, false)) return;
  const rows = (await env.DB.prepare("SELECT * FROM tips WHERE test = 0 AND at > ? ORDER BY looked LIMIT 200").bind(nowS - REFUND_DAYS * DAY).all()).results || [];
  if (!rows.length) return;
  const ask = await paypal(env, false);
  for (const t of rows) {
    if (noRoom(env)) break;   // the ones not looked at come first tomorrow
    const r = t.capture ? await ask("GET", `/v2/payments/captures/${t.capture}`) : await ask("GET", `/v2/checkout/orders/${t.pp_order}`);
    // PayPal not answering says nothing about the tip: it stays as it is
    if (r.ok) {
      const t2 = await keep(env, t, t.capture ? { state: captureState(r.j.status), capture: t.capture } : paidOf(r.j, t));
      if (t2.state !== "new") continue;
    }
    if (t.state === "new" && t.at < nowS - 2 * DAY && (r.ok || r.status === 404)) await env.DB.prepare("DELETE FROM tips WHERE id = ?").bind(t.id).run();
    else await env.DB.prepare("UPDATE tips SET looked = ? WHERE id = ?").bind(nowS, t.id).run();
  }
}

/// open to everybody:
///  GET /tip       -> { open, owner, signed }: what the box on /pricing shows
///  POST /tip      { amount, back, test } -> { url } of PayPal's page. 10 an hour per network
///  POST /tip/done { tip } -> what was paid, for the thank-you page; signed in, the tip goes on that account. 60 an hour
/// the owner only:
///  POST /tip/open -> tips work for everybody from now on
export function tipRoutes({ userFromToken, isAdminEmail, allow, netOf, body, json, fail }) {
  const who = async (req, env) => { const user = await userFromToken(req, env); return { user, owner: !!user && isAdminEmail(env, user.email) }; };
  const open = async (env) => ready(env, false) && (await flagsFor(env, "")).includes("site_tips");
  return {
    "GET /tip": async (req, env) => {
      const w = await who(req, env);
      return json({ open: await open(env), owner: w.owner && ready(env, true), signed: !!w.user });
    },
    "POST /tip": async (req, env, url) => {
      if (!(await allow(env, `tip:${netOf(req)}`, 10, 3600))) return fail("Too many tries from your network. Try again in an hour.", 429);
      const b = await body(req), w = await who(req, env), test = w.owner && !!b.test;
      if (!(test ? ready(env, true) : w.owner || (await open(env)))) return fail("Tips can't be taken here right now", 503);
      const cents = centsOf(b.amount);
      if (!cents) return fail(`Pick an amount from €${MIN / 100} to €${MAX / 100}`);
      const id = [...crypto.getRandomValues(new Uint8Array(16))].map((x) => x.toString(16).padStart(2, "0")).join("");
      const back = /^\/([a-z]{2}\/)?pricing$/.test(String(b.back || "")) ? b.back : "/pricing";
      let r;
      try {
        r = await (await paypal(env, test))("POST", "/v2/checkout/orders", {
          intent: "CAPTURE",
          purchase_units: [{ custom_id: id, description: "Tip for Echo", amount: { currency_code: CUR, value: (cents / 100).toFixed(2) } }],
          payment_source: { paypal: { experience_context: { brand_name: "Echo", shipping_preference: "NO_SHIPPING", user_action: "PAY_NOW", landing_page: "NO_PREFERENCE",
            return_url: `${url.origin}/thanks?tip=${id}`, cancel_url: `${url.origin}${back}#tip` } } },
        }, id);
      } catch (e) {
        console.log("tip:", e && e.message);
      }
      const link = r && r.ok && (r.j.links || []).find((l) => l.rel === "payer-action" || l.rel === "approve");
      if (!link || !/^https:\/\/www\.(sandbox\.)?paypal\.com\//.test(link.href) || !r.j.id) return fail("PayPal isn't answering right now. Try again in a minute.", 502);
      await env.DB.prepare("INSERT INTO tips (id, user_id, pp_order, cents, currency, test, at) VALUES (?, ?, ?, ?, ?, ?, ?)")
        .bind(id, w.user ? w.user.id : null, String(r.j.id), cents, CUR, test ? 1 : 0, now()).run();
      return json({ url: link.href });
    },
    "POST /tip/done": async (req, env) => {
      if (!(await allow(env, `tipd:${netOf(req)}`, 60, 3600))) return fail("Too many tries from your network. Try again in an hour.", 429);
      const id = String((await body(req)).tip || "");
      let t = ID.test(id) && (await env.DB.prepare("SELECT * FROM tips WHERE id = ?").bind(id).first());
      if (!t) return fail("There's no tip at this address", 404);
      if (t.state !== "paid") {
        try { t = await take(env, t); } catch (e) { console.log("tip:", e && e.message); return fail("PayPal isn't answering right now. Reload this page in a minute.", 502); }
      }
      const w = await who(req, env), out = { state: t.state, cents: t.cents, currency: t.currency, at: t.at, test: !!t.test };
      if (t.state !== "paid" && t.state !== "pending") return json(out);
      if (w.user && !t.user_id) {
        // the first account that opens it signed in gets it
        await env.DB.prepare("UPDATE tips SET user_id = ? WHERE id = ? AND user_id IS NULL").bind(w.user.id, id).run();
        t = (await env.DB.prepare("SELECT * FROM tips WHERE id = ?").bind(id).first()) || t;
      }
      const mine = !!w.user && t.user_id === w.user.id, p = mine ? await profileOf(env, w.user.id) : null;
      return json({ ...out, number: t.capture || "", badge: mine ? "mine" : t.user_id ? "given" : "free", handle: p ? p.handle : "", canOpen: w.owner && !!t.test && !(await open(env)) });
    },
    "POST /tip/open": async (req, env) => {
      if (!(await who(req, env)).owner) return fail("Not signed in as the owner", 403);
      if (!ready(env, false)) return fail("PAYPAL_LIVE_ID or PAYPAL_LIVE_SECRET isn't set", 409);
      await env.DB.prepare("INSERT OR IGNORE INTO switches (name, at, note) VALUES ('site_tips', ?, 'tips with a thank-you page and the badge')").bind(now()).run();
      return json({ ok: true });
    },
  };
}
