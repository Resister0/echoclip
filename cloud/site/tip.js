// "Give a tip" on /pricing: a small box to pick an amount, then PayPal's own page. Afterwards /thanks says what was paid, and
// a tip from somebody signed in puts the Tipped Echo badge on their profile. While the server says tips aren't open (tip.js there),
// the buttons do what their address says: PayPal's plain link. site.js loads this and holds the texts for the translations.
(() => {
  const T = (s) => (window.ECHO_T && window.ECHO_T[s]) || s, links = document.querySelectorAll('a[data-look^="tip"]');
  if (!links.length || !window.HTMLDialogElement) return;
  const plain = links[0].href, AMOUNTS = [3, 5, 10, 20], lang = document.documentElement.lang || "en";
  const euro = (n) => new Intl.NumberFormat(lang === "en" ? "en-IE" : lang, { style: "currency", currency: "EUR", minimumFractionDigits: n % 1 ? 2 : 0 }).format(n);
  let token = ""; try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const ask = async (method, b) => {
    const r = await fetch("/tip", { method, headers: { "content-type": "application/json", ...(token ? { authorization: "Bearer " + token } : {}) }, body: b ? JSON.stringify(b) : undefined });
    const x = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(x.error || "PayPal isn't answering right now. Try again in a minute.");
    return x;
  };
  let box, sum = 5;
  const esc = (t) => String(t).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  function make(st) {
    box = document.createElement("dialog"); box.className = "ec-tipbox"; box.setAttribute("aria-labelledby", "tb-h");
    const badge = st.signed ? T("Your profile gets the Tipped Echo badge.")
      : esc(T("[Sign in] to get the Tipped Echo badge on your profile. You can also do that after the tip."))
        .replace(/\[(.+?)\]/, `<a href="/signin?next=${encodeURIComponent(location.pathname + "?tip")}">$1</a>`);
    // a payment through PayPal's plain link doesn't say which account it was, so that badge is given by hand
    const applePay = esc(T("[Apple Pay] works too, then [email us] for the badge.")).replace(/\[(.+?)\]/, `<a href="${esc(plain)}" rel="noopener">$1</a>`)
      .replace(/\[(.+?)\]/, '<a href="mailto:support@echoclip.link?subject=Tipped%20Echo%20badge">$1</a>');
    box.innerHTML = `<form method="dialog"><button class="x" value="close" aria-label="${esc(T("Close"))}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
      <h2 id="tb-h">${esc(T("Give Echo a tip"))}</h2><p>${esc(T("It helps keep Echo free. Your plan stays as it is."))}</p>
      <div class="tb-a" role="radiogroup" aria-label="${esc(T("Amount"))}">${AMOUNTS.map((n) => `<label><input type="radio" name="sum" value="${n}"${n === sum ? " checked" : ""}><span>${esc(euro(n))}</span></label>`).join("")}</div>
      <label class="tb-o"><span>${esc(T("Other amount"))}</span><span class="tb-i">€<input type="text" inputmode="decimal" autocomplete="off" maxlength="6" name="own"></span></label>
      <div class="tb-b"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 9h11v5a5 5 0 0 1-5 5h-1a5 5 0 0 1-5-5z M16 10.5h1.5a2.3 2.3 0 0 1 0 4.6H16 M8.5 3.5v2.5 M12.5 3.5v2.5"/></svg><span>${badge}</span></div>
      ${st.owner ? '<label class="tb-t"><input type="checkbox" name="test"> Try it with play money (only you see this)</label>' : ""}
      <button class="btn btn--primary" type="button" id="tb-go"></button><p class="tb-m" role="alert" hidden></p>
      <p class="tb-s">${esc(T("You pay on PayPal's page, with PayPal or a card."))} ${applePay}</p></form>`;
    document.body.append(box);
    const f = box.querySelector("form"), go = box.querySelector("#tb-go"), msg = box.querySelector(".tb-m");
    const amount = () => { const o = f.own.value.trim().replace(",", "."); return o ? Number(o) : Number((f.querySelector("[name=sum]:checked") || {}).value); };
    const ok = (n) => Number.isFinite(n) && n >= 2 && n <= 500;
    const show = () => {
      const n = amount(); msg.hidden = true; go.disabled = !ok(n);
      go.textContent = ok(n) ? T("Pay {sum} with PayPal").replace("{sum}", euro(n)) : T("From €2 to €500");
    };
    f.addEventListener("input", (e) => {
      if (e.target.name === "own") f.querySelectorAll("[name=sum]").forEach((r) => { r.checked = !f.own.value.trim() && Number(r.value) === sum; });
      if (e.target.name === "sum") { f.own.value = ""; sum = Number(e.target.value); }
      show();
    });
    f.addEventListener("submit", (e) => { if (!e.submitter || e.submitter.value !== "close") { e.preventDefault(); if (!go.disabled) go.click(); } });
    f.own.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); if (!go.disabled) go.click(); } });
    go.onclick = async () => {
      go.disabled = true; go.textContent = T("Opening PayPal…"); msg.hidden = true;
      try {
        if (!st.open && !st.owner) { location.href = plain; return; }
        location.href = (await ask("POST", { amount: amount(), back: location.pathname, test: !!(f.test && f.test.checked) })).url;
      }
      catch (e) { show(); msg.textContent = e.message; msg.hidden = false; }
    };
    box.addEventListener("click", (e) => { if (e.target === box) box.close(); });
    // back from PayPal with the browser's button: the page comes as it was left
    addEventListener("pageshow", show);
    show();
  }
  let busy = false;
  links.forEach((a) => a.addEventListener("click", async (e) => {
    if (e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault(); if (busy) return; busy = true;
    try {
      if (!box) {
        const st = await ask("GET");
        if (!st.open && !st.owner) { location.href = plain; return; }
        make(st);
      }
      box.showModal();
    } catch { location.href = plain; } finally { busy = false; }
  }));
  // back from signing in on the way to a tip
  if (new URLSearchParams(location.search).has("tip")) links[0].click();
})();
