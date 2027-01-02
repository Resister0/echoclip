// "Sound off" for one clip link, after a copyright claim about its music: everybody who opens the link gets the picture without any sound.
// The stored file stays as it is and "sound on" brings it back at once. Only the bytes of the picture go out, everything else in the
// file becomes zeros of the same length, so jumping in the video works and a file that can't be read plays nothing instead of its sound.
// "Music off" sends a second sound track along, the same mix without music and browser. Echo puts it into its copies when there is music in
// a clip (src-tauri/src/recorder/nomusic.rs); a file without that track gives out the picture alone.

/// shares.quiet: 1 = no sound, 2 = no music. The table remembers the clip too, or a new link for it would have its sound again
export const QUIET_COLUMNS = [["quiet", "INTEGER NOT NULL DEFAULT 0"]];
export const QUIET_TABLE = "CREATE TABLE IF NOT EXISTS quiet_clips (user_id TEXT NOT NULL, key TEXT NOT NULL, hash TEXT, at INTEGER NOT NULL, PRIMARY KEY (user_id, key))";
/// how = what shares.quiet gets for a new link of that clip
export const QUIET_HOW = [["how", "INTEGER NOT NULL DEFAULT 1"]];
/// the second track's name in the file, as Echo writes it
const NO_MUSIC = "Without music";

const INDEX_MAX = 48e6;   // the index of a clip of some hours; more doesn't fit in the server's memory
const type = (d, at) => String.fromCharCode(d.getUint8(at), d.getUint8(at + 1), d.getUint8(at + 2), d.getUint8(at + 3));

/// the boxes in d between two places: [{ t, at, body, end }]. Throws when one sticks out
function boxes(d, from, to) {
  const out = [];
  for (let at = from; at + 8 <= to;) {
    let size = d.getUint32(at), body = at + 8;
    if (size === 1) { size = Number(d.getBigUint64(at + 8)); body = at + 16; } else if (size === 0) size = to - at;
    if (size < body - at || at + size > to) throw new Error("a box sticks out");
    out.push({ t: type(d, at + 4), at, body, end: at + size });
    at += size;
  }
  return out;
}

const FREE = [..."free"].map((c) => c.charCodeAt(0));
/// a track's name in its hdlr box: letters up to a zero
function named(d, hdlr) {
  let s = "";
  for (let i = hdlr.body + 24; i < hdlr.end && d.getUint8(i); i++) s += String.fromCharCode(d.getUint8(i));
  return s;
}

/// where a track's samples lie in the file, put together where they touch: [[from, to], ...]
function samples(d, stbl) {
  const all = Object.fromEntries(boxes(d, stbl.body, stbl.end).map((b) => [b.t, b])), { stsc, stsz } = all, big = !!all.co64, co = all.co64 || all.stco;
  if (!stsc || !stsz || !co) throw new Error("no sample table");
  const one = d.getUint32(stsz.body + 4), count = d.getUint32(stsz.body + 8), chunks = d.getUint32(co.body + 4), runs = d.getUint32(stsc.body + 4), out = [];
  if ((!one && stsz.body + 12 + count * 4 > stsz.end) || co.body + 8 + chunks * (big ? 8 : 4) > co.end || stsc.body + 8 + runs * 12 > stsc.end) throw new Error("a table is cut off");
  let n = 0, run = 0, last = null;
  for (let c = 0; c < chunks && n < count; c++) {
    while (run + 1 < runs && d.getUint32(stsc.body + 8 + (run + 1) * 12) <= c + 1) run++;
    const at = co.body + 8 + c * (big ? 8 : 4), from = big ? Number(d.getBigUint64(at)) : d.getUint32(at);
    let to = from;
    for (let i = runs ? d.getUint32(stsc.body + 12 + run * 12) : 0; i > 0 && n < count; i--, n++) to += one || d.getUint32(stsz.body + 12 + n * 4);
    if (last && last[1] === from) last[1] = to; else if (to > from) out.push(last = [from, to]);
  }
  return out;
}

/// What of a file may go out: { keep: [[from, to]] in order, put: [[place, bytes]] that are written over it, music: the track without music
/// goes along }, or null for a file that isn't an MP4 with its index in one piece. read(from, length) -> the bytes there
export async function pictureOnly(read, size, music = false) {
  try {
    const keep = [], put = [];
    let picture = [], index = false, clean = null;
    for (let at = 0, n = 0; at + 8 <= size; n++) {
      if (n > 40) return null;
      const h = new DataView((await read(at, Math.min(16, size - at))).buffer), t = type(h, 4), long = h.getUint32(0) === 1;
      const len = long ? Number(h.getBigUint64(8)) : h.getUint32(0) || size - at, head = long ? 16 : 8;
      if (len < head || at + len > size || t === "moof") return null;
      if (t === "moov") {
        if (index || len > INDEX_MAX) return null;
        index = true;
        const d = new DataView((await read(at, len)).buffer), inside = boxes(d, head, len);
        if (inside.some((b) => b.t === "mvex")) return null;   // the sound would be in pieces all over the file
        keep.push([at, at + head]);
        for (const b of inside) {
          if (b.t !== "trak") { keep.push([at + b.at, at + (b.t === "mvhd" ? b.end : b.body)]); continue; }
          const mdia = boxes(d, b.body, b.end).find((x) => x.t === "mdia"), parts = mdia ? boxes(d, mdia.body, mdia.end) : [];
          const hdlr = parts.find((x) => x.t === "hdlr"), minf = parts.find((x) => x.t === "minf"), kind = hdlr && minf && type(d, hdlr.body + 8);
          const theirs = () => samples(d, boxes(d, minf.body, minf.end).find((x) => x.t === "stbl"));
          const tkhd = boxes(d, b.body, b.end).find((x) => x.t === "tkhd");
          if (kind === "vide") {
            picture = picture.concat(theirs());
            keep.push([at + b.at, at + b.end]);
          } else if (music && !clean && kind === "soun" && tkhd && named(d, hdlr) === NO_MUSIC) {
            clean = theirs();
            keep.push([at + b.at, at + b.end]);
            put.push([at + tkhd.body + 3, [d.getUint8(tkhd.body + 3) | 1]]);   // Echo marked it as not to be played
          } else { keep.push([at + b.at, at + b.body]); put.push([at + b.at + 4, FREE]); }
        }
      } else keep.push([at, at + (t === "ftyp" ? len : head)]);
      at += len;
    }
    if (!index || !picture.length) return null;
    const all = keep.concat(picture, clean || []).sort((a, b) => a[0] - b[0]), out = [];
    for (const [a, b] of all) { const l = out[out.length - 1]; if (l && a <= l[1]) l[1] = Math.max(l[1], b); else out.push([a, b]); }
    return { keep: out, put, music: !!(clean && clean.length) };
  } catch { return null; }
}

/// the bytes of the file from `at` on, with everything but the picture as zeros
export function blank(plan, at, bytes) {
  const out = new Uint8Array(bytes.length), end = at + bytes.length, k = plan.keep;
  let lo = 0, hi = k.length;
  while (lo < hi) { const m = (lo + hi) >> 1; if (k[m][1] <= at) lo = m + 1; else hi = m; }
  for (; lo < k.length && k[lo][0] < end; lo++) { const a = Math.max(k[lo][0], at), b = Math.min(k[lo][1], end); out.set(bytes.subarray(a - at, b - at), a - at); }
  for (const [f, b] of plan.put) for (let i = 0; i < b.length; i++) if (f + i >= at && f + i < end) out[f + i - at] = b[i];
  return out;
}

// the last few files somebody watched: a player asks for a clip in many pieces
const plans = new Map();
async function planOf(env, key, o, music) {
  const k = `${key} ${o.etag} ${music ? 2 : 1}`;
  // only the finished plan is kept: one still being made belongs to the visitor who asked, and is never done when they leave
  if (plans.has(k)) return plans.get(k);
  const p = await pictureOnly(async (offset, length) => new Uint8Array(await (await env.BUCKET.get(key, { range: { offset, length } })).arrayBuffer()), o.size, music);
  if (p) {
    if (plans.size > 3) plans.delete(plans.keys().next().value);
    plans.set(k, p);
  }
  return p;
}

/// can this stored file go out without its sound? music = without its music, the rest still there
export async function canQuiet(env, key, music = false) {
  const o = await env.BUCKET.head(key), p = o && (await planOf(env, key, o, music));
  return !!p && (!music || p.music);
}

/// o.body (len bytes of the file `key` from `off` on) as shares.quiet says, or null when that can't be done. A file that has no track without
/// music (a clip's smaller copy for Discord) goes out without any sound
export async function quietBody(env, key, o, off, len, how = 1) {
  const plan = await planOf(env, key, o, how === 2);
  if (!plan) return null;
  let at = off;
  const out = o.body.pipeThrough(new TransformStream({ transform(c, ctl) { ctl.enqueue(blank(plan, at, c)); at += c.length; } }));
  // a stream of our own has no length, and Safari wants one
  return globalThis.FixedLengthStream ? out.pipeThrough(new FixedLengthStream(len)) : out;
}
/// its own mark: a browser that has a piece with sound may not put the two together
export const quietTag = (etag, how = 1) => etag.replace(/"$/, how === 2 ? '-m"' : '-q"');

/// a new link of a clip whose sound or music was turned off before (the same file under another name counts too) starts the same way
export async function stillQuiet(env, userId, key, id) {
  const same = `FROM quiet_clips q WHERE q.user_id = ?2 AND (q.key = ?3 OR q.hash = (SELECT o.hash FROM objects o WHERE o.key = ?3))`;
  await env.DB.prepare(`UPDATE shares SET quiet = (SELECT MIN(q.how) ${same}) WHERE id = ?1 AND EXISTS (SELECT 1 ${same})`).bind(id, userId, key).run();
}

const mailOf = (how, was, s, why) => {
  const clip = `"${s.title || s.id}" (https://echoclip.link/s/${s.id})`, what = (how || was) === 2 ? "music" : "sound";
  if (!how) return [`The ${what} of your clip link is back`, `Your shared clip ${clip} has its ${what} again.`];
  const left = how === 2 ? "The game, voices and your microphone can still be heard. Sound from your browser is off too." : "The link still works, without sound.";
  return [`The ${what} of a clip link of yours was turned off`, `Echo's moderators turned off the ${what} of your shared clip ${clip}. ${left}\n\nWhy: ${why}\n\nThe clip on your PC is untouched.`];
};

/// POST /mod/quiet (music: true = only the music) and /mod/loud (mod.js). boss = an admin: only they bring anything back.
/// key = the file the link plays now. -> { error, status } or { ok: true }
export async function setQuiet(d, env, who, boss, on, b, why) {
  const bad = (error, status = 400) => ({ error, status }), id = d.shareIdOf(b.id), how = !on ? 0 : b.music === true ? 2 : 1;
  const s = await env.DB.prepare("SELECT id, user_id, key, title, kind, quiet FROM shares WHERE id = ?").bind(id).first();
  if (!s) return bad("No share link with that id", 404);
  if (s.kind === "image") return bad("A picture has no sound");
  if (on && !why) return bad("Say why - the person reads it");
  // from "no sound" to "no music" brings the voices back, that's one of the ways back too
  if (!boss && (!on || (how === 2 && s.quiet === 1))) return bad("Only an admin can bring the sound back", 403);
  if (on) {
    const sw = await env.DB.prepare("SELECT tmp, done FROM swaps WHERE key = ?").bind(s.key).first(), can = (k) => canQuiet(env, k, how === 2);
    // while the smaller copy is made the link plays the hidden original
    if (!((sw && !sw.done && sw.tmp && (await can(sw.tmp))) || (await can(s.key))))
      return bad(how === 2 ? "This clip has no version without music. Turn off its sound instead" : "The sound of this file can't be turned off. Hide the link instead");
  }
  const own = await env.DB.prepare("SELECT hash FROM objects WHERE key = ?").bind(s.key).first(), hash = (own && own.hash) || null;
  await env.DB.batch(on ? [
    env.DB.prepare("UPDATE shares SET quiet = ? WHERE id = ?").bind(how, id),
    env.DB.prepare("INSERT OR REPLACE INTO quiet_clips (user_id, key, hash, at, how) VALUES (?, ?, ?, ?, ?)").bind(s.user_id, s.key, hash, Math.floor(Date.now() / 1000), how),
  ] : [
    env.DB.prepare("UPDATE shares SET quiet = 0 WHERE id = ?").bind(id),
    env.DB.prepare("DELETE FROM quiet_clips WHERE user_id = ?1 AND (key = ?2 OR hash = ?3)").bind(s.user_id, s.key, hash),
  ]);
  if (on) await d.closeReports(env, "s", id, who, "done");
  await d.modLog(env, who, on ? `turned off the ${how === 2 ? "music" : "sound"} of share link` : `turned the ${s.quiet === 2 ? "music" : "sound"} back on`, "/s/" + id, why, s.user_id);
  await d.mailUser(env, s.user_id, ...mailOf(how, s.quiet, s, why));
  return { ok: true };
}
