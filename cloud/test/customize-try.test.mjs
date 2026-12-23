// The Premium looks a free account can try on the Customise page: only the preview shows them, nothing is saved or opened up.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { testSite, signIn } from "./testsite.mjs";
import { cleanTheme, DEFAULT, SCHEMA, themeStyle } from "../src/theme.js";

const theme = cleanTheme({ ...DEFAULT, av: { ...DEFAULT.av, frame: "ring", glow: 60 }, box: { ...DEFAULT.box, gs: 50 }, fx: { ...DEFAULT.fx, pulse: true } });
const plain = (x) => JSON.parse(JSON.stringify(x));

// one server for all tests here: it makes its tables once per process
const s = await testSite(), now = Math.floor(Date.now() / 1000);
async function person(id, paid) {
  s.db.prepare("INSERT INTO users (id, email, created, quota_bytes, age_at) VALUES (?, ?, ?, 0, ?)").run(id, `${id}@example.com`, now, now);
  if (paid) s.db.prepare("UPDATE users SET polar_sub = 'sub_try', plan_until = ? WHERE id = ?").run(now + 9e6, id);
  s.db.prepare("INSERT INTO profiles (user_id, handle, name, color, created, updated) VALUES (?, ?, 'Try', '#7c5cff', ?, ?)").run(id, id, now, now);
  const headers = await signIn(s.db, id);
  return {
    look: async (b) => { const r = await s.get("/profile/look", { method: "POST", headers, body: JSON.stringify(b) }); return { status: r.status, x: await r.json() }; },
    page: async () => (await s.get(`/u/${id}`, { headers: { accept: "text/html" } })).text(),
    row: () => s.db.prepare("SELECT * FROM profiles WHERE user_id = ?").get(id),
  };
}

test("the preview draws the Premium parts only when they're tried, and saves nothing", async () => {
  const p = await person("try_a"), before = JSON.stringify(p.row());
  const off = await p.look({ preview: true, theme, color: "#7c5cff" }), on = await p.look({ preview: true, theme, color: "#7c5cff", try: { bg: true, banner: true } });
  assert.equal(off.x.css, themeStyle({ color: "#7c5cff", color2: null, pro: false, theme, banner: false, bg: false }));
  assert.equal(on.x.css, themeStyle({ color: "#7c5cff", color2: null, pro: true, theme, banner: true, bg: true }));
  assert.notEqual(off.x.css, on.x.css);
  assert.equal(off.x.pictures, undefined);
  assert.match(on.x.pictures, /\.bgclip/); assert.match(on.x.pictures, /\.banner\{background:var\(--cz-banner\)/);
  assert.equal(JSON.stringify(p.row()), before);
});

test("saving with \"try\" doesn't open Premium: the page others see stays as it was", async () => {
  const p = await person("try_b"), css = (h) => /<style id="look-theme">([^<]*)/.exec(h)[1];
  const before = css(await p.page());
  const r = await p.look({ theme, try: { bg: true, banner: true } });
  assert.ok(r.status < 300, JSON.stringify(r.x));
  assert.equal(css(await p.page()), before);
});

test("somebody with Premium gets their own pictures in the preview, whatever \"try\" says", async () => {
  const p = await person("try_c", true);
  const r = await p.look({ preview: true, theme, color: "#7c5cff", try: { bg: true, banner: true } });
  assert.equal(r.x.pictures, undefined);
  assert.equal(r.x.css, themeStyle({ color: "#7c5cff", color2: null, pro: true, theme, banner: false, bg: false }));
});

function box() {
  const c = vm.createContext({ window: {}, document: { getElementById: () => null }, URL });
  vm.runInContext(readFileSync(new URL("../site/customize-try.js", import.meta.url), "utf8"), c);
  return c.window.czTry;
}

test("the switch puts something to see on a look without any, and takes exactly that away again", () => {
  const t = box(), start = cleanTheme(DEFAULT);
  const on = t.flip(start, SCHEMA);
  assert.ok(t.on() && t.used(on)); assert.equal(on.av.frame, "ring");
  assert.deepEqual(plain(t.ask()), { try: { bg: false, banner: false } });
  on.av.frame = "dashed"; on.page.bg = "#112233";
  const off = t.flip(on, SCHEMA);
  assert.deepEqual(plain(off), plain({ ...start, page: { ...start.page, bg: "#112233" } }), "a free colour picked meanwhile stays");
  assert.deepEqual(plain(t.ask()), {});
  assert.equal(t.flip(off, SCHEMA).av.frame, "dashed", "what was picked comes back");
});

test("a look saved with Premium parts is shown as it is", () => {
  const t = box();
  assert.deepEqual(plain(t.flip(theme, SCHEMA)), plain(theme));
});
