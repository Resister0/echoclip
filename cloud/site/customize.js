// echoclip.link/customize: everything about the signed-in person's profile page in one place, with the page itself as a
// preview beside it. Free: picture, name, @name, text, colour, a featured clip and the order of the boxes. Echo Premium: a
// background (a picture, or a short loop made here from one of your clips), a banner, a moving profile picture, a second
// colour, links, Best moments and Setup. The Look section (customize-theme.js) sets the colours and sizes of every part of the
// page; the preview follows it before Save. Loops and frames are made in this browser from the clip's own video (same site,
// so the canvas may read it); pictures are made smaller here before they're sent.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let token = "";
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  if (!token) { location.replace("/signin?next=/customize"); return; }
  // Echo's "Link Discord" still opens /customize?discord=go; Discord lives under Settings now
  if (new URLSearchParams(location.search).get("discord") === "go") { location.replace("/settings?discord=go"); return; }
  const call = async (method, path, b, raw) => {
    try {
      const headers = { authorization: "Bearer " + token };
      if (!raw) headers["content-type"] = "application/json";
      const r = await fetch(path, { method, headers: raw ? { ...headers, "content-type": raw.type || "application/octet-stream" } : headers, body: raw || (b ? JSON.stringify(b) : undefined) });
      const x = await r.json().catch(() => ({}));
      if (r.status === 401) { try { localStorage.removeItem(KEY); } catch { /* fine */ } location.replace("/signin?next=/customize"); }
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment." };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  const BOX = { featured: "Featured clip", numbers: "Numbers", moments: "Best moments", setup: "Setup", note: "Text box", favgame: "Favourite game", toplike: "Most liked clip" };
  const PRO = new Set(["moments", "setup"]);
  // the same colours as Echo's own profile page
  const COLORS = ["#7c5cff", "#2fa8e0", "#2fbf86", "#f07a1a", "#e0609e", "#d0505a", "#ffd23f", "#8a96a8"];
  let me = null, look = null, pro = false, clips = [], dirty = false;

  // the bar at the bottom only comes up once something has changed (Discard / Save), and for a moment after a save
  let hideT = 0;
  const bar = (on) => { clearTimeout(hideT); $("cz-bar").hidden = !on; $("cz-save").hidden = $("cz-undo").hidden = $("cz-back").hidden = $("cz-fwd").hidden = !dirty; };
  const say = (t, bad) => { const m = $("cz-msg"); m.textContent = t; m.classList.toggle("bad", !!bad); bar(true); if (!dirty && !bad) hideT = setTimeout(() => bar(false), 2200); };
  // Something was pressed or typed: it counts only when the page would really be saved differently, so taking a change back takes the
  // bar away again. Looked at after the press is through: some marks move only after this is called.
  let base = "", touchT = 0;
  const touch = () => { clearTimeout(touchT); touchT = setTimeout(check, 0); };
  const check = () => {
    const now = same(form()) !== base;
    if (now === dirty) return;
    dirty = now;
    if (dirty) say("Changes not saved yet"); else bar(false);
  };
  /// as text to compare: the order in which an object got its keys doesn't matter
  const same = (x) => JSON.stringify(x, (_k, v) => (v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1))) : v));
  // the server gives full addresses; the path alone also works on a test copy
  const path = (u) => (u ? new URL(u, location.href).pathname + new URL(u, location.href).search : "");
  const pic = (c) => (c.thumb ? `<img src="${esc(path(c.thumb))}" alt="" loading="lazy">` : `<span class="cz-nopic"></span>`);
  const fmt = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

  async function load() {
    const r = await call("GET", "/profile/me?customize=1");   // the server counts an account that opened this page, once
    if (r.no) { $("cz-lead").textContent = r.no; return; }
    me = r.x;
    if (!me.profile) { make(); return; }
    pro = !!(me.premium ?? me.supporter);
    look = me.look || {};
    // clips that can be shown: no password, no view limit, not taken down
    clips = (me.shares || []).filter((s) => !s.password && s.views_left == null && !s.hidden);
    $("cz-lead").innerHTML = `Your page is <a href="/u/${esc(me.profile.handle)}" target="_blank" rel="noopener">${esc(location.host)}/u/${esc(me.profile.handle)}</a>. Change anything below and press Save.`;
    draw();
    preview();
    // a banner from before the cards had one gets its strip now
    if (pro && look.banner && !look.strip) { const i = new Image(); i.onload = () => strip(i); i.src = path(look.banner); }
  }

  // no profile yet: a name and an @name are enough to make one here (Echo's Settings › Echo Profile does the same)
  function make() {
    $("cz-lead").textContent = "You don't have a page yet. Pick a name and an @name; you can change both later.";
    $("cz-body").innerHTML = `<section class="cz-sec"><h2>Make your page</h2>
  <div class="cz-form">
    <label>Name<input id="mk-name" maxlength="32" autocomplete="nickname" placeholder="What people see"></label>
    <label>@name<span class="cz-at"><i>@</i><input id="mk-handle" maxlength="20" spellcheck="false" autocapitalize="off" placeholder="letters, numbers, _"></span></label>
  </div>
  <p class="cz-fine" id="mk-url">Nothing is on your page until you add it: clips, a picture, a few words. Pages you follow show your name in their follower list; Settings turns that off.</p>
  <div class="cz-acts"><button class="cz-b primary" type="button" id="mk-go">Make my page</button></div>
  <p class="cz-fine bad" id="mk-msg" role="status"></p></section>`;
    const name = $("mk-name"), handle = $("mk-handle"), url = $("mk-url"), msg = $("mk-msg");
    let own = false;   // once the @name is typed by hand, the name stops filling it in
    const clean = (t) => t.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/[^a-z0-9_]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 20);
    const show = () => { const h = handle.value.trim().replace(/^@/, "").toLowerCase(); url.innerHTML = h ? `Your page: ${esc(location.host)}/u/<b>${esc(h)}</b>` : "Nothing is on your page until you add it: clips, a picture, a few words."; };
    name.addEventListener("input", () => { if (!own) handle.value = clean(name.value); show(); });
    handle.addEventListener("input", () => { own = handle.value !== ""; show(); });
    const go = async () => {
      const h = handle.value.trim().replace(/^@/, "").toLowerCase();
      if (!/^[a-z0-9_]{3,20}$/.test(h)) { msg.textContent = "Your @name needs 3-20 letters, numbers or _"; handle.focus(); return; }
      msg.textContent = "";
      $("mk-go").disabled = true;
      const r = await call("POST", "/profile", { handle: h, name: name.value.trim(), bio: "", color: COLORS[0] });
      $("mk-go").disabled = false;
      if (r.no) { msg.textContent = r.no; return; }
      // the header's account menu keeps a copy for a minute; it should show the new page straight away
      try { sessionStorage.removeItem("echo_site_me"); } catch { /* fine */ }
      await load();
      say("Your page is made");
    };
    $("mk-go").onclick = go;
    [name, handle].forEach((x) => x.addEventListener("keydown", (e) => { if (e.key === "Enter") go(); }));
    name.focus();
  }

  // the real page, small, beside the form (wide screens only); it shows what's saved, with the Look's changes laid over it before Save
  function preview() {
    const pv = $("cz-pv");
    if (!pv || !me || !me.profile) return;
    if (!matchMedia("(min-width: 1240px)").matches) { pv.hidden = true; return; }
    pv.hidden = false;
    const f = $("cz-pvf");
    f.onload = () => { if (window.czTheme) window.czTheme.previewClicks(f.contentDocument, $("cz-body")); if (dirty || (window.czTry && window.czTry.on())) draft(); };
    f.src = `/u/${me.profile.handle}?preview=${Date.now()}`;
  }

  // what isn't saved yet, on the preview: the server builds the theme's CSS (the same code as the real page) and it replaces
  // the page's own theme block. One request at a time, the last change wins.
  let draftT = 0, draftBusy = false, draftAgain = false;
  function draft() {
    clearTimeout(draftT);
    draftT = setTimeout(async () => {
      const doc = $("cz-pvf") && $("cz-pvf").contentDocument, st = doc && doc.getElementById("look-theme");
      if (!st || !window.czTheme || !look || !look.theme_fields) return;
      if (draftBusy) { draftAgain = true; return; }
      draftBusy = true;
      const c2 = pro ? colorOf("c2") : null;
      const r = await call("POST", "/profile/look", { preview: true, theme: window.czTheme.value(), color: colorOf("c1") || me.profile.color, ...(c2 !== null ? { color2: c2 } : {}), ...window.czTry.ask() });
      draftBusy = false;
      if (!r.no) { st.textContent = r.x.css; window.czTry.dress(doc, r.x.pictures); }
      if (draftAgain) { draftAgain = false; draft(); }
    }, 120);
  }

  const swatches = (name, current, none) => `<div class="cz-sw" role="radiogroup" aria-label="${name === "c1" ? "Colour" : "Second colour"}">${none ? `<button type="button" class="cz-dot none${current ? "" : " on"}" data-sw="${name}" data-c="" aria-label="No second colour"></button>` : ""}${COLORS.map((c) =>
    `<button type="button" class="cz-dot${c === current ? " on" : ""}" style="--c:${c}" data-sw="${name}" data-c="${c}" aria-label="${c}"></button>`).join("")}<label class="cz-dot own${current && !COLORS.includes(current) ? " on" : ""}" style="--c:${esc(current && !COLORS.includes(current) ? current : "#444")}" title="Your own colour"><input type="color" data-own="${name}" value="${esc(current || "#7c5cff")}"></label></div>`;

  function clipPicker(id, current, none) {
    // with many clips the grid gets a find field and scrolls in its own box, so hundreds of clips don't make the page miles long
    const many = clips.length > 12;
    return `${many ? `<input class="cz-find" type="search" placeholder="Find a clip" aria-label="Find a clip" data-for="${id}">` : ""}<div class="cz-clips${many ? " long" : ""}" id="${id}">${none ? `<button type="button" class="cz-clip${current ? "" : " on"}" data-id=""><span class="cz-nopic none"></span><b>None</b></button>` : ""}${clips.map((c) =>
      `<button type="button" class="cz-clip${c.id === current ? " on" : ""}" data-id="${esc(c.id)}" data-t="${esc(String(c.title || "").toLowerCase())}">${pic(c)}<b>${esc(c.title)}</b></button>`).join("") || `<p class="cz-fine">No share links yet. Share a clip from Echo first.</p>`}</div>`;
  }

  function media(kind, label, url, type, help) {
    const round = kind === "av", vid = String(type).startsWith("video/");
    return `<div class="cz-card" id="cz-${kind}"><div class="cz-prev${round ? " round" : ""}">${url ? (vid ? `<video src="${esc(path(url))}" muted loop autoplay playsinline></video>` : `<img src="${esc(path(url))}" alt="">`) : `<span>None</span>`}</div>
      <h3>${label}</h3><p class="cz-fine">${help}</p>
      <div class="cz-acts">${kind === "av" ? `<label class="cz-b"><input type="file" accept="image/gif" data-up="av" hidden>Upload GIF</label>` : `<label class="cz-b"><input type="file" accept="${kind === "bg" || kind === "ncard" ? "image/*,video/webm,video/mp4" : "image/*"}" data-up="${kind}" hidden>Upload</label>`}
      <button class="cz-b" type="button" data-from="${kind}"${clips.length ? "" : " disabled"}>From a clip</button>
      ${url ? `<button class="cz-b ghost" type="button" data-rm="${kind}" aria-label="Remove ${label.toLowerCase()}">Remove</button>` : ""}</div></div>`;
  }

  // what a box shows and what it needs, under its name in the list (profilelist.js decides)
  const WHAT = { featured: "The clip you picked above, shown big", numbers: "Likes, comments, your top game and since when you're here", moments: "The clips you pick below", setup: "What you fill in below",
    note: "The text you write below", favgame: "The game you pick below, with its best clip", toplike: "Your clip with the most likes. Left out while a featured clip shows" };
  function draw() {
    const c = look.cases || { order: Object.keys(BOX), off: [], moments: [], setup: {}, about: { links: [] }, note: { title: "", text: "" }, favgame: "" };
    const note = c.note || { title: "", text: "" }, myGames = [...new Set((me.shares || []).map((s) => s.game).filter(Boolean))].sort();
    const p = me.profile, links = (c.about && c.about.links) || [];
    // the still picture (what these buttons change); the moving one has its own card further down
    const face = p.avatar ? `<img src="${esc(path(p.avatar))}" alt="">` : `<span>${esc((p.name || p.handle)[0].toUpperCase())}</span>`;
    $("cz-body").innerHTML = `
<section class="cz-sec"><h2>Your profile</h2>
  <div class="cz-me"><div class="cz-face" style="--c:${esc(p.color)}">${face}</div>
    <div class="cz-acts"><label class="cz-b"><input type="file" accept="image/*" id="cz-pic" hidden>${p.avatar ? "Change picture" : "Add a picture"}</label>${p.avatar ? `<button class="cz-b ghost" type="button" id="cz-pic-x">Remove</button>` : ""}</div></div>
  <div class="cz-form">
    <label>Name<input id="cz-name" maxlength="32" value="${esc(p.name || "")}"></label>
    <label>@name<span class="cz-at"><i>@</i><input id="cz-handle" maxlength="20" value="${esc(p.handle)}" spellcheck="false" autocapitalize="off"></span></label>
    <label class="wide">Text<textarea id="cz-bio" maxlength="160" rows="2" placeholder="What you play, when you stream…">${esc(p.bio || "")}</textarea><small class="cz-count" id="cz-bio-n"></small></label>
  </div>
  <div class="cz-field"><span>Colour</span>${swatches("c1", p.color, false)}</div>
  ${pro ? `<div class="cz-field"><span>Second colour</span>${swatches("c2", p.color2 || "", true)}</div>
  <p class="cz-fine">The second colour is used by the header when it has no banner, by the picture frame and by a name with a gradient.</p>
  <div class="cz-field top"><span>Links</span><div class="cz-links" id="cz-links">${[0, 1, 2, 3, 4, 5].map((i) => { const l = links[i] || {}; return `<div${i > Math.max(1, links.length) ? " hidden" : ""}><select data-lk="${i}" aria-label="Site"><option value="">Site</option>${Object.entries(look.links || {}).map(([k, n]) => `<option value="${k}"${k === l.k ? " selected" : ""}>${esc(n)}</option>`).join("")}</select><input data-lv="${i}" maxlength="80" placeholder="your name there" aria-label="Your name there" value="${esc(l.v || "")}"></div>`; }).join("")}
    <button class="cz-b ghost small" type="button" id="cz-more"${links.length >= 5 ? " hidden" : ""}>+ Another link</button>
    <p class="cz-fine">Shown under your text. Type your name on the site. If you paste the full address, Echo takes the name from it.</p></div></div>` : ""}
</section>
${look.theme_fields && window.czTheme ? window.czTheme.html(look, pro) : ""}
<section class="cz-sec"><h2>Featured clip</h2><p class="cz-fine">Shown big at the top of your page. Links with a password or a view limit can't be featured.</p>${clipPicker("cz-feat", look.featured || "", true)}</section>
<section class="cz-sec"><h2>Song</h2><p class="cz-fine">A song on your page. It never starts by itself: visitors press play to hear it. Only songs you're allowed to share.${pro ? " An uploaded song is saved at once, also when you remove it. The link and the name wait for Save." : ""}</p>
  <div class="cz-form"><label class="wide">Link<input id="cz-song" maxlength="300" placeholder="A Spotify, SoundCloud or YouTube link" value="${esc(look.song_link || "")}" spellcheck="false"></label>
    <label class="wide">Name<input id="cz-song-t" maxlength="60" placeholder="Artist - Song" value="${esc((c.song && c.song.title) || "")}"></label></div>
  ${pro ? `<div class="cz-song"><div class="cz-acts"><label class="cz-b"><input type="file" accept="audio/mpeg,audio/wav,.mp3,.wav" data-up="song" hidden>${look.song ? "Upload another" : "Upload an MP3 or WAV"}</label>${look.song ? `<button class="cz-b ghost" type="button" data-rm="song" aria-label="Remove the uploaded song">Remove</button>` : ""}</div>
    ${look.song ? `<audio controls preload="none" src="${esc(path(look.song))}"></audio>` : ""}<p class="cz-fine">${look.song ? "Your page plays this one instead of the link." : "Up to 15 MB. It plays instead of the link."}</p></div>` : `<p class="cz-fine">With Echo Premium you can upload an MP3 or WAV instead.</p>`}</section>
${pro ? `<section class="cz-sec"><h2>Pictures and loops</h2><p class="cz-fine">These are saved as soon as they're made or uploaded.</p>
  <div class="cz-cards">${media("bg", "Background", look.bg, look.bg_type, "A picture or a short video. Phones show a still picture. Look › Page background sets how it sits.")}${media("banner", "Banner", look.banner, "image", "The wide picture above your name.")}${media("av", "Moving picture", look.av, look.av_type, "Your picture, moving. Other places keep the still one.")}${media("ncard", "Name card", look.card, look.card_type, "The top of the small card that opens over your name. A picture, a GIF or a 4-second loop. Without one it shows your banner.")}</div>
  <div class="cz-maker" id="cz-maker" hidden></div></section>` : ""}
<section class="cz-sec"><h2>Boxes on your page</h2><p class="cz-fine">Pick which ones show and in what order. Those above Featured clip stand over it, the rest under your clips. An empty one is left out.</p>
  <ol class="cz-order" id="cz-order">${c.order.filter((k) => BOX[k] && (pro || !PRO.has(k))).map((k) => `<li data-k="${k}"><label class="cz-tog"><input type="checkbox"${c.off.includes(k) ? "" : " checked"}><i></i><span>${BOX[k]}<small>${WHAT[k]}</small></span></label><span><button type="button" data-mv="-1" aria-label="Move ${BOX[k]} up">↑</button><button type="button" data-mv="1" aria-label="Move ${BOX[k]} down">↓</button></span></li>`).join("")}</ol></section>
<section class="cz-sec"><h2>Text box and favourite game</h2><p class="cz-fine">What stands in these two boxes. Switch them on in the list above.</p>
  <div class="cz-form"><label>Text box title<input id="cz-nt-t" maxlength="32" placeholder="About me" value="${esc(note.title)}"></label>
    <label>Favourite game<select id="cz-fav"${myGames.length ? "" : " disabled"}><option value="">None</option>${myGames.map((g) => `<option${g === c.favgame ? " selected" : ""}>${esc(g)}</option>`).join("")}</select>${myGames.length ? "" : '<span class="cz-fine">The games of the clips you share show up here.</span>'}</label>
    <label class="wide">Text<textarea id="cz-nt" maxlength="500" rows="4" placeholder="Anything you'd like people to know">${esc(note.text)}</textarea></label></div></section>
${pro ? `<section class="cz-sec"><h2>Best moments</h2><p class="cz-fine">Up to 4 clips, each with a word on it.</p>
  <div class="cz-moms" id="cz-moms">${[0, 1, 2, 3].map((i) => { const m = c.moments[i] || {}; return `<div class="cz-mom"><select data-mi="${i}" aria-label="Clip ${i + 1}"><option value="">No clip</option>${clips.map((x) => `<option value="${esc(x.id)}"${x.id === m.id ? " selected" : ""}>${esc(x.title)}</option>`).join("")}</select>
    <select data-ml="${i}" aria-label="Word ${i + 1}">${(look.labels || []).map((l) => `<option${l === m.label ? " selected" : ""}>${esc(l)}</option>`).join("")}</select></div>`; }).join("")}</div></section>
<section class="cz-sec"><h2>Setup</h2><p class="cz-fine">Echo can fill in the graphics card, processor and quality: Settings › Echo Profile › Setup.</p>
  <div class="cz-form">${(look.setup_fields || []).map(([k, n]) => `<label>${esc(n)}<input data-su="${k}" maxlength="48" value="${esc(c.setup[k] || "")}"></label>`).join("")}</div></section>`
  : `<section class="cz-sec"><div class="cz-pro"><h2>More with Echo Premium</h2>
  <ul><li>A background behind your page: a short loop from one of your clips, or a picture</li><li>A banner, a moving profile picture, and pictures on your name card and boxes</li>
  <li>Frames around your picture, glow and moving effects</li><li>Your own song as an MP3 or WAV</li><li>Links to Twitch, YouTube, Discord and more under your text</li><li>Best moments and Setup boxes, and 12 pinned clips instead of 6</li></ul>
  <p class="cz-fine cz-wide">Open this page on a wider screen to try the looks on your page first.</p>
  <a class="cz-b primary" href="/pricing">See the plans</a></div></section>`}${discordSec()}`;
    wire();
    count();
    base = same(form());
  }

  // Discord, privacy (wall, comments, search) and blocked people are on /settings
  const discordSec = () => `<section class="cz-sec"><h2>Discord, privacy and blocked people</h2><p class="cz-fine">Who can write on your wall, who can comment on your clips, linking Discord and the people you blocked are under <a href="/settings">Settings</a>.</p></section>`;

  const count = () => { const b = $("cz-bio"); if (b) $("cz-bio-n").textContent = `${b.value.length} / 160`; };

  function wire() {
    const body = $("cz-body");
    body.querySelectorAll("#cz-feat .cz-clip").forEach((b) => b.onclick = () => { body.querySelectorAll("#cz-feat .cz-clip").forEach((x) => x.classList.toggle("on", x === b)); touch(); });
    body.querySelectorAll("#cz-order button[data-mv]").forEach((b) => b.onclick = () => {
      const li = b.closest("li"), d = Number(b.dataset.mv), ol = li.parentNode;
      if (d < 0 && li.previousElementSibling) ol.insertBefore(li, li.previousElementSibling);
      if (d > 0 && li.nextElementSibling) ol.insertBefore(li.nextElementSibling, li);
      b.focus();
      touch();
    });
    body.querySelectorAll("input, select, textarea").forEach((x) => { if (!x.dataset.up && x.id !== "cz-pic" && !x.classList.contains("cz-find")) x.addEventListener("input", touch); });
    body.querySelectorAll(".cz-find").forEach((f) => f.addEventListener("input", () => {
      const q = f.value.trim().toLowerCase();
      document.getElementById(f.dataset.for).querySelectorAll(".cz-clip[data-t]").forEach((b) => { b.hidden = !!q && !b.dataset.t.includes(q); });
    }));
    // the picked clip is in sight when the page opens
    body.querySelectorAll(".cz-clips.long .cz-clip.on").forEach((b) => { const g = b.parentNode; g.scrollTop = b.offsetTop - g.offsetTop - 10; });
    if (window.czTheme) window.czTheme.wire(body, () => { touch(); draft(); });
    $("cz-bio").addEventListener("input", count);
    // colours: a swatch, or your own from the picker
    body.querySelectorAll(".cz-dot[data-sw]").forEach((b) => b.onclick = () => {
      body.querySelectorAll(`.cz-dot[data-sw="${b.dataset.sw}"], .cz-sw:has([data-own="${b.dataset.sw}"]) .own`).forEach((x) => x.classList.toggle("on", x === b));
      if (window.czTheme) window.czTheme.pageColour(body, b.dataset.sw === "c2" ? 2 : 1, b.dataset.c || "");
      touch();
      draft();
    });
    body.querySelectorAll("input[data-own]").forEach((x) => x.addEventListener("input", () => {
      const own = x.closest(".own");
      own.style.setProperty("--c", x.value);
      own.parentNode.querySelectorAll(".cz-dot").forEach((d) => d.classList.toggle("on", d === own));
      if (window.czTheme) window.czTheme.pageColour(body, x.dataset.own === "c2" ? 2 : 1, x.value);
      draft();
    }));
    const more = $("cz-more");
    if (more) more.onclick = () => {
      const next = [...body.querySelectorAll("#cz-links > div[hidden]")][0];
      if (next) { next.hidden = false; next.querySelector("select").focus(); }
      if (!body.querySelector("#cz-links > div[hidden]")) more.hidden = true;
    };
    $("cz-pic").onchange = (e) => e.target.files[0] && picture(e.target.files[0]);
    const px = $("cz-pic-x");
    if (px) px.onclick = async () => { const r = await call("POST", "/profile/avatar", { remove: true }); if (r.no) say(r.no, true); else await refresh("Picture removed"); };
    // uploads and Remove are caught on the form itself: the Look section draws its box pictures again after a change
    if (!body.dataset.wired) {
      body.dataset.wired = "1";
      body.addEventListener("change", (e) => { const x = e.target; if (x.dataset && x.dataset.up && x.files && x.files[0]) upPicked(x.dataset.up, x.files[0]); });
      body.addEventListener("click", (e) => { const b = e.target.closest && e.target.closest("button[data-rm]"); if (b) remove(b.dataset.rm); });
    }
    body.querySelectorAll("button[data-from]").forEach((b) => b.onclick = () => maker(b.dataset.from));
  }

  const colorOf = (name) => {
    const on = $("cz-body").querySelector(`.cz-sw .on[data-sw="${name}"], .cz-sw .own.on:has([data-own="${name}"])`);
    if (!on) return null;
    return on.classList.contains("own") ? on.querySelector("input").value : on.dataset.c;
  };

  /// everything the form says, as it is sent: { prof, lk }
  function form() {
    const body = $("cz-body"), p = me.profile, sel = body.querySelector("#cz-feat .cz-clip.on");
    const order = [...body.querySelectorAll("#cz-order li")].map((li) => li.dataset.k);
    const off = [...body.querySelectorAll("#cz-order li")].filter((li) => !li.querySelector("input").checked).map((li) => li.dataset.k);
    // name, @name, text, colours and ring live with the profile itself
    const prof = { handle: $("cz-handle").value.trim().replace(/^@/, "").toLowerCase(), name: $("cz-name").value.trim(), bio: $("cz-bio").value, color: colorOf("c1") || p.color };
    if (pro) { const c2 = colorOf("c2"); prof.color2 = c2 === null ? p.color2 || "" : c2; }
    // the ring and the name gradient are part of the theme now; the server keeps Echo's own settings in step with it
    const lk = { featured: sel ? sel.dataset.id : "", order, off, note: { title: $("cz-nt-t").value.trim(), text: $("cz-nt").value }, favgame: $("cz-fav").value, song: { link: $("cz-song").value.trim(), title: $("cz-song-t").value.trim() }, wall: (document.querySelector('input[name="cz-wall"]:checked') || {}).value, ...(window.czTheme && look.theme_fields ? { theme: window.czTheme.value() } : {}) };
    if (pro) {
      lk.moments = [0, 1, 2, 3].map((i) => ({ id: body.querySelector(`[data-mi="${i}"]`).value, label: body.querySelector(`[data-ml="${i}"]`).value })).filter((m) => m.id);
      lk.setup = Object.fromEntries([...body.querySelectorAll("[data-su]")].map((x) => [x.dataset.su, x.value.trim()]));
      lk.about = { links: [0, 1, 2, 3, 4, 5].map((i) => ({ k: body.querySelector(`[data-lk="${i}"]`).value, v: body.querySelector(`[data-lv="${i}"]`).value.trim() })).filter((l) => l.k && l.v) };
    }
    return { prof, lk };
  }

  async function save() {
    const { prof, lk } = form();
    say("Saving…");
    const r1 = await call("POST", "/profile", prof);
    if (r1.no) { say(r1.no, true); return; }
    base = "";   // half of it is saved from here on: nothing in the form is "as before" until the rest is too
    const r2 = await call("POST", "/profile/look", lk);
    if (r2.no) { say(r2.no, true); return; }
    dirty = false;
    await refresh(!pro && window.czTry.used(lk.theme) ? "Saved. The Premium parts show once you have Echo Premium" : "Saved");
  }

  async function send(kind, blob, type) {
    say("Uploading…");
    const r = await call("POST", `/profile/media?kind=${kind}`, null, new Blob([blob], { type }));
    if (r.no) { say(r.no, true); return false; }
    return true;
  }
  async function remove(kind) {
    const r = await call("POST", `/profile/media?kind=${kind}&remove=1`, {});
    if (r.no) { say(r.no, true); return; }
    await refresh("Removed");
  }
  // The browser may show its own copy of the page for a minute, and "back" brings the page back as it was: the copy is fetched anew,
  // and the mark tells a page that comes back to load again (profile.js). 22 Dec 2026: a new featured clip only came with F5.
  async function renew() {
    try { localStorage.setItem("echo_page_saved", String(Date.now())); } catch { /* private window: the copy below is enough */ }
    if (me && me.profile) await fetch(`/u/${me.profile.handle}`, { cache: "reload" }).then((r) => r.text()).catch(() => {});
  }
  async function refresh(msg) {
    const r = await call("GET", "/profile/me");
    if (!r.no) { me = r.x; look = me.look || {}; }
    if (!dirty) draw();
    await renew();
    say(dirty ? `${msg} · other changes not saved yet` : msg);
    preview();
  }

  // the profile picture: the middle square, 400 px, JPEG (the server keeps JPEGs up to 300 KB)
  async function picture(file) {
    try {
      const img = await createImageBitmap(file), side = Math.min(img.width, img.height);
      const cv = document.createElement("canvas"); cv.width = cv.height = 400;
      cv.getContext("2d").drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, 400, 400);
      let b64 = "";
      for (const q of [0.88, 0.8, 0.7, 0.6]) {
        b64 = cv.toDataURL("image/jpeg", q).split(",")[1];
        if (b64.length * 0.75 < 290_000) break;
      }
      say("Uploading…");
      const r = await call("POST", "/profile/avatar", { img: b64 });
      if (r.no) { say(r.no, true); return; }
      await refresh("Picture saved");
    } catch { say("That picture couldn't be read", true); }
  }

  // a picture from the PC: at most 1920 px wide (banner 2400), WebP, so it fits under the size limit
  async function upPicked(kind, file) {
    if (kind === "bg" && /^video\/(webm|mp4)$/.test(file.type)) {
      if (file.size > 8_000_000) { say("That video is too big - up to 8 MB. A short loop of 6-10 seconds fits.", true); return; }
      if (await send("bg", file, file.type)) await refresh("Background saved");
      return;
    }
    // the name card: a GIF or a short video goes up as it is, a picture is made smaller below
    if (kind === "ncard" && /^(video\/(webm|mp4)|image\/gif)$/.test(file.type)) {
      if (file.size > 1_300_000) { say("That's too big for the name card - up to 1.3 MB. Try From a clip: it makes a 4-second loop that fits.", true); return; }
      if (await send("ncard", file, file.type)) await refresh("Name card saved");
      return;
    }
    if (kind === "song") {
      if (file.size > 15_000_000) { say("That song is too big - up to 15 MB. An MP3 fits easily.", true); return; }
      if (await send("song", file, file.type || "audio/mpeg")) await refresh("Song saved");
      return;
    }
    if (kind === "av") {
      if (file.size > 1_300_000) { say("That GIF is too big - up to 1.3 MB", true); return; }
      if (await send("av", file, file.type || "image/gif")) await refresh("Moving picture saved");
      return;
    }
    try {
      const box = kind.startsWith("bp-"), img = await createImageBitmap(file), max = kind === "banner" ? 2400 : box || kind === "ncard" ? 1200 : 2560, k = Math.min(1, max / img.width);
      const cv = document.createElement("canvas");
      cv.width = Math.round(img.width * k); cv.height = Math.round(img.height * k);
      cv.getContext("2d").drawImage(img, 0, 0, cv.width, cv.height);
      const blob = await webp(cv, kind === "banner" ? 880_000 : box || kind === "ncard" ? 600_000 : 1_500_000);
      if (await send(kind, blob, "image/webp")) (kind === "banner" && await strip(cv)), await refresh({ banner: "Banner saved", card: "Name card saved" }[kind] || (box ? "Box picture saved" : "Background saved"));
    } catch { say("That picture couldn't be read", true); }
  }
  /// the banner cut to the strip the card of my links has in Discord; the same part of it as on the page. Quiet: without one
  /// the card shows my colours
  async function strip(src) {
    try {
      const cv = document.createElement("canvas"), W = (cv.width = 1132), H = (cv.height = 220), k = Math.max(W / src.width, H / src.height);
      cv.getContext("2d").drawImage(src, (W - src.width * k) / 2, (H - src.height * k) * 0.35, src.width * k, src.height * k);
      const b = await webp(cv, 280_000);
      await call("POST", "/profile/media?kind=strip", null, b);
    } catch { /* no strip */ }
  }
  /// WebP that fits under `max` bytes (lower quality until it does)
  async function webp(cv, max) {
    for (const q of [0.86, 0.78, 0.68, 0.56, 0.45]) {
      const b = await new Promise((ok) => cv.toBlob(ok, "image/webp", q));
      if (b && b.size <= max) return b;
    }
    throw new Error("too big");
  }

  // a loop or a frame from one of my clips: pick the clip, slide to where it starts (the part plays on repeat), then it's
  // recorded here in real time
  function maker(kind) {
    const box = $("cz-maker"), frame = kind === "banner";
    const what = { bg: "Background loop", banner: "Banner picture", av: "Moving picture", ncard: "Name card loop" }[kind];
    box.hidden = false;
    box.innerHTML = `<div class="cz-mk"><div class="cz-mkh"><h3>${what}</h3><button class="cz-b ghost small" type="button" id="mk-x">Close</button></div>
      <select id="mk-clip" aria-label="Clip">${clips.map((c) => `<option value="${esc(c.id)}">${esc(c.title)}</option>`).join("")}</select>
      <div class="cz-mkv${kind === "av" ? " sq" : ""}"><video id="mk-v" muted playsinline preload="auto"></video></div>
      <div class="cz-mkr"><input class="rng" type="range" id="mk-at" min="0" max="0" step="0.1" value="0" aria-label="${frame ? "Picture" : "Start"}"><span id="mk-t">0:00</span></div>
      ${kind === "bg" ? `<div class="cz-seg" role="radiogroup" aria-label="Length">${[6, 8, 10].map((n) => `<label><input type="radio" name="mk-len" value="${n}"${n === 8 ? " checked" : ""}><span>${n} s</span></label>`).join("")}</div>` : ""}
      <p class="cz-fine">${frame ? "Slide to the picture you want." : kind === "av" ? "Slide to where the 3 seconds start. The middle square of the picture is used." : kind === "ncard" ? "Slide to where the 4 seconds start. It plays on repeat at the top of your name card." : "Slide to where the loop starts. It plays on repeat, the way it will look."}</p>
      <div class="cz-acts"><button class="cz-b primary" type="button" id="mk-go">${frame ? "Use this picture" : "Make the loop"}</button></div></div>`;
    box.scrollIntoView({ behavior: "smooth", block: "nearest" });
    const v = $("mk-v"), sel = $("mk-clip"), at = $("mk-at");
    const len = () => (frame ? 0 : kind === "av" ? 3 : kind === "ncard" ? 4 : Number((box.querySelector('input[name="mk-len"]:checked') || { value: 8 }).value));
    let busy = false;
    const span = () => { at.max = String(Math.max(0, (v.duration || 0) - len())); at.style.setProperty("--v", +at.max > 0 ? (at.value / at.max).toFixed(3) : 0); $("mk-t").textContent = frame ? fmt(+at.value) : `${fmt(+at.value)} – ${fmt(Math.min(v.duration || 0, +at.value + len()))}`; };
    const show = () => { v.currentTime = +at.value; span(); if (!frame && !busy) v.play().catch(() => {}); };
    // the chosen part plays on repeat
    v.addEventListener("timeupdate", () => { if (!frame && !busy && v.currentTime >= +at.value + len()) v.currentTime = +at.value; });
    v.addEventListener("loadedmetadata", () => { at.value = "0"; span(); show(); });
    sel.onchange = () => { v.src = `/s/${sel.value}.mp4`; };
    at.oninput = show;
    box.querySelectorAll('input[name="mk-len"]').forEach((x) => x.onchange = () => { if (+at.value > +at.max) at.value = at.max; show(); });
    sel.onchange();
    $("mk-x").onclick = () => { v.pause(); v.removeAttribute("src"); box.hidden = true; box.innerHTML = ""; };
    $("mk-go").onclick = async () => {
      const go = $("mk-go");
      go.disabled = true; busy = true;
      try {
        v.pause(); v.currentTime = +at.value;
        await new Promise((ok) => v.addEventListener("seeked", ok, { once: true }));
        if (frame) {
          const cv = document.createElement("canvas");
          cv.width = Math.min(2400, v.videoWidth); cv.height = Math.round(cv.width * v.videoHeight / v.videoWidth);
          cv.getContext("2d").drawImage(v, 0, 0, cv.width, cv.height);
          if (await send("banner", await webp(cv, 880_000), "image/webp")) { await strip(cv); $("mk-x").click(); await refresh("Banner saved"); }
          return;
        }
        if (kind === "bg") {
          // its still picture (phones and reduced motion show this), from where the loop starts
          const cv = document.createElement("canvas"); cv.width = 1280; cv.height = Math.round(1280 * v.videoHeight / v.videoWidth);
          cv.getContext("2d").drawImage(v, 0, 0, cv.width, cv.height);
          if (!(await send("bgstill", await webp(cv, 600_000), "image/webp"))) return;
        }
        const loop = await record(v, kind === "av", len(), (s) => say(`Recording… ${s} s`), kind === "ncard" ? 640 : 1280);
        if (await send(kind, loop.blob, loop.type)) { $("mk-x").click(); await refresh({ bg: "Background saved", ncard: "Name card saved" }[kind] || "Moving picture saved"); }
      } catch (e) { say(e && e.message === "too big" ? "That came out too big - try a shorter loop" : "That didn't work in this browser. Try Chrome, Edge or Firefox.", true); }
      finally { busy = false; const g = $("mk-go"); if (g) g.disabled = false; }
    };
  }
  /// plays `v` from where it stands and records `secs` seconds of its picture (no sound) through a canvas
  async function record(v, square, secs, tick, wide = 1280) {
    const type = ["video/webm;codecs=vp9", "video/webm;codecs=vp8", "video/webm", "video/mp4"].find((t) => window.MediaRecorder && MediaRecorder.isTypeSupported(t));
    if (!type) throw new Error("no recorder");
    const w = square ? 320 : wide, h = square ? 320 : Math.round(wide * v.videoHeight / v.videoWidth);
    const cv = document.createElement("canvas"); cv.width = w; cv.height = h;
    const g = cv.getContext("2d"), side = Math.min(v.videoWidth, v.videoHeight);
    const draw = () => square ? g.drawImage(v, (v.videoWidth - side) / 2, (v.videoHeight - side) / 2, side, side, 0, 0, w, h) : g.drawImage(v, 0, 0, w, h);
    // too close to the end for the whole length: start earlier, so the loop never ends on a frozen picture
    if (v.duration - v.currentTime < secs && v.currentTime > 0) {
      v.currentTime = Math.max(0, v.duration - secs);
      await new Promise((ok) => v.addEventListener("seeked", ok, { once: true }));
    }
    const len = Math.max(1, Math.min(secs, v.duration - v.currentTime));
    const start = v.currentTime, rec = new MediaRecorder(cv.captureStream(30), { mimeType: type, videoBitsPerSecond: square ? 900_000 : wide < 1280 ? 1_400_000 : 2_400_000 });
    const parts = [];
    rec.ondataavailable = (e) => e.data.size && parts.push(e.data);
    const done = new Promise((ok) => (rec.onstop = ok));
    draw(); rec.start(500); await v.play();
    let raf = 0;
    const frame = () => { draw(); raf = requestAnimationFrame(frame); };
    frame();
    // stops after the length, or when a short clip runs out first
    await new Promise((ok) => {
      let left = Math.ceil(len);
      tick(left);
      const iv = setInterval(() => left > 1 && tick(--left), 1000);
      const end = () => { clearInterval(iv); clearTimeout(to); v.removeEventListener("ended", end); ok(); };
      const to = setTimeout(end, len * 1000);
      v.addEventListener("ended", end);
    });
    rec.stop(); v.pause(); cancelAnimationFrame(raf);
    await done;
    const blob = new Blob(parts, { type: type.split(";")[0] });
    if (blob.size > (square ? 1_300_000 : 8_000_000)) throw new Error("too big");
    return { blob, type: type.split(";")[0], start };
  }

  $("cz-save").onclick = save;
  // back to what's saved: the form is drawn again from the server's copy
  $("cz-undo").onclick = () => { dirty = false; draw(); preview(); bar(false); };
  addEventListener("beforeunload", (e) => { if (dirty) { e.preventDefault(); e.returnValue = ""; } });
  addEventListener("resize", () => { const pv = $("cz-pv"); if (pv && pv.hidden === matchMedia("(min-width: 1240px)").matches) preview(); });
  load();
})();
