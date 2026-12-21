// "What's new" for somebody on Beta or Dev: which updates they skipped. The releases table only knows Stable versions,
// so the notes of beta / dev builds are kept here, one row per build. Until 20 Dec 2026 /changes didn't read a number
// like 2.0.59-beta.4 and answered with the whole list: "+ 60 more updates included".

const TABLE = "CREATE TABLE IF NOT EXISTS prerel (version TEXT PRIMARY KEY, channel TEXT NOT NULL, notes TEXT NOT NULL, at INTEGER NOT NULL)";
const VERSION = /^\d+\.\d+\.\d+(?:-(beta|dev)\.\d+)?$/;
/// what a channel gets: its own builds and the calmer channel's
const WITH = { beta: ["beta"], dev: ["dev", "beta"] };
const label = (v) => (VERSION.exec(v) || [])[1] || "";
const core = (v) => v.split("-")[0];

/// the version in an address: { v } = fine ("" = none asked for), { bad } = there is one, but it isn't a version
export function asked(text) {
  const v = String(text || "").trim().replace(/^v/, "");
  return !v || VERSION.test(v) ? { v } : { bad: true };
}

/// a pushed release as a row; null for a Stable, or one without a text
function rowOf(r) {
  const version = String((r && r.name) || "").replace(/^Echo /, ""), channel = label(version);
  const notes = ((String((r && r.body) || "").match(/Built from: (.*)/) || [])[1] || "").trim();
  return channel && notes ? { version, channel, notes, at: Math.floor(Date.parse(r.published_at || "") / 1000) || 0 } : null;
}

/// Keeps the notes of beta / dev builds. `rels` = what /release/push stores: the new build and the one it replaces.
export async function keepBuilds(env, rels) {
  try {
    await env.DB.prepare(TABLE).run();
    for (const r of rels.map(rowOf).filter(Boolean))
      await env.DB.prepare("INSERT OR REPLACE INTO prerel (version, channel, notes, at) VALUES (?, ?, ?, ?)").bind(r.version, r.channel, r.notes, r.at).run();
  } catch (e) { console.log("release: the notes weren't kept", e && e.message); }
}

/// The skipped updates, newest first: the Stable ones in `list` (already newer than `since`) and, for somebody on or going
/// to Beta / Dev, those builds too. `to` = the version on offer (Echo 2.0.59+), `now` = the newest build of each channel.
/// The betas of a Stable that is out are left out: its own text has all of it.
export async function withBuilds(env, { since, to, list, latest, now, newer }) {
  const chans = WITH[label(to) || (to ? "" : label(since))];
  let out = list;
  if (chans) {
    let kept = [];
    try { kept = ((await env.DB.prepare("SELECT version, channel, notes, at FROM prerel ORDER BY at DESC LIMIT 100").all()).results) || []; } catch { /* no build kept yet */ }
    const rows = new Map([...kept, ...now.map(rowOf).filter(Boolean)].map((r) => [r.version, r]));
    out = [...list, ...[...rows.values()].filter((r) => chans.includes(r.channel) && !r.notes.startsWith("#") && newer(r.version, since)
      && (!latest || newer(core(r.version), latest))).map(({ version, notes, at }) => ({ version, notes, at }))];
    out.sort((a, b) => (newer(a.version, b.version) ? -1 : newer(b.version, a.version) ? 1 : 0));
  }
  return to ? out.filter((x) => !newer(x.version, to)) : out;
}
