// One game, one name. A clip's game comes from its folder in Echo or from what its owner typed, and a Windows folder can't have
// : * ? " < > | in its name: "SCP Secret Laboratory" and "SCP: Secret Laboratory" stood next to each other as two games (24 Dec 2026).
// Two names are the same game when their letters and digits are the same. The name most clips have counts; when it's even, the one with
// more signs, which somebody can only have typed because the game is called that.
const rows = async (q) => (await q.all()).results || [];

/// what's left of a name to compare it by; "" when it has no letter or digit
export const sameKey = (name) => String(name || "").normalize("NFKD").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/// [{ game, n }] of one game -> the name it gets
export const bestName = (list) => [...list].sort((a, b) => b.n - a.n || b.game.length - a.game.length || (a.game < b.game ? -1 : 1))[0]?.game || "";

const names = (env, but = "") => rows(env.DB.prepare("SELECT game, COUNT(*) AS n FROM shares WHERE public = 1 AND game IS NOT NULL AND game != '' AND id != ? GROUP BY game").bind(but));

/// How the other public clips write this game, "" = nobody has it. `but` = the clip that is being changed: its own old name doesn't count, or
/// the only one with a game couldn't correct it
export async function knownGame(env, game, but = "") {
  const key = sameKey(game);
  return key ? bestName((await names(env, but)).filter((g) => sameKey(g.game) === key)) : "";
}

/// The game a page is asked for: a link with a spelling nobody has any more opens the game as it's written now
export async function pageGame(env, game) {
  if (!game || (await env.DB.prepare("SELECT 1 AS x FROM shares WHERE public = 1 AND game = ? LIMIT 1").bind(game).first())) return game;
  return (await knownGame(env, game)) || game;
}

/// Every night: games that stand there under two names get one. Returns how many names went.
export async function oneNameEach(env) {
  const by = new Map(), save = [];
  for (const g of await names(env)) { const k = sameKey(g.game); if (k) by.set(k, [...(by.get(k) || []), g]); }
  for (const list of by.values()) {
    if (list.length < 2) continue;
    const to = bestName(list);
    for (const g of list) if (g.game !== to) save.push(env.DB.prepare("UPDATE shares SET game = ? WHERE public = 1 AND game = ?").bind(to, g.game));
  }
  for (let i = 0; i < save.length; i += 50) await env.DB.batch(save.slice(i, i + 50));
  return save.length;
}
