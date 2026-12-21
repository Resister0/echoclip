// The account answer reaches a page script that starts after it came: a refresh of a profile you follow says "Following".
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

function page(file) {
  const els = {};
  const el = (id) => els[id] ||= { id, dataset: { h: "kaya" }, attrs: {}, classList: { add() {}, remove() {}, toggle() {} }, textContent: "Follow", innerHTML: "",
    hidden: true, style: {}, setAttribute(k, v) { this.attrs[k] = v; }, getAttribute(k) { return this.attrs[k]; }, addEventListener() {}, replaceWith() {}, querySelector: () => null };
  const heard = [];
  const document = { getElementById: (id) => (id === "fbtn" || id === "fo" ? el(id) : null), querySelector: (s) => (s === ".player[data-id]" ? { dataset: { id: "c1" } } : null),
    querySelectorAll: () => [], addEventListener: (k, f) => heard.push(k), createElement: () => el("x"), head: { append() {} }, body: { append() {} } };
  const ctx = vm.createContext({ echoAccount: { me: { handle: "me2", follows: true }, api: async () => ({ ok: true, x: { follows: true } }) }, document, localStorage: { getItem: () => "tok" }, sessionStorage: { getItem: () => null, setItem() {} }, location: { pathname: "/u/kaya", hash: "" },
    matchMedia: () => ({ matches: true }), fetch: async () => ({ ok: true, json: async () => ({}) }), setTimeout, clearTimeout, console, navigator: {}, CustomEvent: class {} });
  ctx.window = ctx;   // in a browser the page's global is window
  ctx.queueMicrotask = queueMicrotask;
  vm.runInContext(readFileSync(new URL(`../site/${file}`, import.meta.url), "utf8"), ctx);
  return { el, heard };
}

test("a profile you follow says Following when the account answered before profile.js ran", async () => {
  const { el } = page("profile.js");
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(el("fbtn").attrs["aria-pressed"], "true");
});

test("account.js keeps its answer, and no page script listens only for the event", () => {
  assert.match(readFileSync(new URL("../site/account.js", import.meta.url), "utf8"), /window\.echoAccount = \{ me: m, api \};\s*document\.dispatchEvent/);
  for (const f of ["profile.js", "clip.js"]) {
    const t = readFileSync(new URL(`../site/${f}`, import.meta.url), "utf8");
    assert.equal(/document\.addEventListener\("echo-account", \(e\)/.test(t), false, f);
  }
});
