// A clip's own page: when the clip ends, its last frame stays (a little darker) with a Replay button, and the first clip
// in the list next to it waits in the player's corner as "Next", a bar filling over 5 s before it plays. The × stops
// the countdown (the card stays as a plain link); Esc or playing this clip again closes it. The countdown waits while
// the tab is hidden or the pointer rests on the card. In full screen the next clip plays in this same player, so full
// screen stays on (a new page always leaves it); leaving full screen then loads that clip's own page. No list next to the
// clip, or a clip that loops: nothing happens. A clip opened from somebody's profile, and the ones picked next to it: the
// card is there, but nothing starts by itself (Echo does the same).
(() => {
  const v = document.querySelector(".player video");
  const box = document.querySelector(".player");
  if (!v || !box) return;
  const SECS = 5;
  let end = null, swapped = false;
  // a clip's page tells the next one nothing about itself, so it leaves the address of the clip that was picked. That's for one look only;
  // the page then keeps it with its place in the history, for the back button
  const store = (f) => { try { return f(sessionStorage); } catch { return null; } };
  const from = (() => { try { return new URL(document.referrer); } catch { return null; } })();
  const left = store((s) => s.getItem("picked")) === location.pathname, was = !!(history.state && history.state.picked);
  store((s) => s.removeItem("picked"));
  const picked = was || (from && from.origin === location.origin ? /^\/([a-z]{2}\/)?u\/[^/]+\/?$/.test(from.pathname) : left);
  if (picked && !was) history.replaceState({ ...history.state, picked: true }, "");
  const goesOn = (href) => { if (picked) store((s) => s.setItem("picked", new URL(href, location.href).pathname)); };
  if (picked) document.addEventListener("click", (e) => { const m = !e.ctrlKey && !e.metaKey && e.target.closest && e.target.closest(".side .mini, .upn__n"); if (m) goesOn(m.href); }, true);
  const played = new Set();
  const fsEl = () => document.fullscreenElement || document.webkitFullscreenElement;
  const stop = () => { if (end) end.classList.add("held"); };
  const close = () => {
    stop();
    if (end) end.remove();
    end = null;
    document.removeEventListener("keydown", esc);
  };
  const esc = (e) => { if (e.key === "Escape") close(); };
  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text) n.textContent = text;
    return n;
  };
  const svg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
  v.addEventListener("play", close);
  v.addEventListener("ended", () => {
    played.add(v.currentSrc.split("?")[0].replace(location.origin, ""));
    // the first clip in the list that hasn't played in this player yet
    const next = [...document.querySelectorAll(".side .mini")].find((m) => { const s = m.querySelector("[data-v]"); return !s || !played.has(s.dataset.v); });
    if (!next || v.loop || end) return;
    const pic = next.querySelector(".th img");
    const title = (next.querySelector("strong") || {}).textContent || "";
    const byEl = next.querySelector("small"), by = (byEl || {}).textContent || "";
    end = el("div", picked ? "upn held" : "upn");
    const again = el("button", "upn__re");
    again.type = "button";
    again.setAttribute("aria-label", "Replay");
    again.innerHTML = svg("M4 12a8 8 0 1 0 2.4-5.7M4 4v4.5h4.5");
    again.onclick = () => { v.currentTime = 0; v.play(); };
    const card = el("a", "upn__n");
    card.href = next.href;
    if (pic) { const i = el("img"); i.src = pic.src; i.alt = ""; card.append(i); }
    const words = el("span", "upn__w");
    const who = el("small", "", by);
    // the name keeps its owner's colour or gradient, as in the list it comes from
    if (byEl && byEl.getAttribute("style")) who.setAttribute("style", byEl.getAttribute("style"));
    words.append(el("em", "", "NEXT"), el("strong", "", title), who);
    card.append(words, el("i", "upn__bar"));
    const x = el("button", "upn__x");
    x.type = "button";
    x.setAttribute("aria-label", "Don't play the next clip");
    x.innerHTML = svg("M6 6l12 12M18 6 6 18");
    x.onclick = stop;
    const corner = el("div", "upn__c");
    corner.append(card, x);
    end.append(again, corner);
    // a click anywhere on the picture plays it again, not only on the button
    end.onclick = (e) => { if (e.target === end) again.click(); };
    box.append(end);
    document.addEventListener("keydown", esc);
    // the bar is CSS; it pauses with the tab, and the clip plays when it's full
    const bar = card.querySelector(".upn__bar");
    bar.style.animationDuration = `${SECS}s`;
    const go = () => {
      const src = (next.querySelector("[data-v]") || {}).dataset || {};
      if (!fsEl() || !src.v) { location.href = next.href; return; }
      // in full screen: this player takes the next clip, the address follows it
      close();
      swapped = true;
      if (pic) v.poster = pic.src;
      v.src = src.v;
      history.pushState(picked ? { picked: true } : null, "", next.href);
      if (title) document.title = `${title} - Echo`;
      v.play().catch(() => {});
      const id = src.v.replace(/^\/s\//, "").replace(/\.mp4.*$/, "");
      const seen = () => {
        if (v.currentTime < 1) return;
        v.removeEventListener("timeupdate", seen);
        try { navigator.sendBeacon ? navigator.sendBeacon(`/s/${id}/view`, "") : fetch(`/s/${id}/view`, { method: "POST", body: "", keepalive: true }); } catch {}
      };
      v.addEventListener("timeupdate", seen);
    };
    card.addEventListener("click", (e) => { if (fsEl()) { e.preventDefault(); go(); } });
    bar.addEventListener("animationend", () => { if (end && !end.classList.contains("held")) go(); });
    // the bar waits while the tab is hidden and while the pointer or the keyboard rests on the card
    let over = false;
    const vis = () => { bar.style.animationPlayState = document.hidden || over ? "paused" : "running"; };
    const rest = (on) => () => { over = on; vis(); };
    card.addEventListener("pointerenter", rest(true));
    card.addEventListener("pointerleave", rest(false));
    card.addEventListener("focus", rest(true));
    card.addEventListener("blur", rest(false));
    vis();
    document.addEventListener("visibilitychange", vis);
  });
  // out of full screen after a clip played in place: its own page, with its words and comments
  const back = () => { if (swapped && !fsEl()) location.reload(); };
  document.addEventListener("fullscreenchange", back);
  document.addEventListener("webkitfullscreenchange", back);
})();
