// A song on a profile page (3 Dec 2026). Everyone can link one from Spotify, SoundCloud or YouTube; Echo Premium can upload
// an MP3 or WAV instead. Since 21 Dec 2026 it plays by itself when the page opens (profile.js), unless the visitor turned
// that off in Settings: then nothing loads from those sites until they press play. Spotify always waits for a press (its
// player can't be started or turned down from the page).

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

// the knob is the clip player's ring (index.js .epknob) in the page's colour, so both players match (21 Dec 2026)
// the player is see-through like the buttons and menus on the page, so the theme and the background show in it (21 Dec 2026)
export const SONG_CSS = `.song{-webkit-user-select:none;user-select:none;display:flex;align-items:center;gap:14px;margin:28px 32px 0;max-width:520px;padding:10px 16px 10px 10px;border:1px solid #ffffff14;border-radius:14px;background:linear-gradient(#ffffff0d,#ffffff0d),#0a0a0c33;-webkit-backdrop-filter:blur(14px) saturate(1.3);backdrop-filter:blur(14px) saturate(1.3)}
.song__b{flex:none;width:44px;height:44px;border-radius:50%;border:0;background:var(--pt,var(--pc));background:color-mix(in oklab,var(--pt,var(--pc)) 58%,#141417);color:#fff;display:grid;place-items:center;cursor:pointer;transition:transform .15s,background-color .15s ease}
.song__b:hover{transform:scale(1.06);background:color-mix(in oklab,var(--pt,var(--pc)) 78%,#141417)}.song__b:active{transform:scale(.96)}/* the clip's play button's icon: filled with a round edge, so it reads as big as that one (21 Dec 2026: the full-colour button was loud, the icon small) */.song__b svg{width:22px;height:22px;fill:currentColor;stroke:currentColor;stroke-width:2;stroke-linejoin:round}
.song span{min-width:0}.song b{display:block;font-weight:500;font-size:15px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.song small{color:#a0a0ab;font-size:12.5px}
.song.on{display:block;padding:0;border:0;background:none;max-width:520px}.song__top{display:flex;align-items:center;justify-content:space-between;gap:12px;margin-bottom:8px;padding:0 4px}.song__top b{min-width:0}
.song__mid{flex:1;min-width:0}.song__name{display:flex;align-items:baseline;gap:10px}.song__name>b{flex:1;min-width:0}
.song__time{flex:none;font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px;font-weight:600;font-variant-numeric:tabular-nums;color:#f5f5f7;white-space:nowrap}.song__time b{display:inline;font:inherit}.song__time i,.song__time span{font-style:normal;color:#ffffff80;font-weight:400}
.song__tl{position:relative;display:flex;align-items:center;height:16px;margin-top:3px;cursor:pointer;touch-action:none;outline:none}
.song__track{position:relative;width:100%;height:5px;border-radius:6px;background:#ffffff26;overflow:hidden;transition:height .12s}.song__tl:hover .song__track,.song__tl.held .song__track{height:8px}
.song__track i{position:absolute;inset:0;transform-origin:0 50%;transform:scaleX(0);background:var(--pt,var(--pc))}
.song__knob{position:absolute;top:50%;left:0;width:16px;height:16px;margin:-8px 0 0 -8px;box-sizing:border-box;border-radius:50%;background:#151518;border:2.5px solid var(--pt,var(--pc));box-shadow:0 2px 6px #0007;transform:scale(0);transition:transform .15s ease,box-shadow .15s ease}.song__tl.held .song__knob{box-shadow:0 0 0 5px color-mix(in srgb,var(--pt,var(--pc)) 20%,transparent),0 2px 6px #0007}
.song__tl:hover .song__knob,.song__tl.held .song__knob,.song__tl:focus-visible .song__knob{transform:scale(1)}
.song__vol{flex:none;display:flex;align-items:center;gap:2px;padding-right:8px;border-radius:10px;transition:background .15s;-webkit-user-select:none;user-select:none}.song__vol:hover{background:#ffffff14}
.song__lbl{height:32px;min-width:44px;padding:0 6px;border:0;border-radius:10px;background:none;color:#ffffffb3;font:inherit;font-size:11px;font-weight:600;letter-spacing:1.4px;text-transform:uppercase;cursor:pointer;transition:background .15s,color .15s}.song__lbl:hover{color:#fff}
.song__tk{position:relative;display:flex;align-items:center;height:28px;padding:0 2px;cursor:pointer;touch-action:none;outline:none;border-radius:6px}.song__tk:focus-visible{box-shadow:0 0 0 2px var(--pt,var(--pc))}
.song__tk svg{display:block;overflow:visible}.song__tk path{fill:#ffffff2e;transition:fill .12s}.song__tk:hover path{fill:#ffffff42}.song__tk path.on{fill:#ffffffeb}
.song__tip{position:absolute;left:50%;bottom:27px;transform:translateX(-50%);background:#16161ae6;border:1px solid #26262c;border-radius:6px;padding:2px 7px;font-family:"JetBrains Mono",ui-monospace,monospace;font-size:12.5px;font-weight:600;font-variant-numeric:tabular-nums;white-space:nowrap;opacity:0;pointer-events:none;transition:opacity .12s}.song__tk:hover .song__tip,.song__tk:focus-visible .song__tip{opacity:1}
@media(max-width:640px){.song{margin:14px 8px 0}.song__lbl{display:none}}`;
