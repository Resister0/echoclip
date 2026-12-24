// The button of your own on the big card a share link gets in Discord (linkcard.js): one of the links on your profile page, with words
// made here from the site's name. profiles.cardbtn holds only which site it is. Whether the button shows, and where it goes, is
// worked out each time a card is made, so it goes with the link or the plan, and is back when they are.
import { LINKS, linksOf } from "./look.js";

/// the links of a page that can be the button, [{ k, label, url }], one for each site (the first)
export const buttonsOf = (p, pro) => linksOf(p, pro).filter((x, i, l) => x.url && l.findIndex((y) => y.k === x.k) === i).map((x) => ({ k: x.k, label: LINKS[x.k][3], url: x.url }));

/// the button on the card of this person's links, or null. L = { pro, suspension }
export async function cardButton(env, p, L) {
  if (!p.cardbtn) return null;
  const b = buttonsOf(p, await L.pro()).find((x) => x.k === p.cardbtn);
  return b && !(await L.suspension(env, p.user_id)) ? b : null;
}
