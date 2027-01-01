// The trailer's file: sent in parts when asked for one (Safari plays nothing else), and the front page asks only for files that have a route.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { TRAILER, trailerRoutes } from "../src/trailer.js";

const FILE = "0123456789";
/// R2 the way it answers: `range` comes back with what was read, a part behind the end throws
const BUCKET = {
  head: async (k) => k === TRAILER[0] ? { size: 10 } : null,
  get: async (k, o) => {
    if (k !== TRAILER[0]) return null;
    const m = o && /^bytes=(\d*)-(\d*)$/.exec(o.range.get("range"));
    if (!m) return { size: 10, httpEtag: '"x"', body: FILE };
    if (m[1] === "") return { size: 10, httpEtag: '"x"', range: { suffix: +m[2] }, body: FILE.slice(-m[2]) };
    if (+m[1] >= 10) throw new Error("range not satisfiable");
    const length = (m[2] ? Math.min(+m[2], 9) : 9) - m[1] + 1;
    return { size: 10, httpEtag: '"x"', range: { offset: +m[1], length }, body: FILE.substr(m[1], length) };
  },
};
const ask = (range, method = "GET", key = TRAILER[0]) =>
  trailerRoutes[`${method} /${key}`](new Request(`https://echoclip.link/${key}`, { method, headers: range ? { range } : {} }), { BUCKET });

test("a part of the trailer is answered as a part", async () => {
  for (const [range, body, says] of [["bytes=0-1", "01", "bytes 0-1/10"], ["bytes=4-", "456789", "bytes 4-9/10"], ["bytes=-3", "789", "bytes 7-9/10"]]) {
    const r = await ask(range);
    assert.deepEqual([r.status, r.headers.get("content-range"), r.headers.get("content-length"), await r.text()], [206, says, String(body.length), body]);
  }
});

test("the whole file, a head, nonsense, behind the end and a missing file", async () => {
  const all = await ask();
  assert.deepEqual([all.status, all.headers.get("accept-ranges"), await all.text()], [200, "bytes", FILE]);
  const head = await ask(null, "HEAD");
  assert.deepEqual([head.status, head.headers.get("content-length"), await head.text()], [200, "10", ""]);
  assert.equal((await ask("bytes=a-b")).status, 200);
  assert.equal((await ask("bytes=99-")).status, 416);
  assert.equal((await ask(null, "GET", TRAILER[1])).status, 404);
});

test("the front page's button names files that are there", () => {
  const html = readFileSync(new URL("../site/index.html", import.meta.url), "utf8");
  const a = /<a class="tr-play"[^>]*>/.exec(html)[0];
  assert.deepEqual([/href="\/([^"]+)"/.exec(a)[1], /data-small="\/([^"]+)"/.exec(a)[1]], TRAILER);
});

test("the trailer plays in Echo's player, with the look a clip's page has", async () => {
  const { PLAYER_CSS, playerCssRoutes } = await import("../src/playercss.js");
  const r = await playerCssRoutes["GET /player.css"]();
  assert.equal(r.headers.get("content-type"), "text/css; charset=utf-8");
  assert.equal(await r.text(), PLAYER_CSS);
  const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8");
  const index = read("../src/index.js"), player = read("../site/player.js");
  assert.ok(index.includes("${PLAYER_CSS}") && !/^\.epbar\{/m.test(index), "one copy of the look, and the clip's page uses it");
  for (const c of ["epui", "epbar", "eptl", "epvol", "epsm", "epbig"]) assert.ok(player.includes(`"${c}"`) && PLAYER_CSS.includes(`.${c}{`), c);
});

test("the player's keys belong to the page while the trailer is put away or something else is in focus", () => {
  const src = readFileSync(new URL("../site/player.js", import.meta.url), "utf8").match(/const elsewhere = (\(on\) => \{[\s\S]*?\n {2}\});/)[1];
  const make = (guest, rect) => {
    const body = {}, inside = {}, link = {};
    const box = { dataset: guest ? { guest: "" } : {}, getBoundingClientRect: () => rect, contains: (x) => x === inside };
    return { body, inside, link, elsewhere: new Function("box", "document", "innerHeight", `return ${src}`)(box, { body }, 900) };
  };
  const seen = { height: 600, top: 100, bottom: 700 };
  let p = make(true, seen);
  assert.deepEqual([p.elsewhere(p.body), p.elsewhere(p.inside), p.elsewhere(p.link)], [false, false, true]);
  p = make(true, { height: 0, top: 0, bottom: 0 }); assert.equal(p.elsewhere(p.body), true, "put away");
  p = make(true, { height: 600, top: -900, bottom: -300 }); assert.equal(p.elsewhere(p.inside), true, "scrolled past");
  p = make(false, { height: 600, top: -900, bottom: -300 }); assert.equal(p.elsewhere(p.link), false, "a clip's page as before");
});
