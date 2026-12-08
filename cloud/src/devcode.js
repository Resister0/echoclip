// The Dev channel's code (8 Dec 2026): testers type it in Settings > Update channel > Dev. It was only the Worker secret
// DEV_CODE (a change = wrangler secret put + deploy); now the admin page sets it (Apps & versions > Dev build code) and
// it lives in the devcode table, with DEV_CODE as the fallback while the table is empty. An Echo that asks for dev
// builds with a code that isn't right any more is told to go back to Stable (channel_reset in the update answer).

export const DEVCODE_TABLES = ["CREATE TABLE IF NOT EXISTS devcode (id INTEGER PRIMARY KEY CHECK (id = 1), code TEXT NOT NULL, at INTEGER NOT NULL)"];
const SHAPE = /^[A-Za-z0-9_-]{6,40}$/;
export const validDevCode = (c) => typeof c === "string" && SHAPE.test(c);

/// constant-time compare; a code shorter than 6 never matches (no code set = nobody gets dev builds)
export function sameSecret(got, want) {
  got = String(got || ""); want = String(want || "");
  if (want.length < 6 || got.length !== want.length) return false;
  let diff = 0;
  for (let i = 0; i < want.length; i++) diff |= want.charCodeAt(i) ^ got.charCodeAt(i);
  return diff === 0;
}

// read once a minute per Worker, like the switches: a new code works everywhere within a minute
let cache = { at: 0, row: null };
const made = new WeakSet();
async function ensure(env) {
  if (made.has(env.DB)) return;
  await env.DB.batch(DEVCODE_TABLES.map((q) => env.DB.prepare(q)));
  made.add(env.DB);
}
async function stored(env, nowMs) {
  if (nowMs - cache.at < 60000) return cache.row;
  try {
    await ensure(env);
    cache = { at: nowMs, row: await env.DB.prepare("SELECT code, at FROM devcode WHERE id = 1").first() };
  } catch (e) {
    console.log("devcode: read failed", e && e.message);
  }
  return cache.row;
}

/// the code testers need now: the admin page's, else the DEV_CODE secret ("" = none)
export async function devCode(env, nowMs = Date.now()) {
  const row = env.DB ? await stored(env, nowMs) : null;
  return (row && row.code) || String(env.DEV_CODE || "");
}

/// the channel an update check may use: "beta" for anyone who asks, "dev" only with the right code, else "stable".
/// reset = it asked for dev with a code that isn't right (Echo 2.0.48+ then moves itself back to Stable)
export async function channelFor(req, url, env) {
  const ch = String(url.searchParams.get("ch") || "").toLowerCase();
  if (ch === "beta") return { ch: "beta", reset: false };
  if (ch === "dev") {
    const ok = sameSecret(req.headers.get("x-echo-code"), await devCode(env));
    return { ch: ok ? "dev" : "stable", reset: !ok };
  }
  return { ch: "stable", reset: false };
}

/// admin page: GET = the code now and where it comes from, POST {code} = a new code (old codes stop working at once
/// here, in every Worker within a minute; testers with the old one go back to Stable at their next update check)
export function devCodeRoutes({ adminDenied, body, json, fail }) {
  const show = async (env) => {
    const row = env.DB ? await stored(env, Date.now()) : null;
    const from = row && row.code ? "admin" : env.DEV_CODE ? "secret" : "none";
    return json({ code: await devCode(env), from, at: (row && row.at) || 0 });
  };
  return {
    "GET /admin/devcode": async (req, env) => (await adminDenied(req, env)) || show(env),
    "POST /admin/devcode": async (req, env) => {
      const no = await adminDenied(req, env);
      if (no) return no;
      const b = await body(req);
      const code = String((b && b.code) || "").trim();
      if (!validDevCode(code)) return fail("The code is 6 to 40 letters, digits, - or _");
      await ensure(env);
      await env.DB.prepare("INSERT INTO devcode (id, code, at) VALUES (1, ?, ?) ON CONFLICT(id) DO UPDATE SET code = excluded.code, at = excluded.at")
        .bind(code, Math.floor(Date.now() / 1000)).run();
      cache = { at: 0, row: null };
      return show(env);
    },
  };
}
