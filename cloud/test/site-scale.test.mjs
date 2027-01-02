// The site's one set of text sizes and corners (STANDARDS EC13): every font-size and border-radius in the site's own
// styles comes from these lists, so pages don't drift into a 13.5 here and a 9 px corner there. A person's own profile
// look (theme.js) is theirs and isn't checked.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

export const TEXT = [9, 10, 11, 12.5, 14, 15, 16, 17, 20, 24, 28, 32, 44];   // 9 and 10 only in the app preview's miniatures
export const CORNER = [1, 2, 3, 6, 10, 14, 20, 28, 99, 999];                 // 1-3 for thin bars and dots, 99 / 999 = round
const APP = { "site/preview.css": [22, 26],   // the preview of the app is drawn at the app's own sizes (its T.fs-h2 and T.fs-h1)
  "src/pages.js": [22] };   // the name in the top bar, as large as in the design kit's (assets/system.css)
const SKIP = new Set(["theme.js"]);
const dir = new URL("../", import.meta.url);
export const FILES = [
  ...readdirSync(new URL("site/", dir)).filter((f) => /\.(css|js)$/.test(f) && !SKIP.has(f)).map((f) => "site/" + f),
  ...readdirSync(new URL("src/", dir), { recursive: true }).filter((f) => /\.js$/.test(f) && !SKIP.has(f)).map((f) => "src/" + f),
];

/// every px value in a font-size or border-radius, with where it is
export function offScale(text, more = []) {
  const bad = [];
  for (const m of text.matchAll(/font-size:\s*([0-9.]+)px/g)) if (!TEXT.includes(+m[1]) && !more.includes(+m[1])) bad.push(`font-size ${m[1]}px`);
  for (const m of text.matchAll(/border-radius:\s*([^;}"`]+)/g)) for (const v of m[1].matchAll(/(?<![\w.(-])([0-9.]+)px/g)) if (!CORNER.includes(+v[1])) bad.push(`border-radius ${v[1]}px`);
  return bad;
}

test("site sizes come from the set", () => {
  const found = [];
  for (const f of FILES) for (const b of offScale(readFileSync(new URL(f, dir), "utf8"), APP[f])) found.push(`${f}: ${b}`);
  assert.deepEqual(found, [], "use a size from TEXT / CORNER in test/site-scale.test.mjs (STANDARDS EC13)");
});

test("the check sees a size off the set", () => {
  assert.deepEqual(offScale("a{font-size:13px;border-radius:9px 9px 0 0}"), ["font-size 13px", "border-radius 9px", "border-radius 9px"]);
  assert.deepEqual(offScale("a{font-size:14px;border-radius:14px;font-size:clamp(28px,3vw,38px)}"), []);
});

// "font: 500 11.5px/1.5 inherit" is thrown away whole by the browser (inherit can't stand in a shorthand), so the text
// took its box's size instead: the game names on the small clip pictures came out huge (21 Dec 2026)
test("no font shorthand with inherit in it", () => {
  const found = [];
  for (const f of FILES) for (const m of readFileSync(new URL(f, dir), "utf8").matchAll(/font:[^;}"`]*\binherit\b[^;}"`]*/g)) if (!/^font:\s*inherit\s*$/.test(m[0].trim())) found.push(`${f}: ${m[0]}`);
  assert.deepEqual(found, []);
});

// The main buttons are one colour everywhere (29 Dec 2026, #4c57f6, the same as Echo's own): the violet stays for the logo, links
// and small marks. The first version of a new page tends to bring the old button colour back.
const OLD = /background(?:-color)?:\s*(?:var\(--p-action,\s*)*#6a4cf5|:hover\s*\{\s*background:\s*(?:var\(--p-accent,\s*)?#7c5cff\)?\s*[;}]/i;
test("no main button in the old violet", () => {
  const pages = readdirSync(new URL("site/", dir)).filter((f) => f.endsWith(".html")).map((f) => "site/" + f);
  assert.deepEqual([...FILES, ...pages].filter((f) => OLD.test(readFileSync(new URL(f, dir), "utf8"))), []);
  for (const old of ["a{background:#6a4cf5}", "a{background:var(--p-action,#6a4cf5)}", ".go:hover{background:#7c5cff}", ".b:hover{background:var(--p-accent,#7c5cff)}"]) assert.ok(OLD.test(old), old);
});
