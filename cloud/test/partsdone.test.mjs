// The end of an upload in parts: its answer can get lost, and Echo asks again.
import { test } from "node:test";
import assert from "node:assert/strict";
import { testSite, signIn } from "./testsite.mjs";

const { get, db, env } = await testSite();
const now = () => Math.floor(Date.now() / 1000), KEY = "u/pd1/clip.mp4";
db.prepare("INSERT INTO users (id, email, created, quota_bytes) VALUES ('pd1', 'pd1@example.com', 1, 5000000000)").run();
const h = await signIn(db, "pd1");
const put = (id, upload_id, created = now()) => { db.prepare("DELETE FROM multi").run(); db.prepare("INSERT INTO multi (id, key, user_id, upload_id, size, part, created) VALUES (?, ?, 'pd1', ?, 900, 500, ?)").run(id, KEY, upload_id, created); };
const call = async (path, b) => { const r = await get(path, { method: "POST", headers: { ...h, "content-type": "application/json" }, body: JSON.stringify(b) }); return { status: r.status, x: await r.json() }; };
let there = null, aborted = 0, put_together = 0;
Object.assign(env.BUCKET, {
  resumeMultipartUpload: () => ({
    complete: async () => { if (there) throw new Error("NoSuchUpload"); put_together++; return (there = { size: 800, uploaded: new Date() }); },
    abort: async () => { aborted++; },
  }), head: async () => there, delete: async () => { there = null; },
});
const parts = [{ n: 1, etag: "a" }, { n: 2, etag: "b" }];

test("asked twice, the finished upload answers the same", async () => {
  put("one", "r2id"); there = null;
  assert.deepEqual((await call("/upload/done", { id: "one", parts })).x, { ok: true, size: 800 });
  assert.deepEqual((await call("/upload/done", { id: "one", parts })).x, { ok: true, size: 800 });
  assert.equal(put_together, 1);
  // Echo gave up after the last try and calls it off: the file that is there stays
  assert.equal((await call("/upload/abort", { id: "one" })).x.ok, true);
  assert.ok(there && aborted === 0);
});

test("put together, but nothing was written down: the file there counts, an older one doesn't", async () => {
  put("two", "r2id"); there = { size: 700, uploaded: new Date() };
  assert.deepEqual((await call("/upload/done", { id: "two", parts })).x, { ok: true, size: 700 });
  put("three", "r2id"); there = { size: 700, uploaded: new Date(Date.now() - 3600e3) };
  assert.ok((await call("/upload/done", { id: "three", parts })).status >= 400, "the clip that was there before");
  assert.equal((await call("/upload/abort", { id: "three" })).x.ok, true);
  assert.equal(aborted, 1, "an unfinished one is thrown away");
});
