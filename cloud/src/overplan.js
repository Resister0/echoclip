// Accounts that hold more than their plan has room for: a plan that ended, or a switch to a smaller one (24 Dec 2026: until then a plan that
// was running was never looked at, so 1 TB for one month and 50 GB after it kept the whole terabyte). Every night: say so by email, remind after 23 days,
// after 30 days take the oldest clips out of Echo Cloud until the rest fits, clips with a working share link last. The terms promise the
// same (section 8). Nothing goes unless the first email went out. Making room or a bigger plan stops it; any other size starts the 30 days again (settle).

import { isBinned } from "./bin.js";
import { dropClips } from "./nightclean.js";
import { noRoom } from "./nightly.js";

export const OVER_GRACE_DAYS = 30;
const OVER_REMIND_DAYS = 23, OVER_DELETE_PER_RUN = 1000;   // files of one account in one night, big ones take several
/// a running plan may be over by this much: the count runs a little behind the uploads, and nobody should get such an email for that
const A_BIT = 1.02;
const now = () => Math.floor(Date.now() / 1000);
const fmtGB = (b) => `${+(b / 1e9).toFixed(b < 100e9 ? 1 : 0)} GB`;
const fmtDay = (t) => new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });

/// L = { migrate, usage, mail, firstUpload }
export async function enforceQuota(env, L) {
  await L.migrate(env);
  const day = 86400, t = now();
  // used_bytes is the last count; it's recounted below for every candidate
  const rows = (await env.DB.prepare(`SELECT * FROM users WHERE (used_bytes > quota_bytes OR over_since > 0) AND plan != 'device' AND (over_since > 0 OR polar_sub IS NULL OR polar_sub = '' OR used_bytes > quota_bytes * ${A_BIT}) ORDER BY over_since LIMIT 50`).all()).results || [];
  const report = [];
  for (const u of rows) {
    if (noRoom(env)) break;
    const set = (sql, ...v) => env.DB.prepare(`UPDATE users SET ${sql} WHERE id = ?`).bind(...v, u.id).run();
    const used = await L.usage(env, { ...u, used_at: 0 });
    const quota = u.quota_bytes, limit = fmtGB(quota), runs = !!u.polar_sub;
    if (used <= quota) {
      if (u.over_since) { await set("over_since = 0, over_stage = 0, over_removed = 0"); report.push([u.id, "back under"]); console.log("quota:", u.id, "back under the plan"); }
      continue;
    }
    if (!u.over_since) {
      if (runs && used <= quota * A_BIT) continue;
      const at = t + 30 * day;
      const ok = await L.mail(env, u.email, `Your Echo Cloud holds more than your ${limit} plan`,
        `Hi,\n\nYour Echo Cloud holds ${fmtGB(used)} of clips, more than your plan's ${limit} (this happens when a plan ends, or when you switch to a smaller one).\n\n`
        + `Nothing has been deleted. You can still watch, download, share and delete your clips - you just can't upload new ones.\n\n`
        + `On ${fmtDay(at)} we'll remove your oldest clips from Echo Cloud until you're under ${limit} (clips with a working share link go last), unless before then you:\n`
        + `- delete clips you don't need, or download the ones you want to keep (in Echo: Cloud), or\n`
        + `- ${runs ? "switch to a bigger plan" : "get a plan again"} at echoclip.link/pricing.\n\n`
        + `Clips on your PC are never touched. Questions? Just reply to this email.\n\nEcho - echoclip.link`);
      if (ok) { await set("over_since = ?, over_stage = 1, over_removed = 0", t); report.push([u.id, "warned"]); console.log("quota:", u.id, "warned", fmtGB(used), ">", limit); }
      continue;
    }
    const due = u.over_since + OVER_GRACE_DAYS * day;
    if (t < due) {
      if (u.over_stage < 2 && t >= u.over_since + OVER_REMIND_DAYS * day) {
        const ok = await L.mail(env, u.email, `Reminder: Echo Cloud removes clips on ${fmtDay(due)}`,
          `Hi,\n\nA reminder: your Echo Cloud holds ${fmtGB(used)}, more than your plan's ${limit}.\n\n`
          + `On ${fmtDay(due)} we'll remove your oldest clips until you're under ${limit}. To keep them, delete or download clips in Echo (Cloud), or ${runs ? "switch to a bigger plan" : "get a plan again"} at echoclip.link/pricing.\n\n`
          + `Clips on your PC are never touched.\n\nEcho - echoclip.link`);
        if (ok) { await set("over_stage = 2"); report.push([u.id, "reminded"]); }
      }
      continue;
    }
    if (u.over_stage < 1) continue;   // never remove without the warning email
    // remove: oldest first, clips with a working share link last
    const objs = [];
    let cursor;
    for (let page = 0; page < 200; page++) {
      const l = await env.BUCKET.list({ prefix: `u/${u.id}/`, cursor, limit: 1000, include: ["customMetadata"] });
      objs.push(...l.objects.filter((o) => !isBinned(o.key)));
      if (!l.truncated) break;
      cursor = l.cursor;
    }
    const shared = new Set((((await env.DB.prepare("SELECT key FROM shares WHERE user_id = ? AND (expires = 0 OR expires > ?)").bind(u.id, t).all()).results) || []).map((r) => r.key));
    // the first upload (a storage class rewrite keeps it in customMetadata.up), not the last rewrite
    const ts = (o) => L.firstUpload(o);
    objs.sort((a, b) => (shared.has(a.key) - shared.has(b.key)) || (ts(a) - ts(b)));
    const keys = [];
    let left = objs.reduce((n, o) => n + o.size, 0), freed = 0;
    for (const o of objs) {
      if (left <= quota || keys.length >= OVER_DELETE_PER_RUN) break;
      keys.push(o.key); left -= o.size; freed += o.size;
    }
    await dropClips(env, keys);
    const removed = (u.over_removed || 0) + keys.length;
    await set("used_at = 0, over_stage = 3, over_removed = ?", removed);
    console.log("quota:", u.id, "removed", keys.length, "files,", fmtGB(freed), left <= quota ? "- now under the plan" : "- more next run");
    report.push([u.id, "removed", keys.length]);
    if (left <= quota) {
      await L.mail(env, u.email, "Echo Cloud: clips above your plan were removed",
        `Hi,\n\nAs announced, we removed ${removed} of your oldest files from Echo Cloud so it fits your plan's ${limit} again.\n\n`
        + `Clips on your PC were not touched. Want more space again? See echoclip.link/pricing\n\nEcho - echoclip.link`);
      await set("over_since = 0, over_stage = 0, over_removed = 0");
    }
  }
  return report;
}
