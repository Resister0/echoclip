// The Microsoft Store's installer link: no redirect, only stable versions, the file's size and ranges passed on.
import { test } from "node:test";
import assert from "node:assert/strict";
import { STORE_PATH, storeSource, storeInstaller } from "../src/storedl.js";

const REPO = "Resister0/echoclip";
const req = (method = "GET", headers = {}) => new Request("https://echoclip.link/store/2.0.50/Echo-Setup.exe", { method, headers });
function upstream(status = 200, extra = {}) {
  const calls = [];
  const fetcher = async (url, init) => {
    calls.push({ url, init });
    return new Response(status === 200 || status === 206 ? "MZ-installer" : "nope", { status, headers: { "content-length": "12", etag: '"abc"', ...extra } });
  };
  return { calls, fetcher };
}

test("only Echo-Setup.exe of a plain version matches", () => {
  assert.equal("/store/2.0.50/Echo-Setup.exe".match(STORE_PATH)[1], "2.0.50");
  for (const p of ["/store/2.0.50-beta.1/Echo-Setup.exe", "/store/2.0.50/Echo-Windows-portable.zip", "/store/latest/Echo-Setup.exe",
    "/store/2.0.50/Echo-Setup.exe/", "/store/../x/Echo-Setup.exe", "/store/2.0/Echo-Setup.exe"]) assert.equal(STORE_PATH.test(p), false, p);
});

test("the file comes from the version's own release, never 'latest'", () => {
  assert.equal(storeSource(REPO, "2.0.50"), "https://github.com/Resister0/echoclip/releases/download/v2.0.50/Echo-Setup.exe");
});

test("GET passes the bytes through with no redirect", async () => {
  const u = upstream();
  const r = await storeInstaller(req(), "2.0.50", { repo: REPO, fetcher: u.fetcher });
  assert.equal(r.status, 200);
  assert.equal(r.headers.get("location"), null);
  assert.equal(r.headers.get("content-type"), "application/octet-stream");
  assert.equal(r.headers.get("content-length"), "12");
  assert.match(r.headers.get("content-disposition"), /Echo-Setup\.exe/);
  assert.equal(await r.text(), "MZ-installer");
  assert.equal(u.calls[0].url, storeSource(REPO, "2.0.50"));
  assert.equal(u.calls[0].init.redirect, "follow");
});

test("HEAD answers the size without a body, and still asks GitHub with GET", async () => {
  const u = upstream();
  const r = await storeInstaller(req("HEAD"), "2.0.50", { repo: REPO, fetcher: u.fetcher });
  assert.equal(r.status, 200);
  assert.equal(r.headers.get("content-length"), "12");
  assert.equal(r.body, null);
  assert.equal(u.calls[0].init.method, "GET");
});

test("a range goes on to GitHub and its 206 comes back", async () => {
  const u = upstream(206, { "content-range": "bytes 0-11/130330336" });
  const r = await storeInstaller(req("GET", { range: "bytes=0-11" }), "2.0.50", { repo: REPO, fetcher: u.fetcher });
  assert.equal(r.status, 206);
  assert.equal(r.headers.get("content-range"), "bytes 0-11/130330336");
  assert.equal(u.calls[0].init.headers.range, "bytes=0-11");
});

test("an odd range header is not passed on", async () => {
  const u = upstream();
  await storeInstaller(req("GET", { range: "bytes=0-1, 5-9" }), "2.0.50", { repo: REPO, fetcher: u.fetcher });
  assert.equal(u.calls[0].init.headers.range, undefined);
});

test("a version with no release is a 404, a GitHub hiccup a 502, neither cached", async () => {
  const gone = await storeInstaller(req(), "9.9.9", { repo: REPO, fetcher: upstream(404).fetcher });
  assert.equal(gone.status, 404);
  assert.equal(gone.headers.get("cache-control"), "no-store");
  const busy = await storeInstaller(req(), "2.0.50", { repo: REPO, fetcher: upstream(503).fetcher });
  assert.equal(busy.status, 502);
  const down = await storeInstaller(req(), "2.0.50", { repo: REPO, fetcher: async () => { throw new Error("offline"); } });
  assert.equal(down.status, 502);
});

test("POST is refused", async () => {
  const r = await storeInstaller(req("POST"), "2.0.50", { repo: REPO, fetcher: upstream().fetcher });
  assert.equal(r.status, 405);
});
