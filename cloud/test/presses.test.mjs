// The page scripts when the server says no, answers late or doesn't answer: presses don't end the wrong way round, the
// page says what happened, and somebody signed in isn't sent to the sign-in page because one call failed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const src = (f) => readFileSync(new URL(`../site/${f}`, import.meta.url), "utf8");
const until = async (ok, what) => { for (let i = 0; i < 400; i++) { if (ok()) return; await new Promise((r) => setTimeout(r, 5)); } assert.fail(`never: ${what}`); };

/// just enough of a page: elements by id, the calls that went out, and what was said next to a button
function page({ ids = [], file, answer, store = { echo_site_token: "tok" }, path = "/s/c1", more = {}, wait = 1 }) {
  const calls = [], said = [], heard = {}, els = {};
  const make = (id) => { const kids = {}, cls = new Set(); return { id, dataset: {}, attrs: {}, style: {}, textContent: "", innerHTML: "", hidden: false, isConnected: true, on: {},
    classList: { add: (c) => cls.add(c), remove: (c) => cls.delete(c), contains: (c) => cls.has(c), toggle: (c, v = !cls.has(c)) => (v ? cls.add(c) : cls.delete(c)) },
    setAttribute(k, v) { this.attrs[k] = v; }, getAttribute(k) { return this.attrs[k]; }, addEventListener(k, f) { this.on[k] = f; }, querySelector: (s) => (kids[s] ||= make(s)), querySelectorAll: () => [], append() {}, before() {}, replaceWith() {} }; };
  for (const id of ids) { els[id] = make(id); els[id].dataset.h = "kaya"; }
  const mem = (o) => ({ getItem: (k) => o[k] ?? null, setItem: (k, v) => { o[k] = v; }, removeItem: (k) => { delete o[k]; } });
  const document = { visibilityState: "visible", readyState: "complete", documentElement: make("html"), head: make("head"), body: make("body"), title: "",
    getElementById: (id) => els[id] || null, querySelector: (s) => more[s] ? (els[s] ||= Object.assign(make(s), more[s])) : null, querySelectorAll: () => [], createElement: make,
    addEventListener: (k, f) => { (heard[k] ||= []).push(f); }, dispatchEvent: (e) => { for (const f of heard[e.type] || []) f(e); } };
  const ctx = vm.createContext({ document, localStorage: mem(store), sessionStorage: mem({}), location: { pathname: path, search: "", hash: "", href: "" }, navigator: {}, console: { log() {} }, matchMedia: () => ({ matches: false }),
    setTimeout: (f, ms) => setTimeout(f, ms > 100 ? wait : ms), clearTimeout, queueMicrotask, Date, CustomEvent: class { constructor(type, o) { this.type = type; this.detail = o.detail; } },
    echoTalk: () => ({ show() {}, setMe() {}, busy: () => false }), echoSignedOut: () => said.push("signed out"), echoTell: (_at, t) => said.push(t), echoWrite: async () => ({}),
    fetch: async (p, o = {}) => { calls.push(`${o.method || "GET"} ${p}${o.body ? " " + o.body : ""}`); const a = await answer(p, o, calls.length); if (!a) throw new Error("offline"); return { ok: a[0] < 400, status: a[0], json: async () => a[1] }; } });
  ctx.window = ctx;
  for (const f of [].concat(file)) vm.runInContext(src(f), ctx);
  return { els, calls, said, heard, ctx, store, document };
}
const TALK = { public: true, talk: true, likes: 4, liked: false, comments: [] };
const clipPage = (answer, o = {}) => page({ ids: ["cp", "li", "talk"], file: "clip.js", answer, more: { ".player[data-id]": { dataset: { id: "c1", public: "1" } } }, ...o });

test("the heart waits for its answer before it takes another press", async () => {
  let go;
  const p = clipPage((path) => (path.endsWith("/talk") ? [200, { ...TALK }] : new Promise((r) => { go = () => r([200, { likes: 5, liked: true }]); })));
  await until(() => p.els.li.attrs["aria-label"] === "Like · 4", "the likes");
  p.els.li.onclick(); p.els.li.onclick(); p.els.li.onclick();
  await until(() => go, "the like going out");
  go();
  await until(() => p.els.li.attrs["aria-label"] === "Like · 5", "the answer");
  assert.equal(p.calls.filter((c) => c.startsWith("POST")).length, 1);
  assert.equal(p.els.li.attrs["aria-pressed"], "true");
});

test("a like that was refused goes back and says why; an ended session goes to the sign-in", async () => {
  const p = clipPage((path) => (path.endsWith("/talk") ? [200, { ...TALK }] : [403, { error: "You can't do that here" }]));
  await until(() => p.els.li.attrs["aria-label"], "the likes");
  await p.els.li.onclick();
  assert.deepEqual([p.els.li.attrs["aria-label"], p.said], ["Like · 4", ["You can't do that here"]]);
  const q = clipPage((path) => (path.endsWith("/talk") ? [200, { ...TALK }] : [401, { error: "Signed out" }]));
  await until(() => q.els.li.attrs["aria-label"], "the likes");
  await q.els.li.onclick();
  assert.deepEqual(q.said, ["signed out"]);
});

test("likes and comments that didn't come are asked for once more, then the page says so and has a button", async () => {
  let broken = true;
  const p = clipPage((path) => (broken ? [500, { error: "x" }] : [200, { ...TALK }]));
  await until(() => /Couldn't load the comments/.test(p.els.talk.innerHTML), "the words");
  assert.equal(p.calls.length, 2);
  await p.els.li.onclick();
  assert.match(p.said[0], /Couldn't load the likes/);
  broken = false;
  p.els.talk.querySelector("button").onclick();
  await until(() => p.els.li.attrs["aria-label"] === "Like · 4", "the second time");
});

test("a heart pressed before the page knew I like the clip doesn't take the like back", async () => {
  let n = 0;
  const p = clipPage((path) => (path.endsWith("/talk") ? (++n < 3 ? [500, {}] : [200, { ...TALK, liked: true }]) : [200, {}]));
  await until(() => /Couldn't load/.test(p.els.talk.innerHTML), "the words");
  await p.els.li.onclick();
  assert.equal(p.els.li.attrs["aria-pressed"], "true");
  assert.equal(p.calls.filter((c) => c.startsWith("POST")).length, 0);
});

test("back on the tab after a while the likes are asked again, and a clip that isn't public anymore loses its heart", async () => {
  let now = { ...TALK, liked: true }, t = Date.now();
  const p = clipPage(() => [200, { ...now }]);
  await until(() => p.els.li.attrs["aria-label"], "the likes");
  const back = () => { for (const f of p.heard.visibilitychange) f(); };
  back();
  assert.equal(p.calls.length, 1, "not right after");
  p.ctx.Date = class extends Date { static now() { return t + 60000; } };
  now = { ...TALK, likes: 3, liked: false };
  back();
  await until(() => p.els.li.attrs["aria-label"] === "Like · 3", "the like taken back in Echo");
  t += 60000; now = { public: false, talk: true };
  back();
  await until(() => p.els.li.hidden, "the heart going");
});

// a comments list with buttons that can be pressed
function talkPage(answer) {
  const said = [], btn = {};
  const el = { innerHTML: "", querySelector: () => null, querySelectorAll: (s) => { if (s !== "[data-a]") return []; return [...el.innerHTML.matchAll(/data-a="(\w+)"/g)].map((m) => (btn[m[1]] = { dataset: { a: m[1] }, isConnected: true, closest: () => ({ dataset: { c: "7" } }) })); } };
  let menu = {}, loads = 0;
  const ctx = vm.createContext({ document: {}, location: { pathname: "/s/c1" }, setTimeout, echoTell: (_a, t) => said.push(t), echoAsk: async () => 1, echoMenu: () => ({ part: (k, p) => { menu[k] = p; }, note() {}, open() {} }) });
  ctx.window = ctx;
  vm.runInContext(src("talk.js"), ctx);
  const t = ctx.echoTalk({ el, call: answer, token: "tok", title: "Comments", reload: () => loads++ });
  const list = (o = {}) => ({ talk: true, owner: true, comments: [{ id: 7, parent: 0, text: "hi", at: 1, likes: 2, liked: false, by: { handle: "kaya", name: "Kaya", color: "#ffffff" }, ...o }] });
  t.show(list());
  return { t, el, btn, said, list, menu: () => menu, loads: () => loads };
}

test("a comment's like: one press at a time, and right also when the list was loaded again meanwhile", async () => {
  const out = []; let go;
  const p = talkPage((m, path, b) => { out.push(b); return new Promise((r) => { go = r; }); });
  p.btn.like.onclick(); p.btn.like.onclick();
  assert.equal(JSON.stringify(out), '[{"on":true}]');
  p.t.show(p.list({ likes: 3, liked: true }));   // the server's list already has it
  go({ y: { ok: true } });
  await until(() => /Liked · 3/.test(p.el.innerHTML), "liked, counted once");
  const no = talkPage(async () => ({ no: "You can't do that here", status: 403 }));
  no.btn.like.onclick();
  await until(() => no.said.length, "the reason");
  assert.match(no.el.innerHTML, />Like · 2</);
});

test("a comment's like shows at once on its own button and goes back when the server says no", async () => {
  let go; const p = talkPage(() => new Promise((r) => { go = r; }));
  const span = { textContent: "" }, cls = new Set(), was = p.el.innerHTML;
  p.el.querySelector = (s) => (s === '[data-c="7"] [data-a="like"]' ? { classList: { toggle: (c, v) => (v ? cls.add(c) : cls.delete(c)) }, querySelector: () => span } : null);
  p.btn.like.onclick();
  assert.equal(span.textContent, "Liked · 3");
  assert.ok(cls.has("on"));
  go({ no: "Not now", status: 500 });
  await until(() => p.said.length, "the reason");
  assert.equal(span.textContent, "Like · 2");
  assert.ok(!cls.has("on"));
  assert.equal(p.el.innerHTML, was, "the list isn't drawn again");
});

test("a button's new word moves only when it is a new word and motion is wanted", () => {
  const run = (reduced, word) => {
    const moves = [], word1 = { textContent: "Like", animate: (k) => moves.push(Object.keys(k).join()) };
    const b = { offsetWidth: 99, classList: { add() {} }, querySelector: () => word1, animate: (k) => moves.push(Object.keys(k).join()) };
    const ctx = vm.createContext({ document: { createElement: () => ({}), head: { append() {} }, documentElement: { dataset: {} } }, matchMedia: () => ({ matches: reduced }) });
    ctx.window = ctx;
    vm.runInContext(src("followfx.js"), ctx);
    ctx.echoWordFx(b, "span", () => { word1.textContent = word; b.offsetWidth = word === "Like" ? 99 : 82; });
    assert.equal(word1.textContent, word);
    return moves;
  };
  assert.deepEqual(run(false, "1"), ["width", "opacity,translate"]);
  assert.deepEqual(run(false, "Like"), []);
  assert.deepEqual(run(true, "1"), []);
});

test("blocking somebody loads the comments again, without theirs", async () => {
  const p = talkPage(async () => ({ y: { ok: true } }));
  p.btn.more.onclick();
  await p.menu().safe.items.find((i) => i && /^Block/.test(i.label)).act();
  assert.equal(p.loads(), 1);
});

const HEADER = { ".nav__actions, header .bar": {} };
const LAST = JSON.stringify({ handle: "me", letter: "M" });
test("an account that didn't answer isn't signed out, and is asked once more by itself", async () => {
  const store = { echo_site_token: "tok", echo_site_me_last: LAST };
  let n = 0;
  const p = page({ file: "account.js", store, more: HEADER, answer: () => (++n < 2 ? [500, {}] : [200, { handle: "me", name: "Me", color: "#ffffff" }]) });
  await until(() => p.ctx.echoAccount, "the second answer");
  assert.equal(p.calls.length, 2);
  const s2 = { echo_site_token: "tok" }, q = page({ file: "account.js", store: s2, more: HEADER, answer: () => null });
  let gone = 0; q.document.documentElement.classList.remove = () => gone++;
  await until(() => q.calls.length === 2, "two tries");
  await assert.rejects(q.ctx.echoAccountAgain(), /not reached/);
  assert.equal(s2.echo_site_token, "tok");
  assert.equal(gone, 0, "the page still looks signed in");
  const s3 = { echo_site_token: "old" }, r = page({ file: "account.js", store: s3, more: HEADER, answer: () => [401, {}] });
  await until(() => !s3.echo_site_token, "a real 401 signs out");
  assert.equal(r.calls.length, 1);
});

const follow = () => page({ ids: ["fbtn"], path: "/u/kaya", file: "profile.js", answer: () => null });
test("Follow with a session but no account answer yet asks again, and stays on the page when nothing comes", async () => {
  const p = follow();
  p.ctx.echoAccountAgain = async () => { throw new Error("not reached"); };
  await p.els.fbtn.on.click();
  assert.equal(p.ctx.location.href, "");
  assert.match(p.said[0], /Couldn't reach/);
  const sent = [], q = follow(), api = async (m, path, b) => { sent.push(JSON.stringify(b)); return { ok: true, status: 200, x: {} }; };
  q.ctx.echoAccountAgain = async () => { q.document.dispatchEvent({ type: "echo-account", detail: { me: { handle: "me", follows: false }, api } }); return {}; };
  await q.els.fbtn.on.click();
  assert.deepEqual(sent, ['{"handle":"kaya","on":true}']);
  assert.equal(q.els.fbtn.attrs["aria-pressed"], "true");
});

test("People you follow says when it couldn't load, and doesn't claim nobody posted", async () => {
  const p = page({ ids: ["follow"], file: "clips.js", path: "/clips", answer: () => [500, { error: "x" }] });
  await until(() => /cl-empty/.test(p.els.follow.innerHTML), "an answer");
  assert.match(p.els.follow.innerHTML, /Try again in a moment/);
  assert.doesNotMatch(p.els.follow.innerHTML, /Nothing here yet/);
});
