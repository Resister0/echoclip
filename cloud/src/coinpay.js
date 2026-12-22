// Tips and Echo Premium (3 months or a year) paid with cryptocurrency, on NOWPayments' own page. The server makes the invoice, the person
// picks a coin and pays there, and only what NOWPayments answers to our key counts: the notice they send and the address
// somebody comes back with just say "look again". Off until the switch "site_coins" is on; the owner can use it before.
// A payment that is short or odd is never counted by itself, it waits on the admin's Money page.
import { flagsFor } from "./switches.js";
import { offPolar, settle } from "./planstate.js";

const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400, API = "https://api.nowpayments.io/v1";
const ID = /^[0-9a-f]{32}$/, NUM = /^\d{1,20}$/;
/// in cents. The smallest payment NOWPayments takes differs by coin, up to about 9 dollars; most coins go well under 5
export const MIN = 500, MAX = 50000;
/// somebody's wallet may take its fee out of the amount; more than this missing is for a person to decide
const SHORT = 0.98;
/// coins seen on the way, not settled yet
const MOVING = ["confirming", "confirmed", "sending"];
/// an invoice nobody paid is forgotten after this (NOWPayments closes a payment after 7 days)
const FORGET = 30 * DAY;

/// state: new, moving (coins seen), paid, review (waits for the owner), back (paid back by the owner).
/// parent = the payment this one was sent after, to the same address. given = the plan or badge was handed out; told = how many "your plan ends" mails went out
export const COIN_TABLES = [
  `CREATE TABLE IF NOT EXISTS coinpays (id TEXT PRIMARY KEY, kind TEXT NOT NULL, user_id TEXT, gb INTEGER NOT NULL DEFAULT 0, cents INTEGER NOT NULL, currency TEXT NOT NULL,
    invoice TEXT NOT NULL, payment TEXT, parent TEXT, coin TEXT, state TEXT NOT NULL DEFAULT 'new', why TEXT, at INTEGER NOT NULL, looked INTEGER NOT NULL DEFAULT 0,
    paid_at INTEGER NOT NULL DEFAULT 0, given INTEGER NOT NULL DEFAULT 0, told INTEGER NOT NULL DEFAULT 0)`,
  "CREATE INDEX IF NOT EXISTS coinpays_user ON coinpays (user_id)",
];
/// how long a plan's payment lasts: 3 or 12. The first ones were all for a year
export const COIN_COLUMNS = [["months", "INTEGER NOT NULL DEFAULT 12"]];

/// the amount of a tip in cents, or 0
export function centsOf(x) {
  const c = Math.round(Number(String(x ?? "").trim().replace(",", ".")) * 100);
  return Number.isFinite(c) && c >= MIN && c <= MAX ? c : 0;
}

/// 21 Dec 2026: crypto is closed for everybody, the owner too. NOWPayments' terms (8 Dec 2026, 15.1) don't serve people
/// living in the EU, and Sonela is run from Denmark. It opens again only with another provider whose terms allow it
/// (STANDARDS S5). The tests open it to keep the code tested for that day.
export const CLOSED = { now: true };
const ready = (env) => !CLOSED.now && !!env.NOWPAYMENTS_KEY;
const isOpen = async (env) => ready(env) && (await flagsFor(env, "")).includes("site_coins");
/// 21 Dec 2026: Echo Premium isn't sold for crypto for now. With NOWPayments we'd be the seller ourselves (VAT for each EU
/// country, receipts, refunds), where Polar is the seller for cards. Tips stay on "site_coins": a tip isn't a sale. The
/// switch "site_coin_plans" brings plans back, for everybody at once (no owner preview: these would be real sales).
const plansOpen = async (env) => (await isOpen(env)) && (await flagsFor(env, "")).includes("site_coin_plans");
/// A card takes a month or a year. Nothing renews by itself with crypto, so there a month's plan is paid 3 months at a time:
/// the same price per month, with a third of the payments to think of (and to lose to network fees).
export const coinMonths = (interval) => (interval === "month" ? 3 : 12);
/// Echo asks for a checkout while plans can also be paid with crypto: the page of ours that lets people pick, "" = straight to
/// Polar. The website and newer Echos let people pick themselves: the site has a sign-in of its own ("site_", "adm_"), Echo says way = card
export async function pickPage(env, req, plan, owner, way) {
  if (way === "card" || /^Bearer (site_|adm_)/.test(req.headers.get("authorization") || "")) return "";
  return (await plansOpen(env)) ? `/pricing?buy=${plan.gb}-${plan.interval}` : "";
}
async function ask(env, method, path, b) {
  const r = await fetch(API + path, { method, signal: AbortSignal.timeout(15000), body: b ? JSON.stringify(b) : undefined,
    headers: { "x-api-key": env.NOWPAYMENTS_KEY, ...(b ? { "content-type": "application/json" } : {}) } });
  const j = await r.json().catch(() => null);
  if (!r.ok || !j) throw new Error(`nowpayments ${method} ${path.replace(/\d{4,}/g, "…")} ${r.status} ${String((j && (j.code || j.message)) || "").slice(0, 120)}`);
  return j;
}

/// What NOWPayments' answer about a payment means for our row: null = not ours or nothing new, else { state, why }.
/// parent = the payment this one was sent after, to the same address (only their notice names it)
export function judge(row, s, parent = "") {
  if (String(s.order_id) !== `sonela-${row.id}` || String(s.invoice_id) !== row.invoice) return null;
  const n = (x) => (Number.isFinite(Number(x ?? NaN)) ? Number(Number(x).toPrecision(8)) : "?");
  const st = String(s.payment_status), coins = `${n(s.actually_paid)} of ${n(s.pay_amount)} ${String(s.pay_currency || "").toUpperCase()}`;
  if (MOVING.includes(st)) return { state: "moving", why: "" };
  if (st === "refunded") return { state: "back", why: "NOWPayments sent it back" };
  if (st === "partially_paid") return { state: "review", why: `Less than the price arrived: ${coins}` };
  if (st !== "finished") return null;   // waiting, expired, failed: another coin can still be used on the same invoice
  if (parent || s.parent_payment_id) return { state: "review", why: `Sent later to the same address, or in another coin: ${coins}` };
  if (Math.round(Number(s.price_amount) * 100) !== row.cents || String(s.price_currency).toUpperCase() !== row.currency) return { state: "review", why: `NOWPayments has another price: ${s.price_amount} ${s.price_currency}` };
  const want = Number(s.pay_amount), got = Number(s.actually_paid);
  if (!(want > 0) || !(got >= want * SHORT)) return { state: "review", why: `Less than the price arrived: ${coins}` };
  return { state: "paid", why: "" };
}

/// the same day `n` months later, or that month's last day (31 January + 1 = 28 February)
const monthsOn = (t, n) => {
  const d = new Date(t * 1000), day = d.getUTCDate();
  d.setUTCMonth(d.getUTCMonth() + n);
  if (d.getUTCDate() !== day) d.setUTCDate(0);
  return Math.floor(d / 1000);
};
/// The plan somebody's paid rows add up to: { gb, until }. The same size again is a month or a year more; a bigger one starts at once
/// and takes the rest of the old one along, worth what it cost; a smaller one while a bigger runs makes that one longer.
export function coinPlan(rows) {
  let cur = { gb: 0, until: 0, rate: 0 };   // rate = cents a second of what is left
  for (const r of [...rows].sort((a, b) => a.paid_at - b.paid_at)) {
    const n = r.months || 12, left = Math.max(0, cur.until - r.paid_at), time = monthsOn(r.paid_at, n) - r.paid_at, worth = left * cur.rate;
    if (!left || r.gb > cur.gb) cur = { gb: r.gb, until: r.paid_at + time + Math.round(worth * time / r.cents), rate: r.cents / time };
    else if (r.gb === cur.gb) { const until = monthsOn(cur.until, n); cur = { gb: r.gb, until, rate: (worth + r.cents) / (until - r.paid_at) }; }
    else cur = { ...cur, until: cur.until + Math.round(r.cents / cur.rate) };
  }
  return { gb: cur.gb, until: cur.until };
}

/// Works out an account's crypto plan again from its rows and writes it down. Any number of times gives the same.
async function recount(env, uid, free, t = now()) {
  const rows = (await env.DB.prepare("SELECT gb, cents, months, paid_at FROM coinpays WHERE user_id = ? AND kind = 'plan' AND state = 'paid'").bind(uid).all()).results || [];
  const p = coinPlan(rows), on = p.until > t;
  await env.DB.prepare("UPDATE users SET coin_gb = ?, coin_until = ? WHERE id = ?").bind(on ? p.gb : 0, on ? p.until : 0, uid).run();
  return settle(env, uid, free, t);
}

const tell = async (env, text) => {
  if (!env.ALERT_WEBHOOK) return;
  try { await fetch(env.ALERT_WEBHOOK, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ username: "Echo alerts", content: text, allowed_mentions: { parse: [] } }) }); } catch { /* the Money page shows it too */ }
};
const lasts = (row) => (row.months === 12 ? "a year" : `${row.months} months`);
const euro = (cents) => `€${(cents / 100).toFixed(2)}`;
const what = (row) => (row.kind === "plan" ? `${lasts(row)} of ${row.gb} GB` : "a tip");

/// hands out (or takes back) what a row is for; given = 1 only once that worked, so a stop half way is finished by the daily job
async function hand(env, row, free) {
  // the account was closed while the coins were on their way: nothing to hand out, the owner decides about the money
  if (row.kind === "plan" && row.user_id === "gone") {
    await env.DB.prepare("UPDATE coinpays SET given = ?, why = CASE WHEN state = 'paid' THEN 'The account was closed before this arrived, pay it back' ELSE why END WHERE id = ?").bind(row.state === "paid" ? 1 : 0, row.id).run();
    if (row.state === "paid") await tell(env, `Crypto: ${what(row)} (${euro(row.cents)}) arrived for an account that was closed. Pay it back. Admin page > Money.`);
    return;
  }
  if (row.kind === "plan" && row.user_id) {
    // the Early Premium and Year of Premium badges count payments (badges.js)
    if (row.state === "paid") await env.DB.prepare("INSERT OR IGNORE INTO supporters (id, user_id, mail, cents, currency, at, months) VALUES (?, ?, '', ?, ?, ?, ?)").bind(`coin:${row.id}`, row.user_id, row.cents, row.currency, row.paid_at, row.months).run();
    await env.DB.prepare("UPDATE supporters SET gone = ? WHERE id = ?").bind(row.state === "paid" ? 0 : 1, `coin:${row.id}`).run();
    await recount(env, row.user_id, free);
  }
  await env.DB.prepare("UPDATE coinpays SET given = ? WHERE id = ?").bind(row.state === "paid" ? 1 : 0, row.id).run();
}

const rowOf = (env, id) => env.DB.prepare("SELECT * FROM coinpays WHERE id = ?").bind(id).first();

/// Asks NOWPayments about one payment and writes down what it says. Returns the row as it is afterwards.
async function look(env, row, payment, free, parent = "") {
  const s = await ask(env, "GET", `/payment/${payment}`);
  if (String(s.payment_id) !== String(payment)) throw new Error("nowpayments answered about another payment");
  // only a notice names the parent, so a later look has to remember it
  const from = parent || (row.payment === String(payment) && row.parent) || "";
  const j = judge(row, s, from), coin = String(s.pay_currency || "").slice(0, 20), t = now();
  if (String(s.order_id) !== `sonela-${row.id}`) return row;
  // the payment to ask about next time: the one with coins on it, else the newest
  await env.DB.prepare("UPDATE coinpays SET looked = ?, payment = CASE WHEN state = 'new' OR payment IS NULL THEN ? ELSE payment END, coin = CASE WHEN state = 'new' OR coin IS NULL THEN ? ELSE coin END WHERE id = ?")
    .bind(t, String(payment), coin, row.id).run();
  if (!j) return rowOf(env, row.id);
  const same = row.payment === String(payment);
  if (row.state === "paid" || row.state === "back") {
    if (j.state === "back" && same && row.state === "paid") await env.DB.prepare("UPDATE coinpays SET state = 'back', why = ? WHERE id = ?").bind(j.why, row.id).run();
    else if (!same && ["paid", "review"].includes(j.state) && !String(row.why || "").includes(String(payment))) {
      await env.DB.prepare("UPDATE coinpays SET why = ? WHERE id = ?").bind(`Paid again with payment ${payment}, nothing more was given for it`, row.id).run();
      await tell(env, `Crypto: ${what(row)} (${euro(row.cents)}) was paid a second time. Admin page > Money.`);
    }
  } else if (j.state === "paid") {
    // one UPDATE that checks and sets: two notices at once can't both count it
    await env.DB.prepare("UPDATE coinpays SET state = 'paid', why = '', payment = ?, coin = ?, paid_at = ? WHERE id = ? AND state IN ('new', 'moving', 'review')").bind(String(payment), coin, t, row.id).run();
  } else if (j.state === "review") {
    const r = await env.DB.prepare("UPDATE coinpays SET state = 'review', why = ?, payment = ?, parent = ?, coin = ? WHERE id = ? AND state IN ('new', 'moving')").bind(j.why, String(payment), from || null, coin, row.id).run();
    if ((r.meta || r).changes > 0) await tell(env, `Crypto: ${what(row)} (${euro(row.cents)}) needs you. ${j.why}. Admin page > Money.`);
  } else if (j.state === "moving") {
    await env.DB.prepare("UPDATE coinpays SET state = 'moving', payment = ?, coin = ? WHERE id = ? AND state = 'new'").bind(String(payment), coin, row.id).run();
  }
  const r = await rowOf(env, row.id);
  if ((r.state === "paid" && !r.given) || (r.state === "back" && r.given)) await hand(env, r, free);
  return r;
}

const dayOf = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
const sizeOf = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`);

/// Every day: payments whose notice got lost, hand-outs that stopped half way, plans that ran out, and the mails 14 and 3 days
/// before that. mail(to, subject, text) -> true when it went out
export async function coinsDaily(env, free, mail, t = now()) {
  const all = async (q, ...v) => (await env.DB.prepare(q).bind(...v).all()).results || [];
  await env.DB.prepare("DELETE FROM coinpays WHERE state = 'new' AND at < ?").bind(t - FORGET).run();
  // for the books: five years, for a payment that belongs to no account (any more)
  await env.DB.prepare("DELETE FROM coinpays WHERE (user_id IS NULL OR user_id = 'gone') AND at < ?").bind(t - 5 * 366 * DAY).run();
  if (ready(env)) for (const r of await all("SELECT * FROM coinpays WHERE state IN ('new', 'moving', 'review') AND payment IS NOT NULL ORDER BY looked LIMIT 100")) {
    try { await look(env, r, r.payment, free); } catch (e) { console.log("coins:", e && e.message); }
  }
  for (const r of await all("SELECT * FROM coinpays WHERE state = 'paid' AND given = 0")) await hand(env, r, free);
  for (const u of await all("SELECT id FROM users WHERE coin_gb > 0 AND coin_until <= ?", t)) await recount(env, u.id, free, t);
  for (const u of await all("SELECT id, email, coin_gb, coin_until, paid_sub, gift_gb, gift_until FROM users WHERE coin_gb > 0 AND coin_until < ?", t + 14 * DAY)) {
    // somebody who keeps their space through Polar or a given plan has nothing to do
    if (u.paid_sub || (u.gift_gb >= u.coin_gb && (!u.gift_until || u.gift_until > u.coin_until))) continue;
    const last = await env.DB.prepare("SELECT id, told FROM coinpays WHERE user_id = ? AND kind = 'plan' AND state = 'paid' ORDER BY paid_at DESC LIMIT 1").bind(u.id).first();
    const stage = u.coin_until < t + 3 * DAY ? 2 : 1;
    if (!last || last.told >= stage) continue;
    const ok = await mail(u.email, `Your Echo Premium ends on ${dayOf(u.coin_until)}`,
      `Hi,\n\nYour Echo Premium (${sizeOf(u.coin_gb)}) ends on ${dayOf(u.coin_until)}. You paid it with crypto, so it doesn't renew by itself and nothing is taken from you.\n\n`
      + `To keep it, add 3 months or a year before then. The days you have left are added: https://echoclip.link/pricing\n\n`
      + `If you don't, your account goes back to the free plan. Clips above its 5 GB stay for at least 30 days, and we email you again before any is removed.\n\nEcho - echoclip.link`);
    if (ok) await env.DB.prepare("UPDATE coinpays SET told = ? WHERE id = ?").bind(stage, last.id).run();
  }
}

/// The Money page's numbers: sums in euro cents (last 30 days, all time) and the newest 50 payments, without names
export async function coinSums(env, t = now()) {
  const sum = async (kind) => (await env.DB.prepare("SELECT COUNT(*) AS n, COALESCE(SUM(cents), 0) AS total, COALESCE(SUM(CASE WHEN paid_at > ? THEN cents END), 0) AS month FROM coinpays WHERE state = 'paid' AND kind = ?").bind(t - 30 * DAY, kind).first());
  const list = (await env.DB.prepare(`SELECT c.id, c.kind, c.gb, c.months, c.cents, c.coin, c.payment, c.state, c.why, c.at, c.paid_at, u.email FROM coinpays c LEFT JOIN users u ON u.id = c.user_id
    WHERE c.state != 'new' ORDER BY c.at DESC LIMIT 50`).all()).results || [];
  // what the plans that run now cost in a year, for a monthly number like the one of Polar's yearly plans
  const run = await env.DB.prepare("SELECT COALESCE(SUM((SELECT cents * 12 / months FROM coinpays c WHERE c.user_id = u.id AND c.kind = 'plan' AND c.state = 'paid' ORDER BY paid_at DESC LIMIT 1)), 0) AS cents FROM users u WHERE u.coin_gb > 0 AND u.coin_until > ?").bind(t).first();
  return { ready: ready(env), open: await isOpen(env), tips: await sum("tip"), plans: { ...(await sum("plan")), running: run.cents }, list };
}

/// open to everybody:
///  GET /coin            -> { open, owner, signed, min }
///  POST /coin/tip       { amount, back } -> { url } of NOWPayments' page. 10 an hour per network
///  POST /coin/notice?o= NOWPayments says something changed; 60 an hour per payment, and only their own answer counts
///  POST /coin/done      { coin, np } -> how far the payment is, for the thank-you page. 240 an hour per network
/// signed in:
///  POST /coin/plan      { gb, interval: month | year } -> { url }: that much time of Echo Premium
/// the owner only:
///  POST /coin/open      -> crypto works for everybody from now on
///  POST /admin/coin     { id, to: "paid" | "back" } -> count a payment that waits, or note that it was paid back (admin session)
export function coinRoutes({ userFromToken, isAdminEmail, adminDenied, allow, netOf, body, json, fail, plans, freeBytes, log }) {
  const who = async (req, env) => { const user = await userFromToken(req, env); return { user, owner: !!user && isAdminEmail(env, user.email) }; };
  const may = async (env, w) => ready(env) && (w.owner || (await isOpen(env)));
  const BUSY = "NOWPayments isn't answering right now. Try again in a minute.";

  async function invoice(env, url, row, text, cancel) {
    const id = [...crypto.getRandomValues(new Uint8Array(16))].map((x) => x.toString(16).padStart(2, "0")).join("");
    const back = `${url.origin}/thanks?coin=${id}`;
    let j;
    try {
      j = await ask(env, "POST", "/invoice", { price_amount: row.cents / 100, price_currency: "eur", order_id: `sonela-${id}`, order_description: text,
        ipn_callback_url: `${url.origin}/coin/notice?o=${id}`, success_url: back, partially_paid_url: back, cancel_url: url.origin + cancel });
    } catch (e) { console.log("coins:", e && e.message); return fail(BUSY, 502); }
    if (!NUM.test(String(j.id || "")) || !/^https:\/\/nowpayments\.io\//.test(String(j.invoice_url))) { console.log("coins: an odd invoice answer"); return fail(BUSY, 502); }
    await env.DB.prepare("INSERT INTO coinpays (id, kind, user_id, gb, cents, currency, invoice, at, months) VALUES (?, ?, ?, ?, ?, 'EUR', ?, ?, ?)").bind(id, row.kind, row.user, row.gb, row.cents, String(j.id), now(), row.months || 12).run();
    return json({ url: j.invoice_url });
  }

  return {
    "GET /coin": async (req, env) => {
      const w = await who(req, env);
      // open = plans can be paid with crypto (Echo and the plan cards read it); tips / tipsOwner = the tip box
      return json({ open: await plansOpen(env), tips: await isOpen(env), tipsOwner: w.owner && ready(env), signed: !!w.user, min: MIN / 100 });
    },
    "POST /coin/tip": async (req, env, url) => {
      if (!(await allow(env, `coin:${netOf(req)}`, 10, 3600))) return fail("Too many tries from your network. Try again in an hour.", 429);
      const b = await body(req), w = await who(req, env);
      if (!(await may(env, w))) return fail("Crypto can't be used here right now", 503);
      const cents = centsOf(b.amount);
      if (!cents) return fail(`With crypto, pick an amount from €${MIN / 100} to €${MAX / 100}`);
      const back = /^\/([a-z]{2}\/)?pricing$/.test(String(b.back || "")) ? b.back : "/pricing";
      return invoice(env, url, { kind: "tip", user: w.user ? w.user.id : null, gb: 0, cents }, "Tip for Echo", `${back}#tip`);
    },
    "POST /coin/plan": async (req, env, url) => {
      if (!(await allow(env, `coin:${netOf(req)}`, 10, 3600))) return fail("Too many tries from your network. Try again in an hour.", 429);
      const b = await body(req), w = await who(req, env);
      if (!w.user) return fail("Sign in first", 401);
      if (!(await plansOpen(env))) return fail("Echo Premium can't be paid with crypto right now", 503);
      const p = (await plans(env)).find((x) => x.interval === (b.interval === "month" ? "month" : "year") && x.gb === Number(b.gb) && String(x.currency).toLowerCase() === "eur");
      if (!p) return fail("That plan isn't available");
      const u = w.user;
      if (u.paid_sub || (u.polar_sub && !offPolar(u))) return fail(u.paid_ends ? `Your plan through Polar runs until ${dayOf(u.paid_ends)}. You can pay with crypto after that.` : "You already pay for a plan through Polar. Cancel it there first, then you can pay with crypto when it ends.", 409);
      if (u.gift_gb >= p.gb && !u.gift_until) return fail("You have that much space already", 409);
      if (u.coin_gb > p.gb && u.coin_until > now()) return fail(`Your ${sizeOf(u.coin_gb)} run until ${dayOf(u.coin_until)}. You can pick a smaller plan after that.`, 409);
      const months = coinMonths(p.interval);
      return invoice(env, url, { kind: "plan", user: u.id, gb: p.gb, cents: Math.round(p.price * 100) * (p.interval === "month" ? months : 1), months }, `Echo Premium, ${sizeOf(p.gb)} for ${months === 12 ? "one year" : `${months} months`}`, "/pricing");
    },
    "POST /coin/notice": async (req, env, url) => {
      const id = url.searchParams.get("o") || "", row = ready(env) && ID.test(id) && (await rowOf(env, id));
      if (!row) return fail("Not found", 404);
      if (!(await allow(env, `coinn:${id}`, 60, 3600))) return fail("Too many", 429);
      const b = await body(req), pay = String((b && b.payment_id) || ""), parent = String((b && b.parent_payment_id) || "");
      if (!NUM.test(pay)) return json({ ok: true });
      // an error here makes NOWPayments send it again
      try { await look(env, row, pay, freeBytes(env), NUM.test(parent) && parent !== "0" ? parent : ""); } catch (e) { console.log("coins:", e && e.message); return fail("Try again", 503); }
      return json({ ok: true });
    },
    "POST /coin/done": async (req, env) => {
      if (!(await allow(env, `coind:${netOf(req)}`, 240, 3600))) return fail("Too many tries from your network. Try again in an hour.", 429);
      const b = await body(req), id = String(b.coin || "");
      let r = ID.test(id) && (await rowOf(env, id));
      if (!r) return fail("There's no payment at this address", 404);
      const pay = r.payment || (NUM.test(String(b.np || "")) ? String(b.np) : "");
      if (pay && ready(env) && ["new", "moving"].includes(r.state) && r.looked < now() - 10) {
        try { r = await look(env, r, pay, freeBytes(env)); } catch (e) { console.log("coins:", e && e.message); }   // the notice comes as well
      }
      const w = await who(req, env);
      if (w.user && !r.user_id && r.kind === "tip" && ["moving", "paid", "review"].includes(r.state)) {
        // the first account that opens it signed in gets it
        await env.DB.prepare("UPDATE coinpays SET user_id = ? WHERE id = ? AND user_id IS NULL").bind(w.user.id, id).run();
        r = await rowOf(env, id);
      }
      const mine = !!w.user && r.user_id === w.user.id, p = mine ? await env.DB.prepare("SELECT handle FROM profiles WHERE user_id = ?").bind(w.user.id).first() : null;
      const u = mine && r.kind === "plan" && r.state === "paid" ? await env.DB.prepare("SELECT coin_until FROM users WHERE id = ?").bind(w.user.id).first() : null;
      return json({ kind: r.kind, state: r.state, gb: r.gb, months: r.months, cents: r.cents, currency: r.currency, at: r.paid_at || r.at, coin: r.coin || "", number: r.state === "new" ? "" : r.payment || "", until: u ? u.coin_until : 0,
        badge: mine ? "mine" : r.user_id ? "given" : "free", handle: p ? p.handle : "", canOpen: w.owner && r.state === "paid" && !(await isOpen(env)) });
    },
    "POST /coin/open": async (req, env) => {
      if (!(await who(req, env)).owner) return fail("Not signed in as the owner", 403);
      if (!ready(env)) return fail(CLOSED.now ? "Crypto is closed: NOWPayments doesn't serve people living in the EU" : "NOWPAYMENTS_KEY isn't set", 409);
      await env.DB.prepare("INSERT OR IGNORE INTO switches (name, at, note) VALUES ('site_coins', ?, 'tips and yearly plans with crypto')").bind(now()).run();
      return json({ ok: true });
    },
    "POST /admin/coin": async (req, env) => {
      const denied = await adminDenied(req, env); if (denied) return denied;
      const b = await body(req), id = String(b.id || ""), row = ID.test(id) && (await rowOf(env, id));
      if (!row) return fail("No such payment", 404);
      if (b.to === "paid" && row.state === "review") await env.DB.prepare("UPDATE coinpays SET state = 'paid', why = 'Counted by hand', paid_at = ? WHERE id = ? AND state = 'review'").bind(now(), id).run();
      else if (b.to === "back" && ["paid", "review"].includes(row.state)) await env.DB.prepare("UPDATE coinpays SET state = 'back', why = 'Paid back by hand' WHERE id = ?").bind(id).run();
      else return fail("That doesn't fit this payment", 409);
      const r = await rowOf(env, id);
      await hand(env, r, freeBytes(env));
      await log(env, "admin", r.state === "paid" ? "counted a crypto payment" : "noted a crypto payment as paid back", `${what(r)}, ${euro(r.cents)}`);
      return json({ ok: true, state: r.state });
    },
  };
}
