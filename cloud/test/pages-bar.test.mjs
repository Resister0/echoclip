// The pages the server draws without any other file (a link that's gone, the report form) have the site's own top bar. Theirs was a drawing of
// its own and stayed small when the site's grew.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { goneHtml } from "../src/pages.js";
import { HEADER } from "../src/site-shell.js";

const page = await goneHtml().text(), css = readFileSync(new URL("../site/echo.css", import.meta.url), "utf8");

test("the same words, in the same order, to the same pages", () => {
  const links = [...HEADER.matchAll(/class="nav__link" href="([^"]+)"[^>]*>([^<]+)/g)].map((x) => [x[1], x[2].trim()]);
  const nav = page.slice(page.indexOf('<nav aria-label="Main">'), page.indexOf("</nav>"));
  assert.ok(links.length >= 5);
  assert.deepEqual([...nav.matchAll(/href="([^"]+)">([^<]+)/g)].map((x) => [x[1], x[2]]), links);
});

test("the same logo: drawing, size, colours and glow", () => {
  assert.ok(page.includes(HEADER.match(/<span class="ec-logo">(<svg.*?<\/svg>)/s)[1]));
  const tight = (s) => s.replace(/\s*([:;,{}])\s*/g, "$1").replace(/;}/g, "}");
  const site = tight(css.match(/^\.nav__logo \.ec-logo \{([^}]+)\}/m)[1]).split(";").map((x) => x.trim()), here = tight(page.match(/\.logo\{([^}]+)\}/)[1]);
  for (const rule of site.filter(Boolean)) assert.ok(here.includes(rule), rule);
});

test("it still needs nothing else: no style sheet and no script, and it grows on a big screen", () => {
  assert.ok(!/<script|rel="stylesheet"/.test(page));
  assert.ok(page.includes("@media(min-width:2240px) and (min-height:1260px){html{--z:1.40}}"));
});
