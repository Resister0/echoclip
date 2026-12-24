// What the owner writes about a shared clip on the site: its title, its description and its game. `named` says when the title was typed
// here (0 = it came from the file), so Echo can rename the clip on the PC and a new share doesn't put the file's name back.
// It imports nothing: social.js needs its columns while the modules still load, and mod.js leads back to social.js.
export const TITLE_MAX = 120, ABOUT_MAX = 500, GAME_MAX = 60;
export const TEXT_COLUMNS = [["about", "TEXT"], ["named", "INTEGER NOT NULL DEFAULT 0"]];
// control letters, and the marks that turn the direction of the text around them
// eslint-disable-next-line no-control-regex
const ODD = /[\u0000-\u0009\u000b-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g;
export const cleanTitle = (t) => String(t ?? "").replace(/\s+/g, " ").replace(ODD, "").trim().slice(0, TITLE_MAX).trim();
// GeForce NOW's window says "Resident Evil 4 on GeForce NOW"; Echo up to 2.0.62 took all of it as the game (streamed.rs in the app)
const STREAMED = /\s+(?:(?:on|auf|sur|en|su|em|no|na|op|på|w|в|[-–—|])\s+)?geforce now$/i;
const ownGame = (t) => t.replace(STREAMED, "");
/// a game's name, also as it came from a folder
export const cleanGame = (t) => ownGame(cleanTitle(t)).slice(0, GAME_MAX).trim();
/// line breaks stay, at most one empty line in a row
export const cleanAbout = (t) => String(t ?? "").replace(/\r\n?/g, "\n").replace(ODD, " ").replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim().slice(0, ABOUT_MAX).trim();

/// the title a clip shows: its own, or the file's name for links from before they had one
export const titleOf = (row) => row.title || String(row.key || "").split("/").pop().replace(/\.mp4$/i, "");

/// the game from the clip's folder in Echo (Echo/<year>/<month>/<day>/<game>/<clip>.mp4), "" when that folder is a date
const MONTH = /^(january|february|march|april|may|june|july|august|september|october|november|december)\b/i;
export function folderGame(key) {
  const p = String(key || "").split("/"), f = p.length > 2 ? p[p.length - 2] : "";
  return f && !/^[.\d]/.test(f) && !MONTH.test(f) && f !== "Echo" ? ownGame(f) : "";
}

/// { set } = the columns to write, or { error }. b = { title?, about?, game? }.
/// known(game) = the way other public clips write this game, so one game doesn't get two pages. check(text) = the word list's answer, null for a clip only people with the link see
export async function textOf(row, b, check, at, known = async () => "") {
  const set = {};
  if (b.title !== undefined) {
    const title = cleanTitle(b.title);
    if (!title) return { error: "Give the clip a title" };
    if (title !== row.title) { set.title = title; set.named = at; }
  }
  if (b.about !== undefined) {
    const about = cleanAbout(b.about);
    if (about !== (row.about || "")) set.about = about || null;
  }
  if (b.game !== undefined) {
    const typed = cleanGame(b.game), game = (typed && (await known(typed))) || typed;
    if (game !== row.game) set.game = game;
  }
  if (check && (set.title || set.about || set.game)) {
    const no = await check([set.title, set.about, set.game].filter(Boolean).join("\n"));
    if (no) return { error: no };
  }
  return { set };
}
/// the write for that, as a list for the batch it goes with (empty = nothing changed)
export function textSave(env, id, set) {
  const k = Object.keys(set);
  return k.length ? [env.DB.prepare(`UPDATE shares SET ${k.map((x) => `${x} = ?`).join(", ")} WHERE id = ?`).bind(...k.map((x) => set[x]), id)] : [];
}
/// the description for the clip's page: plain text, the line breaks kept
export const aboutHtml = (row, esc) => (row.about ? `<p class="abt" data-raw dir="auto">${esc(row.about).replace(/\n/g, "<br>")}</p>` : "");
