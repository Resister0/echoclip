// What every page shares for acting on things.
// echoAsk(title, html, buttons) -> number of the button, -1 = closed. The last button is the one that does it.
// echoWrite(call, path, body) asks for the age when the server wants to know it, then does it again.
// echoTell(button, text) says next to a button why its press didn't work, and goes away by itself.
// echoSignedOut() forgets a session the server no longer knows and opens the sign-in page.
// The press at the end of the file: every button of these pages gives a little and springs back, like in Echo.
// echoMenu(button) -> the "more" menu of a clip, a profile, a comment or a link: everything that isn't one of the few
// buttons in view lives there, always in the same order (the thing itself, yours, report and block, moderation).
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const CSS = `dialog.ask{margin:auto;width:min(460px,calc(100vw - 32px));padding:28px;border-radius:20px;border:1px solid #ffffff1f;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif}dialog.ask::backdrop{background:#000b}.ask h3{margin:0 0 8px;font-size:24px;font-weight:500;letter-spacing:-.02em;line-height:1.2}.ask p{margin:0;color:#c4c4c4}.ask a{color:#efefef}
.ask div{display:flex;flex-wrap:wrap;gap:10px;margin-top:22px}.ask button{transition:background-color .15s ease,color .15s ease,border-color .15s ease;flex:1;min-height:46px;padding:0 20px;border-radius:99px;border:1px solid #ffffff33;background:none;color:#efefef;font:inherit;font-weight:500;white-space:nowrap;cursor:pointer}.ask button:hover{background:#ffffff12}.ask button:last-child{background:#6a4cf5;border-color:#6a4cf5}.ask button:last-child:hover{background:#7c5cff}.ask :focus-visible{outline:2px solid #a996ff;outline-offset:2px}`;
  window.echoAsk = (title, text, buttons) => new Promise((done) => {
    if (!document.getElementById("ask-css")) { const s = document.createElement("style"); s.id = "ask-css"; s.textContent = CSS; document.head.append(s); }
    const d = document.createElement("dialog"); d.className = "ask";
    d.innerHTML = `<h3>${esc(title)}</h3><p>${text}</p><div>${buttons.map((b, i) => `<button type="button" data-i="${i}">${esc(b)}</button>`).join("")}</div>`;
    const end = (i) => { setTimeout(() => d.remove(), 220); done(i); };
    document.body.append(d);
    d.querySelectorAll("[data-i]").forEach((b) => b.onclick = () => { d.close(); end(Number(b.dataset.i)); });
    d.oncancel = () => end(-1);
    // Enter in a field (the email, a code) presses the last button, the one that goes ahead
    d.addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.tagName === "INPUT") { e.preventDefault(); d.querySelector("[data-i]:last-child")?.click(); } });
    d.showModal();
  });
  let note = null, noteEnds = 0;
  window.echoTell = (at, text) => {
    if (note) note.remove();
    clearTimeout(noteEnds);
    if (!document.getElementById("say-css")) { const s = document.createElement("style"); s.id = "say-css"; s.textContent = `.saynote{position:fixed;z-index:70;max-width:min(320px,calc(100vw - 32px));padding:10px 14px;border-radius:10px;border:1px solid #ffffff24;background:#18181b;box-shadow:0 12px 32px #000a;color:#ff8b84;font:500 14px/1.4 "Host Grotesk",system-ui,sans-serif}`; document.head.append(s); }
    const n = document.createElement("div");
    n.className = "saynote"; n.setAttribute("role", "alert");
    document.body.append(n);
    n.textContent = text;
    // over the button, or under it at the top of the window; never past an edge
    const r = at.getBoundingClientRect(), w = n.offsetWidth, h = n.offsetHeight;
    n.style.left = `${Math.max(16, Math.min(innerWidth - w - 16, r.left + r.width / 2 - w / 2))}px`;
    n.style.top = `${Math.min(innerHeight - h - 16, r.top - h - 8 > 80 ? r.top - h - 8 : r.bottom + 8)}px`;
    note = n;
    noteEnds = setTimeout(() => { n.remove(); if (note === n) note = null; }, 5000);
  };
  window.echoSignedOut = () => {
    try { for (const k of ["echo_site_token", "echo_site_me_last", "echo_site_follows"]) localStorage.removeItem(k); sessionStorage.removeItem("echo_site_me"); } catch { /* private window */ }
    location.href = "/signin?next=" + encodeURIComponent(location.pathname + location.hash);
  };
  window.echoWrite = async (call, path, b) => {
    const r = await call("POST", path, b);
    if (r.need !== "age") return r;
    const i = await window.echoAsk("Are you 13 or older?", 'Public clips and comments are for people of 13 and up. Echo only keeps that you said yes. <a href="/guidelines" target="_blank">Guidelines</a>', ["No", "Yes, I am"]);
    if (i !== 1) return { no: i === 0 ? "Then you can watch, but not write here." : "" };
    const a = await call("POST", "/my/age");
    return a.no ? a : call("POST", path, b);
  };

  // echoFlow(rows, change): a list changes its order and each row slides to its new place; a new one fades in, a removed one
  // out. rows() -> the rows with their own key in data-flow. Rows out of sight aren't animated.
  window.echoFlow = (rows, change) => {
    const root = document.documentElement;
    if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) return change();
    let named = [];
    const name = () => {
      named.forEach((e) => { e.style.viewTransitionName = ""; });
      named = rows().filter((e) => { const r = e.getBoundingClientRect(); return r.height && r.bottom > 0 && r.top < innerHeight; }).slice(0, 40);
      named.forEach((e) => { e.style.viewTransitionName = "row-" + String(e.dataset.flow).replace(/[^\w-]/g, "_"); });
    };
    root.classList.add("flow"); name();
    const t = document.startViewTransition(() => { change(); name(); });
    t.finished.finally(() => { named.forEach((e) => { e.style.viewTransitionName = ""; }); root.classList.remove("flow"); });
  };

  // ----- the "more" menu -----
  const MCSS = `.mb{position:relative;flex:none;display:inline-flex}
.mb__btn{position:relative;display:inline-grid;place-items:center;width:44px;height:44px;padding:0;border-radius:10px;border:1px solid #ffffff2b;background:none;color:#c4c4c4;cursor:pointer}
.mb__btn.mb--flat{width:32px;height:32px;border:0;border-radius:10px}
.mb__btn{transition:background-color .15s ease,color .15s ease,border-color .15s ease}.mb__btn:hover,.mb__btn[aria-expanded="true"]{color:#efefef;background:#ffffff12}.mb__btn svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
.mb__btn b{position:absolute;right:-6px;top:-6px;min-width:18px;height:18px;padding:0 5px;border-radius:10px;background:#e0483f;color:#fff;font-size:12.5px;font-weight:600;line-height:18px;box-shadow:0 0 0 2px #0a0a0a}
.mb__menu{position:absolute;right:0;top:calc(100% + 8px);z-index:60;display:grid;width:max-content;min-width:240px;max-width:min(320px,calc(100vw - 32px));padding:6px;border-radius:14px;background:#18181bb8;-webkit-backdrop-filter:blur(20px) saturate(1.3);backdrop-filter:blur(20px) saturate(1.3);border:1px solid #ffffff24;box-shadow:0 18px 50px #0008;text-align:left;font:15px/1.4 "Host Grotesk",system-ui,sans-serif}
.mb__menu.up{top:auto;bottom:calc(100% + 8px)}.mb__menu.left{right:auto;left:0}
.mb__menu[hidden]{display:none}
.mb__part+.mb__part{margin-top:6px;padding-top:6px;border-top:1px solid #ffffff24}
.mb__menu h4{margin:0;padding:8px 12px 2px;font-size:12.5px;font-weight:500;letter-spacing:.04em;text-transform:uppercase;color:#8b8b95}
.mb__menu p{margin:0;padding:4px 12px 8px;font-size:14px;line-height:1.4;color:#a0a0ab;overflow-wrap:anywhere}.mb__menu p b{color:#efefef;font-weight:500}.mb__menu p .bad{color:#ff8b84}
.mb__menu :is(a,button){display:flex;align-items:center;gap:10px;width:100%;min-height:40px;padding:0 12px;border:0;border-radius:10px;background:transparent;transition:background-color .15s ease,color .15s ease;color:#efefef;font:inherit;font-size:15px;text-align:left;text-decoration:none!important;cursor:pointer}
.mb__menu :is(a,button) svg{width:18px;height:18px;flex:none;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round;color:#a0a0ab;transition:color .15s ease}.mb__menu :is(a,button):hover svg{color:#d4d4d8}
.mb__menu [aria-checked] i{margin-left:auto;width:40px;height:22px;border-radius:6px;background:#ffffff1a;position:relative;flex:none;transition:background-color .15s}.mb__menu [aria-checked] i::after{content:"";position:absolute;left:3px;top:3px;width:16px;height:16px;border-radius:3px;background:#a3a3a3;transition:transform .15s ease-out,background-color .15s}
.mb__menu [aria-checked="false"]:hover i{background:#ffffff24}.mb__menu [aria-checked="true"] i{background:var(--p-accent,#7c5cff)}.mb__menu [aria-checked="true"] i::after{transform:translateX(18px);background:#fff}
.mb__menu :is(a,button):hover,.mb__menu :is(a,button):focus-visible{background:#ffffff0f;outline:none}.mb__menu .danger,.mb__menu .danger svg{color:#ff8b84}
.mb__menu :is(a,button):disabled{opacity:.5;cursor:default}
.mb :focus-visible{outline:2px solid #a996ff;outline-offset:2px}
@media(prefers-reduced-motion:reduce){.mb__menu [aria-checked] i,.mb__menu [aria-checked] i::after,.mb__menu :is(a,button),.mb__menu svg,.mb__btn{transition:none}}`;
  // the styles go in at once, so a "more" button drawn by a page looks right before its menu is made
  if (!document.getElementById("mb-css")) { const st = document.createElement("style"); st.id = "mb-css"; st.textContent = MCSS; document.head.append(st); }
  const DOTS = '<svg viewBox="0 0 24 24" aria-hidden="true" style="stroke-width:3"><path d="M5 12h.1 M12 12h.1 M19 12h.1"/></svg>';
  const ORDER = ["main", "own", "safe", "end", "mod"];   // a part with another name is never drawn
  let shown = null;
  const shutAll = (back) => { if (shown) shown(false, back); };
  document.addEventListener("click", (e) => { if (shown && !e.target.closest(".mb")) shutAll(); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && shown) shutAll(true); });
  // the header's menus (language, theme, account) close these, and these close them
  document.addEventListener("echo-popup", (e) => { if (e.detail !== "more") shutAll(); });
  // items: {label, icon (svg path), href, act(itemButton), check (true/false = a switch), danger, off}
  window.echoMenu = (btn) => {
    if (btn._menu) return btn._menu;
    const wrap = document.createElement("div"); wrap.className = "mb";
    btn.replaceWith(wrap); wrap.append(btn);
    btn.type = "button"; btn.classList.add("mb__btn");
    if (!btn.innerHTML.trim()) btn.innerHTML = DOTS;
    if (!btn.getAttribute("aria-label")) btn.setAttribute("aria-label", "More");
    btn.title = btn.getAttribute("aria-label");
    btn.setAttribute("aria-haspopup", "menu"); btn.setAttribute("aria-expanded", "false");
    const pop = document.createElement("div"); pop.className = "mb__menu"; pop.setAttribute("role", "menu"); pop.hidden = true;
    wrap.append(pop);
    const parts = new Map();
    const ic = (d) => (d ? `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>` : "");
    const draw = () => {
      const list = ORDER.filter((k) => parts.has(k) && parts.get(k).items.length + (parts.get(k).note ? 1 : 0));
      wrap.hidden = !list.length;
      pop.innerHTML = list.map((k) => { const p = parts.get(k); return `<div class="mb__part">${p.title ? `<h4>${esc(p.title)}</h4>` : ""}${p.note ? `<p>${p.note}</p>` : ""}${p.items.map((it, i) => {
        const cls = it.danger ? ' class="danger"' : "";
        if (it.href) return `<a role="menuitem" href="${esc(it.href)}"${cls}>${ic(it.icon)}${esc(it.label)}</a>`;
        const sw = it.check !== undefined;
        return `<button type="button" role="${sw ? "menuitemcheckbox" : "menuitem"}"${sw ? ` aria-checked="${!!it.check}"` : ""} data-k="${k}" data-i="${i}"${cls}${it.off ? " disabled" : ""}>${ic(it.icon)}${esc(it.label)}${sw ? "<i></i>" : ""}</button>`;
      }).join("")}</div>`; }).join("");
      pop.querySelectorAll("button[data-k]").forEach((b) => b.onclick = () => {
        const it = parts.get(b.dataset.k).items[Number(b.dataset.i)];
        if (it.check === undefined) open(false);
        it.act(b);
      });
    };
    const items = () => [...pop.querySelectorAll("a,button:not(:disabled)")];
    const open = (on, back) => {
      if (on && shown && shown !== open) shown(false);
      if (on) document.dispatchEvent(new CustomEvent("echo-popup", { detail: "more" }));
      pop.hidden = !on; btn.setAttribute("aria-expanded", String(on));
      shown = on ? open : shown === open ? null : shown;
      if (!on) { if (back) btn.focus(); return; }
      // it opens below the button, towards the middle of the window; at the bottom edge it opens upwards
      pop.classList.remove("up", "left");
      const br = btn.getBoundingClientRect();
      if (br.left + br.width / 2 < innerWidth / 2) pop.classList.add("left");
      const r = pop.getBoundingClientRect();
      if (r.bottom > innerHeight - 8 && br.top > r.height + 16) pop.classList.add("up");
      const f = items()[0]; if (f) f.focus({ preventScroll: true });
    };
    btn.onclick = (e) => { e.stopPropagation(); open(pop.hidden); };
    pop.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault();
      const l = items(), i = l.indexOf(document.activeElement);
      l[(i + (e.key === "ArrowDown" ? 1 : -1) + l.length) % l.length].focus();
    });
    btn._menu = {
      part(key, p) { if (p) parts.set(key, { title: "", note: "", ...p, items: (p.items || []).filter(Boolean) }); else parts.delete(key); draw(); return btn._menu; },
      count(n) { const b = btn.querySelector("b"); if (b) b.remove(); if (n) btn.insertAdjacentHTML("beforeend", `<b>${n > 99 ? "99+" : n}</b>`); },
      note(key, html) { const p = parts.get(key); if (p) { p.note = html; draw(); if (!pop.hidden) open(true); } },
      open,
    };
    draw();
    return btn._menu;
  };
})();

// ----- the press: a button goes down to 95 % under the finger and springs back when it's let go, as in Echo
// (prototype-native/ui/community_clip.slint, Pill). The start page's own buttons have their own movement. -----
(() => {
  const WHICH = ":is(.btn, .cl-btn, .fbtn, .cz-b, .mb__btn, .ask button, .talk button):not([class*='btn--'], [disabled], header *, .ep *)";
  const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches || document.documentElement.dataset.motion === "off";
  let down = null;
  const back = () => {
    if (!down) return;
    const { el, move } = down;
    down = null;
    el.animate({ scale: [0.95, 1] }, { duration: 260, easing: "cubic-bezier(.34, 1.7, .64, 1)" });
    move.cancel();
  };
  const press = (el) => { back(); if (el.animate && !still()) down = { el, move: el.animate({ scale: [1, 0.95] }, { duration: 90, easing: "ease-out", fill: "forwards" }) }; };
  addEventListener("pointerdown", (e) => { const el = e.button === 0 && e.target.closest && e.target.closest(WHICH); if (el) press(el); }, { passive: true });
  for (const k of ["pointerup", "pointercancel", "blur"]) addEventListener(k, back);
  // pressed with Enter or the space bar: there is no pointer, so both halves come with the click
  addEventListener("click", (e) => { const el = e.detail === 0 && e.isTrusted && e.target.closest && e.target.closest(WHICH); if (el) { press(el); back(); } });
})();
