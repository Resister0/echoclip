// The prices on the plan cards of /pricing and the switch above them: which one a card shows, and how it's written.
// buyplan.js starts this and buys what a card shows. The page's HTML already has the state with the 3-month plans, prices included,
// so nothing moves when the server's list (/plans) comes. Only while there is no such plan for sale the page goes back
// to the look it had before them: no "3 months", no 50 GB, 1 TB in the row, opened on Monthly.

export const MONTHS = { month: 1, quarter: 3, year: 12 };
export const EACH = { month: "{price} a month", quarter: "{price} every 3 months", year: "{price} a year" };

/// The server's list -> { 250: { month: { price, currency }, ... }, ... }
export function byCard(plans) {
  const out = {};
  for (const p of plans || []) if (Object.hasOwn(MONTHS, p.interval)) (out[p.gb] = out[p.gb] || {})[p.interval] = { price: p.price, currency: p.currency };
  return out;
}

/// "€13.95" in the page -> { price: 13.95, currency: "eur" }, the prices until the server's come
export const written = (t) => ({ price: Number(String(t).replace(/[^\d.]/g, "")), currency: "eur" });

/// prices the way the page's language writes them: moneyIn("de")({ price: 13.95, currency: "eur" })
export const moneyIn = (lang) => (p) => new Intl.NumberFormat(lang === "en" ? "en-IE" : lang, { style: "currency", currency: String(p.currency || "eur").toUpperCase(), minimumFractionDigits: p.price % 1 ? 2 : 0 }).format(p.price);

/// what a card shows of its prices ({ month, quarter, year }): the picked one, or the one it has (50 GB is only sold every 3 months)
export const shows = (prices, picked) => (prices[picked] ? picked : Object.keys(MONTHS).find((k) => prices[k]) || "");

/// a plan bought before this moment still gives the Early Premium badge (EARLY_SUPPORT in src/badges.js, a test compares them)
export const EARLY_UNTIL = Date.UTC(2027, 6, 1);

/// true = there are plans paid every 3 months
export const hasQuarter = (all) => Object.values(all).some((p) => p.quarter);

/// A card's price as { big, words: [before, after], small }: "€13.95", ["", "every 3 months"], "€4.65 a month". A price for one
/// month has no small line. T = translate, money = ({ price, currency }) -> text
export function priceText(prices, every, T, money) {
  const p = prices[every], per = Math.round(p.price / MONTHS[every] * 100) / 100;
  const [before, after = ""] = T(EACH[every]).split("{price}").map((x) => x.trim());
  return { big: money(p), words: [before, after], small: every === "month" ? "" : T(EACH.month).replace("{price}", money({ ...p, price: per })) };
}

/// Draws the cards and wires the switch. Returns { pick(interval), picked() = somebody used the switch,
/// more() = opens 1 TB, ready = the server's prices are in (or didn't come), changed = called after each drawing }.
/// Each card's data-every says which interval it shows, for its button.
export function priceCards(T, lang) {
  const all = document.getElementById("plans"), cards = [...all.querySelectorAll(".plan[data-gb]")], tabs = [...document.querySelectorAll(".toggle button")];
  const room = all.querySelector(".ec-room"), big = document.getElementById("plan-1000");
  const early = document.getElementById("early-line");
  if (early) early.hidden = Date.now() >= EARLY_UNTIL;
  const money = moneyIn(lang);
  const el = (tag, text) => Object.assign(document.createElement(tag), { textContent: text });
  const prices = new Map(cards.map((c) => { const d = c.querySelector(".price").dataset; return [c, Object.fromEntries(Object.keys(MONTHS).filter((k) => d[k]).map((k) => [k, written(d[k])]))]; }));
  let picked = "quarter", before = false;   // before = no 3-month plans for sale

  let byHand = false;
  const api = { changed: () => {} };
  const draw = () => {
    tabs.forEach((b) => { const on = b.dataset.int === picked; b.classList.toggle("on", on); b.setAttribute("aria-pressed", String(on)); });
    for (const [card, p] of prices) {
      const every = shows(p, picked), box = card.querySelector(".price");
      card.dataset.every = every;
      if (!every) continue;
      const t = priceText(p, every, T, money);
      if (before) { box.replaceChildren(t.big + " ", el("small", `/ ${T(every)}`)); continue; }
      const [a, b] = t.words;
      // the small line is always there, so the cards keep their height when the switch is pressed
      box.replaceChildren(...(a ? [el("small", a), " "] : []), t.big, ...(b ? [" ", el("small", b)] : []), Object.assign(el("span", t.small || "\u00a0"), { className: "per" }));
    }
    api.changed();
  };
  const open = (on) => { big.hidden = !on; room.setAttribute("aria-expanded", String(on)); };
  const pick = (interval) => { if (interval !== "quarter" || !before) picked = interval; draw(); };
  tabs.forEach((b) => b.addEventListener("click", () => { byHand = true; pick(b.dataset.int); }));
  room.addEventListener("click", () => open(big.hidden));

  const ready = fetch("/plans").then((r) => (r.ok ? r.json() : null)).then((j) => {
    if (!j || !j.plans || !j.plans.length) return;
    const now = byCard(j.plans);
    for (const card of cards) {
      const p = now[card.dataset.gb];
      if (p) prices.set(card, p);
    }
    if (!hasQuarter(now)) {
      before = true;
      if (picked === "quarter") picked = "month";
      all.classList.add("before");
      for (const x of [room, ...tabs.filter((b) => b.dataset.int === "quarter")]) x.hidden = true;
      big.hidden = false;
      for (const [card, p] of prices) { delete p.quarter; card.hidden = !shows(p, picked); }
    }
    draw();
  }).catch(() => { /* the page's own prices stay */ });
  draw();
  return Object.assign(api, { pick, picked: () => byHand, more: () => { if (big.hidden) open(true); }, ready });
}
