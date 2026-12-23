// The second line of a share link's card in Discord (oEmbed author_name / author_url): who clipped it, the game and
// how long it is - "will (@will) · Minecraft · 0:13". The top line only says what Echo is (shareOembed in index.js).
import { folderGame } from "./cliptext.js";

/// m:ss, or h:mm:ss from an hour; "" without a length
export function clipLength(secs) {
  const t = Math.round(Number(secs) || 0);
  if (t <= 0) return "";
  const h = Math.floor(t / 3600), m = Math.floor((t % 3600) / 60), s = String(t % 60).padStart(2, "0");
  return h ? `${h}:${String(m).padStart(2, "0")}:${s}` : `${m}:${s}`;
}

/// "120 fps" for the cards, only when it's more than the usual 60: that's the one people ask about. A rate that isn't a real
/// one (117, a game that didn't keep up) isn't said either
export const fastFps = (n) => ([90, 100, 120, 144, 165, 180, 200, 240, 360].includes(Number(n)) ? `${n} fps` : "");

/// {author_name, author_url} for the card
/// No profile: "Clipped with Echo" leads. The game is left out when the title starts with it already (Echo's own
/// names do: "Fwd Assault 2026-12-20 23-23-03").
export function shareByline(row, prof, origin, id, title = "") {
  const who = prof ? `${prof.name || prof.handle} (@${prof.handle})` : "Clipped with Echo";
  const game = row.game ?? folderGame(row.key);
  const named = game && String(title).toLowerCase().startsWith(String(game).toLowerCase());
  const parts = [who, named ? "" : game, clipLength(row.dur), fastFps(row.fps)].filter(Boolean);
  return {
    author_name: parts.join(" · ").slice(0, 256),
    author_url: prof ? `${origin}/u/${prof.handle}` : `${origin}/s/${id}`,
  };
}
