// What people read after paying or switching: the same promises as on the pricing page, in every language, with the badges they really have.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { BADGE_SAYS, HOURS, PERKS } from "../site/perks.js";
import { EARLY_SUPPORT, planBadges } from "../src/badges.js";
import { bookOf } from "../src/badgebook.js";
import { SIZES } from "../src/planstate.js";
import { thanksPlan } from "../src/thanks.js";

const read = (p) => readFileSync(new URL("../" + p, import.meta.url), "utf8"), page = read("site/pricing.html").replaceAll("&#39;", "'").replaceAll("&amp;", "&");
test("the list is the pricing page's own, all of it", () => {
  const part = page.slice(page.indexOf('id="extras"'), page.indexOf('id="tip"')), there = [...part.matchAll(/<h4>([^<]+)<\/h4><p>([^<]+)<\/p>/g)].map((m) => `${m[1]}: ${m[2]}`).sort();
  assert.equal(there.length, 11);
  assert.deepEqual(PERKS.map(([, a, b]) => `${a}: ${b}`).sort(), there);
  for (const [d] of PERKS) assert.ok(part.includes(`d="${d}"`), d);
  for (const gb of SIZES) assert.ok(page.includes(`<li>${HOURS[gb]}</li>`), String(gb));
});
test("every text is in the other languages", () => {
  const da = JSON.parse(read("i18n/strings/live-da.json"));
  for (const t of [...PERKS.flatMap(([, a, b, , how]) => (how ? [a, b, how] : [a, b])), ...Object.values(HOURS), ...Object.values(BADGE_SAYS)]) assert.ok(da[t], t);
});
test("only the badges somebody has", () => {
  const ids = (s) => planBadges(s, bookOf([])).map((b) => b.id);
  assert.deepEqual(ids({ on: true, early: true, years: 0 }), ["early_premium", "premium"]);
  assert.deepEqual(ids({ on: true, early: false, years: 2 }), ["years", "premium"]);
  assert.deepEqual(ids({ on: false, early: false, years: 0 }), []);
  assert.match(planBadges({ on: true }, bookOf([]))[0].look, /^bd medal t2 shine$/);
});
test("the first payment's page: Early Premium until the day it ends, everything the plan has", async () => {
  const at = (t) => thanksPlan("500 GB", null, bookOf([]).defs, 500, t).text(), before = await at(EARLY_SUPPORT - 1), after = await at(EARLY_SUPPORT + 1);
  assert.ok(before.includes(BADGE_SAYS.early_premium) && !after.includes("Early Premium") && after.includes("Echo Premium"));
  assert.equal(before.match(/<ul class="perks">.*<\/ul>/s)[0].match(/<li>/g).length, PERKS.length);   // the space comes on top, the badge stands above
  assert.ok(before.includes(BADGE_SAYS.premium));
  assert.ok(before.includes("About 280 hours of clips"));
});
