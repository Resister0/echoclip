// What a moderator can do about one clip link, comment or person, as a list with its small forms: GET /mod/menu. The website's
// "more" menu (site/account.js) and Echo draw the same list, and both send the answer to POST /mod/do, so a new action here
// shows up in both without an update. The words are in site/modforms.js; the work is done by the calls of mod.js, with their rights.
import { FORMS, PARTS } from "../site/modforms.js";
import { suspension } from "./mod.js";
import { commentOf } from "./social.js";
import { book } from "./badgebook.js";

const OK = "M5 12.5l4.5 4.5L19 7.5";
const HIDE = "M3 3l18 18 M10.6 5.1A10 10 0 0 1 12 5c6.5 0 10 7 10 7a17 17 0 0 1-3.2 4.2 M6.6 6.6A17 17 0 0 0 2 12s3.5 7 10 7a9.6 9.6 0 0 0 5.4-1.6 M9.9 9.9a3 3 0 0 0 4.2 4.2";
const STOP = "M5.6 5.6l12.8 12.8 M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z";

/// x = { kind: "s" | "c" | "u", target, handle, self, suspended, open, listed, person?, own? }, m = the moderator (mod.js rightsOf); own = it's
/// about the moderator, somebody else closes those reports (mod.js staffStop).
/// Each line: { id, label, icon, danger?, form?, href?, gone?, off? }; without a form it's done at once, gone = the page isn't there afterwards,
/// off = the clip isn't in Community's lists any more
export function actionsOf(x, m) {
  const admin = m.label === "admin", full = admin || m.level !== "helper", at = "@" + x.handle, them = x.handle && !x.self;
  return [
    x.open > 0 && !x.own && { id: "dismiss", label: "Nothing wrong with it", icon: OK },
    x.kind === "u" && full && x.person && { id: "badges", label: "Badges…", icon: "M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.3-4.1 5.9-.9z", form: FORMS.badges(at, x.person.given, x.person.givable) },
    x.kind === "u" && admin && them && { id: "role", label: "Role…", icon: "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z", form: FORMS.role(at, x.person?.role || "") },
    (x.kind === "s" || x.handle) && { id: "page", label: "Moderation actions", icon: "M7 17L17 7M8 7h9v9", href: "/mod?who=" + encodeURIComponent(x.kind === "s" ? "/s/" + x.target : at) },
    x.kind === "s" && !x.self && { id: "hide", label: "Hide the link…", icon: HIDE, danger: true, gone: true, form: FORMS.hide() },
    x.kind === "s" && !x.self && x.listed && { id: "unlist", label: "Take it off the Community page…", icon: "M5 12h14", danger: true, off: true, form: FORMS.unlist() },
    x.kind === "c" && !x.self && { id: "hidec", label: "Hide this comment…", icon: HIDE, danger: true, form: FORMS.hidec() },
    x.kind === "u" && x.handle && { id: "clean", label: "Clear parts of the profile…", icon: "M4 20h16 M7 20l2-9h6l2 9 M12 11V4", danger: true, form: FORMS.clean(x.handle) },
    full && them && (x.suspended ? { id: "lift", label: "Lift the suspension…", icon: OK, form: FORMS.lift(at) } : { id: "suspend", label: `Suspend${x.kind === "u" ? "" : " " + at}…`, icon: STOP, danger: true, form: FORMS.suspend(at, admin) }),
  ].filter(Boolean);
}

/// an answer as the calls it stands for: [[what, body]], or null for one that isn't in the list. Who and what it's about comes
/// from the server's own look at the target, never from the answer
export function callsOf(act, x, v) {
  const who = "@" + x.handle, id = x.target, plain = { why: v.why, mail: v.mail === true };
  switch (act) {
    case "dismiss": return [["dismiss", { kind: x.kind, target: id }]];
    case "hide": case "unlist": case "hidec": return [[act, { id, ...plain }]];
    case "clean": return [["clean", { who, parts: PARTS.map((p) => p[0]).filter((k) => v[k] === true), ...plain }]];
    case "suspend": return Number(v.days) ? [["suspend", { who, days: v.days, hide: v.hide === true, ...plain }]] : null;
    case "lift": return [["suspend", { who, days: 0, why: v.why }]];
    case "role": return [["role", { who, role: v.role }]];
    case "badges": return x.person.givable.map((b) => b[0]).filter((k) => typeof v[k] === "boolean" && v[k] !== x.person.given.includes(k)).map((k) => ["badge", { who, badge: k, on: v[k] }]);
    default: return null;
  }
}

/// L = { json, fail, reportKey, REASONS, badgesOf, run(what, body) } from index.js, run = the /mod/ call with its own check of rights
async function modMenu(L, env, mod, what, b, url) {
  const q = (k) => (what === "do" ? b[k] : url.searchParams.get(k));
  const [kind, target] = L.reportKey(q("kind"), q("target"));
  const one = (sql, ...a) => env.DB.prepare(sql).bind(...a).first();
  const row = kind === "s" ? await one("SELECT id, user_id, public, title FROM shares WHERE id = ?1 OR slug = ?1", target)
    : kind === "c" ? await commentOf(env, target) : await one("SELECT user_id FROM profiles WHERE handle = ?", target);
  if (!row) return L.fail(kind === "s" ? "No share link with that id" : kind === "c" ? "That comment is gone" : "Nobody has that @name", 404);
  const key = kind === "s" ? row.id : target;
  const [p, sus, open] = await Promise.all([one("SELECT handle FROM profiles WHERE user_id = ?", row.user_id), suspension(env, row.user_id),
    env.DB.prepare("SELECT reason FROM reports WHERE status = 'open' AND kind = ? AND target = ? ORDER BY created DESC LIMIT 50").bind(kind, key).all()]);
  const list = open.results || [];
  const x = { kind, target: key, handle: p ? p.handle : "", self: row.user_id === mod.user.id, own: row.user_id === mod.user.id && mod.label !== "admin" && !L.isOwner(mod.user), suspended: !!sus, open: list.length, listed: kind === "s" && row.public === 1 };
  if (kind === "u") {
    const B = await book(env), owner = mod.label === "admin", role = owner ? await one("SELECT level FROM mods WHERE user_id = ?", row.user_id) : null;
    const given = ((await env.DB.prepare("SELECT badge FROM badges WHERE user_id = ?").bind(row.user_id).all()).results || []).map((r) => r.badge);
    x.person = { given, givable: (owner ? B.hand : B.mods).map((k) => [k, B.defs[k].name]), role: role ? role.level : "" };
  }
  const items = actionsOf(x, mod);
  if (what === "menu") return L.json({ title: "Moderation", handle: x.handle, suspended: x.suspended, open: x.open, reasons: [...new Set(list.map((r) => L.REASONS[r.reason] || r.reason))], items });
  const act = items.find((i) => i.id === b.act && !i.href), v = b.v && typeof b.v === "object" ? b.v : {};
  const calls = act && callsOf(act.id, x, v);
  if (!calls) return L.fail("That can't be done here (anymore). Open the menu again.", 400);
  for (const [name, body] of calls) {
    const r = await L.run(name, body);
    if (!r.ok) return r;
  }
  return L.json({ ok: true, gone: !!act.gone, off: !!act.off });
}

/// both for helpers and up: modApi in index.js has checked who asks and how often
export const MENU_ROUTES = { "GET /mod/menu": modMenu, "POST /mod/do": modMenu };
