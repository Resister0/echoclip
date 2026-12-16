// What still shows a clip's old picture after the clip itself changed (16 Dec 2026, open item of the bug hunt's cloud
// batch). A "Replace" trim in Echo uploads the trimmed clip to the same key, but two copies of the untrimmed one stayed
// public: each link's Discord copy (pv/<share id>.mp4, made for clips over 100 MB) and, after a share-first upload, the
// hidden original that the share page keeps playing for SWAP_GRACE with "?v=o". The cut-out part stayed watchable.
//
// Echo sends the SHA-256 of the clip on the PC with every upload (objects.hash). The same clip made smaller (the daily
// sweep, a share copy) keeps its hash; a trimmed clip gets a new one. So only a changed hash counts as new content,
// and a missing hash (Echo before cloud-savings) changes nothing.

/// swaps.stale = 1: the clip changed while its share-first swap was still pending. Until the new upload is in, the
/// link has nothing else to play; once it is (or the swap ends), the hidden original goes at once.
export const SWAP_STALE_COLUMN = "stale";

/// the upload at `key` brings other content than the stored one (`oldHash` -> `newHash`)
export function contentChanged(oldHash, newHash) {
  return !!oldHash && !!newHash && oldHash !== newHash;
}

/// Called by /upload before the clip's objects row takes the new hash. Drops each link's Discord copy, and the hidden
/// original of a finished swap; marks a pending swap stale. Returns true when something was the old content.
export async function oldContentGoes(env, key, oldHash, newHash) {
  if (!contentChanged(oldHash, newHash)) return false;
  const ids = (await env.DB.prepare("SELECT id FROM shares WHERE key = ?").bind(key).all()).results || [];
  // R2 takes up to 1000 keys a call; a clip has a handful of links
  for (let i = 0; i < ids.length; i += 1000) await env.BUCKET.delete(ids.slice(i, i + 1000).map((r) => `pv/${r.id}.mp4`));
  const s = await env.DB.prepare("SELECT tmp, done FROM swaps WHERE key = ?").bind(key).first();
  if (s && s.tmp) {
    if (s.done) await dropHidden(env, key, s.tmp);
    else await env.DB.prepare("UPDATE swaps SET stale = 1 WHERE key = ?").bind(key).run();
  }
  return true;
}

/// a swap that just ended: a stale one's hidden original goes now instead of after SWAP_GRACE
export async function endStale(env, key) {
  const s = await env.DB.prepare("SELECT tmp, done, stale FROM swaps WHERE key = ?").bind(key).first();
  if (s && s.stale && s.done && s.tmp) await dropHidden(env, key, s.tmp);
}

/// may the share page play the hidden original? Never a stale one once the clip's new upload is in.
export async function hiddenPlays(env, sw, key) {
  return !(sw.stale && (await env.BUCKET.head(key)));
}

async function dropHidden(env, key, tmp) {
  await env.BUCKET.delete(tmp);
  // tmp = "" is what the daily cleanup does after the grace time (the row stays, so a late Echo still hears "done")
  await env.DB.prepare("UPDATE swaps SET tmp = '' WHERE key = ?").bind(key).run();
}
