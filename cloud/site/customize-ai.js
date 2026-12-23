// "Ask an AI" in the Look section of echoclip.link/customize: a window with a text to copy into any AI chat, and a field for what it answers.
// The answer holds a code block with the look, the import code. Nothing is sent to an AI from here, and nothing from the answer is
// used as it is: only the fields the server names (theme_fields), each checked for its kind; the server checks them again on Save.
(() => {
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const COLOR = /^#[0-9a-f]{6}$/;
  // the background picture's own settings stay as they are, the AI hasn't seen that picture
  const LEAVE = { page: ["dim", "blur", "full", "fixed"] };
  const SAYS = {
    page: "behind everything", col: "the panel the whole content lies on; alpha 0 = no panel", head: "the wide strip at the top: c1 shines from the top left and c2 from the bottom right over near-black, so dark colours vanish there; panel is the area under it with the name",
    av: "the frame round the profile picture in c1 and c2; glow is the light round it, turn lets the colours run round", name: "the person's name, large. style plain uses ink, grad is a gradient of g1, g2 and g3", badges: "chip is a dark plate behind the small badges",
    box: "all boxes: panel is the fill, bw the border's width in px, title the small headings", btn: "the Follow button; ink is its text", fx: "slow movement, use at most one: pulse = the light round the boxes breathes, shimmer = a reflection runs across the boxes, shift = the header, frame and name drift through nearby colours",
  };
  const BOXSAYS = { games: "the row of games", numbers: "three boxes with a number", moments: "best clips", setup: "a list of their PC parts", note: "a text of their own", favgame: "favourite game", toplike: "most liked clip" };

  /// the fields this person can use, { page: { bg: ["c"] }, ... }: without Premium no glow, frame or effect
  function usable(fields, pro) {
    const out = {};
    for (const [part, fs] of Object.entries(fields)) {
      if (!pro && part === "av") continue;
      const l = Object.entries(fs).filter(([k, f]) => (pro || !f[2]) && !(!pro && part === "box" && k === "glow") && !(!pro && part === "fx") && !(LEAVE[part] || []).includes(k));
      if (l.length) out[part] = Object.fromEntries(l);
    }
    return out;
  }
  const kind = ([k, arg]) => (k === "c" ? '"#rrggbb"' : k === "n" ? `${arg[0]} to ${arg[1]}` : k === "b" ? "true or false" : arg.map((x) => `"${x}"`).join(" or "));

  // How strong the look should be. Left to itself an AI chat picked greyed colours and no light at all (23 Dec 2026), so the text
  // names colours and strengths. "pro" = the lines about light, for people whose page can show it.
  const MOODS = {
    glow: { name: "Glowing", free: "Bright", all: `- Bold. One strong, saturated colour carries the page: the header, the borders, the name and the button use it. The second one is clearly another colour, not a paler shade of the first. No greyed, muddy or washed-out tones; the dark parts carry a tint of the main colour.
- Borders in the bright colour, bw 1 to 3; name.style "grad" with bright colours.`,
      pro: `- Light makes this look, so use it, and only in the strong colours. Under 25 it can't be seen. Good values: box.gs 40 to 75 with box.glow in the main colour, av.glow 55 to 90 with a frame that isn't "none", name.glow 30 to 60.
- One or two boxes may glow in the second colour through boxes. Pick the one effect in fx that fits the idea.` },
    rich: { name: "Colourful", all: `- Strong, clear colours. One main colour for the header, the borders and the button, and a second that is clearly another colour. No greyed or muddy tones; the dark parts carry a tint of the main colour.`,
      pro: `- A little light: box.gs 20 to 40 with box.glow in the main colour, av.glow 30 to 60 with a frame that isn't "none", name.glow 0 to 25. An effect in fx only if it fits the idea.` },
    calm: { name: "Calm", all: `- Quiet and warm rather than loud: one soft colour that still has some colour in it, used in few places (the name, small headings, the button).`,
      pro: `- Hardly any light: box.gs 0 to 15, av.glow 0 to 25, no effect in fx.` },
  };

  // The AI on the other side knows nothing of this page, so the text says what I was asked, what I answered and what I left empty: an
  // empty field told it nothing, and it either asked back or played it safe. All three strengths are in it, so "calmer" in the
  // same chat is enough and nobody comes back here for another prompt.
  /// the text for the AI. o = { fields, boxes, pro, wish, banner, mood, chosen }: chosen = the strength was clicked, not just left as it was
  function prompt(o) {
    const F = usable(o.fields, o.pro), wish = String(o.wish || "").trim(), mood = MOODS[o.mood] ? o.mood : "glow";
    const named = (m) => !o.pro && m.free || m.name, picked = named(MOODS[mood]);
    return `Design the look of my profile page on Echo, a website for game clips. The page has a wide header, my round picture, my name, a Follow button and boxes with my clips and numbers. It is a dark website.

Where this comes from: Echo's "Customise your page" wrote this text for me. It asked me two things, what the page should look like and how strong the look should be. I paste your answer back there and see it on my page right away, then I come back to this chat if I want something changed.

${wish ? `1. What it should look like, in my words: ${wish}
Whatever I didn't mention is yours to decide. Don't ask me first, show me a design.`
    : `1. What it should look like: I left that empty on purpose. I have no idea in mind and want you to come up with one, so don't ask me first, show me a design. It needs a clear idea behind it (a place, a time of day, a material, a game's mood). Think of three very different ones and make the one I'd least expect.`}
2. How strong: ${o.chosen ? `I picked "${picked}".` : `I left it on "${picked}", the one that was already picked.${wish ? " If my words above clearly ask for another one, use that." : ""}`}

These are all the parts and the values each one takes:
${Object.entries(F).map(([p, fs]) => `${p} (${SAYS[p] || p}${p === "box" && fs.gs ? ", glow and gs the light round them and how strong it is" : ""}): ${Object.entries(fs).map(([k, f]) => `${k} = ${kind(f)}`).join(", ")}`).join("\n")}
boxes (only for a box that should look different from the others): ${o.boxes.map((b) => `${b} (${BOXSAYS[b] || b})`).join(", ")}; each takes panel, border, title, text${o.pro ? ", glow, gs" : ""}

The three strengths. Design with "${picked}" now. The other two are here so I can ask for them later in this chat ("calmer", "stronger") without a new prompt:

${Object.entries(MOODS).map(([k, m]) => `${named(m)}${k === mood ? " (use this one now)" : ""}\n${m.all}${o.pro ? `\n${m.pro}` : ""}`).join("\n\n")}

Rules for all of them:
${wish ? "- My own words above win when they say something else.\n" : ""}- Two or three main colours that belong together, not a rainbow. The page background is the darkest colour, but not plain black or grey.
- Text has to be easy to read on what is behind it: light text on dark boxes, a contrast of at least 4.5 to 1.
- The boxes have to stand out a little from the page background.
- "" instead of a colour means Echo picks a fitting one.${o.banner ? "\n- I have a picture as my header, so its two colours won't show." : ""}
- Only the parts and values from the list. No CSS, no pictures, no comments inside the code.

Your answer:
1. One sentence about the idea.
2. ONE code block with JSON in this form, with all the parts filled in (the example shows the form only, don't take its colours):
{"echo_look":1,"page":{"bg":"#05100c"},"box":{"panel":"#0a1c15","border":"#19e68c","bw":2,"corner":"m"${o.pro ? ',"glow":"#19e68c","gs":55' : ""}},"boxes":{"note":{"border":"#ff9d2e"}}}
${wish ? "3. One line with something you could change next." : "3. The two other ideas you had, one short line each, in case I'd rather have one of those."}

When I ask for a change, answer with the whole code block again, never only the part that changed: what I paste replaces the look I have. Keep everything I didn't mention as it was. If I ask for something the list above has no part for, say so in one sentence instead of making up a new part.`;
  }

  /// the JSON objects in a text, longest first: people paste the whole answer, with words round it and the quotes of a phone's keyboard
  function objects(text) {
    const s = String(text || "").slice(0, 60000).replace(/[\u201c\u201d\u201e\u00ab\u00bb]/g, '"').replace(/\u00a0/g, " "), out = [];
    for (let i = s.indexOf("{"); i >= 0; i = s.indexOf("{", i)) {
      let deep = 0, end = -1;
      for (let j = i; j < s.length; j++) {
        if (s[j] === "{") deep++;
        else if (s[j] === "}" && --deep === 0) { end = j; break; }
      }
      if (end < 0) { i++; continue; }
      const raw = s.slice(i, end + 1);
      for (const t of [raw, raw.replace(/^\s*\/\/.*$/gm, "").replace(/,(\s*[}\]])/g, "$1")]) {
        try { out.push([raw.length, JSON.parse(t)]); break; } catch { /* the next try, or not JSON at all */ }
      }
      i = end + 1;
    }
    return out.sort((a, b) => b[0] - a[0]).map((x) => x[1]);
  }

  function value([k, arg], v) {
    if (k === "c") { let s = String(v ?? "").trim().toLowerCase(); if (/^#[0-9a-f]{3}$/.test(s)) s = "#" + [...s.slice(1)].map((c) => c + c).join(""); return s === "" || COLOR.test(s) ? s : undefined; }
    if (k === "n") { const n = v === "" || v === null ? NaN : Number(v); return Number.isFinite(n) ? Math.round(Math.min(arg[1], Math.max(arg[0], n))) : undefined; }
    if (k === "p") return arg.includes(String(v)) ? String(v) : undefined;
    return typeof v === "boolean" ? v : undefined;
  }
  const light = (c) => { const f = (i) => { const x = parseInt(c.slice(i, i + 2), 16) / 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }; return 0.2126 * f(1) + 0.7152 * f(3) + 0.0722 * f(5); };
  const contrast = (a, b) => { const [x, y] = [light(a), light(b)].sort((m, n) => n - m); return (x + 0.05) / (y + 0.05); };
  // a text that can't be read on its box becomes near-black or near-white, whichever shows better there
  function legible(box, over) {
    const back = box.panel || over.panel || "#131316";
    for (const [k, own] of [["text", "#e4e4e7"], ["title", "#a3a3a3"]]) {
      if (contrast(box[k] || over[k] || own, back) < 3) box[k] = contrast("#17171a", back) > contrast("#efefef", back) ? "#17171a" : "#efefef";
    }
  }

  /// the look in an answer, or null. o = { fields, boxes, pro, none: a look with nothing set, now: the look on the page }
  function read(text, o) {
    const F = usable(o.fields, o.pro);
    for (const j of objects(text)) {
      const src = j && typeof j.echo_look === "object" && j.echo_look ? j.echo_look : j;
      const t = JSON.parse(JSON.stringify(o.none));
      let n = 0;
      for (const [p, fs] of Object.entries(F)) {
        const from = src[p];
        if (!from || typeof from !== "object") continue;
        for (const [k, f] of Object.entries(fs)) {
          const v = k in from ? value(f, from[k]) : undefined;
          if (v !== undefined) { t[p][k] = v; n++; }
        }
      }
      if (n < 3) continue;   // something else in curly brackets
      for (const p of Object.keys(LEAVE)) for (const k of LEAVE[p]) t[p][k] = o.now[p][k];
      legible(t.box, {});
      t.boxes = {};
      for (const b of o.boxes) {
        const from = src.boxes && typeof src.boxes === "object" ? src.boxes[b] : null, own = {};
        if (!from || typeof from !== "object") continue;
        for (const [k, f] of Object.entries(F.box)) { const v = k in from ? value(f, from[k]) : undefined; if (v !== undefined && v !== "") own[k] = v; }
        if (!Object.keys(own).length) continue;
        if (own.panel || own.text || own.title) legible(own, t.box);
        t.boxes[b] = own;
      }
      if (contrast(t.name.ink || "#efefef", t.page.bg || "#0a0a0a") < 2.5) t.name.ink = "";
      return t;
    }
    return null;
  }

  const CSS = `dialog.czai{margin:auto;width:min(620px,calc(100vw - 32px));max-height:calc(100dvh - 32px);overflow:auto;padding:28px;border-radius:20px;border:1px solid #ffffff1f;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif}dialog.czai::backdrop{background:#000b}
.czai h3{margin:0 0 8px;font-size:24px;font-weight:500;letter-spacing:-.02em;line-height:1.2}.czai p{margin:0;color:#c4c4c4;font-size:15px}.czai label{display:block;margin:22px 0 8px;font-size:15px;font-weight:500}
.czai textarea{display:block;width:100%;padding:10px 12px;border-radius:10px;border:1px solid #ffffff26;background:#0d0d0f;color:#efefef;font:inherit;font-size:15px;line-height:1.45;resize:vertical;transition:border-color .15s ease}.czai textarea:focus{outline:none;border-color:#7c5cff}.czai textarea.code{font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px}
.czai button{min-height:40px;padding:0 16px;border-radius:10px;border:1px solid #ffffff26;background:#ffffff0d;color:#efefef;font:inherit;font-size:15px;font-weight:500;cursor:pointer;transition:background-color .15s ease,border-color .15s ease}.czai button:hover{background:#ffffff1f}.czai button.go{background:#6a4cf5;border-color:#6a4cf5}.czai button.go:hover{background:#7c5cff}.czai button:disabled{opacity:.45;cursor:default}.czai :focus-visible{outline:2px solid #a996ff;outline-offset:2px}
.czai .row{display:flex;flex-wrap:wrap;align-items:center;gap:10px;margin-top:10px}.czai .moods{margin:14px 0 0;padding:0;border:0;display:flex;flex-wrap:wrap;align-items:center;gap:8px}.czai .moods legend{float:left;margin-right:8px;font-size:15px;font-weight:500}.czai .moods label{margin:0;position:relative}.czai .moods input{position:absolute;inset:0;opacity:0;cursor:pointer}.czai .moods span{display:flex;align-items:center;min-height:40px;padding:0 14px;border-radius:10px;border:1px solid #ffffff26;color:#c4c4c4;transition:background-color .15s ease,border-color .15s ease,color .15s ease}.czai .moods label:hover span{color:#efefef;background:#ffffff0d}.czai .moods input:checked+span{border-color:#7c5cff;background:#7c5cff26;color:#fff}.czai .moods input:focus-visible+span{outline:2px solid #a996ff;outline-offset:2px}.czai p.more{margin-top:8px;font-size:14px;color:#a3a3a3}
.czai .row.end{justify-content:flex-end;margin-top:22px}.czai .say{flex:1;min-width:180px;font-size:14px;color:#a3a3a3}.czai .say.bad{color:#ff8b84}.czai .row.end .say:empty{display:none}`;

  /// opens the window; `use(look)` gets the look of a pasted answer. o = { fields, boxes, pro, none, now, banner }
  let wish = "", mood = "glow", chosen = false;
  function open(o, use) {
    if (!document.getElementById("czai-css")) { const s = document.createElement("style"); s.id = "czai-css"; s.textContent = CSS; document.head.append(s); }
    const d = document.createElement("dialog"); d.className = "czai"; d.setAttribute("aria-labelledby", "czai-t");
    d.innerHTML = `<h3 id="czai-t">Let an AI design your page</h3><p>Copy the prompt into ChatGPT, Claude, Gemini or another AI chat, then paste its answer here.</p>
<label for="czai-w">What should it look like?</label><textarea id="czai-w" rows="2" maxlength="400" placeholder="A rainy city at night, blue with a little orange">${esc(wish)}</textarea>
<fieldset class="moods"><legend>How strong?</legend>${Object.entries(MOODS).map(([k, m]) => `<label><input type="radio" name="czai-m" value="${k}"${k === mood ? " checked" : ""}><span>${!o.pro && m.free || m.name}</span></label>`).join("")}</fieldset>
<div class="row"><button type="button" class="go" data-a="copy">Copy the prompt</button><span class="say" id="czai-c" role="status">Leave it empty and the AI picks an idea itself. You can ask it for changes in the same chat.</span></div>${o.pro ? "" : `<p class="more">With Echo Premium the AI can also use glow, picture frames and effects.</p>`}
<label for="czai-p">The AI's answer</label><textarea id="czai-p" class="code" rows="6" spellcheck="false" placeholder='{"echo_look":1, ...}'></textarea>
<div class="row end"><span class="say" id="czai-s" role="status"></span><button type="button" data-a="shut">Cancel</button><button type="button" class="go" data-a="use" disabled>Use this look</button></div>`;
    const q = (s) => d.querySelector(s), w = q("#czai-w"), p = q("#czai-p"), go = q('[data-a="use"]'), say = (el, t, bad) => { el.textContent = t; el.classList.toggle("bad", !!bad); };
    let got = null;
    p.oninput = () => {
      got = p.value.trim() ? read(p.value, o) : null;
      go.disabled = !got;
      if (!p.value.trim()) say(q("#czai-s"), "");
      else if (got) say(q("#czai-s"), "Found a look.");
      else say(q("#czai-s"), "No look in this text. Paste the whole answer, or ask the AI for the code block again.", true);
    };
    d.onclick = async (e) => {
      const a = (e.target.closest("[data-a]") || { dataset: {} }).dataset.a;
      if (a === "shut") d.close();
      if (a === "use" && got) { d.close(); use(got); }
      if (a !== "copy") return;
      const text = prompt({ ...o, wish: w.value, mood: (q('[name="czai-m"]:checked') || {}).value, chosen });
      try { await navigator.clipboard.writeText(text); say(q("#czai-c"), "Copied. Paste it into the AI chat."); }
      catch { p.value = text; p.focus(); p.select(); say(q("#czai-c"), "Couldn't copy by itself. The prompt is in the field below, copy it from there.", true); }
    };
    d.querySelector(".moods").addEventListener("change", () => { chosen = true; });
    d.addEventListener("close", () => { wish = w.value; mood = (q('[name="czai-m"]:checked') || { value: mood }).value; d.remove(); });
    document.body.append(d);
    d.showModal();
  }

  window.czAi = { open, prompt, read };
})();
