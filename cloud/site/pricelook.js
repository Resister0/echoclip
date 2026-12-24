// What people do on the Echo Premium page (23 Dec 2026): which parts they look at, how long they stay, where they came from, and how far
// somebody who presses "Get" comes. site.js loads this on pages with [data-look] parts. One list per visit goes out when the page is
// left, and the server only adds it to the day's totals (src/interest.js): no cookies, nothing stored, nothing that ties two visits
// together. buyplan.js says each step with the event "ec-look".

/// parts that only count when they're pressed: a mouse resting on "Yearly" says nothing
const PRESSED = new Set(["monthly", "quarter", "yearly", "room", "tip", "tip-top"]);
/// how many seconds somebody has to be on the page for each of the three
const STAYS = [["t-10", 10], ["t-30", 30], ["t-120", 120]];

/// Where a visit came from: one word out of the list, never the address itself. search = the page's own ?...
export function fromOf(ref, search, host) {
  const q = new URLSearchParams(search);
  if (q.get("from") === "echo") return "from-echo";   // "See plans" in Echo
  if (q.has("buy")) return "from-buy";
  let u; try { u = new URL(ref); } catch { return "from-direct"; }
  if (u.hostname.replace(/^www\./, "") !== host.replace(/^www\./, "")) return "from-web";
  const p = u.pathname.replace(/^\/[a-z]{2}(?=\/|$)/, "").replace(/\.html$/, "") || "/";
  if (p === "/auth/hand") return "from-echo";   // Echo opened it signed in (hand.js)
  if (p === "/pricing") return "from-direct";   // the same page in another language: site.js went on to the picked one, where they came from is lost
  if (p === "/change-plan") return "from-change";
  if (p === "/") return "from-home";
  if (/^\/(vs-|medal-alternatives|compare)/.test(p)) return "from-compare";
  if (/^\/[sa]\//.test(p)) return "from-link";
  if (/^\/(u\/|clips)/.test(p)) return "from-community";
  for (const x of ["download", "links", "customize", "settings"]) if (p === "/" + x || p.startsWith(`/${x}/`)) return "from-" + x;
  return "from-page";
}

/// What to send now: everything new since the last time (somebody switches tabs and comes back). Once "Get" was pressed, each part of the
/// visit is said a second time with "b-" in front, so the admin page can put the people who press next to everybody.
export function listOf(seen, done) {
  const all = [...seen];
  if (all.some((k) => /^plan-(50|250|500|1000)$|^get-/.test(k))) all.push("any-plan");
  if (all.some((k) => k.startsWith("get-"))) all.push(...all.filter((k) => /^(x|from|sec|q)-|^(cmp|own-cloud|how|early|room|monthly|quarter|yearly)$/.test(k)).map((k) => "b-" + k));
  const out = [...new Set(all)].filter((k) => !done.has(k));
  out.forEach((k) => done.add(k));
  return out;
}

/// Scrolled to a section: a third of it shows, or it fills half the screen. On a small phone the extras are so tall that a third of them never fits
export const reached = (ratio, px, screen) => ratio >= 0.35 || px >= screen / 2;

export function watch(send, search) {
  const page = location.pathname.replace(/^\/[a-z]{2}(?=\/)/, "").replace(/\.html$/, "");
  const seen = new Set(["view", fromOf(document.referrer, search, location.hostname)]), done = new Set();
  for (const el of document.querySelectorAll("[data-look]")) {
    const k = el.dataset.look;
    el.addEventListener("click", (e) => { if (e.isTrusted) seen.add(k); });   // buyplan.js presses "Yearly" by itself
    if (PRESSED.has(k)) continue;
    // the wait starts when the mouse moves over it: a part that only scrolls under a still mouse doesn't count
    let t = 0;
    el.addEventListener("pointermove", (e) => { if (e.pointerType === "mouse" && !t && !seen.has(k)) t = setTimeout(() => seen.add(k), 700); });
    el.addEventListener("pointerleave", () => { clearTimeout(t); t = 0; });
  }
  if ("IntersectionObserver" in window) {
    const io = new IntersectionObserver((es) => es.forEach((e) => { if (reached(e.intersectionRatio, e.intersectionRect.height, innerHeight)) { seen.add(e.target.dataset.seen); io.unobserve(e.target); } }), { threshold: [0.05, 0.1, 0.15, 0.2, 0.25, 0.3, 0.35] });
    document.querySelectorAll("[data-seen]").forEach((el) => io.observe(el));
    // a phone has no mouse to rest: there a part counts once it stood in the middle of the screen for a moment
    if (matchMedia("(hover: none)").matches) {
      const wait = new Map(), mid = new IntersectionObserver((es) => es.forEach((e) => {
        clearTimeout(wait.get(e.target));
        if (e.isIntersecting) wait.set(e.target, setTimeout(() => seen.add(e.target.dataset.look), 1500));
      }), { rootMargin: "-45% 0px -45% 0px" });
      document.querySelectorAll("[data-look]").forEach((el) => { if (!PRESSED.has(el.dataset.look)) mid.observe(el); });
    }
  }
  // seconds with the page in front and somebody there: a tab left open overnight doesn't count as interest
  let secs = 0, last = Date.now();
  for (const ev of ["pointermove", "pointerdown", "scroll", "keydown"]) addEventListener(ev, () => { last = Date.now(); }, { passive: true });
  const clock = setInterval(() => {
    if (document.visibilityState !== "visible" || Date.now() - last > 30000) return;
    secs++;
    for (const [k, s] of STAYS) if (secs === s) seen.add(k);
    if (secs >= 120) clearInterval(clock);
  }, 1000);
  document.addEventListener("ec-look", (e) => [].concat(e.detail).forEach((k) => seen.add(k)));
  // back from the payment page with the browser's button, without having paid
  addEventListener("pageshow", (e) => { if (e.persisted && seen.has("buy-pay")) seen.add("buy-back"); });
  const out = () => { const k = listOf(seen, done); if (k.length) send({ t: "look", p: page, k }); };
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") out(); });
  addEventListener("pagehide", out);
}
