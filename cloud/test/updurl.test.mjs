// The update's download address (src/updurl.js, 16 Dec 2026).
import { test } from "node:test";
import assert from "node:assert/strict";
import { fixedFlag, updateUrl } from "../src/updurl.js";

const REPO = "Resister0/echoclip";
const rel = (fixed) => ({ fixed, assets: [
  { name: "Echo-Setup.exe", browser_download_url: `https://github.com/${REPO}/releases/download/latest/Echo-Setup.exe` },
  { name: "Echo-x86_64.AppImage", browser_download_url: `https://github.com/${REPO}/releases/download/latest/Echo-x86_64.AppImage` },
] });

test("a Stable Windows update downloads the fixed copy when this run made it", () => {
  assert.equal(updateUrl(rel(true), "Echo-Setup.exe", "2.0.58", REPO), `https://github.com/${REPO}/releases/download/v2.0.58/Echo-Setup.exe`);
});

test("without the run's own fixed copy it stays on latest (old pushes, a second run of a version, a failed copy)", () => {
  assert.equal(updateUrl(rel(false), "Echo-Setup.exe", "2.0.58", REPO), `https://github.com/${REPO}/releases/download/latest/Echo-Setup.exe`);
  assert.equal(updateUrl(rel(undefined), "Echo-Setup.exe", "2.0.58", REPO), `https://github.com/${REPO}/releases/download/latest/Echo-Setup.exe`);
  assert.equal(updateUrl(rel("true"), "Echo-Setup.exe", "2.0.58", REPO), `https://github.com/${REPO}/releases/download/latest/Echo-Setup.exe`);
});

test("the AppImage isn't in the fixed copy, and beta / dev versions have none", () => {
  assert.equal(updateUrl(rel(true), "Echo-x86_64.AppImage", "2.0.58", REPO), `https://github.com/${REPO}/releases/download/latest/Echo-x86_64.AppImage`);
  assert.equal(updateUrl(rel(true), "Echo-Setup.exe", "2.0.58-beta.1", REPO), `https://github.com/${REPO}/releases/download/latest/Echo-Setup.exe`);
});

test("only a Stable push that says true counts", () => {
  assert.equal(fixedFlag({ fixed: true }, "stable"), true);
  assert.equal(fixedFlag({ fixed: true }, "beta"), false);
  assert.equal(fixedFlag({ fixed: "true" }, "stable"), false);
  assert.equal(fixedFlag({}, "stable"), false);
  assert.equal(fixedFlag(null, "stable"), false);
});

test("a release without the file gives no address (the caller's old behaviour)", () => {
  assert.equal(updateUrl({ fixed: false, assets: [] }, "Echo-Setup.exe", "2.0.58", REPO), "");
});
