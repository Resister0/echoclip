// echoclip.link/mod, for people signed in on the site whose account is a moderator: reports, people, log, words.
import { esc, kit } from "/modkit.js";
const $ = (s, r = document) => r.querySelector(s);
const ago = (t) => { if (!t) return "-"; const d = Date.now() / 1000 - t; return d < 3600 ? Math.max(1, Math.round(d / 60)) + " min ago" : d < 86400 ? Math.round(d / 3600) + " h ago" : d < 172800 ? "yesterday" : Math.round(d / 86400) + " days ago"; };
const span = (s) => (!s ? "-" : s < 3600 ? Math.max(1, Math.round(s / 60)) + " min" : s < 172800 ? Math.round(s / 3600) + " h" : Math.round(s / 86400) + " days");
const clock = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
// signed in on /admin? that session works here too
let token = ""; try { token = localStorage.getItem("echo_site_token") || localStorage.getItem("echo_admin_token") || ""; } catch { /* private window */ }
let me = null, tab = "reports", filter = "all";
const session = { token, level: "" };
const { api, post, ACT } = kit(session);

const signIn = () => { location.href = "/signin?next=" + encodeURIComponent("/mod" + location.search); };
const no = (title, text) => { $("#app").innerHTML = `<div class="no"><h1>${esc(title)}</h1><p>${text}</p></div>`; };
async function load() {
  if (!token) return signIn();
  let r; try { r = await api("GET", "/mod/me"); } catch { return no("Moderation", "Couldn't reach echoclip.link. Try again in a moment."); }
  if (r.status === 401) { try { localStorage.removeItem("echo_site_token"); } catch { /* fine */ } return signIn(); }
  if (r.status === 403) return no("This page is for staff", `Your account isn't staff. <a href="/">Go to the home page</a>`);
  if (!r.ok) return no("Moderation", esc(r.x.error || "Error " + r.status));
  me = r.x; session.level = me.level;
  frame();
}
const full = () => me.level !== "helper";

// ----- the page -----
const TABS = () => [["reports", "Reports"], ["person", "People"], ["closed", "Handled"], ["log", "Log"]].concat(full() ? [["words", "Words and rules"]] : []);
function frame() {
  const n = me.open.length;
  $("#app").innerHTML = `<div class="top"><h1>Moderation</h1><span class="sub">${esc(me.name)}${me.staff ? `, Admin · <a href="/admin">your Admin page</a>` : me.level === "helper" ? ", helper" : ""}</span><span class="sp"></span><button id="re">Refresh</button></div>
    <nav class="tabs" role="tablist">${TABS().map(([k, t]) => `<button role="tab" data-t="${k}" aria-selected="${k === tab}">${t}${k === "reports" && n ? ` <b>${n}</b>` : ""}</button>`).join("")}</nav><div id="body"></div>`;
  $("#re").onclick = load;
  document.querySelectorAll(".tabs button").forEach((b) => b.onclick = () => { tab = b.dataset.t; frame(); });
  ({ reports, person: people, closed, log, words })[tab]();
}

function reportCard(o) {
  // #staff: opening a clip to check it adds no view (player.js)
  const link = esc(o.kind === "s" ? `/s/${o.target}#staff` : o.kind === "c" ? (o.wall ? `/u/${o.wall}#wall` : `/s/${o.on}#staff`) : o.kind === "a" ? `/a/${o.target}` : `/u/${o.target}`);
  const thumb = o.kind === "s" ? (o.thumb && !o.hidden ? `<img src="/s/${esc(o.target)}.jpg" alt="" loading="lazy">` : "") : o.avatar ? `<img class="av" src="/u/${esc(o.target)}/avatar.jpg?v=${o.avatar}" alt="">` : "";
  const name = o.kind === "s" ? `${esc(o.title || "Shared clip")}` : o.kind === "c" ? (o.wall ? `Comment on @${esc(o.wall)}'s wall` : `Comment under ${esc(o.clip || "a clip")}`) : o.kind === "a" ? `Album: ${esc(o.title || o.target)}` : `@${esc(o.target)}${o.title && o.title !== o.target ? ` (${esc(o.title)})` : ""}`;
  const facts = [o.kind === "s" ? (o.type === "image" ? "picture" : "clip") : o.kind === "c" ? "comment" : o.kind === "a" ? `album, ${o.holds || 0} clip${o.holds === 1 ? "" : "s"}` : "profile", ...(o.clips || []).map((c, i) => `<a href="/s/${esc(c)}#staff" target="_blank" rel="noopener">clip ${i + 1}</a>`), o.kind === "s" && clock(o.dur), o.kind === "s" && o.exists && `${o.views} view${o.views === 1 ? "" : "s"}`, o.by && `by <a href="#" data-p="@${esc(o.by)}">@${esc(o.by)}</a>`, `last report ${ago(o.last)}`].filter(Boolean).join(" · ");
  const mine = o.taken && o.taken === me.name;
  const acts = !o.exists ? `<button data-a="dismiss">Close</button>`
    : o.kind === "c" ? `${o.hidden ? `<button data-a="showc">Bring back</button>` : `<button class="danger" data-a="hidec">Hide comment</button>`}<button data-a="dismiss">Nothing wrong</button>`
    : o.kind === "s" ? `${o.hidden ? `<button data-a="restore">Bring back</button>` : `<button class="danger" data-a="hide">Hide link</button>`}${full() ? `<button data-a="rmshare">Remove for good</button>` : ""}<button data-a="dismiss">Nothing wrong</button>`
    : o.kind === "a" ? `${o.hidden ? `<button data-a="showa">Bring back</button>` : `<button class="danger" data-a="hidea">Take down</button>`}<button data-a="dismiss">Nothing wrong</button>`
    : `<button class="danger" data-a="clean">Clear parts</button>${full() ? `<button data-a="rename">Change @name</button><button data-a="rmprof">Remove profile</button>` : ""}<button data-a="dismiss">Nothing wrong</button>`;
  return `<div class="rep${o.urgent ? " urgent" : ""}" data-k="${o.kind}" data-t="${esc(o.target)}">
    <div class="pic">${thumb}</div><div class="in"><div class="hd"><span class="pill bad">${o.urgent ? "Urgent · " : ""}${o.n} report${o.n === 1 ? "" : "s"}</span><a href="${link}" target="_blank" rel="noopener">${name}</a>
      ${!o.exists ? `<span class="pill">gone</span>` : o.hidden ? `<span class="pill">hidden</span>` : ""}<span class="sp"></span>${o.taken && !mine ? `<span class="sub">${esc(o.taken)} looks at it</span>` : `<button class="quiet" data-a="take">${mine ? "Let go" : "I'll look at it"}</button>`}</div>
    <div class="sub">${facts}</div>${o.kind === "c" && o.title ? `<blockquote>${esc(o.title)}</blockquote>` : ""}${o.bio ? `<div class="sub">Text: ${esc(o.bio)}</div>` : ""}
    <ul>${o.items.map((i) => `<li><b>${esc(i.reason)}</b> · ${ago(i.created)}${i.details ? `<br>${esc(i.details)}` : ""}</li>`).join("")}</ul>
    <div class="act">${acts}${o.exists ? `<button data-a="person">Who is it?</button>` : ""}<span class="sub msg"></span></div></div></div>`;
}
function reports() {
  const w = me.week || {}, list = me.open.filter((o) => filter === "all" || (filter === "mine" ? o.taken === me.name : o.kind === filter));
  $("#body").innerHTML = `<div class="nums"><div><b>${w.reports || 0}</b>reports in 7 days</div><div><b>${w.done || 0}</b>handled</div><div><b>${w.fine || 0}</b>were fine</div><div><b>${span(w.wait)}</b>average wait</div></div>
    <div class="flt">${[["all", "All"], ["s", "Clips"], ["c", "Comments"], ["a", "Albums"], ["u", "Profiles"], ["mine", "Mine"]].map(([k, t]) => `<button aria-pressed="${k === filter}" data-f="${k}">${t}</button>`).join("")}</div>
    ${list.length ? list.map(reportCard).join("") : `<div class="tile sub">${me.open.length ? "Nothing in this list." : "No open reports."}</div>`}`;
  document.querySelectorAll("[data-f]").forEach((b) => b.onclick = () => { filter = b.dataset.f; reports(); });
  document.querySelectorAll("[data-p]").forEach((a) => a.onclick = (e) => { e.preventDefault(); show(a.dataset.p); });
  document.querySelectorAll(".rep button[data-a]").forEach((b) => b.onclick = async () => {
    const box = b.closest(".rep"), kind = box.dataset.k, target = box.dataset.t, a = b.dataset.a, out = $(".msg", box);
    const o = me.open.find((x) => x.kind === kind && x.target === target);
    if (a === "person") return show(kind === "s" ? `/s/${target}` : "@" + (kind === "c" || kind === "a" ? o.by : target));
    if (ACT[a]) return ACT[a](target, load);
    const r = a === "take" ? await post("/mod/take", { kind, target, on: o.taken !== me.name }) : await post("/mod/dismiss", { kind, target });
    if (r) out.textContent = r; else load();
  });
}

// ----- one person -----
let last = "";
function show(who) { last = who; tab = "person"; frame(); }
function people() {
  $("#body").innerHTML = `<form class="find"><input id="q" placeholder="@name, profile link or share link" value="${esc(last)}" autocomplete="off"><button class="go">Find</button></form><div id="who"></div>`;
  $(".find").onsubmit = (e) => { e.preventDefault(); last = $("#q").value.trim(); if (last) find(); };
  if (last) find(); else $("#q").focus();
}
async function find() {
  const box = $("#who"); if (!box) return;
  box.innerHTML = `<p class="sub">…</p>`;
  let r; try { r = await api("GET", "/mod/person?who=" + encodeURIComponent(last)); } catch { box.innerHTML = `<p class="err">Couldn't reach echoclip.link</p>`; return; }
  if (!r.ok) { box.innerHTML = `<p class="err">${esc(r.x.error || "Error " + r.status)}</p>`; return; }
  const p = r.x, who = p.handle || last, name = p.handle ? "@" + p.handle : "this account", s = p.suspended;
  const acts = [p.handle && ["clean", "Clear parts", 1], full() && (s ? ["lift", "Lift suspension"] : ["suspend", "Suspend", 1]), full() && ["warn", "Write to them"], full() && p.handle && ["nick", "Change name"], full() && p.handle && ["rename", "Change @name"], full() && p.handle && ["rmprof", "Remove profile", 1], me.level === "admin" && p.handle && ["role", p.role ? `Role: ${p.role === "helper" ? "helper" : p.role === "admin" ? "Admin" : "moderator"}` : "Make moderator"]].filter(Boolean);
  const list = (rows, empty) => (rows.length ? `<ul class="ln">${rows.join("")}</ul>` : `<p class="sub">${empty}</p>`);
  box.innerHTML = `${s ? `<div class="warn">Suspended ${s.until ? "until " + new Date(s.until * 1000).toLocaleDateString() : "for good"} by ${esc(s.who)}: ${esc(s.why)}${s.hide ? " (links and profile hidden)" : ""}</div>` : ""}
    <div class="who"><span class="face" style="background:${/^#[0-9a-f]{6}$/i.test(p.color) ? p.color : "#555"}">${p.avatar ? `<img src="${esc(p.avatar)}" alt="">` : esc((p.name || "?")[0].toUpperCase())}</span>
      <div><h2>${p.handle ? `<a href="/u/${esc(p.handle)}" target="_blank" rel="noopener">${esc(p.name || p.handle)}</a>` : "No profile"}</h2><div class="sub">${p.handle ? "@" + esc(p.handle) + " · " : ""}here since ${new Date(p.since * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" })}${p.badges.length ? " · " + p.badges.map((b) => esc(b.name)).join(", ") : ""}</div>${p.bio ? `<div>${esc(p.bio)}</div>` : ""}</div></div>
    <div class="act">${acts.map(([a, t, d]) => `<button data-a="${a}"${d ? ' class="danger"' : ""}>${t}</button>`).join("")}</div>
    ${full() && p.handle ? `<div class="act">${(p.givable || []).map(([k, t]) => `<button data-b="${k}" data-on="${p.given.includes(k) ? 1 : 0}" aria-pressed="${p.given.includes(k)}">${p.given.includes(k) ? "Take badge: " : "Give badge: "}${t}</button>`).join("")}<span class="sub msg"></span></div>` : ""}
    <div class="two"><div><h3>Notes</h3><form class="find note"><input maxlength="600" placeholder="Only moderators see notes"><button>Add</button></form>
      ${list(p.notes.map((n) => `<li>${esc(n.text)}<span class="sub"> ${esc(n.who)}, ${ago(n.at)}</span>${n.who === me.name || me.level === "admin" ? ` <button class="quiet" data-n="${n.id}">Delete</button>` : ""}</li>`), "No notes.")}</div>
    <div><h3>What was done</h3>${list(p.log.map((l) => `<li>${esc(l.action)} <span class="sub">${esc(l.target)} · ${esc(l.who)}, ${ago(l.at)}${l.detail ? " · " + esc(l.detail) : ""}</span></li>`), "Nothing yet.")}</div></div>
    <h3>Reports about them</h3>${list(p.reports.map((x) => `<li>${esc(x.kind === "s" ? "/s/" + x.target : x.kind === "c" ? "a comment" : "@" + x.target)}: ${esc(x.reason)} <span class="sub">${ago(x.created)} · ${x.status === "open" ? "open" : x.status === "dismissed" ? "nothing wrong" : "done"}${x.handled_by ? ", " + esc(x.handled_by) : ""}${x.details ? " · " + esc(x.details) : ""}</span></li>`), "None.")}
    <h3>Their comments</h3>${list((p.comments || []).map((c) => `<li>${esc(c.text)} <span class="sub">${c.wall ? `<a href="/u/${esc(c.wall)}#wall" target="_blank" rel="noopener">on @${esc(c.wall)}'s wall</a>` : `<a href="/s/${esc(c.share_id)}" target="_blank" rel="noopener">under this clip</a>`}, ${ago(c.at)}${c.hidden ? " · hidden: " + esc(c.hidden_why || "") : ""}</span> <button class="quiet" data-cc="${c.id}" data-h="${c.hidden ? 1 : 0}">${c.hidden ? "Bring back" : "Hide"}</button></li>`), "None.")}
    <h3>Their links (${p.shares.length})</h3><div class="shares">${p.shares.map((x) => `<div class="sh${x.hidden ? " off" : ""}" data-i="${x.id}"><a href="/s/${x.id}" target="_blank" rel="noopener">${x.thumb && !x.hidden ? `<img src="/s/${x.id}.jpg" alt="" loading="lazy">` : ""}<span>${clock(x.dur)}</span></a><b>${esc(x.title || (x.kind === "image" ? "Picture" : "Clip"))}</b><span class="sub">${x.hidden ? "Hidden: " + esc(x.hidden_why || "") : `${x.views} view${x.views === 1 ? "" : "s"} · ${ago(x.created)}`}</span><button data-a="${x.hidden ? "restore" : "hide"}"${x.hidden === 2 ? " disabled" : ""}>${x.hidden ? "Bring back" : "Hide"}</button></div>`).join("") || `<p class="sub">No links.</p>`}</div>`;
  const again = () => find();
  box.querySelectorAll(".act > [data-a]").forEach((b) => b.onclick = () => {
    const a = b.dataset.a;
    if (a === "rename") return ACT.rename(who, (to) => { last = to ? "@" + to.replace(/^@/, "") : ""; frame(); });
    if (a === "rmprof") return ACT.rmprof(who, () => { last = p.shares.length ? "/s/" + p.shares[0].id : ""; frame(); });
    if (a === "clean") return ACT.clean(who, again);
    if (a === "nick") return ACT.nick(who, again, p.name);
    if (a === "role") return ACT.role("@" + p.handle, again);
    ACT[a](who, again, name);
  });
  box.querySelectorAll("[data-b]").forEach((b) => b.onclick = async () => { const no = await post("/mod/badge", { who, badge: b.dataset.b, on: b.dataset.on !== "1" }); if (no) $(".msg", b.parentNode).textContent = no; else again(); });
  box.querySelectorAll(".sh [data-a]").forEach((b) => b.onclick = () => ACT[b.dataset.a](b.closest(".sh").dataset.i, again));
  box.querySelectorAll("[data-cc]").forEach((b) => b.onclick = () => ACT[b.dataset.h === "1" ? "showc" : "hidec"](b.dataset.cc, again));
  box.querySelectorAll("[data-n]").forEach((b) => b.onclick = async () => { await post("/mod/note", { remove: b.dataset.n }); again(); });
  $(".note", box).onsubmit = async (e) => { e.preventDefault(); const i = $("input", e.target); if (!i.value.trim()) return; const no = await post("/mod/note", { who, text: i.value }); if (no) i.setCustomValidity(no), i.reportValidity(), i.setCustomValidity(""); else again(); };
}

// ----- handled reports, log, words -----
async function closed() {
  const r = await api("GET", "/mod/closed"), box = $("#body"), rows = (r.x.closed || []);
  box.innerHTML = `<div class="tw"><table><tr><th>What</th><th>Why</th><th class="n">Reports</th><th>Result</th><th>By</th><th>When</th><th></th></tr>${rows.length ? rows.map((x) => `<tr><td>${x.kind === "c" ? "a comment" : `<a href="${x.kind === "s" ? "/s/" : x.kind === "a" ? "/a/" : "/u/"}${esc(x.target)}" target="_blank" rel="noopener">${x.kind === "s" ? "/s/" : x.kind === "a" ? "/a/" : "@"}${esc(x.target)}</a>`}</td><td>${esc(x.reasons)}</td><td class="n">${x.n}</td><td>${x.status === "dismissed" ? "nothing wrong" : "done"}</td><td>${esc(x.handled_by || "-")}</td><td>${ago(x.at)}</td><td><button class="quiet" data-k="${x.kind}" data-t="${esc(x.target)}">Open again</button></td></tr>`).join("") : `<tr><td colspan="7" class="sub">Nothing yet</td></tr>`}</table></div><p class="err"></p>`;
  box.querySelectorAll("[data-k]").forEach((b) => b.onclick = async () => { const no = await post("/mod/reopen", { kind: b.dataset.k, target: b.dataset.t }); if (no) $(".err", box).textContent = no; else { tab = "reports"; load(); } });
}
async function log(q = "") {
  const r = await api("GET", "/mod/log?q=" + encodeURIComponent(q)), rows = r.x.log || [];
  $("#body").innerHTML = `<form class="find"><input id="lq" placeholder="Search: a name, a link, an action" value="${esc(q)}" autocomplete="off"><button class="go">Search</button></form>
    <div class="tw"><table><tr><th>When</th><th>Who</th><th>What</th><th>On</th><th>Why</th></tr>${rows.length ? rows.map((l) => `<tr><td>${ago(l.at)}</td><td>${esc(l.who)}</td><td>${esc(l.action)}</td><td>${esc(l.target)}</td><td class="wide">${esc(l.detail || "")}</td></tr>`).join("") : `<tr><td colspan="5" class="sub">Nothing found</td></tr>`}</table></div>`;
  $(".find").onsubmit = (e) => { e.preventDefault(); log($("#lq").value.trim()); };
}
async function words(b) {
  const r = await api("POST", "/mod/words", b || {}), box = $("#body"), w = r.x.words || [];
  if (!r.ok && b) { const m = $(".err", box); if (m) { m.textContent = r.x.error || "Error " + r.status; return; } }
  box.innerHTML = `<h3>Words</h3><p class="sub">"Not allowed" can't be used in a @name, name, profile text, comment or the name of a public clip. "Makes a report" lets it through and puts it on the Reports page, clip titles too. Whole words only, in @names anywhere; 0, 1, 3, 4, 5, 7, @ and $ count as letters.</p>
    <form class="find"><input id="wd" maxlength="40" placeholder="Word or short phrase" autocomplete="off"><select id="lv"><option value="block">Not allowed</option><option value="flag">Makes a report</option></select><button class="go">Add</button></form><p class="err"></p>
    <div class="chips">${w.map((x) => `<span class="chip ${x.level}">${esc(x.word)}<button data-w="${esc(x.word)}" aria-label="Remove ${esc(x.word)}">×</button></span>`).join("") || `<span class="sub">No words yet.</span>`}</div>
    <h3>Hide by itself</h3><p class="sub">A clip link reported by this many different people is hidden until a moderator looks at it. Off means only moderators hide links.</p>
    <select id="ah">${[0, 3, 5, 8, 10, 20].map((n) => `<option value="${n}"${n === r.x.auto_hide ? " selected" : ""}>${n ? n + " reports" : "Off"}</option>`).join("")}</select>
    <h3>Discord</h3><p class="sub">${r.x.webhook ? "New reports are posted in the moderators' channel." : "Not set up: the developer can add a webhook so new reports show in the moderators' channel."}</p>`;
  $(".find").onsubmit = (e) => { e.preventDefault(); const t = $("#wd").value.trim(); if (t) words({ add: t, level: $("#lv").value }); };
  box.querySelectorAll("[data-w]").forEach((x) => x.onclick = () => words({ remove: x.dataset.w }));
  $("#ah").onchange = (e) => words({ auto_hide: Number(e.target.value) });
}
// "Who is it?" on a clip's or a person's page
const from = new URLSearchParams(location.search).get("who");
if (from) { last = from; tab = "person"; }
load();
