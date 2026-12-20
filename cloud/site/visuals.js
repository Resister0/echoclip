// The "Extra visuals" switch on the Community page. Off takes away the blurred picture behind the top, the game and name
// colours and the clips that play under the mouse. It runs before the page is drawn, so nothing flashes by; the choice
// stays in this browser.
(() => {
  const KEY = "echo-visuals", root = document.documentElement;
  let off = false;
  try { off = localStorage.getItem(KEY) === "off"; } catch { /* private window */ }
  const show = () => {
    root.classList.toggle("plain", off);
    for (const b of document.querySelectorAll(".cl-vis")) { b.hidden = false; b.setAttribute("aria-checked", String(!off)); }
  };
  show();
  document.addEventListener("DOMContentLoaded", show);
  document.addEventListener("click", (e) => {
    if (!e.target.closest || !e.target.closest(".cl-vis")) return;
    off = !off;
    try { if (off) localStorage.setItem(KEY, "off"); else localStorage.removeItem(KEY); } catch { /* it still counts for this page */ }
    show();
  });
})();
