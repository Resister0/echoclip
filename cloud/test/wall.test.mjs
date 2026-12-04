// The profile wall: who may write, and which settings are kept.
import { test } from "node:test";
import assert from "node:assert/strict";
import { mayPost, wallMode } from "../src/wall.js";

test("only off, follow and all are settings", () => {
  assert.equal(wallMode("off"), 0);
  assert.equal(wallMode("all"), 1);
  assert.equal(wallMode("follow"), 2);
  for (const v of ["", "on", 1, null, undefined, "constructor", "__proto__"]) assert.equal(wallMode(v), null, String(v));
});

test("a closed wall takes nothing, the owner can always write on an open one", () => {
  assert.equal(mayPost(0, "a", "a", false), false);
  assert.equal(mayPost(0, "a", "b", true), false);
  assert.equal(mayPost(2, "a", "a", false), true);
  assert.equal(mayPost(1, "a", "a", false), true);
});

test("everyone, or only the people the owner follows", () => {
  assert.equal(mayPost(1, "a", "b", false), true);
  assert.equal(mayPost(2, "a", "b", false), false);
  assert.equal(mayPost(2, "a", "b", true), true);
});
