// echoclip.link/invite: the own invite link, how many friends came, and for new accounts how far their own invite is or a field
// for the code of the friend who invited them.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let token = "";
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  const signin = () => location.replace("/signin?next=%2Finvite");
  if (!token) { signin(); return; }
  const api = async (method, path, b) => {
    try {
      const r = await fetch(path, { method, headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: b ? JSON.stringify(b) : undefined });
      const x = await r.json().catch(() => ({}));
      if (r.status === 401) { try { localStorage.removeItem(KEY); } catch { /* fine */ } signin(); }
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment.", status: r.status, quiet: x.quiet };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  const friends = (n) => `${n} ${n === 1 ? "friend" : "friends"}`;
  const link = (v) => (v.url ? `<div><h2>Your link</h2><p>Send it to somebody you play with. The page they see has your name and picture.</p>
      <div class="iv-row"><input id="iv-url" readonly value="${esc(v.url)}" aria-label="Your invite link"><button class="btn btn--primary" type="button" id="iv-copy">Copy</button></div>
      <p>It counts once your friend has used Echo for a few days and has saved a clip to Echo Cloud or shared one. That can take a day to show up here.</p></div>`
    : `<div><h2>Your link</h2><p>An invite shows your name and picture, so it needs a profile first.</p><div class="iv-row"><a class="btn btn--primary" href="/customize">Make your profile</a></div></div>`);
  // the badges for bringing friends, one step after the other: the ones reached in colour, the line filled up to where I am
  const steps = (v) => {
    const l = v.badges || []; if (!l.length) return "";
    const at = l.filter((b) => v.joined >= b.n).length, next = l[at];
    const line = l.map((b, i) => { const from = i ? l[i - 1].n : 0; return Math.max(0, Math.min(1, (v.joined - from) / (b.n - from))); });
    return `<ol class="iv-tiers">${l.map((b, i) => `<li class="${i < at ? "on" : ""}" style="--p:${line[i]}"><span class="${esc(b.cls)}" style="--b:${esc(b.color)}"><span class="m">${b.pic ? `<img src="${esc(b.pic)}" alt="">` : `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${esc(b.icon)}"/></svg>`}</span></span><b>${esc(b.name)}</b><small>${friends(b.n)}</small></li>`).join("")}</ol>
      <p>${next ? `${friends(next.n - v.joined)} to go until ${esc(next.name)}.` : "You have the highest badge."} Your profile shows the highest one you have.</p>`;
  };
  const count = (v) => `<div><h2>${v.joined ? `${friends(v.joined)} joined` : "Nobody joined yet"}</h2><p>${v.waiting ? `${v.waiting} on the way. ` : ""}${v.extra >= v.max ? `You have all ${v.max} GB.` : `You have ${v.extra} of ${v.max} GB extra space.`}</p>
      <div class="iv-bar" role="img" aria-label="${v.extra} of ${v.max} GB"><i style="width:${Math.round(v.extra / v.max * 100)}%"></i></div>${v.held ? `<p>${friends(v.held)} didn't count yet. Only one friend per home counts by itself. Is that wrong? Write to <a href="mailto:support@echoclip.link">support@echoclip.link</a>.</p>` : ""}${steps(v)}</div>`;
  const own = (v) => { const m = v.mine; return `<div><h2>${m.by ? `${esc(m.by)} invited you` : "You were invited"}</h2><p>You both get ${v.each} GB when these are done:</p>
      <ul class="iv-steps"><li${m.used ? ' class="on"' : ""}>Use Echo for a few days, signed in</li><li${m.clip ? ' class="on"' : ""}>Save a clip to Echo Cloud or share one</li></ul>
      ${m.held ? '<p>Only one friend per home counts by itself, and this one looks like it is from the same home. Is that wrong? Write to <a href="mailto:support@echoclip.link">support@echoclip.link</a>.</p>' : ""}</div>`; };
  const ask = () => `<div><h2>Were you invited?</h2><p>Put in the code or the link your friend sent you.</p>
      <form class="iv-row" id="iv-form"><input id="iv-code" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="200" aria-label="Invite code or link"><button class="btn btn--primary">Add</button></form><p class="iv-no" id="iv-no" role="alert"></p></div>`;
  function draw(v) {
    if (!v.on) { $("iv-lead").textContent = "Invites are switched off right now. Space you already got stays."; $("iv").innerHTML = ""; return; }
    $("iv-lead").textContent = `When a friend starts using Echo with your link, you both get ${v.each}\u00a0GB more space in Echo Cloud, up to ${v.max}\u00a0GB each.`;
    const mine = v.mine ? own(v) : v.ask ? ask() : "";
    $("iv").innerHTML = `<div class="iv-col">${link(v)}</div><div class="iv-col">${mine}${count(v)}</div>`;
    const c = $("iv-copy");
    if (c) c.onclick = async () => {
      const f = $("iv-url"); let ok = true;
      try { await navigator.clipboard.writeText(f.value); } catch { f.select(); ok = document.execCommand("copy"); }
      if (ok) { c.textContent = "Copied"; setTimeout(() => { c.textContent = "Copy"; }, 1600); }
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
    // a code this browser kept from a friend's page comes first, so the page shows it right away
    let kept = "";
    try { kept = localStorage.getItem("echo_invite") || ""; } catch { /* fine */ }
    if (kept) { const r = await api("POST", "/invite/take", { code: kept }); if (!r.no || (r.status !== 429 && r.status < 500) || r.quiet) try { localStorage.removeItem("echo_invite"); } catch { /* fine */ } }
    const r = await api("GET", "/my/invites");
    if (r.no) { $("iv-lead").textContent = r.no; return; }
    draw(r.x);
  }
  load();
})();
