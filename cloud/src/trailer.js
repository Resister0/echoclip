// The trailer on the front page. The files lie in our storage (R2, video/), not with the page's other files: those are always sent whole,
// and Safari and iPhones play a video only when they can ask for a part of it. A new cut gets a new name, browsers keep a file for good.
//   GET, HEAD /video/trailer-3-1080.mp4 and -720.mp4 (phones; a new cut gets the next number). Open to everybody, nothing is counted.

export const TRAILER = ["video/trailer-3-1080.mp4", "video/trailer-3-720.mp4"];

export async function trailerFile(req, env, key) {
  const asked = /^bytes=(\d+-\d*|-\d+)$/.test(req.headers.get("range") || "");
  let o = null;
  try { o = await env.BUCKET.get(key, asked ? { range: req.headers } : undefined); }
  catch (e) { if (!asked) throw e; } // a part behind the end of the file
  if (!o) return new Response(null, asked && await env.BUCKET.head(key) ? { status: 416 } : { status: 404 });
  const h = { "content-type": "video/mp4", "cache-control": "public, max-age=31536000, immutable", "accept-ranges": "bytes", etag: o.httpEtag, "x-content-type-options": "nosniff" };
  let status = 200, len = o.size;
  if (asked && o.range) {
    const start = o.range.suffix ? Math.max(0, o.size - o.range.suffix) : o.range.offset || 0;
    len = o.range.suffix ? o.size - start : o.range.length ?? o.size - start;
    status = 206;
    h["content-range"] = `bytes ${start}-${start + len - 1}/${o.size}`;
  }
  h["content-length"] = String(len);
  if (req.method === "HEAD") o.body?.cancel?.();
  return new Response(req.method === "HEAD" ? null : o.body, { status, headers: h });
}

export const trailerRoutes = Object.fromEntries(TRAILER.flatMap((key) => ["GET", "HEAD"].map((m) => [`${m} /${key}`, (req, env) => trailerFile(req, env, key)])));
