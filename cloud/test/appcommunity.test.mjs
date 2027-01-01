// The Community pages for Echo: which clips and games get in, their order, and what only the signed-in person sees.
import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { testSite } from "./testsite.mjs";

const { isGame, onePerPerson, spread, busiest } = await import("../src/ranks.js");
const NOW = Math.floor(Date.now() / 1000), DAY = 86400;
const { forget } = await import("../src/appcommunity.js");
// one server for all tests (it makes its tables once per run); its clips are from the last days, and somebody is signed in as u2
const S = await testSite(), token = "ec_" + "b".repeat(64);
S.db.exec(`UPDATE shares SET public_at = ${NOW} - (1764000000 - public_at) / 8`);
S.db.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, 'u2', ?, ?)").run(createHash("sha256").update(token).digest("hex"), NOW, NOW);
S.json = async (p, auth) => { const r = await S.get(p, auth ? { headers: { authorization: `Bearer ${token}` } } : {}); return { status: r.status, cache: r.headers.get("cache-control"), v: await r.json() }; };
S.db.exec("SAVEPOINT start");
/// the same server as it was at the start, whatever the last test changed
const site = () => { S.db.exec("ROLLBACK TO start"); forget(S.env); return S; };
const ids = (l) => l.map((c) => c.id);

test("a name is a game with an icon or two people behind it, not with one person's folder", () => {
  assert.ok(isGame({ icon: "abc", people: 1 }) && isGame({ icon: "", people: 2 }));
  assert.ok(!isGame({ icon: null, people: 1 }) && !isGame({ icon: "" }));
});

test("the week's best: one place per person as long as there are others", () => {
  const r = (id, handle) => ({ id, handle });
  assert.deepEqual(ids(onePerPerson([r(1, "a"), r(2, "a"), r(3, "b"), r(4, "a"), r(5, "c")])), [1, 3, 5, 2, 4]);
  assert.deepEqual(ids(onePerPerson([r(1, "a"), r(2, "a")])), [1, 2]);
});

test("New: at most two in a row from one person, nothing lost, order kept otherwise", () => {
  const l = ["a", "a", "a", "a", "b", "c", "c"].map((h, i) => ({ id: i, handle: h })), out = spread(l);
  assert.deepEqual([...ids(out)].sort(), ids(l));
  assert.deepEqual(ids(out).slice(0, 4), [0, 1, 4, 2]);
  assert.deepEqual(ids(spread(l.slice(0, 4))), [0, 1, 2, 3]);
  assert.deepEqual(spread([]), []);
});

test("the busiest game is the one with more people, not more clips", () => {
  const g = [{ game: "one person", wpeople: 1, week: 30, n: 30 }, { game: "three people", wpeople: 3, week: 3, n: 3 }].sort(busiest);
  assert.equal(g[0].game, "three people");
});

test("the front list: three best by different people, the games, and a folder name of one person stays out of the games", async () => {
  const s = await site(), { v, cache } = await s.json("/app/community");
  assert.equal(new Set(v.best.map((c) => c.by.h)).size, 3);
  assert.ok(v.ranked);
  const names = v.games.map((g) => g.name);
  assert.ok(names.includes("Counter-Strike 2") && names.includes("Rocket League"));   // an icon; two people
  assert.ok(!names.includes("Anno 1800"));
  assert.ok(ids(v.fresh).concat(ids(v.best)).some((id) => id.startsWith("germa")));   // its clips still show
  assert.ok(!ids(v.fresh).some((id) => ids(v.best).includes(id)));
  assert.match(cache, /max-age=60/);
  const g = v.games.find((x) => x.name === "Counter-Strike 2");
  assert.match(g.icon, /^\/g\/[0-9a-f]{64}\.png$/);
  assert.ok(g.at.length === g.n && g.at.every((t, i) => !i || t <= g.at[i - 1]));
});

test("private, hidden, expired and password clips are in no answer", async () => {
  const s = await site();
  s.db.exec(`UPDATE shares SET public = 0 WHERE id = 'every001'; UPDATE shares SET hidden = 1 WHERE id = 'every002'; UPDATE shares SET expires = ${NOW - 5} WHERE id = 'every003'; UPDATE shares SET gate = 'x' WHERE id = 'every004'; UPDATE shares SET public = -1 WHERE id = 'every005'`);
  s.db.exec("INSERT INTO follows (follower, followee, created) SELECT 'u2', 'u3', 1 WHERE NOT EXISTS (SELECT 1 FROM follows WHERE follower = 'u2' AND followee = 'u3')");
  const paths = ["/app/community", "/app/community/clips?list=new", "/app/community/clips?list=month", "/app/community/clips?list=top", "/app/community/clips?list=game&game=Rocket%20League", "/app/community/clips?list=game&game=Minecraft", "/app/community/find?q=Clip", "/app/clip?id=every006"];
  for (const p of [...paths, "/app/community/me"]) {
    const { status, v } = await s.json(p, p.endsWith("/me")), t = JSON.stringify(v);
    assert.equal(status, 200, p);
    for (const id of ["every001", "every002", "every003", "every004", "every005"]) assert.ok(!t.includes(id), `${id} in ${p}`);
  }
  // on nobody's page either
  s.db.exec("DELETE FROM pins; UPDATE profiles SET featured = NULL, cases = NULL");
  for (const id of ["every001", "every002", "every003", "every004", "every005", "x", ""]) assert.equal((await s.json(`/app/clip?id=${id}`)).status, 404, id);
});

// a pinned clip said "isn't on the Community page any more" in Echo when it only had a link (1 Jan 2027)
test("a clip with only a link plays in Echo when it stands on its owner's page, and no other one does", async () => {
  const s = await site(), id = "every001", owner = s.db.prepare("SELECT user_id AS u FROM shares WHERE id = ?").get(id).u, ask = () => s.json(`/app/clip?id=${id}`);
  assert.equal((await ask()).v.clip.public, true, "posted to Community");
  s.db.exec(`DELETE FROM pins; UPDATE profiles SET featured = NULL, cases = NULL; UPDATE shares SET public = 0, public_at = 0 WHERE id = '${id}'`);
  const off = () => { s.db.exec("DELETE FROM pins; UPDATE profiles SET featured = NULL, cases = NULL"); forget(s.env); };
  const ways = { pinned: () => s.db.prepare("INSERT INTO pins (user_id, share_id, pos) VALUES (?, ?, 1)").run(owner, id),
    featured: () => s.db.prepare("UPDATE profiles SET featured = ? WHERE user_id = ?").run(id, owner),
    "a best moment": () => s.db.prepare("UPDATE profiles SET cases = ? WHERE user_id = ?").run(JSON.stringify({ moments: [{ id, label: "Ace" }] }), owner) };
  for (const [how, put] of Object.entries(ways)) {
    off(); assert.equal((await ask()).status, 404, `not ${how}`);
    put(); forget(s.env);
    const { status, v } = await ask();
    assert.deepEqual([status, v.clip?.id, v.clip?.public], [200, id, false], how);
    assert.ok(v.clip.at > 1e9, "never posted: the day its link was made, not 1970");
  }
  // somebody else's pin says nothing about it
  off(); s.db.prepare("INSERT INTO pins (user_id, share_id, pos) VALUES ('someone_else', ?, 1)").run(id);
  assert.equal((await ask()).status, 404, "pinned by somebody it doesn't belong to");
  for (const no of ["hidden = 1", "gate = 'x'", `expires = ${NOW - 5}`, "public = -1", "kind = 'image'"]) {
    const t = await site();
    t.db.exec(`UPDATE shares SET public = 0 WHERE id = '${id}'; INSERT OR IGNORE INTO pins (user_id, share_id, pos) VALUES ('${owner}', '${id}', 1); UPDATE shares SET ${no} WHERE id = '${id}'`);
    assert.equal((await t.json(`/app/clip?id=${id}`)).status, 404, no);
  }
});

test("looking at the lists or opening a clip's data counts no view", async () => {
  const s = await site(), views = () => s.db.prepare("SELECT SUM(views) AS n FROM shares").get().n, was = views();
  for (const p of ["/app/community", "/app/clip?id=every001", "/app/community/find?q=mira"]) await s.json(p);
  assert.equal(views(), was);
});

test("this month leaves the old ones out, all time has them", async () => {
  const s = await site();
  s.db.exec(`UPDATE shares SET public_at = ${NOW - 40 * DAY} WHERE id = 'longn001'`);
  assert.ok(!ids((await s.json("/app/community/clips?list=month")).v.clips).includes("longn001"));
  assert.equal((await s.json("/app/community/clips?list=top")).v.clips[0].id, "longn001");
});

test("a clip: its facts, its person, and the clips next to it without itself", async () => {
  const s = await site(), { v } = await s.json("/app/clip?id=every001");
  assert.equal(v.clip.talk, true);
  assert.equal(v.clip.about, "Last round, <one> bullet left.");
  assert.deepEqual([v.clip.w, v.clip.fps, v.clip.fans], [2560, 120, 2]);
  assert.deepEqual(v.clip.by.ink, ["#ff2bd6", "#22e4ff", "#ffd27f"]);
  assert.ok(Array.isArray(v.clip.marks.badges) && v.clip.marks.badges.every((b) => b.id && b.name && b.icon && b.color), "the badges beside the name");
  assert.ok(v.clip.marks.since > 0);
  const next = v.sides.flatMap((x) => ids(x.clips));
  assert.ok(next.length > 3 && !next.includes("every001") && new Set(next).size === next.length);
});

test("Echo may ask about Community in every version, until the switch stops it", async () => {
  const s = await site(), { mayAsk } = await import("../src/appcommunity.js");
  s.db.exec("UPDATE shares SET public = 0");
  const { flags } = await (await s.get("/update/linux/x86_64/2.0.60?fl=1")).json();
  assert.equal(flags.filter((f) => f === "community").length, 1, "also with no clip on the page");
  assert.ok(mayAsk([]) && !mayAsk(["community"]) && !mayAsk(["off:community_ask"]));
});

test("my part needs a sign-in; it has who I follow, others to follow and what happened on my clips, without blocked people", async () => {
  const s = await site();
  assert.equal((await s.get("/app/community/me")).status, 401);
  s.db.exec("INSERT INTO follows (follower, followee, created) VALUES ('u2', 'u5', 1)");
  s.db.exec(`INSERT INTO follows (follower, followee, created) VALUES ('u5', 'u2', ${NOW - 60})`);
  s.db.exec(`INSERT INTO comments (share_id, user_id, text, at) VALUES ('plain001', 'u5', 'good one', ${NOW - 100}), ('plain001', 'u4', 'from a blocked one', ${NOW - 90}), ('plain001', 'u2', 'my own', ${NOW - 80}), ('@u2', 'u3', 'on the wall', ${NOW - 70})`);
  s.db.exec(`INSERT INTO likes (share_id, user_id, at) VALUES ('plain001', 'u3', ${NOW - 50}), ('plain001', 'u5', ${NOW - 40})`);
  s.db.exec("INSERT INTO blocks (user_id, blocked, at) VALUES ('u2', 'u4', 1)");
  const { v, cache } = await s.json("/app/community/me", true);
  assert.equal(cache, "no-store");
  assert.equal(v.me.h, "plain");
  assert.deepEqual(v.follows.map((p) => p.h).sort(), ["everything", "german"]);
  assert.ok(v.feed.every((c) => ["everything", "german"].includes(c.by.h)) && v.feed.length > 5);
  assert.ok(!v.more.some((p) => ["plain", "everything", "german", "longnames_with_20ch"].includes(p.h)));
  assert.deepEqual(v.blocked, ["longnames_with_20ch"]);
  assert.ok(v.posted.includes("plain001") && !v.posted.some((id) => id.startsWith("town")), "only my own clips, the ones on the page");
  const by = (k) => v.news.filter((n) => n.k === k);
  assert.deepEqual(by("comment").map((n) => n.text), ["good one"]);
  assert.deepEqual(by("wall").map((n) => n.text), ["on the wall"]);
  assert.equal(by("likes")[0].n, 2);
  assert.ok(!JSON.stringify(by("likes")).includes("german"));   // numbers only, never who
  assert.equal(by("fans")[0].n, 1);
});

test("an answer to my comment on somebody else's clip is news, one on a clip taken down isn't", async () => {
  const s = await site();
  const mine = s.db.prepare("INSERT INTO comments (share_id, user_id, text, at) VALUES (?, 'u2', 'hi', ?)");
  const a = Number(mine.run("every006", NOW - 50).lastInsertRowid), b = Number(mine.run("every007", NOW - 50).lastInsertRowid);
  s.db.exec(`INSERT INTO comments (share_id, user_id, text, at, parent) VALUES ('every006', 'u3', 'hello back', ${NOW - 20}, ${a}), ('every007', 'u3', 'gone', ${NOW - 20}, ${b})`);
  s.db.exec("UPDATE shares SET hidden = 1 WHERE id = 'every007'");
  const { v } = await s.json("/app/community/me", true);
  assert.deepEqual(v.news.filter((n) => n.k === "answer").map((n) => [n.text, n.clip]), [["hello back", "every006"]]);
});

test("Activity: followers by name only when they are in follower lists, likes on my comments, totals and my most watched", async () => {
  const s = await site(), at = NOW - 60;
  s.db.exec("DELETE FROM follows WHERE followee = 'u2'; UPDATE profiles SET fshow = 1 WHERE user_id IN ('u3', 'u4'); UPDATE profiles SET fshow = 0 WHERE user_id = 'u5'");
  s.db.exec(`INSERT INTO follows (follower, followee, created) VALUES ('u3', 'u2', ${at}), ('u4', 'u2', ${at - 5}), ('u5', 'u2', ${at + 5})`);
  s.db.exec("DELETE FROM blocks; INSERT INTO blocks (user_id, blocked, at) VALUES ('u2', 'u4', 1)");
  const c = Number(s.db.prepare("INSERT INTO comments (share_id, user_id, text, at) VALUES ('every006', 'u2', 'what a shot', ?)").run(at - 500).lastInsertRowid);
  s.db.exec(`INSERT INTO comment_likes (comment_id, user_id, at) VALUES (${c}, 'u3', ${at}), (${c}, 'u2', ${at})`);
  s.db.exec(`INSERT INTO likes (share_id, user_id, at) VALUES ('plain001', 'u3', ${at}), ('plain001', 'u5', ${at})`);
  s.db.exec(`UPDATE shares SET views = 40, public_at = ${NOW - 9000} WHERE id = 'plain001'`);
  const { v: { month: m } } = await s.json("/app/community/me", true), of = (k) => m.list.filter((n) => n.k === k);
  assert.deepEqual(of("fan").map((n) => n.by.h), ["everything"], "not the blocked one, not the one who isn't in lists");
  assert.deepEqual(of("shy").map((n) => [n.n, n.at]), [[2, at + 5]], "the others are a number, with the time of the newest: it rings like the others");
  assert.deepEqual(of("cheers").map((n) => [n.n, n.text, n.clip]), [[1, "what a shot", "every006"]], "my own like doesn't count");
  assert.deepEqual([m.fans, m.likes], [3, 2]);
  assert.equal(m.best[0].id, "plain001");
  assert.ok(!JSON.stringify([of("likes"), of("cheers"), of("shy")]).includes("everything"), "never who liked");
  // very many comments never push a follower out of the list
  const say = s.db.prepare("INSERT INTO comments (share_id, user_id, text, at) VALUES ('plain001', 'u5', 'hi', ?)");
  for (let i = 0; i < 80; i++) say.run(NOW - 1);
  const { v: many } = await s.json("/app/community/me", true);
  assert.ok(many.month.list.some((n) => n.k === "fan") && many.news.length <= 50);
  assert.ok(m.list.every((n, i) => !i || n.at <= m.list[i - 1].at), "the newest first");
});

test("a frame and name colours come along for Premium, the team and testers, in lists and in comments, never for anybody else", async () => {
  const s = await site();
  // this test person has the founder badge, and the looks of the team are drawn without a plan
  s.db.exec("DELETE FROM badges WHERE user_id = 'u3'; UPDATE users SET polar_sub = NULL WHERE id = 'u3'");
  s.db.prepare("UPDATE profiles SET ring = 1, ringstyle = 'turn', grad = 1, color = '#ff0000', color2 = '#00ff00', theme = ? WHERE user_id = 'u3'").run(JSON.stringify({ av: { frame: "square" }, name: { style: "grad" } }));
  s.db.prepare("INSERT INTO comments (share_id, user_id, text, at) VALUES ('every006', 'u3', 'mine', ?)").run(NOW - 5);
  const look = async () => {
    forget(s.env);
    const clip = (await s.json("/app/clip?id=every006")).v.clip, list = (await s.json("/app/community/clips?sort=new")).v.clips.find((c) => c.by.h === clip.by.h);
    const said = (await s.json("/s/every006/talk")).v.comments.find((c) => c.text === "mine").by;
    assert.deepEqual(list.by, clip.by);
    assert.deepEqual(said.ring, clip.by.ring);
    assert.deepEqual(said.ink, clip.by.ink);
    return clip.by;
  };
  assert.equal((await look()).ring, undefined);
  s.db.exec("INSERT INTO badges (user_id, badge, at) VALUES ('u3', 'tester', 1)");
  assert.equal((await look()).ring.kind, "square");
  s.db.exec("DELETE FROM badges WHERE user_id = 'u3'; UPDATE users SET polar_sub = 'gift:x' WHERE id = 'u3'");
  assert.deepEqual((await look()).ring, { kind: "square", stops: ["#ff0000", "#00ff00", "#ff0000", "#ff0000aa", "#ff0000"], c2: "#ff0000", turn: true });
  s.db.exec("UPDATE profiles SET ring = 0 WHERE user_id = 'u3'");
  assert.equal((await look()).ring, undefined);
  assert.ok(!JSON.stringify((await s.json("/app/community/clips?sort=new")).v).includes("u3\""));   // nobody's account id
});

test("a tester's looks are drawn without a plan", async () => {
  const { lookFree } = await import("../src/badges.js");
  const rows = { badges: [{ user_id: "u9" }], mods: [{ user_id: "m1" }] };
  const env = { DB: { prepare: (q) => ({ all: async () => ({ results: /FROM mods/.test(q) ? rows.mods : rows.badges }) }) } };
  assert.deepEqual([...(await lookFree(env))].sort(), ["m1", "u9"]);
  // a server without these tables: nobody, and no error
  assert.equal((await lookFree({ DB: { prepare: () => ({ all: async () => { throw new Error("no such table"); } }) } })).size, 0);
});

test("without an account everything can be looked at and nothing written; with one, a comment also needs a profile and the age", async () => {
  const s = site(), id = s.db.prepare("SELECT id FROM shares WHERE public = 1 AND user_id != 'u2' LIMIT 1").get().id;
  const send = async (p, body, auth) => { const r = await s.get(p, { method: "POST", headers: { "content-type": "application/json", ...(auth ? { authorization: `Bearer ${token}` } : {}) }, body: JSON.stringify(body) }); return { status: r.status, v: await r.json() }; };
  const rows = () => ["comments", "likes", "follows"].map((x) => s.db.prepare(`SELECT COUNT(*) AS n FROM ${x}`).get().n), before = rows();
  for (const p of ["/app/community", "/app/community/clips?list=new", `/app/clip?id=${id}`, `/s/${id}/talk`]) assert.equal((await s.json(p)).status, 200, p);
  for (const [p, b] of [[`/s/${id}/comment`, { text: "nice" }], [`/s/${id}/like`, { on: true }], ["/follow", { handle: "nova", on: true }], ["/my/age", {}]]) assert.ok([401, 404].includes((await send(p, b)).status), p);
  assert.deepEqual(rows(), before);
  // an account that never made a profile
  s.db.exec("DELETE FROM profiles WHERE user_id = 'u2'");
  const no = await send(`/s/${id}/comment`, { text: "nice" }, true);
  assert.deepEqual([no.status, no.v.need], [403, "profile"]);
  assert.equal(s.db.prepare("SELECT COUNT(*) AS n FROM comments WHERE user_id = 'u2' AND text = 'nice'").get().n, 0);
});
