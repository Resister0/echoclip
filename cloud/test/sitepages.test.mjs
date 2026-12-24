// Which page a visit counts for. The invite page and every translated page counted as "other" until 23 Dec 2026.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { NOT_COUNTED, SITE_CLICKS, SITE_PAGES, pageOf } from "../src/sitepages.js";

const site = new URL("../site/", import.meta.url);
test("a visit counts for its page, whatever the language and the ending", () => {
  assert.deepEqual(["/", "/index.html", "/de", "/de/", "/de/pricing", "/pricing.html", "/invite/", "/invite?x=1", "/da/guides/minecraft#top", ""].map(pageOf),
    ["/", "/", "/", "/", "/pricing", "/pricing", "/invite", "/invite", "/guides/minecraft", "/"]);
  assert.deepEqual(["/download", "/no", "/nothing", "/admin", "/links"].map(pageOf), ["/download", "/", "other", "other", "/links"]);
});

test("an invite link counts without its code", () => {
  assert.equal(pageOf("/i/abc234"), "/i");
  assert.equal(pageOf("/i/abc234/more"), "other");
  for (const p of ["/i/abc234", "/i/", "/u/somebody", "/s/abc"]) assert.ok(!pageOf(p).includes("abc") && !pageOf(p).includes("some"), p);
});

test("every page of the site has its place in the counts", () => {
  const all = [];
  const walk = (dir, at) => { for (const f of readdirSync(new URL(dir, site), { withFileTypes: true })) {
    if (f.isDirectory()) { if (/^(guides|help)$/.test(f.name)) walk(`${dir}${f.name}/`, `${at}${f.name}/`); }
    else if (f.name.endsWith(".html")) all.push(`/${at}${f.name.slice(0, -5)}`.replace(/\/index$/, "") || "/");
  } };
  walk("./", "");
  assert.ok(all.length > 40);
  assert.deepEqual(all.filter((p) => !SITE_PAGES.has(p) && !NOT_COUNTED.includes(p)), [], "put a new page on the list in src/sitepages.js");
  assert.ok(SITE_CLICKS.has("invite") && SITE_CLICKS.has("download"));
});

// The counting was right and nothing was sent: the page of an invite link has no site.js (23 Dec 2026, 2 friends joined, 0 links opened)
test("an opened invite link sends its visit, without the code", async () => {
  const js = readFileSync(new URL("invited.js", site), "utf8"), run = (box, host) => {
    const sent = [];
    new Function("document", "localStorage", "location", "navigator", "fetch", js)({ querySelector: () => box, getElementById: () => null, referrer: "https://discord.com/x" },
      { setItem() {}, getItem: () => null }, { hostname: host }, { sendBeacon: (to, blob) => sent.push([to, blob]) }, () => assert.fail("not signed in"));
    return sent;
  };
  const [[to, blob]] = run({ dataset: { code: "abcd2345" } }, "echoclip.link"), text = await blob.text();
  assert.equal(to, "/hit"); assert.ok(!text.includes("abcd2345"));
  assert.deepEqual([JSON.parse(text).t, pageOf(JSON.parse(text).p)], ["view", "/i"]);
  assert.equal(run(null, "echoclip.link").length + run({ dataset: { code: "x" } }, "localhost").length, 0, "not for an invite that's over, nor on a test copy");
  assert.match(readFileSync(new URL("../src/invites.js", import.meta.url), "utf8"), /script: "\/invited\.js", say: true, card:/);
});

// a wrong quote in a text stops the whole script of a page, and no other test opens these files as scripts
test("every script of the site can be read", async () => {
  const { readdirSync } = await import("node:fs"), { execFile } = await import("node:child_process"), { fileURLToPath } = await import("node:url");
  const dir = fileURLToPath(new URL("../site/", import.meta.url));
  // like the deploy's own check: node knows by itself which of them are modules
  const why = (f) => new Promise((ok) => execFile(process.execPath, ["--check", dir + f], (e, _, err) => ok(e ? `${f}: ${err.split("\n").find((l) => /Error/.test(l))}` : "")));
  const l = readdirSync(dir).filter((f) => f.endsWith(".js"));
  assert.ok(l.length > 30);
  assert.deepEqual((await Promise.all(l.map(why))).filter(Boolean), []);
});

test("on Linux the download page says who should take the Flatpak, in every language", () => {
  const js = readFileSync(new URL("../site/site.js", import.meta.url), "utf8"), t = "Bazzite, Silverblue or Steam Deck? Take the Flatpak.";
  assert.ok(js.includes(`to.href = "/download/flatpak"; to.textContent = ECT("${t}")`));
  const at = (c) => JSON.parse(readFileSync(new URL(`../i18n/strings/js-${c}.json`, import.meta.url), "utf8")), id = Object.entries(at("en")).find(([, v]) => v === t)[0];
  for (const { code } of JSON.parse(readFileSync(new URL("../i18n/pages.json", import.meta.url), "utf8")).langs) assert.match(at(code)[id], /Flatpak/, code);
});
