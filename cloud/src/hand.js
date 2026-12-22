// One click from the Echo app into the website, signed in: the app asks for a code (POST /auth/hand, with its own
// sign-in), opens echoclip.link/auth/hand#c=<code>, and that page trades the code for a website session of its own
// (POST /auth/hand/use). The code sits after the "#", so it never reaches a server log or another site; it works
// once and only for 60 seconds, and only its hash is stored. The app's own token never leaves the app.

import { shell } from "./pages.js";
import { noteSigned } from "./webuse.js";

export const HAND_TABLES = [
  "CREATE TABLE IF NOT EXISTS hand_codes (code_hash TEXT PRIMARY KEY, user_id TEXT NOT NULL, until INTEGER NOT NULL)",
];
export const HAND_SECONDS = 60;
const now = () => Math.floor(Date.now() / 1000);

function hex(bytes) {
  const b = new Uint8Array(bytes);
  crypto.getRandomValues(b);
  return [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
}
async function sha256(s) {
  const d = await crypto.subtle.digest("SHA-256", new TextEncoder().encode(s));
  return [...new Uint8Array(d)].map((x) => x.toString(16).padStart(2, "0")).join("");
}
/// only a page of this site, never the sign-in page itself
export function safeNext(want) {
  const w = String(want || "");
  return /^\/(?![\/\\])[\w\-./?=%&@#]*$/.test(w) && !/^\/(signin|auth\/)/.test(w) ? w : "/customize";
}

/// POST /auth/hand (the app, signed in): a fresh code and the address to open
export async function handMake(env, user, origin, next) {
  const code = hex(24);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM hand_codes WHERE until < ?").bind(now()),
    env.DB.prepare("INSERT INTO hand_codes (code_hash, user_id, until) VALUES (?, ?, ?)").bind(await sha256(code), user.id, now() + HAND_SECONDS),
  ]);
  const n = safeNext(next);
  // no "&" in the address: Windows opens links through cmd, which would cut it there
  return { url: `${origin}/auth/hand${n === "/customize" ? "" : `?next=${encodeURIComponent(n)}`}#c=${code}`, seconds: HAND_SECONDS };
}

/// POST /auth/hand/use (the page): the code once, for a new website session ("site_" like a website sign-in)
export async function handUse(env, code) {
  if (!/^[0-9a-f]{48}$/.test(String(code || ""))) return { error: "This link doesn't work. Open it from Echo again.", status: 400 };
  const h = await sha256(code);
  // deleted in the same step it's read: two tabs with the same link can't both get in
  const row = await env.DB.prepare("DELETE FROM hand_codes WHERE code_hash = ? RETURNING user_id, until").bind(h).first();
  if (!row || row.until < now()) return { error: "This link has run out. Open it from Echo again.", status: 410 };
  const token = "site_" + hex(32);
  await env.DB.prepare("INSERT INTO sessions (token_hash, user_id, created, last_seen) VALUES (?, ?, ?, ?)")
    .bind(await sha256(token), row.user_id, now(), now()).run();
  await noteSigned(env, row.user_id, "echo");
  return { token };
}

/// GET /auth/hand: a short page; hand.js does the rest
export function handPage() {
  return shell("Signing in", `<div class="card"><h1 id="hd-h">Signing you in…</h1><p id="hd-p">One moment.</p>
<div class="acts" id="hd-acts" hidden><a class="btn p" href="/signin?next=%2Fcustomize">Sign in with your email</a></div></div>`, { script: "/hand.js" });
}
