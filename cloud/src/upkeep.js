// ----- uploads in parts + old-version counters (3 Dec 2026) -----
// startParts: a new upload in parts (R2 multipart, sent through /upload/part) for a clip, a share-first original or a
// Discord copy - one unfinished one per file, an earlier one (cancelled, broken off) goes.
// oldEcho: counts a request that only an older Echo still makes, per day as "old:<what>:<version>" (Echo sends
// "Echo/<version>" since 2.0.36). A name at 0 for 30 days on the admin page (Old Echo versions) = its branch can go.

const now = () => Math.floor(Date.now() / 1000);

export async function startParts(env, user, key, size, part, dropMulti) {
  for (const m of (await env.DB.prepare("SELECT * FROM multi WHERE key = ?").bind(key).all()).results || []) await dropMulti(env, m);
  const mp = await env.BUCKET.createMultipartUpload(key, { httpMetadata: { contentType: "video/mp4" } });
  const id = crypto.randomUUID().replace(/-/g, "");
  await env.DB.prepare("INSERT INTO multi (id, key, user_id, upload_id, size, part, created) VALUES (?, ?, ?, ?, ?, ?, ?)")
    .bind(id, key, user.id, mp.uploadId, size, part, now()).run();
  return id;
}

/// Puts the parts together. Asked a second time after the answer got lost on the way, R2 doesn't know the upload any more though the
/// file is there: a file at that place, younger than the upload, is it (23 Dec 2026: Echo sent the whole clip again)
export async function finishParts(env, m, parts) {
  try {
    return await env.BUCKET.resumeMultipartUpload(m.key, m.upload_id).complete(parts);
  } catch (e) {
    const o = await env.BUCKET.head(m.key);
    if (o && o.uploaded && Math.floor(new Date(o.uploaded).getTime() / 1000) >= m.created) return o;
    throw e;
  }
}

export function oldEcho(req, env, bump, what) {
  const ver = (/^Echo\/(\S+)/.exec(req.headers.get("user-agent") || "") || [])[1] || "before 2.0.36";
  return bump(env, `old:${what}:${ver}`).catch(() => { });
}
