// The buttons on the plan cards of /pricing: buy, change or add a year. Signed out, a box signs you in right there (signbox.js) and goes on
// with the same plan; signing in with Discord leaves and comes back to it (?buy=250-year). A card goes straight to Polar's checkout. Once crypto is open
// (coinpay.js on the server) a small box asks which of the two. Echo opens this page too when there is that choice.
// site.js loads this and holds the texts for the translations.

import { discordReady, signBox } from "./signbox.js";

/// A month is paid 3 at a time with crypto, like the server counts it (coinMonths in coinpay.js)
export const sumOf = (p, byCoin) => (byCoin && p.interval === "month" ? Math.round(p.price * 300) / 100 : p.price);

/// What a card's button does for this account. me = GET /me (null = signed out), gb = the card's size, coin = crypto can be used.
/// Returns { mine: it's the plan they have, go, label }:
///   in (sign in first), card (by card, or pick when there's a choice), coin (crypto only), polar (the subscription's own page),
///   manage (their own plan, nothing to buy: the account page), none (a smaller size their plan already covers: a quiet label)
export function choice(me, gb, coin, interval = "year") {
  const get = { mine: false, go: "card", label: "Get {size}" };
  if (!me) return { ...get, go: "in" };
  const [, n, unit] = /^([\d.]+) ([GT])B$/.exec(me.plan || "") || [], now = n ? Number(n) * (unit === "T" ? 1000 : 1) : 0;
  const mine = now === gb, less = gb < now;
  // paid on Polar: another checkout would be a second subscription, so changing and cancelling happen on Polar's page
  if (me.paid && !me.gift) return { mine, go: "polar", label: mine ? "Change or cancel" : "Switch to {size}" };
  // time paid with crypto gets longer or bigger with crypto. A card plan next to it would be paid twice
  if (me.coin) {
    if (less) return { mine, go: "none", label: "In your plan" };
    if (mine && !coin) return { mine, go: "manage", label: "See your plan" };
    return coin ? { mine, go: "coin", label: !mine ? "Get {size}" : interval === "month" ? "Add 3 months" : "Add a year" } : get;
  }
  // given by Echo for good: buying the same or less gives nothing
  if (me.gift && !me.until && (mine || less)) return mine ? { mine, go: "manage", label: "See your plan" } : { mine, go: "none", label: "In your plan" };
  return { ...get, mine };
}

/// "?buy=250-year" -> { gb, interval }, or null
export function wanted(search) {
  const [, gb, interval] = /^(\d{2,4})-(month|year)$/.exec(new URLSearchParams(search).get("buy") || "") || [];
  return gb ? { gb: Number(gb), interval } : null;
}

function start() {
  const cards = [...document.querySelectorAll(".plan[data-gb]")], msg = document.getElementById("buy-msg");
  if (!cards.length || !msg) return;
  const T = (s) => (window.ECHO_T && window.ECHO_T[s]) || s, lang = document.documentElement.lang || "en", KEY = "echo_site_token";
  const esc = (t) => String(t).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  const size = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`);
  const money = (p) => new Intl.NumberFormat(lang === "en" ? "en-IE" : lang, { style: "currency", currency: String(p.currency || "eur").toUpperCase(), minimumFractionDigits: p.price % 1 ? 2 : 0 }).format(p.price);
  const picked = () => (document.querySelector('.toggle button.on[data-int="year"]') ? "year" : "month");
  const BUSY = "That didn't work. Try again in a moment.";
  let token = "", me = null, coin = false, known = false;
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  const ask = async (method, path, b) => {
    const r = await fetch(path, { method, headers: { accept: "application/json", "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: b ? JSON.stringify(b) : undefined });
    const x = await r.json().catch(() => ({}));
    if (r.status === 401) { token = ""; me = null; try { localStorage.removeItem(KEY); } catch { /* fine */ } }
    if (!r.ok) throw Object.assign(new Error(x.error || BUSY), { status: r.status });
    return x;
  };
  const say = (t) => { msg.textContent = t; msg.hidden = !t; };
  const signIn = (gb, interval) => signBox({ T, size: size(gb), next: `${location.pathname}?buy=${gb}-${interval}`, done: async (t) => {
    token = t; ready = load(); await ready;
    // they may have this plan or a bigger one already: then the cards say so, and nothing is bought
    if (["card", "coin"].includes(choice(me, gb, coin).go)) { busy = false; await buy(gb, interval); }
  } });

  const draw = () => cards.forEach((card) => {
    const gb = Number(card.dataset.gb), c = choice(me, gb, coin, picked()), b = card.querySelector(".ec-buy"), tag = card.querySelector(".tag");
    if (tag.dataset.was === undefined) tag.dataset.was = tag.textContent;
    tag.textContent = c.mine ? T("Your plan") : tag.dataset.was;
    card.classList.toggle("mine", c.mine);
    if (b.dataset.was === undefined) b.dataset.was = b.getAttribute("href");
    // every card keeps a button row, so the cards line up: their own plan links to the account, a smaller one only says it's covered
    b.hidden = !c.go;
    b.classList.toggle("off", c.go === "none");
    b.toggleAttribute("aria-disabled", c.go === "none");
    b.setAttribute("href", c.go === "manage" ? "/settings" : b.dataset.was);
    if (c.label) b.textContent = T(c.label).replace("{size}", size(gb));
  });

  let box = null;
  /// The ways to pay for this size, for a month or a year, picked at the top of the box like on the page: monthly = a month by card or
  /// 3 months with crypto (crypto has no single month), yearly = a year either way. Only crypto for somebody whose plan is paid that
  /// way. both = the size's plans, { month, year }
  function pick(both, interval, onlyCoin) {
    const price = (w) => money({ ...w.p, price: sumOf(w.p, w.coin) });
    if (box) box.remove();
    box = document.createElement("dialog"); box.className = "ec-tipbox ec-buybox"; box.setAttribute("aria-labelledby", "bp-h");
    const ways = (int) => [{ p: both[int], name: "Card", sub: int === "year" ? "Renews every year until you cancel" : "Renews every month until you cancel", logos: ["visa", "mastercard"] },
      { p: both[int], coin: true, name: "Crypto", sub: int === "year" ? "A year, doesn't renew by itself" : "3 months, doesn't renew by itself", logos: ["bitcoin"] }].filter((w) => w.p && (w.coin || !onlyCoin));
    const gb = both[interval].gb, notes = { card: "Checkout by Polar", coin: "Checkout by NOWPayments" };
    // the page's own Monthly / Yearly words, already in the page's language
    const word = (int) => { const b = document.querySelector(`.toggle button[data-int="${int}"]`); return b ? b.firstChild.textContent.trim() : int; };
    const ints = ["month", "year"].filter((x) => both[x]);
    box.innerHTML = `<form method="dialog"><button class="x" value="close" aria-label="${esc(T("Close"))}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
      <h2 id="bp-h">Echo Premium <span>${esc(size(gb))}</span></h2>
      ${ints.length > 1 ? `<div class="bb-t">${ints.map((x) => `<button type="button" data-int="${x}">${esc(word(x))}</button>`).join("")}</div>` : ""}
      <div class="bb-w" role="radiogroup" aria-label="${esc(T("Pay with"))}"></div>
      <div class="bb-p">${(onlyCoin ? ["coin"] : ["card", "coin"]).map((v) => `<p data-for="${v}">${esc(T(notes[v]))}</p>`).join("")}</div><button class="btn btn--primary" type="button" id="bp-go"></button><p class="tb-m" role="alert" hidden></p></form>`;
    document.body.append(box);
    const f = box.querySelector("form"), go = box.querySelector("#bp-go"), m = box.querySelector(".tb-m"), list = box.querySelector(".bb-w");
    let now = [];
    const way = () => now[Number(f.querySelector("[name=way]:checked").value)];
    const show = () => {
      const w = way(), c = !!w.coin;
      go.disabled = false; m.hidden = true;
      go.textContent = T(c ? "Pay {sum} with crypto" : "Pay {sum} by card").replace("{sum}", price(w));
      // both lines are there all the time, one of them see-through: the box is as tall as the longer one in every language
      box.querySelectorAll(".bb-p p").forEach((e) => { e.classList.toggle("on", (e.dataset.for === "coin") === c); e.setAttribute("aria-hidden", String(!e.classList.contains("on"))); });
    };
    // the same rows for a month or a year: only their words and prices change, the picked way stays picked, nothing moves
    const fill = (int) => {
      const was = list.querySelector("input:checked"), keep = was ? Number(was.value) : 0;
      now = ways(int);
      list.innerHTML = now.map((w, i) => `<label><input type="radio" name="way" value="${i}"${i === Math.min(keep, now.length - 1) ? " checked" : ""}><i></i><span><b>${esc(T(w.name))}${w.logos.map((x) => `<img class="ec-paylogo" src="/icons/pay-${x}.svg" alt="" width="34" height="22">`).join("")}</b><small>${esc(T(w.sub))}</small></span><strong>${esc(price(w))}</strong></label>`).join("");
      box.querySelectorAll(".bb-t button").forEach((b) => { b.classList.toggle("on", b.dataset.int === int); b.setAttribute("aria-pressed", String(b.dataset.int === int)); });
      show();
    };
    box.querySelectorAll(".bb-t button").forEach((b) => b.addEventListener("click", () => {
      fill(b.dataset.int);
      // the page behind follows, so its prices say the same after the box closes
      const pg = document.querySelector(`.toggle button[data-int="${b.dataset.int}"]`);
      if (pg && !pg.classList.contains("on")) pg.click();
    }));
    fill(interval);
    f.addEventListener("input", show);
    f.addEventListener("submit", (e) => { if (!e.submitter || e.submitter.value !== "close") { e.preventDefault(); if (!go.disabled) go.click(); } });
    go.onclick = async () => {
      const { p, coin: c } = way();
      go.disabled = true; m.hidden = true; go.textContent = T(c ? "Opening NOWPayments…" : "Opening Polar…");
      try { location.href = (await (c ? ask("POST", "/coin/plan", { gb: p.gb, interval: p.interval }) : ask("POST", "/checkout", { product_id: p.id }))).url; }
      catch (e) { if (e.status === 401) { box.close(); await signIn(gb, p.interval); return; } show(); m.textContent = T(e.message); m.hidden = false; }
    };
    box.addEventListener("click", (e) => { if (e.target === box) box.close(); });
    // back from the payment page with the browser's button: the page comes as it was left
    addEventListener("pageshow", show);
    show(); box.showModal();
  }

  let busy = false;
  async function buy(gb, interval, b) {
    if (busy) return;
    busy = true; say("");
    if (b) b.classList.add("wait");
    try {
      await ready;
      const c = choice(me, gb, coin);
      if (c.go === "in") { await signIn(gb, interval); return; }
      if (c.go === "polar") { location.href = (await ask("POST", "/portal")).url; return; }
      if (c.go === "manage") { location.href = "/settings"; return; }
      if (!["card", "coin"].includes(c.go)) return;
      const both = Object.fromEntries(((await ask("GET", "/plans")).plans || []).filter((x) => x.gb === gb).map((x) => [x.interval, x])), p = both[interval];
      if (!p) throw new Error(BUSY);
      if (coin) pick(both, interval, c.go === "coin");
      else location.href = (await ask("POST", "/checkout", { product_id: p.id })).url;
    } catch (e) {
      if (e.status === 401) await signIn(gb, interval); else say(T(e.message));
    } finally { busy = false; if (b) b.classList.remove("wait"); }
  }

  cards.forEach((card) => card.querySelector(".ec-buy").addEventListener("click", (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault(); buy(Number(card.dataset.gb), picked(), e.currentTarget);
  }));

  const load = async () => {
    if (!token) discordReady();
    const [c, m] = await Promise.all([ask("GET", "/coin").catch(() => ({})), token ? ask("GET", "/me").catch((e) => ({ no: e.status })) : null]);
    coin = !!(c.open || c.owner); me = m && !m.no ? m : null; known = !m || !m.no || m.no === 401;
    draw();
  };
  let ready = load();
  // site.js changes the prices on these two first
  document.querySelectorAll(".toggle button").forEach((b) => b.addEventListener("click", draw));

  // back from signing in, or sent here by Echo: go on with that plan. The address loses it first, so a reload or the way back doesn't do it again
  const want = wanted(location.search);
  if (want) {
    history.replaceState(null, "", location.pathname);
    document.querySelector(`.toggle button[data-int="${want.interval}"]`).click();
    document.getElementById("plans").scrollIntoView({ block: "center" });
    ready.then(() => {
      const c = cards.some((x) => Number(x.dataset.gb) === want.gb) ? choice(me, want.gb, coin) : {};
      // signed out still (sign-in left halfway): nothing happens by itself. Somebody who pays already sees their plan marked
      if (known && ["card", "coin"].includes(c.go)) buy(want.gb, want.interval);
    });
  }
}
if (typeof document !== "undefined") start();
