// What Echo and the website get while a version is out: the update, "you have the newest", the download links. The whole
// server runs in memory (testsite.mjs); GitHub is never asked, the release is the one the build pushed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { testSite } from "./testsite.mjs";

const FILES = ["Echo-Setup.exe", "Echo-Windows-portable.zip", "Echo-x86_64.AppImage"];
function out(s, version, notes = "Fixes for the recorder", o = {}) {
  const base = "https://github.com/Resister0/echoclip/releases/download/latest/";
  const assets = FILES.flatMap((n) => [{ id: n, name: n, browser_download_url: base + n }, { id: `${n}.sig`, name: `${n}.sig`, sig_text: `sig of ${n}`, browser_download_url: `${base}${n}.sig` }]);
  s.db.exec("CREATE TABLE IF NOT EXISTS pushedrel (id INTEGER PRIMARY KEY, rel TEXT NOT NULL, at INTEGER NOT NULL)");
  s.db.prepare("INSERT OR REPLACE INTO pushedrel (id, rel, at) VALUES (1, ?, 1)").run(JSON.stringify({ name: `Echo ${version}`, body: `Built from: ${notes}`, published_at: "2026-12-23T07:00:00Z", pushed: true, assets, ...o }));
}
const s = await testSite();   // one server for the whole file: it makes its tables once
const nothingElse = () => { globalThis.fetch = async (u) => { throw new Error(`asked ${u}`); }; };

test("the real 2.0.72: older versions get it, a PC that has it is left alone, and it can be downloaded", async () => {
  nothingElse();
  out(s, "2.0.72");
  for (const have of ["2.0.71", "2.0.62", "2.0.0", "1.0.71"]) {
    const r = await s.get(`/update/windows/x86_64/${have}`);
    assert.equal(r.status, 200, have);
    const j = await r.json();
    assert.deepEqual([j.version, j.notes, j.signature], ["2.0.72", "Fixes for the recorder", "sig of Echo-Setup.exe"], have);
    assert.equal(j.url, "https://github.com/Resister0/echoclip/releases/download/latest/Echo-Setup.exe");
  }
  for (const have of ["2.0.72", "2.0.73"]) assert.equal((await s.get(`/update/windows/x86_64/${have}`)).status, 204, have);
  for (const [what, file] of [["windows", "Echo-Setup.exe"], ["windows-portable", "Echo-Windows-portable.zip"], ["linux", "Echo-x86_64.AppImage"]]) {
    const r = await s.get(`/download/${what}`);
    assert.equal(r.status, 302, what);
    assert.equal(r.headers.get("location"), `https://github.com/Resister0/echoclip/releases/download/latest/${file}`);
  }
  assert.equal((await s.get("/download/flatpak")).headers.get("location"), "https://flatpak.echoclip.link/echo.flatpak");
  assert.equal((await s.get("/download/nothing")).status, 404);
});

test("typed plan addresses open the plans page", async () => {
  for (const p of ["/premium", "/plus", "/echo-premium"]) assert.equal((await s.get(p)).headers.get("location"), "https://echoclip.link/pricing", p);
});

test("a link made with the first watermark shows the link logo", async () => {
  s.db.prepare("UPDATE shares SET wm = 'kimbo' WHERE id = 'plain001'").run();
  s.db.prepare("UPDATE shares SET wm = 'echo' WHERE id = 'plain002'").run();
  const page = async (id) => (await s.get(`/s/${id}`, { headers: { accept: "text/html" } })).text();
  assert.match(await page("plain001"), /class="wm" src="\/wm\/link\.png"/);
  assert.match(await page("plain002"), /class="wm" src="\/wm\/echo\.png"/);
});
