// Days in the admin page's time zones (4 Dec 2026). Every daily number used to be counted per UTC day, so "Today" in
// US Eastern stopped at 19:00 there. Now each count goes into the UTC tables (stats / uv / upc, as before) AND into a
// copy per zone (stats_cph / uv_cph / upc_cph, ..._ny) whose days run midnight to midnight in that zone. Uniques
// (visitors, PCs) are told apart per zone day too. Days counted before a zone's copy started come from the UTC tables.

/// s = the table name ending; day(t) = that zone's date for a unix time
export const ZONES = [
  { z: "", s: "", tz: "UTC" },
  { z: "cph", s: "_cph", tz: "Europe/Copenhagen" },
  { z: "ny", s: "_ny", tz: "America/New_York" },
].map((Z) => {
  const f = Z.z ? new Intl.DateTimeFormat("en-CA", { timeZone: Z.tz, year: "numeric", month: "2-digit", day: "2-digit" }) : null;
  return { ...Z, day: (t = Math.floor(Date.now() / 1000)) => (f ? f.format(new Date(t * 1000)) : new Date(t * 1000).toISOString().slice(0, 10)) };
});
export const UTC = ZONES[0];

/// 19 Dec 2026: the half hour of the day in a zone (0 = 00:00-00:29 ... 47 = 23:30-23:59). The update check counts
/// each PC's FIRST check of the day under it (key apph:<os>:<slot>), so the admin page can say how many PCs a day had
/// by this time of day and compare days at the same hour.
const hm = new Map();
export function slotOf(Z, t = Math.floor(Date.now() / 1000)) {
  if (!hm.has(Z.tz)) hm.set(Z.tz, new Intl.DateTimeFormat("en-GB", { timeZone: Z.tz, hour: "2-digit", minute: "2-digit", hourCycle: "h23" }));
  const [h, m] = hm.get(Z.tz).format(new Date(t * 1000)).split(":").map(Number);
  return h * 2 + (m >= 30 ? 1 : 0);
}
/// ?tz=cph / ny from the admin page; anything else = UTC
export const zoneOf = (name) => ZONES.find((Z) => Z.z && Z.z === name) || UTC;

/// the zone copies of the three daily tables (the UTC ones are made in index.js's migrate)
export const ZONE_TABLES = ZONES.filter((Z) => Z.z).flatMap((Z) => [
  `CREATE TABLE IF NOT EXISTS stats${Z.s} (day TEXT NOT NULL, k TEXT NOT NULL, n INTEGER NOT NULL, PRIMARY KEY (day, k))`,
  `CREATE TABLE IF NOT EXISTS uv${Z.s} (day TEXT NOT NULL, h TEXT NOT NULL, PRIMARY KEY (day, h))`,
  `CREATE TABLE IF NOT EXISTS upc${Z.s} (day TEXT NOT NULL, h TEXT NOT NULL, os TEXT NOT NULL, ver TEXT NOT NULL, cc TEXT, ch TEXT, PRIMARY KEY (day, h))`,
]);

// made once per Worker start before the first write, so a count never fails on a missing zone table
const made = new WeakSet();
async function ensure(env) {
  if (made.has(env.DB)) return;
  await env.DB.batch(ZONE_TABLES.map((q) => env.DB.prepare(q)));
  made.add(env.DB);
}
const changed = (r) => ((r && r.meta) ? r.meta.changes : r && r.changes) > 0;

/// add n to key k (or each of several keys) for today in the given zones, in one go
export async function bumpIn(env, zones, k, n = 1) {
  const ks = Array.isArray(k) ? k : [k];
  if (!zones.length || !ks.length) return;
  await ensure(env);
  await env.DB.batch(zones.flatMap((Z) => ks.map((key) => env.DB.prepare(`INSERT INTO stats${Z.s} (day, k, n) VALUES (?, ?, ?) ON CONFLICT(day, k) DO UPDATE SET n = n + excluded.n`).bind(Z.day(), key, n))));
}
/// one more under the half hour it is now, in the zones where it was the first of the day (firstIn's answer): <k>:<0..47>. PCs (apph:<os>),
/// website visitors (vish) and new installs (insth) are counted this way
export const bumpSlot = (env, k, fresh) => Promise.all(fresh.map((Z) => bumpIn(env, [Z], `${k}:${slotOf(Z)}`)));
/// one less for today's key in the given zones; a row goes once it reaches 0
export async function unbumpIn(env, zones, k) {
  await bumpIn(env, zones, k, -1);
  await env.DB.batch(zones.map((Z) => env.DB.prepare(`DELETE FROM stats${Z.s} WHERE day = ? AND k = ? AND n <= 0`).bind(Z.day(), k)));
}
/// once a day per zone: code(day) = the scrambled code of who + what on that day. The zones where it was new come back.
export async function firstIn(env, code) {
  await ensure(env);
  const res = await Promise.all(ZONES.map(async (Z) => {
    const d = Z.day();
    return changed(await env.DB.prepare(`INSERT OR IGNORE INTO uv${Z.s} (day, h) VALUES (?, ?)`).bind(d, await code(d)).run()) ? Z : null;
  }));
  return res.filter(Boolean);
}
/// the uv / upc rows only last a few days (they only keep anyone from counting twice)
export async function cleanupZones(env, t) {
  await Promise.all(ZONES.filter((Z) => Z.z).map((Z) => env.DB.batch([
    env.DB.prepare(`DELETE FROM uv${Z.s} WHERE day < ?`).bind(Z.day(t - 2 * 86400)),
    env.DB.prepare(`DELETE FROM upc${Z.s} WHERE day < ?`).bind(Z.day(t - 15 * 86400)),
  ]).catch(() => { })));
}

/// the first (cut-off) day of zone Z's copy of a table; null = UTC or nothing counted there yet
export async function zoneFirst(env, Z, table = "stats") {
  if (!Z.z) return null;
  try { return ((await env.DB.prepare(`SELECT MIN(day) AS d FROM ${table}${Z.s}`).first()) || {}).d || null; } catch { return null; /* not made yet */ }
}
/// rows of a daily table for the days from `from` on, in zone Z: the zone copy for every whole day it has, the UTC
/// table before that (the zone's first day is cut off where counting started, so it comes from UTC too).
/// where = the rest of the WHERE (after "day >= ?"), cols = the columns
export async function rowsIn(env, Z, table, cols, from, where = "") {
  const q = async (t, extra, ...v) => ((await env.DB.prepare(`SELECT ${cols} FROM ${t} WHERE day >= ? ${extra} ${where}`).bind(from, ...v).all()).results) || [];
  const first = await zoneFirst(env, Z, table);
  if (!first) return q(table, "");
  return [...(await q(table, "AND day <= ?", first)), ...(await q(table + Z.s, "AND day > ?", first))];
}
