// The app preview on the front page says what Echo says: every text of its Settings and Editor pages stands in the app's language
// packs word for word, so it's translated like in Echo, and one that was changed in the app shows up here.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
const read = (p) => readFileSync(new URL("../" + p, import.meta.url), "utf8");
const win = {}; new Function("window", read("site/preview-settings.js"))(win);
const PAGES = win.ECHO_SET;
const packs = ["de", "ru", "ja"].map((c) => [c, JSON.parse(read(`site/app-lang/${c}.json`)).texts]);

// names, sizes, file paths and a PC's devices that are the same in every language, and languages in their own words
const SAME = /^(Echo( Cloud| Premium)? ?(\d[\d.]*)?|Echo Clip It|Echo · echoclip\.link|Minecraft|Counter-Strike 2|Genshin Impact|Overwatch 2|Star Wars Battlefront II|Dota 2|Rocket League|Rob Run|Valorant|Auto|HEVC|AV1|H\.264|CBR|VBR|CQP|Google Drive|MEGA|Filen|pCloud|Discord( Free)?|Nitro( Basic)?|Native .*FPS.*|Monitor 1 .*|\d[\w.,% /×]*|[\d.]+ (MB|GB|Mbit\/s)|Alt|Shift|F\d+|%APPDATA%.*|D:.*|English|(Windows default \()?(Speakers|Microphone|Headset)\)?)$/;
const lang = new Set(read("../prototype-native/src/i18n.rs").match(/pub const LANGS[\s\S]*?\];/)[0].match(/"[^"]+"/g).map((s) => s.slice(1, -1)));

const texts = (page) => {
  const out = [], add = (s) => { if (typeof s === "string") { if (/[a-z]/i.test(s)) out.push(s); return; } if (!Array.isArray(s)) return; if (s.some((x) => Array.isArray(x)) && Array.isArray(s[0])) s.forEach(add); else { add(s[0]); s.slice(1).forEach((x) => Array.isArray(x) && add(x)); } };
  const [head, sub, rows, note] = page; add(head); add(sub); add(note);
  for (const r of rows) {
    if (r.length === 1) { add(r[0]); continue; }
    if (r[0] === "box") { add(r[1]); if (!r[3]) add(r[2]); continue; }
    if (r[0] === "info" || r[0] === "para") { add(r[1]); continue; }
    if (["usage", "game", "themes"].includes(r[0])) continue;
    if (r[0] === "banner") { add(r[1]); add(r[2]); r[3].flat().forEach((x) => add(x)); continue; }
    if (r[0] === "presets") { r[1].forEach((x) => add(x[0])); continue; }
    const [kind, name, line, value, off] = r; add(name); add(line); if (off) add(off[0]);
    const list = ([l, , lines]) => { l.forEach(add); if (Array.isArray(lines)) lines.forEach(add); };
    if (["sel", "seg", "snd", "selsw"].includes(kind)) list(value);
    else if (kind === "sel2") value.forEach(list);
    else if (kind === "selbtn" || kind === "selchk") { list(value.slice(0, 2)); add(value[2]); }
    else if (kind === "btn") [].concat(value).forEach(add);
    else if (kind === "btns") value.forEach(add);
    else if (kind === "swbtn") value[1].forEach(add);
    else if (kind === "hk") { (value[1] || []).forEach(add); add(value[3]); }
    else if (kind === "num") value.forEach((x) => Array.isArray(x) && add(x[1]));
    else if (kind === "val" || kind === "path") value.slice(1).forEach(add);
  }
  return out;
};
const known = (T, s) => s in T || s.replace(/\d[\d.,]*/g, "{}") in T || SAME.test(s) || lang.has(s);

test("every text of the preview's Settings pages is one of the app's", () => {
  for (const [code, T] of packs) {
    const gone = Object.entries(PAGES).flatMap(([id, p]) => texts(p).filter((s) => !known(T, s)).map((s) => `${id}: ${s}`));
    assert.deepEqual([...new Set(gone)], [], code);
  }
});

test("the words of the preview's Editor page are the app's too", () => {
  const words = [...read("site/preview-editor.js").matchAll(/\bt[x]?\("([^"]+)"\)/g)].map((m) => m[1]);
  assert.ok(words.length > 3);
  for (const [code, T] of packs) assert.deepEqual([...words, "Edit clip", "Edit {} clips"].filter((s) => !known(T, s)), [], code);
});

test("the list at the left has the app's pages in the app's order, and each one opens something", () => {
  const nav = [...read("../prototype-native/src/settings/settings_order.rs").matchAll(/^    \("(\w+)", "([^"]+)", "([^"]*)", "[^"]+"\),/gm)].map((m) => [m[1], m[2]]);
  const here = [...read("site/index.html").matchAll(/<span class="aset[^"]*" data-s="(\w+)">.*?<\/span>([^<]+)<\/span>/g)].map((m) => [m[1], m[2]]);
  assert.ok(nav.length > 10);
  assert.deepEqual(here, nav);
  for (const [id] of nav) assert.ok(PAGES[id], id);
});

test("a row that hangs on another one names a row of its page", () => {
  for (const [id, [, , rows]] of Object.entries(PAGES)) for (const r of rows) {
    if (!Array.isArray(r[4])) continue;
    const [name, nr = 1] = r[4][1].replace("!", "").split(":");
    assert.ok(rows.filter((x) => x[1] === name && x.length > 3)[nr - 1], `${id}: ${r[1]} -> ${r[4][1]}`);
  }
});
