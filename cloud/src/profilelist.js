// A profile as plain information: what the page holds, in the order it stands there. The website draws it (profilepage.js)
// and Echo gets the same list (apppage.js), so a new box, another order or other words show in both places after a deploy.
// Nothing here knows HTML or Echo; every text is as the person wrote it.
import { sameKey } from "./onegame.js";
import { PINS_PREMIUM, badgesOf } from "./badges.js";
import { recordedIn } from "./clipfacts.js";
import { titleOf } from "./clipcard.js";
import { BOX_KEYS, themeOf } from "./theme.js";
import { MARKS } from "./marks.js";
import { PREMIUM_BOXES, SETUP, casesOf, linksOf } from "./look.js";
import { linkOf, songOf } from "./song.js";
import { gameIconOf } from "./social.js";
import { beside, clipCount, clipsOf, gamesOf } from "./profileclips.js";
import { suspension } from "./mod.js";
import { extras } from "./extras.js";
import { together } from "./together.js";

const PIN_MAX = 6;
const now = () => Math.floor(Date.now() / 1000);
// a share link that anybody may open: no password, no view limit, not taken down, not run out (one "?" = the time)
const OPEN = "hidden = 0 AND gate IS NULL AND (expires = 0 OR expires > ?)";

/// a clip as a page needs it. `link` = the address a person made up for it (its slug), else its id
export const clipOf = (s, game) => ({ id: s.id, link: s.slug || s.id, title: titleOf(s), game: game ?? s.game ?? "", thumb: !!s.thumb, dur: s.dur || 0, views: s.views || 0, likes: s.likes || 0, comments: s.comments || 0 });

/// The page of one profile row, or null when it can't be shown. ask = which clips (profileclips.js clipAsk).
/// L = { perks, supporter, viewsOf, cleanColor, shareGame }, the server's own helpers. Whether the page may be shown, what
/// the person's account allows and the clips have to be read; a box that can't be is left out and named in `left`.
export async function profileList(env0, p, ask, L) {
  const env = together(env0), t = now(), c = casesOf(p), one = (sql, ...v) => env.DB.prepare(sql).bind(...v).first();
  const file = (kind, col, v) => (pro && p[col] ? `/u/${p.handle}/${kind}?v=${p[v]}` : "");
  const mine = (id) => one(`SELECT * FROM shares WHERE id = ? AND user_id = ? AND ${OPEN}`, id, p.user_id, t);
  // Two trips to the database for everything (together.js): what needs no other answer, then what needs one of those. One
  // after another it was over half a second for every page (22 Dec 2026). A question that waits for more belongs in here too.
  const extra = extras("a profile"), page = (name, f, without) => (ask.part ? null : extra(name, f, without));
  const owner = one("SELECT id, email, polar_sub, sub_cents, plan_until FROM users WHERE id = ?", p.user_id), games = extra("games", () => gamesOf(env, p.user_id, t), []);
  const none = { on: false, since: 0, early: false }, sups = owner.then((o) => (o ? extra("Premium since", () => L.supporter(env, o), none) : none));
  const [paused, sup, pro, got, byGame, icons, badges, moments, fans, total, nClips, top, next, sums, pinRows] = await Promise.all([
    suspension(env, p.user_id),
    sups,
    owner.then((o) => !!o && L.perks(env, o)),
    clipsOf(env, p.user_id, ask),
    games,
    games.then((l) => Promise.all(l.map(([g]) => extra("a game's icon", () => gameIconOf(env, g), "")))),
    page("badges", () => badgesOf(env, p, sups), []),
    page("best moments", () => Promise.all(c.moments.map((m) => mine(m.id))), []),
    page("followers", () => one("SELECT COUNT(*) AS n FROM follows WHERE followee = ?", p.user_id)),
    page("views", () => L.viewsOf(env, p.user_id, t)),
    page("the number of clips", () => clipCount(env, p.user_id, t)),
    page("the featured clip", () => featuredOf(env, p, t, mine, L), null),
    page("the clip beside it", () => (p.featured ? beside(env, p.user_id, p.featured) : null), null),
    page("likes and comments", () => one("SELECT SUM(likes) AS n, SUM(comments) AS c FROM shares WHERE user_id = ? AND public > 0 AND hidden = 0", p.user_id)),
    page("pinned clips", () => env.DB.prepare(`SELECT s.* FROM pins x JOIN shares s ON s.id = x.share_id
      WHERE x.user_id = ? AND s.user_id = x.user_id AND s.hidden = 0 AND s.gate IS NULL AND s.kind != 'image' AND (s.expires = 0 OR s.expires > ?) ORDER BY x.pos LIMIT ?`).bind(p.user_id, t, PINS_PREMIUM).all()),
  ]);
  if (paused && paused.hide) return null;

  // ----- the look -----
  const look = { color: L.cleanColor(p.color), color2: pro && p.color2 ? L.cleanColor(p.color2) : "", pro, theme: themeOf(p),
    bg: file("bg", "bg", "bgv"), bgType: pro && p.bg ? p.bg : "", bgStill: pro && p.bg && p.bgstill ? file("bgstill", "bgstill", "bgv") : "",
    banner: file("banner", "banner", "bannerv"), boxPics: Object.fromEntries(BOX_KEYS.map((k) => [k, file(`bp-${k}`, `bp${k}`, "bpv")]).filter(([, u]) => u)) };

  // ----- clips -----
  const open = got.rows;
  const clips = { k: "clips", clips: open.map((s) => clipOf(s)), more: got.more, page: ask.p, game: ask.g, sort: ask.s, games: byGame.map(([name, n], i) => ({ name, n, icon: icons[i] })) };
  if (ask.part) return { look, parts: [clips], left: extra.left };
  // a number that couldn't be read isn't 0: the line and the box stay away then
  const missing = (...names) => names.some((n) => extra.left.includes(n));

  // ----- the top -----
  const songFile = file("song", "song", "songv"), song = songOf(c.song);
  const head = { k: "head", handle: p.handle, name: p.name || p.handle, bio: p.bio || "", since: p.created, listed: p.listed !== 0,
    avatar: p.avatar ? `/u/${p.handle}/avatar.jpg?v=${p.avatar}` : "", moving: file("av", "av", "avv"), movingType: pro && p.av ? p.av : "",
    badges, premiumSince: sup.since,
    counts: p.counts === 0 || missing("followers", "views", "the number of clips") ? null : { views: (total && total.views) || 0, clips: nClips, followers: (fans && fans.n) || 0 },
    links: linksOf(p, pro).map((x) => ({ ...x, mark: MARKS[x.k] || [] })),
    song: songFile ? { title: (song && song.title) || "", file: songFile, site: "", id: "", url: "" } : song && song.site ? { title: song.title, file: "", site: song.site, id: song.id, url: linkOf(song) } : null };

  // ----- the boxes, each made only when it has something in it -----
  const box = {};
  if (top) box.featured = top;
  const seen = new Map();
  for (const s of open) if (s.game) seen.set(s.game, (seen.get(s.game) || 0) + 1);
  const topGame = [...seen].sort((a, b) => b[1] - a[1])[0];
  if (!missing("likes and comments")) box.numbers = { k: "numbers", likes: (sums && sums.n) || 0, comments: (sums && sums.c) || 0, topGame: topGame ? topGame[0] : "", joined: p.created || t };
  if (pro && c.moments.length) {
    const rows = [];
    c.moments.forEach((m, i) => { const s = moments[i]; if (s) rows.push({ word: m.label, clip: clipOf(s, L.shareGame(s)) }); });
    if (rows.length) box.moments = { k: "moments", rows };
  }
  if (c.note.text) box.note = { k: "note", title: c.note.title, text: c.note.text };
  const fav = c.favgame && open.find((s) => sameKey(s.game) === sameKey(c.favgame))?.game;
  if (fav) {
    const of = open.filter((s) => s.game === fav), best = [...of].sort((a, b) => (b.views || 0) - (a.views || 0))[0];
    box.favgame = { k: "favgame", game: fav, clip: clipOf(best), n: of.length, views: of.reduce((n, s) => n + (s.views || 0), 0) };
  }
  const liked = [...open].filter((s) => (s.likes || 0) > 0).sort((a, b) => (b.likes || 0) - (a.likes || 0))[0];
  if (liked) box.toplike = { k: "toplike", clip: clipOf(liked) };
  const rows = SETUP.filter(([k]) => c.setup[k]).map(([k, name]) => ({ name, value: c.setup[k] }));
  if (pro && rows.length) box.setup = { k: "setup", rows };

  const order = c.order.filter((k) => box[k] && !c.off.includes(k) && (pro || !PREMIUM_BOXES.has(k)));
  const lead = order.includes("featured") ? box.featured : null;
  if (lead) {
    if (next) lead.side = { tag: next.tag, clip: clipOf(next.clip) };
    // the most liked clip is shown once: in the column when it isn't the featured clip, and not at all when it is
    if (liked && order.includes("toplike")) order.splice(order.indexOf("toplike"), 1);
  }
  const pins = (pinRows && pinRows.results) || [];
  // the featured clip isn't shown twice
  const pinned = pins.slice(0, pro ? pins.length : PIN_MAX).filter((s) => !lead || s.id !== p.featured).map((s) => clipOf(s, L.shareGame(s)));
  // the boxes somebody put above "Featured clip" stand above it, the rest under the clips
  const cut = lead ? order.indexOf("featured") : 0, boxes = (l) => inRows(l.filter((k) => k !== "featured").map((k) => box[k]));
  return { look, left: extra.left, parts: [head, ...boxes(order.slice(0, cut)), lead, pinned.length ? { k: "pinned", clips: pinned } : null, open.length || ask.g ? clips : null,
    ...boxes(order.slice(cut)), p.wall ? { k: "wall" } : null].filter(Boolean) };
}

/// the big clip on top, with the clip's own words and its newest comment
async function featuredOf(env, p, t, mine, L) {
  const s = p.featured && await mine(p.featured);
  if (!s) return null;
  const shown = s.public > 0, clip = clipOf(s, L.shareGame(s));
  const [icon, said] = await Promise.all([clip.game && shown ? gameIconOf(env, clip.game) : "", shown && s.talk ? env.DB.prepare("SELECT c.text, p.name AS pname, p.handle FROM comments c JOIN profiles p ON p.user_id = c.user_id WHERE c.share_id = ? AND c.hidden = 0 AND c.text != '' AND NOT EXISTS (SELECT 1 FROM suspended u WHERE u.user_id = c.user_id AND (u.until IS NULL OR u.until = 0 OR u.until > ?)) ORDER BY c.at DESC LIMIT 1").bind(s.id, t).first() : null]);
  return { k: "featured", clip, icon, at: s.created || 0, recorded: recordedIn(s), shown,
    about: String(s.about || "").replace(/\s+/g, " ").trim().slice(0, 240), said: said ? { name: said.pname || said.handle, text: String(said.text).slice(0, 200) } : null };
}

/// Two boxes a row. Pictures and numbers take the whole row; a box pairs with the next one that fits half a row, pulled up if
/// a full row is in between, so no box stands next to a hole. One left over takes the whole row. The one-clip boxes
/// (favourite game, most liked) fit half a row since 20 Dec 2026: on their own row they left most of it empty.
// one or two best moments sit in a half-row box (21 Dec 2026: one moment across the whole row was one huge picture)
export function inRows(boxes) {
  const half = (b) => b.k !== "numbers" && (b.k !== "moments" || b.rows.length < 3), rest = [...boxes], out = [];
  while (rest.length) {
    const b = rest.shift(), j = half(b) ? rest.findIndex(half) : -1;
    if (j < 0) out.push({ ...b, wide: true });
    else out.push({ ...b, wide: false }, { ...rest.splice(j, 1)[0], wide: false });
  }
  return out;
}
