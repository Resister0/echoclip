// The marks of the sites a profile links to: every site has one, in colours, and the page's drawing holds nothing but it.
import test from "node:test";
import assert from "node:assert/strict";
import { MARKS, markSvg } from "../src/marks.js";
import { LINKS } from "../src/look.js";

test("every site a profile can link to has its mark, each drawing with a colour", () => {
  for (const k of Object.keys(LINKS)) {
    assert.ok(MARKS[k] && MARKS[k].length, k);
    for (const l of MARKS[k]) {
      assert.match(l.d, /^M[\d .,\-+MmLlHhVvCcSsQqTtAaZz]+$/, `${k}: Echo draws only this`);
      assert.ok(l.c.length && l.c.every((c) => /^#[0-9a-f]{6}$/.test(c)), k);
      assert.ok(l.s > 0 && l.s <= 1, k);
    }
  }
});

test("a page gets the mark as one drawing, a site without one gets nothing", () => {
  const s = markSvg("steam");
  assert.match(s, /^<svg [^>]+><defs><linearGradient id="mk-steam1"/);
  assert.match(s, /fill="url\(#mk-steam1\)"/);
  assert.equal(markSvg("nosuch"), "");
  assert.equal(markSvg("constructor"), "");
});
