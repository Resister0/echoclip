// The thank-you pages after paying: one for Echo Premium (Polar), one for a tip (PayPal), one for crypto (both, NOWPayments),
// each with what was really paid.
// The plan's page is filled in by the server from Polar's checkout; the tip's page asks POST /tip/done itself (tip.js,
// site/thanks.js), since opening an address must not take a payment. No name or email on either: an address can be passed on.
import { STEPS, acts, shell } from "./pages.js";
import { book } from "./badgebook.js";

const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const money = (cents, cur) => new Intl.NumberFormat("en-IE", { style: "currency", currency: String(cur || "eur").toUpperCase() }).format(cents / 100);
const day = (t) => new Date(t).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

const CSS = `
.paid{display:grid;gap:4px;padding-bottom:24px;border-bottom:1px solid #ffffff14}.paid span{color:#c4c4c4;font-size:15px}
.paid b{font-size:clamp(36px,2vw + 26px,56px);font-weight:500;letter-spacing:-.04em;line-height:1.05;font-variant-numeric:tabular-nums}
.facts{display:grid;margin-bottom:28px}.facts div{display:flex;justify-content:space-between;gap:24px;padding:14px 0;border-bottom:1px solid #ffffff14}
.facts dt{color:#c4c4c4}.facts dd{margin:0;text-align:right;overflow-wrap:anywhere;font-variant-numeric:tabular-nums}
.got{display:flex;align-items:center;gap:16px}.got i{flex:none;display:grid;place-items:center;width:48px;height:48px;border-radius:14px;color:var(--b);background:color-mix(in srgb,var(--b) 20%,transparent)}
.got svg{width:26px;height:26px;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}.got b{display:block;font-weight:500;font-size:17px}.got span span{color:#c4c4c4;font-size:15px}
.try{margin-bottom:24px;padding:14px 18px;border-radius:14px;background:#e3b3411f;color:#f0cf7d}.try .btn{margin-top:12px;color:#efefef}
[hidden]{display:none!important}.wait .paid b{color:#8f8f94}`;

const facts = (rows) => `<dl class="facts">${rows.filter((r) => r && r[1]).map(([k, v]) => `<div><dt>${esc(k)}</dt><dd>${esc(v)}</dd></div>`).join("")}</dl>`;
export const badgeBox = (d, text) => `<div class="got" style="--b:${d.color}"><i><svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d.icon}"/></svg></i><span><b>${esc(d.name)}</b><span>${text}</span></span></div>`;

/// What a Polar checkout says in plain rows, or null when it isn't one that was paid: { done, size, total, rows }.
/// until = when the account's plan is paid to (0 = Polar's message about it hasn't come yet)
export function planFacts(c, planName, until = 0) {
  if (!c || !["confirmed", "succeeded"].includes(c.status) || !c.product) return null;
  const gb = Number((c.product.metadata || {}).quota_gb), every = c.product.recurring_interval;
  if (!gb) return null;
  const tax = Number(c.tax_amount) || 0, off = Number(c.discount_amount) || 0;
  return {
    done: c.status === "succeeded", size: planName(gb), total: money(Number(c.total_amount) || 0, c.currency),
    rows: [["Plan", `Echo Premium, ${planName(gb)}`], ["Billed", every === "year" ? "Once a year" : every === "month" ? "Every month" : ""],
      ["Discount", off > 0 ? `-${money(off, c.currency)}` : ""], ["VAT included", tax > 0 ? money(tax, c.currency) : ""],
      ["Date", day(c.modified_at || c.created_at || Date.now())], ["Next payment", until > 0 ? day(until * 1000) : ""]],
  };
}

const NEXT = ["Echo shows the new space within a minute, under Settings → Cloud.",
  "The receipt comes by email from Polar. You can change or cancel the plan in Echo, under Settings → Cloud."];
const ring = (D) => `<div style="margin-bottom:28px">${badgeBox(D.premium, "On your profile, with the ring and room for 12 pinned clips.")}</div>`;

/// D = the badges as they are now (badgebook.js), here and below
export function thanksPlan(size, f, D) {
  const left = `<div><h1>${f ? "Thank you for getting Echo Premium" : esc(size ? `${size} of space is on the way` : "Your new space is on the way")}</h1>
<p class="lead">${f && !f.done ? "Polar is finishing your payment. Your space comes as soon as it's through, usually within a minute."
    : `${f ? `Your ${esc(f.size)} of space ${f.done ? "is on the way" : ""}. ` : "Echo Premium is on. "}You can close this tab and go back to Echo.`}</p>${acts([["Customise your profile", "/customize"], ["Get Echo for another PC", "/download"]])}</div>`;
  const card = `<div class="card">${f ? `<div class="paid"><span>${f.done ? "You paid" : "You pay"}</span><b>${esc(f.total)}</b></div>${facts(f.rows)}` : ""}${ring(D)}<h2>What happens now</h2>${STEPS(NEXT)}</div>`;
  return shell("Echo Premium", `<div class="two">${left}${card}</div>`, { css: CSS });
}

export function thanksTip(D) {
  return shell("Thank you", `<div class="two wait" id="tip" aria-live="polite"><div><h1 id="t-h">Checking your tip with PayPal</h1><p class="lead" id="t-p">This takes a few seconds.</p>
<div class="acts" id="t-acts" hidden></div></div>
<div class="card" id="t-card"><div class="try" id="t-try" hidden>This was play money from PayPal's Sandbox. Nothing was paid, and the badge goes again tomorrow.<br><button class="btn s" type="button" id="t-open" hidden>Open tips for everyone</button></div>
<div class="paid"><span id="t-w">Your tip</span><b id="t-sum">…</b></div>
<dl class="facts"><div><dt>Paid with</dt><dd>PayPal</dd></div><div><dt>Date</dt><dd id="t-day">…</dd></div><div id="t-nr" hidden><dt>Payment number</dt><dd></dd></div></dl>
<div id="t-badge" hidden>${badgeBox(D.tipped, '<span id="t-bt"></span>')}</div></div></div>
<noscript><p class="lead">This page needs JavaScript to finish your tip with PayPal. Turn it on and load the page again.</p></noscript>`, { css: CSS, script: "/thanks.js" });
}

/// after paying with crypto (coinpay.js): the coins need a few minutes, so site/thankscoin.js keeps asking until they're there
export function thanksCoin(D) {
  return shell("Thank you", `<div class="two wait" id="coin" aria-live="polite"><div><h1 id="c-h">Looking for your payment</h1><p class="lead" id="c-p">This takes a few seconds.</p>
<div class="acts" id="c-acts" hidden></div></div>
<div class="card" id="c-card"><div class="try" id="c-own" hidden>Only you can pay with crypto so far, and this one worked.<br><button class="btn s" type="button" id="c-open">Open crypto for everyone</button></div>
<div class="paid"><span id="c-w">Your payment</span><b id="c-sum">…</b></div>
<dl class="facts"><div><dt>For</dt><dd id="c-for">…</dd></div><div><dt>Paid with</dt><dd id="c-with">Crypto, through NOWPayments</dd></div><div><dt>Date</dt><dd id="c-day">…</dd></div><div id="c-till" hidden><dt>Runs until</dt><dd></dd></div><div id="c-nr" hidden><dt>Payment number</dt><dd></dd></div></dl>
<div id="c-tip" hidden>${badgeBox(D.tipped, '<span id="c-bt"></span>')}</div><div id="c-plan" hidden>${badgeBox(D.premium, "On your profile, with the ring and room for 12 pinned clips.")}</div></div></div>
<noscript><p class="lead">This page needs JavaScript to show your payment. It arrives without it too.</p></noscript>`, { css: CSS, script: "/thankscoin.js" });
}

/// GET /thanks: ?tip=<number> after a tip, ?coin=<number> after paying with crypto, ?gb=&checkout_id= after a plan. 60 an hour per network ask Polar; past that, or
/// when Polar doesn't answer, the page only names the size like it did before.
export function thanksRoutes({ polar, planName, allow, netOf }) {
  return {
    "GET /thanks": async (req, env, url) => {
      const D = (await book(env)).defs;
      if (url.searchParams.has("tip")) return thanksTip(D);
      if (url.searchParams.has("coin")) return thanksCoin(D);
      const gb = Number(url.searchParams.get("gb")), id = url.searchParams.get("checkout_id") || "";
      let f = null;
      if (/^[0-9a-f-]{36}$/i.test(id) && (await allow(env, `thx:${netOf(req)}`, 60, 3600))) {
        try {
          const c = await polar(env, "GET", `/v1/checkouts/${id}`);
          const u = c.external_customer_id && (await env.DB.prepare("SELECT paid_sub, paid_until FROM users WHERE id = ?").bind(c.external_customer_id).first());
          f = planFacts(c, planName, u && c.subscription_id && u.paid_sub === c.subscription_id ? u.paid_until : 0);
        } catch (e) { console.log("thanks:", e && e.message); }
      }
      return thanksPlan([250, 500, 1000].includes(gb) ? planName(gb) : "", f, D);
    },
  };
}
