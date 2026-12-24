// Support tickets on the admin page: only for the admin, what the Discord bot says is passed on, and a bot that isn't there is said.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { ticketRoutes } from "../src/tickets.js";

const logged = [];
const R = ticketRoutes({
  adminDenied: async (req) => (req.admin ? null : new Response("no", { status: 403 })),
  body: async (req) => req.b,
  json: (o) => new Response(JSON.stringify(o)),
  fail: (m, status = 400) => new Response(JSON.stringify({ error: m }), { status }),
  log: async (env, ...a) => { logged.push(a); },
});
const get = (env, q = "", admin = true) => R["GET /admin/tickets"]({ admin }, env, new URL("https://x/admin/tickets" + q));
const post = (env, b, admin = true) => R["POST /admin/tickets"]({ admin, b }, env);
// the bot's side: 60 tickets, number 7 is still open
function bot() {
  const calls = [];
  return { calls, TICKETS: {
    list: async (o) => { calls.push(["list", o]); const from = o.before ? o.before - 1 : 60; return Array.from({ length: Math.min(from, o.limit) }, (_, i) => ({ id: from - i })); },
    link: async (id) => { calls.push(["link", id]); return id === 7 ? { ok: false, error: "This ticket is still open." } : { ok: true, url: `https://tickets.example/o/${id}` }; },
    storage: async () => { calls.push(["storage"]); return { pictures: { n: 80, bytes: 1e8 }, videos: { n: 12, bytes: 4e8 }, rest: { n: 9, bytes: 3e6 }, more: false, secret: 1 }; },
    remove: async (id) => { calls.push(["remove", id]); return id === 7 ? { ok: false, error: "This ticket is still open." } : { ok: true }; },
  } };
}

test("nobody but the admin gets near the bot", async () => {
  const env = bot();
  assert.equal((await get(env, "", false)).status, 403);
  for (const act of ["link", "delete"]) assert.equal((await post(env, { id: 3, act }, false)).status, 403);
  assert.deepEqual(env.calls, []);
});

test("fifty at a time, and the next page goes on where the last one ended", async () => {
  const env = bot(), one = await (await get(env)).json();
  assert.equal(one.list.length, 50); assert.equal(one.more, true); assert.equal(one.list[49].id, 11);
  const two = await (await get(env, "?before=11")).json();
  assert.deepEqual(two.list.map((t) => t.id), [10, 9, 8, 7, 6, 5, 4, 3, 2, 1]); assert.equal(two.more, false);
  await get(env, "?before=1;drop"); assert.equal(env.calls[2][1].before, 0);
});

test("the room the files take comes apart from the list, for the admin only", async () => {
  const env = bot();
  assert.equal((await get(env, "?room=1", false)).status, 403); assert.deepEqual(env.calls, []);
  assert.deepEqual(await (await get(env, "?room=1")).json(), { pictures: { n: 80, bytes: 1e8 }, videos: { n: 12, bytes: 4e8 }, rest: { n: 9, bytes: 3e6 }, more: false });
  await get(env); assert.deepEqual(env.calls.map((c) => c[0]), ["storage", "list"], "the list doesn't wait for the count");
  // a bot from before it could count, and one that isn't there
  for (const e of [{ TICKETS: { list: async () => [] } }, { TICKETS: { storage: async () => null } }, {}]) assert.equal((await get(e, "?room=1")).status, 502);
});

test("a link comes back, deleting is written down, and the bot's no is passed on", async () => {
  const env = bot(); logged.length = 0;
  assert.deepEqual(await (await post(env, { id: 3, act: "link" })).json(), { url: "https://tickets.example/o/3" });
  assert.deepEqual(logged, [], "looking isn't deleting");
  assert.deepEqual(await (await post(env, { id: "3", act: "delete" })).json(), { ok: true });
  assert.deepEqual(logged, [["admin", "deleted ticket transcript", "ticket 3"]]);
  for (const act of ["link", "delete"]) { const r = await post(env, { id: 7, act }); assert.equal(r.status, 409); assert.match((await r.json()).error, /still open/); }
  assert.equal(logged.length, 1);
  const n = env.calls.length;
  for (const b of [null, {}, { id: 3 }, { id: 3, act: "list" }, { id: 0, act: "delete" }, { id: "x", act: "delete" }, { id: -2, act: "delete" }, { id: 1.5, act: "delete" }]) assert.equal((await post(env, b)).status, 400);
  assert.equal(env.calls.length, n, "nothing of that reached the bot");
});

test("a bot that isn't connected or breaks is an answer, not an error page", async () => {
  const broken = { TICKETS: { list: async () => { throw new Error("gone"); }, link: async () => { throw new Error("gone"); }, remove: async () => { throw new Error("gone"); } } };
  logged.length = 0;
  for (const env of [{}, broken]) for (const r of [await get(env), await post(env, { id: 1, act: "link" }), await post(env, { id: 1, act: "delete" })]) {
    assert.equal(r.status, 502); assert.match((await r.json()).error, /bot didn't answer/);
  }
  assert.deepEqual(logged, []);
});

// the page's own part, with stand-ins for what admin.js brings
const page = readFileSync(new URL("../site/admin-pages.js", import.meta.url), "utf8");
const part = page.slice(page.indexOf("const TK = {"));
const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const { tkRow, tkLoad, tkAct, tkRoom, tkSpace, TK } = new Function("esc", "PPL", "ago", "day", "$", "fetch", "auth", "API", "confirm", "window", "gb", `${part}; return { tkRow, tkLoad, tkAct, tkRoom, tkSpace, TK };`)(
  esc, { list: [{ did: "42", handle: "kim", email: "k@example.invalid" }] }, (t) => "at " + t, (t) => "day " + t, () => null, (...a) => globalThis.tkFetch(...a), () => ({}), "", () => true, { open: () => globalThis.tkTab }, (b) => b / 1e6 + " MB");
TK.roomAt = Date.now(); // the count has a test of its own

test("what people wrote is never code on the page", () => {
  const bad = '<img src=x onerror=alert(1)>"';
  const all = ["ready", "open", "waiting", "deleted"].map((state) => tkRow({ id: 1, title: bad, user: bad, user_id: "1", state, taken_by: bad, closed_by: bad, reason: bad, closed_at: 5 })).join("");
  assert.doesNotMatch(all, /<img/); assert.match(all, /&lt;img/);
});

test("each state shows what can be done with it", () => {
  const row = (o) => tkRow({ id: 4, title: "Help", user: "Kim", user_id: "42", opened_at: 1, closed_at: 2, closed_by: "Sam", reason: "", ...o });
  const ready = row({ state: "ready", keep_until: 9 });
  assert.match(ready, /data-tk="link"/); assert.match(ready, /data-tk="delete"/); assert.match(ready, /kept until day 9/); assert.match(ready, /Sam/);
  assert.match(ready, /data-pe="k@example.invalid">@kim/, "their Echo account");
  for (const state of ["open", "waiting", "deleted"]) assert.doesNotMatch(row({ state }), /data-tk=/, state);
  assert.doesNotMatch(row({ state: "open" }), /undefined|taken|nobody/, "nobody takes a ticket, whoever answers it answers");
  assert.match(row({ state: "ready", closed_by: "" }), /not recorded/, "the two first tickets");
});

test("the count is one line, asked for once in ten minutes, and again after no answer", async () => {
  const r = { pictures: { n: 1200, bytes: 1e8 }, videos: { n: 12, bytes: 4e8 }, rest: { n: 9, bytes: 3e6 }, more: false };
  assert.equal(tkSpace(r), "503 MB in all. Pictures: 1,200 (100 MB), videos: 12 (400 MB), texts: 9 (3 MB).");
  assert.match(tkSpace({ ...r, more: true }), /^At least 503 MB/); assert.equal(tkSpace(null), "");
  assert.doesNotMatch(tkSpace({ ...r, videos: { n: "<img>", bytes: "<img>" } }), /</);
  let n = 0, ok = false; globalThis.tkFetch = async (u) => { assert.match(u, /room=1$/); n++; return { ok, status: 502, json: async () => (ok ? r : { error: "away" }) }; };
  TK.roomAt = 0; await tkRoom(); assert.equal(TK.room, null); ok = true;
  await tkRoom(); await tkRoom(); assert.equal(n, 2); assert.equal(TK.room.videos.n, 12);
  delete globalThis.tkFetch;
});

test("a refresh keeps the older ones that were loaded", async () => {
  const list = (from, n) => Array.from({ length: n }, (_, i) => ({ id: from - i }));
  globalThis.tkFetch = async (u) => { const b = +(u.split("before=")[1] || 121), l = list(b - 1, Math.min(50, b - 1)); return { ok: true, json: async () => ({ list: l, more: b - 1 > 50 }) }; };
  await tkLoad(); await tkLoad(true);
  assert.equal(TK.list.length, 100); assert.equal(TK.more, true);
  TK.at = 0; await tkLoad();
  assert.deepEqual([TK.list.length, TK.list[0].id, TK.list[99].id, TK.more], [100, 120, 21, true]);
  await tkLoad(true);
  assert.deepEqual([TK.list.length, TK.more], [120, false]);
  delete globalThis.tkFetch;
});

test("a second click on Show 50 more lists nothing twice, and a deleted one stays deleted", async () => {
  const answers = []; let n = 0;
  globalThis.tkFetch = (u, o) => (o.method === "POST" ? Promise.resolve({ ok: true, json: async () => ({ ok: true }) }) : (n++, new Promise((go) => answers.push((l, more) => go({ ok: true, json: async () => ({ list: l, more }) })))));
  Object.assign(TK, { list: [{ id: 9, state: "ready" }, { id: 8, state: "ready" }], more: true, at: Date.now() });
  const both = [tkLoad(true), tkLoad(true)]; assert.equal(n, 1);
  answers[0]([{ id: 7, state: "ready" }, { id: 6, state: "ready" }], false); await Promise.all(both);
  assert.deepEqual(TK.list.map((t) => t.id), [9, 8, 7, 6]); assert.equal(TK.busy, false);
  // the list was asked for before the delete and comes after it
  TK.at = 0; const late = tkLoad();
  await tkAct({ dataset: { tk: "delete", id: "8" } });
  assert.equal(TK.list[1].state, "deleted");
  answers[1]([{ id: 9, state: "ready" }, { id: 8, state: "ready" }], true); await late;
  assert.equal(TK.list.find((t) => t.id === 8).state, "deleted");
  delete globalThis.tkFetch;
});

test("the new tab is sent on or closed, also when the page shows something else by then", async () => {
  for (const [ok, x, want] of [[true, { url: "https://tickets.example/o/1" }, "https://tickets.example/o/1"], [false, { error: "gone" }, "closed"], [true, { url: "javascript:alert(1)" }, "closed"]]) {
    let got = ""; globalThis.tkTab = { close: () => { got = "closed"; }, location: { replace: (u) => { got = u; } } };
    globalThis.tkFetch = async () => ({ ok, status: 409, json: async () => x });
    TK.list = [{ id: 1, state: "ready" }]; await tkAct({ dataset: { tk: "link", id: "1" } });
    assert.equal(got, want);
  }
  delete globalThis.tkFetch; delete globalThis.tkTab;
});
