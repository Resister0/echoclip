// Switches (7 Dec 2026): the server turns things in Echo on or off without a new version. Echo keeps the update
// answer's "flags" list (since 2.0.34). A plain name turns something ON (a game that needs its maker's OK);
// "off:<feature>" turns a feature OFF in every version, "off:<feature>@<version>" only in that version. The list is
// FLAGS in wrangler.toml (changes with a deploy) plus the switches table, which the admin page changes at once.

const NAME = /^(off:)?[a-z0-9_-]{1,40}(@[0-9][0-9a-z.+-]{0,30})?$/;
export const SWITCH_TABLES = ["CREATE TABLE IF NOT EXISTS switches (name TEXT PRIMARY KEY, at INTEGER NOT NULL, note TEXT)"];
export const validSwitch = (n) => typeof n === "string" && NAME.test(n);

/// the flags one Echo version gets: "@<version>" names only for that version, sent without the "@..."
export function pickFlags(names, version) {
  const out = new Set();
  for (const raw of names) {
    const n = String(raw || "").trim();
    if (!validSwitch(n)) continue;
    const at = n.indexOf("@");
    if (at < 0) out.add(n);
    else if (n.slice(at + 1) === String(version)) out.add(n.slice(0, at));
  }
  return [...out].sort();
}

// read once a minute per Worker, not on every update check
let cache = { at: 0, names: [] };
const made = new WeakSet();
async function ensure(env) {
  if (made.has(env.DB)) return;
  await env.DB.batch(SWITCH_TABLES.map((q) => env.DB.prepare(q)));
  made.add(env.DB);
}
async function tableNames(env, nowMs) {
  if (nowMs - cache.at < 60000) return cache.names;
  try {
    await ensure(env);
    const rows = (await env.DB.prepare("SELECT name FROM switches").all()).results || [];
    cache = { at: nowMs, names: rows.map((r) => r.name) };
  } catch (e) {
    console.log("switches: read failed", e && e.message);
  }
  return cache.names;
}

/// the "flags" for this Echo version: FLAGS + the switches table
export async function flagsFor(env, version, nowMs = Date.now()) {
  const fixed = String(env.FLAGS || "").split(",");
  const all = pickFlags([...fixed, ...(await tableNames(env, nowMs))], version);
  // what testers get is the website's own business, no Echo needs to hear of it
  return version ? all.filter((n) => !/^(off:)?tester_/.test(n)) : all;
}

/// is a part of the website or the server itself switched off? "invites" = the switch off:invites
export async function isOff(env, feature, nowMs = Date.now()) {
  return (await flagsFor(env, "", nowMs)).includes(`off:${feature}`);
}

/// is something on that is off until its switch is set? "tester_links" = the switch tester_links
export async function isOn(env, feature, nowMs = Date.now()) {
  return (await flagsFor(env, "", nowMs)).includes(feature);
}

/// admin page: GET lists the switches, POST {name, on, note} turns one on or off (takes effect within a minute)
export function switchRoutes({ adminDenied, body, json, fail }) {
  const list = async (env) => {
    await ensure(env);
    const rows = (await env.DB.prepare("SELECT name, at, note FROM switches ORDER BY name").all()).results || [];
    return json({ switches: rows, fixed: String(env.FLAGS || "").split(",").map((x) => x.trim()).filter(Boolean) });
  };
  return {
    "GET /admin/switches": async (req, env) => (await adminDenied(req, env)) || list(env),
    "POST /admin/switches": async (req, env) => {
      const no = await adminDenied(req, env);
      if (no) return no;
      const b = await body(req);
      const name = String((b && b.name) || "").trim();
      if (!validSwitch(name)) return fail("A switch is a-z, 0-9, _ or -, up to 40 signs, optionally off: in front and @<version> after");
      await ensure(env);
      if (b.on) {
        const note = String(b.note || "").replace(/[\u0000-\u001f]/g, " ").slice(0, 200);
        await env.DB.prepare("INSERT INTO switches (name, at, note) VALUES (?, ?, ?) ON CONFLICT(name) DO UPDATE SET at = excluded.at, note = excluded.note")
          .bind(name, Math.floor(Date.now() / 1000), note).run();
      } else {
        await env.DB.prepare("DELETE FROM switches WHERE name = ?").bind(name).run();
      }
      cache = { at: 0, names: [] };
      return list(env);
    },
  };
}
