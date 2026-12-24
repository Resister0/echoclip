import test from "node:test";
import assert from "node:assert/strict";
import { fetchMoved, fileThere } from "../src/ghmoved.js";

const OLD = "https://github.com/Resister0/echoclip/releases/download/latest/", NEW = "https://github.com/sonela-app/echoclip/releases/download/latest/";
/// GitHub after a move: every old address says 301, also for files that don't exist
const github = (asked = []) => async (url, o) => {
  asked.push([url, o]);
  const go = (status, location) => new Response(null, { status, headers: location ? { location } : {} });
  if (url.startsWith(OLD)) return go(301, url.replace(OLD, NEW));
  if (url === NEW + "Echo-Setup.exe") return go(302, "https://release-assets.githubusercontent.com/x");
  if (url === "https://api.github.com/repos/Resister0/echoclip/releases/tags/latest") return go(301, "https://api.github.com/repositories/42/releases/tags/latest");
  if (url === "https://api.github.com/repositories/42/releases/tags/latest") return new Response('{"name":"Echo 2.0.62"}', { status: 200 });
  if (url === "https://github.com/away") return go(301, "https://example.com/");
  if (url === "https://github.com/round") return go(301, "https://github.com/round");
  return go(404);
};

test("after a move only files that exist count as there", async () => {
  assert.equal(await fileThere(OLD + "Echo-Setup.exe", {}, github()), true);
  assert.equal(await fileThere(OLD + "Nothing.exe", {}, github()), false);
  assert.equal(await fileThere(NEW + "Echo-Setup.exe", {}, github()), true, "a repo that didn't move works as before");
  assert.equal(await fileThere(NEW + "Nothing.exe", {}, github()), false);
  assert.equal(await fileThere(OLD, {}, async () => { throw new Error("no line"); }), false);
});

test("the release lookup follows a move and keeps its token on GitHub", async () => {
  const asked = [], opts = { headers: { authorization: "Bearer t" } };
  const r = await fetchMoved("https://api.github.com/repos/Resister0/echoclip/releases/tags/latest", opts, github(asked));
  assert.equal((await r.json()).name, "Echo 2.0.62");
  assert.equal(asked.length, 2);
  const away = [];
  assert.equal((await fetchMoved("https://github.com/away", opts, github(away))).status, 301);
  assert.equal(away.length, 1, "never to another host");
});

test("an asset's 302 is handed on, and a circle ends", async () => {
  const r = await fetchMoved(NEW + "Echo-Setup.exe", {}, github());
  assert.equal(r.headers.get("location"), "https://release-assets.githubusercontent.com/x");
  const asked = [];
  assert.equal((await fetchMoved("https://github.com/round", {}, github(asked))).status, 301);
  assert.equal(asked.length, 3);
});
