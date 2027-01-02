// Which of our own links brought somebody to the download page: only words from the list are counted, and every link that has one uses
// a word from it. On a phone the first button sends the page to the person's PC.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { VIA } from "../src/sitepages.js";
import { testSite } from "./testsite.mjs";

test("a visit from one of our links is counted by its word, anything else isn't", async () => {
  const S = await testSite();
  const hit = async (v) => { await S.get("/hit", { method: "POST", headers: { "user-agent": "Mozilla/5.0 (Windows NT 10.0)", "cf-connecting-ip": "203.0.113.5" }, body: JSON.stringify({ t: "view", p: "/download", v }) }); };
  for (const v of ["clip", "clip", "phone", "made-up", "__proto__", undefined, 5]) await hit(v);
  await S.settle();
  const rows = S.db.prepare("SELECT k, n FROM stats WHERE k LIKE 'via:%' ORDER BY k").all().map((r) => [r.k, r.n]);
  assert.deepEqual(rows, [["via:clip", 2], ["via:phone", 1]]);
});

test("every ?via= in our pages is on the list", () => {
  const all = [["../src/", /\.js$/], ["../site/", /\.(js|html)$/]].flatMap(([d, re]) => readdirSync(new URL(d, import.meta.url), { recursive: d.endsWith("src/") }).filter((f) => re.test(f)).map((f) => readFileSync(new URL(d + f, import.meta.url), "utf8")));
  const used = new Set(all.flatMap((t) => [...t.matchAll(/\/download\?via=([a-z]+)/g)].map((m) => m[1])));
  assert.ok(used.size >= 5);
  for (const w of used) assert.ok(VIA.has(w), w);
});
