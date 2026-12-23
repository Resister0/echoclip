// The website's player when the video doesn't come: it loads it again by itself, at the same second and speed, and keeps a
// clip paused that somebody paused.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const src = readFileSync(new URL("../site/player.js", import.meta.url), "utf8");
const part = src.match(/const again = (\(\(v, stopped\) => \{[\s\S]*?\n {2}\}\))\(v, syncPlay\);/)[1];

/// a video like a browser's: load() pauses it, starts at 0 and forgets the speed
function video(error = null) {
  const on = {}, waits = [];
  const v = { paused: false, autoplay: true, currentTime: 0, playbackRate: 1, error, loads: 0,
    addEventListener(k, f, o) { (on[k] ||= []).push([f, o?.once]); },
    say(k) { const l = on[k] || []; on[k] = l.filter((x) => !x[1]); for (const [f] of l) f(); },
    load() { this.loads++; this.paused = true; this.currentTime = 0; this.playbackRate = 1; this.error = null; },
    play() { this.paused = false; this.say("play"); return Promise.resolve(); }, pause() { if (!this.paused) { this.paused = true; this.say("pause"); } },
    // a browser marks it as paused first, then says "error", then "pause" (seen in Chromium, 22 Dec 2026)
    fail() { this.error = { code: 2 }; const was = this.paused; this.paused = true; this.say("error"); if (!was) this.say("pause"); } };
  let stopped = 0;
  const ctx = vm.createContext({ setTimeout: (f, ms) => waits.push([f, ms]), clearTimeout: () => {} });
  const press = vm.runInContext(part, ctx)(v, () => { stopped++; });
  return { v, waits, press, go: () => waits.shift()[0](), stopped: () => stopped };
}

test("a clip that broke off goes on at the same second and speed", () => {
  const p = video();
  p.v.currentTime = 31; p.v.playbackRate = 1.5; p.v.say("timeupdate");
  p.v.fail();
  assert.equal(p.v.loads, 0, "not at once");
  p.go(); p.v.say("loadedmetadata");
  assert.deepEqual([p.v.loads, p.v.currentTime, p.v.playbackRate, p.v.paused], [1, 31, 1.5, false]);
});

test("one that never opened starts by itself once it's there", () => {
  const p = video();
  p.v.fail(); p.go();
  p.v.fail(); p.go(); p.v.say("loadedmetadata");
  assert.deepEqual([p.v.loads, p.v.paused], [2, false]);
});

test("one that failed before the script was there is loaded again too", () => {
  const p = video({ code: 4 });
  assert.equal(p.waits.length, 1);
  p.go();
  assert.deepEqual([p.v.loads, p.v.paused], [1, false]);
});

test("one that was paused stays paused", () => {
  const p = video();
  p.v.currentTime = 12; p.v.pause(); p.v.fail(); p.go(); p.v.say("loadedmetadata");
  assert.deepEqual([p.v.currentTime, p.v.paused, p.v.autoplay], [12, true, false]);
});

test("three tries, then the button; a press tries again where it stood, and playing on gives three new ones", () => {
  const p = video();
  p.v.currentTime = 40;
  for (let i = 0; i < 3; i++) { p.v.fail(); assert.equal(p.waits.length, 1); p.go(); }
  p.v.fail();
  assert.deepEqual([p.waits.length, p.stopped(), p.v.paused], [0, 1, true]);
  p.press(); p.v.say("loadedmetadata");
  assert.deepEqual([p.v.currentTime, p.v.paused], [40, false]);
  p.v.fail(); p.go(); p.v.say("loadedmetadata");
  p.v.currentTime = 47; p.v.say("timeupdate");
  p.v.fail();
  assert.equal(p.waits[0][1], 700, "from the first try again");
});
