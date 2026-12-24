// ----- deleted clips come back for 14 days (23 Dec 2026) -----
// POST /delete moves a clip to u/<account>/Echo/.bin/<id>.mp4 instead of deleting it (Echo's cloud list leaves dot folders out, in every
// version). One row per file in `bin`: written before the copy (ready = 0), ready once the original is gone, so a call that breaks
// off never leaves a file nobody knows about: binDaily() looks at both sides. The bin only uses room nobody needs: the space
// shown is without it, an upload empties the oldest first, and it's cut to what the plan leaves free. Everything about it is in this file.
import { r2Key } from "./clip_thumbs.js";
import { tonight } from "./nightclean.js";
import { noRoom } from "./nightly.js";

const now = () => Math.floor(Date.now() / 1000);
const DAY = 86400;
export const BIN_DAYS = 14;
export const BIN_MAX = 25e9;            // bytes per account: a clip that was in cheap storage costs $0.01 per GB to copy
const ONE_MAX = 5e9;                    // R2 copies up to 5 GiB in one go, an upload has at most this
const CALL_MS = 8000, CALL_MAX = 60;    // a call that deletes hundreds (Echo gives up on it after 30 s): what isn't moved by then is deleted
const DAY_MAX = 500;                    // clips a day per account: copying isn't free
const AT_ONCE = 6;                      // copies side by side (a Worker has six connections)

export const BIN_TABLES = [
  "CREATE TABLE IF NOT EXISTS bin (id TEXT PRIMARY KEY, user_id TEXT NOT NULL, key TEXT NOT NULL, size INTEGER NOT NULL, hash TEXT, fmt TEXT, etag TEXT, at INTEGER NOT NULL, ready INTEGER NOT NULL DEFAULT 0)",
  "CREATE INDEX IF NOT EXISTS bin_user ON bin (user_id, at)",
];

export const isBinned = (key) => /^u\/[^/]+\/Echo\/\.bin\//.test(key);   // from the start: "x/Echo/.bin/" is a folder like any other, and counts
const fileOf = (r) => `u/${r.user_id}/Echo/.bin/${r.id}.mp4`;
/// a clip people see in their cloud (not a picture, a share copy or a hidden original)
const isClip = (key) => /^u\/[^/]+\/Echo\/.+\.(mp4|mkv|mov|webm|m4v)$/i.test(key) && !/\/\./.test(key);
const rowsOf = async (q) => (await q.all()).results || [];

/// bytes in the bin of an account
export async function binBytes(env, userId) {
  const r = await env.DB.prepare("SELECT COALESCE(SUM(size), 0) AS n FROM bin WHERE user_id = ?").bind(userId).first();
  return Number((r && r.n) || 0);
}

/// Files first, then their rows: broken off in between, the row is still there and the next run takes it
async function drop(env, rows) {
  for (let i = 0; i < rows.length; i += 50) {
    const part = rows.slice(i, i + 50);
    await env.BUCKET.delete(part.map(fileOf));
    // one question for the pictures of all of them, whoever they belong to
    const q = part.map(() => "?").join(","), keys = part.map(fileOf);
    const pics = await rowsOf(env.DB.prepare(`SELECT user_id, id FROM clip_thumbs WHERE key IN (${q})`).bind(...keys));
    if (pics.length) await env.BUCKET.delete(pics.map((r) => r2Key(r.user_id, r.id)));
    await env.DB.batch([env.DB.prepare(`DELETE FROM clip_thumbs WHERE key IN (${q})`).bind(...keys), env.DB.prepare(`DELETE FROM bin WHERE id IN (${q})`).bind(...part.map((r) => r.id))]);
  }
}

/// The oldest go until the bin holds at most `room` bytes
export async function binFits(env, userId, room, lib) {
  let left = await binBytes(env, userId);
  if (left <= Math.max(0, room)) return 0;
  const go = [];
  for (const r of await rowsOf(env.DB.prepare("SELECT * FROM bin WHERE user_id = ? AND ready = 1 ORDER BY at, id").bind(userId))) {
    if (left <= Math.max(0, room)) break;
    go.push(r); left -= r.size;
  }
  await drop(env, go);
  return go.length;
}

const KEYS = new Map();
/// Copies one file inside R2 (S3's CopyObject with keys for this account's folder only): (from, to, the file's head) -> did it work?
/// The clip's date goes along: Echo's cloud list reads `mtime`, the oldest-first rules read `up`. null = no keys to be had.
export async function copier(env, user, { tempKeys, presign }) {
  if (!env.ACCOUNT_ID) return null;
  // Echo deletes many clips one call after the other: the keys are kept for ten of their fifteen minutes
  let had = KEYS.get(user.id);
  if (!had || had.till < Date.now()) {
    const k = await tempKeys(env, "object-read-write", [`u/${user.id}/Echo/`], 900);
    if (!k) return null;
    if (KEYS.size > 200) KEYS.clear();
    KEYS.set(user.id, had = { k, till: Date.now() + 600e3 });
  }
  const k = had.k;
  return async (from, to, o) => {
    const up = String((o.customMetadata && o.customMetadata.up) || Math.floor(new Date(o.uploaded || Date.now()).getTime() / 1000));
    const meta = { mtime: up, up, ...(o.customMetadata || {}) };
    const headers = { "x-amz-copy-source": `/${env.BUCKET_NAME}/${from.split("/").map(encodeURIComponent).join("/")}`, "x-amz-metadata-directive": "REPLACE",
      "content-type": (o.httpMetadata && o.httpMetadata.contentType) || "video/mp4", ...Object.fromEntries(Object.entries(meta).map(([n, v]) => [`x-amz-meta-${n}`, String(v)])) };
    const url = await presign({ method: "PUT", host: `${env.ACCOUNT_ID}.r2.cloudflarestorage.com`, path: `/${env.BUCKET_NAME}/${to}`,
      accessKey: k.accessKeyId, secretKey: k.secretAccessKey, sessionToken: k.sessionToken, expires: 900, headers });
    const r = await fetch(url, { method: "PUT", headers });
    if (!r.ok) console.log("bin: copy failed", r.status, (await r.text()).slice(0, 300)); else await r.body?.cancel?.();
    // the original is deleted after this: only when the copy is there, whole
    const c = r.ok && await env.BUCKET.head(to);
    return !!c && c.size === o.size;
  };
}

/// is the file at the clip's old place still the one this row is about? (a new clip can have the same name)
const isSame = (o, r) => !!o && o.size === r.size && (!r.etag || o.etag === r.etag);

/// Moves what can come back into the bin. Returns the keys that can't: the caller deletes those (index.js deleteKeys).
export async function toBin(env, user, keys, lib) {
  const gone = keys.filter((k) => !isClip(k)), t0 = Date.now();
  let room = Math.min(BIN_MAX, user.quota_bytes);
  const rest = keys.filter(isClip);
  const copy = rest.length ? await lib.copier(env, user).catch(() => null) : null;
  if (!copy) return [...gone, ...rest];
  const one = async (key, n) => {
    const o = n < CALL_MAX && Date.now() - t0 < CALL_MS ? await env.BUCKET.head(key) : null;
    const m = o && await env.DB.prepare("SELECT hash, fmt, share_only FROM objects WHERE key = ?").bind(key).first();
    // a hidden original still plays for it (share first), uploaded only for a link, too big for one copy
    if (!o || o.size > ONE_MAX || o.size > room || (m && m.share_only) || await env.DB.prepare("SELECT 1 FROM swaps WHERE key = ? AND done = 0").bind(key).first()
      // its link was taken down: restoring it would give the clip a fresh one
      || await env.DB.prepare("SELECT 1 FROM shares WHERE key = ? AND user_id = ? AND hidden != 0").bind(key, user.id).first() || !(await lib.allow(env, `binned:${user.id}`, DAY_MAX, DAY))) { gone.push(key); return null; }
    room -= o.size;
    let r = { id: lib.randomId() + lib.randomId(), user_id: user.id };
    await env.DB.prepare("INSERT INTO bin (id, user_id, key, size, hash, fmt, etag, at, ready) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0)")
      .bind(r.id, user.id, key, o.size, (m && m.hash) || null, (m && m.fmt) || null, o.etag || null, now()).run();
    if (!(await copy(key, fileOf(r), o).catch(() => false))) {
      await env.BUCKET.delete(fileOf(r));
      await env.DB.prepare("DELETE FROM bin WHERE id = ?").bind(r.id).run();
      gone.push(key); return null;
    }
    // a new clip with this name came up meanwhile (another PC): that one stays, the old one is in the bin
    const same = isSame(await env.BUCKET.head(key), r = { ...r, size: o.size, etag: o.etag });
    if (same) await lib.moveClipThumb(env, user.id, key, fileOf(r));   // its picture, for the list
    return { key, id: r.id, same };
  };
  for (let i = 0; i < rest.length; i += AT_ONCE) {
    const part = (await Promise.all(rest.slice(i, i + AT_ONCE).map((k, n) => one(k, i + n)))).filter(Boolean);
    // the originals and their links go the usual way right after their copies, then the rows are ready
    await lib.deleteKeys(env, user, part.filter((x) => x.same).map((x) => x.key));
    if (part.length) await env.DB.prepare(`UPDATE bin SET ready = 1 WHERE id IN (${part.map(() => "?").join(",")})`).bind(...part.map((x) => x.id)).run();
  }
  return gone;
}

/// POST /delete: clips come back for 14 days; what can't, or everything with `now`, goes at once. Returns how many can come back
export async function throwAway(env, user, keys, now, lib) {
  const gone = now ? keys : await toBin(env, user, keys, lib);
  await lib.deleteKeys(env, user, gone);
  if (gone.length < keys.length) await binFits(env, user.id, Math.min(BIN_MAX, user.quota_bytes - await lib.usage(env, { ...user, used_at: 0 })), lib);
  return keys.length - gone.length;
}

const nameOf = (key) => key.split("/").pop().replace(/\.[^.]+$/, "");
const folderOf = (key) => { const p = key.split("/"); return p.length > 4 ? p[p.length - 2] : ""; };
/// "clip.mp4" is taken again: "clip (restored).mp4", "clip (restored 2).mp4", ...
async function freeKey(env, key) {
  for (let n = 0; n < 50; n++) {
    const k = n ? key.replace(/(\.[^.]+)$/, ` (restored${n > 1 ? " " + n : ""})$1`) : key;
    if (!(await env.BUCKET.head(k)) && !(await env.DB.prepare("SELECT 1 FROM uploads WHERE key = ? AND expires > ?").bind(k, now()).first())) return k;
  }
  return null;
}

/// lib: { userKey, json, fail, body, allow, usage, copier, moveClipThumb, dropClipThumbs, randomId }
export function binRoutes(lib) {
  const { json, fail, body, allow } = lib;
  const mine = async (env, user, ids) => {
    const out = [];
    const want = (Array.isArray(ids) ? ids : []).filter((x) => typeof x === "string").slice(0, 500);
    for (let i = 0; i < want.length; i += 50) {
      const p = want.slice(i, i + 50);
      out.push(...await rowsOf(env.DB.prepare(`SELECT * FROM bin WHERE user_id = ? AND ready = 1 AND id IN (${p.map(() => "?").join(",")})`).bind(user.id, ...p)));
    }
    return out;
  };
  return {
    "POST /delete": async (req, env, _url, user, ctx) => {
      const b = await body(req), keys = (Array.isArray(b.paths) ? b.paths : [b.path]).slice(0, 1000).map((p) => lib.userKey(user, p));
      if (!keys.length || keys.some((k) => !k || isBinned(k))) return fail("Bad clip path");
      const p = throwAway(env, user, keys, b.now === true, lib);
      if (ctx && ctx.waitUntil) ctx.waitUntil(p.catch(() => { /* said by the one who waits for it */ }));   // goes on when Echo stops waiting
      return json({ ok: true, deleted: keys.length, kept: await p });
    },
    "GET /bin": async (_req, env, _url, user) => {
      const rows = await rowsOf(env.DB.prepare("SELECT * FROM bin WHERE user_id = ? AND ready = 1 ORDER BY at DESC, id LIMIT 500").bind(user.id));
      const n = rows.length < 500 ? rows.length : (await env.DB.prepare("SELECT COUNT(*) AS n FROM bin WHERE user_id = ? AND ready = 1").bind(user.id).first()).n;
      return json({ days: BIN_DAYS, n, clips: rows.map((r) => ({ id: r.id, name: nameOf(r.key), game: folderOf(r.key), size: r.size, at: r.at, until: r.at + BIN_DAYS * DAY, path: fileOf(r).slice(`u/${user.id}/`.length) })) });
    },
    "POST /bin/restore": async (req, env, _url, user) => {
      if (!(await allow(env, `bin:${user.id}`, 120, 3600))) return fail("Too many at once. Try again in a while.", 429);
      const rows = (await mine(env, user, (await body(req)).ids)).slice(0, 50);
      if (!rows.length) return fail("That clip isn't here anymore", 404);
      let used = await lib.usage(env, { ...user, used_at: 0 });
      const p = await env.DB.prepare("SELECT COALESCE(SUM(size), 0) AS n FROM uploads WHERE user_id = ? AND expires > ?").bind(user.id, now()).first();
      used += Number((p && p.n) || 0);
      const copy = await lib.copier(env, user).catch(() => null);
      if (!copy) return fail("Echo Cloud couldn't restore it. Try again later.", 502);
      const back = [];
      for (const r of rows) {
        if (used + r.size > user.quota_bytes) return back.length ? json({ ok: true, restored: back, full: true }) : fail("Echo Cloud is full. Make room first, then restore it.", 413);
        const to = await freeKey(env, r.key), o = await env.BUCKET.head(fileOf(r));
        if (!to || !o || !(await copy(fileOf(r), to, o).catch(() => false))) continue;
        await env.DB.prepare("INSERT INTO objects (key, user_id, hash, fmt) VALUES (?, ?, ?, ?) ON CONFLICT(key) DO UPDATE SET hash = excluded.hash, fmt = excluded.fmt, share_only = 0").bind(to, user.id, r.hash, r.fmt).run();
        await lib.moveClipThumb(env, user.id, fileOf(r), to);
        await drop(env, [r], lib);
        used += r.size; back.push(r.id);
      }
      await env.DB.prepare("UPDATE users SET used_at = 0 WHERE id = ?").bind(user.id).run();
      return back.length ? json({ ok: true, restored: back }) : fail("Echo Cloud couldn't restore it. Try again later.", 502);
    },
    "POST /bin/empty": async (req, env, _url, user) => {
      const b = await body(req);
      const rows = b.all === true ? await rowsOf(env.DB.prepare("SELECT * FROM bin WHERE user_id = ? AND ready = 1").bind(user.id)) : await mine(env, user, b.ids);
      await drop(env, rows, lib);
      return json({ ok: true, deleted: rows.length });
    },
  };
}

/// Once a day: what's over its 14 days, what a broken call left, files without a row, and accounts whose plan got smaller.
export async function binDaily(env, lib, t = now()) {
  const st = { old: 0, back: 0, done: 0, stray: 0, cut: 0 };
  for (let i = 0; i < 20 && !noRoom(env); i++) {
    const rows = await rowsOf(env.DB.prepare("SELECT * FROM bin WHERE at < ? AND ready = 1 ORDER BY at LIMIT 500").bind(t - BIN_DAYS * DAY));
    await drop(env, rows); st.old += rows.length;
    if (rows.length < 500) break;
  }
  for (const r of await rowsOf(env.DB.prepare("SELECT * FROM bin WHERE ready = 0 AND at < ? LIMIT 100").bind(t - 3600))) {
    if (isSame(await env.BUCKET.head(r.key), r)) {   // it was never deleted
      // its picture goes back only when it had moved already, or the clip would lose the one it has
      if (await env.DB.prepare("SELECT 1 FROM clip_thumbs WHERE key = ? AND user_id = ?").bind(fileOf(r), r.user_id).first()) await lib.moveClipThumb(env, r.user_id, fileOf(r), r.key);
      await drop(env, [r], lib); st.back++;
    }
    else if (await env.BUCKET.head(fileOf(r))) { await env.DB.prepare("UPDATE bin SET ready = 1 WHERE id = ?").bind(r.id).run(); st.done++; }
    else await env.DB.prepare("DELETE FROM bin WHERE id = ?").bind(r.id).run();
  }
  // what is in the bin, in one go for everybody. A file that isn't among them is asked for by itself before it goes
  const ids = new Set(), held = new Map();
  for (const r of await rowsOf(env.DB.prepare("SELECT id, user_id, size FROM bin"))) { ids.add(r.id); held.set(r.user_id, (held.get(r.user_id) || 0) + r.size); }
  const users = await rowsOf(env.DB.prepare("SELECT * FROM users WHERE plan != 'device'")), look = new Set(tonight(users, t).map((u) => u.id));
  let looked = 0;
  for (const u of users) try {
    let cursor, more = look.has(u.id) && !noRoom(env);
    while (more) {
      const l = await env.BUCKET.list({ prefix: `u/${u.id}/Echo/.bin/`, cursor, limit: 1000 });
      for (const o of l.objects) {
        if (!o.uploaded || new Date(o.uploaded).getTime() / 1000 > t - DAY) continue;
        const id = o.key.split("/").pop().replace(/\.mp4$/, "");
        if (ids.has(id) || st.stray >= 100) continue;
        if (!(await env.DB.prepare("SELECT 1 FROM bin WHERE id = ?").bind(id).first())) { await env.BUCKET.delete(o.key); st.stray++; }
      }
      cursor = l.cursor; more = l.truncated;
    }
    // the last count of the account's files says whether it could be too much (an upload makes its own room); only then, or without
    // a count since the last upload, count again
    const has = held.get(u.id) || 0;
    if (has && (!u.used_at || has > Math.max(0, Math.min(BIN_MAX, u.quota_bytes - u.used_bytes))) && looked++ < 50 && !noRoom(env)) st.cut += await binFits(env, u.id, Math.min(BIN_MAX, u.quota_bytes - await lib.usage(env, u)), lib);
  } catch (e) { console.log("bin: one account", e && e.message); }   // the next ones still get their turn
  console.log("bin:", JSON.stringify(st));
  return st;
}
