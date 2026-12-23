// Which clips and games get a place on the Community page, the same for the website (feed.js) and for Echo (appcommunity.js):
// what counts as a game, one place per person among the week's best, and never a row of clips by one person in New.

/// a folder can have any name ("Mixed", a joke). It's a game once somebody's Echo sent the game's own icon for it, or two
/// people posted clips under it; until then the clip shows as usual, only without a game page
export const isGame = (g) => !!g.icon || (g.people || 0) > 1;

/// the week's best: the first clip of each person, then the others behind them
export function onePerPerson(rows) {
  const seen = new Set(), first = [], rest = [];
  for (const r of rows) (seen.has(r.handle) ? rest : first).push(r), seen.add(r.handle);
  return [...first, ...rest];
}

/// newest first, but at most two in a row from one person as long as somebody else has a clip further down
export function spread(rows, most = 2) {
  const left = [...rows], out = [];
  while (left.length) {
    const tail = out.slice(-most), who = tail.length === most && tail.every((r) => r.handle === tail[0].handle) ? tail[0].handle : null;
    const i = who === null ? 0 : left.findIndex((r) => r.handle !== who);
    out.push(...left.splice(Math.max(0, i), 1));
  }
  return out;
}

/// busiest first: how many different people clip it, then how many clips, so one person with 30 clips doesn't take over
export const busiest = (a, b) => (b.wpeople || 0) - (a.wpeople || 0) || (b.week || 0) - (a.week || 0) || (b.people || 0) - (a.people || 0) || b.n - a.n || (a.game < b.game ? -1 : 1);
