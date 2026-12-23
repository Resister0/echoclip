// Saving the name, @name, bio and colour of a profile: a new row the first time, the same row after that.
// The checks before it (reserved, taken, the word list) are profileSave's in index.js. Between a check and the save
// somebody else can take the @name, or the same person saves in a second tab; the table then refuses, and that is an
// answer for the person and not an error of the server (22 Dec 2026).

/// old = the row as it is, null = none yet. -> true, or false when somebody else has the @name by now
export async function writeProfile(env, userId, old, { handle, name, bio, color }, t) {
  // the first save twice at once: the second one finds the row there and changes it
  const put = env.DB.prepare(`INSERT INTO profiles (user_id, handle, name, bio, color, avatar, created, updated, fshow) VALUES (?, ?, ?, ?, ?, 0, ?, ?, 1)
    ON CONFLICT (user_id) DO UPDATE SET handle = excluded.handle, name = excluded.name, bio = excluded.bio, color = excluded.color, updated = excluded.updated`).bind(userId, handle, name, bio, color, t, t);
  try {
    // reports follow somebody who changes their @name
    if (old && old.handle !== handle) await env.DB.batch([put, env.DB.prepare("UPDATE reports SET target = ? WHERE kind = 'u' AND target = ?").bind(handle, old.handle)]);
    else await put.run();
    return true;
  } catch (e) {
    if (/unique/i.test(String(e && e.message))) return false;
    throw e;
  }
}
