// The changelog list the server puts in the page: split like site.js, escaped, one heading per day.
import { test } from "node:test";
import assert from "node:assert/strict";
import { changesHtml, noteParts } from "../src/changelog.js";

test("a note splits on commas and sentence ends, not inside quotes, brackets or a list after a colon", () => {
  assert.deepEqual(noteParts("auto-clips for CS2, fixed a crash. Linux works again"), ["Auto-clips for CS2", "Fixed a crash", "Linux works again"]);
  assert.deepEqual(noteParts('a "one, two" button (red, blue), more'), ['A "one, two" button (red, blue)', "More"]);
  assert.deepEqual(noteParts("Light themes: Light, Paper and Match system"), ["Light themes: Light, Paper and Match system"]);
});

test("the list has a heading per day, the newest marked, and nothing typed gets through as markup", () => {
  const day = Date.UTC(2026, 11, 3) / 1000;
  const html = changesHtml([{ version: "2.0.36", notes: "new <b>thing</b>", at: day }, { version: "2.0.35", notes: "fix", at: day }]);
  assert.equal(html.match(/class="cday"/g).length, 1);
  assert.match(html, /Thursday 3 December 2026|Thursday, 3 December 2026/);
  assert.match(html, /2\.0\.36<\/b><span class="new">Latest/);
  assert.doesNotMatch(html, /<b>thing/);
  assert.match(changesHtml([]), /No versions/);
});
