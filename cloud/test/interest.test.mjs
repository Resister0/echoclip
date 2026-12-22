// The Echo Premium page's counts: only known parts, each once, only from that page.
import { test } from "node:test";
import assert from "node:assert/strict";
import { lookKeys } from "../src/interest.js";

test("known parts count once", () => {
  assert.deepEqual(lookKeys({ p: "/pricing", k: ["view", "plan-250", "plan-250", "x-look"] }), ["view", "plan-250", "x-look"]);
});

test("made-up parts, other pages and odd bodies count nothing", () => {
  assert.deepEqual(lookKeys({ p: "/pricing", k: ["hello", "__proto__", "constructor", 5] }), []);
  assert.deepEqual(lookKeys({ p: "/download", k: ["view"] }), []);
  assert.deepEqual(lookKeys({ p: "/pricing", k: "view" }), []);
  assert.deepEqual(lookKeys(null), []);
});
