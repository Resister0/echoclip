// The Follow button's moment, on a clip's page (clip.js) and a profile (profile.js): the button gives a short press, its
// colour changes, the new word comes in, and a follower count next to it rolls one up or down.
// The change shows at once and goes back if the server says no. Nothing moves with reduced motion.
(() => {
  const css = document.createElement("style");
  css.textContent = `
.fofx { white-space: nowrap; min-width: 0; overflow: hidden; transition: background-color .2s, color .2s, box-shadow .2s, border-color .2s, width .28s cubic-bezier(.2, .8, .2, 1); }
.fofx.pop { animation: fofx-pop .34s cubic-bezier(.2, .9, .3, 1.25); }
@keyframes fofx-pop { 0% { transform: scale(.94); } 55% { transform: scale(1.035); } 100% { transform: none; } }
.fofx .fofx-t { display: inline-flex; align-items: center; gap: 8px; }
/* following: the filled dot is a lot of colour, so the word and the dot sit a little back (21 Dec 2026: brighter than the samples) */
.fofx[aria-pressed="true"] .fofx-t { opacity: .8; }
.fofx.pop .fofx-t { animation: fofx-in .22s ease-out; }
@keyframes fofx-in { from { opacity: 0; transform: translateY(3px); } to { opacity: 1; transform: none; } }
.fofx-roll { display: inline-block; }
.fofx-roll.up { animation: fofx-up .26s ease-out; }
.fofx-roll.down { animation: fofx-down .26s ease-out; }
@keyframes fofx-up { from { opacity: 0; transform: translateY(.5em); } to { opacity: 1; transform: none; } }
@keyframes fofx-down { from { opacity: 0; transform: translateY(-.5em); } to { opacity: 1; transform: none; } }
@media (prefers-reduced-motion: reduce) {
  .fofx.pop, .fofx.pop .fofx-t, .fofx-roll.up, .fofx-roll.down { animation: none; }
}`;
  document.head.append(css);
  // a person with a plus to follow, a tick once following (the shared icons "follow" and "check")
  const svg = (d) => `<svg viewBox="0 0 24 24" width="19" height="19" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${d}"/></svg>`;
  // following: a filled dot with a bold tick cut out of it, so the button's own colour shows through the tick on every
  // theme (21 Dec 2026; the same on profiles and clip pages)
  const FOLLOWING = '<svg viewBox="0 0 24 24" width="19" height="19" aria-hidden="true"><mask id="fofx-cut"><circle cx="12" cy="12" r="10.5" fill="#fff"/><path d="M5 12.5l4.5 4.5L19 7.5" transform="translate(12 12) scale(.8) translate(-12 -12.4)" fill="#000" stroke="#000" stroke-width="2.6" stroke-linejoin="round"/></mask><circle cx="12" cy="12" r="10.5" fill="currentColor" stroke="none" mask="url(#fofx-cut)"/></svg>';
  const ICON = { off: svg("M10 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M3.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6 M19 8v6 M16 11h6"), on: FOLLOWING };
  const again = (el, cls) => { el.classList.remove(cls); void el.offsetWidth; el.classList.add(cls); };

  /// Writes the button for `on` (following or not); `moved` = it was just pressed, so the moment plays once.
  window.echoFollowFx = (b, on, moved) => {
    b.classList.add("fofx");
    b.setAttribute("aria-pressed", String(on));
    // the width slides from the old word to the new one, so what stands next to the button moves along instead of jumping
    // (offsetWidth: the layout's width, which the press's scale doesn't change)
    const from = b.offsetWidth;
    clearTimeout(b.fofxT);
    b.style.transition = "none";
    b.style.width = "";
    b.innerHTML = `<span class="fofx-t">${on ? ICON.on : ICON.off}${on ? "Following" : "Follow"}</span>`;
    const to = b.offsetWidth;
    const slide = moved && from && Math.abs(to - from) >= 1 && !matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (slide) { b.style.boxSizing = "border-box"; b.style.width = from + "px"; }
    void b.offsetWidth;
    b.style.transition = "";
    if (!moved) return;
    again(b, "pop");
    if (!slide) return;
    b.style.width = to + "px";
    b.fofxT = setTimeout(() => { b.style.transition = "none"; b.style.width = ""; void b.offsetWidth; b.style.transition = ""; }, 320);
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
