// echoclip.link/auth/hand#c=...: Echo opened this page with a one-time code; it becomes this browser's sign-in.
(() => {
  const $ = (id) => document.getElementById(id), KEY = "echo_site_token";
  const q = new URLSearchParams(location.hash.slice(1));
  const code = q.get("c") || "", want = new URLSearchParams(location.search).get("next") || "";
  const next = /^\/(?![\/\\])[\w\-./?=%&@]*$/.test(want) && !/^\/(signin|auth\/)/.test(want) ? want : "/customize";
  // the code goes out of the address bar (and the history) before anything else
  history.replaceState(null, "", location.pathname);
  const no = (t) => { $("hd-h").textContent = "That didn't work"; $("hd-p").textContent = t; $("hd-acts").hidden = false; };
  if (!code) return no("This link has no code. Open it from Echo again.");
  fetch("/auth/hand/use", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ c: code }) })
    .then(async (r) => {
      const x = await r.json().catch(() => ({}));
      if (!r.ok || !x.token) return no(x.error || "Try again in a moment.");
      try { localStorage.setItem(KEY, x.token); sessionStorage.removeItem("echo_site_me"); }
      catch { return no("This browser keeps no sign-ins (private window, or storage switched off)."); }
      location.replace(next);
    })
    .catch(() => no("Couldn't reach echoclip.link. Try again in a moment."));
})();
