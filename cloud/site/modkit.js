// What a moderator can do, used by /mod and by the bar on clip and profile pages (account.js): the small form on top of
// the page and the actions. kit({token, level}) -> {api, post, ask, ACT}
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
.mk .act{display:flex;justify-content:flex-end;gap:10px;margin-top:20px}.mk .go{background:#6a4cf5;border-color:#6a4cf5}.mk .go:hover{background:#7c5cff}.mk button.danger{background:#c93a32;border-color:#c93a32;color:#fff}.mk button.danger:hover{background:#d94a41}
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
  const WHY = ["Somebody else's clip", "Hate or harassment", "Sexual content", "Violence or gore", "Spam or scam", "Private information"];
  const why = (on = true) => ({ k: "why", label: on ? "Why (the person reads it)" : "Why (only moderators read it)", ph: "Short and plain", quick: on ? WHY : null });
  const mail = { k: "mail", type: "check", label: "Tell them by mail", on: true };

  // ----- what can be done -----
  const ACT = {
    hide: (id, done) => ask("Hide this link", "It stops working. You can bring it back. The clip stays with its owner.", [why(), mail], "Hide link", true, (v) => then(done)(post("/mod/hide", { id, ...v }))),
    restore: (id, done) => ask("Bring this link back", "", [why(false)], "Bring back", false, (v) => then(done)(post("/mod/restore", { id, ...v }))),
    rmshare: (id, done) => ask("Remove this link for good", "Can't be undone. Hiding is usually enough.", [], "Remove link", true, () => then(done)(post("/mod/takedown", { id }))),
    hidec: (id, done) => ask("Hide this comment", "Nobody but its writer sees it. You can bring it back.", [why(), mail], "Hide comment", true, (v) => then(done)(post("/mod/hidec", { id, ...v }))),
    showc: (id, done) => ask("Bring this comment back", "", [why(false)], "Bring back", false, (v) => then(done)(post("/mod/showc", { id, ...v }))),
    unlist: (id, done) => ask("Take off the Community page", "Its owner can't put it back. The link keeps working for the people who have it.", [why(), mail], "Take it off", true, (v) => then(done)(post("/mod/unlist", { id, ...v }))),
    clean: (who, done, on) => ask(`Clear parts of @${who}`, "", [["picture", "Picture"], ["name", "Name (becomes the @name)"], ["bio", "Text"], ["color", "Colours"], ["pins", "Clips on the page"], ["look", "Background, banner, moving picture and boxes"]]
      .map(([k, label]) => ({ k, label, type: "check", on: on === k })).concat([why(), mail]), "Clear", true,
      (v) => then(done)(post("/mod/clean", { who, parts: ["picture", "name", "bio", "color", "pins", "look"].filter((k) => v[k]), why: v.why, mail: v.mail }))),
    suspend: (who, done, name) => ask(`Suspend ${name}`, "They can't share clips or change their profile. Recording, their clips and their Echo Cloud space keep working.", [
      { k: "days", label: "For", type: "select", options: [["1", "1 day"], ["3", "3 days"], ["7", "7 days"], ["14", "14 days"], ["30", "30 days"]].concat(me.level === "admin" ? [["-1", "For good"]] : []) },
      why(), { k: "hide", type: "check", label: "Hide all their links and their profile until then" }, mail], "Suspend", true, (v) => then(done)(post("/mod/suspend", { who, ...v }))),
    lift: (who, done, name) => ask(`Lift the suspension of ${name}`, "Links hidden with it work again.", [why(false)], "Lift it", false, (v) => then(done)(post("/mod/suspend", { who, days: 0, why: v.why }))),
    warn: (who, done, name) => ask(`Write to ${name}`, "A mail from Echo's moderators. You don't see the address; answers go to Echo's support.", [{ k: "why", label: "Message", ph: "What it's about" }], "Send", false, (v) => then(done)(post("/mod/warn", { who, ...v }))),
    rename: (who, done) => ask(`Change @${who}`, "", [{ k: "to", label: "New @name", ph: "empty = a random one (user_123456)", max: 21 }, { k: "block_old", type: "check", label: `Nobody can take @${who} again`, on: true }], "Change @name", false, (v) => then(() => done(v.to))(post("/mod/profile-handle", { who, ...v }))),
    nick: (who, done, now) => ask(`Change @${who}'s name`, "The name shown big on their profile, their clips and comments. Empty = their @name.", [{ k: "name", label: "Name", ph: now || who, max: 32 }, { k: "why", label: "Why (optional, goes in the mail)", ph: "Short and plain" }, { k: "mail", type: "check", label: "Mail them" }], "Change name", false, (v) => then(done)(post("/mod/name", { who, ...v }))),
    rmprof: (who, done) => ask(`Remove @${who}'s profile`, "Page, picture, pins and follows are gone. Their clips and links stay.", [{ k: "block", type: "check", label: `Nobody can take @${who} again`, on: true }], "Remove profile", true, (v) => then(done)(post("/mod/profile-takedown", { handle: who, ...v }))),
    // the badges this moderator may give (the admin: all of them), ticked = they have it; only the changed ones are sent
    badges: async (who, done) => {
      const r = await api("GET", "/mod/person?who=" + encodeURIComponent(who));
      if (!r.ok) return ask("Badges", r.x.error || "Couldn't load them", [], "OK", false, () => "");
      const has = new Set(r.x.given || []), list = r.x.givable || [];
      ask(`Badges of ${who}`, "Shown on their profile, in Echo and on their name card.", list.map(([k, label]) => ({ k, label, type: "check", on: has.has(k) })), "Save", false, async (v) => {
        for (const [k] of list) if (v[k] !== has.has(k)) { const no = await post("/mod/badge", { who, badge: k, on: v[k] }); if (no) return no; }
        done();
        return "";
      });
    },
    // admin only: moderator, helper (reports and small fixes) or neither
    role: async (who, done) => {
      const r = await api("GET", "/mod/person?who=" + encodeURIComponent(who)), now = (r.ok && r.x.role) || "";
      const opts = [["", "No role"], ["helper", "Helper: reports, hiding, notes"], ["mod", "Moderator: also suspends, renames, removes"], ["admin", "Admin: also echoclip.link/admin"]];
      ask(`Role of ${who}`, "They see the moderation bar and /mod while they have one.", [{ k: "role", label: "Role", type: "select", options: [opts.find((o) => o[0] === now), ...opts.filter((o) => o[0] !== now)] }], "Save", false,
        (v) => then(done)(post("/mod/role", { who, role: v.role })));
    },
  };
  return { api, post, then, ask, ACT };
}
