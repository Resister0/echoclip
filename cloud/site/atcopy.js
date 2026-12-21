// Pressing an @handle that isn't a link copies it (with the @), and the name gives a short, soft shine so the press
// shows it worked. Linked @handles still open the profile. Loaded on every page by site.js.
(() => {
  const css = document.createElement("style");
  css.textContent = `
.atc { cursor: copy; border-radius: 6px; transition: color .15s; }
.atc:hover { color: #fff; }
.atc.shine { animation: atc-shine .7s ease-out; }
@keyframes atc-shine {
  0% { text-shadow: 0 0 0 transparent; }
  35% { text-shadow: 0 0 10px rgba(255, 255, 255, .45); color: #fff; }
  100% { text-shadow: 0 0 0 transparent; }
}
@media (prefers-reduced-motion: reduce) { .atc.shine { animation: none; } }`;
  document.head.append(css);
  const HANDLE = /^@[A-Za-z0-9_.-]{1,40}$/;
  // an element whose own text is just "@name", outside links and buttons; the profile header marks its own with .atc
  const find = (el) => {
    for (let n = el, i = 0; n && n !== document.body && i < 3; n = n.parentElement, i++) {
      if (n.closest("a, button, input, textarea, [contenteditable]")) return null;
      if (n.classList.contains("atc") || HANDLE.test(n.textContent.trim())) return n;
    }
    return null;
  };
  // mark them once and as pages fill in, so the pointer shows a copy cursor before the press
  const mark = (root) => {
    for (const el of root.querySelectorAll("small, span, div, p, b")) {
      if (el.children.length || el.classList.contains("atc") || !HANDLE.test(el.textContent.trim())) continue;
      if (!el.closest("a, button, input, textarea, [contenteditable]")) { el.classList.add("atc"); el.title = "Copy"; }
    }
  };
  const ready = () => { mark(document.body); new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1) mark(n.parentElement || n); }).observe(document.body, { childList: true, subtree: true }); };
  if (document.body) ready(); else document.addEventListener("DOMContentLoaded", ready);
  document.addEventListener("click", async (e) => {
    const el = e.target instanceof Element && find(e.target);
    if (!el || getSelection().toString()) return;   // selecting text by hand still works
    const t = (el.dataset.copy || el.textContent).trim();
    try { await navigator.clipboard.writeText(t); } catch { return; }
    el.classList.remove("shine"); void el.offsetWidth; el.classList.add("shine");
  });
})();
