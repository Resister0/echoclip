// echoclip.link/discord/back#access_token=...&state=...: Discord's page sends the person here after "Continue with
// Discord". The token goes out of the address bar first, then once to the server (discordauth.js), which says what's next.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  const q = new URLSearchParams(location.hash.slice(1)), s = new URLSearchParams(location.search);
  const state = q.get("state") || s.get("state") || "", token = q.get("access_token") || "";
  history.replaceState(null, "", location.pathname);
  const show = (title, text, acts) => {
    $("db-h").textContent = title;
    $("db-p").textContent = text;
    const box = $("db-acts");
    box.textContent = "";
    (acts || []).forEach(([label, href], i) => {
      if (!/^\/(?![\/\\])/.test(href)) return;
      const a = document.createElement("a");
      a.className = i ? "btn s" : "btn p";
      a.href = href;
      a.textContent = label;
      box.append(a);
    });
    box.hidden = !box.children.length;
  };
  if (!state) return show("That didn't work", "Start again from the sign-in page.", [["Sign in", "/signin"]]);
  fetch("/auth/discord/done", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ state, token }) })
    .then(async (r) => {
      const x = await r.json().catch(() => ({}));
      if (x.token) {
        try { localStorage.setItem(KEY, x.token); sessionStorage.removeItem("echo_site_me"); }
        catch { return show("That didn't work", "This browser keeps no sign-ins (private window, or storage switched off).", [["Sign in with your email", "/signin"]]); }
        return location.replace(/^\/(?![\/\\])/.test(x.next || "") ? x.next : "/");
      }
      if (x.go && /^\/(?![\/\\])/.test(x.go)) return location.replace(x.go);
      show(x.title || "That didn't work", x.text || x.error || "Try again in a moment.", x.acts);
    })
    .catch(() => show("That didn't work", "Couldn't reach echoclip.link. Try again in a moment.", [["Sign in", "/signin"]]));
})();
