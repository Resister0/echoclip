// The title and description the owner writes for a shared clip.
import { test } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { aboutHtml, cleanAbout, cleanTitle, folderGame, titleOf } from "../src/cliptext.js";
import { setPublic } from "../src/social.js";
import { board, top } from "../src/stage.js";

const esc = (t) => String(t).replace(/</g, "&lt;");
function server(words = []) {
  const db = new DatabaseSync(":memory:");
  db.exec(`CREATE TABLE shares (id TEXT, user_id TEXT, key TEXT, title TEXT, about TEXT, named INTEGER NOT NULL DEFAULT 0, public INTEGER NOT NULL DEFAULT 0, public_at INTEGER NOT NULL DEFAULT 0, talk INTEGER NOT NULL DEFAULT 1, hidden INTEGER NOT NULL DEFAULT 0, gate TEXT, kind TEXT DEFAULT 'clip', expires INTEGER DEFAULT 0, game TEXT);
    CREATE TABLE profiles (user_id TEXT, handle TEXT); CREATE TABLE suspended (user_id TEXT, until INTEGER, why TEXT); CREATE TABLE mod_words (word TEXT, level TEXT);
    CREATE TABLE reports (id INTEGER PRIMARY KEY, kind TEXT, target TEXT, reason TEXT, details TEXT, contact TEXT, created INTEGER, h TEXT);
    INSERT INTO profiles VALUES ('1','mira'); INSERT INTO shares (id, user_id, key, title) VALUES ('clipclip1','1','u/1/Echo/Minecraft/a b.mp4','Minecraft 2026-11-28 01-27-17'), ('clipclip2','2','u/2/Echo/x.mp4','Not mine');`);
  for (const [w, l] of words) db.prepare("INSERT INTO mod_words VALUES (?, ?)").run(w, l);
  const st = (q, v = []) => ({ bind: (...x) => st(q, x), first: async () => db.prepare(q).get(...v) ?? null, all: async () => ({ results: db.prepare(q).all(...v) }), run: async () => db.prepare(q).run(...v) });
  return { db, env: { DB: { prepare: (q) => st(q), batch: async (l) => { for (const s of l) await s.run(); } } }, row: (id) => db.prepare("SELECT * FROM shares WHERE id = ?").get(id) };
}
const me = { id: "1", age_at: 1 }, yes = async () => true, post = (s, b) => setPublic(s.env, me, { id: "clipclip1", ...b }, () => "Minecraft", yes);

test("titles are one line, descriptions keep their lines, both have an end", () => {
  assert.equal(cleanTitle("  Whole\n team \u202egone\u0007 "), "Whole team gone");
  assert.equal(cleanTitle("x".repeat(300)).length, 120);
  assert.equal(cleanAbout("one\r\n\r\n\r\n\r\ntwo  \nthree"), "one\n\ntwo\nthree");
  assert.equal(cleanAbout("y".repeat(900)).length, 500);
  assert.equal(titleOf({ key: "u/1/Echo/Minecraft/a b.mp4" }), "a b");
});

test("a description is text on the page, never markup", () => {
  assert.equal(aboutHtml({ about: "<img src=x onerror=1>\nline two" }, esc), '<p class="abt" data-raw dir="auto">&lt;img src=x onerror=1><br>line two</p>');
  assert.equal(aboutHtml({ about: null }, esc), "");
});

test("posting writes the title and description with it; the same title isn't counted as a new one", async () => {
  const s = server();
  let r = await post(s, { title: "Minecraft 2026-11-28 01-27-17", about: "", public: true });
  assert.equal(r.public, true); assert.equal(s.row("clipclip1").named, 0);
  r = await post(s, { title: "The bridge", about: "It held for a minute" });
  assert.deepEqual([r.title, r.about, r.public], ["The bridge", "It held for a minute", true]);
  assert.ok(s.row("clipclip1").named > 0);
  assert.ok((await post(s, { title: "   " })).error);
  assert.equal(s.row("clipclip1").title, "The bridge");
});

test("only the owner can write, and a clip that was taken down stays as it was", async () => {
  const s = server();
  assert.ok((await setPublic(s.env, me, { id: "clipclip2", title: "mine now" }, () => "", yes)).error);
  assert.equal(s.row("clipclip2").title, "Not mine");
  s.db.exec("UPDATE shares SET hidden = 1 WHERE id = 'clipclip1'");
  assert.ok((await post(s, { about: "hi" })).error);
});

test("the game page and the front page draw without a switch", () => {
  assert.ok(board("Minecraft", null, { n: 1, people: 1, said: 0 }).includes("<h1 data-raw>Minecraft</h1>"));
  assert.ok(top("x").includes("Post a clip"));
});

test("the word list counts for a clip on the Community page, when it's posted and when it's changed later", async () => {
  // the list is kept for a minute inside mod.js, so this one asks the check itself
  const { textOf } = await import("../src/cliptext.js"), row = { title: "a", about: "" }, check = async (t) => (t.includes("badword") ? "no" : "");
  assert.equal((await textOf(row, { about: "a badword here" }, check, 5)).error, "no");
  assert.deepEqual((await textOf(row, { about: "a badword here" }, null, 5)).set, { about: "a badword here" });
  assert.deepEqual((await textOf(row, { title: "b" }, check, 5)).set, { title: "b", named: 5 });
});

test("the game comes from the folder until somebody types one, and one game keeps one spelling", async () => {
  const s = server();
  s.db.exec("INSERT INTO shares (id, user_id, key, title, public, game) VALUES ('clipclip3','2','u/2/Echo/y.mp4','y',1,'Counter-Strike 2')");
  assert.equal((await post(s, { public: true })).game, "Minecraft");
  assert.equal((await post(s, { game: "  counter-strike  2 " })).game, "Counter-Strike 2");
  assert.equal((await post(s, { game: "Some New Game" })).game, "Some New Game");
  // emptied on purpose: no game, not the folder's again
  assert.equal((await post(s, { game: "" })).game, "");
  await post(s, { public: false });
  assert.equal((await post(s, { public: true })).game, "");
});

test("a folder that is a date or Echo's own isn't a game", () => {
  assert.equal(folderGame("u/1/Echo/2026/12/20/Minecraft/a.mp4"), "Minecraft");
  for (const [f, name] of [["Resident Evil 4 on GeForce NOW", "Resident Evil 4"], ["ARC Raiders auf GeForce NOW", "ARC Raiders"], ["GeForce NOW", "GeForce NOW"], ["Now or Never", "Now or Never"]]) assert.equal(folderGame(`u/1/Echo/2026/12/20/${f}/a.mp4`), name);
  for (const f of ["Echo", "2026", "December 2026", ".shared"]) assert.equal(folderGame(`u/1/Echo/${f}/a.mp4`), "", f);
});

test("a clip that's posted without a typed game takes the name the others have", async () => {
  const s = server();
  s.db.exec("UPDATE shares SET public = 1, public_at = 5, game = 'SCP: Secret Laboratory' WHERE id = 'clipclip2'");
  const go = (folder) => setPublic(s.env, me, { id: "clipclip1", public: true }, () => folder, yes);
  assert.equal((await go("SCP Secret Laboratory")).game, "SCP: Secret Laboratory");
  // a game nobody has keeps the folder's name, and what its owner once took out stays out
  s.db.exec("UPDATE shares SET public = 0, game = NULL WHERE id = 'clipclip1'");
  assert.equal((await go("Portal 2")).game, "Portal 2");
  s.db.exec("UPDATE shares SET public = 0, game = '' WHERE id = 'clipclip1'");
  assert.equal((await go("SCP Secret Laboratory")).game, "");
});
