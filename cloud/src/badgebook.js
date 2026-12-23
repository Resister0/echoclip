// Which badges there are, and how each one looks: the ones written in badges.js with what the admin page changed laid over
// them, and the ones made there. So a badge can be added, changed or taken away without a deploy or a new Echo. The table
// only holds what differs: a badge nobody touched still comes from the code, and an empty table is Echo as it always was.
import { BADGES, BADGE_LOOK, BADGE_ORDER, BADGE_TIER, BADGE_TIP_CSS, GIVEN, MOD_BADGES } from "./badges.js";
import { dbKey } from "./dbretry.js";
import { RULES } from "./earned.js";
import { sniff } from "./look.js";

/// def = JSON with the changed fields (all of them for a badge made on the admin page). gone = when it was taken away, 0 = there.
/// The row "*order" holds the order as a list of ids.
export const KIND_TABLES = ["CREATE TABLE IF NOT EXISTS badge_kinds (id TEXT PRIMARY KEY, def TEXT NOT NULL, gone INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL)"];
/// medal = the six-sided one, round, wide = with its name next to the icon, pic = a picture of its own (still or a short GIF / WebP loop)
export const SHAPES = ["medal", "round", "wide", "pic"];
/// Echo does something with these (roles, Premium, the thank-you page, the pricing page), so they can be changed but not taken away
export const KEPT = ["founder", "admin", "mod", "team", "premium", "early_premium", "tester", "tipped"];
/// who runs Echo: never given by a moderator
const STAFF = ["founder", "admin", "mod", "team"];
export const PIC_MAX = 300_000;
const ORDER = "*order", KEEP_MS = 30_000, MOST = 80;
const now = () => Math.floor(Date.now() / 1000);

const fromCode = (id) => {
  const [name, about, icon, color] = BADGES[id], rule = RULES[id];
  return { id, name, about, icon, color, tier: BADGE_TIER[id] || 1, shape: "medal", pic: "", how: rule ? "rule" : GIVEN.includes(id) ? "hand" : "self",
    ...(rule ? { kind: rule[0], n: rule[1] } : {}), mods: MOD_BADGES.includes(id) };
};

/// the saved order with everything it doesn't know put in: a badge from the code after the one it follows there, a made one before Early
function orderOf(saved, ids) {
  const out = saved.filter((k, i) => ids.includes(k) && saved.indexOf(k) === i);
  for (const k of BADGE_ORDER) if (!out.includes(k)) { const at = out.indexOf(BADGE_ORDER[BADGE_ORDER.indexOf(k) - 1]); out.splice(at + 1, 0, k); }
  for (const k of ids) if (!out.includes(k)) { const e = out.indexOf("early"); out.splice(e === out.length - 1 ? e : out.length, 0, k); }
  return out;
}

/// The rows of badge_kinds -> { list: every badge in order (taken away ones too, with gone), defs: { id: badge } of the ones that
/// are there, order: their ids, hand: given by hand, mods: a moderator may give, rules: { id: [kind, number] } }
export function bookOf(rows) {
  const parse = (t) => { try { return JSON.parse(t); } catch { return null; } };
  const own = {}; let saved = [];
  for (const r of rows || []) {
    const d = typeof r.def === "string" ? parse(r.def) : null;
    if (r.id === ORDER) saved = Array.isArray(d) ? d : [];
    else if (d && typeof d === "object" && (BADGES[r.id] || (d.name && d.icon && d.color))) own[r.id] = { d, gone: r.gone || 0 };
  }
  const ids = [...new Set([...Object.keys(BADGES), ...Object.keys(own)])];
  const list = orderOf(saved, ids).map((id) => {
    const o = own[id], base = BADGES[id] ? fromCode(id) : { id, about: "", tier: 1, shape: "medal", pic: "", how: "hand", mods: false, made: true };
    const b = { ...base, ...(o ? o.d : {}), id };
    return { ...b, ...(BADGES[id] && o && Object.keys(o.d).length ? { changed: true } : {}), ...(KEPT.includes(id) ? { kept: true } : o && o.gone ? { gone: o.gone } : {}) };
  });
  const here = list.filter((b) => !b.gone), defs = Object.fromEntries(here.map((b) => [b.id, b])), hand = here.filter((b) => b.how === "hand");
  return { list, defs, order: here.map((b) => b.id), hand: hand.map((b) => b.id), mods: hand.filter((b) => b.mods && !STAFF.includes(b.id)).map((b) => b.id),
    rules: Object.fromEntries(here.filter((b) => b.how === "rule").map((b) => [b.id, [b.kind, b.n]])) };
}

let kept = new WeakMap();
/// The badges as they are now, read at most every 30 seconds per server copy. When the table can't be read the last answer stays.
export async function book(env, t = Date.now()) {
  const db = dbKey(env), c = kept.get(db);
  if (c && t - c.at < KEEP_MS) return c.b;
  let b = c ? c.b : null;
  try { b = bookOf((await env.DB.prepare("SELECT id, def, gone FROM badge_kinds").all()).results); }
  catch { b = b || bookOf([]); }   // no table yet: the ones in the code
  kept.set(db, { at: t, b });
  return b;
}

const words = (v, max) => String(v ?? "").replace(/[\u0000-\u001f\u007f]/g, " ").replace(/\s+/g, " ").trim().slice(0, max);
/// an id from the name: small letters, never one that was used before (its rows in badges would come back to life), and never
/// with "premium" in it, which Echo reads as a badge that runs with the plan
function newId(name, used) {
  const s = name.toLowerCase().normalize("NFKD").replace(/[^a-z0-9]+/g, "_").replace(/premium/g, "prem").replace(/^_+|_+$/g, "").slice(0, 24) || "badge";
  used = [...used, "constructor"];   // every plain object has that one already
  let id = s;
  for (let i = 2; used.includes(id); i++) id = `${s}_${i}`;
  return id;
}

/// What the admin page sent -> { d } (checked) or { error }. old = the badge as it is, null for a new one.
export function cleanKind(b, old) {
  const has = (k) => b[k] !== undefined, d = {}, from = old || {};
  const name = has("name") ? words(b.name, 30) : from.name, about = has("about") ? words(b.about, 140) : from.about;
  if (!name) return { error: "It needs a name" };
  if (!about) return { error: "It needs a line that says what it's for" };
  const icon = has("icon") ? String(b.icon).trim() : from.icon, color = has("color") ? String(b.color).trim().toLowerCase() : from.color;
  // the app reads the same signs and lengths (lib_profile.rs icon_path)
  if (!icon || icon.length >= 600 || !/^[Mm][\d\s.,\-MmLlHhVvCcSsQqTtAaZz]+$/.test(icon)) return { error: "Pick an icon, or paste a path of 24 by 24 (up to 600 signs)" };
  if (!/^#[0-9a-f]{6}$/.test(color || "")) return { error: "The colour needs to look like #7c5cff" };
  const tier = has("tier") ? Number(b.tier) : from.tier || 1, shape = has("shape") ? String(b.shape) : from.shape || "medal";
  if (![1, 2, 3].includes(tier)) return { error: "How rare it is goes from 1 to 3" };
  if (!SHAPES.includes(shape)) return { error: "That shape doesn't exist" };
  Object.assign(d, { name, about, icon, color, tier, shape });
  // how somebody gets one can only be picked for a badge made here: the others are wired up in the code. Their number can change
  const how = old && !old.made ? old.how : has("how") ? String(b.how) : from.how || "hand";
  if (!["hand", "rule", "self"].includes(how) || (how === "self" && (!old || old.made))) return { error: "It's given by hand or by a rule" };
  if (how === "rule") {
    const kind = old && !old.made ? old.kind : has("kind") ? String(b.kind) : from.kind, n = has("n") ? Number(b.n) : from.n;
    if (!["views", "likes", "months", "friends"].includes(kind)) return { error: "A rule counts views, likes, months or friends" };
    if (!Number.isInteger(n) || n < 1 || n > 1e9) return { error: "The rule needs a whole number" };
    Object.assign(d, { kind, n });
  }
  Object.assign(d, { how, mods: how === "hand" && !(old && STAFF.includes(old.id)) && (has("mods") ? !!b.mods : !!from.mods) });
  return { d };
}

/// a data: address -> { bytes, type } or { error }
export function picOf(data) {
  const m = /^data:image\/[a-z+]+;base64,([A-Za-z0-9+/=]+)$/.exec(String(data || ""));
  if (!m || m[1].length > PIC_MAX * 1.4) return { error: m ? "That picture is too big - up to 300 KB" : "That isn't a picture" };
  let raw = ""; try { raw = atob(m[1]); } catch { return { error: "That isn't a picture" }; }
  const bytes = Uint8Array.from(raw, (c) => c.charCodeAt(0)), type = sniff(bytes);
  if (bytes.length > PIC_MAX) return { error: "That picture is too big - up to 300 KB" };
  return ["image/png", "image/webp", "image/gif", "image/jpeg"].includes(type) ? { bytes, type } : { error: "That needs to be a PNG, JPG, WebP or GIF" };
}

/// The admin page's Badges: { act: "save" (id empty = a new one, picdata = a new picture), "gone", "back", "reset", "order" (ids) }
/// -> { ok, id, kinds } or { error, status }
export async function kindSet(env, b, log = async () => {}) {
  const bad = (error, status = 400) => ({ error, status });
  kept = new WeakMap();                       // this server copy shows it at once, the others within half a minute
  const B = await book(env), old = B.list.find((x) => x.id === b.id) || null, act = String(b.act || "");
  const put = (id, def, gone = 0) => env.DB.prepare("INSERT INTO badge_kinds (id, def, gone, at) VALUES (?, ?, ?, ?) ON CONFLICT (id) DO UPDATE SET def = excluded.def, gone = excluded.gone, at = excluded.at").bind(id, JSON.stringify(def), gone, now()).run();
  const defOf = async (id) => { const r = await env.DB.prepare("SELECT def FROM badge_kinds WHERE id = ?").bind(id).first(); try { return r ? JSON.parse(r.def) : {}; } catch { return {}; } };
  const done = async (id) => { kept = new WeakMap(); return { ok: true, id, kinds: (await book(env)).list }; };
  if (act === "order") {
    const ids = Array.isArray(b.ids) ? b.ids.map(String) : [];
    if (new Set(ids).size !== ids.length || !ids.every((k) => B.list.some((x) => x.id === k))) return bad("The list changed meanwhile - load the page again", 409);
    await put(ORDER, ids);
    return done("");
  }
  if (act === "save") {
    if (b.id && !old) return bad("That badge doesn't exist", 404);
    if (!old && B.list.filter((x) => x.made).length >= MOST) return bad(`${MOST} badges of your own is the most`);
    const c = cleanKind(b, old);
    if (c.error) return bad(c.error);
    const twin = B.list.find((x) => !x.gone && x.id !== b.id && x.name.toLowerCase() === c.d.name.toLowerCase());
    if (twin) return bad("There's already a badge with that name", 409);
    const id = old ? old.id : newId(c.d.name, B.list.map((x) => x.id));
    let pic = old ? old.pic || "" : "";
    if (b.picdata) {
      const p = picOf(b.picdata);
      if (p.error) return bad(p.error);
      const h = [...new Uint8Array(await crypto.subtle.digest("SHA-256", p.bytes))].slice(0, 6).map((x) => x.toString(16).padStart(2, "0")).join("");
      // a new picture gets a new address, so nobody keeps seeing the old one; the old file stays for pages that are open
      await env.BUCKET.put(`badge/${id}-${h}`, p.bytes, { httpMetadata: { contentType: p.type } });
      pic = `/badge/${id}-${h}`;
    }
    if (c.d.shape === "pic" && !pic) return bad("Pick a picture first");
    const full = { ...c.d, ...(pic ? { pic } : {}) };
    // of a badge from the code only what differs is kept, so a later change in the code still shows
    const plain = BADGES[id] ? fromCode(id) : null;
    const def = plain ? Object.fromEntries(Object.entries(full).filter(([k, v]) => plain[k] !== v)) : full;
    await put(id, def, old && old.gone ? old.gone : 0);
    await log(old ? "changed badge" : "made badge", c.d.name, old ? Object.keys(full).filter((k) => (old[k] ?? "") !== full[k]).join(", ") : "");
    return done(id);
  }
  if (!old) return bad("That badge doesn't exist", 404);
  if (act === "gone") {
    if (old.kept) return bad("Echo uses this one, so it can't be taken away");
    await put(old.id, await defOf(old.id), now());
    await log("took badge away for everyone", old.name);
    return done(old.id);
  }
  if (act === "back") {
    await put(old.id, await defOf(old.id), 0);
    await log("brought badge back", old.name);
    return done(old.id);
  }
  if (act === "reset") {
    if (old.made) return bad("There's no first version of this one");
    await put(old.id, {}, old.gone || 0);
    await log("put badge back as it was", old.name);
    return done(old.id);
  }
  return bad("Unknown action");
}

/// GET /badge/<id>-<number>: a badge's own picture. Open to everyone, like the profile pages that show it.
export async function badgePic(env, path) {
  const m = /^\/badge\/([a-z0-9_]{1,30}-[0-9a-f]{12})$/.exec(path), o = m && await env.BUCKET.get(`badge/${m[1]}`);
  if (!o) return new Response("not found", { status: 404 });
  return new Response(o.body, { headers: { "content-type": (o.httpMetadata && o.httpMetadata.contentType) || "image/png", "cache-control": "public, max-age=31536000, immutable", "x-content-type-options": "nosniff", "content-security-policy": "sandbox" } });
}

/// The admin page's scripts as the one it goes out as, with the site's own badge styles in front so its preview is the real thing.
export const adminScript = ({ pages, badges, js, medal }) => `const BADGE_CSS = ${JSON.stringify(medal + BADGE_TIP_CSS)}, BADGE_LOOK = ${JSON.stringify(BADGE_LOOK)};\n${pages}\n${badges}\n${js}`;

/// POST /admin/badge (admin): { handle, badge, on, note } gives or takes one, { act, ... } changes the badges themselves. One
/// address for both, since sonela.app/admin lets this one through.
export function badgeRoutes({ adminDenied, body, json, fail, badgeSet, log }) {
  return {
    "POST /admin/badge": async (req, env) => {
      const no = await adminDenied(req, env);
      if (no) return no;
      if (Number(req.headers.get("content-length") || 0) > PIC_MAX * 1.5) return fail("That picture is too big - up to 300 KB", 413);
      const b = await body(req);
      const r = b.act ? await kindSet(env, b, (what, name, detail) => log(env, "admin", what, name, detail)) : await badgeSet(env, b);
      return r.error ? fail(r.error, r.status) : json(r);
    },
  };
}
