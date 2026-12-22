// IndexNow: only this site's pages, only the changed ones, and nothing is marked as sent when the ping fails.
import { test } from "node:test";
import assert from "node:assert/strict";
import { changedUrls, indexNow, INDEXNOW_KEY, pingBody, sitemapUrls } from "../src/indexnow.js";

test("sitemap addresses: this site only, each once", () => {
  const xml = `<urlset><url><loc>https://echoclip.link/</loc></url><url><loc> https://echoclip.link/download </loc></url>
    <url><loc>https://evil.example/x</loc></url><url><loc>https://echoclip.link/</loc></url><url><loc>not a url</loc></url></urlset>`;
  assert.deepEqual(sitemapUrls(xml), ["https://echoclip.link/", "https://echoclip.link/download"]);
  assert.deepEqual(sitemapUrls(null), []);
});

test("changed = new or different", () => {
  assert.deepEqual(changedUrls({ a: "1", b: "2" }, { a: "1", b: "3", c: "4" }), ["b", "c"]);
});

test("the ping names the key file", () => {
  const b = pingBody(["https://echoclip.link/"]);
  assert.equal(b.keyLocation, `https://echoclip.link/${INDEXNOW_KEY}.txt`);
  assert.equal(b.host, "echoclip.link");
});

// a small stand-in for the site files and D1
function fakeEnv(pages) {
  const rows = new Map();
  const stmt = (sql) => ({
    sql, args: [],
    bind(...a) { return { ...this, args: a }; },
    async run() { return {}; },
    async all() { return { results: [...rows].map(([url, hash]) => ({ url, hash })) }; },
  });
  return {
    pages, rows,
    ASSETS: { async fetch(req) { const p = pages[new URL(req.url).pathname]; return p == null ? new Response("", { status: 404 }) : new Response(p); } },
    DB: { prepare: stmt, async batch(list) { for (const s of list) rows.set(s.args[0], s.args[1]); } },
  };
}
const map = (...p) => `<urlset>${p.map((x) => `<url><loc>https://echoclip.link${x}</loc></url>`).join("")}</urlset>`;

test("first night sends all, then only what changed, and a failed ping is tried again", async () => {
  const env = fakeEnv({ "/sitemap.xml": map("/", "/download"), "/": "home", "/download": "dl" });
  const sent = [];
  const ok = async (u, o) => { sent.push(JSON.parse(o.body).urlList); return new Response("", { status: 200 }); };
  assert.deepEqual(await indexNow(env, ok), ["https://echoclip.link/", "https://echoclip.link/download"]);
  assert.deepEqual(await indexNow(env, ok), []);
  env.pages["/download"] = "dl 2";
  const down = async () => new Response("", { status: 429 });
  assert.deepEqual(await indexNow(env, down), []);
  assert.deepEqual(await indexNow(env, ok), ["https://echoclip.link/download"]);
  assert.equal(sent.length, 2);
});
