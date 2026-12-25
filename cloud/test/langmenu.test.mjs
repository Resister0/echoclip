// The language menu: every language of the site has its flag, and the flag stands where the style looks for it.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (f) => readFileSync(new URL(`../${f}`, import.meta.url), "utf8");

test("every language in the menu has its own flag", () => {
  const langs = ["en", ...JSON.parse(read("i18n/pages.json")).langs.map((l) => l.code)], svg = read("site/flags.svg"), css = read("site/echo.css");
  const place = Object.fromEntries([...css.matchAll(/\.langpop a\[lang="(\w+)"\] \{ --n: (\d+); \}/g)].map((m) => [m[1], +m[2]]));
  const drawn = Object.fromEntries([...svg.matchAll(/<svg id="(\w+)" y="(\d+)"/g)].map((m) => [m[1], m[2] / 20]));
  assert.deepEqual(Object.keys(place).sort(), [...langs].sort(), "a rule in echo.css for each language");
  assert.deepEqual(drawn, place, "and a drawing at that place in flags.svg");
  for (const c of svg.matchAll(/<!--(.*?)-->/gs)) assert.ok(!c[1].includes("--"), "two dashes in a comment and no browser shows the picture");
  assert.deepEqual(Object.values(place).sort((a, b) => a - b), langs.map((_, i) => i), "each place once");
  for (const [, id, y, inside] of svg.matchAll(/<svg id="(\w+)" y="(\d+)" width="22" height="16" viewBox="0 0 22 16">(.*)<\/svg>\n/g)) {
    assert.match(inside, /^(<(path|circle) [^<>]*(fill|stroke)="#\w+"[^<>]*\/>)+$/, `${id}: whole shapes with a colour`);
    drawn[id] -= y / 20;
  }
  assert.ok(Object.values(drawn).every((n) => n === 0), "a flag on a line of its own, closed");
  assert.equal(svg.split("<svg").length, svg.split("</svg>").length);
  assert.match(css, /\.langpop a::before \{[^}]*url\(\/flags\.svg\?v=\d+\) 0 calc\(var\(--n, 99\) \* -20px\) \/ 22px auto/);
  assert.match(svg, new RegExp(`viewBox="0 0 22 ${langs.length * 20}"`), "the picture is as high as its flags");
  const menu = /<div class="langpop" hidden>(.*?)<\/div>/.exec(read("site/index.html"))[1];
  assert.deepEqual([...menu.matchAll(/ lang="(\w+)"/g)].map((m) => m[1]).sort(), [...langs].sort());
});
