// echoclip.link/customize without Echo Premium: a switch that shows frames, glow, effects and pictures of your own in the preview
// beside the form, so nobody buys them unseen. Only the preview changes: the server builds its CSS as if you had Premium
// (/profile/look with "try"), a picture stays in this browser, and the page others see is drawn without all of it as before.
(() => {
  const PICS = [["banner", "banner"], ["bg", "background"]];
  let on = false, kept = {}, pics = {};
  const clone = (x) => JSON.parse(JSON.stringify(x));

  /// the parts of a look that only show with Premium: the fields the server marks, and all of the picture frame
  function parts(theme, F) {
    const out = {};
    for (const [part, fields] of Object.entries(F)) for (const [k, f] of Object.entries(fields)) if (theme[part] && (f[2] || part === "av")) (out[part] = out[part] || {})[k] = theme[part][k];
    return out;
  }
  const used = (theme) => theme.av.frame !== "none" || theme.box.gs > 0 || theme.name.glow > 0 || theme.fx.pulse || theme.fx.shimmer || theme.fx.shift;

  /// the switch: gives back the look with its Premium parts put in or taken out. The first time on, a look without any gets a ring
  /// and some glow, so there is something to see; what was picked comes back when it's switched on again.
  function flip(theme, F) {
    const t = clone(theme), was = parts(t, F), side = on ? "on" : "off";
    on = !on;
    const next = kept[on ? "on" : "off"] || (on && !used(t) ? { av: { frame: "ring", glow: 45, turn: true }, box: { gs: 35 }, name: { glow: 35 } } : {});
    kept[side] = was;
    for (const [part, x] of Object.entries(next)) Object.assign(t[part], x);
    return t;
  }
  /// the form was drawn again from what's saved: that is the look to come back to now
  function drawn(theme) {
    kept = {};
    if (on && !used(theme) && !Object.keys(pics).length) on = false;
  }

  const html = () => `<div class="cz-pro th-try"><label class="cz-tog"><input type="checkbox" id="th-try"${on ? " checked" : ""}><i></i>Try the Echo Premium looks</label>
  <p class="cz-fine">${on ? "Pick a frame, glow or effect below. Only you see them, here in the preview. Save keeps what you picked, and it shows on your page once you have Echo Premium." : "Frames, glow, effects and your own banner and background, on your page here in the preview. Only you see them."}</p>
  ${on ? `<div class="cz-acts">${PICS.map(([k, n]) => `<label class="cz-b"><input type="file" accept="image/*" data-try="${k}" hidden>${pics[k] ? `Another ${n}` : `Try a ${n}`}</label>${pics[k] ? `<button class="cz-b ghost" type="button" data-untry="${k}" aria-label="Remove the ${n}">Remove</button>` : ""}`).join("")}<a class="cz-b primary" href="/pricing">See the plans</a></div>
  <p class="cz-fine">Pictures you try aren't uploaded or saved.</p>` : ""}</div>`;

  /// o.flip = the switch was pressed, o.again = a picture came or went
  function wire(sec, o) {
    sec.addEventListener("change", (e) => {
      const x = e.target;
      if (x.id === "th-try") o.flip();
      if (x.dataset && x.dataset.try && x.files && x.files[0]) { drop(x.dataset.try); pics[x.dataset.try] = URL.createObjectURL(x.files[0]); o.again(); }
    });
    sec.addEventListener("click", (e) => { const b = e.target.closest && e.target.closest("[data-untry]"); if (b) { drop(b.dataset.untry); o.again(); } });
  }
  function drop(k) { if (pics[k]) URL.revokeObjectURL(pics[k]); delete pics[k]; }

  /// what the preview's request says besides the look
  const ask = () => (on ? { try: { bg: !!pics.bg, banner: !!pics.banner } } : {});
  /// the pictures on the preview page itself; css = the server's part for them
  function dress(doc, css) {
    const only = document.getElementById("cz-only");
    if (only) only.hidden = !on;
    let st = doc.getElementById("cz-try"), back = doc.getElementById("cz-trybg");
    if (!st) { st = doc.createElement("style"); st.id = "cz-try"; doc.head.insertBefore(st, doc.getElementById("look-theme")); }
    st.textContent = css || "";
    if (on && pics.banner) doc.documentElement.style.setProperty("--cz-banner", `url("${pics.banner}")`);
    if (back && (!on || !pics.bg)) back.remove();
    if (!on || !pics.bg) return;
    if (!back) { back = doc.createElement("div"); back.id = "cz-trybg"; back.className = "bgclip"; back.appendChild(doc.createElement("img")); doc.body.insertBefore(back, doc.getElementById("top")); }
    if (back.firstChild.src !== pics.bg) back.firstChild.src = pics.bg;
  }

  window.czTry = { on: () => on, has: (k) => on && !!pics[k], flip, drawn, html, wire, ask, dress, used };
})();
