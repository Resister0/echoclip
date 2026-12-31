// The admin page's numbers: GET /admin/stats (echoclip.link/admin and sonela.app/admin). All parts run side by side;
// the two 30-day performance tables come from a copy kept up to an hour (statcache.js); Server-Timing says how long
// each part took. The helpers come from index.js (L), so this file holds only the page's own work.
import { monthOf } from "./paidreal.js";
import { kept, timed } from "./statcache.js";
import { clusters } from "./newacc.js";
import { inviteBoard } from "./invites.js";
import { tips } from "./paypal.js";
import { polarNumbers } from "./polarnums.js";
import { errorList } from "./errreports.js";
import { goodbyes } from "./goodbye.js";
import { lastBuild } from "./builds.js";
import { communityUse } from "./comuse.js";
import { dayOne } from "./dayone.js";
import { linkStats } from "./linkstats.js";

const now = () => Math.floor(Date.now() / 1000);
// the performance tables: any copy at once, a new one after the answer is out
const LATER = { tooOld: Infinity, after: 2000 }, PERF_AGE = 3600;   // a month of numbers hardly moves in an hour

export function adminStatsRoutes(L) {
  async function adminStats(req, env, ctx) {
    const { adminDenied, migrate, statSpan, zoneOf, peopleList, siteStats, appStats, zoneFirst, perfStats, installStats, releaseList, webUse, json, GB, ghFetch, polar } = L;
    const denied = await adminDenied(req, env); if (denied) return denied;
    // 7 Dec 2026: the page took 10-20 s - everything ran one after another, and the two 30-day performance tables read
    // every perf row of the month. Now the parts run side by side, the performance tables come from a copy kept up to
    // an hour (statcache.js), and Server-Timing says how long each part took (the browser's network tab shows it).
    const T = [];
    // once before the parts start side by side: two first calls at the same moment would both add the same columns
    await migrate(env);
    const t = now(), d = 86400, span = statSpan(req), Z = zoneOf(new URL(req.url).searchParams.get("tz"));
    const one = async (sql, ...v) => (await env.DB.prepare(sql).bind(...v).first()) || {};
    const all = async (sql, ...v) => ((await env.DB.prepare(sql).bind(...v).all()).results) || [];
    const q = (name, p) => timed(T, name, p);
    let both; const perfBoth = () => (both ||= perfStats(env));   // the two tables are made together (perfdays.js)
    // ?first=1: nothing is on the screen yet, so nothing waits for GitHub: the build as it was last goes out, the page asks again
    const first = new URL(req.url).searchParams.get("first") === "1";
    const logsP = q("logs", (async () => {
      // the logs people sent with "Send log", newest first, so I can read ones nobody pasted to me (3 Dec 2026)
      try {
        const objs = (await env.BUCKET.list({ prefix: "logs/", limit: 1000, include: ["customMetadata"] })).objects;
        const list = objs.map((o) => ({ id: o.key.slice(5, -4), at: Math.floor(new Date(o.uploaded).getTime() / 1000), size: o.size, v: (o.customMetadata || {}).v || "", os: (o.customMetadata || {}).os || "", u: (o.customMetadata || {}).u || "", ref: (o.customMetadata || {}).r || "" }))
          .sort((x, y) => y.at - x.at).slice(0, 200);
        // 9 Dec 2026: the sender's account (Echo 2.0.49+ signed in to Echo Cloud) as email and @name, so I can match a log to a person
        const ids = [...new Set(list.map((l) => l.u).filter(Boolean))].slice(0, 90);
        const who = new Map();
        if (ids.length) {
          for (const r of await all(`SELECT u.id, u.email, p.handle FROM users u LEFT JOIN profiles p ON p.user_id = u.id WHERE u.id IN (${ids.map(() => "?").join(",")})`, ...ids))
            who.set(String(r.id), { email: r.email || "", handle: r.handle || "" });
        }
        return { n: objs.length, list: list.map(({ u, ...l }) => ({ ...l, ...(u ? { who: who.get(u) || { gone: true } } : {}) })) };
      } catch { return { n: 0, list: [] }; }
    })());
    const backupP = q("backup", env.BUCKET.list({ prefix: "backups/db-" }).then((b) => b.objects.map((o) => o.key).sort().pop() || null).catch(() => null));
    const [users, active, byPlan, top, over, shares, lassoLive, topShares, profs, fl, paidRows, allUsed, logsR, backup,
      people, site, apps, tzFrom, perf, perfCpu, installs, releases, newacc, webuse, tipsR, invites, errors, byes, build, community, dayone, linkdays, polarR] = await Promise.all([
      q("users", one(`SELECT COUNT(*) AS total,
        SUM(created > ?) AS d1, SUM(created > ?) AS d7, SUM(created > ?) AS d30,
        SUM(polar_sub IS NOT NULL AND polar_sub NOT LIKE 'gift:%') AS paid, SUM(used_bytes) AS used, SUM(over_since > 0) AS over FROM users WHERE plan != 'device'`, t - d, t - 7 * d, t - 30 * d)),
      q("active", one(`SELECT COUNT(DISTINCT CASE WHEN last_seen > ? THEN user_id END) AS d1,
        COUNT(DISTINCT CASE WHEN last_seen > ? THEN user_id END) AS d7, COUNT(DISTINCT CASE WHEN last_seen > ? THEN user_id END) AS d30 FROM sessions
        WHERE user_id NOT IN (SELECT id FROM users WHERE plan = 'device')`, t - d, t - 7 * d, t - 30 * d)),
      all("SELECT plan, COUNT(*) AS n, SUM(used_bytes) AS used FROM users WHERE plan != 'device' GROUP BY plan ORDER BY n DESC"),
      all("SELECT email, plan, used_bytes AS used, quota_bytes AS quota, used_at, over_since, created FROM users WHERE plan != 'device' ORDER BY used_bytes DESC LIMIT 15"),
      all("SELECT email, used_bytes AS used, quota_bytes AS quota, over_since, over_stage FROM users WHERE over_since > 0 AND plan != 'device' ORDER BY over_since LIMIT 20"),
      // Echo clip links only; Lasso's picture links (kind = image) are counted apart (21 Nov 2026 review)
      one("SELECT COUNT(*) AS total, SUM(created > ?) AS d7, SUM(expires = 0 OR expires > ?) AS live FROM shares WHERE kind != 'image'", t - 7 * d, t),
      one("SELECT COUNT(*) AS n FROM shares WHERE kind = 'image' AND (expires = 0 OR expires > ?)", t),
      // every live Echo link with its views, newest first (6 Dec 2026: was only the 10 most watched)
      q("shares", all(`SELECT s.id, s.key, s.title, s.views, s.created, u.email FROM shares s LEFT JOIN users u ON u.id = s.user_id
        WHERE (s.expires = 0 OR s.expires > ?) AND s.kind != 'image' ORDER BY s.created DESC LIMIT 2000`, t)),
      one("SELECT COUNT(*) AS n, SUM(created > ?) AS d7 FROM profiles", t - 7 * d),
      one("SELECT COUNT(*) AS n FROM follows"),
      // income: what each subscription really pays per month after discounts (stored by the Polar webhook);
      // subscriptions from before that (sub_cents -1) are counted as "unknown", not guessed. Premium given by hand is
      // a "gift:" subscription: neither income nor a paying account.
      all(`SELECT u.sub_cents, u.sub_currency, u.paid_ends, u.paid_due, s.months, s.cents, s.tax, s.fee FROM users u
        LEFT JOIN supporters s ON s.id = (SELECT x.id FROM supporters x WHERE x.user_id = u.id AND x.gone = 0 ORDER BY x.at DESC LIMIT 1) WHERE u.polar_sub IS NOT NULL AND u.polar_sub NOT LIKE 'gift:%'`),
      // storage cost: everything in R2, Lasso's no-account pictures included (users.used leaves device accounts out)
      one("SELECT SUM(used_bytes) AS b FROM users"),
      logsP, backupP,
      q("people", peopleList(env)),
      q("site", siteStats(env, span, Z)),
      q("apps", appStats(env, span, Z)),
      zoneFirst(env, Z),
      q("perf", kept(env, ctx, "perf:gpu", PERF_AGE, async () => (await perfBoth()).gpu, LATER)),
      q("perf_cpu", kept(env, ctx, "perf:cpu", PERF_AGE, async () => (await perfBoth()).cpu, LATER)),
      q("installs", installStats(env)),
      q("releases", releaseList(env, ctx)),
      q("newacc", clusters(env).catch(() => [])),   // 3+ new accounts from one network in 7 days (newacc.js)
      q("webuse", webUse(env).catch(() => null)),   // who signed in on the website and customized their page (webuse.js)
      q("tips", tips(env, ctx)),                    // PayPal (paypal.js)
      q("invites", inviteBoard(env).catch(() => null)),  // invite a friend (invites.js)
      q("errors", errorList(env).catch(() => [])),  // serious errors Echo told about (errreports.js)
      q("byes", goodbyes(env).catch(() => null)),   // why Echo was removed (goodbye.js)
      q("build", lastBuild(env, ctx, ghFetch, undefined, first ? 0 : undefined)),     // the newest build on GitHub, live (builds.js)
      q("community", communityUse(env, span, Z).catch(() => null)),   // Community in Echo, per day (comuse.js)
      q("dayone", dayOne(env, span, Z).catch(() => null)),   // new people who keep clipping, clips that saved, per day (dayone.js)
      q("links", linkStats(env, Z).catch(() => null)),   // share links made, drawn in Discord and watched, per day (linkstats.js)
      q("polar", polarNumbers(env, ctx, polar).catch(() => null)),   // payment page, cancelled plans, failed and disputed payments (polarnums.js)
    ]);
    const off = { vat: 0, fee: 0, vat_real: 0, vat_none: 0, fee_real: 0 };   // what goes off, and for how many plans it's Polar's own number
    let gross = 0, net = 0, cur = "EUR", paying = 0, free = 0, unknown = 0, due = 0, ending = 0, lastEnd = 0;
    for (const u of paidRows) {
      if (u.sub_cents < 0) { unknown++; continue; }
      if (u.sub_cents === 0) { free++; continue; }
      // a refused card brings nothing until it works again
      if (u.paid_due > 0) { due++; continue; }
      if (u.paid_ends > 0) { ending += u.sub_cents / 100; lastEnd = Math.max(lastEnd, u.paid_ends); }
      const m = monthOf(u.sub_cents, u);
      off.vat += m.vat / 100; off.fee += m.fee / 100; off.vat_real += m.realVat ? 1 : 0; off.vat_none += m.realVat && !m.vat ? 1 : 0; off.fee_real += m.realFee ? 1 : 0;
      gross += u.sub_cents / 100; net += m.left / 100; paying++; cur = (u.sub_currency || cur).toUpperCase();
    }
    const usedGB = (allUsed.b || users.used || 0) / GB;
    const r2 = Math.max(0, usedGB - 10) * (Date.now() < Date.UTC(2027, 2, 15) ? 0.015 : 0.0185);   // R2: first 10 GB free, then dollars per GB-month, dearer from 15 March 2027
    const logs = logsR.n, logList = logsR.list;
    const body = ({
      at: t, code: (env.CF_VERSION_METADATA || {}).id, // a page that was open before a deploy sees that there is a newer one
      users: { total: users.total || 0, new_1d: users.d1 || 0, new_7d: users.d7 || 0, new_30d: users.d30 || 0, paid: users.paid || 0, over: users.over || 0 },
      active: { d1: active.d1 || 0, d7: active.d7 || 0, d30: active.d30 || 0 },
      plans: byPlan,
      storage: { used_bytes: allUsed.b || users.used || 0 },
      money: { currency: cur, gross_month: +gross.toFixed(2), net_month: +net.toFixed(2), off: { ...off, vat: +off.vat.toFixed(2), fee: +off.fee.toFixed(2) }, paying, discounted_free: free, unknown, due, ending: +ending.toFixed(2), last_end: lastEnd, r2_usd_month: +r2.toFixed(2), tips: tipsR, polar: polarR },
      shares: { total: shares.total || 0, live: shares.live || 0, new_7d: shares.d7 || 0, top: topShares, lasso: lassoLive.n || 0 },
      logs, log_list: logList, backup, top, over, people,
      profiles: { total: profs.n || 0, new_7d: profs.d7 || 0, follows: fl.n || 0 },
      site, apps, tz: Z.z, tz_from: tzFrom, // days after tz_from run midnight to midnight there
      perf: perf.v, perf_cpu: perfCpu.v,
      installs, releases, newacc, webuse, errors, byes, build, invites, community, dayone, linkdays,
    });
    const res = json(body);
    res.headers.set("server-timing", T.join(", "));
    // the same timings in the Worker's log (wrangler tail shows them) - the slow part shows without the browser
    console.log("admin stats:", T.join(", "));
    return res;
  }

  return {
    "GET /admin/stats": async (req, env, url, ctx) => {
      const r = await adminStats(req, env, ctx);
      r.headers.set("cache-control", "no-store");
      return r;
    },
  };
}
