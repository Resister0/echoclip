// echoclip.link/i/<code>: keeps the code in this browser until somebody signs in here (account.js takes it then). Signed in
// already? Then it's taken right away and the page says how it went.
(() => {
  const box = document.querySelector("[data-code]"), said = document.getElementById("said"); if (!box) return;
  // this page has no site.js, so it sends its own visit: that an invite link was opened, not which one
  try { if (!/^(localhost|127\.)/.test(location.hostname)) navigator.sendBeacon("/hit", new Blob([JSON.stringify({ t: "view", p: "/i/link", r: document.referrer })], { type: "text/plain" })); } catch { /* never mind */ }
  const code = box.dataset.code; let token = "";
  try { localStorage.setItem("echo_invite", code); token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window: the code on the page still works */ }
  if (!token) return;
  fetch("/invite/take", { method: "POST", headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: JSON.stringify({ code }) }).then(async (r) => {
    const x = await r.json().catch(() => ({}));
    if (r.status === 401 || r.status === 429 || (r.status >= 500 && !x.quiet)) return;
    try { localStorage.removeItem("echo_invite"); } catch { /* fine */ }
    said.textContent = r.ok ? (x.held ? "The invite is added but we can't count friends from the same home automatically. Write to support@echoclip.link if this one should count." : "The invite is added to your account.") : x.error || "";
  }).catch(() => { /* taken with the next signed-in page */ });
})();
