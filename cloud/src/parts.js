// The parts a page can be made of, for the website and for Echo. A page is a list of parts (profilelist.js makes a profile's);
// the site draws each kind in profilepage.js, Echo in ui/page_parts.slint. New boxes, words, order and sizes change here and
// in the list, and show in both places after a deploy. Only a new KIND needs a new Echo: until somebody has that version, the
// server sends them the same content as a plain "box" (a title and rows of small pieces), which every Echo can draw.

/// the newest list this server writes; Echo says which one it knows (?v=)
export const LIST = 1;
/// kind -> the list it came with, and how it looks as a box for an Echo that doesn't know it (none = left out)
export const KINDS = {
  head: { v: 1 }, featured: { v: 1 }, pinned: { v: 1 }, clips: { v: 1 }, numbers: { v: 1 }, moments: { v: 1 }, note: { v: 1 },
  favgame: { v: 1 }, toplike: { v: 1 }, setup: { v: 1 }, wall: { v: 1 }, box: { v: 1 },
};
/// what a row of a box is made of. do = what a press opens, from a fixed list: Echo never does anything else
export const PIECES = {
  text: ["text", "strong"], num: ["text", "under"], bar: ["part", "text"], link: ["text", "do", "to"], pic: ["clip"],
};
export const DOES = ["clip", "profile", "game", "page"];   // page = an address on echoclip.link, starts with "/"

/// Measures both sides use, in px. The site's own CSS reads them from here (profilepage.js), Echo gets them with the page.
export const SIZES = {
  face: 128, faceUp: 58, head: { short: [110, 11, 150], normal: [140, 16, 220], tall: [200, 22, 300] }, width: { narrow: 1040, normal: 1440, wide: 1680 },
  name: [28, 38], title: 24, card: 270, gap: [24, 20], pic: 14, big: 20, box: 20, boxPad: [22, 24], boxGap: 20, top: 48, col: 28,
};

const cut = (t, n) => String(t ?? "").slice(0, n);
/// a box somebody wrote in the list, checked piece by piece: unknown pieces and fields are dropped, texts have an end
export function cleanBox(b) {
  const rows = (Array.isArray(b.rows) ? b.rows : []).slice(0, 12).map((row) => (Array.isArray(row) ? row : []).slice(0, 6).map((x) => {
    const p = x && Object.hasOwn(PIECES, x.t) ? { t: x.t } : null;
    if (!p) return null;
    for (const f of PIECES[x.t]) if (x[f] !== undefined) p[f] = f === "strong" ? !!x[f] : f === "part" ? Math.min(1, Math.max(0, Number(x[f]) || 0)) : cut(x[f], f === "text" ? 300 : 80);
    if (x.t === "link" && !(DOES.includes(p.do) && (p.do !== "page" || /^\/[a-z0-9/_?=&#-]*$/i.test(p.to || "")))) return null;
    if (x.t === "pic" && !/^[a-z0-9]{6,20}$/.test(p.clip || "")) return null;
    return p;
  }).filter(Boolean)).filter((r) => r.length);
  return { k: "box", title: cut(b.title, 60), rows, wide: !!b.wide };
}

/// The list as this Echo can draw it: kinds from a newer list come as a box, or not at all when they make no sense as one.
/// more = something was left out, so Echo ends the page with a link to the full one.
export function forEcho(parts, knows, kinds = KINDS) {
  let more = false;
  const out = parts.slice(0, 60).map((p) => {
    const kind = Object.hasOwn(kinds, p.k) ? kinds[p.k] : null;
    if (kind && kind.v <= knows) return p.k === "box" ? cleanBox(p) : p;
    if (kind && kind.box) return cleanBox({ wide: p.wide, ...kind.box(p) });
    more = true;
    return null;
  }).filter(Boolean);
  return { parts: out, more };
}
