// The pages the server puts together itself (Community and a clip) in the visitor's language. Their texts are
// written in English everywhere, in the server and in the scripts; this swaps each one the moment it's on the page, before it
// is drawn, so menus, comments and error messages are covered too. What people wrote (titles, names, comments) sits in
// elements with data-raw and is never touched. A text that isn't in the table stays English.
// The language: the one picked with the language button, else the browser's. The table is /i18n/live/<code>.js, made by
// cloud/i18n/live.py; it calls echoSay({English: translation}).
//   "# views"      # = a number; "#2" = the second one, when a language wants another order
//   "More from *"  * = a name or a title that stays as it is
(() => {
  const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  /// "3 Nov 2026", "3 November 2026", "November 2026" in the language, or null
  const date = (s, lang) => {
    const x = /^(?:(\d{1,2}) )?([A-Z][a-z]{2})[a-z]*(?: (\d{4}))?$/.exec(s), m = x ? MONTHS.indexOf(x[2]) : -1;
    if (m < 0 || !(x[1] || x[3]) || !/^(?:\d+ )?(?:[A-Z][a-z]{2}|Sept|January|February|March|April|June|July|August|September|October|November|December)(?: \d+)?$/.test(s)) return null;
    return new Date(Number(x[3] || 2024), m, Number(x[1] || 1)).toLocaleDateString(lang, { ...(x[1] ? { day: "numeric" } : {}), month: x[1] ? "short" : "long", ...(x[3] ? { year: "numeric" } : {}) });
  };
  /// the table as a function: an English text in, the translation out; a text it doesn't know comes back as it was
  const words = window.echoWords = (table, lang) => {
    // the most exact sentence first: "More from *" before "More *"
    const stars = Object.keys(table).filter((k) => k.includes("*")).sort((a, b) => b.length - a.length)
      .map((k) => [new RegExp("^" + k.replace(/[.+?^${}()|[\]\\]/g, "\\$&").replace("*", "([^]+)") + "$"), table[k]]);
    const known = (s) => table[s] || (table[s + "."] ? table[s + "."].replace(/[.。]$/, "") : "");
    const one = (s) => {
      const t = known(s) || date(s, lang);
      if (t) return t;
      const n = [], k = s.replace(/\d(?:[\d.,]*\d)?[kM]?/g, (x) => { n.push(x); return "#"; });
      if (n.length && known(k)) { let i = 0; return known(k).replace(/#(\d)?/g, (_, d) => n[d ? d - 1 : i++] ?? ""); }
      for (const [re, to] of stars) { const hit = re.exec(s); if (hit) return to.replace("*", () => date(hit[1], lang) || hit[1]); }
      return s;
    };
    return (text) => {
      const t = text.trim();
      if (!/[A-Za-z]/.test(t)) return text;
      const out = known(t) || t.split(/((?:^|\s+)·(?:\s+|$))/).map((x) => (/[A-Za-z]/.test(x) ? one(x) : x)).join("");
      return out === t ? text : text.replace(t, () => out);
    };
  };

  const CODES = ["pt", "de", "es", "fr", "tr", "ja", "da", "fo", "pl", "cs", "it", "lt", "lv", "nl", "no", "ro", "ru", "sv", "uk", "vi"];
  const root = document.documentElement, KEY = "echo-lang";
  let code = "";
  try { code = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  if (code !== "en" && !CODES.includes(code)) {
    code = "en";
    for (const l of navigator.languages || []) {
      const c = l.toLowerCase().split("-")[0], k = c === "nb" || c === "nn" ? "no" : c;
      if (k === "en" || CODES.includes(k)) { code = k; break; }
    }
  }

  // the language button: stays on this page instead of going to that language's front page
  document.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest(".langpop a[lang]");
    if (!a || e.ctrlKey || e.metaKey || e.shiftKey) return;
    try { localStorage.setItem(KEY, a.lang); } catch { return; }
    e.preventDefault(); location.reload();
  });
  if (code === "en") return;
  // links to the pages that exist in every language lead to this one's (21 Dec 2026; site.js does the same on the
  // site's own pages)
  addEventListener("DOMContentLoaded", () => {
    for (const a of document.querySelectorAll("a[href^='/']")) {
      if (a.closest(".langpop")) continue;
      const u = new URL(a.href), p = u.pathname.replace(/^\/+|\/+$/g, "").replace(/\.html$/, "");
      if (["", "download", "pricing", "vs-medal", "clip-games-on-linux"].includes(p)) a.setAttribute("href", `/${code}/${p}${u.search}${u.hash}`);
    }
  });

  const SKIP = "script,style,svg,textarea,[data-raw]", ATTRS = ["placeholder", "title", "aria-label", "data-tip"];
  window.echoSay = (table) => {
    window.ECHO_T = table;
    const say = words(table, code);
    const wrote = new WeakMap();   // a text is done once: a translation could be another text's English
    const word = (n) => {
      if (wrote.get(n) === n.data || !n.parentElement || n.parentElement.closest(SKIP)) return;
      const to = say(n.data);
      wrote.set(n, to);
      if (to !== n.data) n.data = to;
    };
    const attr = (e, a) => {
      const v = e.getAttribute(a), done = wrote.get(e) || {};
      if (!v || done[a] === v || e.closest("[data-raw]")) return;
      const to = say(v);
      wrote.set(e, { ...done, [a]: to });
      if (to !== v) e.setAttribute(a, to);
    };
    const all = (top) => {
      if (top.nodeType === 3) return word(top);
      if (top.nodeType !== 1) return;
      const w = document.createTreeWalker(top, 5);
      for (let n = top; n; n = w.nextNode()) { if (n.nodeType === 3) word(n); else for (const a of ATTRS) if (n.hasAttribute(a)) attr(n, a); }
    };
    window.echoSayNow = all;   // for a button that measures its new word (followfx.js): before the observer gets to it
    root.lang = code;
    new MutationObserver((list) => {
      for (const c of list) {
        if (c.type === "childList") c.addedNodes.forEach(all);
        else if (c.type === "attributes") attr(c.target, c.attributeName);
        else word(c.target);
      }
    }).observe(document, { childList: true, characterData: true, subtree: true, attributes: true, attributeFilter: ATTRS });
    all(root);
    document.addEventListener("DOMContentLoaded", () => {
      const b = document.querySelector(".langbtn"), own = document.querySelector(`.langpop a[lang="${code}"]`);
      if (b && own) { b.querySelector("span").textContent = code.toUpperCase(); b.title = own.textContent.trim(); b.setAttribute("aria-label", own.textContent.trim()); }
      document.querySelectorAll(".langpop a[lang]").forEach((a) => { if (a.lang === code) a.setAttribute("aria-current", "true"); else a.removeAttribute("aria-current"); });
    });
  };
  // written into the page on purpose: the browser waits for the table, so nothing shows in English first
  document.write(`<script src="/i18n/live/${code}.js"></` + "script>");
})();
