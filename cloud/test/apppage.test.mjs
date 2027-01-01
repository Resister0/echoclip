// Profiles for Echo (GET /app/page): the list, its look and what an older Echo gets. The first test guards the two drawings:
// a look field that changes the website's page has to change Echo's record too.
import test from "node:test";
import assert from "node:assert/strict";
import { FIVE, handleOf, testSite } from "./testsite.mjs";

const { SCHEMA, DEFAULT, pictureCss, themeStyle, BOX_KEYS } = await import("../src/theme.js");
const { appLook, NOT_IN_ECHO } = await import("../src/applook.js");
const { cleanBox, forEcho, KINDS } = await import("../src/parts.js");
const { DRAW } = await import("../src/profilepage.js");
const { together } = await import("../src/together.js");

// one server for all tests: it makes its tables once per run
const site = await testSite();
const COLS = ["#13a0b4", "#c81e5a"], copy = (o) => JSON.parse(JSON.stringify(o));
const look = (theme, x = {}) => ({ color: "#7c5cff", color2: "", pro: true, theme, bg: "/u/a/bg?v=1", bgType: "image/webp", bgStill: "", banner: "", boxPics: {}, ...x });
/// other values a field can have than the one it has now
const others = ([kind, a], v) => (kind === "c" ? COLS : kind === "n" ? [a[0], a[1], Math.round((a[0] + a[1]) / 2)] : kind === "p" ? a : [true, false]).filter((x) => x !== v);

// 23 Dec 2026: on a page without a background picture a header with a colour of its own was a flat block with cut edges
test("a header with its own colour is a whole card with and without a background picture, in Echo too", () => {
  const t = copy(DEFAULT); t.head.panel = "#091528"; t.box.gs = 40;
  for (const bg of ["", "/u/a/bg?v=1"]) {
    const css = pictureCss(bg, "") + themeStyle(look(t, { bg })), head = appLook(look(t, { bg })).head;
    assert.match(css, /\.hcard\{[^}]*border-radius:20px;padding:10px/, `corners and padding, picture: ${!!bg}`);
    assert.match(css, /(?<!bgclip\) )main \.hcard\{box-shadow:/, `glow, picture: ${!!bg}`);
    assert.ok(head.card && head.edge && head.glow, `Echo, picture: ${!!bg}`);
  }
  const plain = copy(DEFAULT); plain.box.panel = "#091528";
  assert.doesNotMatch(themeStyle(look(plain, { bg: "" })), /\.hcard\{[^}]*padding/, "no colour of its own and no picture: no card");
});

test("every look field that changes the site's page changes Echo's record", () => {
  // looks to start from: plain, and one with everything on, so fields that need another one first count too
  const full = copy(DEFAULT);
  Object.assign(full.name, { style: "grad", glow: 40 }); Object.assign(full.av, { frame: "ring", glow: 40, turn: true });
  Object.assign(full.box, { gs: 30, border: "#224466", panel: "#101820", alpha: 80 }); Object.assign(full.col, { alpha: 40 }); Object.assign(full.head, { panel: "#101010", alpha: 60 });
  Object.assign(full.page, { full: true }); full.boxes = { note: { panel: "#331122", gs: 20, border: "#aa3355" } };
  const missing = [];
  for (const [name, fields] of Object.entries(SCHEMA)) for (const [f, how] of Object.entries(fields)) {
    if (NOT_IN_ECHO[`${name}.${f}`]) continue;
    let css = false, app = false;
    for (const from of [DEFAULT, full]) for (const bg of ["/u/a/bg?v=1", ""]) for (const v of others(how, from[name][f])) {
      const t = copy(from); t[name][f] = v;
      if (themeStyle(look(t, { bg })) === themeStyle(look(from, { bg }))) continue;
      css = true;
      if (JSON.stringify(appLook(look(t, { bg }))) !== JSON.stringify(appLook(look(from, { bg })))) app = true;
    }
    if (css && !app) missing.push(`${name}.${f}`);
  }
  assert.deepEqual(missing, []);
});

test("each box's own look reaches Echo", () => {
  for (const f of Object.keys(SCHEMA.box)) for (const v of others(SCHEMA.box[f], undefined).slice(-1)) {
    const t = copy(DEFAULT); t.boxes = { [BOX_KEYS[0]]: { [f]: v } };
    const l = appLook(look(t));
    if (themeStyle(look(t)) !== themeStyle(look(DEFAULT))) assert.notDeepEqual(l.boxes[BOX_KEYS[0]], l.box, f);
  }
});

const VALUE = new RegExp(`^(#[0-9a-f]{6}([0-9a-f]{2})?|/u/[^"')\\s]+|${SCHEMA.av.frame[1].join("|")})$`, "i");
test("colours and numbers only: nothing Echo would have to work out", () => {
  const walk = (o, at) => { for (const [k, v] of Object.entries(o)) {
    if (v && typeof v === "object") walk(v, `${at}.${k}`);
    else if (typeof v === "string" && v && !VALUE.test(v)) assert.fail(`${at}.${k} = ${v}`);
    else if (typeof v === "number") assert.ok(Number.isFinite(v), `${at}.${k}`);
  } };
  walk(appLook(look(DEFAULT)), "look");
  for (const frame of SCHEMA.av.frame[1]) { const t = copy(DEFAULT); t.av.frame = frame; t.av.glow = 50; walk(appLook(look(t, { color2: "#22e4ff" })), frame); }
});

test("GET /app/page: the five test profiles", async () => {
  for (const k of FIVE) {
    const r = await site.get(`/app/page?u=${handleOf(k)}`), text = await r.text(), j = JSON.parse(text);
    assert.equal(r.status, 200, k);
    assert.equal(j.parts[0].k, "head");
    for (const p of j.parts) assert.ok(KINDS[p.k], p.k);
    assert.ok(text.length < 60_000, `${k}: ${text.length} bytes`);
    // nothing about the account behind it
    assert.ok(!/@example\.com|user_id|"key"|polar|"email"/.test(text), k);
  }
  const all = JSON.parse(await (await site.get(`/app/page?u=${handleOf("everything")}`)).text());
  assert.ok(all.parts.length >= 8);
  const page = JSON.parse(await (await site.get(`/app/page?u=${handleOf("everything")}&part=clips&g=Minecraft`)).text());
  assert.deepEqual(page.parts.map((p) => p.k), ["clips"]);
  assert.ok(page.parts[0].clips.length > 0 && page.parts[0].clips.every((c) => c.game === "Minecraft"));
});

// 24 Dec 2026: with the newest clip featured, the one after it was called "Newest clip", and in the order "Oldest" the oldest one was
test("the clip beside the featured one is what its label says", async () => {
  const id = site.db.prepare("SELECT user_id FROM profiles WHERE handle = ?").get(handleOf("empty")).user_id, NOW = Math.floor(Date.now() / 1000);
  const was = site.db.prepare("SELECT cases, featured FROM profiles WHERE user_id = ?").get(id);
  const clips = (...l) => { site.db.prepare("DELETE FROM shares WHERE user_id = ?").run(id); for (const [c, days, views, likes] of l) site.db.prepare("INSERT INTO shares (id, user_id, key, title, created, public_at, expires, public, views, likes) VALUES (?,?,?,?,?,?,0,1,?,?)").run(c, id, `u/${id}/${c}.mp4`, c, NOW - days * 86400, NOW - days * 86400, views, likes); };
  const side = async (featured, sort = "new") => {
    site.db.prepare("UPDATE profiles SET cases = '', featured = ? WHERE user_id = ?").run(featured, id);
    const f = JSON.parse(await (await site.get(`/app/page?u=${handleOf("empty")}&s=${sort}`)).text()).parts.find((p) => p.k === "featured");
    return f && f.side ? [f.side.tag, f.side.clip.id] : null;
  };
  try {
    clips(["combo1", 1, 16, 0], ["truck1", 9, 61, 0], ["older1", 20, 5, 0]);
    assert.deepEqual(await side("truck1"), ["newest", "combo1"]);
    assert.deepEqual(await side("combo1"), ["watched", "truck1"], "the newest one is featured");
    for (const s of ["old", "views", "likes"]) assert.deepEqual([await side("truck1", s), await side("combo1", s)], [["newest", "combo1"], ["watched", "truck1"]], `clips in the order ${s}`);
    clips(["combo1", 1, 90, 0], ["truck1", 9, 61, 0]);
    assert.deepEqual(await side("combo1"), ["more", "truck1"], "the newest and the most watched");
    clips(["combo1", 1, 90, 0], ["truck1", 9, 61, 2]);
    assert.deepEqual(await side("combo1"), ["liked", "truck1"]);
    clips(["combo1", 1, 90, 3], ["truck1", 9, 61, 2]);
    assert.deepEqual(await side("combo1"), ["more", "truck1"], "the second most liked isn't the most liked");
    clips(["combo1", 1, 90, 0]);
    assert.equal(await side("combo1"), null, "no other clip");
    const html = await (async () => { clips(["combo1", 1, 16, 0], ["truck1", 9, 61, 0]); await side("combo1"); return (await site.get(`/u/${handleOf("empty")}`)).text(); })();
    assert.match(html, /<em>Most watched clip<\/em>/);
  } finally { clips(); site.db.prepare("UPDATE profiles SET cases = ?, featured = ? WHERE user_id = ?").run(was.cases, was.featured, id); }
});

test("nobody, odd names and somebody who's paused get the same answer", async () => {
  const user = site.db.prepare("SELECT user_id FROM profiles WHERE handle = ?").get(handleOf("plain")).user_id;
  site.db.prepare("INSERT INTO suspended (user_id, until, why, hide, who, at) VALUES (?,0,'x',1,'a',1)").run(user);
  for (const u of ["nobody_here", "", "a", "../x", "'; DROP TABLE users", handleOf("plain")]) {
    const r = await site.get(`/app/page?u=${encodeURIComponent(u)}`);
    assert.equal(r.status, 404, u);
    assert.deepEqual(await r.json(), { error: "Nobody has that @name" });
  }
});

test("an older Echo gets a newer kind as a box, or a hint that there's more", () => {
  const kinds = { ...KINDS, stats: { v: 2, box: (p) => ({ title: p.title, rows: [[{ t: "text", text: "K/D", strong: true }, { t: "num", text: "2.1", under: "this week" }]] }) }, globe: { v: 2 } };
  const list = [{ k: "note", text: "hi" }, { k: "stats", title: "Numbers", wide: true }];
  assert.deepEqual(forEcho(list, 2, kinds).parts, list);
  const old = forEcho([...list, { k: "globe" }], 1, kinds);
  assert.equal(old.more, true);
  assert.deepEqual(old.parts.map((p) => p.k), ["note", "box"]);
  assert.equal(old.parts[1].rows[0][1].under, "this week");
  assert.equal(forEcho([{ k: "constructor" }], 9).parts.length, 0);
});

test("a box holds only the pieces and doors on the list", () => {
  const b = cleanBox({ title: "T".repeat(99), rows: [[{ t: "text", text: "a", style: "x" }, { t: "script", text: "b" }], [{ t: "link", text: "c", do: "page", to: "https://evil.example" }, { t: "link", text: "d", do: "run", to: "x" }, { t: "link", text: "e", do: "page", to: "/pricing" }], [{ t: "bar", part: 7 }], [{ t: "pic", clip: "../x" }], "no"] });
  assert.equal(b.title.length, 60);
  assert.deepEqual(b.rows, [[{ t: "text", text: "a" }], [{ t: "link", text: "e", do: "page", to: "/pricing" }], [{ t: "bar", part: 1 }]]);
  assert.match(DRAW.box({ title: "<b>", rows: [[{ t: "text", text: "<i>" }]] }), /&lt;b&gt;.*&lt;i&gt;/s);
});

// One after another these questions were over 20 trips to the database, more than half a second for every page.
test("a page needs few trips to the database", async () => {
  const real = site.env.DB;
  let trips = 0, asked = 0;
  // counted: every question that goes out by itself, and every bundle
  const own = (st) => new Proxy(st, { get: (o, k) => (k === "bind" ? (...v) => own(o.bind(...v)) : ["first", "all", "run"].includes(k) ? (...v) => { if (!inside) { trips++; asked++; } return o[k](...v); } : o[k]) });
  let inside = false;
  site.env.DB = { prepare: (q) => own(real.prepare(q)), exec: (q) => real.exec(q), batch: async (l) => { trips++; asked += l.length; inside = true; try { return await real.batch(l); } finally { inside = false; } } };
  try {
    const r = await site.get(`/app/page?u=${handleOf("everything")}`);
    assert.equal(r.status, 200);
  } finally { site.env.DB = real; }
  assert.ok(asked >= 12, `${asked} questions`);
  assert.ok(trips <= 7, `${asked} questions in ${trips} trips`);
});

test("questions asked together: each gets its own answer, and a bad one only fails itself", async () => {
  const env = together(site.env), q = (s, ...v) => env.DB.prepare(s).bind(...v);
  assert.equal(together(env), env);
  assert.equal(env.ADMIN_KEY, site.env.ADMIN_KEY);
  const [a, none, col, all, bad] = await Promise.all([q("SELECT ? AS n", 1).first(), q("SELECT 1 AS n WHERE 1 = 0").first(), q("SELECT ? AS n", 3).first("n"), q("SELECT 4 AS n UNION SELECT 5").all(),
    q("SELECT * FROM no_such_table").all().catch((e) => String(e.message))]);
  assert.deepEqual([a.n, none, col, all.results.map((r) => r.n)], [1, null, 3, [4, 5]]);
  assert.match(bad, /no such table/);
});

// the arrows next to "Featured clip" on /customize did nothing: the page put it on top whatever the order said (1 Jan 2027)
test("boxes put above the featured clip stand above it, on the site and in Echo", async () => {
  const who = handleOf("everything"), row = () => site.db.prepare("SELECT cases, featured FROM profiles WHERE handle = ?").get(who), was = row();
  const parts = async () => JSON.parse(await (await site.get(`/app/page?u=${who}`)).text()).parts.map((p) => p.k);
  const html = async () => { const t = await (await site.get(`/u/${who}`)).text(), at = (x) => t.indexOf(x); return { feat: at('class="feat'), numbers: at('data-k="numbers"'), note: at('data-k="note"'), clips: at('id="clips"'), none: at("No clips here yet") }; };
  const save = (c, f = was.featured) => site.db.prepare("UPDATE profiles SET cases = ?, featured = ? WHERE handle = ?").run(JSON.stringify(c), f, who);
  try {
    const c = JSON.parse(was.cases), rest = ["numbers", "note", "moments", "setup", "favgame", "toplike"];
    save({ ...c, off: [], order: ["featured", ...rest] });
    const first = await parts();
    assert.deepEqual(first.slice(0, 2), ["head", "featured"]);
    save({ ...c, off: [], order: ["numbers", "note", "featured", ...rest.slice(2)] });
    const l = await parts(), h = await html();
    assert.deepEqual(l.slice(0, 4), ["head", "numbers", "note", "featured"]);
    assert.deepEqual([...l].sort(), [...first].sort(), "nothing lost, nothing twice");
    assert.ok(h.numbers > 0 && h.numbers < h.feat && h.note < h.feat && h.feat < h.clips, JSON.stringify(h));
    // without a featured clip there is nothing to stand above: the boxes stay under the clips
    save({ ...c, off: ["featured"], order: ["numbers", "note", "featured", ...rest.slice(2)] });
    const none = await parts();
    assert.ok(none.indexOf("clips") < none.indexOf("numbers"), none.join());
  } finally { save(JSON.parse(was.cases)); }
});

test("'No clips here yet' doesn't stand under a featured clip", async () => {
  const who = handleOf("empty"), u = site.db.prepare("SELECT user_id AS id FROM profiles WHERE handle = ?").get(who).id, page = async () => (await site.get(`/u/${who}`)).text();
  assert.match(await page(), /No clips here yet/);
  site.db.prepare("INSERT INTO shares (id, user_id, key, created, expires, kind, mime, public) VALUES ('onlylink1', ?, 'u/x/Echo/a.mp4', 1, 0, 'video', 'video/mp4', 0)").run(u);
  site.db.prepare("UPDATE profiles SET featured = 'onlylink1' WHERE user_id = ?").run(u);
  const t = await page();
  site.db.exec("DELETE FROM shares WHERE id = 'onlylink1'"); site.db.prepare("UPDATE profiles SET featured = NULL WHERE user_id = ?").run(u);
  assert.match(t, /onlylink1/);
  assert.doesNotMatch(t, /No clips here yet/);
});
