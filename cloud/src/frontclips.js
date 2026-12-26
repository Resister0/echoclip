// The clips at the top of the Community page, the same for the website (feed.js) and for Echo (appcommunity.js): the three
// best of the last seven days as long as three people posted in them, else of the last 30 days, else of all time. So the
// page never stands empty in a quiet week, and it goes back to the week by itself.
import { activeWeek, list } from "./social.js";
import { onePerPerson, spread } from "./ranks.js";
import { titleOf } from "./cliptext.js";

/// how many different people have to be there before a stretch of time gets its own three best
const ENOUGH_PEOPLE = 3;
const people = (rows) => new Set(rows.map((r) => r.handle)).size;

async function bestOf(env) {
  let span = "all", rows = [];
  for (const [name, days] of [["week", 7], ["month", 30], ["all", 0]]) {
    rows = await list(env, { sort: "best", days, limit: 60 });
    span = name;
    if (people(rows) >= ENOUGH_PEOPLE) break;
  }
  return { span, best: onePerPerson(rows).slice(0, 3) };
}

/// span = what the three are the best of: "week", "month" or "all"; best = up to three clips; rest = the newest of the others
export async function frontClips(env, { fresh = 30, rest = 12 } = {}) {
  const [{ span, best }, newest] = await Promise.all([bestOf(env), list(env, { sort: "new", limit: fresh })]);
  const top = new Set(best.map((r) => r.id));
  return { span, best, ranked: best.length > 2, rest: spread(newest.filter((r) => !top.has(r.id))).slice(0, rest), newest };
}

/// the week's three best for the Discord bot's clip of the week, none when too few people posted (then the page shows the month's)
export async function weekBest(env) {
  const { span, best } = await bestOf(env);
  return span === "week" ? best.map((s) => ({ id: s.id, title: titleOf(s), game: s.game || "", name: s.pname || s.handle || "" })) : [];
}

/// who makes clips: this week, or lately (90 days) when fewer than three people did. `week` = which of the two it is, `now` = this week's, however few.
/// Nobody when it's fewer than three people even then: with one or two the list only says the names that already stand under the clips
export async function frontPeople(env, game = "") {
  const week = await activeWeek(env, { game });
  if (week.length >= ENOUGH_PEOPLE) return { week: true, people: week };
  const late = await activeWeek(env, { game, days: 90 });
  return late.length >= ENOUGH_PEOPLE ? { week: false, people: late, now: week } : { week: true, people: [] };
}
