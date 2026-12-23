// The games that open under the Game box of "Post a clip" (site/postclip.js): the real function on a stand-in box.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../site/postclip.js", import.meta.url), "utf8");
const body = src.slice(src.indexOf("  function games(box, mine) {"), src.indexOf("  window.echoPost ="));
function open(mine, value) {
  const input = { value, picks: 0, select() { this.picks++; }, setAttribute() {} };
  const row = (g) => { const on = new Set(); return { dataset: { g }, scrollIntoView() {}, classList: { add: (c) => on.add(c), contains: (c) => on.has(c), toggle: (c, v) => (v ? on.add(c) : on.delete(c)) } }; };
  const list = { hidden: true, html: "", children: [], get innerHTML() { return this.html; }, set innerHTML(h) { this.html = h; this.children = [...h.matchAll(/data-g="([^"]*)"/g)].map((m) => row(m[1])); },
    querySelector() { return this.children.find((r) => r.classList.contains("on")) || null; } };
  const front = { is: true };
  const box = { querySelector: (q) => (q === "input" ? input : list) };
  const answers = [{ name: "SCP: Secret Laboratory", n: 3, html: '<img class="gi" src="/g/a.png" alt="">' }];
  const fetch = async () => ({ ok: true, json: async () => ({ q: input.value.trim(), games: answers }) });
  new Function("esc", "document", "fetch", "setTimeout", "box", "mine", `${body}; games(box, mine);`)((t) => String(t), { activeElement: input, hasFocus: () => front.is }, fetch, (f) => { input.wait = Promise.resolve(f()); return 1; }, box, mine);
  return { input, front, names: () => [...list.innerHTML.matchAll(/data-g="([^"]*)"/g)].map((m) => m[1]), list };
}

test("a click shows my other games, also when the box has one already", () => {
  const b = open(["Rust", "Minecraft", "Dota 2"], "Rust");
  b.input.onfocus();
  assert.deepEqual(b.names(), ["Minecraft", "Dota 2"]);
});

test("one game with two spellings is one row, spelled like the page", async () => {
  const b = open(["SCP Secret Laboratory", "Rust"], "");
  b.input.value = "scp s"; b.input.oninput();
  assert.deepEqual(b.names(), ["SCP Secret Laboratory"]);
  await new Promise((r) => setTimeout(r, 5));
  assert.deepEqual(b.names(), ["SCP: Secret Laboratory"]);
  assert.match(b.list.innerHTML, /\/g\/a\.png/);
});

test("back from another window the half-typed name isn't picked out; a real click picks it out", () => {
  const b = open(["Counter-Strike 2"], "");
  b.input.onfocus();
  b.input.value = "Counter Str"; b.input.oninput();
  b.front.is = false; b.input.onblur(); b.front.is = true; b.input.onfocus();
  assert.equal(b.input.picks, 1);
  b.input.onblur(); b.input.onfocus();
  assert.equal(b.input.picks, 2);
});

test("the search's late answer keeps the game the arrow keys are at, so Enter picks it", async () => {
  const b = open(["SCP Secret Laboratory", "Rust"], "");
  b.input.value = "scp"; b.input.oninput();
  const key = (k) => { let took = false; b.input.onkeydown({ key: k, preventDefault() { took = true; }, stopPropagation() {} }); return took; };
  key("ArrowDown");
  await new Promise((r) => setTimeout(r, 5));
  assert.ok(key("Enter"), "not left to the form");
  assert.equal(b.input.value, "SCP: Secret Laboratory");
});
