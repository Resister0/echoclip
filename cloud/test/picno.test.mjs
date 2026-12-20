import { test } from "node:test";
import assert from "node:assert/strict";
import { picNo } from "../src/picno.js";

test("a picture's number never comes back, also after Remove or a new profile", () => {
  const t = 1_797_800_000_000;
  assert.equal(picNo(0, t), 1_797_800_000);
  assert.ok(picNo(4, t) > 4, "above every old count");
  assert.equal(picNo(1_797_800_000, t), 1_797_800_001, "two in one second");
  assert.ok(picNo(0, t + 5000) > picNo(0, t), "removed in between");
});
