// Makes the SQL that puts a nightly backup (backups/db-<day>.json.gz in R2) back into the database. It writes a file and
// touches nothing itself. When and how: the runbook, section 3.
//   node tools/restore-db.mjs <backup.json.gz> [out.sql] [--only table,table] [--replace]
// Rows that are there stay as they are; --replace writes the backup's row over them.
import { gunzipSync } from "node:zlib";
import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

/// counters, sign-in codes and the admin page's ready-made tables: hours old by then, and made again by themselves
export const LEFT_OUT = ["limits", "codes", "statcache"];
/// D1 takes 100 KB a statement
const MOST = 90000;

const name = (x) => `"${String(x).replace(/"/g, '""')}"`;
export function value(v) {
  if (v === null || v === undefined) return "NULL";
  if (typeof v === "number") return Number.isFinite(v) ? String(v) : "NULL";
  if (typeof v === "boolean") return v ? "1" : "0";
  if (typeof v === "object") throw new Error("a value that isn't text or a number: the backup can't hold it whole");
  // a zero byte ends the text for SQLite's reader
  return String(v).split("\0").map((t) => `'${t.replace(/'/g, "''")}'`).join(" || char(0) || ");
}

/// dump = the backup's JSON; the statements, one string each
export function statements(dump, { only = [], replace = false } = {}) {
  if (!dump || !dump.tables) throw new Error("this isn't a backup of the database");
  const wrong = only.filter((t) => !dump.tables[t]);
  if (wrong.length) throw new Error(`not in this backup: ${wrong.join(", ")}`);
  // the tables themselves (backups since 23 Dec 2026 have them), then the rows, then the indexes
  const made = (type) => (only.length ? [] : dump.schema || []).filter((x) => x.type === type)
    .map((x) => `${x.sql.replace(/^(\s*CREATE (?:UNIQUE )?(?:TABLE|INDEX)) (?!IF NOT EXISTS)/i, "$1 IF NOT EXISTS ")};`);
  const out = made("table");
  for (const [table, rows] of Object.entries(dump.tables)) {
    if (only.length ? !only.includes(table) : LEFT_OUT.includes(table)) continue;
    let head = "", list = [], size = 0;
    const flush = () => { if (list.length) out.push(`${head}\n${list.join(",\n")};`); list = []; size = 0; };
    for (const r of rows) {
      const h = `INSERT OR ${replace ? "REPLACE" : "IGNORE"} INTO ${name(table)} (${Object.keys(r).map(name).join(", ")}) VALUES`;
      const row = `(${Object.values(r).map(value).join(", ")})`, bytes = Buffer.byteLength(row) + 2;
      if (h !== head || size + bytes > MOST) { flush(); head = h; }
      list.push(row); size += bytes;
    }
    flush();
  }
  return out.concat(made("index"));
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2), at = args.indexOf("--only");
  const only = at >= 0 ? args.splice(at, 2)[1].split(",") : [], replace = args.includes("--replace");
  const [from, to = "restore.sql"] = args.filter((a) => !a.startsWith("--"));
  if (!from) { console.log("node tools/restore-db.mjs <backup.json.gz> [out.sql] [--only table,table] [--replace]"); process.exit(2); }
  const dump = JSON.parse(gunzipSync(readFileSync(from)).toString("utf8")), sql = statements(dump, { only, replace });
  writeFileSync(to, sql.join("\n") + "\n", { mode: 0o600 });
  const long = sql.filter((q) => Buffer.byteLength(q) > 100000).map((q) => q.slice(0, 60).replace(/\s+/g, " "));
  if (long.length) console.log(`TOO LONG for D1 (100 KB a statement), take these out and put them in by hand:\n  ${long.join("\n  ")}`);
  console.log(`backup of ${dump.made}: ${sql.length} statements in ${to}`);
  for (const [t, r] of Object.entries(dump.tables)) if (r.length && (!only.length || only.includes(t))) console.log(`  ${t}: ${r.length}${!only.length && LEFT_OUT.includes(t) ? " (left out)" : ""}`);
  console.log("It holds email addresses: delete both files afterwards.");
}
