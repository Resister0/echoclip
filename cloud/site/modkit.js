// What a moderator can do, used by /mod and by the bar on clip and profile pages (account.js): the small form on top of
// the page and the actions. kit({token, level}) -> {api, post, ask, ACT}
import { FORMS, PARTS } from "/modforms.js";
export const esc = (t) => String(t ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
const $ = (s, r = document) => r.querySelector(s);
const CSS = `
dialog.mk{margin:auto;width:min(480px,calc(100vw - 32px));max-height:calc(100dvh - 32px);padding:24px;border-radius:20px;border:1px solid #ffffff1f;background:#151515;color:#efefef;color-scheme:dark;font:16px/1.5 "Host Grotesk",system-ui,sans-serif}
dialog.mk::backdrop{background:#000b}
.mk *{box-sizing:border-box}.mk h3{margin:0 0 6px;font-size:20px;font-weight:500;letter-spacing:-.02em;line-height:1.2}.mk .sub{margin:0;color:#c4c4c4;font-size:15px}
.mk label.fl{display:grid;gap:6px;margin-top:16px;font-size:14px;color:#c4c4c4}.mk :is(input:not([type=checkbox]),select){width:100%;min-height:44px;padding:0 14px;border-radius:10px;border:1px solid #ffffff2b;background:#0a0a0a;color:#efefef;font:inherit;font-size:16px}
.mk .ck{display:flex;gap:10px;align-items:center;min-height:36px;margin-top:10px;font-size:15px;cursor:pointer}.mk .ck input{width:18px;height:18px;margin:0;accent-color:#7c5cff}
.mk .qk{display:flex;flex-wrap:wrap;gap:6px;margin-top:8px}.mk button{transition:background-color .15s ease,color .15s ease,border-color .15s ease;min-height:44px;padding:0 18px;border-radius:999px;border:1px solid #ffffff2b;background:none;color:#efefef;font:inherit;font-weight:500;cursor:pointer}.mk button:hover{background:#ffffff12}
.mk .qk button{min-height:32px;padding:0 12px;font-size:12.5px;font-weight:400;color:#c4c4c4}
.mk .act{display:flex;justify-content:flex-end;gap:10px;margin-top:20px}.mk .go{background:#4c57f6;border-color:#4c57f6}.mk .go:hover{background:#5c66f7}.mk button.danger{background:#c93a32;border-color:#c93a32;color:#fff}.mk button.danger:hover{background:#d94a41}
.mk .err{min-height:1.4em;margin-top:12px;color:#ff8b84;font-size:14px}.mk :focus-visible{outline:2px solid #a996ff;outline-offset:2px}`;
export function kit(me) {
  if (!$("#mk-css")) { const st = document.createElement("style"); st.id = "mk-css"; st.textContent = CSS; document.head.append(st); }
  async function api(method, path, b) {
    const h = { "content-type": "application/json" }; if (me.token) h.authorization = "Bearer " + me.token;
    const r = await fetch(path, { method, headers: h, body: b ? JSON.stringify(b) : undefined });
    const x = await r.json().catch(() => ({}));
    return { ok: r.ok, status: r.status, x };
  }
  // ----- a small form on top of the page: what to do, why, and whether the person gets a mail -----
  /// fields: [{k, label, type: "why" | "check" | "select" | "text", options, on, ph}]; go(values) -> error text or ""
  function ask(title, text, fields, button, danger, go) {
    const d = document.createElement("dialog"); d.className = "mk";
    d.innerHTML = `<form method="dialog"><h3>${esc(title)}</h3>${text ? `<p class="sub">${esc(text)}</p>` : ""}${fields.map((f) =>
      f.type === "check" ? `<label class="ck"><input type="checkbox" name="${f.k}"${f.on ? " checked" : ""}> ${esc(f.label)}</label>`
      : f.type === "select" ? `<label class="fl">${esc(f.label)}<select name="${f.k}">${f.options.map(([v, t]) => `<option value="${esc(v)}">${esc(t)}</option>`).join("")}</select></label>`
      : `<label class="fl">${esc(f.label)}<input name="${f.k}" maxlength="${f.max || 200}" placeholder="${esc(f.ph || "")}" value="${esc(f.value || "")}" autocomplete="off"></label>`
        + (f.quick ? `<div class="qk">${f.quick.map((q) => `<button type="button" data-q="${f.k}">${esc(q)}</button>`).join("")}</div>` : "")).join("")}
      <div class="err"></div><div class="act"><button type="button" class="no">Cancel</button><button type="submit" class="${danger ? "danger" : "go"}">${esc(button)}</button></div></form>`;
    document.body.append(d);
    d.querySelectorAll("[data-q]").forEach((b) => b.onclick = () => { d.querySelector(`[name=${b.dataset.q}]`).value = b.textContent; });
    $(".no", d).onclick = () => d.close();
    d.onclose = () => setTimeout(() => d.remove(), 220);
    $("form", d).onsubmit = async (e) => {
      e.preventDefault();
      const v = {};
      fields.forEach((f) => { const x = d.querySelector(`[name=${f.k}]`); v[f.k] = f.type === "check" ? x.checked : x.value.trim(); });
      const err = $(".err", d); err.textContent = "…";
      let no; try { no = await go(v); } catch { no = "Couldn't reach echoclip.link"; }
      if (no) err.textContent = no; else d.close();
    };
    d.showModal();
    (d.querySelector("input[name]:not([type=checkbox]), select") || $(".no", d)).focus();
  }
  const post = async (path, b) => { const r = await api("POST", path, b); return r.ok ? "" : r.x.error || "Error " + r.status; };
  const then = (f) => async (p) => { const no = await p; if (!no) f(); return no; };
  // the words and fields are in modforms.js, which Echo gets from the server too
  const show = (f, go) => ask(f.title, f.text, f.fields, f.button, f.danger, go);

  // ----- what can be done -----
  const ACT = {
    hide: (id, done) => show(FORMS.hide(), (v) => then(done)(post("/mod/hide", { id, ...v }))),
    restore: (id, done) => show(FORMS.restore(), (v) => then(done)(post("/mod/restore", { id, ...v }))),
    quiet: (id, done) => show(FORMS.quiet(), (v) => then(done)(post("/mod/quiet", { id, ...v }))),
    loud: (id, done) => show(FORMS.loud(), (v) => then(done)(post("/mod/loud", { id, ...v }))),
    rmshare: (id, done) => show(FORMS.rmshare(), () => then(done)(post("/mod/takedown", { id }))),
    hidea: (id, done) => show(FORMS.hidea(), (v) => then(done)(post("/mod/hidea", { id, ...v }))),
    showa: (id, done) => show(FORMS.showa(), (v) => then(done)(post("/mod/showa", { id, ...v }))),
    hidec: (id, done) => show(FORMS.hidec(), (v) => then(done)(post("/mod/hidec", { id, ...v }))),
    showc: (id, done) => show(FORMS.showc(), (v) => then(done)(post("/mod/showc", { id, ...v }))),
    unlist: (id, done) => show(FORMS.unlist(), (v) => then(done)(post("/mod/unlist", { id, ...v }))),
    clean: (who, done, on) => show(FORMS.clean(who, on), (v) => then(done)(post("/mod/clean", { who, parts: PARTS.map((x) => x[0]).filter((k) => v[k]), why: v.why, mail: v.mail }))),
    suspend: (who, done, name) => show(FORMS.suspend(name, me.level === "admin"), (v) => then(done)(post("/mod/suspend", { who, ...v }))),
    lift: (who, done, name) => show(FORMS.lift(name), (v) => then(done)(post("/mod/suspend", { who, days: 0, why: v.why }))),
    warn: (who, done, name) => show(FORMS.warn(name), (v) => then(done)(post("/mod/warn", { who, ...v }))),
    rename: (who, done) => show(FORMS.rename(who), (v) => then(() => done(v.to))(post("/mod/profile-handle", { who, ...v }))),
    nick: (who, done, now) => show(FORMS.nick(who, now), (v) => then(done)(post("/mod/name", { who, ...v }))),
    rmprof: (who, done) => show(FORMS.rmprof(who), (v) => then(done)(post("/mod/profile-takedown", { handle: who, ...v }))),
    // the badges this moderator may give (the admin: all of them), ticked = they have it; only the changed ones are sent
    badges: async (who, done) => {
      const r = await api("GET", "/mod/person?who=" + encodeURIComponent(who));
      if (!r.ok) return ask("Badges", r.x.error || "Couldn't load them", [], "OK", false, () => "");
      const given = r.x.given || [], list = r.x.givable || [];
      show(FORMS.badges(who, given, list), async (v) => {
        for (const [k] of list) if (v[k] !== given.includes(k)) { const no = await post("/mod/badge", { who, badge: k, on: v[k] }); if (no) return no; }
        done();
        return "";
      });
    },
    // admin only: moderator, helper (reports and small fixes) or neither
    role: async (who, done) => {
      const r = await api("GET", "/mod/person?who=" + encodeURIComponent(who));
      show(FORMS.role(who, (r.ok && r.x.role) || ""), (v) => then(done)(post("/mod/role", { who, role: v.role })));
    },
  };
  // the moderation part of a page's "more" menu: the server's list (src/modmenu.js), the one Echo draws too. again() = after
  // something was done, gone() = after the page's own thing is hidden, no(text) = it didn't work
  async function rows(kind, target, { again, gone = again, no }) {
    const r = await api("GET", `/mod/menu?kind=${kind}&target=${encodeURIComponent(target)}`);
    if (!r.ok) return null;
    const x = r.x, run = async (act, v) => { const y = await api("POST", "/mod/do", { kind, target, act, v }); if (!y.ok) return y.x.error || "Error " + y.status; (y.x.gone ? gone : again)(); return ""; };
    const note = `${x.suspended ? '<b class="bad">Suspended.</b> ' : ""}${x.open ? `<b>${x.open} open report${x.open === 1 ? "" : "s"}:</b> ${esc(x.reasons.join(", "))}` : "No open reports."}`;
    return { open: x.open, title: x.title, note, items: x.items.map((i) => ({ label: i.label, icon: i.icon, danger: !!i.danger,
      ...(i.href ? { href: i.href } : { act: i.form ? () => show(i.form, (v) => run(i.id, v)) : async () => { const e = await run(i.id, {}); if (e) no(e); } }) })) };
  }
  return { api, post, then, ask, show, rows, ACT };
}
