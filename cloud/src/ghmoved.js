// A GitHub repo that moved to another owner answers every old address with 301 and the new one. The release lookups ask
// with redirect "manual" (an asset's 302 is the answer there), so a moved repo looked like an error, and the check
// "is this file in the release?" took any 3xx for a yes. Here a move is followed and only a 302 means "there".

const MOVED = new Set([301, 307, 308]);

/// fetch with redirect "manual" that still follows a moved repo, at most twice and only from GitHub to the same GitHub
/// host: the token in `opts` never goes anywhere else.
export async function fetchMoved(url, opts = {}, fetcher = fetch) {
  let at = url;
  for (let i = 0; ; i++) {
    const r = await fetcher(at, { ...opts, redirect: "manual" });
    const to = MOVED.has(r.status) && i < 2 ? r.headers.get("location") : null;
    if (!to) return r;
    const next = new URL(to, at), from = new URL(at);
    if (next.protocol !== "https:" || next.host !== from.host || !/^(api\.)?github\.com$/.test(next.host)) return r;
    at = next.href;
  }
}

/// Is this file in the release? GitHub sends a file that exists on to its storage with 302, a missing one gets 404.
export async function fileThere(url, headers = {}, fetcher = fetch) {
  try {
    return (await fetchMoved(url, { method: "HEAD", headers }, fetcher)).status === 302;
  } catch { return false; }
}
