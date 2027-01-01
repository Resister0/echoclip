// The Community and clip pages in other languages (site/say.js with the tables of i18n/live.py): numbers, names and dates land in the
// right place, a text it doesn't know stays, every language has every text, and the texts are still the ones on the pages.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import vm from "node:vm";

const at = (p) => new URL("../" + p, import.meta.url), read = (p) => readFileSync(at(p), "utf8");
const codes = JSON.parse(read("i18n/pages.json")).langs.map((l) => l.code).filter((c) => c !== "en");
const box = { document: { documentElement: {}, addEventListener() {} }, localStorage: { getItem: () => "en" }, navigator: {} };
box.window = box;
vm.runInNewContext(read("site/say.js"), box);
const table = (c) => { let t; vm.runInNewContext(read(`site/i18n/live/${c}.js`), { echoSay: (x) => { t = x; } }); return t; };
const da = box.echoWords(table("da"), "da"), de = box.echoWords(table("de"), "de"), tr = box.echoWords(table("tr"), "tr"), ja = box.echoWords(table("ja"), "ja");

test("numbers, names and dates go where the language wants them", () => {
  assert.equal(da("Post a clip"), "Slå et clip op");
  assert.equal(da("1.2k views"), "1.2k visninger");
  assert.equal(da(" · 12 likes"), " · 12 likes");
  assert.equal(de("340 views · 3 days ago"), "340 Aufrufe · vor 3 Tagen");
  assert.equal(de("Answer mira"), "mira antworten");
  assert.equal(da("More from Kaya"), "Mere fra Kaya");
  assert.equal(da("More Minecraft"), "Mere Minecraft");
  assert.equal(ja("7 new clips this week from 5 people"), "今週の新着クリップ7件（5人）");
  assert.match(da("Here since 3 November 2026"), /^Her siden 3\. nov\.? 2026$/);
  assert.match(da("Since November 2026"), /^Siden november 2026$/);
  assert.match(de("12 views · 3 Sept 2026"), /^12 Aufrufe · 3\. Sept\.? 2026$/);
  assert.equal(da("Recorded in 2560×1440 · 120 FPS · 45 Mbps"), "Optaget i 2560×1440 · 120 FPS · 45 Mbps");
  assert.equal(tr("12 new clips this week from 5 people"), "Bu hafta 12 yeni klip, 5 kişiden");
});

test("a message without its full stop is found too, and an unknown text stays as it is", () => {
  assert.equal(da("Comments are off for this clip"), "Kommentarer er slået fra for dette clip");
  for (const t of ["Will it blend", "", "  ", "12:40", "May be a clip", "Marching 2026", "$& more of $1"]) assert.equal(da(t), t);
  assert.equal(da("Block $&?"), "Blokér $&?");   // a name can hold what a replacement reads as a command
});

test("every language on the site has a table with every text", () => {
  const want = Object.keys(table("da")).sort();
  assert.ok(want.length > 250);
  for (const c of codes) assert.deepEqual(Object.keys(table(c)).sort(), want, c);
  const said = JSON.parse(/CODES = (\[[^\]]+\])/.exec(read("site/say.js"))[1]);
  assert.deepEqual([...said].sort(), [...codes].sort());
});

// an English text changed on a page without the table would quietly show up in English
test("the texts in the table are still on the pages", () => {
  const src = ["src", "site"].flatMap((d) => readdirSync(at(d), { recursive: d === "src" }).filter((f) => f.endsWith(".js")).map((f) => read(`${d}/${f}`))).concat(read("site/invite.html")).join("\n").replaceAll("&amp;", "&");
  const parts = { "A friend invited you": "\"A friend\"", "# new clips this week from # people": "this week from", "Sign in to write a comment": "Sign in to write", "Sign in to write on the wall": "Sign in to write", "Make a profile to write a comment": "Make a profile to write", "Make a profile to write on the wall": "Make a profile to write", "# minute ago": "\"minute\"", "# minutes ago": "\"minute\"", "# friend to go": "} to go", "# friends to go": "} to go" };   // put together in the code
  const gone = Object.keys(JSON.parse(read("i18n/strings/live-da.json"))).filter((k) => !src.includes(parts[k] || k.split(/[#*]/).map((x) => x.trim()).sort((a, b) => b.length - a.length)[0].replace(/\.$/, "")));
  assert.deepEqual(gone, []);
});
