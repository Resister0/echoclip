// echoclip.link/admin, for Admins (a role above Moderator; the main admin page is sonela.app/admin). In the look of
// the site's own Settings page: find an account, see its share links, look a share link up, and the account's
// controls - search and numbers, clear parts of the profile, notes, @name, suspension, sign out, Discord, delete.
// Account actions go to /staff/*, the profile ones to /mod/* (an Admin is a full moderator there).
import { esc, kit } from "/modkit.js";
const $ = (s, r = document) => r.querySelector(s);
const day = (t) => (t ? new Date(t * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" }) : "-");
const ago = (t) => { if (!t) return "never"; const d = Date.now() / 1000 - t; return d < 3600 ? Math.max(1, Math.round(d / 60)) + " min ago" : d < 86400 ? Math.round(d / 3600) + " h ago" : d < 172800 ? "yesterday" : Math.round(d / 86400) + " days ago"; };
const clock = (d) => (d ? `${Math.floor(d / 60)}:${String(Math.round(d % 60)).padStart(2, "0")}` : "");
let token = ""; try { token = localStorage.getItem("echo_site_token") || localStorage.getItem("echo_admin_token") || ""; } catch { /* private window */ }
const { api, ask } = kit({ token, level: "mod" });
let me = null;

const CSS = `
.sf-find{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:8px}
.sf-av{width:40px;height:40px;border-radius:50%;object-fit:cover;flex:none;display:grid;place-items:center;background:var(--p-surface);font-weight:600}span.sf-av:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
.sf-who{display:flex;align-items:center;gap:18px}.sf-who .sf-av{width:72px;height:72px;font-size:24px}.sf-who h2{margin:0}
.sf-pill{font-style:normal;display:inline-block;font-size:12.5px;font-weight:600;padding:1px 9px;border-radius:99px;background:color-mix(in srgb,var(--muted) 18%,transparent);color:var(--muted);margin-left:6px;vertical-align:2px}
small .sf-pill{margin:0 6px 0 0;vertical-align:0}
.sf-pill.bad{color:#ff8b84;background:color-mix(in srgb,#ff8b84 15%,transparent)}
.sf-grid{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:10px 24px}
.sf-ck{display:flex;gap:10px;align-items:center;font-size:15px;cursor:pointer}.sf-ck input{flex:none;width:18px;height:18px;margin:0;accent-color:var(--p-accent)}
.sf-row{display:grid;grid-template-columns:minmax(0,1fr) auto;gap:8px;align-items:center}
.sf-two{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:var(--s-6)}.sf-two>*{min-width:0}
.sf-msg{min-height:1.4em}
.sf-bar{display:flex;flex-wrap:wrap;gap:12px;align-items:center;justify-content:space-between}.sf-bar .sf-find{flex:1;min-width:240px;max-width:420px}
.sf-acts{display:flex;gap:6px;flex:none}.sf-li .sf-acts{justify-content:flex-end}
.sf-list{display:grid}
.sf-li{display:grid;grid-template-columns:auto minmax(0,1fr) 120px 104px;gap:16px;align-items:center;padding:12px 0;border-bottom:1px solid var(--line)}
.sf-li:last-child{border-bottom:0}.sf-li.off .sf-pic{opacity:.45}
.sf-pic{position:relative;display:block;width:112px;aspect-ratio:16/9;border-radius:10px;overflow:hidden;background:linear-gradient(135deg,color-mix(in srgb,var(--p-accent) 30%,transparent),var(--p-surface));text-decoration:none!important}
.sf-pic img{width:100%;height:100%;object-fit:cover;display:block;transition:transform .2s}.sf-pic:hover img{transform:scale(1.03)}
.sf-pic em{position:absolute;right:5px;bottom:5px;font:500 11px/1 "JetBrains Mono",monospace;font-style:normal;color:#fff;background:#000000a8;padding:3px 5px;border-radius:6px}
.sf-main{display:grid;gap:3px;min-width:0}.sf-main a{color:inherit;text-decoration:none}.sf-main>a{display:block;min-width:0;overflow:hidden}.sf-main a:hover b{text-decoration:underline;text-underline-offset:3px}
.sf-main b{font-weight:500;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;display:block}
.sf-main small{color:var(--muted);font-size:12.5px}.sf-main .bad{color:#ff8b84}.sf-tags{display:flex;flex-wrap:wrap;gap:4px}.sf-tags .sf-pill{margin:0}
.sf-owner{padding:0;border:0;background:none;font:inherit;color:var(--ink);font-weight:500;cursor:pointer}.sf-owner:hover{color:var(--p-accent);text-decoration:underline;text-underline-offset:3px}
.sf-plays{display:grid;grid-template-columns:auto 1fr;align-items:baseline;column-gap:6px;row-gap:6px}
.sf-plays b{font:600 20px/1 "JetBrains Mono",monospace}.sf-plays small{color:var(--muted);font-size:12.5px}
.sf-plays>i{grid-column:1/-1;height:3px;border-radius:2px;background:color-mix(in srgb,var(--muted) 20%,transparent);overflow:hidden}.sf-plays>i>i{display:block;height:100%;background:var(--p-accent)}
.sf-person{cursor:pointer}.sf-owner.none{color:var(--muted);font-weight:400}.sf-person .sf-av{width:48px;height:48px;margin:0 32px}
@media (max-width:640px){.sf-li{grid-template-columns:auto minmax(0,1fr);row-gap:8px}.sf-plays,.sf-acts{grid-column:2}}
.st-blocks a b{white-space:nowrap}.st-blocks small{display:block}
.sf-two>.cz-sec{align-content:start;padding-top:var(--s-6)}
@media (max-width:760px){.sf-two,.sf-grid{grid-template-columns:minmax(0,1fr)}}`;

const signIn = () => { location.href = "/signin?next=" + encodeURIComponent("/admin"); };
const lead = (html) => { $("#st-lead").innerHTML = html; };
const body = (html) => { $("#st-body").innerHTML = html; };
const avatar = (p, big) => (p.handle && p.avatar ? `<img class="sf-av" src="/u/${esc(p.handle)}/avatar.jpg?v=${p.avatar}" alt="">` : `<span class="sf-av">${esc((p.name || p.handle || "?")[0].toUpperCase())}</span>`);
const at = (p) => (p.handle ? "@" + p.handle : "no profile (" + p.id.slice(0, 8) + ")");
const say = (el, t, bad) => { el.textContent = t || ""; el.classList.toggle("bad", !!bad); };

async function load() {
  if (!document.getElementById("sf-css")) { const st = document.createElement("style"); st.id = "sf-css"; st.textContent = CSS; document.head.append(st); }
  if (!token) return signIn();
  let r; try { r = await api("GET", "/staff/me"); } catch { return lead("Couldn't reach echoclip.link. Try again in a moment."); }
  if (r.status === 401) return signIn();
  if (r.status === 403) return lead(`This page is for Admins. Moderators have <a href="/mod">their own page</a>.`);
  if (!r.ok) return lead(esc(r.x.error || "Error " + r.status));
  me = r.x;
  home();
}

function home(found = "") {
  lead(`Signed in as ${esc(me.name)}. Find an account or a share link. <span id="sf-left">${me.deletesLeft}</span> account deletes left today. Reports are on <a href="/mod">Moderation</a>.`);
  body(`<section class="cz-sec"><h2>Find someone</h2>
      <form class="sf-find" id="ff"><input id="q" placeholder="@name, name, Discord name or ID" autocomplete="off" aria-label="Who"><button class="cz-b primary">Find</button></form>
      <p class="cz-fine bad" id="fe"></p><ul class="st-blocks" id="fl">${found}</ul></section>
    <section class="cz-sec"><h2>Look up a share link</h2>
      <form class="sf-find" id="sf"><input id="sq" placeholder="echoclip.link/s/..." autocomplete="off" aria-label="Share link"><button class="cz-b">Look up</button></form>
      <p class="cz-fine bad" id="se"></p><div id="sl"></div></section>
    <section class="cz-sec"><h2>Share links</h2>
      <div class="sf-bar"><div class="cz-seg" role="group" aria-label="Order">${[["new", "Newest"], ["views", "Most played"], ["people", "Top sharers"], ["hidden", "Taken down"]].map(([k, t]) => `<label><input type="radio" name="lsort" value="${k}"${k === lsort ? " checked" : ""}><span>${t}</span></label>`).join("")}</div>
      <form id="lf" class="sf-find"><input id="lq" placeholder="Title or @name" autocomplete="off" aria-label="Filter links" value="${esc(lq)}"><button class="cz-b">Filter</button></form></div>
      <p class="cz-fine bad" id="le"></p><div class="sf-list" id="ll"></div><button class="cz-b ghost" id="lmore" hidden>Show 25 more</button></section>`);
  document.querySelectorAll("input[name=lsort]").forEach((b) => { b.onchange = () => { lsort = b.value; links(true); }; });
  $("#lf").onsubmit = (e) => { e.preventDefault(); lq = $("#lq").value; links(true); };
  // one page at a time: a second click while it loads asked for the same 25 again
  $("#lmore").onclick = async (e) => { const b = e.currentTarget; b.disabled = true; try { await links(false); } finally { b.disabled = false; } };
  links(true);
  $("#ff").onsubmit = async (e) => {
    e.preventDefault(); say($("#fe"));
    const r = await api("GET", "/staff/find?q=" + encodeURIComponent($("#q").value));
    if (!r.ok) return say($("#fe"), r.x.error || "Error " + r.status, true);
    $("#fl").innerHTML = r.x.list.length ? r.x.list.map((p) => `<li><a href="#" data-id="${esc(p.id)}">${avatar(p)}<span><b>${esc(p.name || at(p))}</b><small>${esc(at(p))}${p.discord_name ? " · Discord " + esc(p.discord_name) : ""} · ${esc(p.plan)}</small></span></a><button class="cz-b small ghost" data-id="${esc(p.id)}">Open</button></li>`).join("")
      : `<li class="cz-fine">${/^\s*(<@!?)?\d{17,20}>?\s*$/.test($("#q").value) ? "No Echo account has this Discord ID linked. Try their @name or Discord name." : "Nobody found."}</li>`;
    $("#fl").querySelectorAll("[data-id]").forEach((b) => { b.onclick = (e) => { e.preventDefault(); person(b.dataset.id); }; });
  };
  $("#sf").onsubmit = async (e) => {
    e.preventDefault(); say($("#se"));
    const r = await api("GET", "/staff/share?q=" + encodeURIComponent($("#sq").value));
    if (!r.ok) return say($("#se"), r.x.error || "Error " + r.status, true);
    const s = r.x.share;
    $("#sl").innerHTML = `<div class="sf-list">${linkRow(s, true)}</div>`;
    wire($("#sl"));
  };
}

let lsort = "new", lq = "", lat = 0, lmax = 1;
// short dates in lists: "19 Dec", with the year when it isn't this year
const short = (t) => { const d = new Date(t * 1000); return d.toLocaleDateString("en-GB", d.getFullYear() === new Date().getFullYear() ? { day: "numeric", month: "short" } : { day: "numeric", month: "short", year: "numeric" }); };
const n0 = (n) => Number(n || 0).toLocaleString("en-GB");
// the list of every share link (or of the people who share the most): picture, owner, plays, Take down / Show
async function links(fresh) {
  if (fresh) { lat = 0; lmax = 1; }
  say($("#le"));
  const path = `/staff/links?sort=${lsort}&q=${encodeURIComponent(lq)}&at=${lat}`;
  const draw = (x) => {
    const rows = x.people || x.links || [];
    if (fresh) lmax = 1;
    lmax = Math.max(lmax, ...rows.map((r) => r.views || 0));
    const html = rows.map((r) => (x.people ? sharer(r) : linkRow(r, true))).join("");
    if (fresh) $("#ll").innerHTML = html || `<p class="cz-fine">${x.people ? "Nobody shares anything yet." : "No share links."}</p>`; else $("#ll").insertAdjacentHTML("beforeend", html);
    $("#lmore").hidden = !x.more;
    wire($("#ll"));
    return rows.length;
  };
  // the first page comes from the cache at once and is checked again in the background; "Show more" always asks
  const err = await cachedList(path, fresh, (x) => { lat = (fresh ? 0 : lat) + draw(x); });
  if (err) say($("#le"), err, true);
}
// The lists' cache (19 Dec 2026): a list seen in this tab shows at once; older than 30 s it's asked for again
// quietly and drawn again only when it changed. Kept for the tab's session; any action on a link empties it.
const LC_KEY = "echo_staff_lists", LC_FRESH = 30e3;
let lc = {}; try { lc = JSON.parse(sessionStorage.getItem(LC_KEY) || "{}"); } catch { lc = {}; }
const lcSave = () => { try { sessionStorage.setItem(LC_KEY, JSON.stringify(lc)); } catch { lc = {}; } };
const lcClear = () => { lc = {}; lcSave(); };
async function cachedList(path, useCache, draw) {
  const hit = useCache && lc[path];
  if (hit) draw(hit.x);
  if (hit && Date.now() - hit.at < LC_FRESH) return "";
  const r = await api("GET", path);
  if (!r.ok) return hit ? "" : r.x.error || "Error " + r.status;
  const same = hit && JSON.stringify(hit.x) === JSON.stringify(r.x);
  if (useCache) { lc[path] = { at: Date.now(), x: r.x }; lcSave(); }
  if (!same) draw(r.x);
  return "";
}
// the plays column: the number, and a bar against the most played link in the list
const plays = (v) => `<span class="sf-plays"><b>${n0(v)}</b><small>${v === 1 ? "play" : "plays"}</small><i><i style="width:${Math.round(Math.min(1, (v || 0) / lmax) * 100)}%"></i></i></span>`;
// the owner, a name you can click to open their account
const owner = (x) => (x.user_id ? `<button class="sf-owner${x.handle ? "" : " none"}" data-owner="${esc(x.user_id)}" title="Open their account">${x.handle ? "@" + esc(x.handle) : "no profile"}</button>` : "");
function sharer(x) {
  return `<div class="sf-li sf-person" data-owner="${esc(x.user_id)}">${avatar({ ...x, id: x.user_id })}
    <span class="sf-main"><b>${esc(x.name || (x.handle ? "@" + x.handle : "No profile"))}</b><small>${x.handle ? "@" + esc(x.handle) + " · " : ""}${n0(x.links)} link${x.links === 1 ? "" : "s"} · newest ${short(x.last)}${x.hidden ? ` · <span class="bad">${x.hidden} taken down</span>` : ""}</small></span>
    ${plays(x.views)}<span class="sf-acts"><button class="cz-b small ghost" data-owner="${esc(x.user_id)}">Open</button></span></div>`;
}
// clicks in a list: an owner opens their account; Take down / Show are moderation's own actions
function wire(list) {
  list.querySelectorAll("[data-owner]").forEach((b) => { b.onclick = (e) => { if (e.target.closest("a")) return; e.preventDefault(); e.stopPropagation(); person(b.dataset.owner); }; });
  list.querySelectorAll("[data-hide]").forEach((b) => { b.onclick = () => {
    const id = b.dataset.hide, row = JSON.parse(b.dataset.row), swap = (x) => { lcClear(); b.closest(".sf-li").outerHTML = linkRow({ ...row, ...x }, true); wire(list); return ""; };
    if (b.dataset.on === "1") return ask("Show this link again?", "Anyone with the link can watch it again.", [], "Show", false, async () => { const x = await api("POST", "/mod/restore", { id }); return x.ok ? swap({ hidden: 0, hidden_why: null }) : x.x.error || "Error"; });
    ask("Take this link down?", "The link stops playing. The clip stays in their Echo Cloud.", [{ k: "why", label: "Why (they read it)" }], "Take down", true, async (v) => {
      const x = await api("POST", "/mod/hide", { id, why: v.why, mail: true });
      return x.ok ? swap({ hidden: 1, hidden_why: v.why }) : x.x.error || "Error " + x.status;
    });
  }; });
}
function linkRow(s, withOwner) {
  const name = s.slug || s.id, gone = s.expires && s.expires < Date.now() / 1000;
  const tags = [s.hidden ? `<i class="sf-pill bad">taken down${s.hidden_why ? ": " + esc(s.hidden_why) : ""}</i>` : "", gone ? '<i class="sf-pill">expired</i>' : "",
    s.public > 0 ? '<i class="sf-pill">on Community</i>' : "", s.once ? '<i class="sf-pill">view once</i>' : ""].join("");
  return `<div class="sf-li${s.hidden ? " off" : ""}"><a class="sf-pic" href="/s/${esc(name)}" target="_blank" rel="noopener" aria-label="Play it">${s.pic ? `<img src="${esc(s.pic)}" alt="" loading="lazy" onerror="this.remove()">` : s.once ? "<em>view once</em>" : ""}${s.dur ? `<em>${clock(s.dur)}</em>` : ""}</a>
    <span class="sf-main"><a href="/s/${esc(name)}" target="_blank" rel="noopener"><b>${esc(s.title || name)}</b></a>
      <small>${withOwner ? owner(s) + " · " : ""}${s.kind === "image" ? "picture" : esc(s.kind || "clip")} · ${short(s.created)} · ${s.expires ? (gone ? "ran out " : "runs out ") + short(s.expires) : "never runs out"}</small>${tags ? `<span class="sf-tags">${tags}</span>` : ""}</span>
    ${plays(s.views)}<span class="sf-acts">${s.hidden === 2 ? "" : `<button class="cz-b small ghost${s.hidden ? "" : " st-del"}" data-hide="${esc(s.id)}" data-on="${s.hidden ? 1 : 0}" data-row="${esc(JSON.stringify(s))}">${s.hidden ? "Show" : "Take down"}</button>`}</span></div>`;
}

async function person(id) {
  const r = await api("GET", "/staff/person?id=" + encodeURIComponent(id));
  if (!r.ok) return lead(esc(r.x.error || "Error " + r.status));
  const p = r.x.person, links = r.x.links, locked = !!p.role, who = p.handle ? "@" + p.handle : "";
  const m = who ? await api("GET", "/mod/person?who=" + encodeURIComponent(who)) : null, mp = m && m.ok ? m.x : null;
  const susp = mp && mp.suspended;
  lead(`<button class="st-edit" id="back" style="margin:0">← Back to search</button>`);
  $("#back").onclick = () => home();
  const sec = (title, html, fine) => `<section class="cz-sec"><h2>${title}</h2>${fine ? `<p class="cz-fine">${fine}</p>` : ""}${html}</section>`;
  const role = p.role === "admin" ? "Admin" : p.role === "helper" ? "Helper" : p.role ? "Moderator" : "";
  body(`<section class="cz-sec"><div class="sf-who">${avatar(p, true)}<div><h2>${esc(p.name || at(p))}${role ? `<span class="sf-pill">${role}</span>` : ""}${susp ? '<span class="sf-pill bad">suspended</span>' : ""}</h2>
      <p class="cz-fine">${p.handle ? `<a href="/u/${esc(p.handle)}" target="_blank" rel="noopener">@${esc(p.handle)}</a>` : "No profile"}</p></div></div>
      <dl class="st-dl"><dt>Plan</dt><dd>${esc(p.plan)}</dd><dt>Account since</dt><dd>${day(p.joined)}</dd>${p.since ? `<dt>Profile since</dt><dd>${day(p.since)}</dd>` : ""}
      <dt>Last seen</dt><dd>${ago(p.seen)}</dd><dt>Discord</dt><dd>${esc(p.discord_name || "not linked")}</dd><dt>Share links</dt><dd>${p.links}</dd>
      ${susp ? `<dt>Suspended</dt><dd>${susp.until ? "until " + day(susp.until) : "for good"} - ${esc(susp.why || "")}</dd>` : ""}</dl>
      ${locked ? '<p class="cz-fine">Moderators and Admins can only be changed by the owner.</p>' : ""}</section>
    ${sec("Share links", links.length ? `<div class="sf-list" id="pl">${links.map((x) => linkRow(x)).join("")}</div>` : '<p class="cz-fine">No share links.</p>')}
    ${locked ? "" : sec("Account", `${p.handle ? `<div class="st-opt"><label class="cz-tog"><input type="checkbox" id="pv-listed"${p.listed ? " checked" : ""}><i></i>Found in Community search, "active this week" and search engines</label>
        <label class="cz-tog"><input type="checkbox" id="pv-counts"${p.counts ? " checked" : ""}><i></i>Followers and views shown on their page</label></div>` : ""}
      <div class="cz-acts"><button class="cz-b" id="a-out">Sign out everywhere</button>${p.discord_name ? '<button class="cz-b" id="a-dc">Unlink Discord</button>' : ""}</div><p class="cz-fine sf-msg" id="a-msg"></p>`)}
    ${!locked && who ? `<div class="sf-two">${sec("Clear parts of the profile", `<div class="sf-grid">${[["picture", "Picture"], ["name", "Name"], ["bio", "Bio"], ["color", "Colours"], ["pins", "Pinned clips"], ["look", "Background, banner, boxes"]]
        .map(([k, t]) => `<label class="sf-ck"><input type="checkbox" name="cl" value="${k}">${t}</label>`).join("")}</div>
      <input id="cl-why" placeholder="Why (optional)" autocomplete="off"><div class="cz-acts"><label class="sf-ck"><input type="checkbox" id="cl-mail">Mail them</label><span style="flex:1"></span><button class="cz-b" id="cl-go">Clear</button></div><p class="cz-fine sf-msg" id="cl-msg"></p>`)}
      ${sec("Notes", `<ul class="st-blocks">${(mp && mp.notes.length ? mp.notes : []).map((n) => `<li><span>${esc(n.text)}<small> ${esc(n.who)}, ${ago(n.at)}</small></span></li>`).join("") || '<li class="cz-fine">No notes.</li>'}</ul>
      <div class="sf-row"><input id="nt" placeholder="Add a note" autocomplete="off"><button class="cz-b" id="nt-go">Add</button></div><p class="cz-fine sf-msg" id="nt-msg"></p>`, "Only moderators see these.")}</div>
    <div class="sf-two">${sec("Name and @name", `<div class="sf-row"><input id="nk" maxlength="32" value="${esc(p.name || "")}" placeholder="Name (empty = their @name)" autocomplete="off" aria-label="Name"><button class="cz-b" id="nk-go">Change name</button></div>
      <div class="sf-row"><input id="hn" placeholder="New @name (empty = a random user_123456)" autocomplete="off"><button class="cz-b" id="hn-go">Change @name</button></div>
      <label class="sf-ck"><input type="checkbox" id="hn-block">Block the old @name so nobody takes it again</label><p class="cz-fine sf-msg" id="hn-msg"></p>`)}
      ${sec("Suspension", susp ? `<p class="cz-fine">Suspended ${susp.until ? "until " + day(susp.until) : "for good"}.</p><div class="cz-acts"><button class="cz-b" id="sp-lift">Lift suspension</button></div><p class="cz-fine sf-msg" id="sp-msg"></p>`
        : `<div class="sf-row"><select id="sp-days">${[[1, "1 day"], [3, "3 days"], [7, "7 days"], [14, "14 days"], [30, "30 days"]].map(([v, t]) => `<option value="${v}"${v === 7 ? " selected" : ""}>${t}</option>`).join("")}</select><span></span></div>
        <input id="sp-why" placeholder="Why (they read it)" autocomplete="off"><div class="cz-acts"><label class="sf-ck"><input type="checkbox" id="sp-hide">Hide their links too</label><label class="sf-ck"><input type="checkbox" id="sp-mail" checked>Mail them</label><span style="flex:1"></span><button class="cz-b" id="sp-go">Suspend</button></div><p class="cz-fine sf-msg" id="sp-msg"></p>`,
        "Pauses sharing, comments and profile changes. Clips and storage stay.")}</div>` : ""}
    ${locked ? "" : `<section class="cz-sec st-danger"><h2>Danger zone</h2><p class="cz-fine">Deletes their clips in Echo Cloud, share links, profile and account. Can't be undone. A running paid plan has to end or be cancelled first. <span id="sf-left2">${me.deletesLeft}</span> deletes left today.</p>
      <div class="cz-acts"><button class="cz-b ghost st-del" id="a-del">Delete account</button></div><p class="cz-fine sf-msg" id="d-msg"></p></section>`}`);
  window.scrollTo({ top: 0 });
  if ($("#pl")) wire($("#pl"));
  if (locked) return;
  const staff = async (what, extra, msg, ok) => {
    const x = await api("POST", "/staff/act", { id: p.id, what, ...extra });
    if (!x.ok) { say($(msg), x.x.error || "Error " + x.status, true); return false; }
    say($(msg), ok); return true;
  };
  const mod = async (path, extra, msg, ok, again = true) => {
    const x = await api("POST", "/mod/" + path, { who, ...extra });
    lcClear();
    if (!x.ok) { say($(msg), x.x.error || "Error " + x.status, true); return; }
    if (again) person(p.id); else say($(msg), ok);
  };
  for (const k of ["listed", "counts"]) { const c = $("#pv-" + k); if (c) c.onchange = () => staff("privacy", { [k]: c.checked }, "#a-msg", "Saved."); }
  $("#a-out").onclick = () => ask(`Sign ${at(p)} out everywhere?`, "Every browser and every Echo has to sign in again.", [], "Sign out", false,
    async () => ((await staff("signout", {}, "#a-msg", "Signed out everywhere.")) ? "" : $("#a-msg").textContent));
  if ($("#a-dc")) $("#a-dc").onclick = () => ask(`Unlink ${at(p)}'s Discord?`, "Their Discord roles from Echo go too.", [], "Unlink", false,
    async () => ((await staff("discord", {}, "#a-msg", "")) ? (person(p.id), "") : $("#a-msg").textContent));
  $("#a-del").onclick = () => ask(`Delete ${at(p)}?`, "Their clips in Echo Cloud, share links, profile and account go for good.", [{ k: "confirm", label: `Type ${p.handle ? "@" + p.handle : p.id.slice(0, 8)} to confirm` }], "Delete account", true, async (v) => {
    const x = await api("POST", "/staff/act", { id: p.id, what: "delete", confirm: v.confirm });
    if (!x.ok) return x.x.error || "Error " + x.status;
    me.deletesLeft = Math.max(0, me.deletesLeft - 1);
    lcClear();
    home(`<li class="cz-fine">${esc(at(p))} was deleted.</li>`);
    return "";
  });
  if (!who) return;
  $("#cl-go").onclick = () => {
    const parts = [...document.querySelectorAll("input[name=cl]:checked")].map((c) => c.value);
    if (!parts.length) return say($("#cl-msg"), "Pick what to clear", true);
    mod("clean", { parts, why: $("#cl-why").value, mail: $("#cl-mail").checked }, "#cl-msg");
  };
  $("#nk-go").onclick = () => mod("name", { name: $("#nk").value }, "#hn-msg");
  $("#nt-go").onclick = () => mod("note", { text: $("#nt").value }, "#nt-msg");
  $("#hn-go").onclick = async () => {
    const x = await api("POST", "/mod/profile-handle", { who, to: $("#hn").value, block_old: $("#hn-block").checked });
    if (!x.ok) return say($("#hn-msg"), x.x.error || "Error " + x.status, true);
    person(p.id);
  };
  if ($("#sp-lift")) $("#sp-lift").onclick = () => mod("suspend", { days: 0 }, "#sp-msg");
  if ($("#sp-go")) $("#sp-go").onclick = () => mod("suspend", { days: Number($("#sp-days").value), why: $("#sp-why").value, hide: $("#sp-hide").checked, mail: $("#sp-mail").checked }, "#sp-msg");
}
load();
