// echoclip.link/auth/discord?app=... (Echo) or ?next=... (the website): the start of "Continue with Discord". This tab
// keeps a random value in its own storage and the server keeps only its hash; the way back (discord-back.js) has to
// send the value, so a Discord page started by someone else can't finish here (15 Dec 2026, discordauth.js).
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_dauth";
  const s = new URLSearchParams(location.search);
  const fail = (text) => {
    $("db-h").textContent = "That didn't work";
    $("db-p").textContent = text;
  };
  const b = new Uint8Array(16);
  crypto.getRandomValues(b);
  const bind = [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
  try { sessionStorage.setItem(KEY, bind); }
  catch { return fail("This browser keeps nothing for this tab (storage switched off). Sign in with your email instead."); }
  fetch("/auth/discord/start", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ app: s.get("app") || "", next: s.get("next") || "", bind }) })
    .then(async (r) => {
      const x = await r.json().catch(() => ({}));
      if (r.ok && /^https:\/\/discord\.com\//.test(x.url || "")) return location.replace(x.url);
      fail(x.error || "Try again in a moment.");
    })
    .catch(() => fail("Couldn't reach echoclip.link. Try again in a moment."));
})();
