// Which page a visit counts for (POST /hit in index.js, shown on the admin page under Website). A page that isn't on the list
// counts as "other", so a new page needs its line here; the test compares the list with the files in site/.

export const SITE_PAGES = new Set([
  "/", "/download", "/vs-medal", "/pricing", "/changelog", "/privacy", "/terms", "/code-signing", "/clip-games-on-linux", "/medalencoder-exe",
  "/low-end-pc", "/linux", "/medal-alternative", "/vs-steelseries-moments", "/compare", "/vs-obs", "/amd-adrenalin-alternative",
  "/nvidia-app-alternative", "/outplayed-alternative", "/xbox-game-bar-alternative", "/medal-on-linux", "/shadowplay-on-linux", "/steam-recording",
  "/guidelines", "/clips", "/features", "/help", "/guides", "/help/black-or-frozen", "/help/clip-stutters", "/help/game-name",
  "/help/key-does-nothing", "/help/new-pc", "/help/no-sound", "/help/upload-or-link", "/help/voice-twice", "/help/where-are-my-clips",
  "/help/windows-protected-your-pc", "/guides/apex-legends", "/guides/clip-on-pc", "/guides/clips-for-tiktok", "/guides/counter-strike-2",
  "/guides/discord-without-nitro", "/guides/fortnite", "/guides/game-and-voice-apart", "/guides/genshin-impact", "/guides/gta-5-fivem",
  "/guides/league-of-legends", "/guides/minecraft", "/guides/overwatch-2", "/guides/roblox", "/guides/rocket-league",
  "/guides/star-wars-battlefront-2", "/guides/valorant", "/invite", "/change-plan", "/customize", "/links", "/settings", "/signin", "/status", "/guides/dota-2",
]);
/// left out on purpose: staff pages and the error page
export const NOT_COUNTED = ["/admin", "/mod", "/staff", "/404"];
/// the site's languages: /de/pricing counts as /pricing
const LANGS = /^\/(cs|da|de|es|fo|fr|hu|it|ja|lt|lv|nl|no|pl|pt|ro|ru|sv|tr|uk|vi)(?=\/|$)/;
/// Buttons that are counted. "store" = the "Get it from Microsoft" badge, "invite" = Copy link on the invite page
export const SITE_CLICKS = new Set(["plans", "storage", "features", "discord", "changelog", "github", "download", "store", "invite"]);

/// Which of our own links brought somebody to the download page (?via=...): a clip's page, the card in Discord, an album, an invite, a link
/// that is gone, a profile, the link somebody sent from a phone to their PC. Only these words, so nobody can fill the table
export const VIA = new Set(["clip", "card", "album", "invite", "gone", "profile", "phone"]);

/// The page's name in the counts. /i/<code> is somebody's invite: it counts as "/i", the code is never kept.
export function pageOf(path) {
  let p = String(path || "/").split(/[?#]/)[0].replace(/\.html$/, "").replace(/\/+$/, "").replace(LANGS, "") || "/";
  if (p === "/index") p = "/";
  if (/^\/i\/[^/]+$/.test(p)) return "/i";
  return SITE_PAGES.has(p) ? p : "other";
}
