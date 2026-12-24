// echoclip.link/settings, "Deleted clips": what was deleted from Echo Cloud in the last 14 days, to get back or to delete for good.
// The server side is src/bin.js. settings.js draws the page and calls echoDeleted with the empty box, its call(), ask() and say().
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const size = (b) => (b >= 1e9 ? `${(b / 1e9).toFixed(1)} GB` : `${Math.max(1, Math.round(b / 1e6))} MB`);
  const left = (t) => { const d = Math.ceil((t - Date.now() / 1000) / 86400); return d > 1 ? `${d} days left` : "last day"; };

  window.echoDeleted = async (el, { call, ask, say }) => {
    const r = await call("GET", "/bin");
    if (!el.isConnected) return;   // the page was drawn again
    if (r.no) { el.innerHTML = `<h2>Deleted clips</h2><p class="cz-fine">${esc(r.no)}</p>`; return; }
    let clips = r.x.clips, all = false;
    const more500 = r.x.n - clips.length;
    const draw = () => {
      const shown = all ? clips : clips.slice(0, 5);
      el.innerHTML = `<h2>Deleted clips</h2>
  <p class="cz-fine">Clips you delete from Echo Cloud stay here for ${r.x.days} days. They don't count as used space and go earlier when you need the room. A restored clip is back in Echo Cloud. Its old share links don't come back.</p>
  ${clips.length ? `<ul class="st-blocks st-bin">${shown.map((c) => `<li data-id="${esc(c.id)}"><span class="st-clip"><span class="st-th"></span><span><b data-raw>${esc(c.name)}</b><small>${esc([c.game, size(c.size)].filter(Boolean).join(" · "))} · ${left(c.until)}</small></span></span><span class="st-row"><button class="cz-b ghost" type="button" data-do="restore">Restore</button><button class="cz-b ghost st-del" type="button" data-do="empty">Delete now</button></span></li>`).join("")}</ul>
  <div class="st-row">${clips.length > shown.length ? `<button class="cz-b ghost" type="button" data-all>Show all ${clips.length}</button>` : ""}${clips.length > 1 ? `<button class="cz-b ghost st-del" type="button" data-empty>Delete all now</button>` : ""}</div>` : `<p class="cz-fine">Nothing here.</p>`}`;
      el.querySelectorAll("[data-do]").forEach((b) => b.onclick = () => go(b, b.dataset.do, b.closest("li").dataset.id));
      const more = el.querySelector("[data-all]"), none = el.querySelector("[data-empty]");
      if (more) more.onclick = () => { all = true; draw(); };
      if (none) none.onclick = async () => {
        if (await ask("Delete all of them now?", `${clips.length + more500} clips are gone for good after this.`, ["Cancel", "Delete"]) !== 1) return;
        const x = await call("POST", "/bin/empty", { all: true });
        if (x.no) return say(x.no, true);
        clips = []; say("Deleted"); draw();
      };
      pictures(shown);
    };
    async function go(b, what, id) {
      if (what === "empty" && await ask("Delete this clip now?", "It's gone for good after this.", ["Cancel", "Delete"]) !== 1) return;
      const row = b.closest("li");
      row.querySelectorAll("button").forEach((x) => { x.disabled = true; });
      const x = await call("POST", "/bin/" + what, { ids: [id] });
      if (x.no) { row.querySelectorAll("button").forEach((y) => { y.disabled = false; }); return say(x.no, true); }
      clips = clips.filter((c) => c.id !== id);
      say(what === "restore" ? "Restored. It's back in Echo Cloud." : "Deleted");
      draw();
    }
    // the clips' pictures, kept so a new drawing has them at once
    const pics = {};
    const put = (c) => { const t = pics[c.id] && el.querySelector(`[data-id="${c.id}"] .st-th`); if (t) t.style.backgroundImage = `url(data:image/jpeg;base64,${pics[c.id]})`; };
    async function pictures(list) {
      list.forEach(put);
      const want = list.filter((c) => pics[c.id] === undefined);
      for (let i = 0; i < want.length; i += 40) {
        const part = want.slice(i, i + 40), x = await call("POST", "/thumbs/get", { paths: part.map((c) => c.path) });
        for (const c of part) { const t = !x.no && x.x.thumbs[c.path]; pics[c.id] = t && /^[A-Za-z0-9+/=]+$/.test(t.jpg) ? t.jpg : ""; put(c); }
      }
    }
    draw();
  };
})();
