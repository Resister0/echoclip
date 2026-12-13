// The admin page's Versions chart: which versions get their own colour. admin.js is a page script, so the test
// takes the three functions out of its text and runs them.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const src = readFileSync(new URL("../site/admin.js", import.meta.url), "utf8");
const grab = (re) => { const m = src.match(re); assert.ok(m, `not found in admin.js: ${re}`); return m[0]; };
const code = [grab(/^const vnum = .*$/m), grab(/^const vcmp = .*$/m), grab(/^function pickVers\([\s\S]*?\n\}/m)].join("\n");
const pickVers = new Function(`${code}\nreturn pickVers;`)();

test("a release out that day gets its own colour, not Older", () => {
  // 11 Dec 2026: two weeks of days for the old ones, one day for 2.0.52
  const use = { "2.0.52": 97, "2.0.51": 5, "2.0.50": 900, "2.0.48": 600, "2.0.47": 500, "2.0.27": 400, "2.0.11": 300 };
  const { top, rest } = pickVers(use, "2.0.52");
  assert.deepEqual(top, ["2.0.52", "2.0.50", "2.0.48", "2.0.47"]);
  assert.equal(rest, "Other"); // 2.0.51 is newer than 2.0.47
});

test("a test build above the newest is named too", () => {
  const { top } = pickVers({ "2.0.53": 2, "2.0.52": 3, "2.0.50": 900, "2.0.48": 600, "2.0.47": 500 }, "2.0.52");
  assert.deepEqual(top, ["2.0.53", "2.0.52", "2.0.50", "2.0.48"]);
});

test("only older ones left over = Older; nothing left = no extra row", () => {
  assert.equal(pickVers({ "2.0.52": 90, "2.0.50": 80, "2.0.48": 70, "2.0.47": 60, "2.0.27": 5 }, "2.0.52").rest, "Older");
  assert.equal(pickVers({ "2.0.52": 90, "2.0.50": 80 }, "2.0.52").rest, null);
});

test("without a newest version it picks by use, as before", () => {
  const { top } = pickVers({ "2.0.52": 1, "2.0.50": 900, "2.0.48": 600, "2.0.47": 500, "2.0.27": 400 }, null);
  assert.deepEqual(top, ["2.0.50", "2.0.48", "2.0.47", "2.0.27"]);
});

// the 2 days range (13 Dec 2026): today and yesterday in one, a PC that checked in on both counts once
const two = new Function(`let SRV = "2026-12-13";\n${[grab(/^const bothDays = .*$/m), grab(/^const osOf = .*$/m)].join("\n")}\nreturn { bothDays, osOf };`)();
test("2 days: the server's count of different PCs, only for the range that ends today", () => {
  const U = { total: 5, v: { "2.0.53": { windows: 3, linux: 1 }, "2.0.52": { windows: 1, linux: 0 } } }, A = { uniq: { 2: U } };
  assert.equal(two.bothDays(A, { s: 2, end: "2026-12-13" }), U);
  assert.equal(two.bothDays(A, { s: 2, end: "2026-12-11" }), null);
  assert.equal(two.bothDays(A, { s: 7, end: "2026-12-13" }), null);
  assert.equal(two.bothDays({}, { s: 2, end: "2026-12-13" }), null); // the hub's apps have no such count
  assert.equal(two.osOf(U, "windows") + two.osOf(U, "linux"), U.total);
});
