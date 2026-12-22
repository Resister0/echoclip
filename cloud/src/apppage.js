// GET /app/page?u=<name>: a profile for Echo, the same list the website draws (profilelist.js) with its look worked out
// (applook.js) and the sizes (parts.js). Open, like the page itself, and like it not a view; limited per network, kept a minute.
//   &v= the list this Echo knows   &g= &s= &p= which clips, as on the page   &part=clips only the clips (a game, an order, more)
import { appLook } from "./applook.js";
import { keepFor } from "./extras.js";
import { LIST, SIZES, forEcho } from "./parts.js";
import { clipAsk } from "./profileclips.js";
import { profileList } from "./profilelist.js";
import { together } from "./together.js";

const HANDLE = /^[a-z0-9_]{3,20}$/;

/// L = { json, fail, allow, netOf } and what profileList needs
export const appPageRoutes = (L) => ({
  "GET /app/page": async (req, env0, url) => {
    const env = together(env0);
    const name = String(url.searchParams.get("u") || "").toLowerCase().replace(/^@/, "");
    if (!HANDLE.test(name)) return L.fail("Nobody has that @name", 404);
    const [may, p] = await Promise.all([L.allow(env, `apppage:${L.netOf(req)}`, 600, 3600), env.DB.prepare("SELECT * FROM profiles WHERE handle = ?").bind(name).first()]);
    if (!may) return L.fail("Slow down a little - try again in a while", 429);
    const got = p && await profileList(env, p, clipAsk(url), L);
    if (!got) return L.fail("Nobody has that @name", 404);
    const knows = Math.max(1, Math.min(LIST, parseInt(url.searchParams.get("v"), 10) || 1));
    const r = L.json({ v: LIST, u: p.handle, look: appLook(got.look), sizes: SIZES, ...forEcho(got.parts, knows) });
    r.headers.set("cache-control", keepFor(got, "public, max-age=60"));
    return r;
  },
});
