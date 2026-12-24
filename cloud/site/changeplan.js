// /change-plan?to=500-quarter: from the plan somebody pays for to another one. Left what changes, right what Polar takes for it today and the
// button that does it. Every amount comes from Polar through the server (src/planswitch.js); this page only writes it down. The plan cards of /pricing lead here.
// The texts are in English and looked up in say.js's table (i18n/strings/live-<code>.json).

import { choice, wanted } from "./buyplan.js";
import { EACH, moneyIn } from "./planprice.js";
import { BADGE_SAYS, CLOUD, HOURS, PERKS } from "./perks.js";

/// What the page says about ask. T = translate, money({ price, currency }), day(seconds), size(gb) -> texts.
/// The next bill is the new price, with what goes on it or comes off it. Returns { title, from, to: { size, price }, facts: [[name, text]], bill: [[name, amount]], today, note, over: [text, text] | null, go }
export function words(ask, T, money, day, size) {
  const put = (s, o) => Object.entries(o).reduce((t, [k, v]) => t.replace(`{${k}}`, () => v), T(s)), sum = (cents) => money({ price: cents / 100, currency: ask.currency });
  const plan = (p) => ({ size: size(p.gb), price: put(EACH[p.interval], { price: sum(p.price) }) }), to = plan(ask.to), from = plan(ask.from), same = ask.from.gb === ask.to.gb;
  const pays = ask.when === "now" ? ask.amount : 0, s = ask.sums, used = `${Math.ceil(ask.used / 1e9)} GB`, title = same ? T("Change how you pay") : put("Switch to {size}", { size: to.size });
  const bill = s ? [[put("New plan until {date}", { date: day(ask.next) }), sum(s.add)], [T("What's left of your plan now"), "−" + sum(s.off)], ...(s.tax ? [[T("Tax"), sum(s.tax)]] : []), ...(s.credit ? [[T("Credit you have"), "−" + sum(s.credit)]] : [])] : [];
  const next = ask.extra ? ask.price : Math.max(0, ask.price + (ask.when === "bill" ? ask.amount : 0) - ask.left), tax = ask.extra ? "plus tax" : ask.extra === null ? "plus tax where it applies" : "";
  let note = "";
  if (ask.when === "later") note = put("Your plan changes on {date}. Until then it stays as it is.", { date: day(ask.next) });
  else if (ask.left) note = put("{price} of your plan is left. It pays for your next bills.", { price: sum(ask.left) });
  else if (ask.when === "bill" && ask.amount) note = put("{price} goes on your next bill.", { price: sum(ask.amount) });
  else if (!s) note = T("What's left of your plan is already taken off.");
  return {
    title, from, to, bill, today: sum(pays), note,
    facts: [
      [T("Space in Echo Cloud"), same ? to.size : `${from.size} → ${to.size}`],
      ...(ask.over || !ask.used ? [] : [[T("Your clips"), put("{used}, all of it fits", { used })]]),
      [T("Extras for links and your profile"), T("Stay as they are")],
      [T("Next bill"), put("{price} on {date}", { price: sum(next), date: day(ask.next) }) + (tax ? " " + T(tax) : "")],
    ],
    over: ask.over ? [put("Your clips take {used}, more than {size}.", { used, size: to.size }), T("You can't add new clips until there's room. After 30 days we delete the oldest ones from Echo Cloud until the rest fits, and we email you before that. Clips on your PC stay.")] : null,
    go: pays ? put("Pay {price} and switch", { price: sum(pays) }) : title,
  };
}

const BUSY = "That didn't work. Try again in a moment.", KEY = "echo_site_token";

function start(root) {
  const lang = window.ECHO_T ? document.documentElement.lang : "en", T = (s) => (window.ECHO_T && window.ECHO_T[s]) || s, prices = lang === "en" ? "/pricing" : `/${lang}/pricing`;
  const size = (gb) => (gb >= 1000 ? `${gb / 1000} TB` : `${gb} GB`), day = (t) => new Date(t * 1000).toLocaleDateString(lang === "en" ? "en-GB" : lang, { day: "numeric", month: "long", year: "numeric" });
  const el = (tag, cls, ...kids) => { const e = document.createElement(tag); if (cls) e.className = cls; e.append(...kids); return e; };
  const link = (text, href, cls) => Object.assign(el("a", cls, text), { href }), icon = (d) => { const s = el("span"); s.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`; return s.firstChild; };
  const back = () => { const a = link("", prices, "cp-back"); a.append(icon("M19 12H5M11 6l-6 6 6 6"), T("All plans")); return a; };
  const list = (cls, rows) => el("dl", cls, ...rows.map(([k, v]) => el("div", "", el("dt", "", k), el("dd", "", v))));

  let token = "";
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  const ask = async (method, path, b) => {
    const r = await fetch(path, { method, headers: { accept: "application/json", "content-type": "application/json", authorization: "Bearer " + token }, body: b && JSON.stringify(b) }), x = await r.json().catch(() => null);
    if (!r.ok || !x) throw Object.assign(new Error((x && x.error) || BUSY), { status: r.ok ? 0 : r.status });
    return x;
  };
  const to = wanted("?buy=" + (new URLSearchParams(location.search).get("to") || ""));

  /// an end of the page: a heading, a line, one or two links
  const end = (title, line, ...links) => {
    const h = el("h1", "", title); h.tabIndex = -1;
    root.replaceChildren(back(), h, el("div", "cp-end", el("p", "", line), el("div", "st-row", ...links))); h.focus({ preventScroll: true }); scrollTo(0, 0);
  };
  const account = () => link(T("See your account"), "/settings", "btn btn--primary");
  const done = (r, paid) => (r.next ? end(T("That's set"), T("Your plan changes on {date}. Until then it stays as it is.").replace("{date}", day(r.next)), account())
    : have(r, paid));

  /// it worked: a thank you, their badges next to their own card, and everything the plan has, each with the way to where it's set up
  function have(r, paid) {
    const h = el("h1", "", T("Thank you for supporting Echo")), badges = r.badges || []; h.tabIndex = -1;
    const medal = (b, i) => {
      const m = el("span", "m", b.pic ? Object.assign(new Image(), { src: b.pic, alt: "" }) : icon(b.icon)), s = el("span", b.look, m); s.style.setProperty("--b", b.color);
      const box = el("li", "", s, el("span", "", el("b", "", b.name), el("span", "", T(BADGE_SAYS[b.id] || b.about)))); box.style.setProperty("--i", i); return box;
    };
    const row = ([d, name, text, href, how]) => el("li", "", icon(d), el("div", "", el("h4", "", href ? link(T(name), href) : T(name)), el("p", "", T(text) + (how ? " " + T(how) : ""))));
    const own = link(T("Make your profile"), "/customize", "btn btn--primary"), hi = el("div", "cp-hi", el("div", "", h,
      el("p", "lead", [T("Your plan is now {size}.").replace("{size}", size(r.gb)), T("Echo shows it within a minute."), ...(paid ? [T("The receipt comes by email.")] : [])].join(" ")),
      ...(badges.length ? [el("ul", "cp-badges", ...badges.map(medal))] : []), el("div", "st-row cp-go", own, link(T("See your account"), "/settings", "btn btn--secondary"))));
    // the badges stand above already
    root.replaceChildren(back(), hi, el("h2", "cp-h", T("Included in your plan")), el("ul", "pk cp-pk", ...[...(HOURS[r.gb] ? [[CLOUD, "Space in Echo Cloud", HOURS[r.gb], ""]] : []), ...PERKS.filter((p) => p[1] !== "The Echo Premium badge" || !badges.length)].map(row)));
    h.focus({ preventScroll: true }); scrollTo(0, 0);
    // their page as others see it; without one the button makes it
    ask("GET", "/profile/me").then(async ({ profile }) => {
      if (!profile || !profile.handle) return;
      own.textContent = T("Customise your page");
      const card = window.echoCard && await window.echoCard(profile.handle); if (card) hi.append(card);
    }).catch(() => { /* the page is whole without it */ });
  }

  function show(p, first, note) {
    const a = first.ask, w = words(a, T, moneyIn(lang), day, size), err = el("p", "cp-e", note || ""), go = el("button", "btn btn--primary", w.go), know = el("input");
    know.type = "checkbox"; go.type = "button"; err.setAttribute("role", "alert"); err.hidden = !note;
    const plan = (cls, name, x) => el("div", cls, el("span", "", T(name)), el("b", "", x.size), el("small", "", x.price));
    const over = w.over && el("div", "cp-w", el("b", "", w.over[0]), el("p", "", w.over[1]));
    const left = el("div", "", el("div", "cp-two", plan("", "Your plan", w.from), icon("M5 12h14M13 6l6 6-6 6"), plan("to", "New plan", w.to)), list("cp-f", w.facts), ...(over ? [over] : []));
    const card = el("p", "cp-s", T("Paid the same way as your plan now."), " ", link(T("Change your card or cancel"), first.url));
    const pay = el("div", "cp-pay", el("h2", "", T("What it costs")), ...(w.bill.length ? [list("", w.bill)] : []), el("p", "cp-t", el("span", "", T("To pay today")), el("b", "", w.today)), ...(w.note ? [el("p", "cp-s", w.note)] : []),
      ...(over ? [el("label", "cp-k", know, el("span", "", T("I know that clips that don't fit get deleted.")))] : []), err, go, card);
    if (over) { go.disabled = true; know.onchange = () => { go.disabled = !know.checked; }; }
    root.replaceChildren(back(), el("h1", "", w.title), el("div", "cp", left, pay));
    if (note) { pay.scrollIntoView({ block: "nearest" }); go.focus(); }

    go.onclick = async () => {
      const leaving = (e) => e.preventDefault();   // closing the page now would leave them not knowing
      go.disabled = know.disabled = true; go.textContent = T("Switching…"); err.hidden = true; addEventListener("beforeunload", leaving);
      let r, e = null;
      try { r = await ask("POST", "/plan/switch", { product_id: p.id, ok: { when: a.when, amount: a.amount, price: a.price } }); } catch (x) { e = x; }
      removeEventListener("beforeunload", leaving);
      if (r && r.done) return done(r, a.when === "now" && a.amount > 0);
      if (r && r.ask) return show(p, r, T("The price has just changed. Look at it again before you switch."));
      if (r && r.refused) return end(T("Your payment didn't go through"), T("Your plan is the same as before."), link(T("Change your card"), r.url, "btn btn--primary"));
      if (r && r.url) { location.href = r.url; return undefined; }
      // no clear answer: they must not simply press again
      if (!e || !e.status || e.status >= 500) return end(T("We couldn't see if it worked"), T("Look at your account in a few minutes before you try again."), account());
      go.disabled = know.disabled = false; go.textContent = w.go; err.textContent = T(e.message); err.hidden = false;
      return undefined;
    };
  }

  const wait = el("p", "lead", T("One moment.")); wait.setAttribute("role", "status");
  root.replaceChildren(back(), el("h1", "", to ? T("Switch to {size}").replace("{size}", size(to.gb)) : T("Change how you pay")), el("div", "cp-end", wait));
  (async () => {
    if (!to) return location.replace(prices);
    const signIn = () => location.replace(`/signin?next=${encodeURIComponent(`/change-plan?to=${to.gb}-${to.interval}`)}`);
    if (!token) return signIn();
    try {
      const [me, { plans }] = await Promise.all([ask("GET", "/me"), ask("GET", "/plans")]), p = (plans || []).find((x) => x.gb === to.gb && x.interval === to.interval);
      // who doesn't pay yet buys on the plans' page, and their own plan has nothing to change
      if (!p || choice(me, to.gb, to.interval).go !== "switch") return location.replace(prices);
      const r = await ask("POST", "/plan/switch", { product_id: p.id });
      if (r.ask) return show(p, r);
      if (r.done) return done(r);
      if (r.url) return location.replace(r.url);
      throw new Error(BUSY);
    } catch (e) {
      if (e.status === 401) { try { localStorage.removeItem(KEY); } catch { /* fine */ } return signIn(); }
      return end(T("We couldn't get the price"), T(e.message || BUSY), link(T("Try again"), location.href, "btn btn--primary"));
    }
  })();
}
if (typeof document !== "undefined") { const root = document.getElementById("cp"); if (root) start(root); }
