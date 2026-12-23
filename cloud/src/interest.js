// What visitors look at on the Echo Premium page (3 Dec 2026), so I can see which plans and extras catch people's eye and
// what to put more of there. A part counts once per visit when the mouse rests on it for a moment, when it's tapped, or (a
// whole section) when it's scrolled into view. Only totals per day, like the page views: no cookies, nothing stored in the
// browser, nothing about the visitor. site.js sends one list per visit, when the page is left.

/// every part that can be counted, with the name the admin page shows. "view" = visits that sent a list (the 100 %).
export const LOOKS = {
  view: "Visits (all languages)",
  "sec-extras": "Scrolled to: What every paid plan adds",
  "sec-compare": "Scrolled to: Echo Cloud or your own cloud",
  "plan-free": "Plan: 5 GB free",
  "plan-250": "Plan: 250 GB",
  "plan-500": "Plan: 500 GB",
  "plan-1000": "Plan: 1 TB",
  yearly: "Pressed Yearly",
  "own-cloud": "Line: back up to your own cloud for free",
  how: "Line: how to upgrade",
  "x-name": "Extra: a name for your link",
  "x-private": "Extra: private links",
  "x-numbers": "Extra: numbers for every clip",
  "x-1440": "Extra: links in 1440p",
  "x-look": "Extra: a page that looks like you",
  "x-page": "Extra: more on your page",
  "x-frame": "Extra: frames and glow",
  "x-song": "Extra: your own song",
  "x-role": "Extra: a role on Discord",
  cmp: "Table: Echo Cloud or your own cloud",
  "q-need": "Do I need Echo Cloud?",
  "sec-tip": "Scrolled to: Support Echo with a tip",
  tip: "Pressed: Give a tip (PayPal)",
  "tip-top": "Pressed: Give a tip (card by the heading)",
};
export const LOOK_PAGES = new Set(["/pricing"]);

/// the parts in a sent list that are real, each once
export function lookKeys(b) {
  if (!b || !LOOK_PAGES.has(b.p) || !Array.isArray(b.k)) return [];
  return [...new Set(b.k.slice(0, 60).map(String))].filter((k) => Object.hasOwn(LOOKS, k));
}
