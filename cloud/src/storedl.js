// The Microsoft Store's installer link (9 Dec 2026). Partner Center refuses a package link that redirects ("Provide a
// download URL without redirection" - GitHub's release links always redirect) and wants one address per version whose
// file never changes. GET / HEAD /store/<version>/Echo-Setup.exe fetches that version's installer from the public
// repo's fixed release v<version> and passes the bytes through itself: no redirect, the same file for ever.
// Only Echo-Setup.exe of a plain stable version (2.0.50, not 2.0.50-beta.1). Range requests pass through, so a
// download that broke off can go on.

export const STORE_PATH = /^\/store\/(\d{1,3}\.\d{1,3}\.\d{1,4})\/Echo-Setup\.exe$/;

/// where that version's installer lives on GitHub (the release "v<version>" never changes after it's made)
export const storeSource = (repo, version) => `https://github.com/${repo}/releases/download/v${version}/Echo-Setup.exe`;

/// the installer of `version` for `req`; `fetcher` is fetch (a stand-in in the tests)
export async function storeInstaller(req, version, { repo, fetcher = fetch }) {
  if (req.method !== "GET" && req.method !== "HEAD") return new Response("Method not allowed", { status: 405, headers: { allow: "GET, HEAD" } });
  const head = { "user-agent": "echo-cloud" };
  const range = req.headers.get("range");
  if (range && /^bytes=\d*-\d*$/.test(range)) head.range = range;
  // always GET upstream, also for HEAD: GitHub's file host is signed for GET, a HEAD there may be refused
  let r = null;
  try { r = await fetcher(storeSource(repo, version), { method: "GET", headers: head, redirect: "follow" }); } catch (e) { console.log("store installer fetch error", e && e.message); }
  if (!r || (r.status !== 200 && r.status !== 206)) {
    r?.body?.cancel?.();
    const gone = r && r.status === 404;
    return new Response(gone ? "There is no Echo installer for this version." : "Try again in a few minutes.", { status: gone ? 404 : 502, headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store" } });
  }
  const out = new Headers({ "content-type": "application/octet-stream", "content-disposition": 'attachment; filename="Echo-Setup.exe"',
    "cache-control": "public, max-age=86400", "accept-ranges": "bytes" });
  for (const k of ["content-length", "content-range", "etag", "last-modified"]) { const v = r.headers.get(k); if (v) out.set(k, v); }
  if (req.method === "HEAD") { r.body?.cancel?.(); return new Response(null, { status: r.status, headers: out }); }
  return new Response(r.body, { status: r.status, headers: out });
}
