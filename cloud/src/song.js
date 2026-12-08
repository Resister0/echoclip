// A song on a profile page (3 Dec 2026). Everyone can link one from Spotify, SoundCloud or YouTube; Echo Premium can upload
// an MP3 or WAV instead. Nothing plays and nothing loads from those sites until a visitor presses play: browsers block sound
// that starts by itself, and the other site only sees a visitor who asked for the song.

/// the only sites the profile page may load a player from (its frame-src)
export const SONG_FRAMES = "https://open.spotify.com https://w.soundcloud.com https://www.youtube-nocookie.com";
const SITES = { spotify: "Spotify", soundcloud: "SoundCloud", youtube: "YouTube" };
// soundcloud.com pages that aren't someone's song
const SC_NOT = new Set(["you", "discover", "stream", "search", "upload", "charts", "pages", "settings", "messages", "notifications"]);

/// a pasted address as { site, id }, or null. Only the id is kept, so no other address can ride along.
export function songLink(raw) {
  let u;
  try { u = new URL(String(raw || "").trim()); } catch { return null; }
  if (u.protocol !== "https:" && u.protocol !== "http:") return null;
  const host = u.hostname.toLowerCase().replace(/^(www|m)\./, ""), parts = u.pathname.split("/").filter(Boolean);
  if (host === "open.spotify.com") {
    const i = parts.findIndex((x) => ["track", "album", "playlist", "episode"].includes(x));
    return i >= 0 && /^[A-Za-z0-9]{22}$/.test(parts[i + 1] || "") ? { site: "spotify", id: `${parts[i]}/${parts[i + 1]}` } : null;
  }
  if (host === "soundcloud.com") {
    const ok = parts.every((x) => /^[A-Za-z0-9_-]{1,80}$/.test(x));
    const song = parts.length === 2 || (parts.length === 3 && parts[1] === "sets");
    return ok && song && !SC_NOT.has(parts[0].toLowerCase()) ? { site: "soundcloud", id: parts.join("/") } : null;
  }
  let yt = "";
  if (host === "youtu.be") yt = parts[0] || "";
  else if (host === "youtube.com" || host === "music.youtube.com") yt = parts[0] === "watch" ? u.searchParams.get("v") || "" : ["shorts", "embed", "live"].includes(parts[0]) ? parts[1] || "" : "";
  return /^[A-Za-z0-9_-]{11}$/.test(yt) ? { site: "youtube", id: yt } : null;
}

/// a kept song as { site, id, title }; site and id are "" when there's only a name (for an uploaded song). null = none.
export function songOf(x) {
  if (!x || typeof x !== "object") return null;
  const title = String(x.title || "").slice(0, 60), back = SITES[x.site] ? songLink(linkOf(x)) : null;
  if (back && back.id === x.id) return { site: x.site, id: x.id, title };
  return title ? { site: "", id: "", title } : null;
}

/// the address to show in the Customise page's box
export function linkOf(s) {
  if (s.site === "spotify") return `https://open.spotify.com/${s.id}`;
  if (s.site === "soundcloud") return `https://soundcloud.com/${s.id}`;
  return `https://youtu.be/${s.id}`;
}

/// the player that loads after a press: its address and height (0 = a 16:9 video)
export function songFrame(s) {
  if (s.site === "spotify") return { src: `https://open.spotify.com/embed/${s.id}?theme=0`, h: /^(track|episode)\//.test(s.id) ? 80 : 152 };
  if (s.site === "soundcloud") return { src: `https://w.soundcloud.com/player/?url=${encodeURIComponent(`https://soundcloud.com/${s.id}`)}&auto_play=true&visual=false&show_comments=false&hide_related=true&show_teaser=false`, h: s.id.includes("/sets/") ? 300 : 120 };
  return { src: `https://www.youtube-nocookie.com/embed/${s.id}?autoplay=1&rel=0`, h: 0 };
}

const PLAY = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8.7 5.5v13l11-6.5z"/></svg>`;
/// the song's row on the profile page: an uploaded file (Premium) wins over a link. "" without a song.
/// file = "/u/<name>/song?v=3" or ""
export function songHtml(song, file, esc) {
  const s = songOf(song), title = s ? s.title : "";
  if (!file && !(s && s.site)) return "";
  const data = file ? `data-file="${esc(file)}"` : (() => { const f = songFrame(s); return `data-frame="${esc(f.src)}" data-h="${f.h}"`; })();
  const name = file ? title || "My song" : title || `A song on ${SITES[s.site]}`;
  return `<div class="song" ${data}><button type="button" class="song__b" aria-label="Play ${esc(name)}">${PLAY}</button><span><b>${esc(name)}</b><small>${file ? "Press play to listen" : `${SITES[s.site]} · loads when you press play`}</small></span></div>`;
}

export const SONG_CSS = `.song{display:flex;align-items:center;gap:14px;margin:28px 32px 0;max-width:520px;padding:10px 16px 10px 10px;border:1px solid #ffffff1c;border-radius:14px;background:#131316d9}
.song__b{flex:none;width:44px;height:44px;border-radius:50%;border:0;background:var(--pc);color:var(--pc-ink);display:grid;place-items:center;cursor:pointer;transition:transform .15s}
.song__b:hover{transform:scale(1.06)}.song__b:active{transform:scale(.96)}.song__b svg{width:20px;height:20px;fill:currentColor}
.song span{min-width:0}.song b{display:block;font-weight:500;font-size:15px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.song small{color:#a0a0ab;font-size:12.5px}
.song.on{display:block;padding:0;border:0;background:none;max-width:520px}.song iframe{display:block;width:100%;border:0;border-radius:12px}.song audio{width:100%;display:block;margin-top:8px}.song.on>b{padding:0 4px}
@media(max-width:640px){.song{margin:14px 8px 0}}`;
