// echoclip.link/settings: the signed-in account. Account (email + Change email, plan, Discord, sign out elsewhere, delete), Privacy
// (found in search, numbers on the page, who can comment on clips and write on the wall), the people I blocked, and
// everything the account has as one file. The server side is src/settings.js.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  let token = "";
  try { token = localStorage.getItem(KEY) || ""; } catch { /* private window */ }
  const back = () => location.replace("/signin?next=" + encodeURIComponent("/settings" + location.search));
  if (!token) { back(); return; }
  const call = async (method, path, b) => {
    try {
      const r = await fetch(path, { method, headers: { authorization: "Bearer " + token, "content-type": "application/json" }, body: b ? JSON.stringify(b) : undefined });
      if (r.status === 401) { try { localStorage.removeItem(KEY); } catch { /* fine */ } back(); return { no: "Signed out" }; }
      const x = await r.json().catch(() => ({}));
      return r.ok ? { x } : { no: x.error || "That didn't work. Try again in a moment." };
    } catch { return { no: "Couldn't reach echoclip.link. Try again in a moment." }; }
  };
  let hideT = 0;
  const say = (t, bad) => { clearTimeout(hideT); const m = $("cz-msg"); m.textContent = t; m.classList.toggle("bad", !!bad); $("cz-bar").hidden = false; hideT = setTimeout(() => { $("cz-bar").hidden = true; }, bad ? 5000 : 2200); };
  const ask = (title, html, buttons) => (window.echoAsk ? window.echoAsk(title, html, buttons) : Promise.resolve(confirm(title) ? buttons.length - 1 : -1));
  const MODES = [["all", "Everyone"], ["follow", "People I follow"], ["off", "Nobody"]];
  const gb = (b) => `${Math.round((b || 0) / 1e9)} GB`;
  let s = null;

  const seg = (name, label, now) => `<div class="cz-seg" role="radiogroup" aria-label="${esc(label)}">${MODES.map(([k, n]) =>
    `<label><input type="radio" name="${name}" value="${k}"${now === k ? " checked" : ""}><span>${n}</span></label>`).join("")}</div>`;
  const tog = (id, label, on) => `<label class="cz-tog"><input type="checkbox" id="${id}"${on ? " checked" : ""}><i></i>${esc(label)}</label>`;

  function draw() {
    const m = s.me, p = s.profile;
    const plan = m.plan === "free" ? `Free, ${gb(m.quota)} in Echo Cloud` : `Echo Premium, ${gb(m.quota)} in Echo Cloud${m.ends ? ` until ${new Date(m.ends * 1000).toLocaleDateString()}` : ""}`;
    $("st-lead").textContent = `Signed in as ${m.email}.`;
    $("st-body").innerHTML = `
<section class="cz-sec"><h2>Account</h2>
  <dl class="st-dl"><dt>Email</dt><dd>${esc(m.email)}${m.email ? `<button class="st-edit" type="button" id="st-email">Change</button>` : ""}</dd><dt>Plan</dt><dd>${esc(plan)}</dd></dl>
  ${s.paying ? `<p class="cz-fine">A new email here doesn't change the one Polar sends your receipts to - change that under Change or cancel plan.</p>` : ""}
  <div class="st-row">${s.paying ? `<button class="cz-b" type="button" id="st-manage">Change or cancel plan</button>` : `<button class="cz-b${m.plan === "free" ? " primary" : ""}" type="button" id="st-plans">${m.plan === "free" ? "Get more space" : m.gift ? "Buy a bigger plan" : "Choose a paid plan"}</button>`}<a class="st-more" href="/pricing">What each plan gives</a></div>
  <p class="cz-fine">${s.paying ? "Opens your subscription with Polar, who handle the payments: a bigger or smaller plan, monthly or yearly, your card, or cancel."
    : m.gift ? `Echo gave you this plan, so there's nothing to pay${m.until ? ` until ${new Date(m.until * 1000).toLocaleDateString()}` : ""}. A plan you buy takes its place. Pay by card with Polar, who handle the payments.` : "Pay by card with Polar, who handle the payments. Cancel any time."}</p>
  <div id="st-planlist" hidden></div></section>
<section class="cz-sec" id="st-dc-sec"><h2>Discord</h2>${s.discord
    ? `<p class="cz-fine">Linked as <b>${esc(s.discord)}</b>. You can sign in with Discord, and your roles in the Echo Discord show as badges on your page. Your Discord name is never shown on your page.</p><div class="st-row"><button class="cz-b ghost" type="button" id="st-dc-x">Unlink Discord</button></div>`
    : `<p class="cz-fine">Link Discord to sign in with it and get your Echo Discord roles as badges on your page. Your Discord name is never shown on your page.</p><div class="st-row"><button class="cz-b" type="button" id="st-dc">Link Discord</button></div><div id="st-dc-code"></div>`}</section>
<section class="cz-sec"><h2>Signed in</h2>
  <p class="cz-fine">${s.others ? `Echo or a browser is signed in to this account in ${s.others} other place${s.others === 1 ? "" : "s"}.` : "Only here."} Signing out elsewhere also signs out Echo Cloud in Echo: sign in there again with your email or Discord.</p>
  <div class="st-row"><button class="cz-b ghost" type="button" id="st-out"${s.others ? "" : " disabled"}>Sign out everywhere else</button></div></section>
<section class="cz-sec"><h2>Privacy</h2>${p ? `
  <div class="st-opt">${tog("st-listed", "Show me in Community search and the weekly top list", p.listed)}<p class="cz-fine">Off: people find your page only through its link, and search engines leave it out. Clips you make public still show on the Community page.</p></div>
  <div class="st-opt">${tog("st-counts", "Show followers and views on my page", p.counts)}</div>
  <div class="st-opt">${tog("st-follows", "Show me in follower lists", p.follows)}<p class="cz-fine">On: your profile is named in the follower list of every page you follow. Off: you're only counted there.</p></div>
  <div class="st-opt"><p class="st-q">Who can comment on my clips</p>${seg("st-clips", "Who can comment on my clips", p.clips)}<p class="cz-fine">Nobody turns comments off on every clip. You can still turn them off for one clip on its page.</p></div>
  <div class="st-opt"><p class="st-q">Who can write on my wall</p>${seg("st-wall", "Who can write on my wall", p.wall)}<p class="cz-fine">The wall is the comments at the bottom of <a href="/u/${esc(p.handle)}">your page</a>.</p></div>`
    : `<p class="cz-fine">You don't have a profile, so nobody can find you or write to you. <a href="/customize">Make a profile</a></p>`}</section>
<section class="cz-sec"><h2>Blocked people</h2>
  <p class="cz-fine">Someone you block can't follow you, like or comment on your clips, or write on your wall, and what they wrote there is hidden. Block someone from the menu on their page or on their comment.</p>
  ${s.blocks.length ? `<ul class="st-blocks">${s.blocks.map((b) => `<li><a href="/u/${esc(b.handle)}">${b.avatar ? `<img src="${esc(b.avatar)}" alt="">` : `<span class="st-av">${esc((b.name || "?")[0].toUpperCase())}</span>`}<span><b>${esc(b.name)}</b><small>@${esc(b.handle)}</small></span></a><button class="cz-b ghost small" type="button" data-unblock="${esc(b.handle)}">Unblock</button></li>`).join("")}</ul>` : `<p class="cz-fine st-none">Nobody.</p>`}</section>
<section class="cz-sec"><h2>Your data</h2>
  <p class="cz-fine">One file with your account, profile, share links, comments, likes, who you follow and who you blocked. Your clips themselves you download in Echo.</p>
  <div class="st-row"><button class="cz-b ghost" type="button" id="st-data">Download my data</button></div></section>
<section class="cz-sec st-danger"><h2>Delete account</h2>
  <p class="cz-fine">Deletes your clips in Echo Cloud, your share links, your profile and everything you wrote. It can't be undone. The clips on your PC stay.</p>
  <div class="st-row"><button class="cz-b ghost st-del" type="button" id="st-del">Delete my account</button></div></section>`;
    wire();
  }

  async function save(b, done) {
    const r = await call("POST", "/my/settings", b);
    if (r.no) { say(r.no, true); load(); return; }
    s.profile = { ...s.profile, ...r.x.profile };
    say(done || "Saved");
  }

  function wire() {
    const on = (id, f) => { const e = $(id); if (e) e.onclick = f; };
    const ch = (id, key) => { const e = $(id); if (e) e.onchange = () => save({ [key]: e.checked }); };
    ch("st-listed", "listed");
    ch("st-counts", "counts");
    ch("st-follows", "follows");
    document.querySelectorAll('input[name="st-clips"]').forEach((e) => e.onchange = () => save({ clips: e.value }));
    document.querySelectorAll('input[name="st-wall"]').forEach((e) => e.onchange = () => save({ wall: e.value }));
    on("st-dc", linkDiscord);
    on("st-dc-x", async () => {
      if (await ask("Unlink Discord?", "You can't sign in with Discord after this, and the badges from your Discord roles go.", ["Cancel", "Unlink"]) !== 1) return;
      const r = await call("POST", "/discord/unlink");
      if (r.no) say(r.no, true); else { say("Discord unlinked"); load(); }
    });
    on("st-out", async () => {
      if (await ask("Sign out everywhere else?", "Every other browser and Echo on your PCs have to sign in again. You stay signed in here.", ["Cancel", "Sign out"]) !== 1) return;
      const r = await call("POST", "/my/signout-others");
      if (r.no) say(r.no, true); else { say(`Signed out in ${r.x.gone} place${r.x.gone === 1 ? "" : "s"}`); load(); }
    });
    document.querySelectorAll("[data-unblock]").forEach((b) => b.onclick = async () => {
      b.disabled = true;
      const r = await call("POST", "/block", { handle: b.dataset.unblock, on: false });
      if (r.no) { b.disabled = false; say(r.no, true); } else { say(`@${b.dataset.unblock} unblocked`); load(); }
    });
    on("st-manage", manage);
    on("st-plans", plansList);
    on("st-data", download);
    on("st-email", changeEmail);
    on("st-del", remove);
  }

  // one click through Discord's own "allow Echo?" page; a /link code for the Echo Discord when that isn't on
  async function linkDiscord() {
    // the way back has to come to this tab (discordauth.js): a random value it keeps, the server gets it too
    const b = new Uint8Array(16);
    crypto.getRandomValues(b);
    const bind = [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
    let kept = true;
    try { sessionStorage.setItem("echo_dauth", bind); } catch { kept = false; }
    const r = kept ? await call("POST", "/auth/discord/link", { bind }) : { no: "storage" };
    if (!r.no && r.x.url) { location.href = r.x.url; return; }
    const c = await call("POST", "/discord/link");
    if (c.no) { say(c.no, true); return; }
    const box = $("st-dc-code");
    box.innerHTML = `<p class="cz-fine">In the Echo Discord, type this (good for ${c.x.minutes || 10} minutes):</p>
      <div class="st-row"><code class="st-code">/link ${esc(c.x.code)}</code><button class="cz-b ghost" type="button" id="st-dc-copy">Copy</button>
      <a class="cz-b ghost" href="https://discord.gg/JPVewEfUQs" target="_blank" rel="noopener">Open the Echo Discord</a></div>`;
    $("st-dc-copy").onclick = () => navigator.clipboard?.writeText(`/link ${c.x.code}`).then(() => say("Copied"), () => {});
    const until = Date.now() + 10 * 60e3;
    const look = async () => {
      if (Date.now() > until || !$("st-dc-code")) return;
      if (document.hidden) { setTimeout(look, 4000); return; }
      const a = await call("GET", "/my/settings");
      if (!a.no && a.x.discord) { s = a.x; draw(); say("Discord linked"); return; }
      setTimeout(look, 4000);
    };
    setTimeout(look, 4000);
  }

  // a paying account: Polar's own page for switching size or interval, the card, or cancelling
  async function manage() {
    const b = $("st-manage");
    b.disabled = true;
    const r = await call("POST", "/portal");
    b.disabled = false;
    if (r.no) { say(r.no, true); return; }
    location.href = r.x.url;
  }

  // free or a plan given by hand: the plans with their live prices, monthly or yearly; one click goes to Polar's checkout
  let interval = "month";
  async function plansList() {
    const box = $("st-planlist");
    if (!box.hidden) { box.hidden = true; return; }
    box.hidden = false;
    box.innerHTML = `<p class="cz-fine">Loading the plans…</p>`;
    const r = await fetch("/plans").then((x) => (x.ok ? x.json() : null)).catch(() => null);
    const list = (r && r.plans) || [];
    if (!list.length) { box.innerHTML = `<p class="cz-fine bad">Couldn't load the plans. Try again in a moment.</p>`; return; }
    const money = (v, c) => { try { return new Intl.NumberFormat(document.documentElement.lang || "en", { style: "currency", currency: c }).format(v); } catch { return `${v} ${c}`; } };
    const size = (g) => (g >= 1000 ? `${g / 1000} TB` : `${g} GB`);
    // the size you have now in GB (0 = free); quota is in bytes, counted 1000 or 1024 to a GB
    const q = s.me.plan === "free" ? 0 : Number(s.me.quota) || 0, near = (g) => Math.min(Math.abs(q - g * 1e9), Math.abs(q - g * 2 ** 30)) < g * 1e9 * 0.05;
    const mine = q ? (list.find((p) => near(p.gb)) || { gb: Math.round(q / 1e9) }).gb : 0;
    const m = s.me;
    const drawList = () => {
      const now = list.filter((p) => p.interval === interval);
      box.innerHTML = `<div class="cz-seg" role="radiogroup" aria-label="How often you pay">${[["month", "Monthly"], ["year", "Yearly"]].map(([k, n]) =>
        `<label><input type="radio" name="st-int" value="${k}"${interval === k ? " checked" : ""}><span>${n}</span></label>`).join("")}</div>
        <ul class="st-plans">${now.map((p) => {
          // 19 Dec 2026: the list knows the plan you have. Echo gave it: the same size or less is no use while it lasts for
          // good (one that ends on a day can be kept by buying it)
          const have = mine && Math.abs(p.gb - mine) < 1, less = mine && p.gb < mine - 1, no = m.gift && !m.until && (have || less);
          const tag = have ? '<i class="st-now">Your plan</i>' : "";
          const why = no ? (have ? "You have this size" : "Less than you have") : have && m.gift && m.until ? "Keep it after " + new Date(m.until * 1000).toLocaleDateString() : "";
          return `<li${no && !have ? ' class="st-off"' : ""}><span><b>${size(p.gb)}${tag}</b><small>${money(p.price, p.currency)} a ${interval === "year" ? "year" : "month"}${why ? " · " + why : ""}</small></span>${no ? "" : `<button class="cz-b small" type="button" data-buy="${esc(p.id)}">${have ? "Keep it" : less ? "Choose" : mine ? "Get more" : "Choose"}</button>`}</li>`;
        }).join("")}</ul>`;
      box.querySelectorAll('input[name="st-int"]').forEach((e) => e.onchange = () => { interval = e.value; drawList(); });
      box.querySelectorAll("[data-buy]").forEach((b) => b.onclick = async () => {
        b.disabled = true;
        const c = await call("POST", "/checkout", { product_id: b.dataset.buy });
        b.disabled = false;
        if (c.no) { say(c.no, true); return; }
        location.href = c.x.url;
      });
    };
    drawList();
  }

  async function download() {
    const b = $("st-data");
    b.disabled = true;
    try {
      const r = await fetch("/my/data", { headers: { authorization: "Bearer " + token } });
      if (!r.ok) throw new Error();
      const name = (/filename="([^"]+)"/.exec(r.headers.get("content-disposition") || "") || [])[1] || "echo-account.json";
      const a = document.createElement("a");
      a.href = URL.createObjectURL(await r.blob());
      a.download = name;
      document.body.append(a); a.click(); a.remove();
      setTimeout(() => URL.revokeObjectURL(a.href), 10000);
    } catch { say("That didn't work. Try again in a moment.", true); }
    b.disabled = false;
  }

  // Change email (7 Dec 2026): the new address gets a code; typed in here, the account moves to it and the old
  // address gets a note. Signed-in Echo apps and browsers stay signed in; Discord sign-in keeps working.
  async function changeEmail() {
    const bad = (t) => (t ? `<span class="st-bad">${esc(t)}</span>` : "");
    // step 1: the new address (a refused one asks again, with the reason and what was typed)
    let typed = "", why = "", sent = null;
    while (!sent) {
      const asked = ask("Change your email", `${bad(why)}A code goes to the new address. Your Echo apps stay signed in, and signing in with Discord keeps working.<span class="st-lab">Now</span><input class="st-confirm st-was" value="${esc(s.me.email)}" disabled aria-label="Your email now"><span class="st-lab">New</span><input class="st-confirm" id="st-newmail" type="email" autocomplete="email" spellcheck="false" placeholder="New email" aria-label="New email" value="${esc(typed)}">`, ["Cancel", "Send code"]);
      const field = $("st-newmail");
      if (field) { field.oninput = () => { typed = field.value; }; setTimeout(() => field.focus(), 0); }
      if (await asked !== 1) return;
      if (!typed.trim()) { why = "Type the new email first"; continue; }
      const r = await call("POST", "/my/email", { email: typed.trim() });
      if (r.no) why = r.no; else sent = r.x.email;
    }
    // step 2: the code from that mail; a wrong one asks again, expired / too many tries ends it
    let wrong = "";
    for (let i = 0; i < 5; i++) {
      let code = "";
      const asked = ask("Enter the code", `${bad(wrong)}We sent a 6-digit code to <b>${esc(sent)}</b>. It works for 15 minutes.<input class="st-confirm" id="st-code" inputmode="numeric" autocomplete="one-time-code" maxlength="7" placeholder="123456" aria-label="Code">`, ["Cancel", "Change email"]);
      const field = $("st-code");
      // 6 digits go ahead by themselves, like the sign-in page
      if (field) { field.oninput = () => { code = field.value; if (/^\d{6}$/.test(code.trim())) field.closest("dialog")?.querySelector("[data-i]:last-child")?.click(); }; setTimeout(() => field.focus(), 0); }
      if (await asked !== 1) return;
      const v = await call("POST", "/my/email/verify", { code });
      if (!v.no) { try { sessionStorage.removeItem("echo_site_me"); } catch { /* no storage */ } say("Email changed"); load(); return; }
      if (!/^Wrong code/.test(v.no)) { say(v.no, true); return; }
      wrong = v.no;
    }
  }

  async function remove() {
    const email = s.me.email;
    let typed = "";
    const asked = ask("Delete your account?", `Your clips in Echo Cloud, share links, profile and comments are deleted for good. Type <b>${esc(email)}</b> to confirm.<input class="st-confirm" id="st-confirm" autocomplete="off" spellcheck="false" aria-label="Your email address">`, ["Cancel", "Delete for good"]);
    const field = $("st-confirm");
    if (field) { field.oninput = () => { typed = field.value; }; setTimeout(() => field.focus(), 0); }
    if (await asked !== 1) return;
    if (typed.trim().toLowerCase() !== email.toLowerCase()) { say("The email didn't match, so nothing was deleted.", true); return; }
    say("Deleting…");
    // big accounts are deleted in rounds: the server says done when nothing is left
    for (let i = 0; i < 40; i++) {
      const r = await call("POST", "/account/delete", { confirm: typed.trim() });
      if (r.no) { say(r.no, true); return; }
      if (r.x.done) {
        try { localStorage.removeItem(KEY); sessionStorage.removeItem("echo_site_me"); } catch { /* fine */ }
        location.replace("/");
        return;
      }
    }
    say("Still deleting - open this page again in a minute.", true);
  }

  async function load() {
    const r = await call("GET", "/my/settings");
    if (r.no) { $("st-lead").textContent = r.no; return; }
    s = r.x;
    draw();
  }

  // Echo's "Link Discord" opens /settings?discord=go (once through /customize): straight on to Discord
  const go = new URLSearchParams(location.search).get("discord") === "go";
  if (go) history.replaceState(null, "", location.pathname);
  load().then(() => { if (go && $("st-dc")) { $("st-dc-sec").scrollIntoView({ block: "center" }); linkDiscord(); } });
})();
