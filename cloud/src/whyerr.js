// Why an answer was an error (24 Dec 2026). The count per route (watch.js) said how often, never why, so a hundred errors told nothing. Each one
// now also counts under why:<step>:<reason>:<age of this copy>:<age of the version>, words from a fixed list and nothing about the visitor.
// step = setup (the table check every fresh copy starts with), route, or said (a 502 or 503 a route gives on purpose).

const REASONS = [
  ["ended", /different request|code had hung|will never generate a response/i],
  ["overloaded", /overloaded|too many requests queued/i],
  ["limit", /exceeded .*(limit|cpu|memory)|(memory|cpu|size|time) limit|too many subrequests/i],
  ["timeout", /time[d -]*out/i],
  ["lost", /network connection lost|cannot resolve d1/i],
  ["reset", /reset because|to be reset|replica disconnected/i],
  ["column", /duplicate column|no such (column|table)|has no column/i],
  ["internal", /internal error/i],
  ["sql", /D1_|SQLITE/],
];
export function reasonOf(e) {
  const t = `${(e && e.message) || e || ""} ${(e && e.cause && e.cause.message) || ""}`;
  return (REASONS.find(([, re]) => re.test(t)) || ["other"])[0];
}

const inSetup = new WeakSet(), told = new WeakMap(), isThing = (e) => !!e && typeof e === "object";
/// this error came out of the table setup, whoever was waiting for it
export function setupError(e) { if (isThing(e)) inSetup.add(e); return e; }
/// the answer somebody gets because of `e`; the answer itself doesn't change
export function because(res, e) { told.set(res, { step: isThing(e) && inSetup.has(e) ? "setup" : "route", reason: reasonOf(e) }); return res; }

/// the clock stands still while the file loads, so a copy's age starts at its first request
let born = 0;
export const started = (t = Date.now()) => { born ||= t; };
const copyAge = (ms) => (ms < 10_000 ? "10s" : ms < 300_000 ? "5m" : "old");
export function whyKey(res, env, t = Date.now(), since = born) {
  const w = told.get(res) || { step: "said", reason: String(res.status) }, made = Date.parse((env && env.CF_VERSION_METADATA && env.CF_VERSION_METADATA.timestamp) || "");
  return `why:${w.step}:${w.reason}:${copyAge(t - (since || t))}:${t - made < 300_000 ? "new" : "old"}`;
}
