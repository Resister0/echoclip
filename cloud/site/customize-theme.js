// The look of a profile page, part by part, for echoclip.link/customize: a starter look to begin from, then one fold-out
// section per part of the page (background, column, header, picture frame, name, badges, boxes, buttons, effects). The
// fields and their limits come from the server (/profile/me: theme_fields), so this page can't offer something the server
// would drop. Every change goes to the preview at once; Save on the page keeps it. Glow, frames and effects are Echo Premium.
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const PARTS = [
    ["page", "Page background", "Behind everything on your page"],
    ["col", "Page column", "One panel behind everything: header, clips and boxes"],
    ["head", "Header", "The wide strip above your name"],
    ["av", "Picture frame", "Around your profile picture"],
    ["name", "Name", "Shown the same on your clips and in comments"],
    ["badges", "Badges", "The small icons next to your name"],
    ["box", "Box colours", "Every box on your page, together or one by one"],
    ["btn", "Buttons", "Follow, Watch and the rest"],
    ["fx", "Effects", "Off for visitors who ask their system for less motion"],
  ];
  const LABEL = {
    page: { bg: "Colour behind everything", dim: "How dark the picture is", blur: "Blur the picture", full: "Picture behind the whole page, still while you scroll" },
    col: { width: "Width", panel: "Panel colour", alpha: "Panel strength", glass: "Glass blur" },
    head: { height: "Height", c1: "Left colour", c2: "Right colour", panel: "Panel colour", alpha: "Panel strength" },
    av: { frame: "Frame", c1: "Colour", c2: "Second colour", glow: "Glow", turn: "Turns slowly" },
    name: { ink: "Colour", style: "Style", g1: "Gradient, first", g2: "Gradient, second", g3: "Gradient, third", angle: "Gradient angle", glow: "Glow", weight: "Weight" },
    badges: { chip: "Dark backing behind them" },
    box: { panel: "Panel colour", alpha: "Panel strength", border: "Border colour", bw: "Border width", glow: "Glow colour", gs: "Glow strength", corner: "Corners", title: "Title colour", text: "Text colour" },
    btn: { bg: "Colour", ink: "Text colour", corner: "Corners" },
    fx: { pulse: "Boxes glow in and out", shimmer: "Light passes over the boxes", shift: "Colours drift slowly", speed: "Speed" },
  };
  const CHOICE = { narrow: "Narrow", normal: "Normal", wide: "Wide", short: "Short", tall: "Tall", none: "None", ring: "Ring", square: "Square", glow: "Glow", double: "Double", dashed: "Dashed", frost: "Frost",
    plain: "One colour", grad: "Gradient", 500: "Regular", 600: "Semi-bold", 700: "Bold", s: "Small", m: "Medium", l: "Large", round: "Round", slow: "Slow", fast: "Fast" };
  const BOXNAME = { numbers: "Numbers", moments: "Best moments", setup: "Setup", note: "Text box", favgame: "Favourite game", toplike: "Most liked clip" };
  // what an empty colour means, said on its swatch
  const AUTO = { name: { ink: "White" }, box: { panel: "Dark", border: "Faint", title: "Grey", text: "Light" }, btn: { ink: "Auto" }, page: { bg: "Black" }, col: { panel: "Auto" } };
  const UNIT = { dim: "%", blur: " px", alpha: "%", glass: " px", glow: "%", gs: "%", bw: " px", angle: "°" };
  // only shown when they make sense
  const SHOW = {
    "name.ink": (t) => t.name.style === "plain", "name.g1": (t) => t.name.style === "grad", "name.g2": (t) => t.name.style === "grad",
    "name.g3": (t) => t.name.style === "grad", "name.angle": (t) => t.name.style === "grad",
    // a frame only shows with Premium, so its colours only show then too
    "av.c1": (t) => pro && t.av.frame !== "none", "av.c2": (t) => pro && t.av.frame !== "none", "av.glow": (t) => pro && t.av.frame !== "none", "av.turn": (t) => pro && t.av.frame !== "none",
    "col.panel": (t) => t.col.alpha > 0, "col.glass": (t) => t.col.alpha > 0 && has.bg,
    // these only do something with (or without) a picture of my own there; HINT says so in their place
    "page.dim": () => has.bg, "page.blur": () => has.bg, "page.full": () => has.bg,
    // one switch with `full` since 1 Jan 2027: both mean the same, and both are saved
    "page.fixed": () => false,
    "head.c1": () => !has.banner, "head.c2": () => !has.banner, "head.alpha": (t) => has.bg || !!t.head.panel,
    "fx.speed": (t) => t.fx.pulse || t.fx.shimmer || t.fx.shift,
    "box.glow": (t) => pro && t.box.gs > 0,
  };

  const HINT = {
    page: () => (has.bg || !pro ? "" : "With a background picture you can also darken it, blur it and put it behind the whole page. Add one under Pictures and loops."),
    head: () => (has.banner ? "Your banner picture covers the header's two colours." : ""),
  };

  let F = {}, theme = null, paid = false, pro = false, has = { bg: false, banner: false }, onChange = () => {}, open = new Set(), openBox = new Set(), boxpics = {};
  const GLASS = "#0a0a0a", THIN = 35;   // the panels' colour and strength while they are see-through
  const clone = (x) => JSON.parse(JSON.stringify(x));

  // step back and forward through the Look's changes: a snapshot once a change has settled (a slider drag is one step),
  // up to 100 of them. Discard or Save starts the list again.
  let hist = [], at = 0, histT = 0, saved = null, root0 = null;
  function remember() {
    clearTimeout(histT);
    histT = setTimeout(keep, 400);
  }
  function keep() {
    clearTimeout(histT); histT = 0;
    if (JSON.stringify(theme) === JSON.stringify(hist[at])) return;
    hist = hist.slice(0, at + 1);
    hist.push(clone(theme));
    if (hist.length > 100) hist.shift();
    at = hist.length - 1;
    tell();
  }
  function step(d) {
    if (histT) keep();
    const to = at + d;
    if (to < 0 || to >= hist.length || !root0) return;
    at = to;
    theme = clone(hist[at]);
    PARTS.forEach(([part]) => redrawPart(root0, part));
    saved();
    tell();
  }
  function tell() {
    const b = document.getElementById("cz-back"), f = document.getElementById("cz-fwd");
    if (b) b.disabled = at <= 0;
    if (f) f.disabled = at >= hist.length - 1;
  }
  // the colour code typed or pasted: #rgb or #rrggbb, with or without the #
  const hexOf = (t) => { const m = /^#?([0-9a-f]{6}|[0-9a-f]{3})$/i.exec(String(t).trim()); if (!m) return ""; const h = m[1].toLowerCase(); return "#" + (h.length === 3 ? [...h].map((c) => c + c).join("") : h); };

  /// how far a slider is, for the filled part of its line (.rng in sub.css)
  const far = (v, min, max) => (max > min ? Math.min(1, Math.max(0, (v - min) / (max - min))) : 0).toFixed(3);
  function control(part, key, f, value, own) {
    const [kind, arg, prem] = f, locked = prem && !pro, frameLock = part === "av" && key === "frame" && !pro, id = `th-${part}-${key}`, label = (LABEL[part === "own" ? "box" : part] || {})[key] || key;
    const lock = locked || frameLock ? `<em class="th-lock">Premium</em>` : "";
    if (kind === "c") {
      const auto = (AUTO[part === "own" ? "box" : part] || {})[key] || (own ? "Same" : "Page colour");
      return `<div class="th-row"><span>${esc(label)}${lock}</span><span class="th-col"><label class="th-sw${value ? "" : " auto"}" style="--c:${esc(value || "transparent")}"><input type="color" id="${id}" data-k="${key}" value="${esc(value || "#7c5cff")}" aria-label="${esc(label)}"${locked ? " disabled" : ""}></label><input type="text" class="th-hex" data-hex="${key}" value="${esc(value)}" placeholder="${esc(auto)}" maxlength="7" spellcheck="false" autocomplete="off" aria-label="${esc(label)}, colour code"${locked ? " disabled" : ""}>${value ? `<button type="button" class="th-x" data-auto="${key}" aria-label="${esc(label)}: back to ${esc(auto)}">${own ? "Same as the rest" : "Auto"}</button>` : ""}</span></div>`;
    }
    if (kind === "n") return `<div class="th-row"><label for="${id}">${esc(label)}${lock}</label><span class="th-num"><input class="rng" type="range" style="--v:${far(value, arg[0], arg[1])}" id="${id}" data-k="${key}" min="${arg[0]}" max="${arg[1]}" value="${value}"${locked ? " disabled" : ""}><output>${value}${UNIT[key] || ""}</output></span></div>`;
    if (kind === "p") return `<div class="th-row"><span>${esc(label)}${lock}</span><span class="th-seg" role="radiogroup" aria-label="${esc(label)}">${arg.map((v) => {
      const plock = part === "av" && key === "frame" && v !== "none" && !pro;
      // without Premium the frame reads as None, whatever was kept
      const on = frameLock ? v === "none" : String(value) === v;
      return `<label><input type="radio" name="${id}" data-k="${key}" value="${v}"${on ? " checked" : ""}${locked || plock ? " disabled" : ""}><span>${CHOICE[v] || v}</span></label>`;
    }).join("")}</span></div>`;
    return `<div class="th-row"><label class="cz-tog"><input type="checkbox" id="${id}" data-k="${key}"${value ? " checked" : ""}${locked ? " disabled" : ""}><i></i>${esc(label)}${lock}</label></div>`;
  }

  function partHtml(part) {
    const fields = F[part], hint = HINT[part] ? HINT[part]() : "";
    return Object.entries(fields).filter(([k]) => !SHOW[`${part}.${k}`] || SHOW[`${part}.${k}`](theme)).map(([k, f]) => control(part, k, f, theme[part][k])).join("") + (hint ? `<p class="cz-fine">${hint}</p>` : "");
  }
  // one click for the see-through look: the background goes behind the whole page and shows through the boxes. A second click
  // makes them solid again, also after a save, when there is no step back any more
  // (a starter look's 80 to 90 % is no see-through look yet)
  const thin = () => theme.box.alpha <= 50;
  const glassRow = () => !has.bg ? "" : `<div class="th-row"><span>See-through boxes<small class="th-help">${thin() ? "Your background shows through the boxes" : "Your background shows through every box and the header. Takes the place of their own panel colours"}</small></span><span class="th-col"><button type="button" class="cz-b small" data-glass>${thin() ? "Make solid" : "Use"}</button></span></div>`;
  function glass() {
    if (thin()) {
      const { box, head } = forAi.none || { box: { alpha: 100 }, head: { alpha: 95 } };
      theme.box.alpha = box.alpha;
      // a header somebody set by hand keeps its strength
      if (theme.head.panel === GLASS || theme.head.alpha === THIN) theme.head.alpha = head.alpha;
      for (const part of ["box", "head"]) if (theme[part].panel === GLASS) theme[part].panel = "";
      return;
    }
    for (const part of ["box", "head"]) Object.assign(theme[part], { panel: GLASS, alpha: THIN });
    Object.assign(theme.page, { full: true, fixed: true, dim: Math.min(theme.page.dim, 30) });
    for (const k of Object.keys(theme.boxes)) { delete theme.boxes[k].panel; delete theme.boxes[k].alpha; }
  }
  function ownHtml(k) {
    const own = theme.boxes[k] || {};
    return `<details class="th-own" data-box="${k}"${openBox.has(k) ? " open" : ""}><summary class="th-ownh"><b>${BOXNAME[k]}</b><small>${Object.keys(own).length ? "Own look" : "Same as the rest"}</small></summary>${Object.keys(own).length ? `<div class="th-row"><span></span><button type="button" class="th-x" data-same="${k}">Back to the same as the rest</button></div>` : ""}
      ${["panel", "border", "glow", "title", "text"].map((key) => control("own", key, F.box[key], own[key] || "", true)).join("")}
      ${control("own", "gs", F.box.gs, own.gs ?? theme.box.gs, true)}${picRow(k)}</details>`;
  }
  // a picture behind the box (Premium); customize.js uploads it like the other pictures
  function picRow(k) {
    const pic = boxpics[k];
    if (!paid) return "";
    return `<div class="th-row"><span>Picture</span><span class="th-col">${pic ? `<img class="th-bp" src="${esc(pic)}" alt="">` : ""}<label class="cz-b small"><input type="file" accept="image/*" data-up="bp-${k}" hidden>${pic ? "Change" : "Upload"}</label>${pic ? `<button type="button" class="th-x" data-rm="bp-${k}" aria-label="Remove the ${BOXNAME[k]} picture">Remove</button>` : ""}</span></div>`;
  }

  /// what can be picked now: everything with Echo Premium, or while its looks are tried in the preview
  let mine = null;
  function allowed(look) {
    mine = look || mine;
    pro = paid || window.czTry.on();
    has = { bg: paid ? !!mine.bg : window.czTry.has("bg"), banner: paid ? !!mine.banner : window.czTry.has("banner") };
  }
  /// the switch, or a picture to try came or went: the box and every part are drawn again
  function tried(root) {
    allowed();
    const box = root.querySelector(".th-try");
    if (box) { box.outerHTML = window.czTry.html(); const s = root.querySelector("#th-try"); if (s) s.focus({ preventScroll: true }); }
    PARTS.forEach(([part]) => redrawPart(root, part));
    onChange();
  }

  /// "behind the whole page" was two switches once, and a saved page can have only one of them on
  const whole = () => { theme.page.full = theme.page.fixed = theme.page.full || theme.page.fixed; };

  /// the whole Look section
  function html(look, isPro) {
    F = look.theme_fields; theme = clone(look.theme); whole(); paid = isPro; boxpics = look.boxpics || {};
    window.czTry.drawn(theme);
    allowed(look);
    clearTimeout(histT); histT = 0; hist = [clone(theme)]; at = 0; setTimeout(tell);
    const presets = look.presets || {};
    const tile = (k, p) => { const t = p.theme, a = t.name.g1 || t.av.c1 || t.btn.bg || "#7c5cff", b = t.name.g2 || t.head.c2 || a;
      return `<button type="button" class="th-pre" data-pre="${k}"><span class="th-mini" style="--bg:${t.page.bg || "#0a0a0a"};--a:${a};--b:${b};--box:${t.box.panel || "#131316"};--bd:${t.box.border || "#ffffff1c"};--btn:${t.btn.bg || a}"><i></i><i></i><i></i></span><b>${esc(p.name)}</b></button>`; };
    return `<section class="cz-sec" id="th"><h2>Look</h2><p class="cz-fine">Start from a look, then change any part.<span class="cz-side"> Your page on the right follows every change.</span> Save keeps it.</p>${paid ? "" : window.czTry.html()}
  <div class="th-pres">${Object.entries(presets).map(([k, p]) => tile(k, p)).join("")}<button type="button" class="th-pre" data-pre="random" title="A new look each time you press it"><span class="th-mini rnd"><i></i><i></i><i></i><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z M9 9h.1 M15 15h.1 M15 9h.1 M9 15h.1"/></svg></span><b>Random</b></button>${window.czAi && look.theme_none ? `<button type="button" class="th-pre" data-pre="ai" title="Let an AI chat design your page"><span class="th-mini ai"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 5h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-7l-4.5 3.5V17H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z"/></svg></span><b>Ask an AI</b></button>` : ""}${look.bg || look.bgstill ? `<button type="button" class="th-pre" data-pre="from-bg"><span class="th-mini pic" style="background-image:url('${esc(look.bgstill || look.bg)}')"><i></i><i></i><i></i></span><b>My background</b></button>` : ""}</div>
  <div class="th-parts">${PARTS.map(([k, n, help]) => `<details class="th-part" data-part="${k}"${open.has(k) ? " open" : ""}><summary><span><b>${n}</b><small>${help}</small></span></summary><div class="th-body" data-body="${k}">${k === "box" ? glassRow() + partHtml(k) + `<h3 class="th-sub">Each box on its own</h3>` + Object.keys(BOXNAME).map(ownHtml).join("") : partHtml(k)}</div></details>`).join("")}</div>
  ${paid ? "" : `<p class="cz-fine">Every colour is free. Glow, picture frames and effects come with <a href="/pricing">Echo Premium</a>.</p>`}</section>`;
  }

  function redrawPart(root, part) {
    const body = root.querySelector(`[data-body="${part}"]`);
    if (!body) return;
    body.innerHTML = part === "box" ? glassRow() + partHtml("box") + `<h3 class="th-sub">Each box on its own</h3>` + Object.keys(BOXNAME).map(ownHtml).join("") : partHtml(part);
  }

  function set(root, el, v) {
    const own = el.closest("[data-box]"), part = el.closest("[data-part]").dataset.part, k = el.dataset.k || el.dataset.auto;
    if (own) {
      const b = own.dataset.box, o = theme.boxes[b] || (theme.boxes[b] = {});
      if (v === "") delete o[k]; else o[k] = v;
      if (!Object.keys(o).length) delete theme.boxes[b];
    } else theme[part][k] = v;
    if (part === "page" && k === "full") theme.page.fixed = v;
    return part;
  }

  const own = (el) => !!el.closest("[data-box]");
  let keys = false;
  function wire(root, changed) {
    saved = changed; root0 = root;
    onChange = () => { changed(); remember(); };
    const back = document.getElementById("cz-back"), fwd = document.getElementById("cz-fwd");
    if (back) back.onclick = () => step(-1);
    if (fwd) fwd.onclick = () => step(1);
    tell();
    // Ctrl+Z / Ctrl+Shift+Z (or Ctrl+Y), except while typing in a text field, where they undo the typing
    if (!keys) {
      keys = true;
      addEventListener("keydown", (e) => {
        if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
        const k = e.key.toLowerCase(), t = e.target;
        if (k !== "z" && k !== "y") return;
        if (t.closest && (t.closest("textarea") || (t.tagName === "INPUT" && /^(text|search|url|email|)$/.test(t.type)))) return;
        e.preventDefault();
        step(k === "y" || e.shiftKey ? 1 : -1);
      });
    }
    const sec = root.querySelector("#th");
    if (!sec) return;
    if (!paid) window.czTry.wire(sec, { flip: () => { theme = window.czTry.flip(theme, F); tried(root); }, again: () => tried(root) });
    // which parts are open survives a redraw
    sec.addEventListener("toggle", (e) => {
      const d = e.target;
      if (d.dataset && d.dataset.box) d.open ? openBox.add(d.dataset.box) : openBox.delete(d.dataset.box);
      else if (d.dataset && d.dataset.part) d.open ? open.add(d.dataset.part) : open.delete(d.dataset.part);
    }, true);
    sec.addEventListener("input", (e) => {
      const el = e.target;
      if (el.dataset.hex !== undefined) {
        const h = hexOf(el.value), c = el.parentNode.querySelector('input[type="color"]');
        if (h && c) { c.value = h; c.dispatchEvent(new Event("input", { bubbles: true })); }
        return;
      }
      if (!el.dataset.k) return;
      const kind = el.type === "range" ? "n" : el.type === "color" ? "c" : el.type === "checkbox" ? "b" : "p";
      const v = kind === "n" ? Number(el.value) : kind === "b" ? el.checked : el.value;
      const part = set(root, el, v);
      if (kind === "n") { el.style.setProperty("--v", far(v, el.min, el.max)); el.nextElementSibling.textContent = `${v}${UNIT[el.dataset.k] || ""}`; }
      if (kind === "c") { const sw = el.closest(".th-sw"), hx = sw.parentNode.querySelector(".th-hex"); sw.style.setProperty("--c", v); sw.classList.remove("auto"); if (hx && hx !== document.activeElement) hx.value = v; }
      // a choice can show or hide other rows; a colour gets its Auto button and a strength that leaves or reaches 0 shows or
      // hides its rows - those two only once the picker closes or the slider is let go, so the drag isn't cut off
      if (kind === "p" || kind === "b") redrawPart(root, part);
      if (kind === "n" && (el.dataset.k === "alpha" || el.dataset.k === "gs") && (v === 0 || Number(el.dataset.was || 0) === 0 || (part === "box" && !own(el)))) el.dataset.redraw = "1";
      el.dataset.was = String(v);
      onChange();
    });
    // the whole code is picked when the field is clicked, ready to copy or paste over
    sec.addEventListener("focusin", (e) => { if (e.target.dataset && e.target.dataset.hex !== undefined) setTimeout(() => e.target.select()); });
    sec.addEventListener("change", (e) => { if (e.target.type === "color" || e.target.dataset.redraw || e.target.dataset.hex !== undefined) { const part = e.target.closest("[data-part]").dataset.part; redrawPart(root, part); } });
    sec.addEventListener("click", (e) => {
      const a = e.target.closest("[data-auto]"), same = e.target.closest("[data-same]"), pre = e.target.closest("[data-pre]");
      if (e.target.closest("[data-glass]")) {
        glass();
        redrawPart(root, "box"); redrawPart(root, "head"); redrawPart(root, "page"); onChange();
      }
      if (a) { const part = set(root, a, ""); redrawPart(root, part); onChange(); }
      if (same) { delete theme.boxes[same.dataset.same]; redrawPart(root, "box"); onChange(); }
      if (pre) { pre.dataset.pre === "from-bg" ? fromBackground(root, pre) : pre.dataset.pre === "random" ? useRandom(root, pre) : pre.dataset.pre === "ai" ? askAi(root) : usePreset(root, pre.dataset.pre); }
    });
  }

  let presets = {}, forAi = { boxes: [], none: null };
  // a starter look brings colours. What isn't one stays as it was: sizes, and how the background picture lies there
  const STAYS = { page: ["dim", "blur", "full", "fixed"], head: ["height"], col: ["width"], badges: ["chip"], btn: ["corner"] };
  function usePreset(root, k) {
    const p = presets[k];
    if (!p) return;
    const t = clone(p.theme);
    for (const [part, keys] of Object.entries(STAYS)) for (const key of keys) t[part][key] = theme[part][key];
    theme = t;
    PARTS.forEach(([part]) => redrawPart(root, part));
    onChange();
  }

  // A colour picked on top of the page (1 or 2, "" = no second one) also goes to the places a starter look gave a colour of their
  // own: the last pick wins. Before, a second colour changed nothing then, and nothing said why. It's written there, not only
  // taken out: the card of a share link goes by the look's colours too (theme.js pageColours)
  function pageColour(root, n, colour) {
    const places = n === 2 ? [["head", "c2"], ["av", "c2"], ["name", "g2"]] : [["head", "c1"], ["av", "c1"], ["name", "g1"]];
    const own = theme ? places.filter(([part, k]) => theme[part][k] && theme[part][k] !== colour) : [];
    if (!own.length) return;
    for (const [part, k] of own) { theme[part][k] = colour; redrawPart(root, part); }
    onChange();
  }

  // the window with the prompt for an AI chat (customize-ai.js); the look in its answer comes in like a starter look
  function askAi(root) {
    window.czAi.open({ fields: F, boxes: forAi.boxes, none: forAi.none, pro, now: theme, banner: has.banner }, (t) => {
      theme = t;
      PARTS.forEach(([part]) => redrawPart(root, part));
      onChange();
    });
  }

  // a new look on every press: one colour, a second that goes with it (next to it, opposite or a third round the
  // wheel), and the page, boxes, header, name and buttons made from those two. Glow and frames only with Premium.
  function useRandom(root, btn) {
    const rnd = (a, b) => a + Math.random() * (b - a), pick = (l) => l[Math.floor(Math.random() * l.length)];
    const hex = (h, s, l) => {
      s /= 100; l /= 100;
      const f = (n) => { const k = (n + h / 30) % 12, c = l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1)); return Math.round(c * 255).toString(16).padStart(2, "0"); };
      return `#${f(0)}${f(8)}${f(4)}`;
    };
    const h = rnd(0, 360), h2 = (h + pick([rnd(28, 60), rnd(150, 210), 120, 240])) % 360, sat = rnd(65, 95);
    const a = hex(h, sat, rnd(55, 66)), b = hex(h2, sat, rnd(55, 68));
    const t = clone(theme);
    Object.assign(t.page, { bg: hex(h, rnd(25, 45), rnd(3.5, 7)) });
    Object.assign(t.col, { panel: "", alpha: 0, glass: 0 });
    Object.assign(t.head, { c1: a, c2: b });
    Object.assign(t.box, { panel: hex(h, rnd(20, 35), rnd(7, 11)), alpha: Math.round(rnd(80, 100)), border: hex(pick([h, h2]), rnd(45, 70), rnd(28, 40)), bw: pick([1, 1, 2]),
      corner: pick(["s", "m", "l", "l"]), title: hex(h2, 85, rnd(68, 76)), text: "", glow: pro ? pick([a, b]) : "", gs: pro ? pick([0, Math.round(rnd(20, 50))]) : 0 });
    t.boxes = {};
    Object.assign(t.name, Math.random() < 0.6 ? { style: "grad", g1: a, g2: b, g3: "", ink: "" } : { style: "plain", ink: hex(h, sat, 72), g1: "", g2: "" });
    Object.assign(t.btn, { bg: pick([a, b]), ink: "", corner: pick(["s", "m", "l", "round"]) });
    if (pro) Object.assign(t.av, { frame: pick(["ring", "ring", "double", "glow", "square", "dashed"]), c1: a, c2: b });
    theme = t;
    const mini = btn.querySelector(".th-mini");
    mini.style.cssText = `--bg:${t.page.bg};--a:${a};--b:${b};--box:${t.box.panel};--bd:${t.box.border};--btn:${t.btn.bg}`;
    mini.classList.add("on");
    PARTS.forEach(([part]) => redrawPart(root, part));
    onChange();
  }

  // colours picked out of my own background: the darkest becomes the page, the strongest the name, frame and borders
  async function fromBackground(root, btn) {
    const src = (btn.querySelector(".th-mini").style.backgroundImage.match(/url\("?(.+?)"?\)/) || [])[1];
    if (!src) return;
    try {
      const img = new Image();
      img.src = src;
      await img.decode();
      const cv = document.createElement("canvas"); cv.width = 48; cv.height = 27;
      const g = cv.getContext("2d"); g.drawImage(img, 0, 0, 48, 27);
      const px = g.getImageData(0, 0, 48, 27).data, all = [];
      for (let i = 0; i < px.length; i += 4) {
        const [r, gg, b] = [px[i], px[i + 1], px[i + 2]], mx = Math.max(r, gg, b), mn = Math.min(r, gg, b);
        all.push({ r, g: gg, b, sat: mx ? (mx - mn) / mx : 0, lum: (r * 2 + gg * 3 + b) / 6 });
      }
      const hex = (c, k = 1) => "#" + [c.r, c.g, c.b].map((x) => Math.round(Math.min(255, x * k)).toString(16).padStart(2, "0")).join("");
      const vivid = all.filter((c) => c.lum > 60).sort((a, b) => b.sat * (b.lum / 255) - a.sat * (a.lum / 255));
      const a = vivid[0] || all[0], b = vivid.find((c) => Math.abs(c.r - a.r) + Math.abs(c.g - a.g) + Math.abs(c.b - a.b) > 120) || a;
      const dark = all.sort((x, y) => x.lum - y.lum)[Math.floor(all.length * 0.2)];
      const lift = (c) => { const m = Math.max(c.r, c.g, c.b) || 1; return m < 170 ? 170 / m : 1; };
      const A = hex(a, lift(a)), B = hex(b, lift(b)), D = hex(dark, Math.min(1, 18 / Math.max(1, dark.lum)));
      Object.assign(theme.page, { bg: D });
      Object.assign(theme.name, { style: "grad", g1: A, g2: B });
      Object.assign(theme.av, { c1: A, c2: B });
      Object.assign(theme.box, { border: A, glow: A, title: A, panel: D, alpha: 85 });
      Object.assign(theme.btn, { bg: A, ink: "" });
      Object.assign(theme.head, { c1: A, c2: B });
      PARTS.forEach(([part]) => redrawPart(root, part));
      onChange();
    } catch { /* the picture couldn't be read: nothing changes */ }
  }

  // the preview: clicking a part of the page opens its section here
  const PICK = [[".fbtn,#more,.fwatch", "btn"], ["h1", "name"], [".ring,.av", "av"], [".bds", "badges"], [".box,.feat", "box"], [".banner", "head"], ["main", "col"], ["body", "page"]];
  function previewClicks(doc, root) {
    if (!doc || doc.czTheme) return;
    doc.czTheme = true;
    const st = doc.createElement("style");
    st.textContent = `.cz-hov{outline:2px dashed #ffffff8c!important;outline-offset:4px;cursor:pointer}`;
    doc.head.appendChild(st);
    let last = null;
    const find = (t) => { for (const [sel, part] of PICK) { const el = t.closest && t.closest(sel); if (el) return [el, part]; } return [null, null]; };
    doc.addEventListener("mouseover", (e) => { const [el] = find(e.target); if (last) last.classList.remove("cz-hov"); last = el && el.tagName !== "BODY" && el.tagName !== "MAIN" ? el : null; if (last) last.classList.add("cz-hov"); });
    doc.addEventListener("click", (e) => {
      if (e.target.closest && e.target.closest(".song__b, .song__vol")) return;   // the song can be paused here too
      e.preventDefault(); e.stopPropagation();
      const [, part] = find(e.target);
      const d = part && root.querySelector(`details[data-part="${part}"]`);
      if (!d) return;
      d.open = true; open.add(part);
      d.scrollIntoView({ behavior: "smooth", block: "start" });
    }, true);
  }

  window.czTheme = { html: (look, isPro) => { presets = look.presets || {}; forAi = { boxes: look.theme_boxes || [], none: look.theme_none }; return html(look, isPro); }, wire, value: () => clone(theme), pageColour, previewClicks, reset: () => { open = new Set(); } };
})();
