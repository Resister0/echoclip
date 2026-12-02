// The question that comes once before somebody writes something other people see (a comment, a public clip).
// echoAsk(title, html, buttons) -> number of the button, -1 = closed. echoWrite(call, path, body) asks for the age when
// the server wants to know it, then does it again.
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const CSS = `dialog.ask{margin:auto;width:min(460px,calc(100vw - 32px));padding:28px;border-radius:20px;border:1px solid #ffffff1f;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif}dialog.ask::backdrop{background:#000b}.ask h3{margin:0 0 8px;font-size:22px;font-weight:500;letter-spacing:-.02em;line-height:1.2}.ask p{margin:0;color:#c4c4c4}.ask a{color:#efefef}
.ask div{display:flex;flex-wrap:wrap;gap:10px;margin-top:22px}.ask button{flex:1;min-height:46px;padding:0 20px;border-radius:99px;border:1px solid #ffffff33;background:none;color:#efefef;font:inherit;font-weight:500;white-space:nowrap;cursor:pointer}.ask button:hover{background:#ffffff12}.ask button:last-child{background:#6a4cf5;border-color:#6a4cf5}.ask button:last-child:hover{background:#7c5cff}.ask :focus-visible{outline:2px solid #a996ff;outline-offset:2px}`;
  window.echoAsk = (title, text, buttons) => new Promise((done) => {
    if (!document.getElementById("ask-css")) { const s = document.createElement("style"); s.id = "ask-css"; s.textContent = CSS; document.head.append(s); }
    const d = document.createElement("dialog"); d.className = "ask";
    d.innerHTML = `<h3>${esc(title)}</h3><p>${text}</p><div>${buttons.map((b, i) => `<button type="button" data-i="${i}">${esc(b)}</button>`).join("")}</div>`;
    const end = (i) => { if (d.isConnected) d.remove(); done(i); };
    document.body.append(d);
    d.querySelectorAll("[data-i]").forEach((b) => b.onclick = () => { d.close(); end(Number(b.dataset.i)); });
    d.oncancel = () => end(-1);
    d.showModal();
  });
  window.echoWrite = async (call, path, b) => {
    const r = await call("POST", path, b);
    if (r.need !== "age") return r;
    const i = await window.echoAsk("Are you 13 or older?", 'Public clips and comments are for people of 13 and up, and the <a href="/guidelines" target="_blank">guidelines</a> count for everybody. Echo only keeps that you said yes.', ["No", "Yes, I am"]);
    if (i !== 1) return { no: i === 0 ? "Then you can watch, but not write here." : "" };
    const a = await call("POST", "/my/age");
    return a.no ? a : call("POST", path, b);
  };
})();
