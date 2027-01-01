// Echo share page player: smooth, thick timeline (updated every frame like YouTube), buffered bar,
// hover time, play / volume / speed / fullscreen, keyboard shortcuts. Without this file the browser's own player is used.
(() => {
  const v = document.querySelector(".player video");
  const box = document.querySelector(".player");
  if (!v || !box) return;
  v.controls = false;
  box.classList.add("ep");
  // one view once the video has really played for a second (the server counts each viewer once a day)
  const vid = box.dataset.id || (location.pathname.match(/^\/s\/([a-z0-9]{6,20})$/) || [])[1];
  // opened from the admin or moderators' pages (#staff on the link): checking a clip adds no view, also after a reload in that tab.
  // The mark leaves the address at once, so a link copied from here counts as usual
  let staff = false;
  try {
    if (vid && location.hash === "#staff") { sessionStorage.setItem(`staff:${vid}`, "1"); history.replaceState(null, "", location.pathname + location.search); }
    staff = !!(vid && sessionStorage.getItem(`staff:${vid}`));
  } catch { /* private window: counts as usual */ }
  if (vid && !staff) {
    const seen = () => {
      if (v.currentTime < 1) return;
      v.removeEventListener("timeupdate", seen);
      // only the name of the site somebody came from (Discord, Reddit ...), never the address
      let from = "";
      try { from = document.referrer ? new URL(document.referrer).hostname : ""; } catch {}
      try { navigator.sendBeacon ? navigator.sendBeacon(`/s/${vid}/view`, from) : fetch(`/s/${vid}/view`, { method: "POST", body: from, keepalive: true }); } catch {}
    };
    v.addEventListener("timeupdate", seen);
  }
  const I = {
    play: '<path d="M8.7 5.5v13l11-6.5z"/>',
    pause: '<path d="M7 5h3.5v14H7zM13.5 5H17v14h-3.5z"/>',
    vol: '<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path class="w" d="M15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11"/>',
    mute: '<path d="M4 9.5h3.5L12 5.5v13l-4.5-4H4z"/><path class="w" d="M16 9.5l5 5M21 9.5l-5 5"/>',
    full: '<path class="w" d="M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5"/>',
    exit: '<path class="w" d="M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5"/>',
  };
  const svg = (k) => `<svg viewBox="0 0 24 24">${I[k]}</svg>`;
  const STEPS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 2, 3], SLOW = 0.1, FAST = 4;
  // slanted ticks like the Echo app's volume: n of them, the first `lit` filled (whole ticks, so the edge keeps the slant)
  const ticks = (n) => `<svg viewBox="0 0 ${n * 7 + 1} 12" width="${n * 7 + 1}" height="12" aria-hidden="true">${Array.from({ length: n }, (_, i) => `<path d="M${i * 7 + 3.9} 0H${i * 7 + 7.9}L${i * 7 + 4} 12H${i * 7}Z"/>`).join("")}</svg>`;
  const light = (el, lit) => el.querySelectorAll("path").forEach((p, i) => p.classList.toggle("on", i < lit));
  const ui = document.createElement("div");
  ui.className = "epui";
  ui.innerHTML = `
    <div class="epbig">${svg("play")}</div>
    <div class="epbar">
      <div class="eptl" role="slider" aria-label="Position" tabindex="0"><div class="eptrack"><i class="epbuf"></i><i class="epdone"></i></div><i class="epknob"></i><span class="eptip">0:00</span></div>
      <div class="eprow">
        <button class="epb" data-a="play" aria-label="Play">${svg("play")}</button>
        <span class="eptime"><b>0:00</b> <i>/</i> <span>0:00</span></span>
        <span class="epgrow"></span>
        <button class="epsp" data-a="speed" aria-label="Playback speed" aria-haspopup="true" aria-expanded="false"><span>Speed</span><b>1.00×</b></button>
        <div class="epvol"><button class="eplbl" data-a="mute" aria-label="Mute">Vol</button><span class="eptk" role="slider" tabindex="0" aria-label="Volume" aria-valuemin="0" aria-valuemax="100">${ticks(10)}<span class="eptip epvtip">100 %</span></span></div>
        <button class="epb" data-a="full" aria-label="Fullscreen">${svg("full")}</button>
      </div>
    </div>
    <div class="epsm" role="dialog" aria-label="Playback speed" hidden>
        <p>Playback speed</p>
        <div class="eplist">${STEPS.map((x) => `<button type="button" data-s="${x}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg><span>${x}×</span>${x === 1 ? "<em>Normal</em>" : ""}</button>`).join("")}</div>
        <div class="epother"><span>Other</span><button type="button" data-n="-1" aria-label="Slower"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14"/></svg></button><input type="text" inputmode="decimal" maxlength="6" aria-label="Speed"><button type="button" data-n="1" aria-label="Faster"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14 M5 12h14"/></svg></button></div>
        <div class="epline" role="slider" tabindex="0" aria-label="Speed" aria-valuemin="0.1" aria-valuemax="4"><i></i><b></b>${STEPS.map((x) => `<u style="left:${(Math.log(x / SLOW) / Math.log(FAST / SLOW) * 100).toFixed(2)}%"></u>`).join("")}<s></s></div>
    </div>`;
  box.appendChild(ui);
  // calls `go` each time the video plays from its start again: Replay, a loop, the timeline pulled back to 0 (then once it plays)
  const fromStart = ((v, go) => {
    let away = false;
    const look = () => {
      if (v.currentTime > 1) away = true;
      else if (away && !v.paused && !v.seeking && v.currentTime < 0.6) { away = false; go(); }
    };
    for (const e of ["playing", "seeked", "timeupdate"]) v.addEventListener(e, look);
  });
  // Echo watermark: sits on the picture itself (not on black bars), same size/spot as the burned-in one,
  // and its animation (0.75 s of nothing, then 1.6 s) starts when the video does
  const wm = box.querySelector(".wm");
  if (wm) {
    const src = wm.getAttribute("src");
    wm.removeAttribute("src");
    wm.style.visibility = "hidden";
    const place = () => {
      const bw = box.clientWidth, bh = box.clientHeight, vw = v.videoWidth, vh = v.videoHeight;
      if (!vw || !vh || !bw || !bh) return;
      // the site zooms the whole page on big screens: measured boxes come zoomed, the styles set here are not
      const bb = box.getBoundingClientRect(), z = bb.width / box.offsetWidth || 1, r0 = v.getBoundingClientRect();
      const vb = { left: r0.left / z, top: r0.top / z, width: r0.width / z, height: r0.height / z }, b0 = { left: bb.left / z, top: bb.top / z };
      const s = Math.min(vb.width / vw, vb.height / vh), pw = vw * s, ph = vh * s;
      const left = vb.left - b0.left + (vb.width - pw) / 2, top = vb.top - b0.top + (vb.height - ph) / 2;
      wm.style.maxHeight = "none";
      wm.style.height = Math.max(12, ph * 0.075 * (+wm.dataset.size || 100) / 100) + "px"; // data-size: per cent, picked in Echo
      wm.style.right = bw - (left + pw) + ph * 0.025 + "px";
      wm.style.bottom = bh - (top + ph) + ph * 0.025 + "px";
    };
    let shown = false, file = null, now = "";
    const show = () => { if (shown) return; shown = true; place(); wm.src = src; wm.style.visibility = ""; fromStart(v, move); };
    // the same address again keeps showing the last picture: a new one for the same bytes makes it move from the start
    const move = async () => {
      try { file ||= await (await fetch(src)).blob(); } catch { return; }
      const old = now;
      wm.src = now = URL.createObjectURL(file);
      if (old) URL.revokeObjectURL(old);
    };
    v.addEventListener("loadedmetadata", place);
    v.addEventListener("playing", show);
    v.addEventListener("pause", () => { if (!shown) show(); });
    addEventListener("resize", place);
    document.addEventListener("fullscreenchange", () => setTimeout(place, 50));
    document.addEventListener("webkitfullscreenchange", () => setTimeout(place, 50));
    if (window.ResizeObserver) new ResizeObserver(place).observe(box);
    setTimeout(show, 4000);   // autoplay blocked and nobody pressed play: show it anyway
  }
  const $ = (s) => ui.querySelector(s);
  const tl = $(".eptl"), done = $(".epdone"), buf = $(".epbuf"), knob = $(".epknob"), tip = $(".eptip");
  const vtip = $(".epvtip"); // the volume in % over the ticks while the mouse is on them, like the app (9 Dec 2026)
  const bPlay = $('[data-a="play"]'), bMute = $('[data-a="mute"]'), bFull = $('[data-a="full"]'), vol = $(".epvol .eptk"), tNow = $(".eptime b"), tAll = $(".eptime span"), big = $(".epbig");
  const fmt = (t) => { t = Math.max(0, t || 0); const m = Math.floor(t / 60), s = Math.floor(t % 60); return `${m}:${String(s).padStart(2, "0")}`; };
  const dur = () => (isFinite(v.duration) ? v.duration : 0);
  // phones/tablets: tap shows/hides the controls (like YouTube), the middle button plays/pauses
  let touch = matchMedia("(hover: none)").matches;
  const setTouch = (t) => { touch = t; box.classList.toggle("touch", t); };
  setTouch(touch);
  box.addEventListener("pointerdown", (e) => setTouch(e.pointerType === "touch" || e.pointerType === "pen"), true);

  // ---- smooth timeline: redraw every animation frame while playing (timeupdate only fires ~4x a second)
  let dragging = false, dragT = 0;
  const draw = () => {
    const d = dur(), t = dragging ? dragT : v.currentTime, p = d ? Math.min(1, t / d) : 0;
    done.style.transform = `scaleX(${p})`;
    knob.style.left = p * 100 + "%";
    tNow.textContent = fmt(t); tAll.textContent = fmt(d);
    if (v.buffered.length && d) buf.style.transform = `scaleX(${Math.min(1, v.buffered.end(v.buffered.length - 1) / d)})`;
  };
  let raf = 0;
  const loop = () => { draw(); raf = v.paused ? 0 : requestAnimationFrame(loop); };
  const kick = () => { if (!raf) raf = requestAnimationFrame(loop); };
  ["play", "playing", "seeked", "loadedmetadata", "progress", "timeupdate", "durationchange"].forEach((e) => v.addEventListener(e, () => { draw(); if (!v.paused) kick(); }));

  // ---- play / pause
  const syncPlay = () => {
    bPlay.innerHTML = svg(v.paused ? "play" : "pause");
    bPlay.setAttribute("aria-label", v.paused ? "Play" : "Pause");
    box.classList.toggle("paused", v.paused);
    big.innerHTML = svg(v.paused ? "play" : "pause");
  };
  v.addEventListener("play", syncPlay); v.addEventListener("pause", syncPlay); v.addEventListener("ended", syncPlay);
  // A clip that didn't open or broke off is loaded again by itself, from the same second: most often the server or the line was
  // gone for a moment (22 Dec 2026). Three times, like in the app; after that the big button stands there and a press tries again.
  const again = ((v, stopped) => {
    const LATER = [700, 2000, 4000];
    // the browser pauses a video that fails before it says so: whether it was playing is remembered here
    let tries = 0, from = 0, due = 0, on = v.autoplay || v.paused === false;
    v.addEventListener("play", () => { on = true; });
    v.addEventListener("pause", () => { if (!v.error) on = false; });
    const load = () => {
      due = 0;
      // load() forgets the speed, and autoplay would start one that somebody paused
      const at = v.currentTime || from, rate = v.playbackRate;
      from = at;
      v.autoplay = false;
      v.addEventListener("loadedmetadata", () => { if (at) v.currentTime = at; v.playbackRate = rate; }, { once: true });
      v.load();
      if (on) v.play().catch(() => {});
    };
    const failed = () => {
      if (due) return;
      if (tries < LATER.length) due = setTimeout(load, LATER[tries++]); else { v.pause(); stopped(); }
    };
    v.addEventListener("error", failed);
    if (v.error) failed();   // it failed before this script was there
    // it plays: the next failure starts from the first try again
    v.addEventListener("timeupdate", () => { if (!v.error && v.currentTime > from + 5) tries = 0; });
    return () => { tries = 0; on = true; clearTimeout(due); load(); };
  })(v, syncPlay);
  const toggle = () => (v.error ? again() : v.paused ? v.play().catch(() => {}) : v.pause());
  bPlay.onclick = toggle;
  big.onclick = (e) => { e.stopPropagation(); toggle(); wake(); };
  v.addEventListener("click", () => {
    if (performance.now() - speedShut < 400) return;   // that click only closed the speed panel
    if (!touch) return toggle();
    if (box.classList.contains("idle") || v.paused) wake();   // tap: show the controls
    else { clearTimeout(idle); box.classList.add("idle"); }   // tap again: hide them
  });
  // the system counts two clicks up to half a second apart, so pausing and playing on purpose went fullscreen: 0.3 s, as in Echo (Twice)
  let press = 0, before = 0;
  v.addEventListener("pointerdown", (e) => { if (e.button === 0) { before = press; press = e.timeStamp; } });
  v.addEventListener("dblclick", () => { if (!touch && press - before <= 300) fullscreen(); });

  // ---- seeking: click or drag anywhere on the (thick) bar
  const at = (e) => { const r = tl.getBoundingClientRect(); return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)) * dur(); };
  tl.addEventListener("pointerdown", (e) => {
    if (!dur()) return;
    dragging = true; tl.setPointerCapture(e.pointerId); box.classList.add("seeking");
    const wasPlaying = !v.paused; v.pause();
    dragT = at(e); v.currentTime = dragT; draw();
    const mv = (ev) => { dragT = at(ev); v.currentTime = dragT; draw(); };
    const up = () => {
      dragging = false; box.classList.remove("seeking");
      tl.removeEventListener("pointermove", mv); tl.removeEventListener("pointerup", up); tl.removeEventListener("pointercancel", up);
      if (wasPlaying) v.play().catch(() => {});
      draw();
    };
    tl.addEventListener("pointermove", mv); tl.addEventListener("pointerup", up); tl.addEventListener("pointercancel", up);
  });
  tl.addEventListener("pointermove", (e) => {   // time under the mouse
    // on big screens the page is zoomed: the mouse comes in zoomed pixels, the label's place is set in the bar's own
    const r = tl.getBoundingClientRect(), z = r.width / tl.offsetWidth || 1, x = Math.min(r.width, Math.max(0, e.clientX - r.left)) / z;
    tip.textContent = fmt(at(e)); tip.style.left = x + "px";
  });

  // ---- volume (remembered in this browser)
  try { const s = JSON.parse(localStorage.getItem("ep_vol") || "null"); if (s) { v.volume = s.v; v.muted = s.m; } } catch (e) {}
  const syncVol = () => {
    light(vol, Math.round(v.volume * 10));
    vol.classList.toggle("muted", v.muted);
    vol.setAttribute("aria-valuenow", String(Math.round((v.muted ? 0 : v.volume) * 100)));
    vtip.textContent = v.muted ? "Muted" : Math.round(v.volume * 100) + " %";
    bMute.textContent = v.muted ? "Muted" : "Vol";
    bMute.setAttribute("aria-label", v.muted ? "Unmute" : "Mute");
    try { localStorage.setItem("ep_vol", JSON.stringify({ v: v.volume, m: v.muted })); } catch (e) {}
  };
  v.addEventListener("volumechange", syncVol);
  // ticks: click or drag sets it (whole ticks); the arrow keys on them step 10 %
  const drag = (el, set) => el.addEventListener("pointerdown", (e) => {
    const at = (ev) => { const r = el.getBoundingClientRect(); set(Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width))); };
    try { el.setPointerCapture(e.pointerId); } catch (x) { /* fine without */ }
    at(e);
    const mv = (ev) => at(ev), up = () => { el.removeEventListener("pointermove", mv); el.removeEventListener("pointerup", up); el.removeEventListener("pointercancel", up); };
    el.addEventListener("pointermove", mv); el.addEventListener("pointerup", up); el.addEventListener("pointercancel", up);
  });
  drag(vol, (f) => { v.volume = Math.round(f * 10) / 10; v.muted = v.volume === 0; });
  vol.addEventListener("keydown", (e) => {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    e.preventDefault(); e.stopPropagation();
    v.muted = false; v.volume = Math.min(1, Math.max(0, Math.round(v.volume * 10 + (e.key === "ArrowRight" ? 1 : -1)) / 10));
  });
  bMute.onclick = () => { v.muted = !v.muted; if (!v.muted && v.volume === 0) v.volume = 0.6; };

  // ---- speed: a list of steps, − / + and a box for any value, and a line from 0.1x to 4x (remembered in this
  // browser). The line runs on a log scale so 0.1-1x gets as much room as 1-4x, and it sticks a little at each step.
  const bSpeed = $('[data-a="speed"]'), sm = $(".epsm"), range = $(".epline"), typed = $(".epother input");
  let speedShut = 0;
  const clampS = (x) => Math.round(Math.min(FAST, Math.max(SLOW, x)) * 100) / 100;
  const toPos = (x) => Math.log(x / SLOW) / Math.log(FAST / SLOW);
  const fromPos = (p) => { const x = SLOW * Math.pow(FAST / SLOW, p), near = STEPS.find((st) => Math.abs(x - st) / st < 0.04); return near || clampS(x); };
  const setSpeed = (x) => { x = clampS(x); v.playbackRate = x; v.defaultPlaybackRate = x; };
  try { v.preservesPitch = true; v.webkitPreservesPitch = true; } catch (e) {}
  const syncSpeed = () => {
    const x = v.playbackRate || 1;
    bSpeed.querySelector("b").textContent = x.toFixed(2) + "×";
    bSpeed.classList.toggle("on", x !== 1);
    sm.querySelectorAll("[data-s]").forEach((b) => b.classList.toggle("on", +b.dataset.s === x));
    const at = (toPos(x) * 100).toFixed(2) + "%";
    range.querySelector("b").style.width = at;
    range.querySelector("s").style.left = at;
    range.setAttribute("aria-valuenow", String(x));
    if (document.activeElement !== typed) typed.value = x.toFixed(2) + "×";
    try { localStorage.setItem("ep_speed", String(x)); } catch (e) {}
  };
  const openSpeed = (on) => {
    sm.hidden = !on;
    // a short player (a phone) has no room above the bar: the panel lies over the bar then
    sm.classList.toggle("over", box.clientHeight < 340);
    bSpeed.setAttribute("aria-expanded", String(on));
    if (on) { document.dispatchEvent(new CustomEvent("echo-popup", { detail: "speed" })); syncSpeed(); wake(); }
  };
  try { const s0 = parseFloat(localStorage.getItem("ep_speed")); if (s0 >= SLOW && s0 <= FAST) setSpeed(s0); } catch (e) {}
  v.addEventListener("ratechange", syncSpeed);
  bSpeed.onclick = () => openSpeed(sm.hidden);
  sm.addEventListener("click", (e) => {
    const b = e.target.closest("[data-s]"), n = e.target.closest("[data-n]");
    if (b) { setSpeed(+b.dataset.s); openSpeed(false); bSpeed.focus(); }
    else if (n) setSpeed((v.playbackRate || 1) + 0.05 * +n.dataset.n);
  });
  drag(range, (f) => setSpeed(fromPos(f)));
  range.addEventListener("keydown", (e) => { if (e.key === "ArrowRight" || e.key === "ArrowLeft") { e.preventDefault(); stepSpeed(e.key === "ArrowRight"); } });
  const typedGo = () => { const x = parseFloat(typed.value.replace(",", ".").replace(/[×xX]\s*$/, "")); if (x > 0) setSpeed(x); syncSpeed(); };
  typed.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { e.preventDefault(); typedGo(); typed.select(); }
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); setSpeed((v.playbackRate || 1) + (e.key === "ArrowUp" ? 0.05 : -0.05)); typed.value = v.playbackRate.toFixed(2); typed.select(); }
  });
  typed.addEventListener("blur", typedGo);
  typed.addEventListener("focus", () => { typed.value = (v.playbackRate || 1).toFixed(2); typed.select(); });
  sm.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.stopPropagation(); openSpeed(false); bSpeed.focus(); } });
  document.addEventListener("pointerdown", (e) => { if (!sm.hidden && !sm.contains(e.target) && !bSpeed.contains(e.target)) { openSpeed(false); speedShut = performance.now(); } }, true);
  document.addEventListener("echo-popup", (e) => { if (e.detail !== "speed" && !sm.hidden) openSpeed(false); });
  const stepSpeed = (up) => { const x = v.playbackRate || 1, next = up ? STEPS.find((st) => st > x + 0.001) : [...STEPS].reverse().find((st) => st < x - 0.001); if (next) setSpeed(next); };

  // ---- fullscreen
  // iPhone Safari can't put a <div> in fullscreen, only the <video> itself (then iOS shows its own player)
  const fsEl = () => document.fullscreenElement || document.webkitFullscreenElement;
  const fullscreen = () => {
    try {
      let r;
      if (fsEl()) r = (document.exitFullscreen || document.webkitExitFullscreen).call(document);
      else if (box.requestFullscreen) r = box.requestFullscreen({ navigationUI: "hide" });
      else if (box.webkitRequestFullscreen) r = box.webkitRequestFullscreen();
      else if (v.webkitEnterFullscreen) r = v.webkitEnterFullscreen();
      if (r && r.then) r.then(() => {
        // phones: turn sideways for wide clips (Android Chrome; ignored elsewhere)
        if (touch && fsEl() && v.videoWidth > v.videoHeight && screen.orientation && screen.orientation.lock) screen.orientation.lock("landscape").catch(() => {});
      }).catch(() => {});
    } catch (e) {}
  };
  bFull.onclick = fullscreen;
  // fullscreen: a click flung into the bottom-right corner exits too (like YouTube) - only the button's own square
  // out to the screen's corner, not the rest of the bottom edge
  box.addEventListener("click", (e) => {
    if (!fsEl() || e.target.closest("[data-a]")) return;
    const r = bFull.getBoundingClientRect(), b = box.getBoundingClientRect();
    if (!r.width) return; // the controls are hidden: no corner
    if (e.clientX >= r.left && e.clientY >= r.top && e.clientX <= b.right && e.clientY <= b.bottom) {
      e.stopPropagation();
      e.preventDefault();
      fullscreen();
    }
  }, true);
  const fsChange = () => {
    bFull.innerHTML = svg(fsEl() ? "exit" : "full");
    if (!fsEl() && screen.orientation && screen.orientation.unlock) try { screen.orientation.unlock(); } catch (e) {}
  };
  document.addEventListener("fullscreenchange", fsChange);
  document.addEventListener("webkitfullscreenchange", fsChange);

  // ---- controls fade out while playing and the mouse rests
  let idle = 0;
  const wake = () => { box.classList.remove("idle"); clearTimeout(idle); idle = setTimeout(() => { if (!v.paused && !dragging && sm.hidden) box.classList.add("idle"); }, touch ? 3000 : 2200); };
  // mouse only: on phones a tap also sends move/leave events, which would hide the controls straight away
  box.addEventListener("pointermove", (e) => { if (e.pointerType === "mouse") wake(); });
  box.addEventListener("pointerleave", (e) => { if (e.pointerType === "mouse" && !v.paused) box.classList.add("idle"); });
  ui.querySelector(".epbar").addEventListener("pointerdown", () => wake());   // using the bar keeps it visible
  v.addEventListener("play", wake);

  // ---- keyboard: Space/K play, ←/→ 5 s, J/L 10 s, ↑/↓ volume, F fullscreen, M mute, 0-9 jump, < / > speed
  // the trailer on the front page (data-guest) is one thing among many: put away, scrolled past or with something else in focus, the keys
  // belong to the page
  const elsewhere = (on) => {
    if (box.dataset.guest === undefined) return false;
    const r = box.getBoundingClientRect();
    return !r.height || r.bottom < 0 || r.top > innerHeight || !(on === document.body || box.contains(on));
  };
  document.addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;   // Ctrl+F (find), Ctrl+K … stay the browser's
    if (elsewhere(e.target)) return;
    if (e.target.closest && e.target.closest("input,textarea")) return;
    if (e.target.closest && e.target.closest(".epsm")) return;
    const k = e.key.toLowerCase(), d = dur();
    if (k === " " || k === "k") { e.preventDefault(); toggle(); }
    else if (k === "arrowleft") { e.preventDefault(); v.currentTime = Math.max(0, v.currentTime - 5); }
    else if (k === "arrowright") { e.preventDefault(); v.currentTime = Math.min(d, v.currentTime + 5); }
    else if (k === "j") v.currentTime = Math.max(0, v.currentTime - 10);
    else if (k === "l") v.currentTime = Math.min(d, v.currentTime + 10);
    else if (k === "arrowup") { e.preventDefault(); v.muted = false; v.volume = Math.min(1, v.volume + 0.1); }
    else if (k === "arrowdown") { e.preventDefault(); v.volume = Math.max(0, v.volume - 0.1); }
    else if (k === "f") fullscreen();
    else if (k === "m") v.muted = !v.muted;
    else if (k === "<" || k === ">") stepSpeed(k === ">");
    else if (/^[0-9]$/.test(k) && d) v.currentTime = d * (+k / 10);
    else return;
    wake(); draw();
  });

  syncPlay(); syncVol(); syncSpeed(); draw();
  if (!v.paused) { kick(); wake(); }   // it played before this script was there
  if (v.autoplay) v.play().catch(() => { syncPlay(); });   // browsers may block autoplay with sound: then the big play button shows
})();
