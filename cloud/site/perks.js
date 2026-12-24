// What every paid plan has: [icon, name, text, the page where it's set up, how to switch it on]. Shown after paying (src/thanks.js) and after a
// change of plan (changeplan.js). The words are the pricing page's own, so nothing here can promise something else (test/perks.test.mjs).
const I = {
  link: "M10 14a4 4 0 0 0 5.66 0l3-3a4 4 0 0 0-5.66-5.66l-1 1 M14 10a4 4 0 0 0-5.66 0l-3 3a4 4 0 0 0 5.66 5.66l1-1",
  lock: "M6.5 11h11A1.5 1.5 0 0 1 19 12.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19.5v-7A1.5 1.5 0 0 1 6.5 11z M8 11V7.5a4 4 0 0 1 8 0V11",
  image: "M5 4h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z M3 15l5-5 4 4 3-3 6 6",
  music: "M9 18V5l12-2v13 M6 15a3 3 0 1 0 0 6a3 3 0 1 0 0-6z M18 13a3 3 0 1 0 0 6a3 3 0 1 0 0-6z",
  gem: "M7 4h10l4 5-9 11L3 9z M3 9h18 M12 20L8.5 9 10 4 M12 20l3.5-11L14 4", button: "M7 17L17 7M8 7h9v9",
  chat: "M8 9h.1M16 9h.1 M5 5h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-5l-4 3v-3H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
  eye: "M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12z M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6z", quality: "M6 19.5A8.5 8.5 0 1 1 18 19.5 M12 13.5l3.5-3.5 M12 7.9V6.7 M7.15 10.7l-1.04-.6 M16.85 10.7l1.04-.6", person: "M4 5h16a1.5 1.5 0 0 1 1.5 1.5v11A1.5 1.5 0 0 1 20 19H4a1.5 1.5 0 0 1-1.5-1.5v-11A1.5 1.5 0 0 1 4 5z M9 12a2 2 0 1 0 0-4 2 2 0 0 0 0 4z M5.8 16c.6-1.6 1.8-2.3 3.2-2.3s2.6.7 3.2 2.3 M15 9.5h3.5 M15 13h2.5", palette: "M12 3a9 9 0 1 0 0 18c.9 0 1.5-.7 1.5-1.5 0-.4-.2-.8-.4-1.1-.3-.3-.4-.6-.4-1 0-.8.7-1.5 1.5-1.5H16a5 5 0 0 0 5-5c0-4.4-4-7.9-9-7.9z M7.5 11h.1 M10 7.5h.1 M14.5 7.5h.1 M17 11h.1",
};
export const CLOUD = "M7 19a5 5 0 0 1-.7-9.95A6 6 0 0 1 17.8 9 4.5 4.5 0 0 1 17.5 19z";
/// how many hours of clips a size holds, as on the plans
export const HOURS = { 50: "About 28 hours of clips", 250: "About 140 hours of clips", 500: "About 280 hours of clips", 1000: "About 560 hours of clips" };
export const PERKS = [
  [I.link, "A name for your link", "echoclip.link/s/my-ace instead of a random code.", "/links"],
  [I.lock, "Private links", "Set a password or a number of views after which the link stops working. Albums can have a password too, and a name and picture of their own.", "/links"],
  [I.eye, "Numbers for every clip", "Views per day and where people came from.", "/links"],
  [I.quality, "Links in 1440p", "Clips recorded in 1440p or more keep it in Echo Cloud, instead of 1080p.", "", "Switch it on in Echo: Settings → Cloud → 1440p in Echo Cloud."],
  [I.button, "A button in Discord", "Your Twitch or YouTube link can also be a button under the clips you share in Discord.", "/settings"],
  [I.image, "A page that looks like you", "A background from one of your clips or a picture, a banner that also shows with your links in Discord, and a moving profile picture.", "/customize"],
  [I.palette, "Frames and glow", "A frame around your picture that also shows next to your comments, and glow and moving effects on your page.", "/customize"],
  [I.person, "More on your page", "Links to Twitch, YouTube and more, Best moments and Setup, and 12 pinned clips instead of 6.", "/customize"],
  [I.music, "Your own song", "Upload an MP3 or WAV of up to 15 MB to your page.", "/customize"],
  [I.gem, "The Echo Premium badge", "It shows on your page and next to your comments. Another one counts your years.", ""],
  [I.chat, "A role on Discord", "Link Discord under Settings on this site to get the Echo Premium role on Echo's server.", "/settings"],
];
/// what stands next to a plan's badge: Early Premium stays, Premium goes with the plan
export const BADGE_SAYS = { early_premium: "Yours for good, because you had a plan before 1 July 2027.", premium: "On your profile and next to your comments while you have a plan." };
