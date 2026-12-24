// Who watches the watchman: sonela.app looks at echoclip.link every 5 minutes, and once a night this looks back at it.
// Without it a dead sonela.app (Lasso's and Aimdot's downloads, the admin page, the uptime alarm itself) would be silent.
// What it can't see: both gone at once, they live in one Cloudflare account.
const HOME = "https://sonela.app/", ALIVE = "https://sonela.app/alive", LATE = 3600;

/// "" = fine, else what is wrong. An answer that isn't there gets a second try, one lost packet is no news
export async function hubProblem(get = fetch, wait = (ms) => new Promise((r) => setTimeout(r, ms))) {
  const ask = async (url) => { try { return await get(url, { headers: { "user-agent": "node-echo-night" }, redirect: "manual", signal: AbortSignal.timeout(10000) }); } catch { return null; } };
  const twice = async (url) => { const r = await ask(url); if (r && r.status < 500) return r; await wait(20000); return await ask(url); };
  const home = await twice(HOME);
  if (!home || home.status !== 200) return `sonela.app doesn't answer (${home ? `HTTP ${home.status}` : "nothing came back"}): Lasso's and Aimdot's downloads, the admin page and the uptime alarm hang on it`;
  const r = await twice(ALIVE);
  if (!r || r.status !== 200) return `sonela.app/alive doesn't answer (${r ? `HTTP ${r.status}` : "nothing came back"}): nobody can say whether it still looks at echoclip.link`;
  const j = await r.json().catch(() => null);
  if (!j || typeof j.ago !== "number") return "";
  return j.ago > LATE ? `sonela.app's look at echoclip.link hasn't run for ${Math.round(j.ago / 60)} minutes (it should be every 5): Cloudflare > sonela-hub > Settings > Triggers` : "";
}

export const hubDaily = async (get, wait) => { const more = await hubProblem(get, wait); return more ? { more } : null; };
