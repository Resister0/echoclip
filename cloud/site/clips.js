// echoclip.link/clips: the clips of the people somebody follows (only their own session knows who that is).
(() => {
  const box = document.getElementById("follow");
  if (!box) return;
  const say = (html) => { box.innerHTML = `<div class="cl-empty">${html}</div>`; };
  let token = "";
  try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  if (!token) return say('<p>Sign in to see the clips of the people you follow.</p><p><a class="cl-btn" href="/signin?next=/clips?sort=following">Sign in</a></p>');
  fetch("/my/feed", { headers: { authorization: "Bearer " + token } }).then(async (r) => {
    if (r.status === 401) return say('<p>Sign in to see the clips of the people you follow.</p><p><a class="cl-btn" href="/signin?next=/clips?sort=following">Sign in</a></p>');
    const x = await r.json();
    if (!x.html) return say("<p>Nothing here yet. Follow somebody on their profile page and their public clips show up here.</p>");
    box.innerHTML = `<div class="cl-grid">${x.html}</div>`;
  }).catch(() => say("<p>Couldn't reach echoclip.link. Try again in a moment.</p>"));
})();
