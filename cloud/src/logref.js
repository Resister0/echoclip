// Who sent a log (9 Dec 2026). A log sent with "Send log" from an Echo signed in to Echo Cloud keeps the account id in
// its private metadata (shown on the admin page's log list) and starts with a support reference: 8 letters made from
// the account id with a server secret, the same on all of that person's logs, so a log posted in public can be matched
// to its account on the admin page and nowhere else. The log's own text never holds the name, email or id.

/// "K7QM-2XPA" for an account id
export async function logRef(env, uid) {
  const key = await crypto.subtle.importKey("raw", new TextEncoder().encode(String(env.ADMIN_KEY || "echo-log-ref")), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const b = new Uint8Array(await crypto.subtle.sign("HMAC", key, new TextEncoder().encode("logref:" + uid)));
  const abc = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  const c = [...b.slice(0, 8)].map((x) => abc[x % 32]).join("");
  return `${c.slice(0, 4)}-${c.slice(4)}`;
}

/// the log's text and metadata for its sender: `user` is the signed-in account or null
export async function logSender(env, user, text) {
  if (!user) return { text, meta: {} };
  const u = String(user.id).slice(0, 64), r = await logRef(env, u);
  return { text: `Echo ref: ${r}\n${text}`, meta: { u, r } };
}

/// logs older than `days` go; how many went. Every page of the list: it's in key order, not by age, so only the first
/// 1000 were ever looked at and older logs past them stayed longer than the privacy page's 14 days (15 Dec 2026)
export async function dropOldLogs(bucket, days, t, pages = 50) {
  let cursor, n = 0;
  for (let p = 0; p < pages; p++) {
    const l = await bucket.list({ prefix: "logs/", limit: 1000, ...(cursor ? { cursor } : {}) });
    const old = l.objects.filter((o) => t - Math.floor(new Date(o.uploaded).getTime() / 1000) > days * 86400).map((o) => o.key);
    if (old.length) await bucket.delete(old);
    n += old.length;
    if (!l.truncated) break;
    cursor = l.cursor;
  }
  return n;
}
