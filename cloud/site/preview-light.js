// The light on the open row of the preview's sidebar, as Echo draws it (siderow.slint RowLight and RowEdge): streaks that shoot
// out from the window's edge and settle, in the two colours of the game's icon (`data-l`, worked out like navlight.rs does) or
// in the theme's colour. The seven shapes are Echo's own pictures, 16 steps each. Loaded when the mouse is on the preview;
// until then the first row has a still picture of it.
window.ECHO_LIGHT = (list, still) => {
  const W = 262, H = 58, STRIDE = 7.35, DEN = 2, pics = [];
  const pic = (i) => pics[i] || (pics[i] = Object.assign(new Image(), { src: `/img/app/flame-${i}.webp` }));
  // another shape on each click, never the same twice in a row; the next one is fetched ahead
  let next = Math.floor(Math.random() * 7);
  const pick = () => { const i = next; next = (i + 1 + Math.floor(Math.random() * 6)) % 7; pic(next); return pic(i); };
  const bezier = (x1, y1, x2, y2) => (x) => {
    const at = (a, b, t) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
    let lo = 0, hi = 1;
    for (let i = 0; i < 20; i++) { const m = (lo + hi) / 2; if (at(x1, x2, m) < x) lo = m; else hi = m; }
    return at(y1, y2, lo);
  };
  const OUT = bezier(.16, .8, .24, 1), BACK = bezier(.4, 0, .8, .6), GLIDE = bezier(.25, 1, .5, 1);
  const part01 = (t, wait, long) => Math.min(1, Math.max(0, (t - wait) / long));
  const colours = (row) => {
    if (row.dataset.l) return { two: true, c: row.dataset.l.split(" ") };
    const a = getComputedStyle(list).getPropertyValue("--accent-rgb").split(",").map(Number);
    return { two: false, c: [a.join(","), a.map((v, i) => Math.round(v * .6 + [79, 123, 255][i] * .4)).join(",")] };
  };
  const draw = (l, grow, step) => {
    const g = l.g, wide = W * (.27 + .73 * grow), stride = STRIDE * wide / W, s = Math.min(15, Math.floor(step)), part = step - s;
    g.setTransform(DEN, 0, 0, DEN, 0, 0); g.globalCompositeOperation = "source-over"; g.clearRect(0, 0, W, H);
    // between two steps both pictures move along; the few pixels the first one leaves free are its own first ones, drawn wider
    const put = (n, x, w, from, seen) => { g.globalAlpha = seen; g.drawImage(l.img, 0, n * H, from, H, x, 0, w, H); };
    put(s, stride * part, wide, W, 1 - part);
    if (part > .02) { put(s, 0, stride * part, 2, 1 - part); put(Math.min(15, s + 1), stride * (part - 1), wide, W, part); }
    const { two, c } = l.look, ink = g.createLinearGradient(0, 0, wide, 0);
    ink.addColorStop(two ? .3 : 0, `rgb(${c[0]})`); ink.addColorStop(two ? .5 : 1, `rgb(${c[1]})`);
    g.globalAlpha = 1; g.globalCompositeOperation = "source-in"; g.fillStyle = ink; g.fillRect(0, 0, W, H);
    l.box.style.opacity = (two ? .33 : .34) * grow;
  };
  const edge = Object.assign(document.createElement("i"), { className: "aedge" });
  list.append(edge);
  let now = null;
  const run = (l, how, long) => {
    const mine = l.run = {}, from = performance.now();
    const go = (t) => { if (l.run !== mine) return; const d = Math.max(0, t - from); how(d); if (d < long) requestAnimationFrame(go); else if (!l.on) l.box.remove(); };
    requestAnimationFrame(go);
  };
  const open = (row, quiet) => {
    if (now && now.row === row) return;
    const old = now, box = document.createElement("canvas"); box.width = W * DEN; box.height = H * DEN; box.className = "alight";
    const l = now = { row, box, g: box.getContext("2d"), img: pick(), look: colours(row), on: true, grow: 0 };
    if (old) { old.on = false; const g0 = old.grow; if (still) old.box.remove(); else run(old, (d) => draw(old, old.grow = g0 * (1 - BACK(part01(d, 0, 240))), 15), 240); }
    row.append(box);
    edge.classList.toggle("slide", !quiet && !still);
    edge.style.top = row.offsetTop - 9 + "px"; edge.style.setProperty("--l", l.look.two ? l.look.c[0] : "var(--accent-rgb)");
    l.img.decode().then(() => {
      if (!l.on) return;
      if (quiet || still) { draw(l, l.grow = 1, 15); list.classList.add("lit"); }
      else run(l, (d) => draw(l, l.grow = OUT(part01(d, 70, 520)), 15 * GLIDE(part01(d, 0, 1300))), 1300);
    }, () => {});
  };
  // the open row stays in sight, 30 px from both ends; an end that hides something fades out, as much as it hides
  const ends = () => {
    const more = list.scrollHeight - list.clientHeight - list.scrollTop, part = (v) => Math.min(1, Math.max(0, v / 28));
    list.style.setProperty("--t", part(list.scrollTop)); list.style.setProperty("--b", part(more));
  };
  const show = (row) => {
    const h = list.clientHeight, y = row.offsetTop, to = Math.min(y - 30, Math.max(list.scrollTop, y + row.offsetHeight + 30 - h));
    list.scrollTo({ top: to, behavior: still ? "auto" : "smooth" });
  };
  list.addEventListener("scroll", ends, { passive: true });
  // another theme: the light at rest in its colour
  new MutationObserver(() => { if (now && now.grow === 1) { now.look = colours(now.row); draw(now, 1, 15); } }).observe(document.documentElement, { attributes: true });
  open(list.querySelector(".aflt.on"), true); ends();
  return (row) => { open(row); show(row); };
};
