// The Translator badge says which language: the admin gives it with one, giving it again with another changes only the
// language, and without one the box keeps its usual line. Other badges given by hand never take a language.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { BADGE_TABLES, badgeSet, badgesOf } from "../src/badges.js";
import { COIN_TABLES } from "../src/coinpay.js";
import { TIP_TABLES } from "../src/tip.js";

function env() {
  const sql = new DatabaseSync(":memory:");
  const P = (q, a = []) => ({ bind: (...b) => P(q, b), first: async () => sql.prepare(q).get(...a) || null, all: async () => ({ results: sql.prepare(q).all(...a) }), run: async () => sql.prepare(q).run(...a) });
  for (const t of [...BADGE_TABLES, ...COIN_TABLES, ...TIP_TABLES]) sql.exec(t);
  sql.exec("CREATE TABLE profiles (user_id TEXT, handle TEXT)");
  sql.exec("INSERT INTO profiles VALUES ('u1', 'ann')");
  return { DB: { prepare: (q) => P(q) } };
}
const sup = { on: false, since: 0, early: false, years: 0 };
const box = async (e, id) => (await badgesOf(e, { user_id: "u1", created: Date.UTC(2027, 5, 1) / 1000 }, sup)).find((b) => b.id === id);

test("the Translator badge carries its language", async () => {
  const e = env();
  assert.deepEqual(await badgeSet(e, { handle: "@ann", badge: "translator", note: "  Danish " }), { ok: true });
  assert.equal((await box(e, "translator")).about, "Helped put Echo in Danish");
  // given again without a language: the language stays; with one: it changes
  await badgeSet(e, { handle: "ann", badge: "translator" });
  assert.equal((await box(e, "translator")).about, "Helped put Echo in Danish");
  await badgeSet(e, { handle: "ann", badge: "translator", note: "Faroese" });
  assert.equal((await box(e, "translator")).about, "Helped put Echo in Faroese");
  // taken away and given without one: the usual line
  await badgeSet(e, { handle: "ann", badge: "translator", on: false });
  assert.equal(await box(e, "translator"), undefined);
  await badgeSet(e, { handle: "ann", badge: "translator" });
  assert.equal((await box(e, "translator")).about, "Helped put Echo in another language");
});

test("other badges never take a language", async () => {
  const e = env();
  await badgeSet(e, { handle: "ann", badge: "tester", note: "Danish" });
  assert.doesNotMatch((await box(e, "tester")).about, /Danish/);
});
