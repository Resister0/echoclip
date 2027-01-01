// The front page's trailer: a press on "Watch the trailer" plays it in the place of the screenshot, in Echo's own player and with sound.
// The video, the player (player.js) and its look (/player.css) are fetched then, not before. At the end or with Esc the screenshot is back.
// Without this script the button opens the video file.
(() => {
  const go = document.querySelector(".tr-play"), stage = go && go.closest(".hero__stage");
  if (!stage || !document.createElement("video").canPlayType("video/mp4")) return;
  let box = null, v = null;
  const small = () => matchMedia("(max-width: 899px)").matches;

  const stop = (focus) => {
    if (!stage.classList.contains("is-on")) return;
    if (document.fullscreenElement === box) document.exitFullscreen().catch(() => { });
    v.pause();
    box.hidden = true;
    stage.classList.remove("is-on");
    if (focus) go.focus({ preventScroll: true });
  };

  // the player's few words in the page's language: the table the clips' pages use
  const say = () => {
    const code = (location.pathname.match(/^\/([a-z]{2})(\/|$)/) || [])[1];
    if (!code || window.echoSay) return;
    window.echoSay = (t) => {
      for (const el of box.querySelectorAll("[aria-label]")) { const x = t[el.getAttribute("aria-label")]; if (x) el.setAttribute("aria-label", x); }
      for (const el of box.querySelectorAll(".epsp span, .epsm p, .eplist em, .epother span")) { const x = t[el.textContent]; if (x) el.textContent = x; }
      delete window.echoSay;
    };
    const s = document.createElement("script");
    s.src = `/i18n/live/${code}.js`;
    document.head.append(s);
  };

  const build = () => {
    const look = document.createElement("link");
    look.rel = "stylesheet"; look.href = "/player.css";
    document.head.append(look);
    box = document.createElement("div");
    box.className = "player";
    box.dataset.guest = "";
    v = document.createElement("video");
    v.playsInline = true;
    v.tabIndex = -1;
    v.setAttribute("aria-label", go.textContent.trim());
    v.src = small() ? go.dataset.small : go.href;
    v.addEventListener("ended", () => stop(true));
    box.append(v);
    stage.append(box);
    const s = document.createElement("script");
    s.src = "/player.js";
    s.onload = say;
    s.onerror = () => { v.controls = true; }; // the browser's own
    look.onload = look.onerror = () => document.head.append(s);
  };

  go.addEventListener("click", (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey || e.button) return; // a new tab, as for any link
    e.preventDefault();
    if (box) { v.currentTime = 0; box.hidden = false; } else build();
    stage.classList.add("is-on");
    // all of it on the screen, under the header; what's already whole stays where it is
    const at = stage.getBoundingClientRect(), top = (document.querySelector("header")?.offsetHeight || 0) + 12, over = at.bottom + 12 - innerHeight;
    const by = at.top < top ? at.top - top : Math.min(Math.max(0, over), at.top - top);
    if (by) scrollBy({ top: by, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth" });
    v.focus({ preventScroll: true });
    v.play().catch(() => { }); // refused = the big button is there
  });
  addEventListener("keydown", (e) => { if (e.key === "Escape" && !document.fullscreenElement) stop(true); });
})();
