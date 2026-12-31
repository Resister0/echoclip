// The name line in Echo's share menu asks GET /my/linkname: only for Echo Premium, and looking never changes or reports anything.
import test from "node:test";
import assert from "node:assert/strict";
import { signIn, testSite } from "./testsite.mjs";

test("a link's name in Echo: Premium only, free or taken, and what the link is called", async () => {
  const S = await testSite();
  const { id: user } = S.db.prepare("SELECT u.id FROM users u JOIN shares s ON s.user_id = u.id AND s.kind != 'image' AND s.hidden = 0 AND s.expires = 0 LIMIT 1").get();
  const link = S.db.prepare("SELECT id FROM shares WHERE user_id = ? AND kind != 'image' AND hidden = 0 AND expires = 0 LIMIT 1").get(user).id;
  const other = S.db.prepare("SELECT id FROM shares WHERE user_id != ? AND kind != 'image' LIMIT 1").get(user).id;
  S.db.prepare("UPDATE users SET polar_sub = NULL WHERE id = ?").run(user);
  for (const t of ["badges", "mods"]) S.db.prepare(`DELETE FROM ${t} WHERE user_id = ?`).run(user);
  S.db.prepare("UPDATE shares SET slug = NULL WHERE id = ?").run(link);
  S.db.prepare("UPDATE shares SET slug = 'my-taken-one' WHERE id = ?").run(other);
  S.db.prepare("INSERT OR REPLACE INTO mod_words (word, level, who, at) VALUES ('zorblax', 'report', 'x', 1)").run();
  const mine = await signIn(S.db, user);
  const ask = async (q) => { const r = await S.get(`/my/linkname?${new URLSearchParams(q)}`, { headers: mine }); return { status: r.status, ...(await r.json()) }; };
  const save = async (name) => (await S.get("/my/links", { method: "POST", headers: mine, body: JSON.stringify({ id: link, name }) })).status;

  assert.equal((await S.get("/my/linkname?name=trailer")).status, 401, "nobody signed in");
  assert.deepEqual(await ask({ id: link, name: "trailer" }), { status: 200, premium: false, name: "" }, "without Premium it says nothing about a new name");
  assert.equal(await save("trailer"), 402, "and saving is refused whatever the app shows");

  S.db.prepare("UPDATE users SET polar_sub = 'gift:x' WHERE id = ?").run(user);
  assert.deepEqual(await ask({}), { status: 200, premium: true, name: "" });
  assert.deepEqual(await ask({ name: "My  Trailer" }), { status: 200, premium: true, name: "", want: "my-trailer", free: true, taken: false, why: "" });
  assert.deepEqual([(await ask({ name: "my-taken-one" })).taken, (await ask({ name: "admin" })).free, (await ask({ name: "ab" })).free, (await ask({ name: link })).taken], [true, false, false, true]);
  assert.equal((await ask({ id: other })).name, "", "somebody else's link isn't told");
  assert.equal(S.db.prepare("SELECT slug FROM shares WHERE id = ?").get(link).slug, null, "asking saves nothing");

  assert.equal(await save("my-trailer"), 200);
  assert.deepEqual(await ask({ id: link, name: "my-trailer" }), { status: 200, premium: true, name: "my-trailer" }, "its own name isn't taken");

  // a word that is only reported: typing it reports nobody
  const reports = () => S.db.prepare("SELECT COUNT(*) AS n FROM reports").get().n, before = reports();
  assert.equal((await ask({ id: link, name: "zorblax" })).free, true);
  assert.equal(reports(), before);
  assert.equal(await save("zorblax"), 200);
  assert.equal(reports(), before + 1, "saving it does");
  assert.equal(await save("my-trailer"), 200);

  // the plan is over: the name stays, a new one isn't given and the app shows no line
  S.db.prepare("UPDATE users SET polar_sub = NULL WHERE id = ?").run(user);
  assert.deepEqual(await ask({ id: link, name: "another-name" }), { status: 200, premium: false, name: "my-trailer" }, "Echo still copies the link with it");
  assert.equal(await save("another-name"), 402);
  assert.equal(S.db.prepare("SELECT slug FROM shares WHERE id = ?").get(link).slug, "my-trailer");
});
