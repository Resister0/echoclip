// The sign-in box: signing in without leaving the page (the plan buttons of /pricing, buyplan.js). Discord leaves and comes back to `next`;
// the code by email stays here, so the page goes straight on with what was clicked. The whole page for it is /signin (signin.js).
// site.js holds the texts for the translations.

/// What was typed or pasted as a code: its digits, six at most
export const digits = (v) => String(v).replace(/\D/g, "").slice(0, 6);

let discord = null;
/// "Continue with Discord" only once the server has it set up. Asked once, before the box is needed, so nothing jumps in it
export const discordReady = () => (discord ||= fetch("/auth/discord/ready").then((r) => r.json()).then((x) => !!x.ready).catch(() => false));

const DISCORD = "M20.317 4.37a19.79 19.79 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.865-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.74 19.74 0 0 0 3.677 4.37a.07.07 0 0 0-.032.028C.533 9.046-.32 13.58.099 18.058a.082.082 0 0 0 .031.056 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.076.076 0 0 0-.041-.106 13.1 13.1 0 0 1-1.872-.892.077.077 0 0 1-.008-.128c.126-.094.252-.192.372-.291a.074.074 0 0 1 .078-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.01c.12.098.246.198.373.292a.077.077 0 0 1-.006.127 12.3 12.3 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.028 19.84 19.84 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.03zM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418z";

/// T = translate, size = the plan they clicked ("250 GB"), next = this page with that plan in its address (for Discord).
/// done(token) goes on with it: the box stays, busy, until that has opened something of its own.
export async function signBox({ T, size, next, done }) {
  const esc = (t) => String(t).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  const t = (s) => esc(T(s)), dc = await discordReady();
  const box = document.createElement("dialog"); box.className = "ec-tipbox ec-signbox"; box.setAttribute("aria-labelledby", "sb-h");
  box.innerHTML = `<div class="sb"><button class="x" type="button" aria-label="${t("Close")}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
    <h2 id="sb-h"></h2><p class="sb-l"></p>
    ${dc ? `<a class="btn si__dc" href="/auth/discord?next=${encodeURIComponent(next)}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="${DISCORD}"/></svg>${t("Continue with Discord")}</a><p class="sb-or"><span>${t("or")}</span></p>` : ""}
    <form class="si__form sb-m"><input type="email" aria-label="${t("Email")}" placeholder="you@example.com" autocomplete="email" maxlength="200" required><button class="btn ${dc ? "sb-2" : "btn--primary"}" type="submit">${t("Send me a code")}</button></form>
    <form class="si__form sb-c" hidden><div class="si__code"><input aria-label="${t("The code from the email")}" inputmode="numeric" autocomplete="one-time-code" maxlength="20" required>${"<span></span>".repeat(6)}</div><button class="btn btn--primary" type="submit">${t("Sign in")}</button></form>
    <p class="tb-m" role="alert" hidden></p>
    <p class="tb-s sb-n">${t("New here? This also makes your Echo account. The [terms] and the [privacy policy] apply.").replace(/\[(.+?)\]/, '<a href="/terms" target="_blank">$1</a>').replace(/\[(.+?)\]/, '<a href="/privacy" target="_blank">$1</a>')}</p>
    <p class="tb-s sb-a" hidden><button type="button" class="sb-r">${t("Send a new code")}</button><button type="button" class="sb-b">${t("Use another email")}</button></p></div>`;
  document.body.append(box);
  const $ = (s) => box.querySelector(s), mail = $(".sb-m"), code = $(".sb-c"), em = $(".sb-m input"), cd = $(".sb-c input"), cells = [...box.querySelectorAll(".si__code span")], err = $(".tb-m");
  let email = "";
  const say = (s) => { err.textContent = s ? T(s) : ""; err.hidden = !s; };
  const lock = (on) => box.querySelectorAll("form button, form input, .sb-a button").forEach((e) => { e.disabled = on; });
  const draw = () => {
    if (cd.value !== digits(cd.value)) cd.value = digits(cd.value);
    cd.setSelectionRange(cd.value.length, cd.value.length);   // typing always goes on at the end
    cells.forEach((c, i) => { c.textContent = cd.value[i] || ""; c.classList.toggle("on", document.activeElement === cd && i === Math.min(cd.value.length, 5)); });
  };
  const step = (second) => {
    mail.hidden = $(".sb-n").hidden = second; code.hidden = $(".sb-a").hidden = !second; say("");
    if (dc) $(".si__dc").hidden = $(".sb-or").hidden = second;
    $("h2").textContent = T(second ? "Type the code" : "Sign in to get {size}").replace("{size}", size);
    $(".sb-l").textContent = T(second ? "Six numbers, on their way to {email}. Good for 10 minutes." : "Your plan goes on your Echo account.").replace("{email}", email);
    cd.value = ""; (second ? cd : em).focus(); draw();
  };
  const post = async (path, b) => {
    say(""); lock(true);
    try {
      const r = await fetch(path, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(b) }), x = await r.json().catch(() => ({}));
      if (r.ok) return x;
      say(x.error || "That didn't work. Try again in a moment.");
    } catch { say("Couldn't reach echoclip.link. Try again in a moment."); } finally { lock(false); }
    return null;
  };
  mail.onsubmit = async (e) => { e.preventDefault(); email = em.value.trim(); if (await post("/auth/start", { email })) step(true); };
  code.onsubmit = async (e) => {
    e.preventDefault();
    if (cd.value.length !== 6 || cd.disabled) return;
    const x = await post("/auth/verify", { email, code: cd.value, site: true });
    if (!x || !x.token) { cd.value = ""; cd.focus(); draw(); return; }
    // a browser that keeps nothing (a private window) is signed in for this page only, that's enough to pay
    try { localStorage.setItem("echo_site_token", x.token); sessionStorage.removeItem("echo_site_me"); } catch { /* as above */ }
    // the button in the header is drawn once, when the page opens: again, now with the account in it
    const ac = document.querySelector(".ac"); if (ac) ac.remove();
    const s = document.createElement("script"); s.src = "/account.js"; document.head.append(s);
    lock(true);
    await done(x.token);
    box.close();
  };
  cd.oninput = () => { draw(); if (cd.value.length === 6) code.requestSubmit(); };
  cd.onfocus = cd.onblur = cd.onclick = cd.onkeyup = draw;
  $(".sb-r").onclick = async () => {
    const b = $(".sb-r"), ok = !!(await post("/auth/start", { email }));
    b.textContent = T(ok ? "Sent again" : "Send a new code"); b.disabled = true;
    setTimeout(() => { b.disabled = false; b.textContent = T("Send a new code"); }, ok ? 30000 : 3000);
    cd.focus();
  };
  $(".sb-b").onclick = () => step(false);
  $(".x").onclick = () => box.close();
  box.addEventListener("click", (e) => { if (e.target === box) box.close(); });
  box.addEventListener("close", () => box.remove());
  // back from the payment page with the browser's button
  addEventListener("pageshow", (e) => { if (e.persisted && box.isConnected) box.close(); });
  box.showModal(); step(false);
}
