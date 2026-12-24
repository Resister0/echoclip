// echoclip.link/invite: the own invite link, how many friends came, and for new accounts how far their own invite is or a field
// for the code of the friend who invited them.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let token = "";
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  const signin = () => location.replace("/signin?next=%2Finvite");
  // signed out: the page says what it is and has a button. It sent everybody to the sign-in page before they had read a word (23 Dec 2026)
  if (!token) {
    $("iv-lead").textContent = "You both get 1 GB of extra Echo Cloud space when your friend starts using Echo. You can earn up to 10 GB.";
    $("iv-link").innerHTML = '<p><a class="btn btn--primary" href="/signin?next=%2Finvite">Sign in</a></p>';
    $("iv-goal").hidden = $("iv").hidden = true;
    return;
  }
  const api = async (method, path, b) => {
    try {
      const r = await fetch(path, { method, headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: b ? JSON.stringify(b) : undefined });
      const x = await r.json().catch(() => ({}));
      if (r.status === 401) { try { localStorage.removeItem(KEY); } catch { /* fine */ } signin(); }
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment.", status: r.status, quiet: x.quiet };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  const friends = (n) => `${n} ${n === 1 ? "friend" : "friends"}`;
  const link = (v) => (v.url ? `<div class="iv-row"><input id="iv-url" readonly value="${esc(v.url)}" aria-label="Your invite link"><button class="btn btn--primary" type="button" id="iv-copy">Copy link</button></div>${v.me ? "" : `<p><a href="/customize">Make a profile and your friend sees who it's from.</a></p>`}`
    : `<p>${esc(v.paused || "That didn't work. Try again in a moment.")}</p>`);
  const medal = (b, more = "") => `<span class="${esc(b.cls)}${more}" style="--b:${esc(b.color)}"><span class="m">${b.pic ? `<img src="${esc(b.pic)}" alt="">` : `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${esc(b.icon)}"/></svg>`}</span></span>`;
  const face = (m) => `<i class="iv-me" data-raw style="background:${esc(m.color)}">${m.pic ? `<img src="${esc(m.pic)}" alt="">` : esc([...m.name][0].toUpperCase())}</i>`;
  // a ring with one piece per friend: filled = counted, faint = joined but doesn't count yet. Over 40 friends the pieces would be dots, so it's one line then
  const ring = (n, done, soon) => {
    const gap = n > 40 ? 0 : n > 12 ? 2.5 : 1.2, one = `${10 - gap} ${gap}`;
    const arc = (cls, k) => (k ? `<circle class="${cls}" cx="100" cy="100" r="94" pathLength="${n * 10}" stroke-dasharray="${gap ? `${Array(k).fill(one).join(" ")} 0` : k * 10} ${n * 10}"/>` : "");
    return `<svg class="iv-ring" viewBox="0 0 200 200" style="transform:rotate(${(gap * 18 / n - 90).toFixed(2)}deg)" aria-hidden="true">${arc("all", n)}${soon ? arc("soon", Math.min(n, done + soon)) : ""}${arc("got", Math.min(n, done))}</svg>`;
  };
  // the next badge, big. The badges are always in their own colours: the empty ring says it isn't mine yet
  const goal = (v) => {
    const l = v.badges || []; if (!l.length) return "";
    const next = l.find((b) => v.joined < b.n), b = next || l[l.length - 1];
    return `<div class="iv-big" style="--b:${esc(b.color)}">${ring(b.n, v.joined, next ? v.waiting : 0)}${medal(b, " shine")}</div>
      <h2>${esc(b.name)}</h2><p>${next ? `${friends(b.n - v.joined)} to go` : "All badges unlocked"}</p>${next && v.waiting ? `<p class="iv-soon">${v.waiting} on the way</p>` : ""}
      ${v.me ? `<div class="iv-as">${face(v.me)}<b data-raw>${esc(v.me.name)}</b>${medal(b)}</div><small>How it looks on your profile</small>` : ""}`;
  };
  const tick = `<i class="iv-ok"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg></i>`;
  // me, then every badge, one after the other: the line between them is filled up to where I am
  const road = (v) => {
    const l = v.badges || []; if (!l.length) return "";
    const part = (i) => { const from = i ? l[i - 1].n : 0; return v.joined >= l[i].n ? 1 : Math.max(0, (v.joined - from) / (l[i].n - from)); };
    // and faintly up to where I'll be once everybody on the way counts
    const soon = (i) => { const from = i ? l[i - 1].n : 0; return Math.min(1, Math.max(0, (v.joined + v.waiting - from) / (l[i].n - from))); };
    const at = l.findIndex((b) => v.joined < b.n);
    return `<ol class="iv-road" style="--n:${l.length + 1}"><li class="me"><span class="iv-at">${v.me ? face(v.me) : `<i class="iv-me"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 11.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z M5 20a7 7 0 0 1 14 0"/></svg></i>`}</span><span class="iv-t"><b>You</b><span>${v.joined ? `${v.joined} joined` : v.waiting ? `${v.waiting} on the way` : "Nobody joined yet"}</span></span></li>${l.map((b, i) => {
      const has = v.joined >= b.n;
      return `<li style="--p:${part(i)};--q:${soon(i)}"><span class="iv-at">${medal(b)}${has ? tick : ""}</span><span class="iv-t"><b>${esc(b.name)}</b><span>${friends(b.n)}</span><em${has ? ' class="on"' : i === at ? ' class="next"' : ""}>${has ? "Unlocked" : `${b.n - v.joined} to go`}</em></span></li>`; }).join("")}</ol>`;
  };
  const HELD = `<p>We can't count friends from the same home automatically. Write to us if this one should count.</p><p><a href="mailto:support@echoclip.link">support@echoclip.link</a></p>`;
  // friends who joined but don't count yet: how many and what is still missing, never who (the privacy page says so)
  const PAL = `<i><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 11.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z M5 20a7 7 0 0 1 14 0"/></svg></i>`;
  const way = (v) => (v.waiting ? `<div class="iv-way"><span class="iv-pals">${PAL.repeat(Math.min(5, v.waiting))}</span><div><h3>${v.waiting === 1 ? "1 friend is on the way" : `${v.waiting} friends are on the way`}</h3>
      <p>A friend counts after using Echo for a few days while signed in and sharing a clip or saving one to Echo Cloud.</p></div></div>` : "");
  const count = (v) => `<div class="iv-box"><div class="iv-hd"><h2>${(v.badges || []).length ? "Badges" : "Extra space"}</h2><p><b>${v.extra} of ${v.max} GB extra space</b></p></div>
      ${v.held ? `<p>Not counted: ${v.held}</p>${HELD}` : ""}${way(v)}${road(v)}</div>`;
  const own = (v) => { const m = v.mine; return `<div class="iv-box"><h2>${m.by ? `${esc(m.by)} invited you` : "You were invited"}</h2><p>You both get ${v.each} GB once you've done these two things.</p>
      <ul class="iv-steps"><li${m.used ? ' class="on"' : ""}><span>Use Echo for a few days while signed in</span> <em>${m.used ? "Done" : "Not yet"}</em></li><li${m.clip ? ' class="on"' : ""}><span>Share a clip or save one to Echo Cloud</span> <em>${m.clip ? "Done" : "Not yet"}</em></li></ul>
      ${m.held ? HELD : ""}</div>`; };
  const ask = () => `<div class="iv-box iv-ask"><h2>Did someone invite you?</h2><p>Paste their link or code here.</p>
      <form class="iv-row" id="iv-form"><input id="iv-code" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="200" aria-label="Invite code or link"><button class="btn btn--primary">Add</button></form><p class="iv-no" id="iv-no" role="alert"></p></div>`;
  function draw(v) {
    if (!v.on) { $("iv-lead").textContent = "Invites are turned off right now. You keep the space you already have."; document.body.classList.add("iv-off"); return; }
    $("iv-lead").textContent = `You both get ${v.each} GB of extra Echo Cloud space when your friend starts using Echo. You can earn up to ${v.max} GB.`;
    const mine = v.mine ? own(v) : v.ask ? ask() : "";
    $("iv-link").innerHTML = link(v); $("iv-goal").innerHTML = goal(v); $("iv-goal").hidden = !(v.badges || []).length; $("iv").innerHTML = `${mine}${count(v)}`;
    const c = $("iv-copy");
    if (c) c.onclick = async () => {
      const f = $("iv-url"); let ok = true;
      try { await navigator.clipboard.writeText(f.value); } catch { f.select(); ok = document.execCommand("copy"); }
      // counted like the site's other buttons: only that somebody copied, not who
      if (ok) try { if (!/^(localhost|127\.)/.test(location.hostname)) navigator.sendBeacon("/hit", new Blob([JSON.stringify({ t: "click", k: "invite" })], { type: "text/plain" })); } catch { /* never mind */ }
      if (ok) { c.textContent = "Copied"; setTimeout(() => { c.textContent = "Copy link"; }, 1600); }
    };
    const form = $("iv-form");
    if (form) form.onsubmit = async (e) => {
      e.preventDefault();
      const code = $("iv-code").value.trim(); if (!code) return;
      const r = await api("POST", "/invite/take", { code });
      if (r.no) { $("iv-no").textContent = r.no; return; }
      load();
    };
  }
  async function load() {
    // a code this browser kept from a friend's page comes first, so the page shows it right away. Signed out meanwhile: it stays kept
    let kept = "";
    try { kept = localStorage.getItem("echo_invite") || ""; } catch { /* fine */ }
    if (kept) { const r = await api("POST", "/invite/take", { code: kept }); if (r.status === 401) return; if (!r.no || (r.status !== 429 && r.status < 500) || r.quiet) try { localStorage.removeItem("echo_invite"); } catch { /* fine */ } }
    const r = await api("GET", "/my/invites");
    if (r.no) { $("iv-lead").textContent = r.no; document.body.classList.add("iv-err"); return; }
    document.body.classList.remove("iv-err");
    draw(r.x);
  }
  load();
})();
