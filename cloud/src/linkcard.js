// The big card a share link gets in Discord (its "component embed"): the clipper's banner strip (or one we draw with their picture, name and colours, namestrip.js), the title, the clip and
// its buttons, with the edge in their colour. Discord reads it from <script id="discord:component-embed"> in the page's head and draws
// it itself; the og: tags stay as they are, so a card Discord doesn't take falls back to the one from before.
// One wrong part = no card at all, and 3,000 bytes is the most it reads. "off:link_card" on the admin page turns the cards off,
// "off:card_banner" only the banners on them.
import { flagsFor } from "./switches.js";
import { folderGame } from "./cliptext.js";
import { clipLength, fastFps } from "./byline.js";
import { glowPath } from "./glow.js";
import { canDraw, lettersOf, stripKey } from "./namestrip.js";
import { pageColours, stripLook } from "./theme.js";

export const CARD_MAX = 3000;
/// the strip a banner is cut to (customize.js makes it when the banner is saved)
export const STRIP = [1132, 220];
/// the stripe on the left without a colour of the clipper's own: the deeper violet share links have had since 21 Dec 2026
export const VIOLET = "#6a4cf5";
const STANDARD = "#7c5cff";   // what a profile has until its owner picks a colour
/// profiles.linkcard: 1 = the banner on the cards of my links (the glow of my colours while there is none), 0 = only the stripe in
/// my colour, 2 = only the title, the description and the clip next to that stripe (until 23 Dec 2026: no card of ours at all)
export const LINKCARD = { banner: 1, colours: 0, basic: 2 };
/// profiles.cardhide: what its owner took off the big card, one bit each (0 = everything shows, also for profiles from before)
export const PARTS = { who: 1, game: 2, time: 4, about: 8, follow: 16, echo: 32 };
export const BASIC_HIDE = PARTS.who | PARTS.game | PARTS.time | PARTS.follow | PARTS.echo;
export const partsOf = (hide) => Object.fromEntries(Object.entries(PARTS).map(([k, bit]) => [k, !(Number(hide || 0) & bit)]));
/// { who: false, ... } -> { mask: the switches that were sent, hide: the ones of them that are off }. The others keep what they had, so an
/// old page or another PC with yesterday's list changes only what was clicked there. null = nothing usable
export function hideOf(parts) {
  if (!parts || typeof parts !== "object" || Array.isArray(parts)) return null;
  const sent = Object.entries(PARTS).filter(([k]) => Object.hasOwn(parts, k) && typeof parts[k] === "boolean"), sum = (l) => l.reduce((n, [, bit]) => n | bit, 0);
  return sent.length ? { mask: sum(sent), hide: sum(sent.filter(([k]) => !parts[k])) } : null;
}

/// a person's words as plain text in Discord's markdown: one line, every sign that means something there is escaped
export const plain = (s, max) => [...String(s || "").replace(/[\s\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]+/g, " ").trim()].slice(0, max).join("")
  .replace(/[\\`*_~|>#\[\]()<@]|:(?=\/\/)/g, "\\$&").replace(/^(\d*)([-+.])/, "$1\\$2");
const bytes = (s) => new TextEncoder().encode(s).length;

/// a clip Discord won't play: the card says so instead of just showing a picture, or it looks broken (24 Dec 2026). "1.1 GB", "130 MB"
export const sizeText = (n) => (n >= 1e9 ? `${(n / 1e9).toFixed(1)} GB` : `${Math.ceil(n / 1e6)} MB`);
export const tooBig = (n) => `This clip is ${sizeText(n)}. Discord only plays videos up to 100 MB.`;

/// the card as an object. big = the file's size when it's too big to play there, watch = its page; c = { title, about, who, game, length, fps, color, face, strip, named, video, picture, page, origin }; own = { label, url }, their own button (cardbutton.js); named = the strip already
/// shows the name and the picture, so neither comes a second time under it; hide = the owner's cardhide
export function cardOf(c) {
  const on = partsOf(c.hide), text = (content) => ({ type: 10, content }), FOOT = "-# Clipped with Echo, free game clipping with no ads";
  const link = (label, url) => ({ type: 2, style: 5, label: [...label].slice(0, 80).join(""), url });
  const line = [!c.named && on.who && c.who, on.game && c.game, on.time && c.length].filter(Boolean).map((x) => plain(x, 80)).concat(on.time && c.fps ? `**${c.fps}**` : []).join(" · ");
  const head = [`### ${plain(c.title, 120)}`, line, on.about && plain(c.about, 200)].filter(Boolean).join("\n");
  const look = /^#[0-9a-f]{6}$/i.test(c.color || "") && c.color.toLowerCase() !== STANDARD ? c.color : VIOLET;
  const buttons = [...(c.big ? [link("Watch the clip", c.watch)] : []), ...(c.own ? [link(c.own.label, c.own.url)] : []), ...(c.page && on.follow ? [link(on.who ? `Follow ${String(c.who).trim()}` : "Follow", c.page)] : []), ...(on.echo ? [link("Get Echo", `${c.origin}/download?via=card`)] : [])];
  return { component: { type: 17, accent_color: parseInt(look.slice(1), 16), components: [
    ...(c.strip ? [{ type: 12, items: [{ media: { url: c.strip } }] }] : []),
    c.named || !on.who ? text(head) : { type: 9, components: [text(head)], accessory: { type: 11, media: { url: c.face || `${c.origin}/echo-card.png?v=2` } } },
    { type: 12, items: [{ media: { url: c.video || c.picture } }] },
    ...(c.big ? [text(`**${tooBig(c.big)}**`)] : []),
    ...(buttons.length ? [{ type: 1, components: buttons }] : []),
    ...(on.echo ? [text(FOOT)] : []),
  ] } };
}
/// the tag for the page's head. Too big: without the description, then without their own button too; "" when that isn't enough
export function cardTag(c) {
  for (const less of [{}, { about: "" }, { about: "", own: null }]) {
    const s = JSON.stringify(cardOf({ ...c, ...less })).replace(/</g, "\\u003c");
    if (bytes(s) <= CARD_MAX) return `<script id="discord:component-embed" type="application/json">${s}</script>`;
  }
  return "";
}

/// the strip for this clip's card, { path, named }: the banner, or the one we draw (the plain glow when the name can't be drawn). The banner never
/// while somebody's report about the page or the clip is open, the account is paused or the plan is over
async function stripOf(env, row, prof, origin, L) {
  if (Number(prof.linkcard ?? 1) !== LINKCARD.banner) return { path: "" };
  const pro = await L.pro();
  if (prof.banner && prof.strip && pro && !(await L.suspension(env, prof.user_id))) {
    const open = await env.DB.prepare("SELECT 1 AS x FROM reports WHERE status = 'open' AND ((kind = 'u' AND target = ?) OR (kind = 's' AND target = ?)) LIMIT 1").bind(prof.handle, row.id).first();
    if (!open) return { path: `/u/${prof.handle}/strip.webp?v=${prof.stripv || 0}` };
  }
  const { main: color, second: color2 } = pageColours(prof, pro), marks = stripLook(prof, pro), name = prof.name || prof.handle;
  try {
    if (partsOf(prof.cardhide).who && canDraw(await lettersOf(env, origin), name)) return { path: `/u/${prof.handle}/card.png?v=${stripKey(name, color, color2, prof.avatar, marks)}`, named: true };
  } catch (e) { console.log("name strip:", e && e.message); }
  return { path: glowPath(color, color2) };
}

/// the same strip for a card about the person, not about one clip (linkpages.js)
export const personStrip = (env, prof, origin, L) => stripOf(env, { id: "" }, prof, origin, L);

/// what serveShare puts in the head for Discord. o = { origin, name, video, picture }, L = { pro, suspension, button }
export async function discordCard(env, row, prof, o, L) {
  try {
    if (row.gate) return "";   // a password or a number of views: nothing of the clip in a card
    const off = await flagsFor(env, "site");
    if (off.includes("off:link_card")) return "";
    const game = row.game ?? folderGame(row.key), named = game && o.name.toLowerCase().startsWith(String(game).toLowerCase());
    const strip = prof && !off.includes("off:card_banner") ? await stripOf(env, row, prof, o.origin, L) : { path: "" };
    const basic = !!prof && Number(prof.linkcard) === LINKCARD.basic, own = prof && !basic ? await L.button(env, prof, L) : null;
    return cardTag({ own, title: o.name, about: row.about, who: prof ? prof.name || prof.handle : "", game: named ? "" : game, length: clipLength(row.dur), fps: fastFps(row.fps), color: prof ? pageColours(prof, false).main : "",
      face: prof && prof.avatar ? `${o.origin}/u/${prof.handle}/avatar.jpg?v=${prof.avatar}` : "", strip: strip.path && o.origin + strip.path, named: strip.named, video: o.video, picture: o.picture, big: o.video ? 0 : o.size, watch: o.watch, page: prof ? `${o.origin}/u/${prof.handle}` : "", origin: o.origin, hide: !prof ? 0 : basic ? BASIC_HIDE : prof.cardhide });
  } catch (e) {
    console.log("link card:", e && e.message);
    return "";   // the og: card stays
  }
}

/// width and height of a PNG or WebP from its first bytes; null = something else
export function sizeOf(b) {
  const at = (i) => b[i] || 0, tag = String.fromCharCode(...b.slice(12, 16));
  if (at(0) === 0x89 && at(1) === 0x50) return [(at(18) << 8) | at(19), (at(22) << 8) | at(23)];
  if (tag === "VP8 ") return [(at(26) | (at(27) << 8)) & 0x3fff, (at(28) | (at(29) << 8)) & 0x3fff];
  if (tag === "VP8L") return [1 + (at(21) | ((at(22) & 0x3f) << 8)), 1 + ((at(22) >> 6) | (at(23) << 2) | ((at(24) & 0xf) << 10))];
  if (tag === "VP8X") return [1 + (at(24) | (at(25) << 8) | (at(26) << 16)), 1 + (at(27) | (at(28) << 8) | (at(29) << 16))];
  return null;
}

/// The twitter: tags of a clip's page. X takes a video only from a player page, not from a .mp4, and may then show no picture at all:
/// X itself gets the big picture, everybody else what they always got (Telegram says "like TwitterBot" and isn't X). title is already escaped
export function twitterTags(ua, title, picture, video, w, h) {
  const tag = (k, v) => `<meta name="twitter:${k}" content="${v}">`, x = /^twitterbot/i.test(ua || "");
  return [tag("card", x ? "summary_large_image" : "player"), tag("title", title), tag("image", picture),
    ...(x ? [] : [tag("player", video), tag("player:width", w), tag("player:height", h)])].join("\n");
}
