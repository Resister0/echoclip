// The nightly clean-up of files in R2 together with their rows (its jobs run from NIGHT in index.js). Always for many files at once:
// first what the database says about 50 of them, then the files, then the rows. Broken off in between, the rows are still there
// and the next night does the same again. The other way round a file could stay for good, with nothing left that knows about it.
import { noRoom } from "./nightly.js";
import { r2Key } from "./clip_thumbs.js";

const DAY = 86400, now = () => Math.floor(Date.now() / 1000);
const marks = (l) => l.map(() => "?").join(",");
const rows = (r) => (r && r.results) || [];
export const EXPIRED_MOST = 500;      // links one night takes away
const STRAY_MOST = 500;               // copies nobody has a link to
const LOOK_MOST = 500;                // accounts whose files are listed in one night

/// The accounts whose files are looked through tonight. Listing them all every night would be more than Cloudflare lets one run ask
/// for at a few thousand accounts, so with more than 500 everybody has their turn every few nights
export function tonight(users, nowS = now()) {
  const groups = Math.ceil(users.length / LOOK_MOST), day = Math.floor(nowS / DAY);
  if (groups <= 1) return users;
  const of = (id) => { let h = 0; for (const c of String(id)) h = (h * 31 + c.charCodeAt(0)) >>> 0; return h % groups; };
  return users.filter((u) => of(u.id) === day % groups);
}

/// clips `keys` (50 at most) are gone from R2: everything the database has about them. links = ids of shares that go too
async function forget(env, keys, links = []) {
  const { DB, BUCKET } = env, k = marks(keys);
  const [ids, thumbs, swaps] = (await DB.batch([
    DB.prepare(`SELECT id FROM shares WHERE key IN (${k})`).bind(...keys),
    DB.prepare(`SELECT key, user_id, id FROM clip_thumbs WHERE key IN (${k})`).bind(...keys),
    DB.prepare(`SELECT key, tmp FROM swaps WHERE key IN (${k})`).bind(...keys),
  ])).map(rows);
  const all = [...new Set([...links, ...ids.map((r) => r.id)])];
  const files = [...keys, ...all.flatMap((id) => [`thumbs/${id}.jpg`, `pv/${id}.mp4`]), ...thumbs.map((r) => r2Key(r.user_id, r.id)), ...swaps.map((s) => s.tmp).filter(Boolean)];
  for (let i = 0; i < files.length; i += 1000) await BUCKET.delete(files.slice(i, i + 1000));
  await DB.batch([
    ...["shares", "clip_thumbs", "swaps", "objects"].map((t) => DB.prepare(`DELETE FROM ${t} WHERE key IN (${k})`).bind(...keys)),
    DB.prepare(`UPDATE users SET used_at = 0 WHERE id IN (${k})`).bind(...keys.map((x) => x.split("/")[1])),
  ]);
}

/// Many clips of any account at once (over the plan, see enforceQuota)
export async function dropClips(env, keys) {
  for (let i = 0; i < keys.length; i += 50) await forget(env, keys.slice(i, i + 50));
}

/// Links that ran out lose their share copy, so the space comes back. Links to the clip itself just stop working (the clip stays).
/// cloud-savings: also clips that were uploaded only for an expiring link ("Copy share link" on a clip that was only on the PC,
/// objects.share_only) - unless Echo said since that they're backed up on purpose (/keep, a normal upload).
/// Only expired links of share copies / share-only uploads are picked: links to backed-up clips stay in the table, so sharing that
/// clip again gives the same link. A file stays as long as one link to it works.
export async function expiredLinks(env, isCopy, t = now()) {
  const due = rows(await env.DB.prepare(`SELECT s.id, s.key FROM shares s LEFT JOIN objects o ON o.key = s.key
    WHERE s.expires > 0 AND s.expires < ? AND (s.key LIKE '%/Echo/.shared/%' OR o.share_only = 1) ORDER BY s.expires LIMIT ${EXPIRED_MOST}`).bind(t).all());
  const st = { expired: 0, copies: 0, uploads: 0 };
  for (let i = 0; i < due.length && !noRoom(env); i += 50) {
    const part = due.slice(i, i + 50), keys = [...new Set(part.map((r) => r.key))], k = marks(keys);
    const [works, only] = (await env.DB.batch([
      env.DB.prepare(`SELECT DISTINCT key FROM shares WHERE key IN (${k}) AND (expires = 0 OR expires > ?)`).bind(...keys, t),
      env.DB.prepare(`SELECT key FROM objects WHERE key IN (${k}) AND share_only = 1`).bind(...keys),
    ])).map((r) => new Set(rows(r).map((x) => x.key)));
    const go = keys.filter((x) => !works.has(x) && (isCopy(x) || only.has(x)));
    const stay = part.filter((r) => !go.includes(r.key));
    if (go.length) await forget(env, go, part.filter((r) => go.includes(r.key)).map((r) => r.id));
    if (stay.length) {
      await env.BUCKET.delete(stay.flatMap((r) => [`thumbs/${r.id}.jpg`, `pv/${r.id}.mp4`]));
      await env.DB.prepare(`DELETE FROM shares WHERE id IN (${marks(stay)})`).bind(...stay.map((r) => r.id)).run();
    }
    st.expired += part.length;
    for (const x of go) if (isCopy(x)) st.copies++; else st.uploads++;
  }
  console.log("cleanup: expired links", JSON.stringify(st));
  return { ...st, more: due.length === EXPIRED_MOST || st.expired < due.length ? "there are more than one night can take away" : "" };
}

/// Share copies (Echo/.shared/...) that no link uses any more - left behind by app bugs (links forgotten after a delete / move) or
/// crashes between upload and /share. A day's grace: a link being made right now uploads its copy first. Normal clips are never touched.
export async function strayCopies(env, t = now()) {
  // Lasso's device accounts can't have any
  const users = tonight(rows(await env.DB.prepare("SELECT id FROM users WHERE plan != 'device'").all()), t);
  // every copy a link uses, in one go. The ones that aren't among them are asked for once more right before they go
  const linked = new Set(rows(await env.DB.prepare("SELECT DISTINCT key FROM shares WHERE key LIKE '%/Echo/.shared/%'").all()).map((r) => r.key));
  const st = { checked: 0, deleted: 0, freed: 0 }, maybe = [];
  for (const u of users) {
    let cursor;
    do {
      const l = await env.BUCKET.list({ prefix: `u/${u.id}/Echo/.shared/`, cursor, limit: 1000 });
      st.checked += l.objects.length;
      for (const o of l.objects) if (!(o.uploaded && o.uploaded.getTime() > (t - DAY) * 1000) && !linked.has(o.key)) maybe.push(o);
      cursor = l.truncated && maybe.length < STRAY_MOST ? l.cursor : undefined;
    } while (cursor);
    if (maybe.length >= STRAY_MOST || noRoom(env)) break;
  }
  for (let i = 0; i < Math.min(maybe.length, STRAY_MOST) && !noRoom(env); i += 50) {
    const part = maybe.slice(i, Math.min(i + 50, STRAY_MOST));
    const used = new Set(rows(await env.DB.prepare(`SELECT key FROM shares WHERE key IN (${marks(part)})`).bind(...part.map((o) => o.key)).all()).map((r) => r.key));
    const go = part.filter((o) => !used.has(o.key));
    if (!go.length) continue;
    await forget(env, go.map((o) => o.key));
    st.deleted += go.length; st.freed += go.reduce((n, o) => n + (o.size || 0), 0);
  }
  console.log("cleanup: stray share copies", JSON.stringify(st));
  return st;
}
