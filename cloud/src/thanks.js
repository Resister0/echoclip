// The thank-you pages after paying: one for Echo Premium (Polar), one for a tip (PayPal),
// each with what was really paid.
// The plan's page is filled in by the server from Polar's checkout; the tip's page asks POST /tip/done itself (tip.js,
// site/thanks.js), since opening an address must not take a payment. No name or email on either: an address can be passed on.
import { STEPS, acts, shell } from "./pages.js";
import { book } from "./badgebook.js";
import { intervalOf } from "./interval.js";
import { SIZES } from "./planstate.js";
import { EARLY_SUPPORT } from "./badges.js";
import { BADGE_SAYS, CLOUD, HOURS, PERKS } from "../site/perks.js";

const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const money = (cents, cur) => new Intl.NumberFormat("en-IE", { style: "currency", currency: String(cur || "eur").toUpperCase() }).format(cents / 100);
const day = (t) => new Date(t).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

const CSS = `
.paid{display:grid;gap:4px;padding-bottom:24px;border-bottom:1px solid #ffffff14}.paid span{color:#c4c4c4;font-size:15px}
.paid b{font-size:clamp(36px,2vw + 26px,56px);font-weight:500;letter-spacing:-.04em;line-height:1.05;font-variant-numeric:tabular-nums}
.facts{display:grid;margin-bottom:28px}.facts div{display:flex;justify-content:space-between;gap:24px;padding:14px 0;border-bottom:1px solid #ffffff14}
.facts dt{color:#c4c4c4}.facts dd{margin:0;text-align:right;overflow-wrap:anywhere;font-variant-numeric:tabular-nums}
.got{display:flex;align-items:center;gap:16px}/* the medal of a profile (site/medal.css), drawn here: these pages load no other file */
.got i{position:relative;isolation:isolate;flex:none;display:grid;place-items:center;width:56px;height:56px;color:#fff;clip-path:polygon(50% 0,93% 25%,93% 75%,50% 100%,7% 75%,7% 25%);background:color-mix(in srgb,var(--b) 55%,#fff)}
.got i:before{content:"";position:absolute;z-index:-1;inset:6%;clip-path:inherit;background:linear-gradient(160deg,color-mix(in srgb,var(--b) 85%,#fff),color-mix(in srgb,var(--b) 72%,#000))}
.got svg{width:26px;height:26px;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}.got b{display:block;font-weight:500;font-size:17px}.got span span{color:#c4c4c4;font-size:15px}
.mine{display:grid;gap:16px;margin-bottom:28px}h2.all{margin:56px 0 28px;padding-top:40px;border-top:1px solid #ffffff14;font-size:28px}ul.perks{columns:2;column-gap:64px;margin:0;padding:0;list-style:none}.perks li{display:flex;gap:14px;break-inside:avoid;padding-bottom:22px}
.perks svg{flex:none;width:22px;height:22px;margin-top:1px;fill:none;stroke:#9d85ff;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}.perks b{font-weight:500;font-size:17px}.perks b a{color:inherit}.perks p{margin:2px 0 0;color:#c4c4c4;font-size:15px;line-height:1.5}@media(max-width:760px){ul.perks{columns:1}}
.try{margin-bottom:24px;padding:14px 18px;border-radius:14px;background:#e3b3411f;color:#f0cf7d}.try .btn{margin-top:12px;color:#efefef}
[hidden]{display:none!important}.wait .paid b{color:#8f8f94}`;

const facts = (rows) => `<dl class="facts">${rows.filter((r) => r && r[1]).map(([k, v]) => `<div><dt>${esc(k)}</dt><dd>${esc(v)}</dd></div>`).join("")}</dl>`;
export const badgeBox = (d, text) => `<div class="got" style="--b:${d.color}"><i><svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d.icon}"/></svg></i><span><b>${esc(d.name)}</b><span>${text}</span></span></div>`;

const BILLED = { month: "Every month", quarter: "Every 3 months", year: "Once a year" };
/// What a Polar checkout says in plain rows, or null when it isn't one that was paid: { done, size, total, rows }.
/// until = when the account's plan is paid to (0 = Polar's message about it hasn't come yet)
export function planFacts(c, planName, until = 0) {
  if (!c || !["confirmed", "succeeded"].includes(c.status) || !c.product) return null;
  const gb = Number((c.product.metadata || {}).quota_gb);
  if (!gb) return null;
  const tax = Number(c.tax_amount) || 0, off = Number(c.discount_amount) || 0;
  return {
    done: c.status === "succeeded", gb, size: planName(gb), total: money(Number(c.total_amount) || 0, c.currency),
    rows: [["Plan", `Echo Premium, ${planName(gb)}`], ["Billed", BILLED[intervalOf(c.product)]],
      ["Discount", off > 0 ? `-${money(off, c.currency)}` : ""], ["VAT included", tax > 0 ? money(tax, c.currency) : ""],
      ["Date", day(c.modified_at || c.created_at || Date.now())], ["Next payment", until > 0 ? day(until * 1000) : ""]],
  };
}

const NEXT = ["Echo shows the new space within a minute, under Settings → Cloud.",
  "The receipt comes by email from Polar. You can change or cancel the plan in Echo, under Settings → Cloud."];
/// the badges that come with it; Early Premium only while a new plan still gets it
const badges = (D, t) => `<div class="mine">${["early_premium", "premium"].filter((k) => D[k] && (k !== "early_premium" || t < EARLY_SUPPORT)).map((k) => badgeBox(D[k], BADGE_SAYS[k])).join("")}</div>`;
/// everything the plan has, each with the way to where it's set up (the pricing page's own words); the badges stand above already
const perks = (gb) => `<h2 class="all">Included in your plan</h2><ul class="perks">${[...(HOURS[gb] ? [[CLOUD, "Space in Echo Cloud", HOURS[gb], ""]] : []), ...PERKS.filter((p) => p[1] !== "The Echo Premium badge")]
  .map(([d, name, text, href, how]) => `<li><svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg><div><b>${href ? `<a href="${href}">${esc(name)}</a>` : esc(name)}</b><p>${esc(how ? `${text} ${how}` : text)}</p></div></li>`).join("")}</ul>`;

/// D = the badges as they are now (badgebook.js), here and below
export function thanksPlan(size, f, D, gb = 0, t = Date.now() / 1000) {
  const left = `<div><h1>Thank you for supporting Echo</h1>
<p class="lead">${f && !f.done ? "Polar is finishing your payment. Your space comes as soon as it's through, usually within a minute."
    : `${size || f ? `Your ${esc(f ? f.size : size)} of space is on the way` : "Your new space is on the way"}. You can close this tab and go back to Echo.`}</p>${acts([["Customise your profile", "/customize"], ["Get Echo for another PC", "/download"]])}</div>`;
  const card = `<div class="card">${f ? `<div class="paid"><span>${f.done ? "You paid" : "You pay"}</span><b>${esc(f.total)}</b></div>${facts(f.rows)}` : ""}${badges(D, t)}<h2>What happens now</h2>${STEPS(NEXT)}</div>`;
  return shell("Echo Premium", `<div class="two">${left}${card}</div>${perks(gb || (f && f.gb))}`, { css: CSS });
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

/// GET /thanks: ?tip=<number> after a tip, ?gb=&checkout_id= after a plan. 60 an hour per network ask Polar; past that, or
/// when Polar doesn't answer, the page only names the size like it did before.
export function thanksRoutes({ polar, planName, allow, netOf }) {
  return {
    "GET /thanks": async (req, env, url) => {
      const D = (await book(env)).defs;
      if (url.searchParams.has("tip")) return thanksTip(D);
      const gb = Number(url.searchParams.get("gb")), id = url.searchParams.get("checkout_id") || "";
      let f = null;
      if (/^[0-9a-f-]{36}$/i.test(id) && (await allow(env, `thx:${netOf(req)}`, 60, 3600))) {
        try {
          const c = await polar(env, "GET", `/v1/checkouts/${id}`);
          const u = c.external_customer_id && (await env.DB.prepare("SELECT paid_sub, paid_until FROM users WHERE id = ?").bind(c.external_customer_id).first());
          f = planFacts(c, planName, u && c.subscription_id && u.paid_sub === c.subscription_id ? u.paid_until : 0);
        } catch (e) { console.log("thanks:", e && e.message); }
      }
      return thanksPlan(SIZES.includes(gb) ? planName(gb) : "", f, D, SIZES.includes(gb) ? gb : 0);
    },
  };
}
