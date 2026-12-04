// PCs that came back (4 Dec 2026): for each day, how many of that day's PCs were also there the day before, how many
// came back after a break of 2-14 days, and how many weren't seen in the 14 days before. Reads the "different PCs" rows
// (upc: day + a code from internet address + system, kept 15 days), so nothing new is stored.

const dayAdd = (d, n) => new Date(Date.parse(d + "T00:00:00Z") + n * 86400e3).toISOString().slice(0, 10);

/// rows = [{day, h}] -> {day: {pcs, y (the day before), b (after a break), k (days before it that are known, at most 14)}}
/// The first day in the rows has nothing before it and is left out.
export function pcBack(rows, span = 14) {
  const by = new Map();
  for (const r of rows) { if (!by.has(r.day)) by.set(r.day, new Set()); by.get(r.day).add(r.h); }
  const days = [...by.keys()].sort(), since = days[0], out = {};
  for (const d of days.slice(1)) {
    const prev = [];
    for (let i = 1; i <= span && dayAdd(d, -i) >= since; i++) prev.push(by.get(dayAdd(d, -i)) || new Set());
    let y = 0, b = 0;
    for (const h of by.get(d)) { if (prev[0].has(h)) y++; else if (prev.some((s) => s.has(h))) b++; }
    out[d] = { pcs: by.get(d).size, y, b, k: prev.length };
  }
  return out;
}
