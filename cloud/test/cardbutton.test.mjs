// The button of your own on a share link's Discord card (src/cardbutton.js): when it's there, when it goes, where it stands, and
// which choices the settings take.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";
import { signIn, testSite } from "./testsite.mjs";
import { LINKS } from "../src/look.js";
import { CARD_MAX, cardOf, cardTag } from "../src/linkcard.js";

const site = await testSite(), BOT = { "user-agent": "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)" };
const sql = (q, ...v) => site.db.prepare(q).run(...v), one = (q, ...v) => site.db.prepare(q).get(...v);
const row = one("SELECT s.id, p.user_id FROM shares s JOIN profiles p ON p.user_id = s.user_id WHERE p.handle = 'everything' LIMIT 1"), me = row.user_id;
const cases = one("SELECT cases FROM profiles WHERE user_id = ?", me).cases;
const links = (l) => sql("UPDATE profiles SET cases = ? WHERE user_id = ?", JSON.stringify({ ...JSON.parse(cases), about: { links: l } }), me);
const buttonsIn = (html) => { const m = html.match(/<script id="discord:component-embed" type="application\/json">([^<]*)<\/script>/); return ((JSON.parse(m[1]).component.components.find((x) => x.type === 1) || {}).components || []).map((b) => [b.label, b.url]); };
const card = async () => buttonsIn(await (await site.get(`/s/${row.id}`, { headers: BOT })).text());
const pick = (k) => sql("UPDATE profiles SET cardbtn = ? WHERE user_id = ?", k, me);
const HAS = "Watch on Twitch", words = async () => (await card()).map(([l]) => l);
const plan = (on) => sql("UPDATE users SET plan_until = ?, polar_sub = ? WHERE id = ?", on ? 4000000000 : 0, on ? "sub_1" : null, me);

test("nobody has one until they pick it", async () => {
  assert.equal(one("SELECT cardbtn AS k FROM profiles WHERE user_id = ?", me).k, "");
  assert.deepEqual(await words(), ["Follow Mira & <Co>", "Get Echo"]);
});

test("picked, with a plan and the link on the page: it goes there, in front of Follow", async () => {
  pick("twitch");
  const b = await card();
  assert.deepEqual(b[0], [HAS, "https://twitch.tv/mira"]);
  assert.deepEqual(b.map(([l]) => l), [HAS, "Follow Mira & <Co>", "Get Echo"]);
  links([{ k: "twitch", v: "mira_two" }]);
  assert.equal((await card())[0][1], "https://twitch.tv/mira_two", "another name on the page is another address here");
});

test("it goes with the link and with the plan, and comes back with them", async () => {
  links([{ k: "youtube", v: "mira" }]);
  assert.ok(!(await words()).includes(HAS), "the link is off the page");
  links([{ k: "twitch", v: "mira" }]);
  assert.ok((await words()).includes(HAS));
  plan(false);
  assert.ok(!(await words()).includes(HAS), "the plan is over");
  plan(true);
  assert.ok((await words()).includes(HAS));
  sql("UPDATE profiles SET cases = NULL WHERE user_id = ?", me);
  assert.ok(!(await words()).includes(HAS), "a moderator cleared the page's look");
  links([{ k: "twitch", v: "mira" }, { k: "discord", v: "mira.x" }]);
});

test("not while the account is paused, and not on the basic card", async () => {
  sql("INSERT INTO suspended (user_id, until, why, who, at, hide) VALUES (?, 0, 'x', 'admin', 1, 0)", me);
  assert.deepEqual(await words(), ["Follow Mira & <Co>", "Get Echo"]);
  sql("DELETE FROM suspended");
  assert.ok((await words()).includes(HAS));
  sql("UPDATE profiles SET linkcard = 2 WHERE user_id = ?", me);
  assert.deepEqual(await words(), []);
  sql("UPDATE profiles SET linkcard = 1 WHERE user_id = ?", me);
});

test("something in the column that is no site of ours, or a name without an address, makes no button", async () => {
  for (const k of ["https://x.y", "constructor", "discord", "kick"]) { pick(k); assert.deepEqual(await words(), ["Follow Mira & <Co>", "Get Echo"], k); }
  links([{ k: "constructor", v: "x" }, { k: "twitch", v: "mira" }]); pick("twitch");
  assert.ok((await words()).includes(HAS), "a kept link that is no site of ours is passed over");
  pick("");
});

const C = { title: "combo", about: "took 40 tries", who: "Nova", color: "#e0457b", video: "https://x/v.mp4", picture: "https://x/p.jpg", page: "https://x/u/nova", origin: "https://x", own: { label: HAS, url: "https://twitch.tv/nova" } };
const labels = (c) => cardOf(c).component.components.find((x) => x.type === 1).components.map((b) => b.label);

test("the order: watch the clip, the own button, Follow, Get Echo - never more than Discord's five", () => {
  assert.deepEqual(labels({ ...C, video: "", big: 2e9, watch: "https://x/s/combo" }), ["Watch the clip", HAS, "Follow Nova", "Get Echo"]);
  assert.deepEqual(labels({ ...C, hide: 63 }), [HAS], "with every part of the card taken off");
});

test("a card that is too big loses the description, then the own button, and only then goes itself", () => {
  const size = (t) => new TextEncoder().encode(t.replace(/^<script[^>]*>|<\/script>$/g, "")).length;
  const base = size(cardTag({ ...C, about: "", own: null, picture: "", video: "https://x/" }));
  const fits = (left) => cardTag({ ...C, picture: "", video: `https://x/${"a".repeat(CARD_MAX - base - left)}` });
  const t = [fits(400), fits(85), fits(20), fits(-1)];
  assert.ok(t.every((x) => size(x) <= CARD_MAX));
  assert.deepEqual(t.map((x) => [/took 40/.test(x), x.includes(HAS), /Follow Nova/.test(x)]), [[true, true, true], [false, true, true], [false, false, true], [false, false, false]]);
  assert.equal(t[3], "");
});

test("every site has short words and a safe address, only Discord has none", () => {
  for (const [k, [, , url, label]] of Object.entries(LINKS)) {
    if (k === "discord") { assert.ok(!url && !label); continue; }
    assert.ok(label && label.length <= 20, k);
    assert.match(url("a.b-c_d"), /^https:\/\/[a-z.]+\/\S+$/);
  }
});

test("the settings offer the page's own links, and take nothing else", async () => {
  const h = await signIn(site.db, me), get = async () => (await (await site.get("/my/settings", { headers: h })).json()).profile;
  const save = async (button) => { const r = await site.get("/my/settings", { method: "POST", headers: h, body: JSON.stringify({ button }) }); return [r.status, (await r.json()).profile?.button]; };
  links([{ k: "twitch", v: "mira" }, { k: "twitch", v: "second" }, { k: "discord", v: "mira.x" }, { k: "steam", v: "mira" }]);
  const p = await get();
  assert.equal(p.button, ""); assert.equal(p.mine.pro, true);
  assert.deepEqual(p.mine.buttons, [{ k: "twitch", label: HAS }, { k: "steam", label: "Steam profile" }]);
  assert.deepEqual(await save("twitch"), [200, "twitch"]);
  for (const bad of ["kick", "discord", "https://evil.example", "__proto__", ["twitch"], { k: "twitch" }, 1, true, null]) assert.deepEqual(await save(bad), [400, undefined], JSON.stringify(bad));
  assert.equal((await get()).button, "twitch", "a refused one changes nothing");
  plan(false);
  assert.equal((await get()).mine.pro, false);
  assert.deepEqual(await save("steam"), [400, undefined], "without a plan no new one");
  assert.deepEqual(await save(""), [200, ""], "but it can be taken off");
  plan(true);
});

test("the settings page: the choice and the small drawing, with a plan, without links and without a plan", async () => {
  const h = await signIn(site.db, me), js = readFileSync(new URL("../site/settings.js", import.meta.url), "utf8");
  // the page's script with only as much of a browser as it asks for; gives back what it wrote into the page
  const drawn = async () => {
    const els = {}, el = () => ({ classList: { toggle() { } }, set innerHTML(v) { this.html = v; } });
    const document = { getElementById: (id) => (els[id] ??= el()), querySelectorAll: () => [], querySelector: el };
    vm.runInNewContext(js, { document, window: {}, location: { search: "", hash: "", pathname: "/settings" }, URLSearchParams, setTimeout: () => 0, clearTimeout() { }, console,
      localStorage: { getItem: () => h.authorization.slice(7) }, fetch: (path, o) => site.get(path, o) });
    for (let i = 0; i < 200 && !(els["st-body"] && els["st-body"].html); i++) await new Promise((r) => setTimeout(r, 5));
    const html = els["st-body"].html, box = html.slice(html.indexOf('id="st-cardbox"'), html.indexOf("Who can comment on my clips"));
    const pics = [...box.matchAll(/<div class="lc-btns">(.*?)<\/div>/g)].map((m) => [...m[1].matchAll(/<span>(.*?)<\/span>/g)].map((x) => x[1]));
    return { select: (box.match(/<select id="st-own".*?<\/select>/) || [""])[0], line: (box.match(/<\/label><p class="cz-fine">(.*?)<\/p>/) || [])[1], room: pics[0], pic: pics[1] };
  };
  links([{ k: "twitch", v: "mira" }, { k: "steam", v: "mira" }]); pick("twitch");
  let d = await drawn();
  assert.match(d.select, /^<select id="st-own"><option value="">None<\/option><option value="twitch" selected>Watch on Twitch<\/option><option value="steam">/);
  assert.deepEqual(d.pic, [HAS, "Follow Mira &amp; &lt;Co&gt;", "Get Echo"]);
  pick(""); d = await drawn();
  assert.doesNotMatch(d.select, /selected|disabled/);
  assert.deepEqual([d.pic.length, d.room.length], [2, 3], "none picked: not on the drawing, but its place is kept");
  links([]); d = await drawn();
  assert.match(d.select, / disabled>/); assert.match(d.line, /^Add a link .*href="\/customize"/);
  links([{ k: "twitch", v: "mira" }]); pick("twitch"); plan(false); d = await drawn();
  assert.match(d.select, / disabled>/); assert.match(d.line, /href="\/pricing">Echo Premium<\/a>/);
  assert.ok(!d.pic.includes(HAS));
  plan(true); pick("");
});
