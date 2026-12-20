// The admin page's People tab: every account in one list - plan, storage, profile, badges (and since when), moderator,
// suspension, last seen - so one person can be found by anything and handled in one place.
import { BADGES, GIVEN } from "./badges.js";

const now = () => Math.floor(Date.now() / 1000);
const rows = async (env, sql, ...v) => { try { return ((await env.DB.prepare(sql).bind(...v).all()).results) || []; } catch { return []; } };

/// one account row (+ what the other tables say about it) -> what the admin page gets
export function personOf(u, x) {
  const sub = String(u.polar_sub || "");
  const gift = sub.startsWith("gift:");
  return {
    email: u.email, plan: u.plan, used: u.used || 0, quota: u.quota || 0, created: u.created, seen: u.seen || 0,
    handle: u.handle || "", name: u.name || "", avatar: u.handle && u.avatar ? `/u/${u.handle}/avatar.jpg?v=${u.avatar}` : "",
    listed: u.handle ? u.listed !== 0 : true, counts: u.counts !== 0, followers: u.followers || 0, links: u.links || 0, discord: u.discord_name || "", did: u.discord_id || "", dmade: u.discord_made === 1,
    // paid = a running Polar subscription; gift = Premium given by hand (until = its end, 0 = until taken away)
    pay: gift ? "gift" : sub && u.plan !== "free" ? "paid" : "", until: gift ? u.plan_until || 0 : u.plan_ends || 0,
    // what the subscription brings in a month, in cents (-1 = from before that was kept)
    ...(sub && !gift ? { cents: u.sub_cents ?? -1, cur: (u.sub_currency || "EUR").toUpperCase() } : {}),
    // a plan given by hand next to a paid one (planstate.js): its GB while it's on, 0 = none
    given: !gift && u.gift_gb > 0 && (!u.gift_until || u.gift_until > now()) ? u.gift_gb : 0,
    over: u.over_since || 0, badges: x.badges || {}, ...(x.tips ? { tips: x.tips } : {}), mod: x.mod || "", susp: x.susp === undefined ? null : x.susp,
  };
}

/// GET /admin/stats -> people: { list, badges } (badges = the ones given by hand, with name, meaning and colour for the page)
export async function peopleList(env) {
  const t = now();
  const list = await rows(env, `SELECT u.id, u.email, u.plan, u.used_bytes AS used, u.quota_bytes AS quota, u.created, u.polar_sub, u.sub_cents, u.sub_currency, u.plan_until,
      u.plan_ends, u.over_since, u.discord_name, u.discord_id, u.discord_made, u.gift_gb, u.gift_until, p.handle, p.name, p.avatar, p.listed, p.counts,
      (SELECT MAX(last_seen) FROM sessions s WHERE s.user_id = u.id) AS seen,
      (SELECT COUNT(*) FROM follows f WHERE f.followee = u.id) AS followers,
      (SELECT COUNT(*) FROM shares s WHERE s.user_id = u.id AND (s.expires = 0 OR s.expires > ?)) AS links
      FROM users u LEFT JOIN profiles p ON p.user_id = u.id WHERE u.plan != 'device' ORDER BY u.created DESC LIMIT 5000`, t);
  const by = {};
  const of = (id) => (by[id] = by[id] || { badges: {} });
  for (const b of await rows(env, "SELECT user_id, badge, at FROM badges")) of(b.user_id).badges[b.badge] = b.at;
  for (const x of await rows(env, "SELECT user_id, COUNT(*) AS n, SUM(cents) AS cents, MAX(currency) AS cur, MAX(at) AS at FROM tips WHERE state = 'paid' AND test = 0 AND user_id IS NOT NULL GROUP BY user_id")) of(x.user_id).tips = { n: x.n, cents: x.cents, cur: x.cur, at: x.at };
  for (const m of await rows(env, "SELECT user_id, level FROM mods")) of(m.user_id).mod = m.level || "mod";
  // until 0 = for good (-1 here, so "not suspended" can stay null)
  for (const s of await rows(env, "SELECT user_id, until FROM suspended WHERE until = 0 OR until > ?", t)) of(s.user_id).susp = s.until || -1;
  return {
    list: list.map((u) => personOf(u, by[u.id] || {})),
    badges: GIVEN.filter((k) => BADGES[k]).map((k) => ({ id: k, name: BADGES[k][0], about: BADGES[k][1], icon: BADGES[k][2], color: BADGES[k][3] })),
  };
}

/// POST /admin/person { who: email, what, ... }: the admin's account actions that /mod doesn't have (it only knows @names).
///   signout - every browser and Echo has to sign in again; privacy {listed?, counts?}; discord - unlink;
///   delete {confirm: their email} - the account and everything in it, as if they pressed Delete themselves (a running paid plan refuses)
/// L = what index.js lends: adminDenied, userFromToken, body, json, fail, modLog, discordUnlink, deleteAccount, isAdminEmail
export function peopleRoutes(L) {
  return {
    "POST /admin/person": async (req, env) => {
      const denied = await L.adminDenied(req, env); if (denied) return denied;
      const b = await L.body(req), email = String(b.who || "").trim().toLowerCase();
      const u = email && await env.DB.prepare("SELECT * FROM users WHERE email = ? AND plan != 'device'").bind(email).first();
      if (!u) return L.fail("No account with that email", 404);
      const p = await env.DB.prepare("SELECT handle FROM profiles WHERE user_id = ?").bind(u.id).first();
      const on = p ? "@" + p.handle : "an account without a profile", log = (what, detail) => L.modLog(env, "admin", what, on, detail || "", u.id);
      if (b.what === "signout") {
        const r = await env.DB.prepare("DELETE FROM sessions WHERE user_id = ?").bind(u.id).run();
        await log("signed out everywhere");
        return L.json({ ok: true, gone: (r.meta || r).changes || 0 });
      }
      if (b.what === "privacy") {
        const set = {};
        if (typeof b.listed === "boolean") set.listed = b.listed ? 1 : 0;
        if (typeof b.counts === "boolean") set.counts = b.counts ? 1 : 0;
        const keys = Object.keys(set);
        if (!p) return L.fail("They have no profile", 404);
        if (!keys.length) return L.fail("Nothing to change");
        await env.DB.prepare(`UPDATE profiles SET ${keys.map((k) => `${k} = ?`).join(", ")} WHERE user_id = ?`).bind(...keys.map((k) => set[k]), u.id).run();
        await log("changed privacy", keys.map((k) => `${k} ${set[k] ? "on" : "off"}`).join(", "));
        return L.json({ ok: true });
      }
      if (b.what === "discord") {
        if (!u.discord_id) return L.fail("No Discord linked");
        await L.discordUnlink(env, u);
        await log("unlinked Discord", u.discord_name || "");
        return L.json({ ok: true });
      }
      if (b.what === "delete") {
        if (L.isAdminEmail(env, u.email)) return L.fail("That's your own account");
        const r = await L.deleteAccount(new Request(req.url, { method: "POST", body: JSON.stringify({ confirm: String(b.confirm || "") }) }), u, env);
        if (r.ok) await L.modLog(env, "admin", "deleted account", on, "", null);
        return r;
      }
      return L.fail("Unknown action");
    },
  };
}
