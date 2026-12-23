// The window where a clip of mine gets its title, description and game: the step before it goes on the Community page, and
// the same fields to change them later.
// echoPost({ clip, call, post, host }) -> what the server saved, or null when it was closed. clip = { id, title, about, game,
// talk, thumb, dur, public, gate }. post = the button puts the clip on the page too. host = an open window of postWindow() that
// grows into this one (the clips of "Post a clip"); without one it opens its own. call(method, path, body) is the page's own.
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const len = (d) => `${Math.floor((d || 0) / 60)}:${String(Math.floor((d || 0) % 60)).padStart(2, "0")}`;
  const ABOUT = 500, TITLE = 120, GAME = 60;
  const ic = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
  const CSS = `dialog.pc{margin:auto;width:min(1120px,calc(100vw - 48px));max-width:none;padding:0;max-height:calc(100vh - 48px);max-height:calc(100dvh - 48px);overflow:hidden;border-radius:20px;border:1px solid #ffffff1f;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif}dialog.pc[open]{display:flex;flex-direction:column}dialog.pc::backdrop{background:#000c}
.pc button{font:inherit;cursor:pointer}.pc :is(button,input,textarea,a):focus-visible{outline:2px solid #a996ff;outline-offset:2px}
.pc__h{display:flex;align-items:center;gap:14px;flex:none;min-height:72px;padding:0 20px 0 28px;border-bottom:1px solid #ffffff14}.pc__h h3{margin:0;font-size:24px;font-weight:500;letter-spacing:-.02em;line-height:1.25}.pc__h .sp{flex:1}
.pc__x{flex:none;display:grid;place-items:center;width:40px;height:40px;padding:0;border:0;border-radius:10px;background:none;color:#c4c4c4}.pc__x:hover{background:#ffffff12;color:#efefef}.pc__x svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}.pc__h .back{margin-left:-10px}
.pc__f{display:flex;flex-direction:column;min-height:0;flex:1}.pc__in{display:grid;grid-template-columns:minmax(0,1.35fr) minmax(320px,1fr);gap:32px;padding:28px;overflow:auto;align-items:start}
.pc__v{position:relative;display:block;width:100%;aspect-ratio:16/9;padding:0;border:0;border-radius:14px;overflow:hidden;background:#232327;color:#fff}.pc__v :is(img,video){position:absolute;inset:0;width:100%;height:100%;object-fit:contain;background:#000}.pc__v video{opacity:0;transition:opacity .2s}.pc__v.on video,.pc__v.was video{opacity:1}
.pc__v i{position:absolute;left:50%;top:50%;display:grid;place-items:center;width:64px;height:64px;margin:-32px 0 0 -32px;border-radius:50%;background:#000a;transition:opacity .2s,background .15s}.pc__v:hover i{background:#000d}.pc__v i svg{width:26px;height:26px;fill:currentColor}.pc__v.on i{opacity:0}
.pc__t{display:flex;align-items:center;gap:12px;margin-top:12px;color:#a3a3a3;font:13px/1 "JetBrains Mono",ui-monospace,monospace}.pc__t input{flex:1;height:20px;margin:0;appearance:none;background:none;cursor:pointer}.pc__t input::-webkit-slider-runnable-track{height:4px;border-radius:2px;background:linear-gradient(90deg,#7c5cff var(--at,0%),#ffffff2b var(--at,0%))}.pc__t input::-webkit-slider-thumb{appearance:none;box-sizing:border-box;width:16px;height:16px;margin-top:-6px;border-radius:50%;background:#151518;border:2.5px solid #7c5cff;box-shadow:0 2px 6px #0007}.pc__t input::-moz-range-track{height:4px;border-radius:2px;background:#ffffff2b}.pc__t input::-moz-range-progress{height:4px;border-radius:2px;background:#7c5cff}.pc__t input::-moz-range-thumb{box-sizing:border-box;width:16px;height:16px;border-radius:50%;background:#151518;border:2.5px solid #7c5cff;box-shadow:0 2px 6px #0007}
.pc__l{display:grid;gap:20px}.pc__l label,.pc__g{display:grid;gap:8px;font-size:15px;font-weight:500;color:#efefef}.pc__l label span{display:flex;justify-content:space-between;gap:12px}.pc__l small{font-weight:400;color:#8b8b95;font-size:14px}
.pc__l :is(input:not([type=checkbox]),textarea){width:100%;box-sizing:border-box;min-height:48px;padding:12px 14px;border:1px solid #ffffff26;border-radius:10px;background:#0d0d0f;color:#efefef;font:inherit;font-weight:400;font-size:16px;line-height:1.45}.pc__l textarea{height:132px;resize:none}.pc__l :is(input:not([type=checkbox]),textarea):hover{border-color:#ffffff40}.pc__l :is(input:not([type=checkbox]),textarea):focus{outline:2px solid var(--ec-link,#a996ff);outline-offset:-1px;border-color:transparent}
.pc__g{position:relative}.pc__s{position:absolute;left:0;right:0;bottom:calc(100% - 22px);z-index:2;display:grid;grid-template-columns:minmax(0,1fr);max-height:236px;overflow:auto;padding:6px;border:1px solid #ffffff24;border-radius:10px;background:#1d1d20;box-shadow:0 18px 50px #000a}.pc__s[hidden]{display:none}.pc__s button{display:flex;align-items:center;gap:10px;min-height:40px;padding:0 10px;border:0;border-radius:10px;background:none;color:#efefef;text-align:left;font-size:15px;transition:background-color .15s ease}.pc__s button:is(:hover,.on){background:#ffffff14}.pc__s :is(img,.np){flex:none;width:24px;height:24px;border-radius:6px;object-fit:cover}.pc__s img.gi{object-fit:contain;border-radius:0}.pc__s .np{display:grid;place-items:center;background:#ffffff14;color:#c4c4c4;font-size:12.5px;font-style:normal}.pc__s span{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.pc__s button em{flex:none;margin-left:auto;color:#8b8b95;font-style:normal;font-size:14px}
.pc__l .sw{display:flex;align-items:center;justify-content:space-between;gap:16px;cursor:pointer}.pc__l .sw span{display:grid;gap:2px}.sw input{flex:none;appearance:none;width:40px;height:22px;margin:0;border-radius:6px;background:#ffffff1a;cursor:pointer;transition:background .15s}.sw input::before{content:"";display:block;width:16px;height:16px;margin:3px;border-radius:3px;background:#a3a3a3;transition:transform .15s ease-out,background .15s}.sw:hover input:not(:checked){background:#ffffff24}.sw input:checked{background:var(--p-action,var(--p-action,#6a4cf5))}.sw input:checked::before{transform:translateX(18px);background:#fff}
.pc__go{display:flex;gap:12px;align-items:center;flex:none;padding:16px 28px;border-top:1px solid #ffffff14}.pc__go p{flex:1;margin:0;color:#a3a3a3;font-size:15px;line-height:1.4}.pc__go p.bad{color:#ff8b84}.pc__b{flex:none;min-height:46px;padding:0 24px;border-radius:99px;border:1px solid #ffffff33;background:none;color:#efefef;font-weight:500;white-space:nowrap}.pc__b:hover{background:#ffffff12}.pc__b.main{min-width:120px;border-color:transparent;background:var(--p-action,var(--p-action,#6a4cf5));color:#fff}.pc__b.main:hover{background:var(--p-action,var(--p-action,#6a4cf5));filter:brightness(1.12)}.pc__b:disabled{opacity:.5;cursor:default}
:root.pcgo::view-transition-group(*){animation-duration:.28s;animation-timing-function:cubic-bezier(.2,.7,.2,1)}:root.pcgo::view-transition-old(root),:root.pcgo::view-transition-new(root){animation:none}:root.pcgo::view-transition-group(pcpic){z-index:1}:root.pcgo dialog.pc::backdrop{view-transition-name:pcdim}
@media(max-width:820px){dialog.pc{width:calc(100vw - 24px);max-height:calc(100dvh - 24px)}.pc__in{grid-template-columns:minmax(0,1fr);gap:22px;padding:18px}.pc__h{min-height:62px;padding:0 12px 0 18px}.pc__h h3{font-size:20px}.pc__go{flex-wrap:wrap;padding:14px 18px}.pc__go p{flex-basis:100%}.pc__go p:empty{display:none}.pc__b{flex:1;padding:0 14px}.pc__l textarea{height:104px}}
@media(prefers-reduced-motion:reduce){.pc *{transition:none!important}}`;
  const X = "M6 6l12 12 M18 6L6 18";

  /// an empty window of this look; show() is the page's
  window.echoPostWindow = (label) => {
    if (!document.getElementById("pc-css")) { const s = document.createElement("style"); s.id = "pc-css"; s.textContent = CSS; document.head.append(s); }
    const d = document.createElement("dialog");
    d.className = "pc"; d.setAttribute("aria-label", label);
    d.addEventListener("close", () => setTimeout(() => d.remove(), 220));
    document.body.append(d);
    return d;
  };
  /// change() with the window growing or shrinking to its new size, and the picture `from` becoming the one change() returns
  window.echoPostGrow = (d, from, change) => {
    const root = document.documentElement;
    if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) { change(); return; }
    const name = (e, n) => { if (e) e.style.viewTransitionName = n; };
    let to = null;
    root.classList.add("pcgo"); name(d, "pcwin"); name(from, "pcpic");
    const t = document.startViewTransition(() => { name(from, ""); to = change(); name(to, "pcpic"); });
    t.finished.finally(() => { name(d, ""); name(to, ""); root.classList.remove("pcgo"); });
  };

  // the video: a click plays or pauses it, the line under it jumps. It loads with the first click
  function film(box, clip) {
    const b = box.querySelector(".pc__v"), bar = box.querySelector("input"), [now, all] = box.querySelectorAll("time");
    let v = null;
    const at = (t) => { const d = (v && v.duration) || clip.dur || 1; now.textContent = len(t); bar.style.setProperty("--at", `${Math.min(100, t / d * 100)}%`); bar.value = String(t / d * 1000); };
    const load = () => {
      if (v) return v;
      v = document.createElement("video");
      v.src = `/s/${clip.id}.mp4`; v.playsInline = true; v.volume = 0.5;
      b.querySelector("i").before(v);
      v.onplay = () => b.classList.add("on", "was"); v.onpause = () => b.classList.remove("on");
      v.ontimeupdate = () => at(v.currentTime); v.onloadedmetadata = () => { all.textContent = len(v.duration); };
      return v;
    };
    b.onclick = () => { load(); if (v.paused) v.play().catch(() => {}); else v.pause(); };
    bar.oninput = () => { const t = Number(bar.value) / 1000 * ((v && v.duration) || clip.dur || 0); load().currentTime = t; b.classList.add("was"); at(t); };
    return () => { if (v) { v.pause(); v.removeAttribute("src"); v.load(); } };
  }

  // the game's field: my own games first, then the ones on the Community page
  function games(box, mine) {
    const input = box.querySelector("input"), list = box.querySelector(".pc__s");
    const key = (name) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
    let timer = 0, found = [];
    const close = () => { list.hidden = true; input.setAttribute("aria-expanded", "false"); };
    // `all` = the box was just entered: every game but the one it has
    const draw = (all) => {
      const has = input.value.trim(), q = all === true ? "" : key(has), seen = new Set();
      // my folder "SCP Secret Laboratory" and the page's "SCP: Secret Laboratory" are one game: the page's spelling
      const rows = [...mine.map((name) => found.find((f) => key(f.name) === key(name)) || { name }), ...found].filter((g) => {
        const k = key(g.name);
        if (!k || g.name === has || !k.includes(q) || seen.has(k)) return false;
        seen.add(k); return true;
      }).slice(0, 8);
      list.innerHTML = rows.map((g) => `<button type="button" tabindex="-1" data-g="${esc(g.name)}">${g.html || `<i class="np">${esc([...g.name][0].toUpperCase())}</i>`}<span>${esc(g.name)}</span>${g.n ? `<em>${g.n} ${g.n === 1 ? "clip" : "clips"}</em>` : ""}</button>`).join("");
      list.hidden = !rows.length; input.setAttribute("aria-expanded", String(!!rows.length));
    };
    // coming back to the window isn't entering the box: what's typed isn't picked out, the next letter would replace it
    let away = false;
    input.onfocus = () => { if (!away) input.select(); draw(!away); away = false; };
    input.oninput = () => {
      draw(); clearTimeout(timer);
      const q = input.value.trim();
      if (q.length >= 2) timer = setTimeout(() => fetch(`/clips/find?q=${encodeURIComponent(q)}`).then((r) => (r.ok ? r.json() : null)).then((x) => { if (x && x.q === input.value.trim() && document.activeElement === input) { found = x.games; const on = key(list.querySelector(".on")?.dataset.g || ""); draw(); if (on) [...list.children].find((b) => key(b.dataset.g) === on)?.classList.add("on"); } }).catch(() => {}), 180);
    };
    input.onblur = () => { away = !document.hasFocus(); close(); };
    list.onpointerdown = (e) => { e.preventDefault(); const b = e.target.closest("[data-g]"); if (b) { input.value = b.dataset.g; close(); } };
    input.onkeydown = (e) => {
      const r = [...list.children], at = r.findIndex((x) => x.classList.contains("on"));
      if (list.hidden) return;
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
      else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); const n = e.key === "ArrowDown" ? (at + 1) % r.length : (at <= 0 ? r.length : at) - 1; r.forEach((x, i) => x.classList.toggle("on", i === n)); r[n].scrollIntoView({ block: "nearest" }); }
      else if (e.key === "Enter" && at >= 0) { e.preventDefault(); input.value = r[at].dataset.g; close(); }
    };
  }

  window.echoPost = ({ clip, call, post, host, from, mine = [] }) => new Promise((done) => {
    const on = post || clip.public, name = post ? "Post this clip" : "Edit this clip";
    const f = document.createElement("form");
    f.className = "pc__f"; f.noValidate = true;
    f.innerHTML = `<div class="pc__h">${host ? `<button class="pc__x back" type="button" data-a="back" aria-label="Back">${ic("M19 12H5 M11 6l-6 6 6 6")}</button>` : ""}<h3>${name}</h3><span class="sp"></span><button class="pc__x" type="button" data-a="shut" aria-label="Close">${ic(X)}</button></div>
<div class="pc__in"><div class="pc__m"><button class="pc__v" type="button" aria-label="Play"${clip.gate ? " disabled" : ""}>${clip.thumb ? `<img src="/s/${esc(clip.id)}.jpg" alt="">` : ""}${clip.gate ? "" : `<i>${ic("M8 5.5v13l10.5-6.5z")}</i>`}</button>${clip.gate ? "" : `<div class="pc__t"><time>0:00</time><input type="range" min="0" max="1000" value="0" aria-label="Position"><time>${len(clip.dur)}</time></div>`}</div>
<div class="pc__l"><label><span>Title</span><input name="title" maxlength="${TITLE}" autocomplete="off"><small>The clip on your PC gets this name too, from Echo 2.0.59 on.</small></label>
<label><span>Description <small data-n></small></span><textarea name="about" maxlength="${ABOUT}" placeholder="What happened? (optional)"></textarea></label>
<div class="pc__g"><label><span>Game</span><input name="game" maxlength="${GAME}" autocomplete="off" role="combobox" aria-expanded="false" aria-autocomplete="list" placeholder="None"></label><div class="pc__s" hidden></div></div>
${on ? `<label class="sw"><span>Comments<small>People can comment under your clip</small></span><input type="checkbox" name="talk" role="switch"></label>` : ""}</div></div>
<div class="pc__go"><p role="status"></p>${!post && clip.public ? '<button class="pc__b" type="button" data-a="off">Take it off the page</button>' : ""}<button class="pc__b main" type="submit">${post ? "Post" : "Save"}</button></div>`;
    const el = f.elements, no = f.querySelector(".pc__go p"), n = f.querySelector("[data-n]"), go = f.querySelector("[type=submit]");
    const hint = post ? "Everybody can watch it with your name next to it. You can take it off again whenever you want." : clip.public ? "" : "Everybody with the link sees this.";
    const say = (t, bad) => { no.textContent = t; no.classList.toggle("bad", !!bad); };
    el.title.value = clip.title || ""; el.about.value = clip.about || ""; el.game.value = clip.game || ""; say(hint);
    if (el.talk) el.talk.checked = clip.talk !== false;
    const was = JSON.stringify([el.title.value, el.about.value, el.game.value]), same = () => JSON.stringify([el.title.value, el.about.value, el.game.value]) === was;
    const count = () => { const left = ABOUT - el.about.value.length; n.textContent = left <= 100 ? `${left} left` : ""; };
    el.about.oninput = count; count();
    const stop = clip.gate ? () => {} : film(f.querySelector(".pc__m"), clip);
    games(f.querySelector(".pc__g"), mine);
    const d = host || window.echoPostWindow(name);
    let over = false;
    const end = (r, shut) => {
      if (over) return;
      over = true; stop();
      d.removeEventListener("close", gone); d.removeEventListener("mousedown", next);
      if (host) done({ saved: r, shut: !!shut, form: f }); else { if (d.open) d.close(); done(r); }
    };
    const gone = () => end(null, true);
    // a click next to the window closes it, but not with something typed in it
    const next = (e) => { if (e.target === d && same()) d.close(); };
    const send = async (b) => {
      const all = f.querySelectorAll(".pc__go button");
      all.forEach((x) => { x.disabled = true; }); say(b.public ? "Posting." : "Saving.");
      const r = await echoWrite(call, "/my/public", { id: clip.id, ...b });
      all.forEach((x) => { x.disabled = false; });
      // the pages name their answer differently (x on the list pages, y on the clip page)
      if (r.no === undefined) end(r.x || r.y); else say(r.no || hint, !!r.no);
    };
    f.onclick = (e) => {
      const a = e.target.closest("[data-a]");
      if (!a) return;
      if (a.dataset.a === "back") end(null); else if (a.dataset.a === "shut") d.close(); else send({ public: false });
    };
    f.onsubmit = (e) => {
      e.preventDefault();
      if (go.disabled) return;
      if (!el.title.value.trim()) { say("Give the clip a title.", true); el.title.focus(); return; }
      send({ title: el.title.value, about: el.about.value, ...(el.game.value.trim() !== (clip.game || "") ? { game: el.game.value } : {}), ...(el.talk ? { talk: el.talk.checked } : {}), ...(post ? { public: true } : {}) });
    };
    d.addEventListener("close", gone); d.addEventListener("mousedown", next);
    const focus = () => { if (matchMedia("(hover: hover)").matches) { el.title.focus(); el.title.select(); } };
    if (host) window.echoPostGrow(d, from, () => { [...d.children].forEach((x) => { x.hidden = true; }); d.classList.remove("pick"); d.append(f); focus(); return f.querySelector(".pc__v"); });
    else { d.append(f); d.showModal(); focus(); }
  });
})();
