// What visitors look at on the Echo Premium page (3 Dec 2026), so I can see which plans and extras catch people's eye and
// what to put more of there. A part counts once per visit when the mouse rests on it for a moment, when it's tapped, or (a
// whole section) when it's scrolled into view. Only totals per day, like the page views: no cookies, nothing stored in the
// browser, nothing about the visitor. site/pricelook.js sends one list per visit, when the page is left.
// 23 Dec 2026: also where a visit came from, how long it stayed, and the steps from "Get" to the payment page. Every part is counted a
// second time with "b-" in front for visits that pressed "Get": what they looked at more than others is what sells it.
// Changing a plan happens on its own page: planswitch.js counts its steps on the server (COUNTED there), a page can't send them.

/// every part that can be counted, with the name the admin page shows. "view" = visits that sent a list (the 100 %).
export const LOOKS = {
  view: "Visits (all languages)",
  "sec-extras": "Scrolled to: What every paid plan adds",
  "sec-compare": "Scrolled to: Echo Cloud or your own cloud",
  "plan-free": "Plan: 5 GB free",
  "plan-50": "Plan: 50 GB",
  "plan-250": "Plan: 250 GB",
  "plan-500": "Plan: 500 GB",
  "plan-1000": "Plan: 1 TB",
  room: "Pressed: Need more space? (1 TB)",
  monthly: "Pressed Monthly",
  quarter: "Pressed 3 months",
  yearly: "Pressed Yearly",
  "own-cloud": "Line: back up to your own cloud for free",
  how: "Line: payment, tax, cancelling",
  early: "Line: the Early Premium badge",
  "x-pic-page": "Extra: the picture of a profile",
  "x-pic-links": "Extra: the picture of a link's settings",
  "x-name": "Extra: a name for your link",
  "x-private": "Extra: private links",
  "x-numbers": "Extra: numbers for every clip",
  "x-1440": "Extra: links in 1440p",
  "x-look": "Extra: a page that looks like you",
  "x-page": "Extra: more on your page",
  "x-button": "Extra: a button in Discord",
  "x-badge": "Extra: the badge",
  "x-frame": "Extra: frames and glow",
  "x-song": "Extra: your own song",
  "x-role": "Extra: a role on Discord",
  cmp: "Table: Echo Cloud or your own cloud",
  "q-need": "Do I need Echo Cloud?",
  "sec-tip": "Scrolled to: Support Echo with a tip",
  tip: "Pressed: Give a tip (PayPal)",
  "tip-top": "Pressed: Give a tip (card by the heading)",
  "any-plan": "Looked at a paid plan",
  "get-50": "Pressed Get: 50 GB",
  "get-250": "Pressed Get: 250 GB",
  "get-500": "Pressed Get: 500 GB",
  "get-1000": "Pressed Get: 1 TB",
  "get-month": "Pressed Get: monthly",
  "get-quarter": "Pressed Get: every 3 months",
  "get-year": "Pressed Get: yearly",
  "buy-signin": "Asked to sign in",
  "buy-on": "Signed in, on to the payment",
  "buy-pay": "Payment page opened",
  "buy-back": "Came back from the payment page",
  "sw-press": "Pressed Switch, with a plan already",
  "t-10": "10 seconds or more",
  "t-30": "30 seconds or more",
  "t-120": "2 minutes or more",
  "from-home": "The front page",
  "from-compare": "Echo vs Medal and other comparisons",
  "from-download": "The download page",
  "from-page": "Another page of the site",
  "from-link": "A share link or an album",
  "from-community": "Community or a profile",
  "from-links": "My links (a name, a password, numbers)",
  "from-customize": "Customize (glow, frames, effects)",
  "from-settings": "The account page",
  "from-change": "Back from changing the plan",
  "from-echo": "Echo's own window",
  "from-buy": "Sent on to buy a plan (Echo, or back from signing in)",
  "from-web": "Another website",
  "from-direct": "Typed, saved or unknown",
};
/// counted on the server, never taken from a page: the first payment of a plan
export const PAID = "look:buy-paid";
export const LOOK_PAGES = new Set(["/pricing"]);

/// the parts in a sent list that are real, each once
export function lookKeys(b) {
  if (!b || !LOOK_PAGES.has(b.p) || !Array.isArray(b.k)) return [];
  return [...new Set(b.k.slice(0, 120).map(String))].filter((k) => Object.hasOwn(LOOKS, k.replace(/^b-/, "")));
}
