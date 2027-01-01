// The update check's count key (10 Dec 2026). Echo 2.0.51+ sends a random install number (header x-echo-pc,
// prototype-native/src/health/pcid.rs) while its anonymous numbers are on, so a PC whose internet address changes stays one PC:
// each new IP looked like a new PC (on 10 Dec 81 of 212 PCs were "not seen in 14 days" without being new installs).
// The number takes the IP's place in index.js's scrambled count codes (countApp, countInstall) - never stored as it is.
// Made-up numbers could pump the counts up, so one network brings at most PC_NUMBERS_PER_DAY new numbers a UTC day; past
// that, and without a number (older Echo, numbers switched off), the IP as before.
export const PC_NUMBERS_PER_DAY = 30;

/// "n:<number>" or the IP. h = index.js's helpers { migrate, allow, netOf, ipOf, sha256, utcDay }
export async function pcKeyOf(req, env, h) {
  const n = String(req.headers.get("x-echo-pc") || "");
  if (!/^[0-9a-f]{32}$/.test(n)) return h.ipOf(req);
  await h.migrate(env);
  const day = h.utcDay(), net = h.netOf(req);
  // this number already came from this network today (kept in uv, which keeps 2 days, scrambled with the day)
  const seen = "w" + (await h.sha256(`${day}|${net}|${n}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23);
  if (await env.DB.prepare("SELECT 1 FROM uv WHERE day = ? AND h = ?").bind(day, seen).first()) return "n:" + n;
  if (!(await h.allow(env, `pcnum:${net}`, PC_NUMBERS_PER_DAY, 86400))) return h.ipOf(req);
  await env.DB.prepare("INSERT OR IGNORE INTO uv (day, h) VALUES (?, ?)").bind(day, seen).run();
  return "n:" + n;
}
