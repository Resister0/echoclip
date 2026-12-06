// echoclip.link/admin (moved out of admin.html - the page's Content-Security-Policy only runs script files)
const $ = (s) => document.querySelector(s);
const esc = (t) => String(t ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const gb = (b) => { b = b || 0; return b >= 1e12 ? (b / 1e12).toFixed(2) + " TB" : b >= 1e9 ? (b / 1e9).toFixed(b >= 100e9 ? 0 : 1) + " GB" : (b / 1e6).toFixed(0) + " MB"; };
// time zone for every clock time and date on the page (26 Nov 2026): Denmark (CET / CEST by itself), US Eastern (EST / EDT
// by itself) or UTC, picked top right and remembered in this browser. 4 Dec 2026: the server counts every day three times
// (UTC, Denmark, US Eastern), so the day totals follow the choice too: ?tz= asks for that zone's days. Days from before
// the zone counting started are still UTC days.
const TZS = [["Europe/Copenhagen", "Denmark"], ["America/New_York", "US Eastern"], ["UTC", "UTC"]];
const TZQ = { "Europe/Copenhagen": "cph", "America/New_York": "ny" };
let ZONED = "", TZFROM = ""; // the zone the last answer is in ("" = UTC) and its first day (that one and older = UTC days)
let TZ = (() => { let s = ""; try { s = localStorage.getItem("sonela_admin_tz") || ""; } catch { } return TZS.some((z) => z[0] === s) ? s : TZS[0][0]; })();
// "CET" / "CEST" need en-GB, "EST" / "EDT" need en-US (each spells the other's zone as "GMT+1")
const tzAbbr = (d) => new Intl.DateTimeFormat(TZ.startsWith("America/") ? "en-US" : "en-GB", { timeZone: TZ, timeZoneName: "short" }).formatToParts(d).find((x) => x.type === "timeZoneName").value;
const when = (t) => { const d = new Date(t * 1000); return d.toLocaleString(undefined, { timeZone: TZ, day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" }) + " " + tzAbbr(d); };
// "today" = the server's today in the zone the answer came in. Without zone days (an older server, or UTC): the UTC
// day with the chosen zone's date, never later than the server's UTC day (Denmark 0:00-1:00).
const viewDay = (srvToday) => { if (ZONED) return srvToday; const loc = new Date().toLocaleDateString("en-CA", { timeZone: TZ }); return loc < srvToday ? loc : srvToday; };
const zoneDay = (d) => !!ZONED && !!TZFROM && d > TZFROM;
const dayStart = (day) => {
  const d = new Date((day || new Date().toISOString().slice(0, 10)) + "T00:00:00Z");
  const date = d.toLocaleDateString("en-GB", { timeZone: "UTC", day: "numeric", month: "short" });
  if (zoneDay(day)) return `${date} · midnight to midnight ${tzAbbr(new Date(d.getTime() + 12 * 3600e3))}`;
  if (TZ === "UTC") return `${date} · UTC day`;
  const hm = d.toLocaleTimeString("en-GB", { timeZone: TZ, hour: "numeric", minute: "2-digit" });
  const before = d.toLocaleDateString("en-CA", { timeZone: TZ }) < d.toISOString().slice(0, 10);
  return `${date} · UTC day, ${hm} ${tzAbbr(d)}${before ? " the evening before" : ""} to ${hm} ${tzAbbr(d)}${before ? "" : " the next day"}`;
};
const ago = (t) => { if (!t) return "-"; const d = Date.now() / 1000 - t; return `<span title="${esc(when(t))}">${d < 3600 ? Math.round(d / 60) + " min ago" : d < 86400 ? Math.round(d / 3600) + " h ago" : Math.round(d / 86400) === 1 ? "1 day ago" : Math.round(d / 86400) + " days ago"}</span>`; };
const day = (t) => t ? new Date(t * 1000).toLocaleDateString(undefined, { timeZone: TZ, day: "numeric", month: "short", year: "numeric" }) : "-";
const money = (v, c) => (v || 0).toLocaleString(undefined, { style: "currency", currency: c || "EUR" });
// signed in with the email code (the admin address only): a session token like the app's, kept in this browser until
// "Sign out" (ends the session on the server too) or 180 days unused. The old ADMIN_KEY is no longer stored anywhere.
// sonela.app/admin (21 Nov 2026): this same page, served by the Sonela hub with an app switcher in the top-left corner.
// The hub puts its settings on <main id="app" data-cfg='{...}'>: api = where Echo's own calls go (the hub passes them on
// to echoclip.link), site = the address for share-link / profile / mod links, apps = [{id, name, note, icon, stats}] for
// the switcher (stats = that app's numbers in this page's shape). Without data-cfg (echoclip.link/admin) nothing changes.
const CFG = (() => { try { return JSON.parse(document.getElementById("app").dataset.cfg || "{}"); } catch { return {}; } })();
const API = CFG.api || "", SITE = CFG.site || "";
const APPS = Array.isArray(CFG.apps) ? CFG.apps.filter((a) => a && a.id && a.name) : [];
let APP = (() => {
  const ids = APPS.map((a) => a.id), q = new URLSearchParams(location.search).get("app");
  let s = ""; try { s = localStorage.getItem("sonela_admin_app") || ""; } catch { }
  return ids.includes(q) ? q : ids.includes(s) ? s : ids[0] || "";
})();
const curApp = () => APPS.find((a) => a.id === APP) || null;
const appName = () => (curApp() || { name: "Echo" }).name;
const statsUrl = () => (curApp() && curApp().stats) || API + "/admin/stats";
// the switcher (like an account switcher): the app's icon + name in the title; click = the list of apps, pick one = the
// whole page shows that app (remembered in this browser and in the address, ?app=)
function switcher() {
  if (!APPS.length) return `<h1>Echo stats</h1>`;
  const a = curApp(), icon = (x) => x.icon ? `<img src="${esc(x.icon)}" alt="" width="28" height="28">` : `<span class="swn">${esc(x.name[0])}</span>`;
  const item = (x) => `<button class="swi" role="menuitemradio" aria-checked="${x.id === APP}" data-app="${esc(x.id)}">${icon(x)}
    <span class="swt"><b>${esc(x.name)}</b>${x.note ? `<span class="sub">${esc(x.note)}</span>` : ""}</span><span class="swk" aria-hidden="true">${x.id === APP ? "✓" : ""}</span></button>`;
  return `<div class="sw"><button id="swb" aria-haspopup="menu" aria-expanded="false" aria-controls="swm" title="Switch app">${icon(a)}<h1>${esc(a.name)} stats</h1><span class="swc" aria-hidden="true">▾</span></button>
    <div class="swm" id="swm" role="menu" aria-label="Sonela apps" hidden><div class="swh">Sonela apps</div>${APPS.map(item).join("")}</div></div>`;
}
function switchTo(id) {
  if (id === APP) return swOpen(false);
  APP = id;
  try { localStorage.setItem("sonela_admin_app", id); } catch { }
  history.replaceState(null, "", "?app=" + encodeURIComponent(id) + location.hash);
  const h = document.querySelector(".sw h1"); if (h) h.textContent = appName() + " stats…";
  swOpen(false); load(true);
}
function swOpen(on) {
  const m = $("#swm"), b = $("#swb"); if (!m || !b) return;
  m.hidden = !on; b.setAttribute("aria-expanded", String(on));
  if (on) { const c = m.querySelector('[aria-checked="true"]') || m.querySelector(".swi"); if (c) c.focus(); }
}
if (APPS.length) {
  document.addEventListener("click", (e) => {
    const t = e.target.closest && e.target;
    if (t && t.closest("#swb")) return swOpen($("#swm").hidden);
    const it = t && t.closest(".swi"); if (it) return switchTo(it.dataset.app);
    if (!(t && t.closest("#swm"))) swOpen(false);
  });
  document.addEventListener("keydown", (e) => {
    const m = $("#swm"); if (!m || m.hidden) return;
    const items = [...m.querySelectorAll(".swi")], i = items.indexOf(document.activeElement);
    if (e.key === "Escape") { swOpen(false); $("#swb").focus(); e.stopPropagation(); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); const n = items[(i + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]; if (n) n.focus(); }
  }, true);
  const st = document.createElement("style");
  st.textContent = `.sw{position:relative}#swb{display:flex;align-items:center;gap:10px;background:none;border:1px solid transparent;padding:4px 10px 4px 4px;margin-left:-5px;border-radius:12px}
    #swb:hover,#swb[aria-expanded="true"]{border-color:var(--line);background:var(--card)}#swb img,.swi img,.swn{width:28px;height:28px;border-radius:8px;flex:none;object-fit:contain}
    .swn{display:grid;place-items:center;background:var(--accent);color:#fff;font-weight:700}.swc{color:var(--muted);font-size:12px}
    .swm{position:absolute;left:-5px;top:calc(100% + 6px);z-index:30;min-width:250px;background:var(--card);border:1px solid var(--line);border-radius:12px;padding:6px;box-shadow:0 10px 30px rgba(0,0,0,.3)}
    .swh{color:var(--muted);font-size:11.5px;font-weight:600;text-transform:uppercase;letter-spacing:.06em;padding:6px 8px 4px}
    .swi{display:flex;align-items:center;gap:10px;width:100%;text-align:left;border:0;background:none;padding:8px;border-radius:8px}
    .swi:hover,.swi:focus-visible{background:color-mix(in srgb,var(--text) 7%,transparent);outline:none}.swi[aria-checked="true"]{background:color-mix(in srgb,var(--accent) 14%,transparent)}
    .swt{display:flex;flex-direction:column;flex:1;min-width:0}.swt .sub{font-size:12px}.swk{color:var(--accent);font-weight:700}`;
  document.head.appendChild(st);
}
let key = ""; try { localStorage.removeItem("echo_admin_key"); sessionStorage.removeItem("echo_admin_key"); key = localStorage.getItem("echo_admin_token") || ""; } catch { }
const auth = (extra) => ({ authorization: "Bearer " + key, ...(extra || {}) });

function login(msg) {
  $("#app").innerHTML = `<div class="login"><h1>${APPS.length ? "Sonela admin" : "Echo stats"}</h1><div class="sub">Sign in with your email - we'll send you a code.</div>
    <input id="em" type="email" placeholder="Email" autocomplete="email"><button id="go">Send code</button>
    <div id="step2" style="display:none"><input id="cd" inputmode="numeric" maxlength="6" placeholder="6-digit code" autocomplete="one-time-code"><button id="ok">Sign in</button></div>
    <div class="err" id="er">${msg ? esc(msg) : ""}</div></div>`;
  const post = async (path, b) => { const r = await fetch(API + path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(b) }); return [r, await r.json().catch(() => ({}))]; };
  $("#go").onclick = async () => {
    const email = $("#em").value.trim(); if (!email) return;
    $("#go").disabled = true; $("#er").textContent = "";
    try { const [r, j] = await post("/auth/start", { email, admin: true }); if (!r.ok) throw new Error(j.error || "Error " + r.status); } catch (e) { $("#er").textContent = e.message; $("#go").disabled = false; return; }
    $("#step2").style.display = ""; $("#er").textContent = "Check your email for the code."; $("#cd").focus();
  };
  $("#ok").onclick = async () => {
    try {
      const [r, j] = await post("/auth/verify", { email: $("#em").value.trim(), code: $("#cd").value, admin: true });
      if (!r.ok || !j.token) throw new Error(j.error || "Error " + r.status);
      key = j.token; try { localStorage.setItem("echo_admin_token", key); } catch { } load();
    } catch (e) { $("#er").textContent = e.message; }
  };
  $("#em").onkeydown = (e) => { if (e.key === "Enter") $("#go").click(); };
  $("#cd").onkeydown = (e) => { if (e.key === "Enter") $("#ok").click(); };
  $("#em").focus();
}

async function load(manual) {
  if (!key) return login();
  const re = $("#re"); if (re && manual) { re.disabled = true; re.textContent = "Refreshing…"; }
  const y = window.scrollY;
  let r;
  const u = statsUrl();
  LOADING = true;
  try { r = await fetch(u + (u.includes("?") ? "&" : "?") + "days=" + SPAN + "&tz=" + (TZQ[TZ] || "utc"), { headers: auth() }); } catch { LOADING = false; return login("Couldn't reach echoclip.link"); }
  LOADING = false;
  if (r.status === 403) { const j = await r.json().catch(() => ({})); try { localStorage.removeItem("echo_admin_token"); } catch { } key = ""; return login((j.error || "Signed out - sign in again")); }
  if (!r.ok) return login("Error " + r.status);
  draw(await r.json());
  window.scrollTo(0, y); // a refresh keeps your place (tab, filters and scroll)
}

function tile(k, v, s, cls) { return `<div class="tile ${cls || ""}"><div class="k">${k}</div><div class="v">${v}</div>${s ? `<div class="s">${s}</div>` : ""}</div>`; }

// ----- charts (18 Nov 2026): HTML/CSS columns + bars so text stays sharp at any width. A y axis with clean ticks and
// gridlines, dates under the columns, the newest value printed on its column, a legend for 2+ series, and one tooltip
// with every series of the hovered day. Colours = .s1..s5 (admin.html, checked for colour-blind safety in both themes).
const CH = {}; // chart id -> {labels, series} for the tooltip
let chN = 0;
const nf = (v) => (Math.round(v * 100) / 100).toLocaleString();
// clean axis top + step: 1 / 2 / 2.5 / 5 x 10^n, about 4 gridlines
function niceAxis(max) {
  if (!(max > 0)) return { top: 4, step: 1 };
  const raw = max / 4, p = Math.pow(10, Math.floor(Math.log10(raw)));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * p).find((s) => s >= raw);
  const st = step < 1 && max >= 4 ? 1 : step;
  return { top: Math.ceil(max / st) * st, step: st };
}
const shortDay = (d) => new Date(d + "T12:00:00Z").toLocaleDateString(undefined, { day: "numeric", month: "short" });
// colChart: labels = day strings (oldest .. newest), series = [{name, vals, c: 1..5}], stacked columns
// 29 Nov 2026, for the date bar: head = HTML in place of the title (the chart's tabs), dim(day) = shown faintly (outside
// the range), sel = the picked day (its number shows too), pick = a click picks that day
function colChart({ title, sub, labels, series, h = 170, unit = "", head, dim, sel, pick }) {
  const id = "ch" + (++chN);
  const tot = labels.map((_, i) => series.reduce((a, s) => a + (s.vals[i] || 0), 0));
  const { top, step } = niceAxis(Math.max(...tot));
  CH[id] = { labels, series, unit, pick };
  const ticks = []; for (let v = 0; v <= top + 1e-9; v += step) ticks.push(v);
  const n = labels.length, every = n > 60 ? 14 : n > 20 ? 7 : n > 10 ? 3 : 1;
  const cols = labels.map((d, i) => {
    const segs = series.map((s) => s.vals[i] || 0 ? `<i class="s${s.c}" style="height:${(s.vals[i] / top * 100).toFixed(2)}%"></i>` : "").reverse().join("");
    const last = (i === n - 1 || d === sel) && tot[i] > 0 ? `<b class="cc-val" style="bottom:${(tot[i] / top * 100).toFixed(2)}%">${nf(tot[i])}${unit}</b>` : "";
    const cls = (dim && dim(d) ? " dim" : "") + (d === sel ? " sel" : "");
    return `<div class="cc-col${cls}" data-ch="${id}" data-i="${i}"${pick ? " data-pick" : ""} tabindex="0" aria-label="${esc(shortDay(d))}: ${nf(tot[i])}${unit}"><div class="cc-stk">${segs}</div>${last}</div>`;
  }).join("");
  const xl = labels.map((d, i) => `<span style="left:${((i + .5) / n * 100).toFixed(2)}%">${(n - 1 - i) % every === 0 ? esc(dayName(d)) : ""}</span>`).join("");
  const grid = ticks.map((v) => `<div class="cc-g" style="bottom:${(v / top * 100).toFixed(2)}%"><span>${nf(v)}</span></div>`).join("");
  const legend = series.length > 1 ? `<div class="cc-lg">${series.map((s) => `<span><i class="s${s.c}"></i>${esc(s.name)}</span>`).join("")}</div>` : "";
  const body = `<div class="cc-h"><div>${head || `<div class="cc-t">${esc(title)}</div>${sub ? `<div class="sub">${sub}</div>` : ""}`}</div>${legend}</div>
    <div class="cc-plot" style="height:${h}px">${grid}<div class="cc-cols">${cols}</div></div><div class="cc-x">${xl}</div>`;
  return head ? body : `<div class="card cc">${body}</div>`;
}
// hbars: one bar per row, sorted by value, value at the bar's tip (e.g. CPU per graphics card)
function hbars({ title, sub, rows, unit = "", max }) {
  if (!rows.length) return "";
  const m = max || Math.max(...rows.map((r) => r.v)) || 1;
  return `<div class="card hb"><div class="cc-t">${esc(title)}</div>${sub ? `<div class="sub">${sub}</div>` : ""}
    ${rows.map((r) => `<div class="hb-r" title="${esc(r.k)}: ${nf(r.v)}${unit}${r.note ? " · " + esc(r.note) : ""}"><div class="hb-k"><div class="hb-n">${esc(r.k)}</div>${r.note ? `<div class="sub">${esc(r.note)}</div>` : ""}</div>
      <div class="hb-t"><i class="s${r.c || 1}" style="width:${Math.max(.5, r.v / m * 100).toFixed(2)}%"></i><b>${nf(r.v)}${unit}</b></div></div>`).join("")}</div>`;
}
// sparkline for a stat tile: the series in a muted line, the newest point in the accent
function spark(vals) {
  if (!vals || vals.length < 2) return "";
  const mx = Math.max(1, ...vals), W = 100, H = 28, x = (i) => (i / (vals.length - 1) * W).toFixed(2), y = (v) => (H - 2 - v / mx * (H - 4)).toFixed(2);
  const d = vals.map((v, i) => `${i ? "L" : "M"}${x(i)} ${y(v)}`).join("");
  return `<svg class="spark" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" aria-hidden="true"><path d="${d}"/></svg>`;
}
// change vs the days before: full days only (21 Nov 2026 review: today isn't over, so "this week" with today in it read
// "▼" every morning). 7 full days vs the 7 before when there's enough data (14 days of data: 6 vs 6). Up = good unless told otherwise.
function delta(vals, upGood = true) {
  if (!vals || vals.length < 13) return "";
  const n = Math.min(7, Math.floor((vals.length - 1) / 2));
  const a = vals.slice(-1 - n, -1).reduce((x, y) => x + y, 0), b = vals.slice(-1 - 2 * n, -1 - n).reduce((x, y) => x + y, 0);
  // 18 Nov 2026: the real difference ("+40 vs last week"), not a percentage - "▲ 1000%" from 4 to 44 said nothing
  const dlt = a - b, span = n === 7 ? "the week before" : `the ${n} days before`;
  if (!dlt) return `<span class="dl">same as ${span}</span>`;
  return `<span class="dl ${(dlt > 0) === upGood ? "up" : "down"}" title="the ${n} full days before today: ${a} · the ${n} before those: ${b} (daily numbers added up)">${dlt > 0 ? "▲ +" : "▼ −"}${Math.abs(dlt).toLocaleString()} vs ${span}</span>`;
}
// stat tile with an optional sparkline + delta
function stat(k, v, s, vals, upGood) {
  // the line ends yesterday: today's half-finished day would always look like a drop
  return `<div class="tile"><div class="k">${k}</div><div class="v">${v}</div>${vals ? delta(vals, upGood) : ""}${s ? `<div class="s">${s}</div>` : ""}${spark(vals && vals.slice(0, -1))}</div>`;
}
// one tooltip for every chart: the day + each series (value first), total when stacked
function chartTips() {
  let tip = $("#cctip"); if (!tip) { tip = document.createElement("div"); tip.id = "cctip"; tip.hidden = true; document.body.appendChild(tip); }
  const show = (col, x, y) => {
    const c = CH[col.dataset.ch], i = +col.dataset.i; if (!c) return;
    tip.replaceChildren();
    const h = document.createElement("div"); h.className = "tt-h"; h.textContent = dayName(c.labels[i]); tip.appendChild(h);
    let t = 0;
    for (const s of c.series) { const v = s.vals[i] || 0; t += v;
      const r = document.createElement("div"); r.className = "tt-r";
      const key = document.createElement("i"); key.className = "s" + s.c; const b = document.createElement("b"); b.textContent = nf(v) + c.unit;
      const nm = document.createElement("span"); nm.textContent = s.name; r.append(key, b, nm); tip.appendChild(r); }
    if (c.series.length > 1) { const r = document.createElement("div"); r.className = "tt-r tt-t"; const b = document.createElement("b"); b.textContent = nf(t) + c.unit; const nm = document.createElement("span"); nm.textContent = "in all"; r.append(document.createElement("i"), b, nm); tip.appendChild(r); }
    if (c.pick) { const r = document.createElement("div"); r.className = "tt-n"; r.textContent = "click: this day's numbers below"; tip.appendChild(r); }
    tip.hidden = false;
    const r = tip.getBoundingClientRect(), px = Math.min(window.innerWidth - r.width - 8, x + 14), py = Math.max(8, y - r.height - 12);
    tip.style.left = px + "px"; tip.style.top = py + "px";
  };
  document.addEventListener("pointermove", (e) => { const col = e.target.closest && e.target.closest(".cc-col"); if (col) show(col, e.clientX, e.clientY); else tip.hidden = true; });
  document.addEventListener("focusin", (e) => { const col = e.target.closest && e.target.closest(".cc-col"); if (col) { const r = col.getBoundingClientRect(); show(col, r.right, r.top + 40); } });
  document.addEventListener("focusout", () => { tip.hidden = true; });
}
chartTips();

// ----- Overview: what needs a look (18 Nov 2026) - everything here comes from the same /admin/stats answer; open reports
// arrive a moment later (drawMods). Each line links to the tab with the details. Status = icon + word, never colour alone.
function attention(j) {
  // 18 Nov 2026: only things worth acting on - no FYIs - and each one can be dismissed (×). A dismissed line
  // comes back only when its number grows (kept in this browser).
  const items = [], add = (id, n, lvl, text, tab) => items.push({ id, n, lvl, text, tab });
  const K = (j.site && j.site.keys) || {};
  const cr = {}; for (const x of Object.keys(K)) { const m = x.match(/^crash:[a-z]+:(.+)$/); if (m && K[x][1]) cr[m[1]] = (cr[m[1]] || 0) + K[x][1]; }
  for (const v of Object.keys(cr).sort((a, b) => vcmp(b, a))) add("crash:" + v, cr[v], "serious", `${cr[v]} sent log${cr[v] === 1 ? "" : "s"} with an Echo crash this week on ${v}`, "apps");
  for (const r of j.releases || []) if (r.paused) add("paused:" + r.version, 1, "warning", `Updates to ${r.version} are paused - nobody gets it as an update`, "apps");
  if ((j.over || []).length) add("over", j.over.length, "warning", `${j.over.length} Echo Cloud account${j.over.length === 1 ? " is" : "s are"} over the plan - clips go after 30 days`, "cloud");
  // soft_fixable (26 Nov 2026): leaves out cards that have no video encoder at all (server NO_ENCODER_GPUS); older server: all
  const pc = j.perf_cpu, soft = pc && (pc.soft_fixable != null ? pc.soft_fixable : (pc.enc || []).filter((r) => /x264/i.test(r.k || "")).reduce((a, r) => a + r.pcs, 0));
  if (soft) add("x264", soft, "serious", `Echo had to use the software encoder on ${soft} day${soft === 1 ? "" : "s"} of PC use in the last 30 days - no graphics encoder worked there`, "perf");
  const gone = attDismissed(), shown = items.filter((x) => !(gone[x.id] >= x.n));
  const ICON = { serious: "▲", warning: "!" }, WORD = { serious: "Look at", warning: "Heads up" };
  const li = (x) => `<div class="att ${x.lvl}" data-id="${esc(x.id)}" data-n="${x.n}"><span class="att-i" aria-hidden="true">${ICON[x.lvl]}</span><span class="att-w">${WORD[x.lvl]}</span><a class="att-t" href="#${x.tab}">${esc(x.text)}</a><button class="att-x" title="Dismiss - it comes back if this number grows" aria-label="Dismiss">×</button></div>`;
  return `<h2>Needs attention</h2><div class="card atts" id="atts">
    <div class="att serious" id="attmod" hidden><span class="att-i" aria-hidden="true">▲</span><span class="att-w">Look at</span><a class="att-t" href="#mod"></a></div>
    ${shown.map(li).join("")}
    <div class="att good" id="attok"${shown.length ? " hidden" : ""}><span class="att-i" aria-hidden="true">✓</span><span class="att-w">All good</span><span class="att-t">nothing to look at</span></div></div>`;
}
const attDismissed = () => { try { return JSON.parse(localStorage.getItem("echo_admin_dismissed") || "{}"); } catch { return {}; } };
document.addEventListener("click", (e) => {
  const x = e.target.closest && e.target.closest(".att-x"); if (!x) return;
  const row = x.closest(".att"), d = attDismissed(); d[row.dataset.id] = +row.dataset.n;
  try { localStorage.setItem("echo_admin_dismissed", JSON.stringify(d)); } catch { }
  row.remove();
  const box = $("#atts"); if (box && !box.querySelector(".att:not(.good):not([hidden])")) { const ok = $("#attok"); if (ok) ok.hidden = false; }
});
// ----- the date bar (29 Nov 2026): one control for the Overview's numbers and the whole Apps tab - Today, Yesterday,
// 7 / 14 / 30 / 90 days - and ‹ › page back one range at a time, as far back as the counting goes. The server sends SPAN
// days of daily numbers (?days=); paging further back asks it for more. Days are UTC days, like the server counts them.
const RANGES = [["1", "Today"], ["y", "Yesterday"], ["7", "7 days"], ["14", "14 days"], ["30", "30 days"], ["90", "90 days"]];
let RG = "1", OFF = 0, SEL = "", CT = "pcs", SPAN = 60, J = null, LOADING = false;
let D = {}, FIRST = "", SRV = "", VDAY = ""; // per-day numbers, the first counted day, the server's UTC day, the day "Today" shows
const dayAdd = (d, n) => new Date(Date.parse(d + "T12:00:00Z") + n * 864e5).toISOString().slice(0, 10);
const dayDiff = (a, b) => Math.round((Date.parse(a + "T12:00:00Z") - Date.parse(b + "T12:00:00Z")) / 864e5);
const dayName = (d) => d === VDAY ? "Today" : d === dayAdd(VDAY, -1) ? "Yesterday" : shortDay(d);
const EMPTY = { win: 0, lin: 0, ret: 0, inst: 0, dl: 0, vis: 0, v: {} };
const at = (d) => D[d] || EMPTY;
function dayData(j) {
  const out = {}, g = (d) => out[d] || (out[d] = { win: 0, lin: 0, ret: 0, inst: 0, dl: 0, vis: 0, v: {} });
  for (const r of (j.apps && j.apps.rows) || []) {
    const p = g(r.day);
    if (r.k === "app:windows") p.win += r.n; else if (r.k === "app:linux") p.lin += r.n;
    else if (r.k.startsWith("appr:")) p.ret += r.n;
    else if (r.k.startsWith("inst:")) p.inst += r.n;
    else if (r.k.startsWith("appv:")) { const [, os, v] = r.k.split(":"); (p.v[v] = p.v[v] || { windows: 0, linux: 0 })[os] += r.n; }
    else if (r.k.startsWith("appch:")) { const [, os, ch] = r.k.split(":"); const c = (p.ch = p.ch || {}); (c[ch] = c[ch] || { windows: 0, linux: 0 })[os] += r.n; }
    else if (r.k.startsWith("appc:")) { const [, , v, cc] = r.k.split(":"); const c = (p.c = p.c || {}); (c[v] = c[v] || {})[cc] = (c[v][cc] || 0) + r.n; }
  }
  for (const x of (j.site && j.site.daily) || []) { const p = g(x.day); p.dl = x.downloads || 0; p.vis = x.visitors || 0; }
  return out;
}
function rangeWin() {
  const s = RG === "1" || RG === "y" ? 1 : +RG, end = dayAdd(VDAY, -((RG === "y" ? 1 : 0) + OFF * s)), start = dayAdd(end, 1 - s);
  return { s, start, end, days: [...Array(s)].map((_, i) => dayAdd(start, i)) };
}
const pcsOf = (x) => x.win + x.lin;
const sumOf = (days, f) => days.reduce((a, d) => a + f(at(d)), 0);
const avgOf = (days, f) => sumOf(days, f) / Math.max(1, days.length);
const n1 = (v) => (Math.round(v * 10) / 10).toLocaleString();
// the range's number against the same number of days just before it - full days only (today isn't over, so it would
// read "▼" every morning). Up = good unless told otherwise.
function cmpLine(w, f, avg, upGood = true) {
  const full = w.days.filter((d) => d < SRV);
  if (!full.length) { const y = f(at(dayAdd(w.end, -1))); return `<span class="dl" title="today isn't over yet, so no arrow">${n1(y)} the day before</span>`; }
  const prev = full.map((d) => dayAdd(d, -full.length));
  if (FIRST && prev[0] < FIRST) return `<span class="dl">counting started ${esc(shortDay(FIRST))}</span>`;
  const a = avg ? avgOf(full, f) : sumOf(full, f), b = avg ? avgOf(prev, f) : sumOf(prev, f), dlt = Math.round((a - b) * 10) / 10;
  const span = full.length === 1 ? "the day before" : `the ${full.length} days before`;
  const why = `${full.length < w.days.length ? "full days only (today isn't over) · " : ""}${avg ? "per day" : "added up"}: ${n1(a)} · the ${full.length === 1 ? "day" : full.length + " days"} before: ${n1(b)}`;
  if (!dlt) return `<span class="dl" title="${esc(why)}">same as ${span}</span>`;
  return `<span class="dl ${(dlt > 0) === upGood ? "up" : "down"}" title="${esc(why)}">${dlt > 0 ? "▲ +" : "▼ −"}${n1(Math.abs(dlt))} vs ${span}</span>`;
}
// a small line under a tile: the 30 days up to the range's end (never today, it isn't over); hover = that day's number
const SP = {}; let spN = 0;
function spark2(w, f, name) {
  const end = w.end < SRV ? w.end : dayAdd(SRV, -1);
  let days = [...Array(30)].map((_, i) => dayAdd(end, i - 29)); if (FIRST) days = days.filter((d) => d >= FIRST);
  if (days.length < 2) return "";
  const vals = days.map((d) => f(at(d))), mx = Math.max(1, ...vals), W = 200, H = 30;
  const pts = vals.map((v, i) => `${(i / (vals.length - 1) * W).toFixed(1)},${(H - 2 - v / mx * (H - 5)).toFixed(1)}`).join(" ");
  const id = "sp" + (++spN); SP[id] = { days, vals, name };
  return `<svg class="spark2" data-sp="${id}" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" aria-hidden="true"><polygon points="0,${H} ${pts} ${W},${H}"/><polyline points="${pts}"/><line x1="-9" x2="-9" y1="0" y2="${H}"/></svg>`;
}
document.addEventListener("pointermove", (e) => {
  const g = e.target.closest && e.target.closest(".spark2"), tip = $("#cctip");
  document.querySelectorAll(".spark2.on").forEach((x) => { if (x !== g) { x.classList.remove("on"); const l = x.querySelector("line"); l.setAttribute("x1", -9); l.setAttribute("x2", -9); } });
  if (!g || !tip) return;
  const s = SP[g.dataset.sp]; if (!s) return;
  const r = g.getBoundingClientRect(), i = Math.max(0, Math.min(s.vals.length - 1, Math.round((e.clientX - r.left) / r.width * (s.vals.length - 1))));
  const x = (i / (s.vals.length - 1) * 200).toFixed(1), l = g.querySelector("line"); l.setAttribute("x1", x); l.setAttribute("x2", x); g.classList.add("on");
  tip.replaceChildren();
  const h = document.createElement("div"); h.className = "tt-h"; h.textContent = dayName(s.days[i]); tip.appendChild(h);
  const row = document.createElement("div"); row.className = "tt-r"; const b = document.createElement("b"); b.textContent = n1(s.vals[i]);
  const nm = document.createElement("span"); nm.textContent = s.name; row.append(b, nm); tip.appendChild(row);
  tip.hidden = false;
  const tr = tip.getBoundingClientRect();
  tip.style.left = Math.min(window.innerWidth - tr.width - 8, e.clientX + 14) + "px"; tip.style.top = Math.max(8, e.clientY - tr.height - 12) + "px";
});
// the Returning tile's hover box (4 Dec 2026): of that day's PCs, how many were there the day before (the tile's number),
// how many came back after 2-14 days away, and how many weren't seen in the 14 days before. Same box as the charts'.
function backTip(tile, tip) {
  const d = tile.dataset.back, x = J && J.apps && J.apps.uniq && J.apps.uniq.back && J.apps.uniq.back[d];
  if (!x || !tip) return;
  const ret = +tile.dataset.ret || 0, all = +tile.dataset.all || 0, away = Math.max(0, all - ret - x.b);
  const el = (tag, cls, txt) => { const e = document.createElement(tag); if (cls) e.className = cls; if (txt != null) e.textContent = txt; return e; };
  const row = (n, t, key, cls) => { const r = el("div", "tt-r" + (cls ? " " + cls : "")); r.append(el("i", key || ""), el("b", "", n.toLocaleString()), el("span", "", t)); return r; };
  tip.replaceChildren(el("div", "tt-h", `Back within 14 days · ${dayName(d)}`),
    row(ret, "also there the day before", "s1"), row(x.b, "back after 2–14 days away", "s2"),
    row(ret + x.b, "back within 14 days", "", "tt-t"), row(away, "not seen in the 14 days before (new, or away longer)"),
    el("div", "tt-n", x.k < 14 ? `only ${x.k} days before this one are known` : `of ${all.toLocaleString()} PCs that day · told apart by internet address + system`));
  tip.hidden = false;
  const r = tile.getBoundingClientRect(), tr = tip.getBoundingClientRect();
  tip.style.left = Math.max(8, Math.min(window.innerWidth - tr.width - 8, r.left)) + "px";
  tip.style.top = (r.bottom + 6 + tr.height > window.innerHeight ? Math.max(8, r.top - tr.height - 6) : r.bottom + 6) + "px";
}
// after the chart and line tips (they hide the box first), so the tile's box wins anywhere on the tile but its line
document.addEventListener("pointermove", (e) => { const t = e.target.closest && !e.target.closest(".spark2") && e.target.closest(".tile[data-back]"); if (t) backTip(t, $("#cctip")); });
document.addEventListener("focusin", (e) => { const t = e.target.closest && e.target.closest(".tile[data-back]"); if (t) backTip(t, $("#cctip")); });
// a headline tile: the range's number, the change against the days before, a line, and a click opens its tab
function rtile(k, v, cmp, s, sp, go) {
  const t = TABS.find((x) => x[0] === go), on = VIS.some((x) => x[0] === go);
  return `<a class="tile rt" ${on ? `href="#${go}" title="Open ${esc(t[1])}"` : ""}><div class="k">${k}${on ? `<span class="go" aria-hidden="true">→</span>` : ""}</div><div class="v">${v}</div>${cmp}${s ? `<div class="s">${s}</div>` : ""}${sp}</a>`;
}
function headTiles(j, w, I) {
  const lite = !!j.lite, nm = esc(appName()), many = w.s > 1, out = [];
  const pc = (f) => many ? n1(avgOf(w.days, f)) : sumOf(w.days, f).toLocaleString();
  if (j.apps) {
    out.push(rtile(`PCs with ${nm}${many ? " a day" : ""}`, pc(pcsOf), cmpLine(w, pcsOf, true),
      `${pc((x) => x.win)} Windows · ${pc((x) => x.lin)} Linux${many ? " · average per day" : ""}`, spark2(w, pcsOf, lite ? "in use" : "PCs"), "apps"));
    // one day: hovering the tile shows who came back within 14 days (backTip)
    const bk = !many && j.apps.uniq && j.apps.uniq.back && j.apps.uniq.back[w.end] ? ` data-back="${w.end}" data-ret="${sumOf(w.days, (x) => x.ret)}" data-all="${sumOf(w.days, pcsOf)}"` : "";
    if (!lite) out.push(rtile(`Returning${many ? " a day" : ""}`, pc((x) => x.ret), cmpLine(w, (x) => x.ret, true), "also checked in the day before", spark2(w, (x) => x.ret, "returning"), "apps").replace('class="tile rt"', 'class="tile rt"' + bk));
  }
  const inst = j.apps ? sumOf(w.days, (x) => x.inst) : I.d1;
  out.push(rtile("New installs", inst.toLocaleString(), j.apps ? cmpLine(w, (x) => x.inst) : "", lite ? `${I.total.toLocaleString()} in all` : `${I.total.toLocaleString()} since 10 Nov 2026`, j.apps ? spark2(w, (x) => x.inst, "new installs") : "", "apps"));
  if (j.site) {
    const dl = sumOf(w.days, (x) => x.dl), vis = sumOf(w.days, (x) => x.vis);
    out.push(rtile("Downloads", dl.toLocaleString(), cmpLine(w, (x) => x.dl), lite ? "clicks on sonela.app's download links" : vis ? `about ${Math.round(dl / vis * 100)}% of the visitors` : "from the website", spark2(w, (x) => x.dl, "downloads"), lite ? "apps" : "web"));
    if (!lite) out.push(rtile("Visitors", vis.toLocaleString(), cmpLine(w, (x) => x.vis), "a person counts once a day", spark2(w, (x) => x.vis, "visitors"), "web"));
  }
  const lab = w.s === 1 ? dayName(w.end) : `${shortDay(w.start)} – ${shortDay(w.end)}`;
  return `<h2>${esc(lab)}${many ? ' <span class="h2n">added up, or per day where it says so</span>' : ""}</h2><div class="grid rts">${out.join("")}</div>`;
}
// ----- Overview: from a website visit to a running copy, for the range picked (a week at least)
function funnel2(j, w, I) {
  const fw = w.s >= 7 ? w : { s: 7, start: dayAdd(w.end, -6), end: w.end, days: [...Array(7)].map((_, i) => dayAdd(w.end, i - 6)) };
  const note = w.s >= 7 ? "" : `${shortDay(fw.start)} – ${shortDay(fw.end)} · a funnel needs a week`;
  let steps;
  if (j.lite) {
    steps = [["Downloads", sumOf(fw.days, (x) => x.dl), "download clicks, added up"], ["New installs", sumOf(fw.days, (x) => x.inst), ""],
      ["Apps per day", Math.round(avgOf(fw.days, pcsOf) * 10) / 10, "average over these days"]];
  } else {
    // different PCs: only for the last 7 / 14 days, and only once the server has counted that long (since 18 Nov 2026)
    const U = j.apps && j.apps.uniq, uk = fw.end === SRV && (fw.s === 7 || fw.s === 14) && U && U.since && U.since <= fw.start ? U[String(fw.s)] : null;
    const vis = sumOf(fw.days, (x) => x.vis), dl = sumOf(fw.days, (x) => x.dl);
    steps = [["Website visits", vis, "a person counts once a day"], ["Downloads from the site", dl, vis ? `about ${Math.round(dl / vis * 100)}% of the visits` : ""],
      ["New installs", sumOf(fw.days, (x) => x.inst), "from every source: the site, GitHub, winget…"],
      uk ? [`PCs with ${appName()}`, uk.total, "different PCs, new and old (told apart by internet address)"]
        : [`PCs with ${appName()} a day`, Math.round(avgOf(fw.days, pcsOf) * 10) / 10, "average per day (different PCs: the last 7 or 14 days)"]];
  }
  const mx = Math.max(1, ...steps.map((x) => x[1]));
  return `<h2>${j.lite ? "Downloads to apps in use" : `From a visit to a running ${esc(appName())}`}${note ? ` <span class="h2n">${esc(note)}</span>` : ""}</h2>
    <div class="card fun">${steps.map(([l, v, s]) => `<div><div class="k">${esc(l)}</div><div class="v">${v.toLocaleString()}</div><div class="s">${esc(s) || "&nbsp;"}</div><div class="fbar"><i style="width:${(v / mx * 100).toFixed(1)}%"></i></div></div>`).join("")}</div>`;
}
// the same lines as one compact list: a name (with a small note), the number, and the rest of it on the right
const lrow = (k, small, n, x) => `<div class="lr"><span class="lk">${k}${small ? `<small>${small}</small>` : ""}</span><span class="ln">${n}</span><span class="lx">${x || ""}</span></div>`;
function peopleMoney(j, I) {
  if (j.lite) return `<h2>People</h2><div class="card lst">${lrow(`${esc(appName())} installs`, "all time", I.total.toLocaleString(), I.total ? `${I.windows} Windows · ${I.linux} Linux` : "no installs counted yet")}</div>`;
  const m = j.money || { currency: "EUR", r2_usd_month: 0, domain_usd_month: 0, net_month: 0, gross_month: 0, paying: 0 }, cur = m.currency;
  const left = m.net_month - (m.r2_usd_month + m.domain_usd_month), u = j.users || {}, a = j.active || {}, sh = j.shares || {};
  const verdict = left >= 0 ? `<span class="pill good">▲ pays for itself</span>` : `<span class="pill bad">▼ costs you money</span>`;
  const extra = (m.discounted_free ? ` · ${m.discounted_free} free via code` : "") + (m.unknown ? ` · ${m.unknown} older, not counted` : "");
  const people = [
    lrow("Echo installs", "since 10 Nov 2026 · counted from Echo 2.0.1 on (the first days include people updating from older versions)", I.total.toLocaleString(), `${I.windows} Windows · ${I.linux} Linux`),
    lrow("Echo Cloud accounts", "", (u.total || 0).toLocaleString(), `+${u.new_1d} in 24 h · +${u.new_7d} in 7 days · +${u.new_30d} in 30 days`),
    lrow("Echo Cloud users", "last 24 h · your admin page not counted", a.d1 || 0, `${a.d7} in 7 days · ${a.d30} in 30 days`),
    lrow("Paying", u.total ? `${(u.paid / u.total * 100).toFixed(1)}% of accounts` : "", u.paid || 0, u.paid > m.paying ? `${u.paid - m.paying} with an unknown amount (older plans)` : ""),
    lrow("Over their plan", "", u.over || 0, u.over ? "clips get removed after 30 days" : "nobody"),
    lrow("Echo share links", "live now · removed ones not counted", sh.live || 0, `+${sh.new_7d} in 7 days · ${sh.total} saved${sh.lasso ? ` · Lasso: ${sh.lasso} more` : ""}`),
    lrow("Profiles", "", j.profiles ? j.profiles.total : 0, j.profiles ? `+${j.profiles.new_7d} this week · ${j.profiles.follows} follows` : ""),
  ].join("");
  const money_ = [
    lrow(`Left over ${verdict}`, "income after fees + VAT, minus costs (rough, on the low side)", money(left, cur)),
    lrow("Income", `${m.paying} paying · ${money(m.net_month, cur)} after Polar + VAT${extra}`, money(m.gross_month, cur)),
    lrow("Storage cost (R2)", `${gb(j.storage && j.storage.used_bytes)} stored · first 10 GB free`, "$" + m.r2_usd_month.toFixed(2)),
    lrow("Domain", "echoclip.link, $7.20 a year", "$" + m.domain_usd_month.toFixed(2)),
  ].join("");
  return `<div class="two pm"><div><h2>People ${VIS.some((x) => x[0] === "cloud") ? '<a class="h2a" href="#cloud">Echo Cloud →</a>' : ""}</h2><div class="card lst">${people}</div></div>
    <div><h2>Money per month</h2><div class="card lst">${money_}</div>
    <h2>Kept on the server</h2><div class="card lst">${lrow("Logs on file", 'sent with "Send log", kept 14 days', j.logs || 0, j.backup ? "last backup " + esc(j.backup.replace("backups/db-", "").replace(".json.gz", "")) : "no backup yet")}</div>
    ${keptLogs(j.log_list)}</div></div>`;
}
// the bar itself (drawn again with every change)
function rangeBar(w) {
  const lab = w.s === 1 ? dayName(w.end) : `${shortDay(w.start)} – ${shortDay(w.end)}`;
  const sub = w.s === 1 ? dayStart(w.end) : `${w.s} ${zoneDay(w.start) ? "" : "UTC "}days`;
  const old = !FIRST || w.start <= FIRST;
  return `<button class="rarr" data-pg="-1" title="Further back (←)" aria-label="Further back"${old ? " disabled" : ""}>‹</button>
    <div class="rseg" role="group" aria-label="Date range">${RANGES.map(([r, l]) => `<button data-rg="${r}" aria-pressed="${r === RG}">${l}</button>`).join("")}</div>
    <button class="rarr" data-pg="1" title="Closer to today (→)" aria-label="Closer to today"${OFF ? "" : " disabled"}>›</button>
    <span class="rl"><b>${esc(lab)}</b> <span class="sub">${esc(sub)}${LOADING ? " · loading older days…" : ""}</span></span>`;
}
function rangePage(dir) {
  if (dir < 0) { const w = rangeWin(); if (FIRST && w.start <= FIRST) return; if (RG === "y") { RG = "1"; OFF = 2; } else OFF++; }
  else if (OFF > 0) OFF--;
  else return;
  SEL = ""; drawRange();
}
document.addEventListener("click", (e) => {
  const b = e.target.closest && e.target.closest("[data-rg],[data-pg],[data-ct],.cc-col[data-pick]"); if (!b || !J) return;
  if (b.dataset.rg) { RG = b.dataset.rg; OFF = 0; SEL = ""; drawRange(); }
  else if (b.dataset.pg) rangePage(+b.dataset.pg);
  else if (b.dataset.ct) { CT = b.dataset.ct; drawRange(); }
  else { const c = CH[b.dataset.ch]; if (c) { SEL = c.labels[+b.dataset.i]; $("#cctip").hidden = true; drawRange(); } }
});
// enough days loaded for this range (its days before it, the 30-day lines, the chart's 14 days at least)? If not, ask
// the server for more and draw again when they're here
function needMore(w) {
  let oldest = [dayAdd(w.start, -w.s), dayAdd(w.end, -29), dayAdd(w.end, 1 - Math.max(14, w.s))].sort()[0];
  if (FIRST && oldest < FIRST) oldest = FIRST;
  const need = dayDiff(SRV, oldest) + 2;
  if (need <= SPAN || SPAN >= 400) return false;
  SPAN = Math.min(400, need + 30);
  load();
  return true;
}
// everything that follows the date bar: the Overview's tiles, funnel and the Apps tab's chart, day box and versions
function drawRange() {
  const j = J; if (!j) return;
  const w = rangeWin(), I = j.installs || { total: 0, windows: 0, linux: 0, d1: 0, d7: 0 };
  const tip = $("#cctip"); if (tip) tip.hidden = true;
  needMore(w);
  const bar = $("#rbar"); if (bar) bar.innerHTML = rangeBar(w);
  const head = $("#ovhead"); if (head) head.innerHTML = headTiles(j, w, I) + funnel2(j, w, I);
  const ap = $("#aprange"); if (ap) ap.innerHTML = appsRange(j, w);
}
// ----- Apps & versions: one chart (PCs / versions / new installs / returning) for the range - at least 14 days
// shown, the days outside the range dimmed - a box with the clicked day's numbers, and the version table for the range
function appsRange(j, w) {
  const A = j.apps; if (!A) return "";
  const lite = !!A.lite, newest = A.latest, isNew = (v) => (newest ? vcmp(v, newest) >= 0 : null);
  const show = Math.max(14, w.s), cdays = [...Array(show)].map((_, i) => dayAdd(w.end, i - show + 1));
  if (!SEL || SEL < cdays[0] || SEL > w.end) SEL = w.end;
  const tabs = [["pcs", lite ? "In use" : "PCs"], ["ver", "Versions"], ["ins", "New installs"], ...(lite ? [] : [["ret", "Returning"]])];
  if (!tabs.some((t) => t[0] === CT)) CT = "pcs";
  let series;
  if (CT === "ver") {
    // the 4 most used versions in these days, newest first, the rest as "Older"
    const use = {}; for (const d of cdays) for (const v in at(d).v) use[v] = (use[v] || 0) + at(d).v[v].windows + at(d).v[v].linux;
    const top = Object.keys(use).filter((v) => use[v] > 0).sort((a, b) => use[b] - use[a]).slice(0, 4).sort((a, b) => vcmp(b, a));
    const vn = (d, v) => at(d).v[v] ? at(d).v[v].windows + at(d).v[v].linux : 0;
    series = top.map((v, i) => ({ name: v + (v === newest ? " (newest)" : newest && vcmp(v, newest) > 0 ? " (test build)" : ""), c: i + 1, vals: cdays.map((d) => vn(d, v)) }));
    if (Object.keys(use).length > top.length) series.push({ name: "Older", c: 5, vals: cdays.map((d) => Object.keys(at(d).v).filter((v) => !top.includes(v)).reduce((a, v) => a + vn(d, v), 0)) });
  } else if (CT === "ins") series = [{ name: "New installs", c: 3, vals: cdays.map((d) => at(d).inst) }];
  else if (CT === "ret") series = [{ name: "Returning", c: 4, vals: cdays.map((d) => at(d).ret) }];
  else series = [{ name: "Windows", c: 1, vals: cdays.map((d) => at(d).win) }, { name: "Linux", c: 2, vals: cdays.map((d) => at(d).lin) }];
  const SUB = { pcs: lite ? "copies used per day (each counted once a day)" : "different computers per day", ver: "computers per day on each version - how fast updates spread",
    ins: A.inst_note || "first start of a new copy (Echo 2.0.1+)", ret: "PCs that also checked in the day before" };
  const head = `<div class="ctabs" role="group" aria-label="Chart">${tabs.map(([k, l]) => `<button data-ct="${k}" aria-pressed="${k === CT}">${l}</button>`).join("")}</div><div class="sub">${SUB[CT]}</div>`;
  const chart = colChart({ head, labels: cdays, series, h: 200, dim: (d) => d < w.start, sel: SEL, pick: true });
  // the clicked day (or the range's last day) in numbers
  const x = at(SEL), all = pcsOf(x);
  let onNew = 0, old = 0; for (const v in x.v) { const n = x.v[v].windows + x.v[v].linux; if (isNew(v)) onNew += n; else old += n; }
  const pct = (n) => (onNew + old) ? Math.round(n / (onNew + old) * 100) + "%" : "-";
  const box = [[dayName(SEL), all, `${x.win} Windows · ${x.lin} Linux`], ...(lite ? [] : [["Returning", x.ret, "also checked in the day before"]]), ["New installs", x.inst, "first start of a new copy"],
    newest ? ["On the newest version", onNew, `${pct(onNew)} · newest is ${esc(newest)}`] : ["On the newest version", "-", "no release out yet"],
    ...(newest ? [["Outdated", old, old ? `${pct(old)} haven't updated yet` : "everyone is up to date"]] : []),
    [`${lite ? "In use" : "PCs"} per day`, n1(avgOf(w.days, pcsOf)), w.s === 1 ? "the day picked" : `average over the ${w.s} days picked`]];
  // versions for the range: different PCs where the server still knows them (15 days), else computer-days
  const U = A.uniq;
  const uk = U && U.since ? (w.s === 1 ? (U[w.end] ? w.end : null) : w.end === SRV && (w.s === 7 || w.s === 14) ? String(w.s) : null) : null;
  const lbl = w.s === 1 ? dayName(w.end) : `${shortDay(w.start)} – ${shortDay(w.end)}`;
  // 4 Dec 2026: how many PCs are on each update channel, up top (the table under the versions was easy to miss)
  const chs = uk && U[uk].ch, chN = (k) => (chs && chs[k] ? chs[k].windows + chs[k].linux : 0);
  if (chs) box.splice(box.length - 1, 0, ["Beta / Dev", `${chN("beta")} / ${chN("dev")}`, `update channels · Stable ${chN("stable").toLocaleString()}${chN("") ? ` · not known ${chN("")}` : ""}`]);
  const dbox = `<div class="dbox">${box.map(([l, v, s]) => `<div><div class="k">${l}</div><div class="v">${typeof v === "number" ? v.toLocaleString() : v}</div><div class="s">${s}</div></div>`).join("")}</div>`;
  const per = {}; for (const d of w.days) per[d] = at(d);
  const vnote = uk ? `each computer counted once, under its newest version${U.since > w.start ? ` · counting different PCs since ${esc(shortDay(U.since))} - older days aren't in it` : ""}`
    : w.s === 1 ? "the copies that checked in that day" : "over several days: computer-days (a computer counts once per day it checked in) - different PCs are only kept for the last 15 days, and only for today, yesterday, 7 and 14 days";
  // update speed: the 7 days up to the range's end
  const s7 = [...Array(7)].map((_, i) => dayAdd(w.end, i - 6));
  const onNewDay = (d) => { let a = 0, t = 0; for (const v in at(d).v) { const n = at(d).v[v].windows + at(d).v[v].linux; t += n; if (isNew(v)) a += n; } return t ? Math.round(a / t * 100) + "%" : "-"; };
  const speed = `<div class="wrap"><table><tr><th>Day</th>${s7.map((d) => `<th class="n">${d.slice(5)}</th>`).join("")}</tr>
    <tr><td>On newest</td>${s7.map((d) => `<td class="n">${onNewDay(d)}</td>`).join("")}</tr>
    <tr><td>${lite ? "Apps in use" : "Apps checked in"}</td>${s7.map((d) => `<td class="n">${pcsOf(at(d))}</td>`).join("")}</tr>
    <tr><td>Website downloads</td>${s7.map((d) => `<td class="n">${at(d).dl}</td>`).join("")}</tr></table></div>`;
  return `<div class="card cc">${chart}${dbox}</div>
    <h2>Versions <span class="sub">${esc(lbl)}</span></h2>
    <p class="sub" style="margin:-4px 0 10px">${vnote}</p>
    <div class="wrap">${verTable(per, w.days, isNew, lbl, uk ? U[uk] : null)}</div>
    <h2>Update speed <span class="sub">the 7 days up to ${esc(dayName(w.end))}</span></h2>
    ${speed}`;
}
// the parts of the Apps tab that don't follow the date bar: the update check's answers (today / 7 / 30 days)
function appsFixed(A, site) {
  if (!A) return "";
  const lite = !!A.lite;
  const K = (site && site.keys) || {}, U = (n) => K["upd:" + n] || [0, 0, 0];
  const WHY = { stale: "server's GitHub lookup was behind (bug)", "no-signature": "release without signature (broken build)", "no-release": "no release found", paused: "you paused it", hidden: "you hid it", internal: "internal # build", hold: "waiting period" };
  const badNo = Object.keys(WHY).filter((k) => U(k)[2] > 0);
  const updRows = `<tr><td>Offered an update</td><td class="n">${U("offered")[0]}</td><td class="n">${U("offered")[1]}</td><td class="n">${U("offered")[2]}</td></tr>` +
    (badNo.length ? badNo.map((k) => `<tr><td>Told "up to date" but outdated: ${esc(WHY[k])}</td><td class="n">${U(k)[0]}</td><td class="n">${U(k)[1]}</td><td class="n">${U(k)[2]}</td></tr>`).join("")
      : `<tr><td colspan="4" class="sub">Nobody was told "up to date" while a newer version existed</td></tr>`);
  return lite ? "" : `<h2>Update check answers <span class="sub">PCs per day, added up</span></h2><div class="wrap"><table><tr><th>Answer</th><th class="n">Today</th><th class="n">7 days</th><th class="n">30 days</th></tr>${updRows}</table></div>`;
}
// ----- "updated 3 min ago" that keeps itself current; a quiet refresh every 5 minutes while the page is in front
function tickUpdated() {
  const u = $("#upd"); if (!u) return;
  const s = Math.max(0, Date.now() / 1000 - +u.dataset.at);
  u.textContent = s < 60 ? "updated just now" : s < 3600 ? `updated ${Math.floor(s / 60)} min ago` : `updated ${Math.floor(s / 3600)} h ago`;
}
setInterval(() => {
  tickUpdated();
  const u = $("#upd"), typing = document.activeElement && /^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement.tagName);
  if (u && document.visibilityState === "visible" && !typing && Date.now() / 1000 - +u.dataset.at > 300) load();
}, 30000);
// ----- keys: 1-6 = tabs, R = refresh (not while typing)
document.addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey || /^(INPUT|TEXTAREA|SELECT)$/.test((e.target && e.target.tagName) || "")) return;
  const n = parseInt(e.key, 10);
  if (n >= 1 && n <= VIS.length) location.hash = VIS[n - 1][0];
  else if (e.key === "r" || e.key === "R") { if ($("#re")) load(true); }
  else if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && $("#rbar") && !$("#rbar").hidden) { e.preventDefault(); rangePage(e.key === "ArrowLeft" ? -1 : 1); }
});
// ----- every table sorts by clicking a column header (again = the other way). Totals and "nothing here" rows stay put.
const sortKey = (td) => {
  const t = ((td && td.childNodes[0] && td.childNodes[0].textContent) || (td && td.textContent) || "").trim();
  const ago = t.match(/^(\d+) (min|h|days?) ago$/); if (ago) return +ago[1] * ({ min: 1, h: 60, day: 1440, days: 1440 })[ago[2]];
  const sz = t.match(/^([\d.,]+) (MB|GB|TB)$/); if (sz) return parseFloat(sz[1].replace(/,/g, "")) * ({ MB: 1, GB: 1e3, TB: 1e6 })[sz[2]];
  if (/^[-+€$]?[\d.,]+ ?(%|h|min| MB)?$/.test(t)) return parseFloat(t.replace(/[^\d.-]/g, ""));
  const d = Date.parse(t); if (/[a-z]{3} \d{1,2}, \d{4}/i.test(t) && !isNaN(d)) return d;
  return t.toLowerCase();
};
document.addEventListener("click", (e) => {
  const th = e.target.closest && e.target.closest("th"); if (!th) return;
  const table = th.closest("table"); if (!table || table.id === "rels" || table.id === "ptab" || table.querySelector("input,textarea")) return;
  const head = th.parentElement, col = [...head.children].indexOf(th);
  const rows = [...table.querySelectorAll("tr")].filter((r) => r !== head && r.children.length === head.children.length && !r.querySelector("td[colspan]") && !/^(All versions|In all)$/.test((r.children[0].textContent || "").trim()));
  if (rows.length < 2) return;
  const dir = th.dataset.sort === "desc" ? "asc" : "desc";
  head.querySelectorAll("th").forEach((x) => delete x.dataset.sort); th.dataset.sort = dir;
  rows.sort((a, b) => { const x = sortKey(a.children[col]), y = sortKey(b.children[col]);
    const c = typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), undefined, { numeric: true });
    return dir === "asc" ? c : -c; });
  const box = rows[0].parentElement, rest = [...box.children].filter((r) => r !== head && !rows.includes(r));
  rows.forEach((r) => box.appendChild(r)); rest.forEach((r) => box.appendChild(r)); // totals stay at the bottom
});

// ----- website (counted without cookies; days are UTC) -----
const CLICK_NAMES = { "click:plans": "See plans / Pricing", "click:storage": "Storage (menu)", "click:features": "Features (menu)",
  "click:download": "Download (jump to buttons)", "click:discord": "Discord", "click:changelog": "Changelog", "click:github": "GitHub",
  "dl:windows": "Download: Windows installer", "dl:windows-portable": "Download: Windows portable zip (no install)", "dl:linux": "Download: Linux AppImage", "dl:linux-tar": "Download: Linux tar.gz", "dl:flatpak": "Download: Linux Flatpak" };
// crashes: logs people sent with "Send log", and how many of them contain an Echo crash (last 30 days)
function crashes(k) {
  const vers = {};
  for (const x of Object.keys(k)) {
    const m = x.match(/^(logs|crash):([a-z]+):(.+)$/); if (!m) continue;
    const r = vers[m[3]] = vers[m[3]] || { logs: 0, crash: 0, os: new Set() };
    r[m[1] === "logs" ? "logs" : "crash"] += k[x][2]; r.os.add(m[2]);
  }
  const list = Object.keys(vers).sort((a, b) => vcmp(b, a));
  const rows = list.length ? list.map((v) => { const r = vers[v];
      // 0.1.0 = a copy built by hand (build.sh / build.cmd), not a release
      return `<tr><td>${esc(v)}${v === "0.1.0" ? ' <span class="sub">(own build)</span>' : ""}</td><td>${[...r.os].join(", ")}</td><td class="n">${r.logs}</td><td class="n">${r.crash ? `<span class="pill bad">${r.crash}</span>` : 0}</td></tr>`; }).join("")
    : `<tr><td colspan="4" class="sub">No logs sent yet (counting started 6 Nov)</td></tr>`;
  return `<h2>Sent logs and crashes</h2>
    <p class="sub" style="margin:-6px 0 10px">Logs sent with "Send log" in the last 30 days, and how many contain an Echo crash ("APP CRASH").</p>
    <div class="wrap"><table><tr><th>Version</th><th>System</th><th class="n">Logs</th><th class="n">With a crash</th></tr>${rows}</table></div>`;
}
// ----- Website (4 Dec 2026, in the People tab's look): chips pick the time span for the tiles and the list, and which
// list is shown (buttons, pages, where people came from, the pricing page, uploads, old Echo versions)
let WEB = null, webP = 2, webV = "clicks";
const WSPAN = ["Today", "7 days", "30 days"];
function website(s) { if (!s) return ""; WEB = s; return `<div id="webbox">${webBody()}</div>`; }
function webBody() {
  const s = WEB, k = s.keys || {}, g = (n) => k[n] || [0, 0, 0], P = webP, has = (pre) => Object.keys(k).some((x) => x.startsWith(pre));
  const sum = (pre) => Object.keys(k).filter((x) => x.startsWith(pre)).reduce((a, x) => a.map((v, i) => v + k[x][i]), [0, 0, 0]);
  const vis = g("visitors"), views = sum("view:"), dls = sum("dl:");
  // 17 Nov 2026: the developer's own local test pages (127.0.0.1 / localhost) aren't visitors from another site
  const of = (pre, name) => Object.keys(k).filter((x) => x.startsWith(pre) && !/^ref:(127\.|localhost|\[::1\])/.test(x)).map((x) => ({ n: name ? name(x) : x.slice(pre.length), v: k[x] }));
  const V = [["clicks", "Buttons and downloads", "Button", Object.keys(CLICK_NAMES).map((x) => ({ n: CLICK_NAMES[x], v: g(x) })), "Clicks on the site's buttons, the download buttons included."],
    ["pages", "Pages", "Page", of("view:", (x) => x.slice(5) === "other" ? "other / unknown" : x.slice(5)), "Page views per page, every language together."],
    ["refs", "Came from", "Website", of("ref:"), "Other websites people came from (Discord, Reddit, Google…). Direct visits aren't listed."],
    s.looks && has("look:") && ["looks", "Pricing page", "Part", Object.keys(s.looks).filter((x) => x !== "view").map((x) => ({ n: s.looks[x], v: g("look:" + x) })),
      `A part counts once per visit when the mouse rests on it, it's tapped or scrolled into view. ${g("look:view")[2]} pricing page visits in 30 days.`],
    has("up:") && ["up", "Uploads in parts", "Uploads", of("up:"), "Finished next to given up (failed or cancelled). A rising share of given up = uploads break somewhere."],
    has("old:") && ["old", "Old Echo versions", "What · version", of("old:", (x) => x.slice(4).replace(":", " · ")), "Requests only an older Echo still makes. At 0 for 30 days = that old code can go."]].filter(Boolean);
  if (!V.some((v) => v[0] === webV)) webV = "clicks";
  const [, , col, items, about] = V.find((v) => v[0] === webV);
  items.sort((a, b) => b.v[P] - a.v[P] || b.v[2] - a.v[2]);
  const mx = Math.max(1, ...items.map((x) => x.v[P]));
  const rows = items.map((x) => `<tr${x.v[P] ? "" : ' class="zero"'}><td>${esc(x.n)}</td>${[0, 1, 2].map((i) => `<td class="n${i === P ? " hl" : ""}">${x.v[i]}${i === P ? `<span class="bar"><i style="width:${(x.v[i] / mx * 100).toFixed(0)}%"></i></span>` : ""}</td>`).join("")}</tr>`).join("");
  // 18 Nov 2026: visitors and downloads each get their own chart (on one scale the downloads were slivers)
  const d = (s.daily || []).slice(-30), labels = d.map((x) => x.day), split = d.some((x) => x.dlw != null);
  const visChart = colChart({ title: "Visitors", sub: "unique per day, last 30 days", labels, series: [{ name: "Visitors", c: 1, vals: d.map((x) => x.visitors) }] });
  const dlChart = colChart({ title: "Downloads", sub: "download button clicks per day, last 30 days", labels,
    series: split ? [{ name: "Windows", c: 1, vals: d.map((x) => x.dlw || 0) }, { name: "Linux", c: 2, vals: d.map((x) => x.dll || 0) }] : [{ name: "Downloads", c: 1, vals: d.map((x) => x.downloads) }] });
  const other = (v) => WSPAN.map((n, i) => i === P ? "" : `${v[i]} ${i ? "in " + n : "today"}`).filter(Boolean).join(" · ");
  return `<h2>Website <span class="sub">echoclip.link · counted without cookies · days are UTC</span></h2>
    <div class="pchips">${WSPAN.map((n, i) => `<button class="pchip" data-span="${i}" aria-pressed="${i === P}" title="${vis[i]} visitors">${n}<b>${vis[i]}</b></button>`).join("")}</div>
    <div class="grid">${stat("Visitors", vis[P], other(vis), d.map((x) => x.visitors))}${stat("Page views", views[P], other(views), d.map((x) => x.views))}${stat("Downloads", dls[P], other(dls), d.map((x) => x.downloads))}
      ${tile("Visits per download", dls[P] ? "1 in " + Math.max(1, Math.round(vis[P] / dls[P])) : "-", WSPAN[P].toLowerCase())}${tile("Clicked “See plans”", g("click:plans")[P], `“Storage” ${g("click:storage")[P]} · ${WSPAN[P].toLowerCase()}`)}</div>
    <div class="charts">${visChart}${dlChart}</div>
    <h2>What people do <span class="sub">${WSPAN[P].toLowerCase()}</span></h2>
    <div class="pchips">${V.map(([id, n, , l]) => `<button class="pchip" data-wv="${id}" aria-pressed="${id === webV}">${n}<b>${l.filter((x) => x.v[P]).length}</b></button>`).join("")}</div>
    <p class="sub" style="margin:-2px 0 10px">${esc(about)}</p>
    <div class="wrap"><table><tr><th>${esc(col)}</th>${WSPAN.map((n, i) => `<th class="n${i === P ? " hl" : ""}">${n}</th>`).join("")}</tr>${rows || none(4, "Nothing yet")}</table></div>`;
}
function webPick() {
  const box = $("#webbox"); if (!box) return;
  box.onclick = (e) => { const b = e.target.closest("[data-span],[data-wv]"); if (!b) return;
    if (b.dataset.span) webP = +b.dataset.span; else webV = b.dataset.wv; box.innerHTML = webBody(); };
}

// ----- Echo Cloud (4 Dec 2026, in the People tab's look): tiles, then one list at a time; people look as on the People
// tab and open their panel there
let CJ = null, cloudV = "new", cloudN = 25;
const pCell = (email, h) => { const p = email ? pFind(email) : PPL.list.find((x) => x.handle === h);
  if (!p) return email ? esc(email) : h ? "@" + esc(h) : '<span class="sub">-</span>';
  return `<div class="pwho" data-pe="${esc(p.email)}">${pAvatar(p, 26)}<div><b>${p.handle ? "@" + esc(p.handle) : '<span class="sub">no profile</span>'}</b><div class="sub">${esc(p.email)}</div></div></div>`; };
const pBar = (p) => `<span class="bar"><i class="${p > 1 ? "full" : ""}" style="width:${Math.min(100, p * 100).toFixed(0)}%"></i></span>`;
function cloudTab(j) { CJ = j; return `<div id="cloudbox">${cloudBody()}</div>`; }
function cloudBody() {
  const j = CJ, U = j.users || {}, sh = j.shares || {}, k = (j.site && j.site.keys) || {}, g = (n) => k[n] || [0, 0, 0];
  const tiles = tile("Accounts", (U.total || 0).toLocaleString(), `+${U.new_7d || 0} in 7 days · +${U.new_30d || 0} in 30`) + tile("Paying", U.paid || 0, `${U.total ? Math.round((U.paid || 0) / U.total * 100) : 0} % of accounts`)
    + tile("Given Premium", PPL.list.filter((p) => p.pay === "gift").length, "by hand, on the People tab") + tile("Stored", gb((j.storage && j.storage.used_bytes) || 0), "in R2, Lasso pictures included")
    + tile("Over their plan", U.over || 0, U.over ? "clips go 30 days after the warning" : "nobody") + tile("Live share links", sh.live || 0, `+${sh.new_7d || 0} in 7 days${sh.lasso ? ` · ${sh.lasso} Lasso` : ""}`)
    + tile("Link views", g("sview")[2], `in 30 days · ${g("sview")[0]} today`) + tile("Discord previews", g("sembed:discord")[2], `links pasted, 30 days · ${g("sembed:other")[2]} in other apps`);
  // newest first, from the People list (every account, not only the biggest); 25 at a time
  const fresh = [...PPL.list].sort((a, b) => (b.created || 0) - (a.created || 0));
  const V = [["new", "Newest accounts", fresh], ["top", "Biggest accounts", j.top || []], ["over", "Over their plan", j.over || []], ["links", "Share links", [...(sh.top || [])].sort((a, b) => (b.created || 0) - (a.created || 0))], ["plans", "Plans", j.plans || []]];
  const all = (V.find((v) => v[0] === cloudV) || V[0])[2], list = cloudV === "new" || cloudV === "links" ? all.slice(0, cloudN) : all;
  const vmax = Math.max(1, ...(sh.top || []).map((x) => x.views || 0)), pmax = Math.max(1, ...(j.plans || []).map((p) => p.n || 0));
  const now = Date.now() / 1000;
  const T = {
    new: [["Person", "Plan", "n:Stored", "Profile", "Last seen", "Joined"], (p) => { const q = p.quota ? p.used / p.quota : 0;
      return `<tr class="pk" data-pe="${esc(p.email)}"><td>${pCell(p.email)}</td><td>${pPlan(p)}</td><td class="n">${gb(p.used)}${pBar(q)}</td><td>${p.handle ? (p.listed ? "public" : '<span class="pt">hidden from search</span>') : '<span class="sub">none yet</span>'}${pDiscord(p)}</td><td>${ago(p.seen)}</td><td>${ago(p.created)}</td></tr>`; }],
    top: [["Person", "Plan", "n:Stored", "n:Of plan", "Last counted", "Joined"], (t) => { const p = pFind(t.email), q = t.quota ? t.used / t.quota : 0;
      return `<tr class="pk" data-pe="${esc(t.email)}"><td>${pCell(t.email)}</td><td>${p ? pPlan(p) : esc(t.plan)}</td><td class="n">${gb(t.used)}</td><td class="n">${Math.round(q * 100)} %${pBar(q)}</td><td>${ago(t.used_at)}</td><td>${day(t.created)}</td></tr>`; }],
    over: [["Person", "n:Stored", "n:Plan", "Warned", "Clips go"], (o) => { const end = o.over_since + 30 * 86400;
      return `<tr class="pk" data-pe="${esc(o.email)}"><td>${pCell(o.email)}</td><td class="n">${gb(o.used)}</td><td class="n">${gb(o.quota)}</td><td>${day(o.over_since)}${o.over_stage >= 2 ? ' <span class="pt">+ reminder</span>' : ""}</td><td>${day(end)} <span class="sub">${end > now ? "in " + Math.ceil((end - now) / 86400) + " days" : "due"}</span></td></tr>`; }],
    links: [["Link", "Owner", "n:Views", "Made", ""], (x) => `<tr><td><a href="${SITE}/s/${esc(x.id)}" target="_blank" rel="noopener">${esc(x.title || String(x.key || "").split("/").pop() || x.id)}</a><div class="sub">/s/${esc(x.id)}</div></td><td>${pCell(x.email)}</td>
      <td class="n">${x.views}<span class="bar"><i style="width:${(x.views / vmax * 100).toFixed(0)}%"></i></span></td><td>${ago(x.created)}</td><td class="racts"><button class="ract bad" data-a="rmlink" data-k="s" data-t="${esc(x.id)}">Remove</button></td></tr>`],
    plans: [["Plan", "n:Accounts", "n:Stored"], (p) => `<tr><td><span class="pp">${esc(p.plan)}</span></td><td class="n">${p.n}<span class="bar"><i style="width:${(p.n / pmax * 100).toFixed(0)}%"></i></span></td><td class="n">${gb(p.used)}</td></tr>`],
  }[cloudV] || [[], () => ""];
  return `<h2>Echo Cloud</h2><div class="grid g4">${tiles}</div>
    <h2>Accounts and links</h2>
    <div class="pchips">${V.map(([id, n, l]) => `<button class="pchip" data-cv="${id}" aria-pressed="${id === cloudV}">${n}<b>${l.length}</b></button>`).join("")}</div>
    <div class="wrap"><table><tr>${T[0].map((h) => h.startsWith("n:") ? `<th class="n">${h.slice(2)}</th>` : `<th>${h}</th>`).join("")}</tr>${list.map(T[1]).join("") || none(T[0].length, "Nobody")}</table></div>
    ${all.length > list.length ? `<button data-cmore="1" style="margin-top:10px">Show ${Math.min(25, all.length - list.length)} more</button>` : ""}`;
}
function cloudPick() {
  const box = $("#cloudbox"); if (!box) return;
  box.onclick = (e) => { const b = e.target.closest("[data-cv],[data-cmore]"); if (!b) return;
    if (b.dataset.cmore) cloudN += 25; else { cloudV = b.dataset.cv; cloudN = 25; } box.innerHTML = cloudBody(); };
}

// ----- Echo apps: copies that asked for updates, per UTC day (Flatpak copies update through flatpak - not counted) -----
// 10 Nov 2026: the 2.0.72 test build counts as older than 2.0.0 (like the server's update()), not "newest"
const vnum = (v) => (String(v) === "2.0.72" ? "1.99.0" : String(v)).split(".").map((x) => parseInt(x, 10) || 0);
const vcmp = (a, b) => { const x = vnum(a), y = vnum(b); for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] - y[i]; return 0; };
const flag = (cc) => /^[A-Z]{2}$/.test(cc) ? String.fromCodePoint(...[...cc].map((c) => 0x1f1e6 + c.charCodeAt(0) - 65)) : "";
// the version table for a set of days (12 Nov 2026: Today / Yesterday / 7 days / 14 days). Over several days a number
// is computer-days: a computer that checked in on 3 of the days counts 3 (the server only keeps per-day counts).
function verTable(per, ds, isNew, label, U) {
  // 18 Nov 2026: different PCs (each computer once, under its newest version in the range) once the server has them
  if (U && U.v) {
    const v = {}, c = {};
    for (const k in U.v) { v[k] = { windows: U.v[k].windows, linux: U.v[k].linux }; c[k] = U.v[k].c || {}; }
    return verRows(v, c, isNew, `${label} · different PCs`) + chanRows(U.ch);
  }
  const v = {}, c = {};
  for (const d of ds) {
    for (const k in per[d].v) { const x = (v[k] = v[k] || { windows: 0, linux: 0 }); x.windows += per[d].v[k].windows; x.linux += per[d].v[k].linux; }
    for (const k in (per[d].c || {})) for (const cc in per[d].c[k]) { const y = (c[k] = c[k] || {}); y[cc] = (y[cc] || 0) + per[d].c[k][cc]; }
  }
  // 21 Nov 2026: Sonela hub apps (Aimdot / Lasso) send their update channel with the daily count (rows appch:<os>:<ch>);
  // copies of older versions don't, they're the "not known" line. Echo itself never has these rows here.
  let ch = null;
  for (const d of ds) for (const k in (per[d].ch || {})) { ch = ch || {}; const x = (ch[k] = ch[k] || { windows: 0, linux: 0 }); x.windows += per[d].ch[k].windows; x.linux += per[d].ch[k].linux; }
  if (ch) {
    const sum = (os) => Object.values(v).reduce((t, x) => t + x[os], 0) - Object.values(ch).reduce((t, x) => t + x[os], 0);
    const rest = { windows: Math.max(0, sum("windows")), linux: Math.max(0, sum("linux")) };
    if (rest.windows + rest.linux) ch[""] = rest;
  }
  return verRows(v, c, isNew, label) + chanRows(ch);
}
// 18 Nov 2026: the same different PCs by update channel (Settings > App Settings > Update channel)
const CHAN = [["stable", "Stable"], ["beta", "Beta"], ["dev", "Dev"], ["", "Not known yet"]];
function chanRows(ch) {
  if (!ch) return "";
  const rows = CHAN.filter(([k]) => ch[k] && ch[k].windows + ch[k].linux > 0).map(([k, l]) => { const x = ch[k];
    return `<tr><td>${l}${k === "" ? ` <span class="sub">(${(curApp() && curApp().id !== "echo") ? "older versions don't say" : "checked in before channels were counted"})</span>` : ""}</td><td class="n">${x.windows}</td><td class="n">${x.linux}</td><td class="sub">${x.windows + x.linux} in all</td></tr>`; }).join("");
  return rows ? `<table style="margin-top:10px"><tr><th>Update channel</th><th class="n">Windows</th><th class="n">Linux</th><th></th></tr>${rows}</table>` : "";
}
function verRows(v, c, isNew, label) {
  const vers = Object.keys(v).filter((k) => v[k].windows + v[k].linux > 0).sort((a, b) => vcmp(b, a));
  const tw = vers.reduce((a, k) => a + v[k].windows, 0), tl = vers.reduce((a, k) => a + v[k].linux, 0);
  const totalRow = vers.length > 1 ? `<tr><td><b>All versions</b></td><td class="n"><b>${tw}</b></td><td class="n"><b>${tl}</b></td><td class="sub">${tw + tl} in all</td><td></td></tr>` : "";
  const rows = vers.length ? vers.map((k) => { const x = v[k], cs = c[k] || {};
      const where = Object.keys(cs).filter((cc) => cs[cc] > 0).sort((a, b) => cs[b] - cs[a]).map((cc) => `${flag(cc)} ${esc(cc)}${cs[cc] > 1 ? " ×" + cs[cc] : ""}`).join(" · ");
      return `<tr><td>${esc(k)}</td><td class="n">${x.windows}</td><td class="n">${x.linux}</td><td class="sub">${where || "-"}</td><td>${isNew(k) === null ? "" : isNew(k) ? '<span class="pill good">newest</span>' : '<span class="pill bad">outdated</span>'}</td></tr>`; }).join("")
    : `<tr><td colspan="5" class="sub">No check-ins in this range</td></tr>`;
  return `<table><tr><th>Version (${label})</th><th class="n">Windows</th><th class="n">Linux</th><th>Where</th><th></th></tr>${rows}${totalRow}</table>`;
}

// ----- Echo's CPU / memory on real PCs + their specs (10 Nov 2026: perf.rs / specs.rs, sent with the update check) -----
// 10 Nov 2026: each minute counts under what Echo was doing (perf.rs); "mixed" = reports from older Echo
const PSTATE = {
  all: ["All", "every state together"],
  tray: ["In the tray", "window hidden or minimized"],
  idle: ["Open, not used", "window shown, no mouse / keys in Echo for 60 s+"],
  active: ["In use", "window shown and used: home, library, settings"],
  player: ["Playing a clip", "a clip open in the player or the editor"],
  mixed: ["Mixed (older Echo)", "reports from before the split - all states together"],
};
// The logs on file, closed until opened: each opens the log itself (the same page as the link people paste)
function keptLogs(list) {
  if (!list || !list.length) return "";
  const kb = (n) => n >= 1e6 ? (n / 1e6).toFixed(1) + " MB" : Math.max(1, Math.round(n / 1e3)) + " KB";
  return `<details class="more"><summary>Show the ${list.length} logs</summary><div class="wrap"><table><tr><th>Sent</th><th>Echo</th><th>System</th><th class="n">Size</th></tr>
    ${list.map((l) => `<tr><td><a href="${SITE}/log/${esc(l.id)}" target="_blank" rel="noopener">${ago(l.at)}</a></td><td>${esc(l.v || "?")}</td><td>${esc(l.os || "?")}</td><td class="n">${kb(l.size)}</td></tr>`).join("")}</table></div></details>`;
}
// ----- People (4 Dec 2026): every account in one list. A row opens a panel with everything I can do for that person:
// badges, Premium, @name, role, suspension, mails, notes, their links, privacy, sign-out and deleting. -----
let PPL = { list: [], badges: [] }, pOpen = "", pModData = null, relOpen = "";
const pState = { q: "", f: "all", badge: "", sort: "created", dir: -1, n: 150 };
const bmap = () => Object.fromEntries(PPL.badges.map((b) => [b.id, b]));
const bIcon = (b, s) => `<svg viewBox="0 0 24 24" width="${s}" height="${s}" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${esc(b.icon)}"/></svg>`;
const pInitial = (p) => esc((String(p.name || p.handle || p.email || "?").replace(/^@/, "")[0] || "?").toUpperCase());
const pAvatar = (p, s) => p.avatar ? `<img class="pav" src="${SITE}${esc(p.avatar)}" alt="" width="${s}" height="${s}" loading="lazy">`
  : `<span class="pav" style="width:${s}px;height:${s}px;font-size:${Math.round(s * 0.42)}px">${pInitial(p)}</span>`;
const DAY_S = 86400;
const PFILTERS = [["all", "Everyone", () => true], ["new", "New this week", (p) => p.created > Date.now() / 1000 - 7 * DAY_S],
  ["active", "Active this week", (p) => p.seen > Date.now() / 1000 - 7 * DAY_S], ["paid", "Paying", (p) => p.pay === "paid"],
  ["gift", "Given Premium", (p) => p.pay === "gift" || p.given > 0], ["profile", "Has a profile", (p) => !!p.handle], ["noprofile", "No profile", (p) => !p.handle],
  ["mods", "Moderators", (p) => !!p.mod], ["susp", "Suspended", (p) => p.susp != null], ["over", "Over their plan", (p) => p.over > 0],
  ["discord", "Discord linked", (p) => !!p.discord], ["hidden", "Hidden from search", (p) => !!p.handle && !p.listed]];
const PSORTS = [["created", "Joined"], ["seen", "Last seen"], ["used", "Stored"], ["followers", "Followers"], ["links", "Live links"], ["name", "@name"]];
const pFind = (email) => PPL.list.find((p) => p.email === email);
// an @name as a link to their People panel (a plain profile link when the account isn't in the list)
const personLink = (h) => { const p = PPL.list.find((x) => x.handle === h); return p ? `<a href="#people" data-pe="${esc(p.email)}">@${esc(h)}</a>` : `<a href="${SITE}/u/${esc(h)}" target="_blank" rel="noopener">@${esc(h)}</a>`; };
// the buttons on report and share-link rows (Moderation and Echo Cloud tabs)
async function reportAct(b) {
  const a = b.dataset.a, k = b.dataset.k, t = b.dataset.t;
  const go = async (path, body, ask) => {
    if (ask && !confirm(ask)) return;
    b.disabled = true;
    try {
      const r = await fetch(API + path, { method: "POST", headers: auth({ "content-type": "application/json" }), body: JSON.stringify(body) });
      const x = await r.json().catch(() => ({}));
      if (!r.ok) { b.disabled = false; alert(x.error || "Error " + r.status); return; }
      b.textContent = "Done"; loadMods();
    } catch { b.disabled = false; alert("Couldn't reach echoclip.link"); }
  };
  if (a === "dismiss") return go("/mod/dismiss", { kind: k, target: t, note: "nothing wrong" });
  if (a === "rmlink") return go("/admin/takedown", { id: t, delete_clip: false }, `Remove the share link /s/${t}? The clip stays in their Echo Cloud.`);
  if (a === "rmprof") return go("/admin/profile-takedown", { handle: t, block: true }, `Remove the profile @${t} and block the @name?`);
  if (a === "hide" || a === "hidec") { const why = prompt("Why? They read it."); if (why) return go(a === "hide" ? "/mod/hide" : "/mod/hidec", { id: t, why }); }
}
document.addEventListener("click", (e) => { const b = e.target.closest && e.target.closest("#app .ract, #pdraw .ract"); if (b) reportAct(b); });
function pRows() {
  const f = (PFILTERS.find((x) => x[0] === pState.f) || PFILTERS[0])[2], q = pState.q.trim().toLowerCase().replace(/^@/, "");
  const l = PPL.list.filter((p) => f(p) && (!pState.badge || p.badges[pState.badge]) && (!q || [p.email, p.handle, p.name, p.plan, p.discord].join(" ").toLowerCase().includes(q)));
  const k = pState.sort, d = pState.dir;
  return l.sort((a, b) => k === "name" ? d * String(a.handle || "~" + a.email).localeCompare(String(b.handle || "~" + b.email)) : d * ((a[k] || 0) - (b[k] || 0)));
}
// Discord linked (name on hover); "joined with Discord" when the account was made by signing in with it (6 Dec 2026 on)
const pDiscord = (p) => p.discord ? ` <span class="pt" title="Discord: ${esc(p.discord)}">${p.dmade ? "joined with Discord" : "Discord"}</span>` : "";
const pPlan = (p) => `<span class="pp ${p.pay || "free"}">${esc(p.plan)}${p.pay === "gift" ? " · given" : ""}${p.given ? ` · ${p.given >= 1000 ? p.given / 1000 + " TB" : p.given + " GB"} given too` : ""}</span>`;
const pBadges = (p) => { const m = bmap(); return Object.keys(p.badges).filter((k) => m[k]).map((k) => `<span class="pb" style="--b:${m[k].color}" title="${esc(m[k].name)} · since ${esc(day(p.badges[k]))}">${bIcon(m[k], 12)}</span>`).join(""); };
function pRow(p) {
  const pct = p.quota ? p.used / p.quota : 0;
  return `<tr data-pe="${esc(p.email)}"${pOpen === p.email ? ' class="on"' : ""}><td><div class="pwho">${pAvatar(p, 30)}<div><b>${p.handle ? "@" + esc(p.handle) : '<span class="sub">no profile</span>'}${p.mod ? ` <span class="pt mod">${p.mod === "helper" ? "helper" : "mod"}</span>` : ""}${p.susp != null ? ' <span class="pt bad">suspended</span>' : ""}${pDiscord(p)}</b><div class="sub">${esc(p.email)}</div></div></div></td>
    <td>${pPlan(p)}</td><td class="n">${gb(p.used)}<span class="bar"><i class="${pct > 1 ? "full" : ""}" style="width:${Math.min(100, pct * 100).toFixed(0)}%"></i></span></td>
    <td><div class="pbs">${pBadges(p)}</div></td><td class="n">${p.followers}</td><td class="n">${p.links}</td><td>${ago(p.seen)}</td><td>${day(p.created)}</td></tr>`;
}
function peopleTab(P) {
  PPL = P || { list: [], badges: [] };
  return `<h2>People</h2>
    <div class="pchips" id="pchips"></div>
    <div class="ptools"><input id="pq" type="search" placeholder="Search email, @name, name, plan or Discord" value="${esc(pState.q)}" aria-label="Search people">
      <select id="pbadge" aria-label="Badge"><option value="">Any badge</option>${PPL.badges.map((b) => `<option value="${b.id}"${pState.badge === b.id ? " selected" : ""}>${esc(b.name)} (${PPL.list.filter((p) => p.badges[b.id]).length})</option>`).join("")}</select>
      <select id="psort" aria-label="Sort">${PSORTS.map(([k, n]) => `<option value="${k}"${pState.sort === k ? " selected" : ""}>Sort: ${n}</option>`).join("")}</select>
      <button id="pdir" title="Other way round" aria-label="Other way round">${pState.dir < 0 ? "↓" : "↑"}</button><span class="sub" id="pn"></span></div>
    <div class="wrap"><table id="ptab"></table></div><div id="pmore"></div>`;
}
function pDraw() {
  const t = $("#ptab"); if (!t) return;
  const l = pRows();
  $("#pchips").innerHTML = PFILTERS.map(([id, n, f]) => `<button class="pchip" data-f="${id}" aria-pressed="${pState.f === id}">${n}<b>${PPL.list.filter(f).length}</b></button>`).join("");
  t.innerHTML = `<tr><th data-k="name">Person</th><th>Plan</th><th class="n" data-k="used">Stored</th><th>Badges</th><th class="n" data-k="followers">Followers</th><th class="n" data-k="links">Links</th><th data-k="seen">Last seen</th><th data-k="created">Joined</th></tr>`
    + (l.length ? l.slice(0, pState.n).map(pRow).join("") : `<tr><td colspan="8" class="sub">Nobody matches</td></tr>`);
  const th = t.querySelector(`th[data-k="${pState.sort}"]`); if (th) th.dataset.sort = pState.dir < 0 ? "desc" : "asc";
  $("#pn").textContent = `${l.length} of ${PPL.list.length}`;
  $("#pdir").textContent = pState.dir < 0 ? "↓" : "↑";
  $("#pmore").innerHTML = l.length > pState.n ? `<button id="pmoreb" style="margin-top:10px">Show ${Math.min(150, l.length - pState.n)} more</button>` : "";
}
function pWire() {
  if (!$("#ptab")) return;
  pDraw();
  $("#pchips").onclick = (e) => { const b = e.target.closest(".pchip"); if (!b) return; pState.f = b.dataset.f; pState.n = 150; pDraw(); };
  $("#pq").oninput = (e) => { pState.q = e.target.value; pState.n = 150; pDraw(); };
  $("#pbadge").onchange = (e) => { pState.badge = e.target.value; pState.n = 150; pDraw(); };
  $("#psort").onchange = (e) => { pState.sort = e.target.value; pState.dir = pState.sort === "name" ? 1 : -1; pDraw(); };
  $("#pdir").onclick = () => { pState.dir = -pState.dir; pDraw(); };
  $("#ptab").onclick = (e) => {
    const th = e.target.closest("th[data-k]");
    if (th) { const k = th.dataset.k; if (pState.sort === k) pState.dir = -pState.dir; else { pState.sort = k; pState.dir = k === "name" ? 1 : -1; } $("#psort").value = k; pDraw(); }
  };
  $("#pmore").onclick = (e) => { if (e.target.id === "pmoreb") { pState.n += 150; pDraw(); } };
  if (pOpen) { if (pFind(pOpen)) pShow(pOpen, true); else pClose(); }
}
// any email or row with data-pe (People rows, Biggest accounts, Over their plan, moderators) opens that person's panel
document.addEventListener("click", (e) => {
  const el = e.target.closest && e.target.closest("[data-pe]");
  if (!el || e.target.closest("a[href]:not([data-pe]),button,input,select") || !pFind(el.dataset.pe)) return;
  e.preventDefault(); pShow(el.dataset.pe);
});
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && (pOpen || relOpen || sideOpen) && !e.target.closest?.("#pdraw input,#pdraw textarea")) pClose(); });

function pPanelEl() {
  let d = $("#pdraw");
  if (!d) {
    const bk = document.createElement("div"); bk.id = "pback"; bk.onclick = pClose; document.body.append(bk);
    d = document.createElement("aside"); d.id = "pdraw"; d.setAttribute("aria-label", "Person"); document.body.append(d);
    d.addEventListener("click", pAct); d.addEventListener("change", pAct);
  }
  return d;
}
function pClose() { pOpen = ""; relOpen = ""; sideOpen = ""; document.body.classList.remove("pdon"); document.querySelectorAll("#app tr.on").forEach((r) => r.classList.remove("on")); }
// anything else in the same panel (a performance row, a report, an explanation): key marks its row
let sideOpen = "";
function sideShow(html, key) {
  const d = pPanelEl(), again = sideOpen === key; pOpen = ""; relOpen = ""; sideOpen = key;
  const y = again ? d.scrollTop : 0; d.innerHTML = html + '<div class="pd-msg" id="pd-msg" role="status"></div>'; d.scrollTop = y;
  document.body.classList.add("pdon");
  document.querySelectorAll("#app tr.on").forEach((r) => r.classList.remove("on"));
  document.querySelectorAll("#app tr[data-pr]").forEach((r) => r.classList.toggle("on", r.dataset.pr === key));
}
function pShow(email, keep) {
  const p = pFind(email); if (!p) return;
  const d = pPanelEl(), y = keep ? d.scrollTop : 0, again = pOpen === email;
  pOpen = email; relOpen = ""; sideOpen = ""; if (!again) pModData = null;
  d.innerHTML = pPanel(p); d.scrollTop = y;
  document.body.classList.add("pdon");
  document.querySelectorAll("#ptab tr").forEach((r) => r.classList.toggle("on", r.dataset.pe === email));
  if (p.handle) { if (pModData && pModData.handle === p.handle) pModDraw(); else pModLoad(p); }
}
const pFact = (k, v) => `<div><span>${k}</span><b>${v}</b></div>`;
function pPanel(p) {
  const H = p.handle, E = esc(p.email), pct = p.quota ? p.used / p.quota : 0;
  const sel = (id, opts, v) => `<select id="${id}">${opts.map(([k, n]) => `<option value="${k}"${String(k) === String(v) ? " selected" : ""}>${n}</option>`).join("")}</select>`;
  return `<div class="pd-h">${pAvatar(p, 56)}<div class="pd-n"><b>${esc(p.name || (H ? "@" + H : p.email))}</b>
      <div class="sub">${H ? `<a href="${SITE}/u/${esc(H)}" target="_blank" rel="noopener">@${esc(H)} ↗</a> · ` : ""}${E} <button class="pd-link" data-a="copy">Copy</button></div>
      <div class="pd-tags">${pPlan(p)}${p.mod ? `<span class="pt mod">${p.mod === "helper" ? "Helper" : "Moderator"}</span>` : ""}${p.susp != null ? `<span class="pt bad">Suspended ${p.susp < 0 ? "for good" : "until " + esc(day(p.susp))}</span>` : ""}${H && !p.listed ? '<span class="pt">Hidden from search</span>' : ""}${p.over ? `<span class="pt bad">Over plan since ${esc(day(p.over))}</span>` : ""}</div></div>
      <button class="pd-close" data-a="close" aria-label="Close">×</button></div>
    <div class="pd-facts">${pFact("Stored", `${gb(p.used)} <small>of ${gb(p.quota)}</small><span class="bar"><i class="${pct > 1 ? "full" : ""}" style="width:${Math.min(100, pct * 100).toFixed(0)}%"></i></span>`)}${pFact("Joined", day(p.created))}${pFact("Last seen", ago(p.seen))}${pFact("Followers", p.followers)}${pFact("Live links", p.links)}${pFact("Discord", esc(p.discord) || "-")}</div>

    <section class="pd-s"><h3>Badges</h3>${H ? `<div class="pd-bdg">${PPL.badges.map((b) => { const on = !!p.badges[b.id]; return `<button class="pd-b${on ? " on" : ""}" style="--b:${b.color}" data-a="badge" data-b="${b.id}" aria-pressed="${on}" title="${esc(b.about)}${on ? " · given " + esc(day(p.badges[b.id])) : ""}">${bIcon(b, 15)}<span>${esc(b.name)}</span></button>`; }).join("")}</div>
      <p class="sub">Click to give or take away - it shows on their profile at once. Any number of people can have the same badge.</p>` : `<p class="sub">Badges need a profile, and they haven't made one.</p>`}</section>

    <section class="pd-s"><h3>Echo Premium</h3>
      ${p.pay === "paid" ? `<p class="sub">Pays through Polar (${esc(p.plan)})${p.until ? " · ends " + esc(day(p.until)) : ""}. Change, cancel or refund it in Polar.</p>`
        : `${p.pay === "gift" ? `<p>Given by hand: <b>${esc(p.plan)}</b> · ${p.until ? "until " + esc(day(p.until)) : "no end"} <button class="pd-link" data-a="untake">Take away</button></p>` : ""}
      <div class="pd-row">${sel("pd-gb", [[250, "250 GB"], [500, "500 GB"], [1000, "1 TB"]], 500)}${sel("pd-days", [[0, "until I take it away"], [30, "1 month"], [90, "3 months"], [365, "1 year"]], 0)}<button data-a="premium">${p.pay === "gift" ? "Change" : "Give Premium"}</button></div>`}</section>

    <section class="pd-s"><h3>Role</h3><div class="pd-row">${sel("pd-role", [["", "Normal account"], ["helper", "Helper"], ["mod", "Moderator"]], p.mod)}<button data-a="role">Save</button></div>
      <p class="sub">They sign in at echoclip.link/mod. Helpers handle reports and hide links; moderators also remove things, suspend for up to 30 days and give Clipper and Tester.</p></section>

    ${H ? `<section class="pd-s"><h3>@name</h3><div class="pd-row"><input id="pd-to" placeholder="new @name (empty = random user_123456)"><button data-a="handle">Change</button></div>
      <label class="sub"><input type="checkbox" id="pd-hblock"> block the old @name so nobody takes it again</label></section>
    <div id="pd-mod"><section class="pd-s"><h3>Moderation</h3><p class="sub">Loading…</p></section></div>` : ""}

    <section class="pd-s"><h3>Account</h3>
      ${H ? `<label class="pd-sw"><input type="checkbox" data-a="listed"${p.listed ? " checked" : ""}> Found in Community search, "active this week" and search engines</label>
      <label class="pd-sw"><input type="checkbox" data-a="counts"${p.counts ? " checked" : ""}> Followers and views shown on their page</label>` : ""}
      <div class="pd-row"><button data-a="signout">Sign out everywhere</button>${p.discord ? '<button data-a="discord">Unlink Discord</button>' : ""}${H ? `<a class="pd-btn" href="${SITE}/mod?who=@${esc(H)}" target="_blank" rel="noopener">Open in /mod ↗</a>` : ""}</div></section>

    <section class="pd-s pd-danger"><h3>Danger zone</h3>
      ${H ? `<div class="pd-row"><button class="bad" data-a="rmprof">Remove profile</button><label class="sub"><input type="checkbox" id="pd-rmblock" checked> block the @name</label></div>` : ""}
      <div class="pd-row"><input id="pd-confirm" placeholder="type ${E} to delete" autocomplete="off"><button class="bad" data-a="delete">Delete account</button></div>
      <p class="sub">Deletes their clips in Echo Cloud, share links, profile and account. Can't be undone. A running paid plan has to end or be cancelled first.</p></section>
    <div class="pd-msg" id="pd-msg" role="status"></div>`;
}
function pMsg(t, bad) { const m = $("#pd-msg"); if (!m) return; m.textContent = t; m.className = "pd-msg" + (t ? " show" : "") + (bad ? " bad" : ""); clearTimeout(pMsg.t); if (t && t !== "…") pMsg.t = setTimeout(() => { m.className = "pd-msg"; }, 4000); }
async function pCall(path, b, get) {
  pMsg("…");
  try {
    const r = await fetch(API + path, get ? { headers: auth() } : { method: "POST", headers: auth({ "content-type": "application/json" }), body: JSON.stringify(b) });
    const x = await r.json().catch(() => ({}));
    if (!r.ok) { pMsg(x.error || "Error " + r.status, true); return null; }
    return x;
  } catch { pMsg("Couldn't reach echoclip.link", true); return null; }
}
const pRedraw = (p, said) => { pDraw(); pShow(p.email, true); if (said) pMsg(said); };
async function pModLoad(p) {
  const x = await pCall("/mod/person?who=" + encodeURIComponent("@" + p.handle), null, true);
  if (pOpen !== p.email) return;
  pMsg("");
  pModData = x ? { ...x, handle: p.handle } : { handle: p.handle, failed: true };
  if (x) p.susp = x.suspended ? (x.suspended.until || -1) : null;
  pModDraw();
}
function pModDraw() {
  const box = $("#pd-mod"), x = pModData; if (!box || !x) return;
  if (x.failed) { box.innerHTML = `<section class="pd-s"><h3>Moderation</h3><p class="sub">Couldn't load - <a href="${SITE}/mod?who=@${esc(x.handle)}" target="_blank" rel="noopener">open it in /mod</a>.</p></section>`; return; }
  const s = x.suspended, list = (a, f, none) => a && a.length ? a.map(f).join("") : `<div class="sub">${none}</div>`;
  box.innerHTML = `<section class="pd-s"><h3>Suspension</h3>
      ${s ? `<p><b>Suspended ${s.until ? "until " + esc(day(s.until)) : "for good"}</b>: ${esc(s.why)} <span class="sub">(${esc(s.who)})</span></p><button data-a="lift">Lift suspension</button>`
        : `<div class="pd-row"><select id="pd-sdays"><option value="1">1 day</option><option value="3">3 days</option><option value="7" selected>7 days</option><option value="30">30 days</option><option value="365">1 year</option><option value="-1">for good</option></select><input id="pd-swhy" placeholder="why (they read it)"></div>
      <div class="pd-row"><label class="sub"><input type="checkbox" id="pd-shide"> hide their links too</label><label class="sub"><input type="checkbox" id="pd-smail" checked> mail them</label><button data-a="suspend">Suspend</button></div>
      <p class="sub">Pauses sharing, comments and profile changes. Clips and storage stay.</p>`}</section>
    <section class="pd-s"><h3>Mail them</h3><textarea id="pd-warn" rows="3" placeholder="A message from Echo's moderators - plain text, they can answer it"></textarea><div class="pd-row"><button data-a="warn">Send mail</button></div></section>
    <section class="pd-s"><h3>Notes <span class="sub">only moderators see these</span></h3>
      <div class="pd-list">${list(x.notes, (n) => `<div class="pd-li"><span>${esc(n.text)} <span class="sub">· ${esc(n.who)} · ${ago(n.at)}</span></span><button class="pd-link" data-a="unnote" data-id="${n.id}" aria-label="Delete note">×</button></div>`, "No notes")}</div>
      <div class="pd-row"><input id="pd-note" placeholder="Add a note"><button data-a="note">Add</button></div></section>
    <section class="pd-s"><h3>Clear parts of the profile</h3><div class="pd-checks">${[["picture", "Picture"], ["name", "Name"], ["bio", "Bio"], ["color", "Colours"], ["pins", "Pinned clips"], ["look", "Background, banner, boxes"]].map(([k, n]) => `<label><input type="checkbox" class="pd-cl" value="${k}"> ${n}</label>`).join("")}</div>
      <div class="pd-row"><input id="pd-clwhy" placeholder="why (optional)"><label class="sub"><input type="checkbox" id="pd-clmail"> mail them</label><button data-a="clean">Clear</button></div></section>
    <section class="pd-s"><h3>Their links (${(x.shares || []).length})</h3><div class="pd-list">${list((x.shares || []).slice(0, 12), (l) => `<div class="pd-li"><span><a href="${SITE}/s/${esc(l.id)}" target="_blank" rel="noopener">${esc(l.title || l.id)}</a> <span class="sub">· ${l.views || 0} views · ${ago(l.created)}${l.hidden ? ` · <b class="bad">hidden</b>${l.hidden_why ? ": " + esc(l.hidden_why) : ""}` : ""}</span></span>${l.hidden === 2 ? "" : `<button class="pd-link" data-a="${l.hidden ? "restore" : "hide"}" data-id="${esc(l.id)}">${l.hidden ? "Bring back" : "Hide"}</button>`}</div>`, "No live links")}</div></section>
    <section class="pd-s"><h3>Reports and log</h3><div class="pd-list">${list((x.reports || []).slice(0, 6), (r) => `<div class="pd-li"><span>${esc(r.reason)}${r.details ? ": " + esc(r.details) : ""} <span class="sub">· ${esc(r.status)} · ${ago(r.created)}</span></span></div>`, "No reports")}
      ${list((x.log || []).slice(0, 8), (l) => `<div class="pd-li"><span>${esc(l.action)} <span class="sub">· ${esc(l.who)} · ${ago(l.at)}${l.detail ? " · " + esc(l.detail) : ""}</span></span></div>`, "Nothing in the log")}</div></section>`;
}
async function pAct(e) {
  const el = e.target.closest("[data-a]"); if (!el) return;
  const isBox = el.type === "checkbox";
  if ((e.type === "change") !== isBox) return;
  if (el.dataset.a === "close") return pClose();
  if (sideOpen) return; // its buttons are report buttons (.ract), handled below
  if (relOpen) return relAct(el.dataset.a);
  const p = pFind(pOpen); if (!p) return;
  const a = el.dataset.a, v = (id) => (($("#" + id) || {}).value || "").trim(), ck = (id) => !!($("#" + id) || {}).checked, at = "@" + p.handle;
  if (a === "close") return pClose();
  if (a === "copy") { navigator.clipboard.writeText(p.email).then(() => pMsg("Email copied"), () => pMsg("Couldn't copy", true)); return; }
  if (a === "badge") {
    const b = el.dataset.b, on = !p.badges[b];
    if (!(await pCall("/admin/badge", { handle: p.handle, badge: b, on }))) return;
    if (on) p.badges[b] = Math.floor(Date.now() / 1000); else delete p.badges[b];
    return pRedraw(p, `${on ? "Gave" : "Took away"} ${bmap()[b].name}`);
  }
  if (a === "premium" || a === "untake") {
    const g = a === "premium" ? +v("pd-gb") : 0, days = +v("pd-days") || 0;
    if (!confirm(g ? `Give ${p.handle ? at : p.email} Echo Premium ${g >= 1000 ? "1 TB" : g + " GB"} ${days ? `for ${days} days` : "until you take it away"}?` : `Take Echo Premium away from ${p.email}? Their space goes back to the free 5 GB.`)) return;
    const x = await pCall("/admin/premium", { who: p.email, gb: g, days }); if (!x) return;
    const q = (x.gifts || []).find((z) => z.email === p.email || (p.handle && z.handle === p.handle));
    if (g && q) Object.assign(p, { pay: "gift", plan: q.plan, until: q.until || 0, quota: g * 1e9 }); else if (!g) Object.assign(p, { pay: "", plan: "free", until: 0, quota: 5e9 });
    return pRedraw(p, g ? "Premium given" : "Premium taken away");
  }
  if (a === "role") {
    const r = v("pd-role");
    if (!confirm(r ? `Make ${p.email} a ${r === "helper" ? "helper" : "moderator"}?` : `Make ${p.email} a normal account again?`)) return;
    const x = await pCall("/admin/mods", r ? { email: p.email, level: r } : { email: p.email, remove: true }); if (!x) return;
    p.mod = r; drawMods(x); return pRedraw(p, "Saved");
  }
  if (a === "handle") {
    const to = v("pd-to").replace(/^@/, "");
    if (!confirm(to ? `Change ${at} to @${to}?` : `Give ${at} a random @name?`)) return;
    const x = await pCall("/admin/profile-handle", { who: at, to, block_old: ck("pd-hblock") }); if (!x) return;
    if (p.avatar) p.avatar = p.avatar.replace(`/u/${p.handle}/`, `/u/${x.to}/`);
    p.handle = x.to; pModData = null;
    return pRedraw(p, `Now @${x.to}${x.blocked ? " · old @name blocked" : ""}`);
  }
  if (a === "listed" || a === "counts") {
    if (!(await pCall("/admin/person", { who: p.email, what: "privacy", [a]: el.checked }))) { el.checked = !el.checked; return; }
    p[a] = el.checked; return pRedraw(p, "Saved");
  }
  if (a === "signout") { if (!confirm(`Sign ${p.email} out of every browser and Echo?`)) return; const x = await pCall("/admin/person", { who: p.email, what: "signout" }); if (x) pMsg(`Signed out of ${x.gone} place${x.gone === 1 ? "" : "s"}`); return; }
  if (a === "discord") { if (!confirm(`Unlink ${p.discord} from ${p.email}?`)) return; if (!(await pCall("/admin/person", { who: p.email, what: "discord" }))) return; p.discord = ""; return pRedraw(p, "Discord unlinked"); }
  if (a === "rmprof") {
    if (!confirm(`Remove the profile ${at}? Their page, pins and look go; the account and clips stay.`)) return;
    if (!(await pCall("/admin/profile-takedown", { handle: p.handle, block: ck("pd-rmblock") }))) return;
    Object.assign(p, { handle: "", name: "", avatar: "", badges: {}, followers: 0 }); pModData = null;
    return pRedraw(p, "Profile removed");
  }
  if (a === "delete") {
    if (v("pd-confirm").toLowerCase() !== p.email) return pMsg("Type their email first", true);
    if (!confirm(`Delete ${p.email} and everything in it? This can't be undone.`)) return;
    const x = await pCall("/admin/person", { who: p.email, what: "delete", confirm: p.email }); if (!x) return;
    if (!x.done) return pMsg(`Deleted ${x.deleted} files - press Delete again to finish`);
    PPL.list = PPL.list.filter((z) => z !== p); pClose(); pDraw(); return;
  }
  // the ones /mod does (they need a profile)
  const mod = async (what, b, said) => { if (!(await pCall("/mod/" + what, { who: at, ...b }))) return; pMsg(said); await pModLoad(p); pDraw(); pShow(p.email, true); pMsg(said); };
  if (a === "suspend") { const why = v("pd-swhy"); if (!why) return pMsg("Say why - they read it", true); const d = +v("pd-sdays"); if (!confirm(`Suspend ${at} ${d < 0 ? "for good" : `for ${d} day${d === 1 ? "" : "s"}`}?`)) return; return mod("suspend", { days: d, why, hide: ck("pd-shide"), mail: ck("pd-smail") }, "Suspended"); }
  if (a === "lift") return mod("suspend", { days: 0 }, "Suspension lifted");
  if (a === "warn") { const why = v("pd-warn"); if (!why) return pMsg("Write the mail first", true); if (!confirm(`Send this mail to ${at}?`)) return; return mod("warn", { why }, "Mail sent"); }
  if (a === "note") { const text = v("pd-note"); if (!text) return; return mod("note", { text }, "Note added"); }
  if (a === "unnote") return mod("note", { remove: +el.dataset.id }, "Note deleted");
  if (a === "clean") { const parts = [...document.querySelectorAll(".pd-cl:checked")].map((x) => x.value); if (!parts.length) return pMsg("Tick what to clear", true); if (!confirm(`Clear ${parts.join(", ")} on ${at}?`)) return; return mod("clean", { parts, why: v("pd-clwhy"), mail: ck("pd-clmail") }, "Cleared"); }
  if (a === "hide") { const why = prompt("Why is this link hidden? They read it."); if (!why) return; return mod("hide", { id: el.dataset.id, why }, "Link hidden"); }
  if (a === "restore") return mod("restore", { id: el.dataset.id }, "Link is back");
}

// 28 Nov 2026 (Echo 2.0.28+): the recorder's failed encoder tries, ffmpeg's first error lines per try ("gpu: ... | cpu: ...").
// Echo up to 2.0.34 also sent the sound threads' log lines that happened to come at the same moment: left out here
function encErr(err) {
  return String(err || "").split(" | ").map((part) => {
    const m = part.match(/^([a-z-]+): ([\s\S]*)$/), label = m ? m[1] + ": " : "", text = m ? m[2] : part;
    const kept = text.split(" / ").filter((x) => !/^audio:/.test(x.trim()));
    return label + (kept.length ? kept.join(" / ") : "no error text (only sound lines)");
  }).join("\n");
}
// ----- Performance (4 Dec 2026, in the People tab's look): chips pick the encoder and what the window was doing; tiles,
// bars and tables follow them, and any row opens all of its numbers in the side panel
let perfCpu = false, perfSt = "all", perfData = null, perfDim = "gpu", perfN = 10, perfAll = false, PROWS = {};
const PDIMS = [["gpu", "Graphics card"], ["enc", "Encoder"], ["cpu", "Processor"], ["ram", "System memory"], ["res", "Recording at"], ["os", "Windows / Linux"], ["ver", "Echo version"], ["path", "Capture path"]];
const ppc = (v) => v == null ? "-" : (+v).toFixed(v < 10 ? 2 : 1) + " %";
const pmb = (v) => v == null ? "-" : Math.round(v) + " MB";
const phrs = (m) => !m ? "0 h" : m < 120 ? m + " min" : (m / 60).toFixed(m < 6000 ? 1 : 0) + " h";
const stName = (s) => PSTATE[s] ? PSTATE[s][0] : s || "Mixed (older Echo)";
const none = (n, t) => `<tr><td colspan="${n}" class="sub">${t}</td></tr>`;
function perfSec(j) { perfData = j; return `<div id="perfbox">${perfBody()}</div>`; }
function perfBody() {
  const j = perfData || {}, P = perfCpu && j.perf_cpu ? j.perf_cpu : j.perf;
  if (!P) return "";
  const S = P.by_state || {}, states = (P.states || []).filter((s) => S[s]), T = P.total || {};
  if (!S[perfSt]) perfSt = "all";
  const X = perfSt === "all" ? P : S[perfSt], t = X.total || {};
  PROWS = {};
  const chip = (attr, on, label, n) => `<button class="pchip" ${attr} aria-pressed="${on}" title="${n} PC-days (one PC on one day = 1)">${esc(label)}<b>${n}</b></button>`;
  const encs = [false, true].filter((v) => v ? j.perf_cpu : j.perf).map((v) => chip(`data-cpu="${+v}"`, perfCpu === v, v ? "CPU encoder" : "GPU encoder", (((v ? j.perf_cpu : j.perf) || {}).total || {}).pcs || 0)).join("");
  const sts = ["all", ...states].map((s) => chip(`data-st="${s}"`, perfSt === s, s === "all" ? "Every state" : stName(s), ((s === "all" ? P : S[s]).total || {}).pcs || 0)).join("");
  const rec = !t.rmins ? "nothing recorded" : `${phrs(t.rmins)} recorded${t.rmins < 60 ? " · too little to trust" : ""}`;
  const tiles = (perfSt === "all" && P.median_rcpu != null ? tile("Typical recording CPU", ppc(P.median_rcpu), "the middle PC-day") : "")
    + tile("Recording CPU", t.rmins ? ppc(t.rcpu) : "-", "average · " + rec) + tile("Recording memory", t.rmins ? pmb(t.rmem) : "-", "average · " + rec)
    + tile("CPU overall", ppc(t.cpu), `peak ${t.cpu_peak == null ? "-" : t.cpu_peak + " %"}`) + tile("Memory overall", pmb(t.mem), `peak ${pmb(t.mem_peak)}`)
    + tile("VRAM", pmb(t.vram), `peak ${pmb(t.vram_peak)}`);
  // where the minutes went; a row picks that state, like its chip
  const srows = states.map((s) => { const x = S[s].total || {}, sh = T.mins ? (x.mins || 0) / T.mins : 0;
    return `<tr class="pk${perfSt === s ? " sel" : ""}" data-st="${s}"><td><b>${esc(stName(s))}</b><div class="sub">${esc(PSTATE[s] ? PSTATE[s][1] : "")}</div></td>
      <td class="n" title="${phrs(x.mins)} measured">${Math.round(sh * 100)} %<span class="bar"><i style="width:${(sh * 100).toFixed(0)}%"></i></span></td>
      <td class="n" title="${phrs(x.rmins)} recorded">${x.mins ? Math.round((x.rmins || 0) * 100 / x.mins) + " %" : "-"}</td><td class="n">${x.rmins ? ppc(x.rcpu) : "-"}</td><td class="n">${x.rmins ? pmb(x.rmem) : "-"}</td><td class="n">${ppc(x.cpu)}</td><td class="n">${pmb(x.mem)}</td></tr>`; }).join("");
  const cpuBars = (title, rows) => hbars({ title, sub: "average while recording · share of the whole PC, like Task Manager", unit: " %",
    rows: (rows || []).filter((r) => r.rcpu != null && r.rmins > 0).sort((a, b) => b.rcpu - a.rcpu).slice(0, 8).map((r) => ({ k: r.k || "unknown", v: r.rcpu, c: 1, note: r.pcs + (r.pcs === 1 ? " PC-day" : " PC-days") })) });
  const dims = PDIMS.filter(([d]) => d !== "path" || perfSt === "all");
  if (!dims.some(([d]) => d === perfDim)) perfDim = "gpu";
  const brows = (perfDim === "path" ? P.path : X[perfDim]) || [], bmax = Math.max(1, ...brows.map((r) => r.pcs || 0));
  const btab = brows.slice(0, perfAll ? 999 : 12).map((r, i) => { PROWS["b" + i] = { kind: "b", r }; return `<tr class="pk" data-pr="b${i}"><td>${esc(r.k || "unknown")}</td><td class="n">${r.pcs}<span class="bar"><i style="width:${(r.pcs / bmax * 100).toFixed(0)}%"></i></span></td>
    <td class="n">${r.rmins ? ppc(r.rcpu) : "-"}</td><td class="n">${r.rmins ? pmb(r.rmem) : "-"}</td><td class="n">${ppc(r.cpu)}</td><td class="n">${pmb(r.mem)}</td><td class="n">${pmb(r.vram)}</td><td class="n">${phrs(r.mins)}</td></tr>`; }).join("");
  const recs = (P.recent || []).filter((r) => perfSt === "all" || r.state === perfSt);
  const rtab = recs.slice(0, perfN).map((r, i) => { PROWS["r" + i] = { kind: "r", r }; return `<tr class="pk" data-pr="r${i}"><td>${ago(r.at)}</td><td>${esc(stName(r.state))}</td><td>${esc(r.ver)} · ${esc(r.osname || r.os)}${r.cc ? " " + flag(r.cc) : ""}</td>
    <td class="pcut">${esc(r.gpu || "?")}</td><td class="sub">${esc(r.res || "?")}${r.fps ? " @ " + r.fps : ""}</td><td class="n">${r.rn ? ppc(r.rc / 10) : "-"}</td><td class="n">${pmb(r.m)}</td><td class="n">${phrs(r.n)}</td></tr>`; }).join("");
  const ftab = (P.enc_fails || []).map((r, i) => { PROWS["f" + i] = { kind: "f", r }; return `<tr class="pk" data-pr="f${i}"><td>${ago(r.at)}</td><td class="pcut">${esc(r.gpu || "?")}</td><td>${esc(r.enc || "nothing worked")}</td><td class="n">${r.pcs}</td><td class="pcut sub">${esc(encErr(r.err).split("\n")[0])}</td></tr>`; }).join("");
  return `<h2>Performance on players' PCs <span class="sub">last 30 days · Echo ${esc(P.min_ver || "2.0.11")}+ · ${phrs(T.mins)} measured</span><button class="pd-link" data-perf="how">How it's counted</button></h2>
    <div class="pchips">${encs}<span class="pcsep"></span>${sts}</div>
    <div class="grid">${tiles}</div>
    ${srows ? `<h2>Where the time goes <span class="sub">click a row to see only that state</span></h2>
    <div class="wrap"><table><tr><th>What the window was doing</th><th class="n">Of the time</th><th class="n" title="share of these minutes when the replay buffer ran">Recording</th><th class="n">Rec CPU</th><th class="n">Rec memory</th><th class="n">CPU</th><th class="n">Memory</th></tr>${srows}</table></div>` : ""}
    <div class="charts">${cpuBars("Recording CPU by graphics card", X.gpu)}${cpuBars("Recording CPU by encoder", X.enc)}</div>
    <h2>Breakdown <span class="sub">click a row for every number</span></h2>
    <div class="pchips">${dims.map(([d, l]) => `<button class="pchip" data-dim="${d}" aria-pressed="${d === perfDim}">${l}<b>${((d === "path" ? P.path : X[d]) || []).length}</b></button>`).join("")}</div>
    <div class="wrap"><table><tr><th>${esc((dims.find(([d]) => d === perfDim) || [0, ""])[1])}</th><th class="n" title="PC-days: one PC on one day = 1">PC-days</th><th class="n">Rec CPU</th><th class="n">Rec memory</th><th class="n">CPU</th><th class="n">Memory</th><th class="n">VRAM</th><th class="n">Measured</th></tr>${btab || none(8, "No reports yet")}</table></div>
    ${brows.length > 12 && !perfAll ? `<button data-more="all" style="margin-top:10px">Show all ${brows.length}</button>` : ""}
    <h2>Newest reports <span class="sub">${recs.length}</span></h2>
    <div class="wrap"><table><tr><th>When</th><th>Window</th><th>Echo · system</th><th>Graphics card</th><th>Recording at</th><th class="n">Rec CPU</th><th class="n">Memory</th><th class="n">Measured</th></tr>${rtab || none(8, "No reports yet")}</table></div>
    ${recs.length > perfN ? `<button data-more="1" style="margin-top:10px">Show ${Math.min(20, recs.length - perfN)} more</button>` : ""}
    <h2>Why the graphics encoder failed <span class="sub">${(P.enc_fails || []).length} · Echo 2.0.28+</span></h2>
    <div class="wrap"><table><tr><th>Last</th><th>Graphics card</th><th>Ended on</th><th class="n">PC-days</th><th>First error</th></tr>${ftab || none(5, "No failed encoder starts reported")}</table></div>`;
}
// a breakdown row, a report or a failed encoder start with everything that's known about it
function perfShow(id) {
  const x = PROWS[id]; if (!x && id !== "how") return;
  const f = pFact, li = (k, v) => v ? `<div class="pd-li"><span class="sub">${k}</span><span>${v}</span></div>` : "";
  const tag = (s) => esc(String(s || "?").replace(/^(NVIDIA|AMD|Intel)\s+(GeForce|Radeon)?\s*/i, "").replace(/[^A-Za-z0-9]/g, "").slice(0, 3).toUpperCase() || "?");
  const split = (own, tot) => own == null || tot == null ? "" : `<section class="pd-s"><h3>Who uses the CPU</h3><p class="sub">Echo itself ${ppc(own)} · its ffmpeg ${ppc(Math.max(0, tot - own))} (only Echo 2.0.11+ says)</p></section>`;
  const parts = (r) => r.p_all == null || r.p_own == null ? "" : `<section class="pd-s"><h3>Where the CPU goes <span class="sub">of ${ppc(r.p_all)}, newer Echo only</span></h3><div class="pd-facts">${f("Window", ppc(r.p_ui))}${f("Capture", ppc(r.p_cap))}${f("Audio", ppc(r.p_aud))}${f("Driver / player", ppc(Math.max(0, r.p_own - r.p_ui - r.p_cap - r.p_aud)))}${f("Recorder", ppc(r.p_rec))}${f("Jobs", ppc(r.p_job))}</div></section>`;
  let h, body;
  if (id === "how") {
    h = ["i", "How these numbers are counted", "Performance & PCs"];
    body = `<section class="pd-s"><p>Echo and its encoder are measured once a minute on each PC (CPU = share of the whole PC, like Task Manager) and sent with the update check: numbers and hardware names only, nothing that says who.</p>
      <p><b>Recording</b> = only the minutes Echo's replay buffer ran (a game being recorded), whatever the window did. <b>Overall</b> = every minute, recording or not. Each minute counts under what the window was doing most of it; "In the tray" + recording = someone playing with Echo hidden, the usual case.</p>
      <p><b>GPU encoder</b> = the graphics card encodes the video itself (zero-copy), plus minutes when nothing was recorded. <b>CPU encoder</b> = the recorder's fallbacks, where the picture goes through the processor; they cost far more CPU, so they're kept apart.</p>
      <p><b>VRAM</b> = Echo's share of the graphics card's own memory (what a game next to it can't use), Windows only, Echo 2.0.7+. <b>Typical PC</b> = the middle PC-day; averages lean towards the PCs that ran longest. Only Echo 2.0.11+ is counted.</p></section>`;
  } else if (x.kind === "b") {
    const r = x.r; h = [tag(r.k), r.k || "unknown", `${r.pcs} PC-days · ${phrs(r.mins)} measured · ${esc(stName(perfSt))}`];
    body = `<div class="pd-facts">${f("Rec CPU", r.rmins ? ppc(r.rcpu) : "-")}${f("Rec memory", r.rmins ? pmb(r.rmem) : "-")}${f("Recorded", phrs(r.rmins))}${f("CPU", ppc(r.cpu))}${f("Memory", pmb(r.mem))}${f("Peak memory", pmb(r.mem_peak))}${f("VRAM", pmb(r.vram))}${f("VRAM peak", pmb(r.vram_peak))}${f("PC-days", r.pcs)}</div>${split(r.rcpu_self, r.rcpu_split)}${parts(r)}`;
  } else if (x.kind === "r") {
    const r = x.r; h = [tag(r.gpu), r.gpu || "Unknown graphics card", `${esc(when(r.at))} · ${esc(stName(r.state))}`];
    body = `<div class="pd-facts">${f("Rec CPU", r.rn ? ppc(r.rc / 10) : "-")}${f("Rec memory", r.rn ? pmb(r.rm) : "-")}${f("Measured", phrs(r.n))}${f("CPU", ppc(r.c / 10))}${f("Memory", pmb(r.m))}${f("VRAM", pmb(r.g) + (r.gp != null ? ` <small>peak ${pmb(r.gp)}</small>` : ""))}</div>
      <section class="pd-s"><h3>The PC</h3><div class="pd-list">${li("Echo", esc(r.ver))}${li("System", esc(r.osname || r.os) + (r.cc ? " · " + flag(r.cc) + " " + esc(r.cc) : ""))}${li("Processor", esc(r.cpu || "?") + (r.cores ? ` (${r.cores} threads)` : ""))}${li("Graphics card", esc(r.gpu || "?"))}${li("Memory", r.ram ? r.ram + " GB" : "?")}
        ${li("Recording at", esc(r.res || "?") + (r.fps ? " @ " + r.fps : ""))}${li("Encoder", esc([r.enc, r.encn].filter(Boolean).join(" · ")))}${li("Player", esc(r.pdec))}${li("Audio", esc(r.aud))}</div></section>
      ${r.rn && r.rce != null ? split(r.rce / 10, r.rc / 10) : ""}${r.xr != null && r.ce != null ? parts({ p_all: r.c / 10, p_own: r.ce / 10, p_ui: r.xu / 10, p_cap: r.xc / 10, p_aud: r.xa / 10, p_rec: r.xr / 10, p_job: r.xj / 10 }) : ""}`;
  } else {
    const r = x.r; h = [tag(r.gpu), r.gpu || "Unknown graphics card", `last ${esc(when(r.at))}`];
    body = `<div class="pd-facts">${f("Ended on", esc(r.enc || "nothing worked"))}${f("PC-days", r.pcs)}${f("Echo", esc(r.ver || "?"))}</div>
      <section class="pd-s"><h3>The PC</h3><div class="pd-list">${li("Processor", esc(r.cpu || "?"))}${li("System", esc(r.osname || "?"))}</div></section>
      <section class="pd-s"><h3>What ffmpeg said</h3><pre class="pd-pre">${esc(encErr(r.err))}</pre></section>`;
  }
  sideShow(`<div class="pd-h"><span class="pav relav">${h[0]}</span><div class="pd-n"><b>${esc(h[1])}</b><div class="sub">${h[2]}</div></div><button class="pd-close" data-a="close" aria-label="Close">×</button></div>${body}`, id);
}
function perfPick() {
  const box = $("#perfbox"); if (!box) return;
  box.onclick = (e) => {
    const b = e.target.closest("[data-cpu],[data-st],[data-dim],[data-pr],[data-perf],[data-more]"); if (!b) return;
    if (b.dataset.pr || b.dataset.perf) return perfShow(b.dataset.pr || b.dataset.perf);
    if (b.dataset.cpu) perfCpu = b.dataset.cpu === "1"; else if (b.dataset.st) { perfSt = b.dataset.st; perfN = 10; } else if (b.dataset.dim) { perfDim = b.dataset.dim; perfAll = false; } else if (b.dataset.more === "all") perfAll = true; else perfN += 20;
    box.innerHTML = perfBody();
  };
}

// ----- releases: fix the "What changed?" text, hide a release, pause it as an update -----
// Releases (4 Dec 2026): a short list; a version opens in the side panel (text, update offer, hide)
let RELS = [];
const relHidden = (r) => { const n = String(r.notes || "").trim(); return !n || n.startsWith("#"); };
const relPills = (r) => (r.out === false ? '<span class="pill">building</span>' : "") + (relHidden(r) ? `<span class="pill bad">${String(r.notes || "").trim().startsWith("#") ? "internal" : "hidden"}</span>` : "")
  + (r.paused ? '<span class="pill bad">updates paused</span>' : "") + (!relHidden(r) && !r.paused && r.out !== false ? '<span class="pill good">live</span>' : "");
function releases(list) {
  RELS = list || [];
  if (!RELS.length) return "";
  const rows = RELS.map((r, i) => { const n = String(r.notes || "").trim();
    return `<tr data-rel="${esc(r.version)}"${i >= 8 ? ' class="relx" hidden' : ""}><td><b>${esc(r.version)}</b></td><td class="sub">${day(r.at)}</td>
      <td class="relt">${relHidden(r) ? `<span class="sub">${n ? esc(n) : "no text"}</span>` : esc(n)}</td><td class="relp">${relPills(r)}</td></tr>`; }).join("");
  const building = RELS.some((r) => r.out === false);
  return `<h2>Releases <span class="sub">${RELS.length} versions${building ? " · one is building" : ""}</span></h2>
    <p class="sub" style="margin:-4px 0 10px">Click a version to change its text (changelog, Echo's What's new, the update offer), pause its update or hide it.</p>
    <div class="wrap"><table id="rels"><tr><th>Version</th><th>Out</th><th>What changed</th><th></th></tr>${rows}</table></div>
    ${RELS.length > 8 ? `<button id="relall" style="margin-top:10px">Show all ${RELS.length}</button>` : ""}`;
}
function relShow(v, keep) {
  const r = RELS.find((x) => x.version === v); if (!r) return;
  const d = pPanelEl(), y = keep ? d.scrollTop : 0;
  pOpen = ""; relOpen = v; sideOpen = "";
  d.innerHTML = `<div class="pd-h"><span class="pav relav">${esc(String(v).split(".").slice(-1)[0])}</span><div class="pd-n"><b>Echo ${esc(v)}</b><div class="sub">Out ${esc(when(r.at))}</div><div class="pd-tags">${relPills(r)}</div></div>
      <button class="pd-close" data-a="close" aria-label="Close">×</button></div>
    <section class="pd-s"><h3>What changed</h3><textarea id="rel-notes" rows="9">${esc(r.notes || "")}</textarea>
      <div class="pd-row"><button data-a="rsave">Save text</button></div>
      <p class="sub">Shows on echoclip.link/changelog, in Echo's "What's new" and in the update offer - a fix here updates all three. Empty or starting with # = hidden.</p></section>
    <section class="pd-s"><h3>Update offer</h3><p class="sub">${r.paused ? "Paused: Echo doesn't offer this version. Downloads on the website still work." : relHidden(r) ? "Not offered while it's hidden." : "Offered to everyone on an older version."}</p>
      <div class="pd-row"><button data-a="rpause">${r.paused ? "Resume updates" : "Pause updates"}</button></div>
      <p class="sub">A new version shows up here within a minute of publishing, so it can be paused while GitHub is still building it.</p></section>
    <section class="pd-s pd-danger"><h3>Hide</h3><p class="sub">Takes it off the changelog and out of the update offer (the text is emptied).</p><div class="pd-row"><button class="bad" data-a="rhide">Hide ${esc(v)}</button></div></section>
    <div class="pd-msg" id="pd-msg" role="status"></div>`;
  d.scrollTop = y;
  document.body.classList.add("pdon");
  document.querySelectorAll("#rels tr").forEach((x) => x.classList.toggle("on", x.dataset.rel === v));
}
async function relAct(a) {
  const r = RELS.find((x) => x.version === relOpen); if (!r) return;
  let b = null;
  if (a === "rsave") b = { version: r.version, notes: ($("#rel-notes") || {}).value || "" };
  else if (a === "rhide") { if (!confirm(`Hide ${r.version} from the changelog and updates?`)) return; b = { version: r.version, notes: "" }; }
  else if (a === "rpause") b = { version: r.version, paused: !r.paused };
  if (!b) return;
  if (!(await pCall("/admin/release", b))) return;
  if ("notes" in b) r.notes = b.notes; if ("paused" in b) r.paused = b.paused;
  await load();
  pMsg(a === "rsave" ? "Saved" : a === "rhide" ? "Hidden" : b.paused ? "Updates paused" : "Updates on again");
}

// ----- tabs (11 Nov 2026): the chosen tab is in the address (#apps, ...) so a link opens it, and remembered in this browser -----
const TABS = [["overview", "Overview"], ["people", "People"], ["apps", "Apps & versions"], ["perf", "Performance & PCs"], ["web", "Website"], ["cloud", "Echo Cloud"], ["mod", "Moderation"]];
let VIS = TABS; // the tabs the shown app has numbers for (draw sets it)
const isTab = (t) => VIS.some((x) => x[0] === t);
function curTab() {
  const h = location.hash.slice(1); if (isTab(h)) return h;
  let t = ""; try { t = localStorage.getItem("echo_admin_tab") || ""; } catch { }
  return isTab(t) ? t : "overview";
}
function showTab(t) {
  const bar = document.querySelector(".tabs"); if (!bar) return;
  document.querySelectorAll(".tab").forEach((x) => x.hidden = x.dataset.tab !== t);
  const rb = $("#rbar"); if (rb) { rb.hidden = !(t === "overview" || t === "apps"); rb.style.top = bar.offsetHeight + "px"; }
  bar.querySelectorAll("a").forEach((a) => a.classList.toggle("on", a.dataset.tab === t));
  const on = bar.querySelector("a.on"); if (on) bar.scrollLeft = Math.max(0, on.offsetLeft - (bar.clientWidth - on.offsetWidth) / 2); // phone: keep it in view
  try { localStorage.setItem("echo_admin_tab", t); } catch { }
  if (location.hash.slice(1) !== t) history.replaceState(null, "", "#" + t);
}
window.addEventListener("hashchange", () => {
  showTab(curTab());
  // a new tab starts at its top (measured from the title row: the sticky bar's own offsetTop moves with it)
  const top = document.querySelector(".top"), y = top ? top.offsetTop + top.offsetHeight : 0;
  if (top && window.scrollY > y) window.scrollTo(0, y);
});

function draw(j) {
  // lite = an app counted by the Sonela hub (sonela.app/admin): daily downloads, installs, users and versions - no
  // Echo Cloud, money, performance, website or moderation parts (their tabs are hidden)
  const lite = !!j.lite;
  const has = { overview: true, apps: !!j.apps, perf: !!j.perf, web: !!j.site && !lite, cloud: !!j.users, mod: !!j.users, people: !!j.people };
  VIS = TABS.filter(([t]) => has[t]);
  // costs are in USD (Cloudflare bills USD); shown next to EUR income, close enough for a glance (peopleMoney)
  // Echo installs, all time (10 Nov 2026): Echo 2.0.1+ sends a one-time "new install" with its first update check
  const I = j.installs || { total: 0, windows: 0, linux: 0, d1: 0, d7: 0 };
  const rows = (list, f) => list.length ? list.map(f).join("") : `<tr><td colspan="9" class="sub">None</td></tr>`;
  // tabs (11 Nov 2026): everything is drawn once from the one /admin/stats answer; a tab only shows / hides its part
  const sec = (t, html) => `<section class="tab" data-tab="${t}" hidden>${html}</section>`;
  const SK = (j.site && j.site.keys) || {};
  // the date bar's data: every day the answer has, the server's UTC day, the day "Today" shows (viewDay), the first counted day
  J = j; D = dayData(j); spN = 0;
  SRV = (j.apps && j.apps.today) || new Date(j.at * 1000).toISOString().slice(0, 10);
  ZONED = j.tz || ""; TZFROM = j.tz_from || ""; VDAY = viewDay(SRV);
  const known = Object.keys(D).filter((d) => { const x = D[d]; return x.win + x.lin + x.inst + x.dl + x.vis > 0; }).sort();
  FIRST = [(j.apps && j.apps.first) || "", (j.site && j.site.first) || ""].filter(Boolean).sort()[0] || known[0] || "";
  $("#app").innerHTML = `
    <div class="top">${switcher()}<span class="sub" id="upd" data-at="${j.at}" title="${esc(when(j.at))}">updated just now</span><span class="sp"></span>
      <select id="tz" title="Time zone for the times and dates on this page" aria-label="Time zone">${TZS.map(([z, n]) => `<option value="${z}"${z === TZ ? " selected" : ""}>${n}</option>`).join("")}</select>
      <span class="sub keys" title="keyboard: 1-${VIS.length} switch tabs, ← → page the dates, R refreshes">keys 1–${VIS.length} · ← → · R</span><button id="re">Refresh</button><button id="out">Sign out</button></div>
    <nav class="tabs">${VIS.map(([t, n]) => `<a href="#${t}" data-tab="${t}">${n}${t === "mod" ? '<span class="cnt" id="modcnt" hidden></span>' : ""}</a>`).join("")}</nav>

    <div class="rbar" id="rbar"></div>

    ${sec("overview", `
    ${attention(j)}
    <div id="ovhead"></div>
    ${peopleMoney(j, I)}`)}

    ${sec("apps", `${j.apps ? `<h2>${esc(appName())} apps</h2>
    <p class="sub" style="margin:-6px 0 10px">${lite ? esc(j.apps.note || "") : "PCs with Echo: copies that checked for updates, each PC once a day (midnight to midnight in the time zone picked top right). Told apart by internet address + system, so roughly one per PC."}</p>` : ""}
    <div id="aprange"></div>
    ${appsFixed(j.apps, j.site)}
    ${lite ? "" : crashes(SK)}
    ${releases(j.releases)}`)}

    ${has.people ? sec("people", peopleTab(j.people)) : ""}

    ${has.perf ? sec("perf", perfSec(j)) : ""}

    ${has.web ? sec("web", website(j.site)) : ""}

    ${has.cloud ? sec("cloud", cloudTab(j)) : ""}

    ${has.mod ? sec("mod", `<div id="modsec"><h2>Moderation</h2><div class="sub">Loading…</div></div>`) : ""}

    ${lite ? `<details class="about note"><summary>How these numbers are counted</summary>${esc(j.note || "")}</details>` : `<details class="about note"><summary>How these numbers are counted</summary>Only Echo Cloud accounts are counted (people who only record or use their own cloud aren't visible here).
      Storage is the last count per account. Income is what each subscription pays per month after discounts (yearly plans divided by 12), before Polar's fee and VAT;
      Polar → Finance has the exact numbers. Costs: Cloudflare R2 storage + the domain; Workers and D1 are on the free plan.
      Website: counted without cookies or stored IP addresses (bots and scripts skipped); "visitors" are unique per day, days are UTC.
      "Came from" only lists other websites (Discord, Reddit, Google…); direct visits aren't listed.</details>`}`;
  drawRange();
  showTab(curTab());
  $("#re").onclick = () => load(true);
  $("#tz").onchange = (e) => { TZ = e.target.value; try { localStorage.setItem("sonela_admin_tz", TZ); } catch { } draw(j); load(); }; // drawn at once, then the zone's own day numbers
  perfPick(); webPick(); cloudPick();
  tickUpdated();
  // releases: a row opens it in the side panel
  const rels = $("#rels");
  if (rels) rels.onclick = (e) => { const tr = e.target.closest("tr[data-rel]"); if (tr) relShow(tr.dataset.rel); };
  const relall = $("#relall");
  if (relall) relall.onclick = () => { document.querySelectorAll("#rels tr.relx").forEach((x) => x.hidden = false); relall.remove(); };
  if (relOpen) relShow(relOpen, true);
  if (has.mod) loadMods();
  pWire();
  $("#out").onclick = () => { fetch(API + "/auth/logout", { method: "POST", headers: auth() }).catch(() => { }); try { localStorage.removeItem("echo_admin_token"); } catch { } key = ""; login(); };
}
// ----- moderators: they sign in at echoclip.link/mod with their Echo Cloud email -----
async function loadMods() {
  let r; try { r = await fetch(API + "/admin/mods", { headers: auth() }); } catch { return; }
  if (r.ok) drawMods(await r.json());
}
async function modsPost(b, ask) {
  if (ask && !confirm(ask)) return;
  const out = $("#modmsg"); if (out) out.textContent = "…";
  try {
    const r = await fetch(API + "/admin/mods", { method: "POST", headers: auth({ "content-type": "application/json" }), body: JSON.stringify(b) });
    const x = await r.json().catch(() => ({}));
    if (r.ok) drawMods(x); else if (out) out.textContent = x.error || "Error " + r.status; else alert(x.error || "Error " + r.status);
  } catch { if (out) out.textContent = "Couldn't reach echoclip.link"; }
}
// ----- Moderation (4 Dec 2026, in the People tab's look): chips for the reports, the moderators, the log and removing
// by link; a report opens in the side panel with every reason
let MODS = null, modV = "reports", modQ = "";
const KIND = { s: "Link", c: "Comment", u: "Profile" };
function drawMods(m) {
  if (m) MODS = m; m = MODS; const box = $("#modsec"); if (!box || !m) return;
  const cnt = $("#modcnt"); if (cnt) { cnt.textContent = m.open.length; cnt.hidden = !m.open.length; }
  // the Overview's "Needs attention" list learns about open reports here (they load after the page)
  const am = $("#attmod"); if (am && m.open.length) { am.hidden = false; am.querySelector(".att-t").textContent = `${m.open.length} open report${m.open.length === 1 ? "" : "s"} to look at`; const ok = $("#attok"); if (ok) ok.hidden = true; }
  const V = [["reports", "Open reports", m.open.length], ["mods", "Moderators", m.mods.length], ["log", "Log", m.log.length], ["remove", "Remove by link", ""]];
  let body = "";
  if (modV === "reports") body = `<div class="wrap"><table id="reptab"><tr><th>Kind</th><th>What</th><th>Whose</th><th class="n">Reports</th><th>Why</th><th>Last</th><th></th></tr>
    ${m.open.map((o, i) => { const who = o.kind === "u" ? o.target : o.by || "", first = o.items[0] || {};
      return `<tr class="pk" data-rep="${i}" data-pr="rep${o.kind}${esc(o.target)}"><td><span class="pt">${KIND[o.kind] || o.kind}</span>${o.exists ? "" : ' <span class="pt bad">gone</span>'}${o.hidden ? ' <span class="pt">hidden</span>' : ""}</td><td class="pwide">${repWhat(o)}</td>
        <td>${who ? pCell("", who) : '<span class="sub">-</span>'}</td><td class="n">${o.n}</td><td class="pwide">${esc(first.reason || "")}${first.details ? ": " + esc(String(first.details).slice(0, 90)) : ""}${o.items.length > 1 ? ` <span class="sub">+${o.items.length - 1} more</span>` : ""}</td>
        <td>${ago(o.last)}</td><td class="racts">${repActs(o)}</td></tr>`; }).join("") || none(7, "No open reports - nothing to do")}</table></div>`;
  else if (modV === "mods") body = `<div class="ptools"><input id="modem" placeholder="Email of their Echo Cloud account" aria-label="New moderator"><button id="modadd">Add moderator</button><span class="sub" id="modmsg"></span></div>
    <div class="wrap"><table><tr><th>Moderator</th><th>Can</th><th>Added</th><th>Last active</th><th></th></tr>${m.mods.map((x) => `<tr><td>${pCell(x.email)}</td>
      <td><select class="lvmod" data-e="${esc(x.email)}"><option value="mod">Moderator</option><option value="helper"${x.level === "helper" ? " selected" : ""}>Helper</option></select></td><td>${ago(x.added)}</td><td>${x.seen ? ago(x.seen) : "-"}</td>
      <td class="racts"><button class="rmmod" data-e="${esc(x.email)}">Remove</button></td></tr>`).join("") || none(5, "No moderators yet")}</table></div>`;
  else if (modV === "log") body = `<div class="ptools"><input id="modq" type="search" placeholder="Search who, what or on" value="${esc(modQ)}" aria-label="Search the log"><span class="sub" id="modn"></span></div>
    <div class="wrap"><table id="modlog"></table></div>`;
  else body = `<div class="two"><div class="card"><div class="cc-t">Reported share link</div><input id="rmshare" placeholder="https://echoclip.link/s/…" style="width:100%;margin:10px 0 8px">
      <label class="sub"><input type="checkbox" id="rmclip"> also delete the clip itself</label><div class="pd-row"><button class="bad" id="rmsharego">Remove link</button><span class="sub" id="rmsharemsg"></span></div></div>
    <div class="card"><div class="cc-t">Reported profile</div><input id="rmprof" placeholder="@name or https://echoclip.link/u/…" style="width:100%;margin:10px 0 8px">
      <label class="sub"><input type="checkbox" id="rmblock" checked> block the @name so nobody can take it again</label><div class="pd-row"><button class="bad" id="rmprofgo">Remove profile</button><span class="sub" id="rmprofmsg"></span></div></div></div>`;
  box.innerHTML = `<h2>Moderation <span class="sub">moderators sign in at <a href="${SITE}/mod" target="_blank" rel="noopener">echoclip.link/mod</a></span><button class="pd-link" data-mv="roles">Who can do what</button></h2>
    <div class="pchips">${V.map(([id, n, c]) => `<button class="pchip" data-mv="${id}" aria-pressed="${id === modV}">${n}${c === "" ? "" : `<b>${c}</b>`}</button>`).join("")}</div>${body}`;
  box.onclick = (e) => {
    const c = e.target.closest("[data-mv]"); if (c) { if (c.dataset.mv === "roles") return modRoles(); modV = c.dataset.mv; return drawMods(); }
    const tr = e.target.closest("tr[data-rep]"); if (tr && !e.target.closest("[data-pe],a,button,select,input")) repShow(+tr.dataset.rep);
  };
  if (modV === "mods") {
    $("#modadd").onclick = () => { const e = $("#modem").value.trim(); if (e) modsPost({ email: e }); };
    box.querySelectorAll(".lvmod").forEach((x) => x.onchange = () => modsPost({ email: x.dataset.e, level: x.value }));
    box.querySelectorAll(".rmmod").forEach((b) => b.onclick = () => modsPost({ email: b.dataset.e, remove: true }, `Remove ${b.dataset.e} as moderator?`));
  }
  if (modV === "log") { const q = $("#modq"); q.oninput = () => { modQ = q.value; modLog(); }; modLog(); }
  if (modV === "remove") {
    $("#rmsharego").onclick = () => { const v = $("#rmshare").value.trim(); if (v && confirm("Remove this share link?")) takeDown("/admin/takedown", { id: v, delete_clip: $("#rmclip").checked }, $("#rmsharemsg")); };
    $("#rmprofgo").onclick = () => { const v = $("#rmprof").value.trim(); if (v && confirm("Remove this profile?")) takeDown("/admin/profile-takedown", { handle: v, block: $("#rmblock").checked }, $("#rmprofmsg")); };
  }
  if (sideOpen.startsWith("rep")) { const i = MODS.open.findIndex((o) => "rep" + o.kind + o.target === sideOpen); if (i >= 0) repShow(i, true); else pClose(); }
}
const repWhat = (o) => o.kind === "s" ? `<a href="${SITE}/s/${esc(o.target)}" target="_blank" rel="noopener">${esc(o.title || "/s/" + o.target)}</a>`
  : o.kind === "c" ? `“${esc(String(o.title || "").slice(0, 120))}”${o.on ? `<div class="sub">on <a href="${SITE}/s/${esc(o.on)}" target="_blank" rel="noopener">/s/${esc(o.on)}</a></div>` : ""}`
  : `<a href="${SITE}/u/${esc(o.target)}" target="_blank" rel="noopener">@${esc(o.target)}</a>`;
function repActs(o) {
  const act = (a, n, cls) => `<button class="ract${cls ? " " + cls : ""}" data-a="${a}" data-k="${o.kind}" data-t="${esc(o.target)}">${n}</button>`;
  return !o.exists ? act("dismiss", "Dismiss") : o.kind === "s" ? act("hide", o.hidden ? "Hidden" : "Hide") + act("rmlink", "Remove link", "bad") + act("dismiss", "Dismiss")
    : o.kind === "c" ? act("hidec", o.hidden ? "Hidden" : "Hide comment") + act("dismiss", "Dismiss") : act("rmprof", "Remove profile", "bad") + act("dismiss", "Dismiss");
}
// one report in the side panel: every reason with the reporter's note and email, the person, the same buttons
function repShow(i) {
  const o = MODS.open[i]; if (!o) return;
  const who = o.kind === "u" ? o.target : o.by || "";
  sideShow(`<div class="pd-h"><span class="pav relav">${esc((KIND[o.kind] || "?")[0])}</span><div class="pd-n"><b>${esc(KIND[o.kind] || "Report")} reported ${o.n} time${o.n === 1 ? "" : "s"}</b><div class="sub">last ${ago(o.last)}</div>
      <div class="pd-tags">${o.exists ? "" : '<span class="pt bad">gone</span>'}${o.hidden ? '<span class="pt">hidden</span>' : ""}</div></div><button class="pd-close" data-a="close" aria-label="Close">×</button></div>
    <section class="pd-s"><h3>What</h3><p>${repWhat(o)}</p></section>
    ${who ? `<section class="pd-s"><h3>Whose</h3>${pCell("", who)}</section>` : ""}
    <section class="pd-s"><h3>Why <span class="sub">${o.items.length}</span></h3><div class="pd-list">${o.items.map((x) => `<div class="pd-li"><span><b>${esc(x.reason)}</b>${x.details ? `<div class="sub">${esc(x.details)}</div>` : ""}</span><span class="sub">${esc(x.contact || "")}</span></div>`).join("")}</div></section>
    <section class="pd-s"><h3>Do</h3><div class="pd-row">${repActs(o)}</div></section>`, "rep" + o.kind + o.target);
}
function modLog() {
  const q = modQ.trim().toLowerCase(), l = MODS.log.filter((x) => !q || [x.who, x.action, x.target, x.detail].join(" ").toLowerCase().includes(q));
  const name = (t) => /^@[a-z0-9_.-]+$/i.test(t || "") ? personLink(t.slice(1)) : pFind(t) ? `<a href="#people" data-pe="${esc(t)}">${esc(t)}</a>` : esc(t);
  $("#modlog").innerHTML = `<tr><th>When</th><th>Who</th><th>What</th><th>On</th><th>Detail</th></tr>` + (l.map((x) => `<tr><td>${ago(x.at)}</td><td>${name(x.who)}</td><td>${esc(x.action)}</td><td>${name(x.target)}</td><td class="pwide sub">${esc(x.detail || "")}</td></tr>`).join("") || none(5, "Nothing matches"));
  $("#modn").textContent = `${l.length} of ${MODS.log.length} · newest first`;
}
function modRoles() {
  sideShow(`<div class="pd-h"><span class="pav relav">M</span><div class="pd-n"><b>Who can do what</b><div class="sub">at echoclip.link/mod, signed in with their Echo Cloud email</div></div><button class="pd-close" data-a="close" aria-label="Close">×</button></div>
    <section class="pd-s"><h3>Helper</h3><p class="sub">Handles reports, hides links and comments, clears parts of a profile.</p></section>
    <section class="pd-s"><h3>Moderator</h3><p class="sub">Everything a helper does, and removes links and profiles, changes @names, suspends for up to 30 days, warns by mail, keeps the word list and gives the Clipper and Tester badges.</p></section>
    <section class="pd-s"><h3>Only you</h3><p class="sub">Deleting clips and accounts, seeing emails, Echo Premium and every other badge. A person's role is set in their panel on the People tab.</p></section>`, "roles");
}
// takedowns: the owner's email comes back so you can write to them if needed
async function takeDown(path, b, out) {
  out.textContent = "…";
  try {
    const r = await fetch(API + path, { method: "POST", headers: auth({ "content-type": "application/json" }), body: JSON.stringify(b) });
    const x = await r.json().catch(() => ({}));
    out.textContent = r.ok ? `Done${x.owner ? " · owner " + x.owner : ""}${x.blocked ? " · @name blocked" : ""}` : (x.error || "Error " + r.status);
  } catch { out.textContent = "Couldn't reach echoclip.link"; }
}

load();
