// The parts of a page it can do without: badges, numbers, the clips next to a clip. When one of them can't be read the
// page comes without it, and the log says which. What a page is about (the clip, its password, a suspension, the list
// itself) is never asked through this.
//   const extra = extras("clip page");
//   const badges = await extra("badges", () => badgesOf(...), "");      "" = what the page gets instead
//   extra.left                                                          the names of the parts that are missing

export function extras(page) {
  const left = [];
  const extra = async (name, ask, without) => {
    try { return await ask(); } catch (e) {
      // ten icons that fail together are one line in the log
      if (!left.includes(name)) { left.push(name); console.log(`${page} without ${name}:`, e && e.message); }
      return without;
    }
  };
  extra.left = left;
  return extra;
}
/// `from` = the extra() above, or anything else with its `left`. A page that came out with parts missing isn't kept by the
/// browser, so the next look has them again
export const keepFor = (from, cache) => (from.left.length ? "no-store" : cache);
