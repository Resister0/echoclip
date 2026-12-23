// What stands around the clip on its page (GET /s/<id> in a browser): who made it with their name's look, badges and
// followers, the clips next to it, the game's icon, and for Discord the card. The clip itself, its password and whether
// it may be shown at all are decided before this (serveShare in index.js); nothing in here can stop the page.
import { clipSide } from "./feed.js";
import { gameIconOf } from "./social.js";
import { nameLook } from "./theme.js";
import { together } from "./together.js";

/// o = { bot, pub, card(prof, owner) -> Discord's card or "" }, L = { perks, smallBadges }.
/// -> { prof, marks, side, fans, icon, card }; a part that can't be read is empty and named in extra.left
export async function aroundClip(env0, row, extra, o, L) {
  // all of it is asked at the same moment, so it goes to the database in a few trips (22 Dec 2026: one after another before)
  const env = together(env0);
  const who = extra("the clipper", () => env.DB.prepare("SELECT * FROM profiles WHERE user_id = ?").bind(row.user_id).first(), null);
  const owner = who.then((p) => p && extra("the account", () => env.DB.prepare("SELECT id, email, polar_sub, sub_cents, plan_until FROM users WHERE id = ?").bind(p.user_id).first(), null));
  const look = owner.then((u) => extra("the name's look", async () => !!u && !!(await L.perks(env, u)), false));
  const [prof, u, pro, marks, fans, side, icon] = await Promise.all([who, owner, look,
    who.then((p) => (p ? extra("badges", () => L.smallBadges(env, p), "") : "")),
    who.then((p) => (p && !o.bot ? extra("followers", async () => ((await env.DB.prepare("SELECT COUNT(*) AS n FROM follows WHERE followee = ?").bind(p.user_id).first()) || {}).n || 0, 0) : 0)),
    o.pub ? who.then((p) => extra("the clips next to it", () => clipSide(env, row, p), "")) : "",
    o.pub ? extra("the game's icon", () => gameIconOf(env, row.game), "") : ""]);
  if (prof) prof.look = nameLook(prof, pro);
  return { prof, marks, fans, side, icon, card: await o.card(prof, u) };
}
