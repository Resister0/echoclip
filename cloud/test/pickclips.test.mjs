// The lists a profile is made from (Customise page, Echo Profile, pinned clips) hold clips only: a screenshot shared with
// Lasso is a share too, and stood there with an empty picture and its file's name.
import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { testSite } from "./testsite.mjs";

const S = await testSite(), token = "t".repeat(43), head = { authorization: `Bearer ${token}`, "content-type": "application/json" };
const now = Math.floor(Date.now() / 1000);
S.db.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, 'u2', ?, ?)").run(createHash("sha256").update(token).digest("hex"), now, now);
S.db.prepare("INSERT INTO shares (id, user_id, key, created, expires, kind, mime) VALUES ('shot0001', 'u2', 'u/u2/Lasso/2026/12/20261221-205203-0042.png', ?, 0, 'image', 'image/png')").run(now);
const me = async () => (await S.get("/profile/me", { headers: head })).json();
const pin = (id) => S.get("/profile/pin", { method: "POST", headers: head, body: JSON.stringify({ id, on: true }) });

test("/profile/me lists clips, not screenshots", async () => {
  const ids = (await me()).shares.map((s) => s.id);
  assert.ok(ids.includes("plain001") && ids.includes("plain002"), ids.join());
  assert.ok(!ids.includes("shot0001"), "the screenshot is in the list");
});

test("a screenshot can't be pinned, and one pinned before doesn't show or take a place", async () => {
  assert.equal((await pin("shot0001")).status, 404);
  assert.equal((await pin("plain001")).status, 200);
  S.db.prepare("INSERT INTO pins (user_id, share_id, pos) VALUES ('u2', 'shot0001', 0)").run();
  const page = await (await S.get("/u/plain")).text();
  assert.ok(page.includes("plain001"));
  assert.ok(!page.includes("shot0001"), "the screenshot is on the page");
});

// Echo lists a pinned clip that was taken down since, and its Remove has to work there too
test("a pin comes off, also of a clip a moderator took down", async () => {
  const on = () => S.db.prepare("SELECT COUNT(*) AS n FROM pins WHERE user_id = 'u2' AND share_id = 'plain002'").get().n;
  S.db.exec("INSERT OR IGNORE INTO pins (user_id, share_id, pos) VALUES ('u2', 'plain002', 5); UPDATE shares SET hidden = 1 WHERE id = 'plain002'");
  const set = (v) => S.get("/profile/pin", { method: "POST", headers: head, body: JSON.stringify({ id: "plain002", on: v }) });
  assert.equal((await set(true)).status, 404, "putting one on still asks whether it may");
  assert.equal(on(), 1);
  assert.equal((await set(false)).status, 200);
  assert.equal(on(), 0);
  S.db.exec("UPDATE shares SET hidden = 0 WHERE id = 'plain002'");
});

// The page behind an open dialog stays where it is, and a list that has nothing (more) to scroll hands the wheel to the page.
test("every page with dialogs holds still behind them", () => {
  for (const f of ["echo.css", "admin.html"]) {
    const css = readFileSync(new URL(`../site/${f}`, import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    const m = css.match(/html:has\(dialog:modal\)[^{}]*\{[^}]*overflow:\s*hidden/);
    assert.ok(m, f);
    // inside another rule it would mean "an html inside html" and never apply
    const before = css.slice(f.endsWith(".html") ? css.lastIndexOf("<style", m.index) : 0, m.index);
    assert.equal(before.split("{").length, before.split("}").length, `${f}: the rule stands inside another one`);
  }
});
test("no list on a page swallows the wheel", () => {
  const dir = new URL("../site/", import.meta.url);
  for (const f of readdirSync(dir).filter((n) => /\.(css|js|html)$/.test(n))) assert.doesNotMatch(readFileSync(new URL(f, dir), "utf8"), /overscroll-behavior(-y)?:\s*(contain|none)/, f);
});
