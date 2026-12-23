// Signed in on the website: the account button in the header, and for moderators their part of the "more" menu on clip
// and profile pages.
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
.ac i:not(:has(*)){display:block;text-align:center;align-content:center;text-box:trim-both cap alphabetic}
.ac i img{width:100%;height:100%;border-radius:50%;object-fit:cover}
.ac i[data-n]::after{content:attr(data-n);position:absolute;right:-7px;top:-6px;min-width:18px;height:18px;padding:0 5px;border-radius:10px;background:#e0483f;color:#fff;font-size:12.5px;line-height:18px;text-align:center;box-shadow:0 0 0 2px #0a0a0a}
.ac__pop{position:absolute;right:0;top:calc(100% + 8px);z-index:60;width:max-content;min-width:240px;max-width:min(320px,calc(100vw - 32px));padding:6px;border-radius:14px;background:#18181bb8;-webkit-backdrop-filter:blur(20px) saturate(1.3);backdrop-filter:blur(20px) saturate(1.3);border:1px solid #ffffff24;box-shadow:0 18px 50px #0008;font-size:15px;text-align:left}
.ac__pop[hidden]{display:none}
.ac__pop p{margin:0 0 4px;padding:8px 12px 10px;border-bottom:1px solid #ffffff14;color:#efefef;font-weight:500;overflow-wrap:anywhere}.ac__pop p small{display:block;color:#a8a8ad;font-size:12.5px;font-weight:400}
.ac__pop :is(a,button){display:flex;align-items:center;gap:10px;width:100%;min-height:40px;padding:0 12px;border:0;border-radius:10px;background:none;color:#efefef;font:inherit;font-size:15px;text-align:left;text-decoration:none!important;cursor:pointer}
.ac__pop :is(a,button) svg{width:18px;height:18px;flex:none;color:#a0a0ab}.ac__pop :is(a,button):hover,.ac__pop :is(a,button):focus-visible{background:#ffffff12;outline:none}.ac__staff{margin-top:4px;padding-top:4px;border-top:1px solid #ffffff14}.ac__pop .ac__make{margin-bottom:4px;background:#7c5cff26;color:#fff;font-weight:500}.ac__pop .ac__make svg{color:#b9a6ff}.ac__pop .ac__make:hover{background:#7c5cff40}.ac__pop .off{margin-top:4px;border-top:1px solid #ffffff14;border-radius:0 0 10px 10px}.ac__pop em{margin-left:auto;padding-left:12px;color:#a8a8ad;font-size:12.5px;font-style:normal;white-space:nowrap}.ac__pop em.mn{font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px}.ac__pop b{margin-left:auto;padding:0 8px;border-radius:99px;background:#e0483f;font-size:12.5px;font-weight:500}
@media(max-width:1023px){.nav.is-open .nav__actions{grid-template-columns:auto auto 1fr;align-items:center}.nav.is-open .nav__actions>.btn{grid-column:1/-1}.nav.is-open .ac__pop{top:auto;bottom:calc(100% + 10px)}.nav.is-open .ac{justify-self:end}}
.ac :focus-visible{outline:2px solid #a996ff;outline-offset:2px}
.fnote{position:fixed;left:50%;bottom:24px;transform:translateX(-50%);z-index:70;width:min(560px,calc(100vw - 32px));display:flex;gap:16px;align-items:flex-start;padding:18px 18px 18px 22px;border-radius:20px;border:1px solid #ffffff24;background:#18181b;box-shadow:0 18px 50px #000a;color:#efefef;font:15px/1.5 "Host Grotesk",system-ui,sans-serif;text-align:left}
.fnote b{display:block;font-size:16px;font-weight:500;margin-bottom:2px}.fnote p{margin:0;color:#c4c4c4}.fnote span>div{display:flex;flex-wrap:wrap;gap:10px;margin-top:14px}
.fnote a.go{display:inline-flex;align-items:center;text-decoration:none}.fnote .go{min-height:40px;padding:0 18px;border-radius:99px;border:0;background:#6a4cf5;color:#fff;font:inherit;font-weight:500;cursor:pointer}.fnote .go:hover{background:#7c5cff}
.fnote .x{flex:none;width:36px;height:36px;margin:-6px -6px 0 auto;border-radius:50%;border:0;background:none;color:#c4c4c4;cursor:pointer;display:grid;place-items:center}.fnote .x:hover{background:#ffffff14;color:#efefef}
.fnote svg{width:18px;height:18px;stroke:currentColor;stroke-width:2;fill:none;stroke-linecap:round}.fnote :focus-visible{outline:2px solid #a996ff;outline-offset:2px}`;
  document.head.append(css);

  // where the button goes: before Download on the site's pages, at the end of the header on clip and profile pages
  const bar = document.querySelector(".nav__actions, header .bar");
  if (!bar) return;
  // site.js may have drawn it already from the last answer
  let box = bar.querySelector(".ac");
  const last = bar.querySelector(".btn--primary, .get");
  if (!box) { box = document.createElement("div"); box.className = "ac"; last ? last.before(box) : bar.append(box); }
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
  const forget = () => { try { localStorage.removeItem(KEY); localStorage.removeItem("echo_site_me_last"); localStorage.removeItem("echo_site_follows"); sessionStorage.removeItem("echo_site_me"); } catch { /* private window */ } };

  // the answer is kept for a minute, so going from page to page doesn't ask every time
  const who = page && page[1] === "u" ? page[2].toLowerCase() : "";
  async function me() {
    if (!who) try { const c = JSON.parse(sessionStorage.getItem("echo_site_me") || "null"); if (c && Date.now() - c.at < 60000) return c.x; } catch { /* ask */ }
    const ask = () => api("GET", "/account" + (who ? "?u=" + encodeURIComponent(who) : "")).catch(() => ({ ok: false }));
    let r = await ask();
    // no answer isn't "signed out": it's asked once more, and after that the page keeps what it knew
    if (!r.ok && r.status !== 401) { await new Promise((ok) => setTimeout(ok, 1200)); r = await ask(); }
    if (r.status === 401) { forget(); out(); return null; }
    if (!r.ok) throw new Error(`account ${r.status || "not reached"}`);
    try {
      sessionStorage.setItem("echo_site_me", JSON.stringify({ at: Date.now(), x: r.x }));
      // only what the header's button shows, for site.js to draw it at once on the next page
      localStorage.setItem("echo_site_me_last", JSON.stringify({ avatar: r.x.avatar || "", color: r.x.color || "", letter: String(r.x.name || r.x.email || "?")[0].toUpperCase(), handle: r.x.handle || "" }));
    } catch { /* fine */ }
    return r.x;
  }
  const I = {"acc": "M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8z M4.5 20c1-3.6 4-5.5 7.5-5.5s6.5 1.9 7.5 5.5", "look": "M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18z M12 3v18", "link": "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1", "lib": "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z M10 9.2v5.6l4.6-2.8z", "shield": "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6z", "set": "M3.5 8h8.5 M17 8h3.5 M3.5 16h3.5 M12 16h8.5 M14.5 10.2a2.2 2.2 0 1 0 0-4.4 2.2 2.2 0 0 0 0 4.4z M9.5 18.2a2.2 2.2 0 1 0 0-4.4 2.2 2.2 0 0 0 0 4.4z", "off": "M12 3v8M6.3 6.3a8 8 0 1 0 11.4 0", "gear": "M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3a1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5a1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8a1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1a1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5a1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"};
  const ic = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
  function menu(m) {
    const name = m.name || m.email;
    box.innerHTML = `<button type="button" aria-haspopup="true" aria-expanded="false" aria-label="${esc(name)}"><i style="background:${esc(m.color)}"${m.open ? ` data-n="${m.open > 99 ? "99+" : m.open}"` : ""}>${m.avatar ? `<img src="${esc(m.avatar)}" alt="">` : esc(name[0].toUpperCase())}</i></button>
      <div class="ac__pop" hidden><p>${esc(name)}<small>${m.handle ? "@" + esc(m.handle) : T("No profile yet")}</small></p>
      ${m.handle ? `<a href="/u/${esc(m.handle)}">${ic(I.acc)}${T("Your profile")}</a><a href="/customize">${ic(I.look)}${T("Customise your page")}</a>`
        // 19 Dec 2026: no profile yet - the site makes one too (Customize asks for a name and an @name), not only Echo
        : `<a class="ac__make" href="/customize">${ic("M12 5v14 M5 12h14")}${T("Make your profile")}</a>`}<a href="/links">${ic(I.link)}${T("My links")}</a>${m.invites ? `<a href="/invite">${ic("M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6z M3.5 19a5.5 5.5 0 0 1 11 0 M18.5 8v6 M15.5 11h6")}${T("Invite a friend")}</a>` : ""}${m.clips ? `<a href="/clips">${ic(I.lib)}${T("Clips")}</a>` : ""}
      <a href="/settings">${ic(I.gear)}${T("Settings")}</a>${m.level ? `<div class="ac__staff"><a href="/mod">${ic(I.shield)}Moderation${m.open ? `<b>${m.open}</b>` : ""}</a>${m.admin ? `<a href="/admin">${ic(I.set)}Admin</a>` : ""}</div>` : ""}<button type="button" class="off">${ic(I.off)}${T("Sign out")}</button></div>`;
    const b = box.querySelector("button"), pop = box.querySelector(".ac__pop");
    const shut = () => { pop.hidden = true; b.setAttribute("aria-expanded", "false"); };
    b.onclick = (e) => { e.stopPropagation(); pop.hidden = !pop.hidden; b.setAttribute("aria-expanded", String(!pop.hidden)); if (!pop.hidden) document.dispatchEvent(new CustomEvent("echo-popup", { detail: pop })); };
    // one menu at a time (language, theme, this one, the "more" menus)
    document.addEventListener("echo-popup", (e) => { if (e.detail !== pop && !pop.hidden) shut(); });
    document.addEventListener("click", (e) => { if (!pop.hidden && !pop.contains(e.target)) shut(); });
    document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !pop.hidden) { shut(); b.focus(); } });
    box.querySelector(".off").onclick = async () => { try { await api("POST", "/auth/logout"); } catch { /* the session runs out by itself */ } forget(); location.href = location.pathname === "/mod" ? "/" : location.pathname; };
  }
  // moderation is a part of the page's "more" menu (the red number on it = open reports), not buttons in everybody's view
  async function modBar(m) {
    // this file is added by site.js, so it can run before the page's own scripts (ask.js brings the menu)
    if (document.readyState === "loading") await new Promise((done) => document.addEventListener("DOMContentLoaded", done, { once: true }));
    const kind = page[1], target = page[2], btn = document.getElementById("more");
    if (!btn || !window.echoMenu) return;
    const { kit } = await import("/modkit.js"), menu = echoMenu(btn);
    const p = await kit({ token, level: m.level }).rows(kind, target, { again: () => location.reload(), gone: () => { location.href = "/mod?who=" + encodeURIComponent("/s/" + target); },
      no: (e) => { menu.note("mod", `<b class="bad">${esc(e)}</b>`); menu.open(true); } });
    if (!p) return;
    menu.part("mod", p);
    menu.count(p.open);
  }
  // 8 Dec 2026, follower lists: asked once, on a profile page (that is where the lists are; on every page it blinked with
  // each click). Profiles made since 20 Dec 2026 are in the lists from the start and aren't asked. Either button answers for good (X = no); Settings > Privacy changes it later
  function listNote() {
    const n = document.createElement("div");
    n.className = "fnote"; n.setAttribute("role", "dialog"); n.setAttribute("aria-label", T("Follower lists"));
    n.innerHTML = `<span><b>${esc(T("New: follower lists"))}</b><p>${esc(T("Anyone can now see who follows a page, but only people who say yes are named. Show your profile in the follower lists of the pages you follow? You can change it any time in Settings."))}</p><div><button type="button" class="go">${esc(T("Show me in follower lists"))}</button></div></span><button type="button" class="x" aria-label="${esc(T("No thanks"))}" title="${esc(T("No thanks"))}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>`;
    const answer = async (yes) => {
      n.remove();
      try { sessionStorage.removeItem("echo_site_me"); } catch { /* fine */ }
      await api("POST", "/my/settings", { follows: yes }).catch(() => {});
    };
    n.querySelector(".go").onclick = () => answer(true);
    n.querySelector(".x").onclick = () => answer(false);
    document.body.append(n);
  }
  // came with a friend's invite (/i/<code> kept its code in this browser): it's taken with the first signed-in page. The answer is
  // shown once; a reason nobody needs (their own link, an account that was already there) stays quiet
  async function invited() {
    const c = get("echo_invite"); if (!c) return;
    const r = await api("POST", "/invite/take", { code: c });
    if (r.status === 429 || (r.status >= 500 && !r.x.quiet)) return;
    try { localStorage.removeItem("echo_invite"); } catch { /* fine */ }
    if (r.x.quiet || location.pathname === "/invite") return;
    const n = document.createElement("div");
    n.className = "fnote"; n.setAttribute("role", "status");
    n.innerHTML = r.ok ? `<span><b>${esc(r.x.by || "A friend")} invited you</b><p>${r.x.held ? "Only one friend per home counts by itself, and this one looks like it is from the same home. Is that wrong? Write to support@echoclip.link." : `Use Echo for a few days, and save a clip to Echo Cloud or share one. Then you both get ${Number(r.x.each)} GB more space.`}</p><div><a class="go" href="/invite">See how far you are</a></div></span>`
      : `<span><b>The invite didn't count</b><p>${esc(r.x.error)}</p></span>`;
    n.insertAdjacentHTML("beforeend", '<button type="button" class="x" aria-label="Close"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12 M18 6L6 18"/></svg></button>');
    n.querySelector(".x").onclick = () => n.remove();
    document.body.append(n);
  }
  const start = async () => {
    const m = await me();
    if (!m) { document.documentElement.classList.remove("signed-in"); return null; }
    menu(m);
    invited().catch(() => {});
    // English pages only (the text isn't translated; translated pages are the shop window, the profile pages are English)
    if (m.fask && m.handle && who && /^en/.test(document.documentElement.lang || "en")) listNote();
    // kept for page scripts that start after this answer came (profile.js, clip.js: echoOnAccount)
    window.echoAccount = { me: m, api };
    document.dispatchEvent(new CustomEvent("echo-account", { detail: window.echoAccount }));
    if (m.level && page) modBar(m).catch(() => {});
    return window.echoAccount;
  };
  /// { me, api } once the server said who this is, null = signed out; it throws when there was no answer. A button that
  /// needs it can ask again (profile.js Follow)
  let going = null;
  window.echoAccountAgain = async () => window.echoAccount || (going = going || start().finally(() => { going = null; }));
  window.echoAccountAgain().catch((e) => console.log(e.message));
})();
