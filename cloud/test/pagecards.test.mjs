// Every page of the site that has a share picture also has a card for Discord, small enough and with nothing in it Discord refuses.
import test from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, existsSync } from "node:fs";

const site = new URL("../site/", import.meta.url).pathname;
const pages = readdirSync(site, { recursive: true }).map(String).filter((f) => f.endsWith(".html")).map((f) => [f, readFileSync(site + f, "utf8")]);
const cardOf = (html) => /<script id="discord:component-embed" type="application\/json">(.*?)<\/script>/s.exec(html)?.[1];

test("each page with a share picture has one good card in its head", () => {
  let n = 0;
  for (const [f, html] of pages) {
    if (!html.includes('property="og:image"') || f === "404.html") continue;
    const s = cardOf(html);
    assert.ok(s, `${f} has no card: python3 cloud/tools/pagecards.py`);
    assert.equal(html.split("discord:component-embed").length, 2, f);
    assert.ok(html.indexOf("discord:component-embed") < html.indexOf("</head>"), `${f}: Discord reads the head only`);
    assert.ok(Buffer.byteLength(s) <= 3000, `${f}: too big`);
    const c = JSON.parse(s).component;
    assert.equal(c.accent_color, 0x6a4cf5, f);
    const [pic, text, row] = c.components;
    assert.ok(existsSync(site + new URL(pic.items[0].media.url).pathname.slice(1)), f);
    assert.match(text.content, /^### \S.*\n\S/, f);
    assert.ok(row.components.length === 2 && row.components.every((b) => b.label && b.label.length <= 80 && b.url.startsWith("https://echoclip.link/")), f);
    n++;
  }
  assert.ok(n > 80, `${n} pages`);
});

test("a translated page has its own words on the card", () => {
  const da = JSON.parse(cardOf(readFileSync(`${site}da/index.html`, "utf8"))).component.components;
  const en = JSON.parse(cardOf(readFileSync(`${site}index.html`, "utf8"))).component.components;
  assert.notEqual(da[1].content, en[1].content);
  assert.notEqual(da[2].components[0].label, en[2].components[0].label);
});
