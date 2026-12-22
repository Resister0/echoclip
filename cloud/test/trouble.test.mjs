// The server had a problem: somebody in a browser gets a page and never the raw answer, and a page only fails for what it
// is about. A badge, a number or a list that can't be read is left out.
import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";
import { shaky, testSite } from "./testsite.mjs";
import { forget } from "../src/appcommunity.js";
import { AGAIN, trouble } from "../src/trouble.js";

const { get, env, db } = await testSite();
env.DB = shaky(env.DB);
db.prepare("INSERT INTO shares (id, user_id, key, created, expires, public) VALUES ('secret01', 'u2', 'u/u2/Echo/Minecraft/a.mp4', 1764000000, 0, 0)").run();
const HTML = { accept: "text/html,application/xhtml+xml" }, page = (p, o = {}) => get(p, { ...o, headers: { ...HTML, ...(o.headers || {}) } });
const quiet = async (work) => { const log = console.log, said = []; console.log = (...a) => said.push(a.join(" ")); try { return [await work(), said]; } finally { console.log = log; } };
beforeEach(() => { env.DB.calm(); forget(env); });

test("the clip can't be read: a page for a browser, the short answer for everything else", async () => {
  env.DB.shake(/SELECT \* FROM shares WHERE id/);
  const [r, said] = await quiet(() => page("/s/every001"));
  const t = await r.text();
  assert.equal(r.status, 503);
  assert.match(r.headers.get("content-type"), /text\/html/);
  assert.equal(r.headers.get("retry-after"), "2");
  assert.equal(r.headers.get("cache-control"), "no-store");
  assert.match(t, /Couldn't load this page/);
  assert.doesNotMatch(t, /\{"error"/);
  assert.ok(said.some((s) => /^error Error/.test(s) && /index\.js/.test(s)), "the log keeps where it happened");
  // the script stands in the page, so the page's rules must name it
  const nonce = /<script nonce="([^"]+)">/.exec(t)[1];
  assert.ok(r.headers.get("content-security-policy").includes(`script-src 'nonce-${nonce}'`));
  assert.match(t, /<a class="btn p" id="retry" href="">Try again<\/a>/);

  const [j] = await quiet(() => get("/s/every001/talk", { headers: { accept: "*/*" } }));
  assert.equal(j.status, 500);
  assert.deepEqual(await j.json(), { error: "Echo Cloud had a problem - try again" });
});

test("one short-lived error: nobody sees anything of it", async () => {
  env.DB.shake(/SELECT \* FROM shares WHERE id/, "D1_ERROR: internal error; reference = x", 1);
  const [r] = await quiet(() => page("/s/every001"));
  assert.equal(r.status, 200);
  assert.match(await r.text(), /id="talk"/);
});

test("Lasso's address gets a page without Echo's header, other methods the short answer", async () => {
  const r = trouble(new Request("https://sonela.app/s/abcdef12", { headers: HTML })), t = await r.text();
  assert.equal(r.status, 503);
  assert.match(t, /Sonela Lasso/);
  assert.doesNotMatch(t, /Echo/);
  assert.equal(trouble(new Request("https://echoclip.link/x", { method: "POST", headers: HTML })).status, 500);
});

test("the page tries again once by itself, and not over and over", async () => {
  const kept = {}, run = (storage) => {
    let loads = 0; const line = { hidden: true };
    const ctx = { location: { pathname: "/s/a", search: "", reload: () => loads++ }, document: { getElementById: (id) => (id === "again" ? line : {}) }, sessionStorage: storage, setTimeout: (f, ms) => { assert.ok(ms >= 1300 && ms <= 1800); f(); }, Date, Math, Number, String };
    vm.runInNewContext(AGAIN, ctx);
    return [loads, line.hidden];
  };
  const store = { getItem: (k) => kept[k] ?? null, setItem: (k, v) => { kept[k] = v; } };
  assert.deepEqual(run(store), [1, false]);
  assert.deepEqual(run(store), [0, true], "failed again within a minute");
  assert.deepEqual(run({ getItem() { throw new Error("off"); }, setItem() {} }), [0, true], "nowhere to write it down");
});

// everything around the clip, one after another and all together
const AROUND = [/FROM profiles WHERE user_id/, /FROM users WHERE id/, /FROM badges/, /FROM follows/, /FROM game_icons/, /JOIN profiles p ON p\.user_id = s\.user_id/];
test("a clip's page comes without what can't be read around the clip, and isn't kept that way", async () => {
  for (const re of [...AROUND, null]) {
    env.DB.calm(); forget(env);
    for (const x of re ? [re] : AROUND) env.DB.shake(x);
    const [r, said] = await quiet(() => page("/s/every001"));
    assert.equal(r.status, 200, String(re));
    assert.match(await r.text(), /<video/, String(re));
    assert.equal(r.headers.get("cache-control"), "no-store", String(re));
    assert.ok(said.some((s) => s.startsWith("clip page without ")), String(re));
  }
  env.DB.calm();
  const r = await page("/s/every001"), t = await r.text();
  assert.equal(r.headers.get("cache-control"), "public, max-age=60");
  assert.match(t, /More from Mira/);
});

test("a clip only people with the link see is asked for again each time", async () => {
  assert.equal((await page("/s/secret01")).headers.get("cache-control"), "no-cache");
});

test("the Community page needs its clips and nothing else", async () => {
  const whole = await (await page("/clips")).text();
  env.DB.shake(/COUNT\(|FROM comments|FROM game_icons/);
  for (const p of ["/clips", "/clips?game=Minecraft"]) {
    const [r] = await quiet(() => page(p));
    assert.equal(r.status, 200, p);
    assert.equal(r.headers.get("cache-control"), "no-store", p);
    assert.match(await r.text(), /class="cc|\/s\/every/, p);
  }
  assert.match(whole, /\/s\/every/);
  env.DB.calm(); env.DB.shake(/JOIN profiles p ON p\.user_id = s\.user_id/);
  const [bad] = await quiet(() => page("/clips"));
  assert.equal(bad.status, 503);
});

test("a profile comes without the boxes that can't be read, and never shows a number that isn't known as 0", async () => {
  for (const re of [/FROM badges/, /FROM follows/, /FROM pins/, /SUM\(likes\)/, /SUM\(views\)/, /FROM game_icons/, /GROUP BY s\.game/, /FROM supporters/]) {
    env.DB.calm(); forget(env); env.DB.shake(re);
    const [r] = await quiet(() => page("/u/everything"));
    assert.equal(r.status, 200, String(re));
    assert.match(await r.text(), /Mira &amp; &lt;Co&gt;/, String(re));
    assert.equal(r.headers.get("cache-control"), "no-store", String(re));
  }
  env.DB.calm(); env.DB.shake(/FROM follows/);
  const [r] = await quiet(() => get("/app/page?u=everything"));
  const x = await r.json();
  assert.equal(x.parts.find((p) => p.k === "head").counts, null);
  assert.equal(x.left, undefined, "Echo's answer keeps its shape");
  env.DB.calm(); env.DB.shake(/FROM suspended/);
  const [no] = await quiet(() => page("/u/everything"));
  assert.equal(no.status, 503, "whether it may be shown has to be known");
});

test("one clip in Echo comes without its badges, followers or neighbours too", async () => {
  env.DB.shake(/FROM follows|FROM game_icons|FROM badges|FROM supporters/);
  const [r] = await quiet(() => get("/app/clip?id=every001"));
  assert.equal(r.status, 200);
  const { clip } = await r.json();
  assert.deepEqual([clip.fans, clip.icon, clip.marks], [0, "", null]);
  assert.equal(r.headers.get("cache-control"), "no-store");
});
