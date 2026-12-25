// Support tickets on the admin page (sonela.app/admin > Tickets): the list, a transcript's link, deleting a transcript. The
// tickets belong to the Discord bot; this asks it Worker to Worker (wrangler.toml, binding TICKETS = its `TicketAdmin`). The
// conversation itself never comes through here: the bot hands out a link that opens once.

/// how many the page gets at a time
const PAGE = 50;
const idOf = (x) => (Number.isSafeInteger(Number(x)) && Number(x) > 0 ? Number(x) : 0);
const AWAY = "The Discord bot didn't answer. Try again in a moment.";

/// `log` = the activity log (index.js modLog)
export function ticketRoutes({ adminDenied, body, json, fail, log }) {
  // an answer from the bot, or null: it isn't connected (a server on my PC), is being deployed, or broke
  const ask = async (env, call) => {
    if (!env.TICKETS) return null;
    try { return await call(env.TICKETS); } catch (e) { console.log(`tickets: the bot didn't answer: ${e && e.message}`); return null; }
  };
  return {
    // newest first; ?before= the last number of the page before. ?room=1 = instead how much the transcripts' files take: the bot counts
    // them one by one, so the page asks for it apart from the list and rarely
    "GET /admin/tickets": async (req, env, url) => {
      const no = await adminDenied(req, env);
      if (no) return no;
      if (url.searchParams.get("room")) {
        const r = await ask(env, (t) => t.storage());
        return r && r.pictures && r.videos && r.rest ? json({ pictures: r.pictures, videos: r.videos, rest: r.rest, more: !!r.more }) : fail(AWAY, 502);
      }
      const got = await ask(env, (t) => t.list({ before: idOf(url.searchParams.get("before")), limit: PAGE + 1 }));
      if (!Array.isArray(got)) return fail(AWAY, 502);
      return json({ list: got.slice(0, PAGE), more: got.length > PAGE });
    },
    // { id, act: "link" } -> { url }, { id, act: "delete" } -> { ok }
    "POST /admin/tickets": async (req, env) => {
      const no = await adminDenied(req, env);
      if (no) return no;
      const b = (await body(req)) || {}, id = idOf(b.id);
      if (!id || !["link", "delete"].includes(b.act)) return fail("Which ticket?");
      const r = await ask(env, (t) => (b.act === "link" ? t.link(id) : t.remove(id)));
      if (!r) return fail(AWAY, 502);
      if (!r.ok) return fail(r.error || "That didn't work.", 409);
      if (b.act === "link") return json({ url: r.url });
      await log(env, "admin", "deleted ticket transcript", `ticket ${id}`);
      return json({ ok: true });
    },
  };
}
