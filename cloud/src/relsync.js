// Release rows from the public repo: each commit that changed ci/version.txt is a version (its commit message = the
// release text). Moved out of index.js on 7 Dec 2026 and made fast: every commit looked at is remembered (relseen), so
// beta / dev / "[skip ci]" commits aren't fetched again at every sync - they were, one after another, up to 25 GitHub
// requests per sync, and the admin page and the changelog waited for them (10-20 s after the history rewrite made every
// commit new). New commits are fetched side by side.

export const RELSYNC_TABLES = ["CREATE TABLE IF NOT EXISTS relseen (sha TEXT PRIMARY KEY, at INTEGER NOT NULL)"];

/// The longest release text (update card, What's new, changelog). ci/public-copy.sh and publish.sh stop at a longer one
export const NOTES_MAX = 600;

/// A release text as it's kept. One that is too long ends after a whole sentence, else after a whole word
/// (25 Dec 2026: 2.0.64 and 2.0.65 ended in "goes back to recordin")
export function relNotes(text, max = NOTES_MAX) {
  const t = String(text || "").trim();
  if (t.length <= max) return t;
  const cut = t.slice(0, max + 1), ends = [...cut.matchAll(/[.!?]"?(?=\s)/g)].map((m) => m.index + m[0].length);
  const end = ends[ends.length - 1] || 0;
  if (end >= max / 3) return t.slice(0, end);
  const word = t.slice(0, max).lastIndexOf(" ");
  return (word > 0 ? t.slice(0, word) : t.slice(0, max - 1)).replace(/[\s,;:.]+$/, "") + "…";
}

/// h = { releaseCols, publicRepo, ghFetch, now } from index.js; fetcher = fetch (tests pass their own)
export async function syncReleasesIn(env, h, fetcher = fetch) {
  await h.releaseCols(env);
  await env.DB.batch(RELSYNC_TABLES.map((q) => env.DB.prepare(q)));
  const repo = h.publicRepo(env);
  const url = `https://api.github.com/repos/${repo}/commits?path=ci/version.txt&per_page=25`;
  let r = await h.ghFetch(env, url, "application/vnd.github+json");
  if (!r.ok && env.GITHUB_TOKEN) r = await h.ghFetch(env, url, "application/vnd.github+json", false);
  if (!r.ok) { console.log("changes: commit list failed", r.status); return; }
  const commits = await r.json();
  const shas = async (sql) => (((await env.DB.prepare(sql).all()).results) || []).map((x) => x.sha);
  const known = new Set([...(await shas("SELECT sha FROM releases")), ...(await shas("SELECT sha FROM relseen"))]);
  const fresh = (Array.isArray(commits) ? commits : []).filter((c) => c && c.sha && !known.has(c.sha));
  const versions = await Promise.all(fresh.map(async (c) => {
    const raw = await fetcher(`https://raw.githubusercontent.com/${repo}/${c.sha}/ci/version.txt`).catch(() => null);
    return raw && raw.ok ? (await raw.text()).trim() : null;
  }));
  for (let i = 0; i < fresh.length; i++) {
    const c = fresh[i], v = versions[i];
    if (v === null) continue;   // GitHub didn't answer: looked at again next time
    await env.DB.prepare("INSERT OR IGNORE INTO relseen (sha, at) VALUES (?, ?)").bind(c.sha, h.now()).run();
    if (!/^\d+\.\d+\.\d+$/.test(v)) continue;
    const notes = relNotes(String((c.commit && c.commit.message) || "").split("\n")[0]);
    // only the version file was set back, nothing was released
    if (notes.includes("[skip ci]")) continue;
    const at = Math.floor(Date.parse((c.commit && c.commit.committer && c.commit.committer.date) || "") / 1000) || h.now();
    // A version can have two commits (a cancelled build, then the real one): only a newer one changes the row, and a
    // pause stays. With a plain replace the two took turns at every sync, and each turn cleared the pause.
    await env.DB.prepare(`INSERT INTO releases (version, notes, at, sha, built) VALUES (?, ?, ?, ?, 0)
      ON CONFLICT(version) DO UPDATE SET notes = excluded.notes, at = excluded.at, sha = excluded.sha
      WHERE excluded.at > releases.at OR releases.sha IS NULL`).bind(v, notes, at, c.sha).run();
  }
}
