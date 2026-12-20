// A clip's page: like, copy the link, follow, comments. Everything else is in the clip's "more" menu (report; for the owner
// the Community page and comments; for moderators their part, added by account.js).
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
      return r.ok ? { y } : { no: y.error || "That didn't work. Try again in a moment.", need: y.need, status: r.status };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  }

  const write = (path, b) => echoWrite(call, path, b);

  // ----- copy -----
  $("cp").onclick = async () => {
    const t = $("cp").querySelector("span");
    try { await navigator.clipboard.writeText($("cp").dataset.u); t.textContent = "Copied"; } catch { t.textContent = "Couldn't copy"; }
    setTimeout(() => { t.textContent = "Copy link"; }, 1600);
  };

  // ----- like -----
  const li = $("li");
  const heart = () => { if (!li || !x) return; li.classList.toggle("on", x.liked); li.setAttribute("aria-pressed", String(!!x.liked)); li.querySelector("span").textContent = x.likes || "Like"; li.setAttribute("aria-label", `Like, ${x.likes} so far`); };
  if (li) li.onclick = async () => {
    if (!token) return signIn();
    if (!x) return;
    const on = !x.liked;
    x.liked = on; x.likes += on ? 1 : -1; heart();
    const r = await call("POST", `/s/${id}/like`, { on });
    if (r.no) { x.liked = !on; x.likes += on ? -1 : 1; } else { x.likes = r.y.likes; x.liked = r.y.liked; }
    heart();
  };

  // ----- follow -----
  const fo = $("fo");
  let follows = false;
  const showFollow = () => { fo.textContent = follows ? "Following" : "Follow"; fo.classList.toggle("on", follows); fo.setAttribute("aria-pressed", String(follows)); };
  if (fo) {
    if (!token) fo.hidden = false;
    fo.onclick = async () => {
      if (!token) return signIn();
      const r = await call("POST", "/follow", { handle: fo.dataset.h, on: !follows });
      if (!r.no) { follows = !follows; showFollow(); }
    };
  }

  // ----- the "more" menu -----
  const FLAG = "M6 21V4 M6 5c4-2.5 8 2 12 0v8.5c-4 2-8-2.5-12 0";
  const more = $("more") && window.echoMenu ? echoMenu($("more")) : null;
  if (more) more.part("safe", { items: [{ label: "Report this clip", icon: FLAG, href: `/report?s=${id}` }] });

  // ----- the owner: where the clip stands is one more word in the line under the title; the switches are in the menu -----
  function own() {
    if (!x || !x.owner || !more) return;
    more.part("safe", null);
    const fa = document.querySelector(".tx .fa");
    if (fa && !fa.querySelector(".st")) fa.insertAdjacentHTML("beforeend", `${fa.textContent.trim() ? " · " : ""}<span class="st"></span>`);
    const st = fa && fa.querySelector(".st");
    if (st) { st.textContent = x.public ? "On the Community page" : x.locked ? "Taken off the Community page" : x.gate ? "Private link" : "Only people with the link"; st.classList.toggle("bad", !!x.locked); }
    const say = (t) => { more.note("own", `<b class="bad">${esc(t)}</b>`); more.open(true); };
    offer(st);
    more.part("own", { title: "Your clip", note: x.locked ? "A moderator took it off the Community page. The link keeps working. Questions: support@echoclip.link" : x.gate ? "With a password or a number of views it can't be on the Community page." : "", items: [
      !x.locked && !x.gate && { label: x.public ? "Take it off the Community page" : "Show on the Community page", icon: x.public ? "M5 12h14" : "M12 5v14 M5 12h14", act: async () => {
        const r = await write("/my/public", { id, public: !x.public });
        if (r.no !== undefined) { if (r.no) say(r.no); return; }
        location.replace(location.pathname + "?" + Date.now());   // past the copy the browser keeps of the page
      } },
      x.public && { label: "Comments", icon: "M5 5h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-5l-4 3v-3H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z", check: !!x.talk, act: async (b) => {
        const on = !x.talk;
        b.setAttribute("aria-checked", String(on));
        const r = await call("POST", "/my/public", { id, talk: on });
        if (r.no) { b.setAttribute("aria-checked", String(!on)); say(r.no); } else { x.talk = on; own(); draw(); }
      } },
      { label: "Name, password and numbers", icon: "M4 20h4L19 9l-4-4L4 16z M14 6l4 4", href: "/links" },
    ] });
  }

  // A quiet link after "Only people with the link", for the owner only. It asks first: after that everybody can find the clip.
  function offer(st) {
    const old = document.querySelector(".tx .sh");
    if (old) old.remove();
    if (!st || x.public || x.locked || x.gate) return;
    const b = document.createElement("button");
    b.type = "button"; b.className = "sh"; b.textContent = "Show on the Community page";
    st.after(" · ", b);
    b.onclick = async () => {
      const i = await window.echoAsk("Show this clip on the Community page?", "Everybody can find it there, like it and comment, with your name next to it. You can take it off again whenever you want.", ["Cancel", "Show it"]);
      if (i !== 1) return;
      const r = await write("/my/public", { id, public: true });
      if (r.no === undefined) location.replace(location.pathname + "?" + Date.now());   // past the copy the browser keeps of the page
      else if (r.no) await window.echoAsk("That didn't work", esc(r.no), ["OK"]);
    };
  }

  // ----- comments: talk.js draws them (the same as on a profile's wall) -----
  const tk = window.echoTalk && $("talk") ? echoTalk({ el: $("talk"), call, token, post: `/s/${id}/comment`, title: "Comments", ownerWord: "OP",
    offText: "Comments are off for this clip.", closedText: "Only people the clip's owner follows can comment here.", reload: () => load() }) : null;
  const draw = () => { if (tk && x) tk.show(x); };

  async function load() {
    if (!box.dataset.public && !token) return;
    const r = await call("GET", `/s/${id}/talk`);
    if (r.no) return;
    x = r.y;
    heart(); own(); draw();
  }
  document.addEventListener("echo-account", (e) => {
    me = e.detail.me; api = e.detail.api;
    if (fo && me.handle !== fo.dataset.h) api("GET", "/account?u=" + encodeURIComponent(fo.dataset.h)).then((r) => { if (r.ok) { follows = !!r.x.follows; fo.hidden = false; showFollow(); } }).catch(() => {});
    if (tk) tk.setMe(me);
  });
  load();
})();
