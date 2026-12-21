// echoclip.link/admin (19 Dec 2026): the page for Admins, a role above Moderator. It is not the main admin page
// (sonela.app/admin stays the owner's alone, by email): Admins find accounts by @name, name or Discord name, see an
// account's share links, look a share link up, and can sign an account out everywhere, unlink its Discord or delete
// it (5 deletes a day per Admin), and change whether it's found in search and shows its numbers. Clearing parts of a
// profile, notes, @name and suspension are /mod's actions (an Admin is a full moderator there). Like /mod, nobody here sees an email address. Moderators, Admins and the owner's
// own account can't be touched from here.
const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;
export const DELETES_A_DAY = 5;
/// rows a list shows at once
const PAGE = 25;
/// a share link's columns for the page (thumb = it has a picture at /s/<id>.jpg)
const SHARE_COLS = "s.id, s.slug, s.title, s.kind, s.created, s.expires, s.views, s.hidden, s.hidden_why, s.public, s.once, s.dur, s.thumb, s.user_id, s.key";
/// a link for the page: its preview picture (a clip's /s/<id>.jpg; a picture's own file, but never a view-once one, so
/// looking at the list doesn't use up its one view), without the storage key
export const forPage = ({ key, ...s }) => {
  const ext = (/\.(png|jpe?g|webp)$/i.exec(String(key || "")) || [])[1];
  const pic = s.kind === "image" ? (ext && !s.once ? `/s/${s.id}.${ext.toLowerCase()}` : "") : s.thumb ? `/s/${s.id}.jpg` : "";
  return { ...s, pic };
};

/// who may use this page: the owner (signed in on the website, label "admin") or an Admin (mods.level "admin", modFrom's staff)
export const isStaffAdmin = (mod) => !!mod && (mod.label === "admin" || mod.staff === true);

/// what the search matches: "@name" = the @name only, a Discord ID (17-20 digits) = exactly that account, else @name, name
/// or Discord name (LIKE, so % and _ are escaped)
export function findWhere(q) {
  const s = String(q || "").trim().replace(/^<@!?(\d+)>$/, "$1").slice(0, 40); // a copied mention is <@ID>
  if (s.length < 2) return null;
  if (/^\d{17,20}$/.test(s)) return { sql: "u.discord_id = ?", args: [s] };
  const like = "%" + s.replace(/^@/, "").replace(/[\\%_]/g, (c) => "\\" + c) + "%";
  return s.startsWith("@")
    ? { sql: "p.handle LIKE ? ESCAPE '\\'", args: [like] }
    : { sql: "(p.handle LIKE ? ESCAPE '\\' OR p.name LIKE ? ESCAPE '\\' OR u.discord_name LIKE ? ESCAPE '\\')", args: [like, like, like] };
}

/// a share link from what an Admin pasted: the full address, /s/<id or name>, or the id / name alone
export function shareKeyOf(text) {
  const s = String(text || "").trim();
  const m = s.match(/\/s\/([^/?#\s]+)/);
  return (m ? m[1] : s).replace(/\.(mp4|jpe?g|png|webp)$/i, "").toLowerCase().slice(0, 80);
}

/// L = what index.js lends: modFrom, json, fail, body, allow, modLog, discordUnlink, deleteAccount, isAdminEmail
export function staffRoutes(L) {
  const all = async (env, sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
  const guard = async (req, env) => {
    const mod = await L.modFrom(req, env);
    if (!isStaffAdmin(mod)) return { no: L.fail(mod ? "Only Admins can use this page" : "Sign in first", mod ? 403 : 401) };
    if (!(await L.allow(env, `staff:${mod.user.id}`, 300, 3600))) return { no: L.fail("Slow down a little", 429) };
    return { mod };
  };
  const person = async (env, id) => env.DB.prepare(`SELECT u.id, u.plan, u.created AS joined, u.discord_name, u.used_bytes, p.handle, p.name, p.created AS since, p.avatar, p.listed, p.counts,
      (SELECT level FROM mods m WHERE m.user_id = u.id) AS role, (SELECT COUNT(*) FROM shares s WHERE s.user_id = u.id) AS links,
      (SELECT MAX(last_seen) FROM sessions x WHERE x.user_id = u.id) AS seen
    FROM users u LEFT JOIN profiles p ON p.user_id = u.id WHERE u.id = ? AND u.plan != 'device'`).bind(String(id || "")).first();
  const linksOf = (env, id) => all(env, `SELECT id, slug, title, kind, created, expires, views, hidden, hidden_why, public, once, dur, thumb, user_id, key
    FROM shares s WHERE user_id = ? ORDER BY created DESC LIMIT 300`, id);
  // the page itself: echoclip.link/admin (sonela.app/admin is the owner's main admin page, served by the hub)
  const page = (req, env, url) => env.ASSETS.fetch(new Request(new URL("/staff", url), { headers: req.headers }));
  return {
    "GET /admin": page, "GET /admin.html": page,
    "GET /staff/me": async (req, env) => {
      const g = await guard(req, env); if (g.no) return g.no;
      const used = await env.DB.prepare("SELECT n, reset FROM limits WHERE k = ?").bind(`staffdel:${g.mod.user.id}`).first();
      return L.json({ name: g.mod.label, deletesLeft: Math.max(0, DELETES_A_DAY - (used && used.reset > now() ? used.n : 0)) });
    },
    "GET /staff/find": async (req, env, url) => {
      const g = await guard(req, env); if (g.no) return g.no;
      const w = findWhere(url.searchParams.get("q"));
      if (!w) return L.fail("Type at least 2 letters");
      const list = await all(env, `SELECT u.id, u.plan, u.discord_name, p.handle, p.name, p.created AS since, u.created AS joined
        FROM users u LEFT JOIN profiles p ON p.user_id = u.id WHERE u.plan != 'device' AND ${w.sql} ORDER BY p.handle LIMIT 40`, ...w.args);
      return L.json({ list });
    },
    "GET /staff/person": async (req, env, url) => {
      const g = await guard(req, env); if (g.no) return g.no;
      const p = await person(env, url.searchParams.get("id"));
      if (!p) return L.fail("No such account", 404);
      return L.json({ person: p, links: (await linksOf(env, p.id)).map(forPage) });
    },
    "GET /staff/share": async (req, env, url) => {
      const g = await guard(req, env); if (g.no) return g.no;
      const k = shareKeyOf(url.searchParams.get("q"));
      if (!k) return L.fail("Paste a share link");
      const s = await env.DB.prepare(`SELECT ${SHARE_COLS}, p.handle, p.avatar
        FROM shares s LEFT JOIN profiles p ON p.user_id = s.user_id WHERE s.id = ? OR s.slug = ?`).bind(k, k).first();
      return s ? L.json({ share: forPage(s) }) : L.fail("No share link like that", 404);
    },
    // every share link, 25 at a time: sort = new (newest first) | views (most played) | hidden (taken down) |
    // people (who shares the most: links, plays, newest); q = words in the title or the owner's @name; at = how many to skip
    "GET /staff/links": async (req, env, url) => {
      const g = await guard(req, env); if (g.no) return g.no;
      const sort = ["views", "hidden", "people"].includes(url.searchParams.get("sort")) ? url.searchParams.get("sort") : "new";
      const at = Math.max(0, Math.min(5000, Math.floor(Number(url.searchParams.get("at")) || 0)));
      const q = String(url.searchParams.get("q") || "").trim().replace(/^@/, "").slice(0, 60), like = "%" + q.replace(/[\\%_]/g, (c) => "\\" + c) + "%";
      // the owner's own admin page (sonela.app/admin) also shows emails; Admins never see them
      const mail = g.mod.label === "admin" ? "u.email" : "NULL AS email", users = "LEFT JOIN users u ON u.id = s.user_id";
      if (sort === "people") {
        const rows = ((await env.DB.prepare(`SELECT s.user_id, p.handle, p.name, p.avatar, ${mail}, COUNT(*) AS links, COALESCE(SUM(s.views), 0) AS views,
          MAX(s.created) AS last, SUM(s.hidden > 0) AS hidden FROM shares s LEFT JOIN profiles p ON p.user_id = s.user_id ${users}
          ${q ? "WHERE p.handle LIKE ? ESCAPE '\\' OR p.name LIKE ? ESCAPE '\\'" : ""} GROUP BY s.user_id ORDER BY links DESC, views DESC LIMIT ${PAGE + 1} OFFSET ?`)
          .bind(...(q ? [like, like] : []), at).all()).results) || [];
        return L.json({ people: rows.slice(0, PAGE), more: rows.length > PAGE });
      }
      const where = [sort === "hidden" ? "s.hidden > 0" : "1", q ? "(s.title LIKE ? ESCAPE '\\' OR p.handle LIKE ? ESCAPE '\\')" : "1"].join(" AND ");
      const rows = ((await env.DB.prepare(`SELECT ${SHARE_COLS}, p.handle, p.avatar, ${mail}
        FROM shares s LEFT JOIN profiles p ON p.user_id = s.user_id ${users} WHERE ${where} ORDER BY ${sort === "views" ? "s.views DESC, s.created DESC" : "s.created DESC"} LIMIT ${PAGE + 1} OFFSET ?`)
        .bind(...(q ? [like, like] : []), at).all()).results) || [];
      return L.json({ links: rows.slice(0, PAGE).map(forPage), more: rows.length > PAGE });
    },
    // { id, what: signout | discord | delete, confirm: their @name (delete) }
    "POST /staff/act": async (req, env) => {
      const g = await guard(req, env); if (g.no) return g.no;
      const b = await L.body(req);
      const u = await env.DB.prepare("SELECT * FROM users WHERE id = ? AND plan != 'device'").bind(String(b.id || "")).first();
      if (!u) return L.fail("No such account", 404);
      if (L.isAdminEmail(env, u.email)) return L.fail("That's the owner's account");
      if (await env.DB.prepare("SELECT 1 FROM mods WHERE user_id = ?").bind(u.id).first()) return L.fail("Moderators and Admins can only be changed by the owner", 403);
      const p = await env.DB.prepare("SELECT handle FROM profiles WHERE user_id = ?").bind(u.id).first();
      const on = p ? "@" + p.handle : "an account without a profile", who = g.mod.label;
      if (b.what === "signout") {
        const r = await env.DB.prepare("DELETE FROM sessions WHERE user_id = ?").bind(u.id).run();
        await L.modLog(env, who, "signed out everywhere", on, "", u.id);
        return L.json({ ok: true, gone: (r.meta || r).changes || 0 });
      }
      if (b.what === "privacy") {
        if (!p) return L.fail("They have no profile", 404);
        const set = {};
        if (typeof b.listed === "boolean") set.listed = b.listed ? 1 : 0;
        if (typeof b.counts === "boolean") set.counts = b.counts ? 1 : 0;
        const keys = Object.keys(set);
        if (!keys.length) return L.fail("Nothing to change");
        await env.DB.prepare(`UPDATE profiles SET ${keys.map((k) => `${k} = ?`).join(", ")} WHERE user_id = ?`).bind(...keys.map((k) => set[k]), u.id).run();
        await L.modLog(env, who, "changed privacy", on, keys.map((k) => `${k} ${set[k] ? "on" : "off"}`).join(", "), u.id);
        return L.json({ ok: true });
      }
      if (b.what === "discord") {
        if (!u.discord_id) return L.fail("No Discord linked");
        await L.discordUnlink(env, u);
        await L.modLog(env, who, "unlinked Discord", on, u.discord_name || "", u.id);
        return L.json({ ok: true });
      }
      if (b.what === "delete") {
        const want = p ? p.handle : u.id.slice(0, 8);
        if (String(b.confirm || "").trim().replace(/^@/, "").toLowerCase() !== want.toLowerCase()) return L.fail(`Type ${p ? "@" + want : want} to confirm`);
        if (!(await L.allow(env, `staffdel:${g.mod.user.id}`, DELETES_A_DAY, DAY))) return L.fail(`That's ${DELETES_A_DAY} deletes today - more tomorrow`, 429);
        const r = await L.deleteAccount(new Request("https://echoclip.link/", { method: "POST", body: JSON.stringify({ confirm: u.email }) }), u, env);
        if (r.ok) await L.modLog(env, who, "deleted account", on, "", null);
        return r;
      }
      return L.fail("Unknown action");
    },
  };
}
