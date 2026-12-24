// How many people use Community in Echo (23 Dec 2026): daily totals for the admin page, nothing about who or what.
//   com:open   connections whose Echo asked for the Community start list: it's switched on and Echo's window was open
//   com:used   of those, the ones that had a page of it open, searched or played a clip there. Echo 2.0.61 and 2.0.62 only tell
//              about New, Top, a game, a search and a clip; newer ones say open=1 with the start list on every page
//   com:me     accounts that were signed in there
//   com:yes / com:no / com:none   PCs by their choice (on, off, never chosen), from the anonymous numbers of the update
//              check (com=1 / 0 / n, prototype-native/src/community/mode.rs), so only from versions that send it
// Each counts once a day and zone, told apart by a scrambled code of the day that is gone after 2 days (uv, zonedays.js).
import { ZONES, bumpIn, firstIn, rowsIn } from "./zonedays.js";

const CHOICE = { 1: "yes", 0: "no", n: "none" };
const now = () => Math.floor(Date.now() / 1000);

/// Echo asks again every minute while it's on screen: who was counted today is remembered here, so the database isn't asked
/// each time. One list per database (the tests have their own), a new one when any zone's day changes
const counted = new WeakMap();
function today(env) {
  const day = ZONES.map((Z) => Z.day()).join();
  let c = counted.get(env.DB);
  if (!c || c.day !== day) counted.set(env.DB, (c = { day, who: new Set() }));
  return c.who;
}

/// one more for `what` today, once per `who`. sha = index.js's sha256. Counting never stops an answer
async function once(env, sha, what, who) {
  try {
    const had = today(env), key = `${what}|${who}`;
    if (had.has(key)) return;
    const fresh = await firstIn(env, async (d) => "c" + (await sha(`${d}|${who}|com:${what}|${env.ADMIN_KEY || "echo"}`)).slice(0, 23));
    await bumpIn(env, fresh, `com:${what}`);
    if (had.size > 5000) had.clear();
    had.add(key);
  } catch (e) { console.log("community not counted", String(e)); }
}

/// only Echo itself: a look by hand (curl, a test) is answered and not counted
const isEcho = (req) => /^Echo\b/.test(req.headers.get("user-agent") || "");

/// Echo asked for something of Community. L = index.js's { sha256, netOf }; what = "open", "used", or "opened" for both at once
export async function noteCommunity(env, req, what, L) {
  if (!isEcho(req)) return;
  for (const w of what === "opened" ? ["open", "used"] : [what]) await once(env, L.sha256, w, L.netOf(req));
}
export const noteSignedIn = (env, req, userId, L) => (isEcho(req) ? once(env, L.sha256, "me", `u:${userId}`) : Promise.resolve());

/// the choice that comes with the update check. who = the PC's key (pcKey): only a real Echo with an install number counts
/// ("n:..."), one network brings 30 of those a day at most (pcnum.js), so a script can't make up a crowd.
/// The first answer of the day stays; somebody who switches it shows from the next day on
export async function noteChoice(env, req, url, who, L) {
  const said = url.searchParams.get("com") || "", c = Object.hasOwn(CHOICE, said) ? CHOICE[said] : "";
  if (!c || !isEcho(req) || !/^\/update\/(windows|linux)\/[a-z0-9_]+\/\d+\.\d+\.\d+(-(beta|dev)\.\d+)?\/?$/.test(url.pathname)) return;
  try {
    const pc = await who();
    if (!pc.startsWith("n:")) return;
    const fresh = await firstIn(env, async (d) => "c" + (await L.sha256(`${d}|${pc}|com:choice|${env.ADMIN_KEY || "echo"}`)).slice(0, 23));
    await bumpIn(env, fresh, `com:${c}`);
  } catch (e) { console.log("community choice not counted", String(e)); }
}

/// for the admin page: { since: the first day anything was counted, days: { day: { open, used, me, yes, no, none } } }, only
/// days with something
export async function communityUse(env, span, Z, t = now()) {
  const out = {};
  for (const r of await rowsIn(env, Z, "stats", "day, k, n", Z.day(t - (span - 1) * 86400), "AND k LIKE 'com:%'"))
    (out[r.day] ||= {})[r.k.slice(4)] = r.n;
  const first = await env.DB.prepare("SELECT MIN(day) AS d FROM stats WHERE k LIKE 'com:%'").first();
  return { since: (first && first.d) || "", days: out };
}
