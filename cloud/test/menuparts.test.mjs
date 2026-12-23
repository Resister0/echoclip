// The "more" menus: a page puts its rows in under a name, and ask.js draws the names it knows, in its order. A name it
// doesn't know shows nothing at all, without an error (the clip page's "Stop sharing", 22 Dec 2026).
import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";

const SITE = new URL("../site/", import.meta.url);
test("every part a page puts into a menu is one the menu draws", () => {
  const order = JSON.parse(/const ORDER = (\[[^\]]+\])/.exec(fs.readFileSync(new URL("ask.js", SITE), "utf8"))[1]);
  let seen = 0;
  for (const f of fs.readdirSync(SITE).filter((n) => n.endsWith(".js"))) {
    for (const [, key] of fs.readFileSync(new URL(f, SITE), "utf8").matchAll(/\.part\("(\w+)"/g)) { seen++; assert.ok(order.includes(key), `${f}: "${key}"`); }
  }
  assert.ok(seen > 5);
});
