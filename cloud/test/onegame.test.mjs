// "SCP Secret Laboratory" and "SCP: Secret Laboratory" are one game, and the name somebody typed properly wins when it's even.
import { test } from "node:test";
import assert from "node:assert/strict";
import { testSite } from "./testsite.mjs";
import { bestName, knownGame, oneNameEach, pageGame, sameKey } from "../src/onegame.js";

test("signs, spaces and capitals don't make another game, letters and numbers do", () => {
  const a = sameKey("SCP: Secret Laboratory");
  for (const x of ["SCP Secret Laboratory", "scp secret  laboratory", "SCP - Secret Laboratory"]) assert.equal(sameKey(x), a, x);
  assert.notEqual(sameKey("Overwatch 2"), sameKey("Overwatch"));
  assert.notEqual(sameKey("Portal"), sameKey("Portal 2"));
  assert.equal(sameKey("Pokémon"), sameKey("Pokemon"));
  assert.ok(sameKey("原神") && sameKey("Дота") && sameKey("원신"), "other alphabets keep their letters");
  assert.equal(sameKey("???"), "");
});

test("most clips decide, and the typed sign when it's even", () => {
  assert.equal(bestName([{ game: "SCP Secret Laboratory", n: 1 }, { game: "SCP: Secret Laboratory", n: 1 }]), "SCP: Secret Laboratory");
  assert.equal(bestName([{ game: "SCP Secret Laboratory", n: 3 }, { game: "SCP: Secret Laboratory", n: 1 }]), "SCP Secret Laboratory");
});

test("two names become one at night, private clips and other games stay", async () => {
  const { env, db } = await testSite();
  const ids = db.prepare("SELECT id FROM shares WHERE public = 1 ORDER BY id LIMIT 3").all().map((r) => r.id), hidden = db.prepare("SELECT id FROM shares WHERE public = 0 LIMIT 1").get()?.id;
  const put = (id, g) => id && db.prepare("UPDATE shares SET game = ? WHERE id = ?").run(g, id), of = (id) => db.prepare("SELECT game FROM shares WHERE id = ?").get(id).game;
  put(ids[0], "SCP Secret Laboratory"); put(ids[1], "SCP: Secret Laboratory"); put(ids[2], "???"); put(hidden, "SCP Secret Laboratory");
  // a new clip takes the name there is; the clip itself can correct its own
  assert.equal(await knownGame(env, "scp secret laboratory"), "SCP: Secret Laboratory");
  assert.equal(await knownGame(env, "SCP - Secret Laboratory", ids[1]), "SCP Secret Laboratory");
  assert.equal(await oneNameEach(env), 1);
  assert.deepEqual([of(ids[0]), of(ids[1]), of(ids[2])], ["SCP: Secret Laboratory", "SCP: Secret Laboratory", "???"]);
  if (hidden) assert.equal(of(hidden), "SCP Secret Laboratory");
  assert.equal(await oneNameEach(env), 0, "nothing left to do");
  // an old link opens the game as it's written now
  assert.equal(await pageGame(env, "SCP Secret Laboratory"), "SCP: Secret Laboratory");
  assert.equal(await pageGame(env, "SCP: Secret Laboratory"), "SCP: Secret Laboratory");
  assert.equal(await pageGame(env, "A game nobody has"), "A game nobody has");
  assert.equal(await pageGame(env, ""), "");
});
