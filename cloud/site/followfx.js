// The moment of a button whose word changes when it's pressed - Follow, Like, Copy link, the like under a comment: the
// width slides from the old word to the new one and the word comes up from 3 px below, as in Echo (community_clip.slint, Pill).
// The press itself (it gives and springs back) is in ask.js. A follower count next to it rolls one up or down.
// The change shows at once and goes back if the server says no. Nothing moves with reduced motion.
(() => {
  const css = document.createElement("style");
  css.textContent = `
.fofx { white-space: nowrap; min-width: 0; overflow: hidden; box-sizing: border-box; }
.fofx .fofx-t { display: inline-flex; align-items: center; gap: 8px; }
/* following: the filled dot is a lot of colour, so the word and the dot sit a little back (21 Dec 2026: brighter than the samples) */
.fofx[aria-pressed="true"] .fofx-t { opacity: .8; }
.fofx-roll { display: inline-block; }
.fofx-roll.up { animation: fofx-up .26s ease-out; }
.fofx-roll.down { animation: fofx-down .26s ease-out; }
@keyframes fofx-up { from { opacity: 0; transform: translateY(.5em); } to { opacity: 1; transform: none; } }
@keyframes fofx-down { from { opacity: 0; transform: translateY(-.5em); } to { opacity: 1; transform: none; } }
@media (prefers-reduced-motion: reduce) {
  .fofx-roll.up, .fofx-roll.down { animation: none; }
}`;
  document.head.append(css);
  // a person with a plus to follow, a tick once following (the shared icons "follow" and "check")
  const svg = (d) => `<svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${d}"/></svg>`;
  // following: a filled dot with a bold tick cut out of it, so the button's own colour shows through the tick on every
  // theme (21 Dec 2026; the same on profiles and clip pages)
  const FOLLOWING = '<svg viewBox="0 0 24 24" width="19" height="19" aria-hidden="true"><mask id="fofx-cut"><circle cx="12" cy="12" r="10.5" fill="#fff"/><path d="M5 12.5l4.5 4.5L19 7.5" transform="translate(12 12) scale(.8) translate(-12 -12.4)" fill="#000" stroke="#000" stroke-width="2.6" stroke-linejoin="round"/></mask><circle cx="12" cy="12" r="10.5" fill="currentColor" stroke="none" mask="url(#fofx-cut)"/></svg>';
  const ICON = { off: svg("M10 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M3.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6 M19 8v6 M16 11h6"), on: FOLLOWING };
  const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches || document.documentElement.dataset.motion === "off";

  /// change() writes the button's new word; the button's width and the word (`word`, found after the change) move there.
  /// The width is measured in the layout, which the press's scale doesn't change; what stands next to it moves along.
  window.echoWordFx = (b, word, change) => {
    const from = b.offsetWidth, old = (b.querySelector(word) || b).textContent;
    change();
    if (window.echoSayNow) window.echoSayNow(b);   // in the visitor's language before it's measured
    const w = b.querySelector(word) || b;
    if (!b.animate || !from || w.textContent === old || still()) return;
    b.classList.add("fofx");
    const to = b.offsetWidth;
    if (Math.abs(to - from) >= 1) b.animate({ width: [from + "px", to + "px"] }, { duration: 280, easing: "cubic-bezier(0, 0, .58, 1)" });
    if (w !== b) w.animate({ opacity: [0.2, 1], translate: ["0 3px", "0 0"] }, { duration: 220, easing: "ease-out" });
  };

  /// Writes the Follow button for `on` (following or not); `moved` = it was just pressed, so the moment plays once.
  window.echoFollowFx = (b, on, moved) => {
    const draw = () => {
      b.classList.add("fofx");
      b.setAttribute("aria-pressed", String(on));
      b.innerHTML = `<span class="fofx-t">${on ? ICON.on : ICON.off}${on ? "Following" : "Follow"}</span>`;
    };
    if (moved) window.echoWordFx(b, ".fofx-t", draw); else draw();
  };
  /// A number that just went up or down by one: the new one comes in from that side.
  window.echoRollFx = (el, n, up) => {
    el.classList.add("fofx-roll");
    el.textContent = n;
    el.classList.remove("up", "down");
    void el.offsetWidth;
    el.classList.add(up ? "up" : "down");
  };
})();
