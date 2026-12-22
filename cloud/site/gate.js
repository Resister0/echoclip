// The page in front of a private link: its owner and moderators don't need the password. Nothing is asked while nobody
// is signed in.
(() => {
  let token = "";
  try { token = localStorage.getItem("echo_site_token") || ""; } catch { /* private window */ }
  const box = document.querySelector("[data-id]");
  if (!token || !box) return;
  fetch(`/s/${box.dataset.id}/open`, { method: "POST", headers: { "content-type": "application/json", authorization: "Bearer " + token }, body: "{}" })
    .then((r) => { if (r.ok) location.replace(location.pathname); }).catch(() => {});
})();
