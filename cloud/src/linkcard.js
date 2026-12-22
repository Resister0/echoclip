// The big card a share link gets in Discord (its "component embed"): the clipper's banner strip (or one we draw with their picture, name and colours, namestrip.js), the title, the clip and
// two buttons, with the edge in their colour. Discord reads it from <script id="discord:component-embed"> in the page's head and draws
// it itself; the og: tags stay as they are, so a card Discord doesn't take falls back to the one from before.
// One wrong part = no card at all, and 3,000 bytes is the most it reads. "off:link_card" on the admin page turns the cards off,
// "off:card_banner" only the banners on them.
import { flagsFor } from "./switches.js";
import { folderGame } from "./cliptext.js";
import { clipLength } from "./byline.js";
import { glowPath } from "./glow.js";
import { canDraw, lettersOf, stripKey } from "./namestrip.js";

export const CARD_MAX = 3000;
/// the strip a banner is cut to (customize.js makes it when the banner is saved)
export const STRIP = [1132, 220];
/// the stripe on the left without a colour of the clipper's own: the deeper violet share links have had since 21 Dec 2026
export const VIOLET = "#6a4cf5";
const STANDARD = "#7c5cff";   // what a profile has until its owner picks a colour
/// profiles.linkcard: 1 = the banner on the cards of my links (the glow of my colours while there is none), 0 = only the stripe in my colour
export const LINKCARD = { banner: 1, colours: 0 };

/// a person's words as plain text in Discord's markdown: one line, every sign that means something there is escaped
export const plain = (s, max) => [...String(s || "").replace(/[\s\u200b-\u200f\u2028-\u202e\u2060-\u2069\ufeff]+/g, " ").trim()].slice(0, max).join("")
  .replace(/[\\`*_~|>#\[\]()<@]|:(?=\/\/)/g, "\\$&").replace(/^(\d*)([-+.])/, "$1\\$2");
const bytes = (s) => new TextEncoder().encode(s).length;

/// the card as an object. c = { title, about, who, game, length, color, face, strip, named, video, picture, page, origin }; named = the strip already
/// shows the name and the picture, so neither comes a second time under it
export function cardOf(c) {
  const text = (content) => ({ type: 10, content });
  const link = (label, url) => ({ type: 2, style: 5, label: [...label].slice(0, 80).join(""), url });
  const line = [c.named ? "" : c.who, c.game, c.length].filter(Boolean).map((x) => plain(x, 80)).join(" · ");
  const head = [`### ${plain(c.title, 120)}`, line, plain(c.about, 200)].filter(Boolean).join("\n");
  const look = /^#[0-9a-f]{6}$/i.test(c.color || "") && c.color.toLowerCase() !== STANDARD ? c.color : VIOLET;
  return { component: { type: 17, accent_color: parseInt(look.slice(1), 16), components: [
    ...(c.strip ? [{ type: 12, items: [{ media: { url: c.strip } }] }] : []),
    c.named ? text(head) : { type: 9, components: [text(head)], accessory: { type: 11, media: { url: c.face || `${c.origin}/echo-card.png` } } },
    { type: 12, items: [{ media: { url: c.video || c.picture } }] },
    { type: 1, components: [...(c.page ? [link(`Follow ${String(c.who).trim()}`, c.page)] : []), link("Get Echo", `${c.origin}/download`)] },
    text("-# Clipped with Echo, free game clipping with no ads"),
  ] } };
}
/// the tag for the page's head; "" when it would be too big even without the description
export function cardTag(c) {
  for (const about of [c.about, ""]) {
    const s = JSON.stringify(cardOf({ ...c, about })).replace(/</g, "\\u003c");
    if (bytes(s) <= CARD_MAX) return `<script id="discord:component-embed" type="application/json">${s}</script>`;
  }
  return "";
}

/// the strip for this clip's card, { path, named }: the banner, or the one we draw (the plain glow when the name can't be drawn). The banner never
/// while somebody's report about the page or the clip is open, the account is paused or the plan is over
async function stripOf(env, row, prof, origin, L) {
  if (Number(prof.linkcard ?? 1) === 0) return { path: "" };
  const pro = await L.pro();
  if (prof.banner && prof.strip && pro && !(await L.suspension(env, prof.user_id))) {
    const open = await env.DB.prepare("SELECT 1 AS x FROM reports WHERE status = 'open' AND ((kind = 'u' AND target = ?) OR (kind = 's' AND target = ?)) LIMIT 1").bind(prof.handle, row.id).first();
    if (!open) return { path: `/u/${prof.handle}/strip.webp?v=${prof.stripv || 0}` };
  }
  const color = L.color(prof.color), color2 = pro && prof.color2 ? L.color(prof.color2) : "", name = prof.name || prof.handle;
  try {
    if (canDraw(await lettersOf(env, origin), name)) return { path: `/u/${prof.handle}/card.png?v=${stripKey(name, color, color2, prof.avatar)}`, named: true };
  } catch (e) { console.log("name strip:", e && e.message); }
  return { path: glowPath(color, color2) };
}

/// what serveShare puts in the head for Discord. o = { origin, name, video, picture, color }, L = { pro, suspension, color }
export async function discordCard(env, row, prof, o, L) {
  try {
    if (row.gate) return "";   // a password or a number of views: nothing of the clip in a card
    const off = await flagsFor(env, "site");
    if (off.includes("off:link_card")) return "";
    const game = row.game ?? folderGame(row.key), named = game && o.name.toLowerCase().startsWith(String(game).toLowerCase());
    const strip = prof && !off.includes("off:card_banner") ? await stripOf(env, row, prof, o.origin, L) : { path: "" };
    return cardTag({ title: o.name, about: row.about, who: prof ? prof.name || prof.handle : "", game: named ? "" : game, length: clipLength(row.dur), color: prof ? o.color : "",
      face: prof && prof.avatar ? `${o.origin}/u/${prof.handle}/avatar.jpg?v=${prof.avatar}` : "", strip: strip.path && o.origin + strip.path, named: strip.named, video: o.video, picture: o.picture, page: prof ? `${o.origin}/u/${prof.handle}` : "", origin: o.origin });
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
