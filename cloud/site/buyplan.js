// The buttons on the plan cards of /pricing: buy or change. Signed out, a box signs you in right there (signbox.js) and goes on
// with the same plan; signing in with Discord leaves and comes back to it (?buy=250-year). Paying happens on Polar's checkout.
// site.js loads this and holds the texts for the translations. The prices and the switch above the cards: planprice.js.

import { priceCards } from "./planprice.js";
import { discordReady, signBox } from "./signbox.js";

/// What a card's button does for this account. me = GET /me (null = signed out), gb = the card's size, every = how often the price on it is paid.
/// Returns { mine: it's the plan they have, same: the size they have, paid more or less often, go, label }:
///   in (sign in first), card (Polar's checkout), switch (from the plan they pay for: /change-plan, changeplan.js), polar (the subscription's own page),
///   manage (their own plan, nothing to buy: the account page), none (a smaller size their plan already covers: a quiet label)
export function choice(me, gb, every) {
  const get = { mine: false, same: false, go: "card", label: "Get {size}" };
  if (!me) return { ...get, go: "in" };
  const [, n, unit] = /^([\d.]+) ([GT])B$/.exec(me.plan || "") || [], now = n ? Number(n) * (unit === "T" ? 1000 : 1) : 0;
  const size = now === gb, less = gb < now;
  // how often they pay isn't always known, and a plan Echo gave isn't paid at all: then the size alone decides
  const same = size && !!me.every && !!every && me.every !== every, mine = size && !same;
  // paid on Polar: another checkout would be a second subscription, so the one they have changes. Cancelling and the card are on Polar's page
  if (me.paid && !me.gift) return { mine, same, go: mine ? "polar" : "switch", label: mine ? "Change or cancel" : same ? "Change how you pay" : "Switch to {size}" };
  // given by Echo for good: buying the same or less gives nothing
  if (me.gift && !me.until && (mine || less)) return mine ? { mine, same, go: "manage", label: "See your plan" } : { mine, same, go: "none", label: "In your plan" };
  return { ...get, mine, same };
}

/// "?buy=250-year", "?buy=50-quarter" -> { gb, interval }, or null
export function wanted(search) {
  const [, gb, interval] = /^(\d{2,4})-(month|quarter|year)$/.exec(new URLSearchParams(search).get("buy") || "") || [];
  return gb ? { gb: Number(gb), interval } : null;
}

function start() {
  const cards = [...document.querySelectorAll(".plan[data-gb]")], msg = document.getElementById("buy-msg");
  if (!cards.length || !msg) return;
  const T = (s) => (window.ECHO_T && window.ECHO_T[s]) || s, lang = document.documentElement.lang || "en", KEY = "echo_site_token";
  const size = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`);
  const prices = priceCards(T, lang);
  const BUSY = "That didn't work. Try again in a moment.";
  let token = "", me = null, known = false;
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  const ask = async (method, path, b) => {
    const r = await fetch(path, { method, headers: { accept: "application/json", "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: b ? JSON.stringify(b) : undefined });
    const x = await r.json().catch(() => ({}));
    if (r.status === 401) { token = ""; me = null; try { localStorage.removeItem(KEY); } catch { /* fine */ } }
    if (!r.ok) throw Object.assign(new Error(x.error || BUSY), { status: r.status });
    return x;
  };
  const say = (t) => { msg.textContent = t; msg.hidden = !t; };
  const look = (...k) => document.dispatchEvent(new CustomEvent("ec-look", { detail: k }));   // counted as totals (pricelook.js)
  const signIn = (gb, interval) => { look("buy-signin"); return signBox({ T, size: size(gb), next: `${location.pathname}?buy=${gb}-${interval}`, done: async (t) => {
    token = t; ready = load(); await ready;
    // they may have this plan or a bigger one already: then the cards say so, and nothing is bought
    if (choice(me, gb).go === "card") { busy = false; await buy(gb, interval); }
  } }); };

  let seen = false;
  const has = () => !!(me && /^\d/.test(me.plan || ""));
  const draw = () => cards.forEach((card) => {
    const gb = Number(card.dataset.gb), c = choice(me, gb, card.dataset.every), b = card.querySelector(".ec-buy"), tag = card.querySelector(".tag");
    if (tag.dataset.was === undefined) tag.dataset.was = tag.textContent;
    // "Most popular" and its violet are for somebody who still has to pick
    tag.textContent = c.mine ? T("Your plan") : c.same ? T("You have this size") : has() ? "" : tag.dataset.was;
    card.classList.toggle("mine", c.mine);
    card.classList.toggle("same", c.same);
    if (card.dataset.best === undefined) card.dataset.best = card.classList.contains("best") ? "1" : "";
    if (card.dataset.best) { card.classList.toggle("best", !has()); b.classList.toggle("btn--primary", !has()); b.classList.toggle("btn--secondary", has()); }
    if (b.dataset.was === undefined) b.dataset.was = b.getAttribute("href");
    // every card keeps a button row, so the cards line up: their own plan links to the account, a smaller one only says it's covered
    b.hidden = !c.go;
    b.classList.toggle("off", c.go === "none");
    b.toggleAttribute("aria-disabled", c.go === "none");
    b.setAttribute("href", c.go === "manage" ? "/settings" : b.dataset.was);
    if (c.label) b.textContent = T(c.label).replace("{size}", size(gb));
    if ((c.mine || c.same) && gb === 1000 && !seen) { seen = true; prices.more(); }   // their plan is never hidden; closing it by hand stays closed
  });

  prices.changed = draw;   // the switch above the cards

  let busy = false;
  async function buy(gb, interval, b) {
    if (busy) return;
    busy = true; say("");
    if (b) b.classList.add("wait");
    try {
      await ready;
      const c = choice(me, gb, interval);
      if (["in", "card"].includes(c.go)) look(`get-${gb}`, `get-${interval}`);
      if (c.go === "card") look("buy-on");
      if (c.go === "in") { await signIn(gb, interval); return; }
      if (c.go === "polar") { location.href = (await ask("POST", "/portal")).url; return; }
      if (c.go === "manage") { location.href = "/settings"; return; }
      if (c.go === "switch") { look("sw-press"); location.href = `/change-plan?to=${gb}-${interval}`; return; }
      if (c.go !== "card") return;
      const p = ((await ask("GET", "/plans")).plans || []).find((x) => x.gb === gb && x.interval === interval);
      if (!p) throw new Error(BUSY);
      const { url } = await ask("POST", "/checkout", { product_id: p.id });
      look("buy-pay"); location.href = url;
    } catch (e) {
      if (e.status === 401) await signIn(gb, interval); else say(T(e.message));
    } finally { busy = false; if (b) b.classList.remove("wait"); }
  }

  cards.forEach((card) => card.querySelector(".ec-buy").addEventListener("click", (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault(); buy(Number(card.dataset.gb), card.dataset.every, e.currentTarget);   // what the card shows is what it buys
  }));

  const load = async () => {
    if (!token) discordReady();
    const m = token ? await ask("GET", "/me").catch((e) => ({ no: e.status })) : null;
    me = m && !m.no ? m : null; known = !m || !m.no || m.no === 401;
    // the page opens on what they pay now, unless they or the address already picked something
    if (me && me.every && !prices.picked() && !want) prices.pick(me.every);
    draw();
  };
  const want = wanted(location.search);
  let ready = load();

  // back from signing in, or sent here by Echo: go on with that plan. The address loses it first, so a reload or the way back doesn't do it again
  if (want) {
    history.replaceState(null, "", location.pathname);
    prices.pick(want.interval);
    if (want.gb === 1000) prices.more();
    document.getElementById("plans").scrollIntoView({ block: "center" });
    Promise.all([ready, prices.ready]).then(() => {
      // only what the address asked for: a size that isn't sold that way is shown with its own price and waits for a click
      const card = cards.find((x) => Number(x.dataset.gb) === want.gb && x.dataset.every === want.interval), c = card ? choice(me, want.gb) : {};
      // signed out still (sign-in left halfway): nothing happens by itself. Somebody who pays already sees their plan marked
      if (known && c.go === "card") buy(want.gb, want.interval);
    });
  }
}
if (typeof document !== "undefined") start();
