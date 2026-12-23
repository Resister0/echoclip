// The Customise page's "Changes not saved yet": only while the page would really be saved differently.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const src = readFileSync(new URL("../site/customize.js", import.meta.url), "utf8");
const part = src.slice(src.indexOf('  let base = "", touchT = 0;'), src.indexOf("  // the server gives full addresses"));

function page(first) {
  const ctx = vm.createContext({ clearTimeout: () => {}, setTimeout: (f) => { ctx.later = f; }, value: first, shown: [] });
  vm.runInContext(`let dirty = false; const form = () => value, say = (t) => shown.push(t), bar = (on) => shown.push(on);
    ${part}
    base = same(form());
    this.change = (v) => { touch(); value = v; later(); return dirty; };`, ctx);
  return ctx;
}

test("a change taken back is no change", () => {
  const p = page({ prof: { name: "Nova" }, lk: { featured: "", theme: { bg: "dots", col: { a: 1, b: 2 } } } });
  assert.equal(p.change({ prof: { name: "Nova" }, lk: { featured: "c1", theme: { bg: "dots", col: { a: 1, b: 2 } } } }), true);
  assert.equal(p.change({ prof: { name: "Nova" }, lk: { featured: "c2", theme: { bg: "dots", col: { a: 1, b: 2 } } } }), true);
  // the same again, its keys in another order
  assert.equal(p.change({ lk: { theme: { col: { b: 2, a: 1 }, bg: "dots" }, featured: "" }, prof: { name: "Nova" } }), false);
  assert.deepEqual([...p.shown], ["Changes not saved yet", false]);
});

test("the order of a list does count", () => {
  const p = page({ order: ["featured", "numbers"] });
  assert.equal(p.change({ order: ["numbers", "featured"] }), true);
});
