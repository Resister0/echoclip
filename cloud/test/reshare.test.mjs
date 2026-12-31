// Sharing a clip again and renaming it: neither gets around the word list or the rule that Echo Cloud holds videos.
import test from "node:test";
import assert from "node:assert/strict";
import { signIn, testSite } from "./testsite.mjs";

const S = await testSite(), H = await signIn(S.db, "u4", "echo_u4");
const post = async (path, b) => { const r = await S.get(path, { method: "POST", headers: H, body: JSON.stringify(b) }); return { status: r.status, ...(await r.json()) }; };
S.env.BUCKET.head = async (k) => (k === "u/u4/Echo/a.mp4" ? { size: 9e6, key: k } : null);

test("a clip on the Community page keeps its title when it's shared again under a blocked word", async () => {
  S.db.exec(`INSERT INTO mod_words (word, level, who, at) VALUES ('badword', 'block', 'admin', 1);
    INSERT INTO shares (id, user_id, key, created, title, public) VALUES ('again001', 'u4', 'u/u4/Echo/a.mp4', 1, 'Nice shot', 1)`);
  const title = () => S.db.prepare("SELECT title FROM shares WHERE id = 'again001'").get().title;
  assert.equal((await post("/share", { path: "Echo/a.mp4", title: "a badword clip" })).status, 200, "sharing works anyway");
  assert.equal(title(), "Nice shot");
  assert.equal((await post("/share", { path: "Echo/a.mp4", title: "Even nicer" })).status, 200);
  assert.equal(title(), "Even nicer");
});

test("a video can't be renamed to something else", async () => {
  assert.match((await post("/move", { from: "Echo/a.mp4", to: "Echo/a.html" })).error, /Only videos/);
  assert.equal((await post("/move", { from: "Echo/a.mp4", to: "Echo/b.mp4" })).status, 404, "a good name goes on to the clip itself");
});

test("an edit's page has no second logo over the one in its picture", async () => {
  const logo = async (b) => { assert.equal((await post("/share", { path: "Echo/a.mp4", wm: "link", ...b })).status, 200); return S.db.prepare("SELECT wm FROM shares WHERE id = 'again001'").get().wm; };
  assert.equal(await logo({ title: "Ace 2026-12-29" }), "link");
  assert.equal(await logo({ title: "Ace 2026-12-29 (edit)" }), null);
  assert.equal(await logo({ title: "Ace (edit 2)" }), null);
  assert.equal(await logo({ title: "Montage 2026-12-29" }), null);
  assert.equal(await logo({ title: "Ace (edit)", wm_seen: true }), "link", "exported without a logo: Echo looked in the file");
  assert.equal(await logo({ title: "Ace", wm: "off", wm_seen: true }), null);
});
