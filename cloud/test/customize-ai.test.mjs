// The import code of "Ask an AI" on the Customise page: what's taken from an answer, and that the prompt fits the server's fields.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { BOX_KEYS, cleanTheme, DEFAULT, PRESETS, SCHEMA } from "../src/theme.js";

const ctx = vm.createContext({ window: {} });
vm.runInContext(readFileSync(new URL("../site/customize-ai.js", import.meta.url), "utf8"), ctx);
const ai = ctx.window.czAi, now = { ...DEFAULT, page: { ...DEFAULT.page, dim: 70, full: true } };
const of = (x = {}) => ({ fields: SCHEMA, boxes: BOX_KEYS, none: DEFAULT, now, pro: true, ...x });
const read = (t, x) => { const r = ai.read(t, of(x)); return r && JSON.parse(JSON.stringify(r)); };
const J = { echo_look: 1, page: { bg: "#0B0F14", dim: 5 }, name: { style: "grad", g1: "#abc", g2: "#24506b" }, box: { panel: "#121a22", border: "#24506b", bw: 9, corner: "m" }, boxes: { note: { border: "#c9803f" }, other: { panel: "#ffffff" } } };

test("a whole answer with words round it gives the look, checked field by field", () => {
  const t = read("A rainy night {in the city}.\n```json\n" + JSON.stringify(J, null, 2) + "\n```\nHave fun!");
  assert.equal(t.page.bg, "#0b0f14");
  assert.equal(t.name.g1, "#aabbcc");
  assert.equal(t.box.bw, 3, "too much becomes the most");
  assert.deepEqual(t.boxes, { note: { border: "#c9803f" } }, "a box we don't have is left out");
  assert.deepEqual([t.page.dim, t.page.full], [70, true], "the settings of the background picture stay");
  assert.deepEqual(cleanTheme(t), t, "the server keeps all of it");
});

test("a phone's quotes, a comma too many and comment lines don't matter", () => {
  assert.ok(read(JSON.stringify(J).replace(/"/g, "\u201c")));
  assert.ok(read('{"page":{"bg":"#0b0f14"},\n// the boxes\n"box":{"panel":"#121a22","corner":"m",},}'));
});

test("nothing that isn't a look, and nothing but checked values", () => {
  for (const t of ["", "hello", "{", "{}", "{{{{", '{"page":{"bg":"red;}"}}', '{"name":"x","box":[1]}', "[1,2]", "null"]) assert.equal(read(t), null, t);
  const t = read(JSON.stringify({ ...J, page: { bg: "url(//x)" }, fx: { pulse: "yes" }, btn: { bg: "#fff}body{", ink: "#0b0f14" } }));
  assert.deepEqual([t.page.bg, t.fx.pulse, t.btn.bg, t.btn.ink], ["", false, "", "#0b0f14"]);
  assert.ok(!Object.hasOwn(read('{"__proto__":{"x":1},"page":{"bg":"#0b0f14"},"box":{"panel":"#121a22","corner":"m"}}'), "x"));
});

test("text that can't be read on its box is turned light or dark", () => {
  const t = read(JSON.stringify({ page: { bg: "#050505" }, box: { panel: "#f4f1ea", text: "#ffffff" }, name: { ink: "#101010" }, boxes: { setup: { panel: "#101010" } } }));
  assert.deepEqual([t.box.text, t.name.ink, t.boxes.setup.text], ["#17171a", "", "#efefef"]);
});

test("without Premium the prompt leaves out what wouldn't show, and an answer can't bring it", () => {
  const p = ai.prompt(of({ pro: false, wish: "forest" })), all = ai.prompt(of({ wish: "forest" }));
  assert.ok(p.includes("in my words: forest") && !/\nav \(|\nfx \(|gs =/.test(p));
  for (const mood of ["glow", "rich", "calm"]) assert.doesNotMatch(ai.prompt(of({ pro: false, mood })), /\bgs\b|glow|\bfx\b|av\./i, mood);
  assert.ok(/\nav \(/.test(all) && /\nfx \(/.test(all));
  for (const [part, fs] of Object.entries(SCHEMA)) if (part !== "page") for (const k of Object.keys(fs)) assert.ok(all.includes(`${k} = `), `${part}.${k}`);
  const t = read(JSON.stringify({ ...J, av: { frame: "ring" }, name: { glow: 90, ink: "#ffffff" }, box: { ...J.box, gs: 80, glow: "#ff0000" }, fx: { pulse: true } }), { pro: false });
  assert.deepEqual([t.av.frame, t.name.glow, t.box.gs, t.box.glow, t.fx.pulse], ["none", 0, 0, "", false]);
});

test("the example in the prompt and every starter look can be read back", () => {
  assert.ok(read(ai.prompt(of()).split("\n").find((l) => l.startsWith('{"echo_look"'))));
  for (const [k, x] of Object.entries(PRESETS)) assert.ok(read(JSON.stringify(x.t)), k);
});

test("the prompt holds all three strengths and says which one is wanted now", () => {
  const say = (mood, x) => ai.prompt(of({ mood, ...x }));
  for (const [mood, name] of [["glow", "Glowing"], ["rich", "Colourful"], ["calm", "Calm"]]) {
    const p = say(mood, { chosen: true });
    for (const n of ["40 to 75", "20 to 40", "0 to 15"]) assert.ok(p.includes(`box.gs ${n}`), `${mood}: ${n}`);
    assert.equal(p.split("(use this one now)").length, 2);
    assert.ok(p.includes(`\n${name} (use this one now)\n`) && p.includes(`I picked "${name}".`), mood);
  }
  assert.match(say(undefined), /I left it on "Glowing", the one that was already picked/);
  assert.match(say("glow", { pro: false }), /\nBright \(use this one now\)/);
});

test("the prompt says whether the field was left empty", () => {
  const none = ai.prompt(of({ wish: "  " })), some = ai.prompt(of({ wish: "forest" }));
  assert.ok(/left that empty on purpose/.test(none) && /two other ideas/.test(none));
  assert.ok(!/left that empty/.test(some) && /My own words above win/.test(some));
});

test("the example shows light, and a box of its own can have it", () => {
  const t = read(ai.prompt(of()).split("\n").find((l) => l.startsWith('{"echo_look"')));
  assert.deepEqual([t.box.gs, t.box.glow], [55, "#19e68c"], "the example shows light too");
  assert.deepEqual(read(JSON.stringify({ ...J, boxes: { note: { glow: "#ff9d2e", gs: 60 } } })).boxes, { note: { glow: "#ff9d2e", gs: 60 } });
});
