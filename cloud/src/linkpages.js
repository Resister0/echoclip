// The big Discord cards of pages the server draws itself: a person's page (/u/<name>), an invite (/i/<code>), Community and a
// game's page (/clips). The strip of a person is the one on their share links (linkcard.js), so a profile looks the same everywhere.
// The site's own files get theirs from tools/pagecards.py. Anything that goes wrong = no tag, then the og: tags are used.
import { CARD_MAX, VIOLET, personStrip, plain } from "./linkcard.js";
import { flagsFor } from "./switches.js";
import { pageColours } from "./theme.js";

export const isDiscord = (req) => /discordbot/i.test(req.headers.get("user-agent") || "");
const STANDARD = "#7c5cff";   // what a profile has until its owner picks a colour

/// the tag. c = { pics: [url], face, title, line, about, buttons: [[label, url]], color, more: [url] = small pictures under the text }
export function pageTag(c) {
  const link = ([label, url]) => ({ type: 2, style: 5, label: [...String(label)].slice(0, 80).join(""), url });
  const gallery = (l) => (l && l.length ? [{ type: 12, items: l.slice(0, 4).map((url) => ({ media: { url } })) }] : []);
  const text = { type: 10, content: [`### ${plain(c.title, 120)}`, plain(c.line, 160), plain(c.about, 240)].filter(Boolean).join("\n") };
  const color = /^#[0-9a-f]{6}$/i.test(c.color || "") && c.color.toLowerCase() !== STANDARD ? c.color : VIOLET;
  const s = JSON.stringify({ component: { type: 17, accent_color: parseInt(color.slice(1), 16), components: [
    ...gallery(c.pics), c.face ? { type: 9, components: [text], accessory: { type: 11, media: { url: c.face } } } : text, ...gallery(c.more),
    { type: 1, components: c.buttons.map(link) } ] } }).replace(/</g, "\\u003c");
  return new TextEncoder().encode(s).length <= CARD_MAX ? `<script id="discord:component-embed" type="application/json">${s}</script>` : "";
}
const guarded = async (what, make, env) => {
  try { return (await flagsFor(env, "site")).includes("off:link_card") ? "" : await make(); } catch (e) { console.log(`${what} card:`, e && e.message); return ""; }
};

/// A card about a person. p = the row of profiles, c = { title, line, about, buttons, more }, L = { pro, suspension }.
/// Without "My banner" there is no banner here either.
export const personCard = (env, p, origin, c, L) => guarded("person", async () => {
  const strip = (await flagsFor(env, "site")).includes("off:card_banner") ? { path: "" } : await personStrip(env, p, origin, L);
  const face = strip.named ? "" : p.avatar ? `${origin}/u/${p.handle}/avatar.jpg?v=${p.avatar}` : `${origin}/echo-card.png`;
  return pageTag({ ...c, pics: strip.path ? [origin + strip.path] : [], face, color: pageColours(p, false).main });
}, env);

/// A card with Echo's own picture, for a page that is about nobody in particular
export const echoCard = (env, origin, c) => guarded("echo", async () => pageTag({ ...c, pics: [`${origin}/og-card.jpg?v=3`] }), env);

/// Community or a game's page: the pictures of its first clips
export const clipsCard = (env, origin, { title, line, rows, path }) => guarded("clips", async () => {
  const pics = rows.filter((r) => r.thumb).slice(0, 3).map((r) => `${origin}/s/${r.id}.jpg`);
  return pageTag({ pics: pics.length ? pics : [`${origin}/og-card.jpg?v=3`], title, line, buttons: [["Watch the clips", origin + path], ["Get Echo", `${origin}/download?via=card`]] });
}, env);
