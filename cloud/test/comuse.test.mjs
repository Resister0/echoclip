// How many use Community in Echo: each once a day, only Echo itself, nothing that names somebody (comuse.js).
import test from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { testSite } from "./testsite.mjs";

const { communityUse } = await import("../src/comuse.js");
const { ZONES, ZONE_TABLES } = await import("../src/zonedays.js");
const NOW = Math.floor(Date.now() / 1000), S = await testSite(), token = "ec_" + "c".repeat(64);
S.db.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, 'u2', ?, ?)").run(createHash("sha256").update(token).digest("hex"), NOW, NOW);
// counted for a while already, like the live database: a zone's first day is read from the UTC table (rowsIn), and between midnight in
// Copenhagen and midnight in New York that is another date
for (const q of ZONE_TABLES) S.db.prepare(q).run();
for (const Z of ZONES) if (Z.s) S.db.prepare(`INSERT INTO stats${Z.s} (day, k, n) VALUES ('2026-12-01', 'visitors', 1)`).run();
const settle = S.settle;   // the counts run after the answer
const ask = async (path, ip = "203.0.113.1", headers = {}) => { const r = await S.get(path, { headers: { "user-agent": "Echo", "cf-connecting-ip": ip, ...headers } }); await settle(); return r; };
const use = async (Z = ZONES[0]) => (await communityUse(S.env, 14, Z)).days[Z.day()] || {};

test("Community in Echo counts once a day per connection, in every zone", async () => {
  for (let i = 0; i < 3; i++) assert.equal((await ask("/app/community")).status, 200);
  await ask("/app/community", "203.0.113.2");
  for (const Z of ZONES) assert.deepEqual(await use(Z), { open: 2 }, Z.tz);
});

test("a list, a search and a played clip are one use; changing my own clip is none", async () => {
  await ask("/app/clip?id=plain001", "203.0.113.3", { authorization: `Bearer ${token}` });
  assert.equal((await use()).used, undefined);
  for (const p of ["/app/community/clips?list=new", "/app/community/find?q=rocket", "/app/clip?id=plain001"]) assert.equal((await ask(p)).status, 200, p);
  assert.equal((await use()).used, 1);
});

test("a page that is open says so with the start list, and counts as both", async () => {
  await ask("/app/community?open=1", "203.0.113.4");
  const { open, used } = await use();
  assert.deepEqual({ open, used }, { open: 3, used: 2 });
  assert.equal((await communityUse(S.env, 14, ZONES[0])).since, ZONES[0].day());
});

test("signed in: one per account, whatever the connection", async () => {
  for (const ip of ["203.0.113.1", "203.0.113.9"]) assert.equal((await ask("/app/community/me", ip, { authorization: `Bearer ${token}` })).status, 200);
  assert.equal((await use()).me, 1);
});

test("a look by hand, a clip that isn't there and a refused call count nothing", async () => {
  const before = JSON.stringify(await use());
  for (const ua of ["curl/8.9", "node", "Mozilla/5.0 Echoes"]) await ask("/app/community", "203.0.113.50", { "user-agent": ua });
  assert.equal((await ask("/app/clip?id=nothere1", "203.0.113.51")).status, 404);
  assert.equal((await ask("/app/community/me", "203.0.113.52")).status, 401);
  assert.equal(JSON.stringify(await use()), before);
});

test("the choice comes with the update check, one per PC and day", async () => {
  const check = (n, com, ip = "203.0.113.60") => ask(`/update/linux/x86_64/2.0.63?m=80&n=5${com}`, ip, { "x-echo-pc": String(n).repeat(32) });
  // two PCs in one home are two; a PC that asks again, or from another address, stays one
  for (const [n, com] of [[1, "&com=1"], [2, "&com=0"], [3, "&com=n"], [1, "&com=1"], [1, "&com=0"]]) await check(n, com);
  await check(1, "&com=1", "203.0.113.61");
  // an Echo from before, and nonsense
  for (const [n, com] of [[4, ""], [5, "&com=yes"], [6, "&com=__proto__"], [7, "&com="]]) await check(n, com);
  // a browser, a made-up system or version, and a crowd without install numbers
  await ask("/update/linux/x86_64/2.0.63?com=1", "203.0.113.70", { "x-echo-pc": "8".repeat(32), "user-agent": "Mozilla/5.0" });
  await ask("/update/foo/x/2.0.63?com=1", "203.0.113.71", { "x-echo-pc": "9".repeat(32) });
  await ask("/update/linux/x86_64/9.9.9-zz?com=1", "203.0.113.72", { "x-echo-pc": "a".repeat(32) });
  for (let i = 0; i < 4; i++) await ask("/update/linux/x86_64/2.0.63?com=1", `2001:db8::${i + 1}`);
  const { yes, no, none } = await use();
  assert.deepEqual({ yes, no, none }, { yes: 1, no: 1, none: 1 });
});

test("only totals stay: no address, account or install number is in what was written", () => {
  const all = ["stats", "uv"].flatMap((t) => S.db.prepare(`SELECT * FROM ${t}`).all()).map((r) => JSON.stringify(r)).join("\n");
  // the account is called u2 here; a code of the day ("u" + hex) may begin with the same letters
  for (const x of [/203\.0\.113/, /(?<![0-9a-z])u2(?![0-9a-z])/, /1{32}/]) assert.doesNotMatch(all, x);
  assert.match('{"k":"com:u2"}', /(?<![0-9a-z])u2(?![0-9a-z])/, "would be seen");
  assert.ok(S.db.prepare("SELECT 1 FROM stats WHERE k = 'com:open'").get());
});
