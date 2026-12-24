// What stands behind a game's name: the website and Echo draw the same, and only a black box is cut from an icon.
import test from "node:test";
import assert from "node:assert/strict";
import { draw, cut, lift, light } from "../site/sheets.js";
import { gameIconOf, gamesAll } from "../src/social.js";
import { board, tiles } from "../src/stage.js";
import { testSite } from "./testsite.mjs";

const icon = (w, dot) => { const d = new Uint8ClampedArray(w * w * 4); for (let i = 0; i < w * w; i++) d.set(dot(i % w, Math.floor(i / w)), i * 4); return d; };

const two = icon(16, (x) => (x < 8 ? [230, 155, 26, 255] : [40, 56, 138, 255]));
test("the website and Echo draw the same card", () => {
  const p = draw(two, 16, 1);
  // the same numbers stand in prototype-native/src/community/sheets.rs
  const same = [[10, 50, [22, 22, 26]], [120, 20, [36, 31, 25]], [150, 88, [33, 29, 25]], [186, 31, [63, 50, 31]], [213, 47, [90, 69, 40]], [240, 62, [84, 65, 39]], [276, 26, [37, 44, 81]], [300, 78, [36, 44, 83]], [312, 99, [36, 44, 80]]];
  for (const [x, y, want] of same) want.forEach((v, n) => assert.ok(Math.abs(p[(y * 320 + x) * 4 + n] - v) <= 2, `${x},${y}`));
  const l = light(two, 16, 160, 8);
  assert.ok(l[8] > l[10] && l[157 * 4 + 2] > l[157 * 4], "orange on the left, blue on the right");
});

test("a dark photo as an icon can be seen, a drawn icon stays as it is", () => {
  const dim = icon(16, (x, y) => (x > 9 && y > 4 && y < 12 ? [96, 70, 52, 255] : [44, 34, 28, 255]));
  assert.equal(lift(two), two, "nothing done to it");
  const p = draw(dim, 16, 1);
  // the same numbers stand in prototype-native/src/community/sheets.rs
  for (const [x, y, want] of [[186, 31, [63, 48, 43]], [240, 62, [70, 55, 49]], [276, 52, [107, 81, 66]], [300, 78, [94, 71, 57]]]) want.forEach((v, n) => assert.ok(Math.abs(p[(y * 320 + x) * 4 + n] - v) <= 2, `${x},${y}`));
  assert.deepEqual([...lift(new Uint8ClampedArray([0, 0, 0, 255, 60, 40, 30, 255])).slice(0, 4)], [0, 0, 0, 255], "black stays black");
});

test("a game without an icon has a card, a light and its first letter", () => {
  assert.equal(draw([], 0, 2).length, 640 * 208 * 4);
  assert.equal(light([], 0, 160, 8).length, 160 * 8 * 4);
  const g = { game: "schedule I", icon: "", n: 1 };
  for (const html of [tiles([g, g]), board(g.game, g, {})]) assert.ok(html.includes('class="gl" aria-hidden="true">S</i>'));
});

test("a game finds its icon although a folder's name can't have its colon", async () => {
  const { env, db } = await testSite();
  const put = (k, hash) => db.prepare("INSERT INTO game_icons (user_id, k, name, hash, png, updated) VALUES ('u3', ?, ?, ?, '', 1)").run(k, k, hash);
  db.prepare("UPDATE shares SET game = 'SCP: Secret Laboratory' WHERE id = 'every001'").run();
  assert.equal(await gameIconOf(env, "SCP: Secret Laboratory"), "");
  put("scp secret laboratory", "b".repeat(64));
  assert.equal(await gameIconOf(env, "SCP: Secret Laboratory"), "b".repeat(64));
  assert.equal((await gamesAll(env)).find((g) => g.game === "SCP: Secret Laboratory").icon, "b".repeat(64));
  assert.equal(await gameIconOf(env, "Counter-Strike 2"), "a".repeat(64), "a name without one is found as before");
});

test("only a black box is cut from an icon", () => {
  const on = (ground, a, b) => icon(20, (x, y) => (x >= a && x < b && y >= a && y < b ? [240, 240, 240, 255] : ground));
  const p = on([4, 4, 4, 255], 5, 15);
  p.set([120, 120, 120, 255], 0); // a bright corner of the box
  assert.equal(cut(p, 20), true);
  assert.deepEqual([p[3], p[210 * 4 + 3], p[21 * 4 + 3]], [0, 255, 0]);
  for (const [q, why] of [[on([20, 60, 200, 255], 5, 15), "blue ground"], [on([0, 0, 0, 0], 5, 15), "see-through already"], [on([4, 4, 4, 255], 9, 11), "nearly all black"]]) assert.equal(cut(q, 20), false, why);
});

test("nobody's clip stands behind a game's name", () => {
  const g = { game: `A "<b>" game`, pic: "abc123", icon: "", n: 2 };
  for (const html of [tiles([g, g]), board(g.game, g, { n: 2, people: 1 })]) {
    assert.ok(html.includes("A &quot;&lt;b&gt;&quot; game"));
    assert.ok(!html.includes("abc123"));
  }
});

// the site's own styles keep every canvas inside its box: on a card under 320 px the round points became ovals
test("the print keeps its width on a narrow card", async () => {
  const { STAGE_CSS } = await import("../src/stage.js");
  assert.match(STAGE_CSS, /\.cl-g \.bg\{[^}]*width:320px;max-width:none;height:104px/);
});
