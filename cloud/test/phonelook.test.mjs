// A profile page on a phone: a badge's box and the row with the numbers. The page's styles are read, there's no browser here.
import { test } from "node:test";
import assert from "node:assert/strict";
import { testSite } from "./testsite.mjs";

test("a badge's box is as wide as the name's row on a phone, also in a look with a blurred box behind the badges", async () => {
  const s = await testSite();
  const html = await (await s.get("/u/everything")).text();
  // the look that broke it: the blurred box is what a "fixed" piece inside it counts from
  assert.match(html, /\.bds\{padding[^}]*backdrop-filter:blur/);
  const phone = html.match(/@media\(max-width:640px\)\{\.nm\{position:relative\}[^@]*/);
  assert.ok(phone, "the phone rules are on the page");
  assert.match(phone[0], /\.nm \.bds\{[^}]*backdrop-filter:none\}/);
  assert.match(phone[0], /\.nm \.bd\{position:static\}/);
  assert.match(phone[0], /\.nm \.bd \.tip\{position:absolute;left:0;right:0;[^}]*max-width:none\}/);
  // the numbers never shrink under the button
  assert.match(phone[0], /\.meta \.count\{flex:none\}/);
});
