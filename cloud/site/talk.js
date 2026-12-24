// Comments, the same under a clip (clip.js) and on a profile's wall (profile.js): the list, writing, answering, likes and
// each comment's menu (delete, block, report, and for moderators hide).
// echoTalk({ el, call, token, post, title, ownerWord, offText, reload }) -> { show(x), setMe(me), busy() }
//   x = what the server said: { talk, owner, can?, who?, comments: [...] }
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  // a badge's drawing: its icon, or the picture of its own
  const mark = (b) => (b.pic ? `<img src="${esc(b.pic)}" alt="">` : `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${esc(b.icon)}"/></svg>`);
  const GEM = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 4h10l4 5-9 11L3 9z M3 9h18 M12 20L8.5 9 10 4 M12 20l3.5-11L14 4"/></svg>';
  const FLAG = "M6 21V4 M6 5c4-2.5 8 2 12 0v8.5c-4 2-8-2.5-12 0";
  const ADD = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 5h11a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z M16 10l5-3v10l-5-3 M9.5 9v6 M6.5 12h6"/></svg>';
  const PLAY = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8.7 5.5v13l11-6.5z"/></svg>';
  const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
  // a clip with a comment: its picture plays it right here, the name opens its page
  const clipCard = (k) => k.gone ? `<p class="ck-gone">The clip that was here isn't public anymore.</p>`
    : `<div class="ck"><button type="button" class="ck-p" data-play="${esc(k.id)}" aria-label="Play ${esc(k.title)}">${k.thumb ? `<img src="${esc(k.thumb)}" alt="" loading="lazy">` : ""}<i>${PLAY}</i>${k.dur ? `<small>${clock(k.dur)}</small>` : ""}</button><a data-raw href="${esc(k.href)}"><b>${esc(k.title)}</b><small>${esc([k.by, k.game].filter(Boolean).join(" · "))}</small></a></div>`;
  const ago = (t) => { const d = Math.max(0, Date.now() / 1000 - t), n = (v, w) => `${Math.floor(v)} ${w}${Math.floor(v) === 1 ? "" : "s"} ago`;
    return d < 60 ? "just now" : d < 3600 ? n(d / 60, "minute") : d < 86400 ? n(d / 3600, "hour") : d < 30 * 86400 ? n(d / 86400, "day") : new Date(t * 1000).toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" }); };
  // the name's colour and the picture's frame come from the server, built from checked colours (theme.js nameLook)
  const lk = (b, k) => (b.look && b.look[k] ? b.look[k] : "");
  const face = (b) => (b.avatar ? `<img class="fc" src="${esc(b.avatar)}" alt=""${lk(b, "face") ? ` style="${esc(lk(b, "face"))}"` : ""}>` : `<i class="fc" style="background:${/^#[0-9a-f]{6}$/i.test(b.color) ? b.color : "#7c5cff"}${lk(b, "face") ? `;${esc(lk(b, "face"))}` : ""}">${esc(b.name[0].toUpperCase())}</i>`);

  window.echoTalk = (o) => {
    const { el, call, token } = o;
    let x = null, me = null, newest = true;
    const liking = new Set();
    // is somebody in the middle of something here: words in a box, an answer, a clip being picked or played, an open menu
    const busy = () => [...el.querySelectorAll(".say textarea")].some((t) => t.value) || !!el.querySelector(".an form, .ck-chip, .ck-pick:not([hidden]), video.ck-v, .mb__menu:not([hidden])");
    const signIn = () => { location.href = "/signin?next=" + encodeURIComponent(location.pathname + (o.hash || "")); };
    const write = (path, b) => window.echoWrite(call, path, b);
    const likeWord = (c) => `${c.liked ? "Liked" : "Like"}${c.likes ? ` · ${c.likes}` : ""}`;
    const one = (c, deep) => `<div class="c" data-c="${c.id}"${deep ? "" : ` data-flow="c${c.id}"`}><a href="/u/${esc(c.by.handle)}" tabindex="-1" aria-hidden="true">${face(c.by)}</a><div><div class="t"><a data-raw href="/u/${esc(c.by.handle)}"${lk(c.by, "name") ? ` style="${esc(lk(c.by, "name"))}"` : ""}>${esc(c.by.name)}</a>${c.by.role ? `<span class="${esc(c.by.role.cls || "bd medal t2")}" style="--b:${esc(c.by.role.color)}" title="${esc(c.by.role.name)}"><span class="m">${mark(c.by.role)}</span></span>` : ""}${c.by.sup ? `<span class="${esc(c.by.supc || "bd medal t2")}" style="--b:${esc((c.by.supb || {}).color || "#ff5c9a")}" title="${esc((c.by.supb || {}).name || "Echo Premium")}"><span class="m">${c.by.supb ? mark(c.by.supb) : GEM}</span></span>` : ""}${c.by.owner ? `<em>${o.ownerWord}</em>` : ""}<span>${ago(c.at)}</span></div>
      ${c.text ? `<p data-raw>${esc(c.text)}</p>` : ""}${c.clip ? clipCard(c.clip) : ""}${c.hidden ? `<p class="off">Taken down by a moderator: ${esc(c.hidden)}. Only you see this. Wrong? support@echoclip.link</p>` : ""}
      <div class="a">${c.hidden ? "" : `<button data-a="like"${c.liked ? ' class="on"' : ""}><span>${likeWord(c)}</span></button>${(x.can === false && token) || (stop() && stop() !== "signin" && stop() !== "profile") ? "" : `<button data-a="answer">Answer</button>`}`}<button data-a="more" class="mb--flat" aria-label="More"><svg viewBox="0 0 24 24" aria-hidden="true" style="stroke-width:3"><path d="M5 12h.1 M12 12h.1 M19 12h.1"/></svg></button></div>
      <div class="an"></div>${deep ? "" : (x.comments.filter((k) => k.parent === c.id).sort((a, b) => a.at - b.at)).map((k) => one(k, true)).join("")}</div></div>`;
    const form = (parent, hint) => `<form class="say" data-p="${parent}"><textarea maxlength="500" rows="1" placeholder="${hint}" aria-label="${hint}"></textarea><div class="ck-sel"></div><div class="ck-pick" hidden></div><div class="er" role="alert"></div><div class="r"><button class="btn ck-add" type="button" data-pick title="Add one of the Community's clips" aria-label="Add a clip">${ADD}<span>Add a clip</span></button>${parent ? '<button class="btn" type="button" data-x>Cancel</button>' : ""}<button class="btn p" type="submit">${parent ? "Answer" : o.sendWord || "Comment"}</button></div></form>`;
    // the box to write in, or why there isn't one
    const none = (say, to = "", word = "") => `<div class="nobox"><p>${say}</p>${to ? `<a class="btn p" href="${to}">${word}</a>` : ""}</div>`;
    const where = o.where || "a comment", stop = () => (x.stop && x.stop.need) || "";
    const out = () => !token || stop() === "signin";
    const top = () => out() ? none(`Sign in to write ${where}`, `/signin?next=${encodeURIComponent(location.pathname + (o.hash || ""))}`, "Sign in")
      : x.can === false ? none(o.closedText || "You can't write here.")
      : stop() === "profile" ? none(`Make a profile to write ${where}`, "/customize", "Make your profile")
      : stop() ? none(esc(x.stop.say)) : form(0, o.hint || "Write a comment");
    function draw() {
      if (!x) return;
      if (!x.talk) { el.innerHTML = `<h2>${o.title}</h2><p class="fa">${o.offText}</p>`; return; }
      const tops = x.comments.filter((c) => !c.parent || !x.comments.some((k) => k.id === c.parent)).sort((a, b) => (newest ? b.at - a.at || b.id - a.id : b.likes - a.likes || b.at - a.at)), n = x.comments.filter((c) => !c.hidden).length;
      // the boxes somebody writes in stay the same boxes, with their words and a picked clip: only the list is drawn again
      const boxes = [...el.querySelectorAll("form.say:not(.bye)")], typing = document.activeElement;
      el.innerHTML = `<h2>${o.title}<small>${n || ""}</small>${tops.length > 2 ? `<button class="so" title="Change the order">${newest ? "Newest first" : "Most liked first"}</button>` : ""}</h2>${top()}<div>${tops.map((c) => one(c)).join("") || `<p class="fa">${!out() && !stop() && x.can !== false && o.emptyText ? o.emptyText : o.bareText || "No comments yet."}</p>`}</div>`;
      const news = [...el.querySelectorAll("form.say")];
      for (const f of boxes) {
        const at = f.dataset.p === "0" ? news[0] : el.querySelector(`[data-c="${f.dataset.p}"] > div > .an`);
        if (f.dataset.p === "0") { if (at) at.replaceWith(f); } else if (at) at.append(f);
        if (f.contains(typing)) typing.focus({ preventScroll: true });
      }
      const so = el.querySelector(".so"); if (so) so.onclick = () => { newest = !newest; flow(); };
      el.querySelectorAll("form.say").forEach((f) => { if (!boxes.includes(f)) wire(f); });
      el.querySelectorAll("[data-a]").forEach((b) => b.onclick = () => act(b));
      el.querySelectorAll("[data-play]").forEach((b) => b.onclick = () => {
        const v = document.createElement("video");
        Object.assign(v, { src: `/s/${b.dataset.play}.mp4`, controls: true, autoplay: true, playsInline: true });
        v.className = "ck-v";
        b.replaceWith(v);
      });
    }
    // the rows slide to where they belong instead of being there at once
    const flow = () => (window.echoFlow && el.querySelector("[data-flow]") ? window.echoFlow(() => [...el.querySelectorAll("[data-flow]")], draw) : draw());
    // an answer box closes the way it opened, then it's gone
    const fold = (f) => { f.classList.add("bye"); setTimeout(() => f.remove(), 230); };
    function wire(f) {
      const ta = f.querySelector("textarea"), er = f.querySelector(".er"), cancel = f.querySelector("[data-x]");
      if (cancel) cancel.onclick = () => fold(f);
      ta.onkeydown = (e) => { if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) f.requestSubmit(); };
      f.querySelector("[data-pick]").onclick = () => picker(f);
      f.onsubmit = async (e) => {
        e.preventDefault();
        const b = f.querySelector("[type=submit]");
        b.disabled = true; er.textContent = "";
        const r = await write(o.post, { text: ta.value, parent: Number(f.dataset.p), ...(f.dataset.clip ? { clip: f.dataset.clip } : {}) });
        b.disabled = false;
        if (r.no !== undefined) { er.textContent = r.no; return; }
        ta.value = ""; delete f.dataset.clip; f.querySelector(".ck-sel").innerHTML = "";
        if (cancel) f.remove(); // an answer's box is done, the comment box stays
        o.reload();
      };
    }
    // picking a clip: my own public clips first, or any public clip by its name. Only clips from this list can be added;
    // a typed link is still refused
    let mine = null;
    let why = ""; // why they couldn't be loaded
    async function picker(f) {
      const box = f.querySelector(".ck-pick");
      if (!box.hidden) { box.hidden = true; return; }
      box.hidden = false;
      box.innerHTML = `<input type="search" placeholder="Search the Community page" aria-label="Search clips" maxlength="60"><div class="ck-list"><p class="fa">Loading…</p></div>`;
      const list = box.querySelector(".ck-list"), q = box.querySelector("input");
      const show = (items, empty) => {
        list.innerHTML = items.length ? items.map((k, i) => `<button type="button" class="ck-it" data-i="${i}">${k.thumb ? `<img src="${esc(k.thumb)}" alt="" loading="lazy">` : "<span></span>"}<b data-raw>${esc(k.title)}</b><small data-raw>${esc([k.by, k.game].filter(Boolean).join(" · "))}</small></button>`).join("") : `<p class="fa">${empty}</p>`;
        list.querySelectorAll(".ck-it").forEach((b) => b.onclick = () => {
          const k = items[Number(b.dataset.i)];
          f.dataset.clip = k.id; box.hidden = true;
          const sel = f.querySelector(".ck-sel");
          sel.innerHTML = `<span class="ck-chip">${k.thumb ? `<img src="${esc(k.thumb)}" alt="">` : ""}<b data-raw>${esc(k.title)}</b><button type="button" aria-label="Take the clip off">×</button></span>`;
          sel.querySelector("button").onclick = () => { delete f.dataset.clip; sel.innerHTML = ""; };
        });
      };
      if (!mine) {
        const r = await call("GET", "/profile/me");
        // an error says itself and isn't kept as "no clips": the next click asks again
        why = r.no || "";
        if (r.no === undefined) mine = (r.y.shares || []).filter((k) => k.public === 1 && !k.hidden).map((k) => ({ id: k.id, title: k.title || "Clip", game: k.game || "", thumb: k.thumb ? `/s/${k.id}.jpg` : "", by: "" }));
      }
      show(mine || [], mine ? "None of your clips are on the Community page yet. Search for someone else's above." : esc(why));
      let tm = 0;
      q.oninput = () => { clearTimeout(tm); tm = setTimeout(async () => {
        const w = q.value.trim();
        if (w.length < 2) return show(mine || [], mine ? "None of your clips are on the Community page yet." : esc(why));
        const r = await call("GET", "/clips/find?q=" + encodeURIComponent(w));
        show(r.no !== undefined ? [] : (r.y.clips || []).map((k) => ({ id: k.id, title: k.name, game: k.game, thumb: k.thumb, by: k.by })), r.no !== undefined ? esc(r.no) : "No public clips by that name.");
      }, 250); };
      q.focus();
    }
    async function act(b) {
      const it = b.closest(".c"), c = x.comments.find((k) => String(k.id) === it.dataset.c), a = b.dataset.a;
      if (!token && a !== "answer" && a !== "more") return signIn();
      if (a === "like") {
        if (liking.has(c.id)) return;   // still waiting for the press before
        const on = !c.liked;
        // it changes at once and goes back if the server says no. Only this button is written: drawing the whole list
        // again would cut its movement short, lose an answer being written and move the comment away (most liked first).
        // The list may have been loaded again meanwhile, so it's always the comment that stands there now.
        const set = (to) => {
          const k = x.comments.find((v) => v.id === c.id), lb = el.querySelector(`[data-c="${c.id}"] [data-a="like"]`);
          if (!k || !!k.liked === to) return;
          k.liked = to; k.likes = Math.max(0, (k.likes || 0) + (to ? 1 : -1));
          if (!lb) return;
          const word = () => { lb.classList.toggle("on", to); lb.querySelector("span").textContent = likeWord(k); };
          if (window.echoWordFx) window.echoWordFx(lb, "span", word); else word();
        };
        liking.add(c.id);
        set(on);
        const r = await call("POST", `/c/${c.id}/like`, { on });
        liking.delete(c.id);
        if (r.no) { set(!on); if (r.status !== 401) window.echoTell(b.isConnected ? b : el, r.no); return; }
        set(on);
      } else if (a === "answer") {
        if (out()) return signIn();
        if (stop() === "profile") { location.href = "/customize"; return; }
        const an = it.querySelector(".an");
        if (an.firstChild) { fold(an.firstChild); return; }
        an.innerHTML = form(c.id, `Answer ${esc(c.by.name)}`);
        wire(an.firstChild); an.querySelector("textarea").focus();
      } else if (a === "more") menu(b, c);
    }
    // a comment's menu: delete (mine, or on my clip / wall), block (on mine), report, and for moderators hide
    function menu(b, c) {
      const m = window.echoMenu(b), fail = (r) => { if (r.no) { m.note("main", `<b class="bad">${esc(r.no)}</b>`); m.open(true); } };
      m.part("main", { items: [
        (c.mine || x.owner) && { label: "Delete", icon: "M3 6h18 M8 6V4h8v2 M19 6l-1 14H6L5 6", danger: true, act: async () => {
          if (await window.echoAsk("Delete this comment?", c.mine ? "It's gone for everybody, answers to it too." : `${esc(c.by.name)}'s comment is gone for everybody, answers to it too.`, ["Cancel", "Delete"]) !== 1) return;
          const r = await call("POST", `/c/${c.id}/remove`); r.no ? fail(r) : o.reload();
        } },
      ] });
      m.part("safe", { items: [
        !c.mine && x.owner && !c.by.team && token && { label: `Block ${c.by.name}`, icon: "M5.6 5.6l12.8 12.8 M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18z", act: async () => {
          if (await window.echoAsk(`Block ${c.by.name}?`, "They can't like or comment on your clips or your wall anymore and stop following you. You can undo it on their profile page.", ["Cancel", "Block"]) !== 1) return;
          const r = await call("POST", "/block", { handle: c.by.handle });
          r.no ? fail(r) : o.reload();   // their comments leave the list
        } },
        !c.mine && { label: "Report", icon: FLAG, href: `/report?c=${c.id}` },
      ] });
      m.open(true);
      // the server's list comes a moment later, into the open menu
      if (me && me.level && !c.mine) import("/modkit.js").then(({ kit }) => kit({ token, level: me.level }).rows("c", String(c.id), { again: o.reload, no: (e) => fail({ no: e }) }))
        .then((p) => { if (p) { m.part("mod", p); m.open(true); } }).catch((e) => console.log(e.message));
    }
    return { show(next) { x = next; flow(); }, setMe(m) { me = m; if (x && me.level) draw(); }, busy };
  };
})();
