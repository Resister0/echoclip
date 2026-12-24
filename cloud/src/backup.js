// The nightly copy of the database: accounts, share links, profiles and the rest as one packed JSON file in R2
// (backups/db-<day>.json.gz, the newest 14). Nobody reaches it from outside: share links only serve what stands in the
// shares table, and a player's keys only see u/<id>/. Putting one back: tools/restore-db.mjs, the steps are in the runbook.

/// Not in the copy: what is hours old by then, and the numbers nobody needs back after a loss. The performance rows alone
/// were 55,000 on 23 Dec 2026 with 1,900 more every day, and a Worker has 128 MB for everything at once. Their tables are
/// still made again by a restore (the definitions are in the copy), only empty.
export const NOT_KEPT = ["limits", "codes", "statcache", "perf", "encfail", "errrep", "uv", "upc", "uv_cph", "upc_cph", "uv_ny", "upc_ny", "nights", "unsent"];
const KEEP = 14, PAGE = 500;   // rows of one question: an answer may be 50 MB at most, and a game's picture has up to 27 KB
const BIG = 40e6;                           // packed: the finished file is in memory once
const rowsOf = async (q) => (await q.all()).results || [];
const REAL = "name NOT LIKE 'sqlite_%' AND name NOT LIKE '_cf_%'";

export const backupKey = (day) => `backups/db-${day}.json.gz`;

/// 500 rows after the other go through the packer, so no table has to fit into memory. The file is one JSON object, and every
/// piece of it stands on a line of its own: readBackup below can check it the same way
export async function backupDb(env, nowMs = Date.now()) {
  const made = new Date(nowMs).toISOString(), key = backupKey(made.slice(0, 10));
  const names = (await rowsOf(env.DB.prepare(`SELECT name FROM sqlite_master WHERE type = 'table' AND ${REAL}`))).map((r) => r.name).filter((n) => !NOT_KEPT.includes(n));
  // how the tables are made: some are made outside schema.sql, and a new, empty database needs them all
  const schema = await rowsOf(env.DB.prepare(`SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL AND ${REAL}`));
  const pack = new CompressionStream("gzip"), w = pack.writable.getWriter(), text = new TextEncoder();
  const packed = new Response(pack.readable).arrayBuffer();
  packed.catch(() => { });   // looked at below; broken off earlier it must not count as an error nobody handled
  const put = (s) => w.write(text.encode(s));
  let rows = 0;
  try {
    await put(`{"made":${JSON.stringify(made)},"schema":${JSON.stringify(schema)},"tables":{\n`);
    for (const [i, name] of names.entries()) {
      await put(`${i ? "," : ""}${JSON.stringify(name)}:[\n`);
      let last = Number.MIN_SAFE_INTEGER, n = 0;
      for (;;) {
        const list = await rowsOf(env.DB.prepare(`SELECT rowid AS "_at", * FROM "${name.replace(/"/g, "")}" WHERE rowid > ? ORDER BY rowid LIMIT ${PAGE}`).bind(last));
        if (list.length) last = list[list.length - 1]._at;
        for (const r of list) delete r._at;
        if (list.length) await put(`${n ? "," : ""}${JSON.stringify(list).slice(1, -1)}\n`);
        n += list.length;
        if (list.length < PAGE) break;
      }
      await put("]\n");
      rows += n;
    }
    await put("}}");
    await w.close();
  } catch (e) {
    await w.abort(e).catch(() => { });
    throw e;
  }
  const file = await packed;
  await env.BUCKET.put(key, file, { httpMetadata: { contentType: "application/gzip" } });
  const old = (await env.BUCKET.list({ prefix: "backups/db-" })).objects.map((o) => o.key).sort().slice(0, -KEEP);
  if (old.length) await env.BUCKET.delete(old);
  console.log(`backup: ${key}, ${names.length} tables, ${rows} rows, ${file.byteLength} bytes`);
  return { key, tables: names.length, rows, bytes: file.byteLength, more: file.byteLength > BIG ? `the backup is ${Math.round(file.byteLength / 1e6)} MB packed, at about 100 the night run has no memory left for it` : "" };
}

/// Reads a backup back piece by piece, the way it was written: { made, schema, tables: { name: how many rows }, whole }. Every row is
/// parsed, so a damaged one shows; whole = the file goes on to its end. A backup from before 23 Dec 2026 is one long line
export async function readBackup(packed) {
  const reader = packed.pipeThrough(new DecompressionStream("gzip")).pipeThrough(new TextDecoderStream()).getReader();
  const out = { made: "", schema: [], tables: {}, whole: false };
  let head = true, at = "";
  const line = (s) => {
    if (head) {
      head = false;
      if (!s.endsWith('"tables":{')) {
        const d = JSON.parse(s);
        Object.assign(out, { made: d.made, schema: d.schema || [], whole: true, tables: Object.fromEntries(Object.entries(d.tables || {}).map(([k, v]) => [k, v.length])) });
        return;
      }
      const d = JSON.parse(`${s}}}`);
      out.made = d.made; out.schema = d.schema || [];
      return;
    }
    const t = /^,?("(?:[^"\\]|\\.)*"):\[$/.exec(s);
    if (t && !at) { at = JSON.parse(t[1]); out.tables[at] = 0; }
    else if (s === "]") at = "";
    else if (s === "}}") out.whole = !at;
    else if (s) out.tables[at] += JSON.parse(`[${s.replace(/^,/, "")}]`).length;
  };
  let rest = [];
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    const parts = value.split("\n");
    rest.push(parts[0]);
    for (const p of parts.slice(1)) { line(rest.join("")); rest = [p]; }
  }
  if (rest.join("")) line(rest.join(""));
  return out;
}
