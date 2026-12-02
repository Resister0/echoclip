// Signed in on the website: the account button in the header, and for moderators a bar on clip and profile pages.
// The session stays in this browser (localStorage), nothing is asked from the server while nobody is signed in.
(() => {
  const KEY = "echo_site_token", T = (s) => (window.ECHO_T && window.ECHO_T[s]) || s;
  const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const get = (k) => { try { return localStorage.getItem(k) || ""; } catch { return ""; } };
  const PERSON = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M4.5 20c1-3.6 4-5.5 7.5-5.5s6.5 1.9 7.5 5.5"/></svg>';
  const token = get(KEY);
  const page = location.pathname.match(/^\/([su])\/([a-z0-9_-]+)$/i);
  // a link with a name of its own: what the moderators' calls need is its id
  const clip = document.querySelector(".player[data-id]");
  if (page && page[1] === "s" && clip) page[2] = clip.dataset.id;

  const css = document.createElement("style");
  css.textContent = `
.ac,.ac *,.ac i::after{box-sizing:border-box}.ac{position:relative;flex:none}
header .bar>.ac{margin-left:auto}header .bar>.top+.ac{margin-left:8px}@media(max-width:640px){header .bar>.top+.ac{margin-left:auto}}
.ac>a,.ac>button{display:grid;place-items:center;width:44px;height:44px;padding:0;border:0;border-radius:50%;background:none;color:#c4c4c4;cursor:pointer;font:inherit}
.ac>a:hover,.ac>button:hover{color:#efefef;background:#ffffff12}
.ac svg{width:20px;height:20px;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
.ac i{position:relative;display:grid;place-items:center;width:30px;height:30px;border-radius:50%;color:#fff;font-style:normal;font-size:14px;font-weight:500}
.ac i img{width:100%;height:100%;border-radius:50%;object-fit:cover}
.ac i[data-n]::after{content:attr(data-n);position:absolute;right:-7px;top:-6px;min-width:18px;height:18px;padding:0 5px;border-radius:9px;background:#e0483f;color:#fff;font-size:12px;line-height:18px;text-align:center;box-shadow:0 0 0 2px #0a0a0a}
.ac__pop{position:absolute;right:0;top:calc(100% + 10px);z-index:60;width:max-content;min-width:210px;max-width:min(300px,calc(100vw - 40px));padding:8px;border-radius:16px;background:#151515;border:1px solid #ffffff1f;box-shadow:0 20px 60px #000a;font-size:15px}
.ac__pop[hidden]{display:none}
.ac__pop p{margin:0;padding:8px 12px 10px;color:#efefef;font-weight:500;overflow-wrap:anywhere}.ac__pop p small{display:block;color:#a8a8ad;font-size:13px;font-weight:400}
.ac__pop :is(a,button){display:flex;align-items:center;gap:8px;width:100%;min-height:44px;padding:0 12px;border:0;border-radius:10px;background:none;color:#efefef;font:inherit;text-align:left;text-decoration:none;cursor:pointer}
.ac__pop :is(a,button):hover{background:#ffffff12}.ac__pop b{margin-left:auto;padding:0 8px;border-radius:99px;background:#e0483f;font-size:13px;font-weight:500}
@media(max-width:1023px){.nav.is-open .nav__actions{grid-template-columns:auto auto 1fr;align-items:center}.nav.is-open .nav__actions>.btn{grid-column:1/-1}.nav.is-open .ac__pop{top:auto;bottom:calc(100% + 10px)}.nav.is-open .ac{justify-self:end}}
.ac :focus-visible{outline:2px solid #a996ff;outline-offset:2px}
.mb{display:flex;flex-wrap:wrap;align-items:center;gap:10px 12px;margin:20px 0 0;padding:12px 12px 12px 18px;border-radius:16px;background:#151515;border:1px solid #ffffff1f;font-size:15px}
.mb svg{width:20px;height:20px;flex:none;fill:none;stroke:#a996ff;stroke-width:1.8;stroke-linejoin:round}
.mb span{margin-right:auto;min-width:0;color:#c4c4c4}.mb span b{color:#efefef;font-weight:500}.mb .bad{color:#ff8b84}
.mb :is(a,button){display:inline-flex;align-items:center;min-height:40px;padding:0 16px;border-radius:999px;border:1px solid #ffffff2b;background:none;color:#efefef;font:inherit;font-weight:500;text-decoration:none;cursor:pointer}
.mb :is(a,button):hover{background:#ffffff12}.mb .danger{color:#ff8b84}`;
  document.head.append(css);

  // where the button goes: before Download on the site's pages, at the end of the header on clip and profile pages
  const bar = document.querySelector(".nav__actions, header .bar");
  if (!bar) return;
  const box = document.createElement("div");
  box.className = "ac";
  const last = bar.querySelector(".btn--primary, .get");
  last ? last.before(box) : bar.append(box);
  if (last && last.classList.contains("get")) last.style.marginLeft = "0";

  const out = () => {
    const back = /^\/signin/.test(location.pathname) ? "/" : location.pathname;
    box.innerHTML = `<a href="/signin?next=${encodeURIComponent(back)}" title="${esc(T("Sign in"))}" aria-label="${esc(T("Sign in"))}">${PERSON}</a>`;
  };
  if (!token) return out();

  const api = async (method, path, b) => {
    const r = await fetch(path, { method, headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: b ? JSON.stringify(b) : undefined });
    return { ok: r.ok, status: r.status, x: await r.json().catch(() => ({})) };
  };
  const forget = () => { try { localStorage.removeItem(KEY); sessionStorage.removeItem("echo_site_me"); } catch { /* private window */ } };

  // the answer is kept for a minute, so going from page to page doesn't ask every time
  const who = page && page[1] === "u" ? page[2].toLowerCase() : "";
  async function me() {
    if (!who) try { const c = JSON.parse(sessionStorage.getItem("echo_site_me") || "null"); if (c && Date.now() - c.at < 60000) return c.x; } catch { /* ask */ }
    const r = await api("GET", "/account" + (who ? "?u=" + encodeURIComponent(who) : ""));
    if (r.status === 401) { forget(); out(); return null; }
    if (!r.ok) return null;
    try { sessionStorage.setItem("echo_site_me", JSON.stringify({ at: Date.now(), x: r.x })); } catch { /* fine */ }
    return r.x;
  }
  function menu(m) {
    const name = m.name || m.email;
    box.innerHTML = `<button type="button" aria-haspopup="true" aria-expanded="false" aria-label="${esc(name)}"><i style="background:${esc(m.color)}"${m.open ? ` data-n="${m.open > 99 ? "99+" : m.open}"` : ""}>${m.avatar ? `<img src="${esc(m.avatar)}" alt="">` : esc(name[0].toUpperCase())}</i></button>
      <div class="ac__pop" hidden><p>${esc(name)}<small>${m.handle ? "@" + esc(m.handle) : T("No profile yet")}</small></p>
      ${m.handle ? `<a href="/u/${esc(m.handle)}">${T("Your profile")}</a>` : ""}<a href="/links">${T("My links")}</a>${m.clips ? `<a href="/clips">${T("Clips")}</a>` : ""}${m.level ? `<a href="/mod">Moderation${m.open ? `<b>${m.open}</b>` : ""}</a>` : ""}${m.level === "admin" ? `<a href="/admin">Admin</a>` : ""}
      <button type="button" class="off">${T("Sign out")}</button></div>`;
    const b = box.querySelector("button"), pop = box.querySelector(".ac__pop");
    const shut = () => { pop.hidden = true; b.setAttribute("aria-expanded", "false"); };
    b.onclick = (e) => { e.stopPropagation(); pop.hidden = !pop.hidden; b.setAttribute("aria-expanded", String(!pop.hidden)); };
    document.addEventListener("click", (e) => { if (!pop.hidden && !pop.contains(e.target)) shut(); });
    document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !pop.hidden) { shut(); b.focus(); } });
    box.querySelector(".off").onclick = async () => { try { await api("POST", "/auth/logout"); } catch { /* the session runs out by itself */ } forget(); location.href = location.pathname === "/mod" ? "/" : location.pathname; };
  }
  async function modBar(m) {
    const kind = page[1], target = page[2];
    const r = await api("GET", `/mod/about?kind=${kind}&target=${encodeURIComponent(target)}`);
    if (!r.ok) return;
    const { kit } = await import("/modkit.js");
    const { ACT, post } = kit({ token, level: m.level });
    const x = r.x, full = m.level !== "helper", el = document.createElement("section"), self = x.handle && x.handle === m.handle;
    el.className = "mb"; el.setAttribute("aria-label", "Moderation");
    el.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z"/></svg>
      <span>${x.suspended ? `<b class="bad">Suspended.</b> ` : ""}${x.open ? `<b>${x.open} report${x.open === 1 ? "" : "s"}:</b> ${esc(x.reasons.join(", "))}` : "<b>No reports</b>"}</span>
      ${x.open ? `<button data-a="dismiss">Nothing wrong</button>` : ""}${kind === "s" ? `<button class="danger" data-a="hide">Hide link</button>${clip && clip.dataset.public ? `<button class="danger" data-a="unlist">Off the Clips page</button>` : ""}` : `<button class="danger" data-a="clean">Clear parts</button>`}
      ${full && !self && x.handle ? `<button class="danger" data-a="${x.suspended ? "lift" : "suspend"}">${x.suspended ? "Lift suspension" : "Suspend"}</button>` : ""}<a href="/mod?who=${encodeURIComponent(kind === "s" ? "/s/" + target : "@" + target)}">Who is it?</a>`;
    document.querySelector(kind === "s" ? ".info" : ".head").after(el);
    const again = () => location.reload();
    el.querySelectorAll("[data-a]").forEach((b) => b.onclick = async () => {
      const a = b.dataset.a;
      if (a === "dismiss") { const no = await post("/mod/dismiss", { kind, target }); if (no) b.textContent = no; else { el.remove(); modBar(m); } }
      else if (a === "hide") ACT.hide(target, () => { location.href = "/mod?who=" + encodeURIComponent("/s/" + target); });
      else if (a === "unlist") ACT.unlist(target, again);
      else if (a === "clean") ACT.clean(target, again);
      else ACT[a]("@" + x.handle, again, "@" + x.handle);
    });
  }
  me().then((m) => {
    if (!m) return;
    menu(m);
    document.dispatchEvent(new CustomEvent("echo-account", { detail: { me: m, api } }));
    if (m.level && page) modBar(m).catch(() => {});
  }).catch(() => {});
})();
