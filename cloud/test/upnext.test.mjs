// When a clip ends on its page (site/upnext.js): the next one waits 5 seconds and plays, but not for a clip that was opened from
// somebody's profile. The script runs here on a page of a few made-up parts.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const JS = readFileSync(new URL("../site/upnext.js", import.meta.url), "utf8"), SITE = "https://echoclip.link";

function el(tag) {
  const n = { tag, on: {}, kids: [], style: {}, dataset: {}, className: "", append(...k) { n.kids.push(...k); }, remove() {}, setAttribute() {}, getAttribute: () => null, play: async () => {},
    addEventListener(k, f) { (n.on[k] ||= []).push(f); }, removeEventListener() {}, fire(k, e = {}) { for (const f of n.on[k] || []) f(e); },
    querySelector: (q) => n.kids.flatMap((k) => [k, ...k.kids]).find((k) => `.${k.className}` === q) || null };
  n.classList = { add: (c) => { n.className += ` ${c}`; }, contains: (c) => n.className.split(" ").includes(c) };
  return n;
}
/** the page of the clip at `path`, opened from `ref`; `kept` is what the tab remembers, `history` what belongs to this place in it */
function page(path, ref, kept, history = { state: null }) {
  history.replaceState = (x) => { history.state = x; };
  const v = Object.assign(el("video"), { currentSrc: `${SITE}/s/a.mp4` }), box = el("div"), doc = el("document"), next = Object.assign(el("a"), { href: `${SITE}/s/next` });
  next.closest = () => next;
  Object.assign(doc, { referrer: ref, hidden: false, createElement: el, querySelector: (q) => (q === ".player" ? box : v), querySelectorAll: () => [next] });
  const loc = { origin: SITE, pathname: path, href: SITE + path };
  vm.runInNewContext(JS, { document: doc, location: loc, URL, history, navigator: {}, sessionStorage: { getItem: (k) => kept.get(k) ?? null, setItem: (k, x) => kept.set(k, String(x)), removeItem: (k) => kept.delete(k) } });
  v.fire("ended");
  const card = box.kids[0].querySelector(".upn__c").kids[0];
  return { held: box.kids[0].classList.contains("held"), card, click: () => doc.fire("click", { target: next }), full: () => card.kids.at(-1).fire("animationend"), loc, history };
}

test("from a list of Community, or a link somebody sent, the next clip plays by itself", () => {
  for (const ref of [`${SITE}/clips`, `${SITE}/da/clips?list=top`, "", "https://www.google.com/", "https://example.com/u/nova"]) {
    const p = page("/s/a", ref, new Map());
    assert.equal(p.held, false, ref);
    p.full();
    assert.equal(p.loc.href, `${SITE}/s/next`, ref);
  }
});

test("from somebody's profile it waits for a click, and so do the clips picked after it", () => {
  for (const ref of [`${SITE}/u/nova`, `${SITE}/da/u/nova`, `${SITE}/u/nova?p=2`]) {
    const kept = new Map(), p = page("/s/a", ref, kept);
    assert.equal(p.held, true, ref);
    assert.equal(p.card.href, `${SITE}/s/next`, "the card is there to click");
    p.full();
    assert.equal(p.loc.href, `${SITE}/s/a`, "nothing starts by itself");
    p.click();
    const second = page("/s/next", "", kept);
    assert.equal(second.held, true, "a clip's page says nothing about where it leads from");
    assert.equal(page("/s/next", "", kept, second.history).held, true, "the back button, or loaded again");
    assert.equal(page("/s/next", "", kept).held, false, "the same clip later, from the side of another one");
    p.click();
    assert.equal(page("/s/other", "", kept).held, false, "another clip, opened some other way");
    p.click();
    assert.equal(page("/s/next", `${SITE}/clips`, kept).held, false, "the same clip from a list");
  }
});
