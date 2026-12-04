// Tells Bing (and the other IndexNow search engines) which pages changed, so they read them again within days instead
// of whenever they get round to the sitemap (3 Dec 2026). Once a night the cron reads every page in sitemap.xml from the
// site's own files (no visit is counted), compares it with last night's fingerprint and sends only the changed ones.
// The first night sends all of them. Nothing about visitors goes out: only the page addresses.

/// the IndexNow key; the same text is served as /<key>.txt so they can see the site is mine
export const INDEXNOW_KEY = "6251b8b72d21c3acf1b4e6d717c53fc0";
const HOST = "echoclip.link";
const API = "https://api.indexnow.org/indexnow";

/// the page addresses in a sitemap, only this site's own
export function sitemapUrls(xml) {
  const out = [];
  for (const m of String(xml || "").matchAll(/<loc>\s*([^<\s]+)\s*<\/loc>/g)) {
    try { if (new URL(m[1]).hostname === HOST) out.push(m[1]); } catch { /* not an address */ }
  }
  return [...new Set(out)];
}

/// the addresses whose fingerprint is new or different from the one kept
export function changedUrls(kept, now) {
  return Object.keys(now).filter((u) => kept[u] !== now[u]);
}

/// what IndexNow expects in the POST
export function pingBody(urls) {
  return { host: HOST, key: INDEXNOW_KEY, keyLocation: `https://${HOST}/${INDEXNOW_KEY}.txt`, urlList: urls };
}

async function fingerprint(buf) {
  const d = await crypto.subtle.digest("SHA-256", buf);
  return [...new Uint8Array(d)].slice(0, 12).map((b) => b.toString(16).padStart(2, "0")).join("");
}

/// the nightly run. send = fetch (a stand-in in the tests). Returns the addresses it sent.
export async function indexNow(env, send = fetch) {
  const asset = (u) => env.ASSETS.fetch(new Request(u));
  const map = await asset(`https://${HOST}/sitemap.xml`);
  if (!map.ok) return [];
  const urls = sitemapUrls(await map.text());
  const now = {};
  for (const u of urls) {
    const r = await asset(u);
    if (r.ok) now[u] = await fingerprint(await r.arrayBuffer());
  }
  await env.DB.prepare("CREATE TABLE IF NOT EXISTS indexnow (url TEXT PRIMARY KEY, hash TEXT NOT NULL, sent INTEGER NOT NULL)").run();
  const kept = {};
  for (const row of (await env.DB.prepare("SELECT url, hash FROM indexnow").all()).results || []) kept[row.url] = row.hash;
  const changed = changedUrls(kept, now);
  if (!changed.length) return [];
  // IndexNow takes up to 10,000 addresses at once; the site has about 140
  const r = await send(API, { method: "POST", headers: { "content-type": "application/json; charset=utf-8" }, body: JSON.stringify(pingBody(changed.slice(0, 10000))) });
  // 200 = taken, 202 = taken, key still being checked. Anything else: keep the old fingerprints and try again tomorrow.
  if (r.status !== 200 && r.status !== 202) { console.log("indexnow", r.status); return []; }
  const t = Math.floor(Date.now() / 1000);
  const put = env.DB.prepare("INSERT INTO indexnow (url, hash, sent) VALUES (?1, ?2, ?3) ON CONFLICT(url) DO UPDATE SET hash = ?2, sent = ?3");
  await env.DB.batch(changed.map((u) => put.bind(u, now[u], t)));
  return changed;
}
