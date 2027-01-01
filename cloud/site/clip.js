// A clip's page: like, copy the link, follow, comments. Everything else is in the clip's "more" menu (report; for the owner
// the Community page and comments; for moderators their part, added by account.js).
// account.js is put in by site.js and often answers before a deferred page script runs: it keeps its answer, and this
// hands it over, so a refresh shows "Following" again (20 Dec 2026: it stayed "Follow" after every refresh)
window.echoOnAccount = window.echoOnAccount || ((fn) => { if (window.echoAccount) queueMicrotask(() => fn({ detail: window.echoAccount })); else document.addEventListener("echo-account", fn); });
(() => {
  const box = document.querySelector(".player[data-id]");
  if (!box) return;
  const id = box.dataset.id, $ = (x) => document.getElementById(x);
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let me = null, api = null, x = null, token = "";
  try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const signIn = () => { location.href = "/signin?next=" + encodeURIComponent(location.pathname); };
  async function call(method, path, b) {
    try {
      const r = await fetch(path, { method, headers: { "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: b ? JSON.stringify(b) : undefined });
      const y = await r.json().catch(() => ({}));
      // the session ended (signed out somewhere else, or after a long time): sign in again instead of a red line
      if (r.status === 401 && method === "POST" && token) window.echoSignedOut();
      return r.ok ? { y } : { no: y.error || "That didn't work. Try again in a moment.", need: y.need, status: r.status };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  }

  const write = (path, b) => echoWrite(call, path, b);

  // a button's new word: its width slides there and the word comes up (followfx.js)
  const moved = (b, change) => (window.echoWordFx ? window.echoWordFx(b, "span", change) : change());

  // ----- copy -----
  $("cp").onclick = async () => {
    const say = (w) => moved($("cp"), () => { $("cp").querySelector("span").textContent = w; });
    try { await navigator.clipboard.writeText($("cp").dataset.u); say("Copied"); } catch { say("Couldn't copy"); }
    setTimeout(() => say("Copy link"), 1600);
  };

  // ----- like -----
  const li = $("li");
  const heart = () => { if (!li || !x) return; li.hidden = x.likes === undefined; li.classList.toggle("on", !!x.liked); li.classList.toggle("none", !x.likes); li.setAttribute("aria-pressed", String(!!x.liked)); li.querySelector("span").textContent = x.likes || "Like"; li.setAttribute("aria-label", `Like · ${x.likes || 0}`); };
  let liking = false;   // one answer at a time: two quick presses could end the other way round than they were made
  if (li) li.onclick = async () => {
    if (!token) return signIn();
    if (liking) return;
    liking = true;
    // pressed before the page knew whether I like it: ask first. Liked already = that is what the press was for
    if (!x && (!(await load({ quiet: true })) || x.liked || x.likes === undefined)) {
      liking = false;
      if (!x) window.echoTell(li, "Couldn't load the likes. Try again in a moment.");
      return;
    }
    const on = !x.liked, was = x;
    x.liked = on; x.likes += on ? 1 : -1; moved(li, heart);
    const r = await call("POST", `/s/${id}/like`, { on });
    liking = false;
    if (!r.no) { x.likes = r.y.likes; x.liked = r.y.liked; } else {
      // the comments may have been asked again meanwhile, with the right number
      if (x === was) { x.liked = !on; x.likes += on ? -1 : 1; }
      if (r.status !== 401) window.echoTell(li, r.no);
    }
    moved(li, heart);
  };

  // ----- follow -----
  const fo = $("fo");
  let follows = false;
  const memo = (on) => { try { const s = new Set(JSON.parse(localStorage.getItem("echo_site_follows") || "[]")); if (on) s.add(fo.dataset.h); else s.delete(fo.dataset.h); localStorage.setItem("echo_site_follows", JSON.stringify([...s].slice(-500))); } catch { /* fine */ } };
  const showFollow = (moved) => {
    fo.classList.toggle("on", follows);
    if (window.echoFollowFx) window.echoFollowFx(fo, follows, moved); else { fo.textContent = follows ? "Following" : "Follow"; fo.setAttribute("aria-pressed", String(follows)); }
  };
  if (fo) {
    if (!token) fo.hidden = false;
    // signed in: the last answer draws it at once (profile.js keeps the same list), the account answer confirms it
    else try {
      const last = JSON.parse(localStorage.getItem("echo_site_me_last") || "null"), seen = new Set(JSON.parse(localStorage.getItem("echo_site_follows") || "[]"));
      if (last && last.handle !== fo.dataset.h) { follows = seen.has(fo.dataset.h); fo.hidden = false; showFollow(); }
    } catch { /* drawn by the answer */ }
    fo.onclick = async () => {
      if (!token) return signIn();
      // it changes at once (followfx.js) and goes back if the server says no
      follows = !follows; showFollow(true); fo.disabled = true;
      const r = await call("POST", "/follow", { handle: fo.dataset.h, on: follows });
      fo.disabled = false;
      if (r.no) { follows = !follows; showFollow(true); if (r.status !== 401) window.echoTell(fo, r.no); } else memo(follows);
    };
  }

  // ----- the "more" menu -----
  const FLAG = "M6 21V4 M6 5c4-2.5 8 2 12 0v8.5c-4 2-8-2.5-12 0";
  const more = $("more") && window.echoMenu ? echoMenu($("more")) : null;
  if (more) more.part("safe", { items: [{ label: "Report this clip", icon: FLAG, href: `/report?s=${id}` }] });

  // posted to the Community page while the page was open: the game label becomes its link, with the game's icon
  // (21 Dec 2026: the page was drawn while it was a plain link, so the icon was missing until a reload)
  async function gameLink() {
    const s = document.querySelector(".tx span.gm");
    if (!s || !x || !x.public) return;
    const g = s.textContent, a = document.createElement("a");
    a.className = "gm"; a.href = "/clips?game=" + encodeURIComponent(g); a.textContent = g;
    s.replaceWith(a);
    try {
      const r = await (await fetch("/clips/find?q=" + encodeURIComponent(g))).json();
      const m = (r.games || []).find((v) => v.name === g), src = m && /src="(\/g\/[0-9a-f]+\.png)"/.exec(m.html || "");
      if (src) { const i = new Image(); i.src = src[1]; i.alt = ""; a.prepend(i); }
    } catch { /* the label stays without its icon */ }
  }

  // ----- the owner: where the clip stands is one more word in the line under the title; the switches are in the menu -----
  function own() {
    if (!x || !x.owner || !more) return;
    more.part("safe", null);
    const fa = document.querySelector(".tx .fa");
    // after the views and the age, before the recording chips (.rec)
    if (fa && !fa.querySelector(".st")) (fa.querySelector(".rec") || fa).insertAdjacentHTML(fa.querySelector(".rec") ? "beforebegin" : "beforeend", `${fa.querySelector(".fa__t") ? '<span class="fa__d" aria-hidden="true">·</span>' : ""}<span class="st fa__t"></span>`);
    // a clip nobody has watched yet says so to its owner; everybody else reads the age alone
    if (fa && !fa.querySelector(".vw")) fa.insertAdjacentHTML("afterbegin", '<span class="fa__t vw">0 views</span><span class="fa__d" aria-hidden="true">·</span>');
    const st = fa && fa.querySelector(".st");
    if (st) { st.textContent = x.public ? "On the Community page" : x.locked ? "Taken off the Community page" : x.gate ? "Private link" : "Only people with the link"; st.classList.toggle("bad", !!x.locked); }
    const say = (t) => { more.note("own", `<b class="bad">${esc(t)}</b>`); more.open(true); };
    offer(st);
    gameLink();
    more.part("own", { title: "Your clip", note: x.locked ? "A moderator took it off the Community page. The link keeps working. Questions: support@echoclip.link" : x.gate ? "With a password or a number of views it can't be on the Community page." : "", items: [
      { label: "Edit", icon: "M4 6h16 M4 11h16 M4 16h10", act: () => edit(false) },
      !x.locked && !x.gate && { label: x.public ? "Take it off the Community page" : "Post to the Community page", icon: x.public ? "M5 12h14" : "M12 5v14 M5 12h14", act: async () => {
        if (!x.public) return edit(true);
        const r = await write("/my/public", { id, public: false });
        if (r.no !== undefined) { if (r.no) say(r.no); return; }
        fresh();
      } },
      x.public && { label: "Comments", icon: "M5 5h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-5l-4 3v-3H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z", check: !!x.talk, act: async (b) => {
        const on = !x.talk;
        b.setAttribute("aria-checked", String(on));
        const r = await call("POST", "/my/public", { id, talk: on });
        if (r.no) { b.setAttribute("aria-checked", String(!on)); say(r.no); } else { x.talk = on; own(); draw(); }
      } },
      { label: "Link name, password and numbers", icon: "M4 20h4L19 9l-4-4L4 16z M14 6l4 4", href: "/links?clip=" + id },
    ] });
    more.part("end", { items: [{ label: "Stop sharing", icon: "M5 7h14 M10 7V5h4v2 M7 7l1 12h8l1-12", danger: true, act: async () => {
      if (await echoAsk("Stop sharing this clip?", x.public ? "The link stops working for everybody, and the clip leaves the Community page with its likes and comments. The clip itself stays in Echo." : "The link stops working for everybody. The clip itself stays in Echo.", ["Cancel", "Stop sharing"]) !== 1) return;
      const r = await call("POST", "/share/remove", { id });
      if (r.no !== undefined) { if (r.no) say(r.no); return; }
      location.replace("/links");
    } }] });
  }

  const fresh = () => location.replace(location.pathname + "?" + Date.now());   // past the copy the browser keeps of the page
  async function edit(post) {
    if (await echoPost({ clip: { id, ...x }, call, post })) fresh();
  }

  // A quiet link after "Only people with the link", for the owner only. The title and description come first.
  function offer(st) {
    const old = document.querySelector(".tx .sh");
    if (old) old.remove();
    if (!st || x.public || x.locked || x.gate) return;
    const b = document.createElement("button");
    b.type = "button"; b.className = "sh"; b.textContent = "Post to the Community page";
    st.after(" · ", b);
    b.onclick = () => edit(true);
  }

  // ----- comments: talk.js draws them (the same as on a profile's wall) -----
  const tk = window.echoTalk && $("talk") ? echoTalk({ el: $("talk"), call, token, post: `/s/${id}/comment`, title: "Comments", ownerWord: "OP",
    offText: "Comments are off for this clip.", closedText: "Only people the clip's owner follows can comment here.", reload: () => load() }) : null;
  // a clip that left the Community page while its page was open has no list anymore
  const draw = () => { if (tk && x) { if (x.comments) tk.show(x); else $("talk").hidden = true; } };

  let asked = 0, had = "";
  /// likes and comments. A failed answer is asked again once by itself; after that the page says so. quiet = nobody
  /// pressed anything: nothing is said, and the page is only drawn again when something changed. -> did it work?
  async function load({ quiet = false, again = true } = {}) {
    if (!box.dataset.public && !token) return false;
    const r = await call("GET", `/s/${id}/talk`);
    if (r.no) {
      if (again && !(r.status < 500)) { await new Promise((ok) => setTimeout(ok, 1200)); return load({ quiet, again: false }); }
      if (tk && !x) {
        $("talk").innerHTML = `<h2>Comments</h2><p class="fa">Couldn't load the comments. <button type="button" class="btn">Try again</button></p>`;
        $("talk").querySelector("button").onclick = () => load();
      } else if (tk && !quiet) window.echoTell($("talk"), "Couldn't load the comments again. Reload the page.");
      return false;
    }
    asked = Date.now();
    const now = JSON.stringify(r.y);
    if (quiet && x && now === had) return true;
    had = now; x = r.y;
    heart(); own(); draw();
    return true;
  }
  // back on this tab after a while: a like taken back in Echo or a new comment shows without a reload. Not while
  // something is being written, picked or played in the comments
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible" && x && Date.now() - asked > 45000 && !liking && !(tk && tk.busy())) { asked = Date.now(); load({ quiet: true, again: false }); }
  });
  echoOnAccount((e) => {
    me = e.detail.me; api = e.detail.api;
    if (fo && me.handle !== fo.dataset.h) api("GET", "/account?u=" + encodeURIComponent(fo.dataset.h)).then((r) => { if (r.ok) { follows = !!r.x.follows; memo(follows); } fo.hidden = false; showFollow(); }).catch(() => {});
    if (tk) tk.setMe(me);
  });
  load();
})();
