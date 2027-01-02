// The Settings pages of the homepage's app preview, loaded when Settings is opened (preview-rows.js draws them). Names and
// lines are the app's own (settings_rec.rs, settings_clips.rs, settings_echo.rs, settings.rs), so its language packs (/app-lang)
// translate them; cloud/test/preview.test.mjs looks up every one. A page: title, line under it, rows, note at the end.
// A row: kind, name, line under it, value, off. A box title is a row of one, or ["box", title, button] (a fourth part = only words).
// A text with something in it is ["Save the last {}.", "30s"], sentences one after the other are [["One."], ["Two {}.", "x"]].
// "off" = [why, name of a row on the page]: the row is dimmed while that row's switch or list is off ("!Name" = while it's on,
// "Name:2" = the second row by that name), "why" shows under the mouse. A third part = the row isn't there at all then.
// sw = switch (on?), seg = [choices, chosen, a line per choice, a page per choice], sel = [choices, chosen], sel2 = two of them,
// sl = slider (% or [%, text, low, high, unit]), vol = a track's volume [%, highest %, its switch on?, switch faint?],
// hk = [keys, lengths, chosen, words without a key], hksw = [keys, its switch on?], snd = [choices, chosen, on?],
// val = [value, button], num = boxes with a number each ([number, its name]), btn = a button, or the two of Echo
// Cloud's sign-in, btns = a row of buttons, swbtn = [on?, buttons in front of the switch],
// selbtn = [choices, chosen, button], selsw = [choices, chosen, switch on?], selchk = [choices, chosen, tick box, ticked?],
// path = [folder, button, button]. ["info", text] = a line on its own, ["para", text] = a bigger one,
// ["game", name, [Record?, Own folder?]], ["usage", [name, size, share]...]. Brought up to date on 29 Dec 2026 (what
// Echo 2.0.69 shows on Windows after a fresh install, signed out).
window.ECHO_SET = (() => {
const RAM = ["With Memory, Echo uses about {} more RAM while it records, at this quality and for your longest clip key ({}).", "1.0 GB", "3m"];
const SIGN = [
  ["btn", "Sign in", "5 GB free. No password needed.", ["Continue with Discord", "Sign in with email"]],
  ["btn", "Echo Premium", "50 GB, 250 GB, 500 GB or 1 TB.", "See plans"],
];
// Quality > Capture is the same for Clipping and Recording
const CAPTURE = [
  ["sel", "Monitor", "HDR monitors are converted to normal colours automatically.", [["Main monitor", "Monitor 1 · 1920×1080 · main"], 0]],
  ["sw", "Mouse pointer", "Show the mouse pointer in clips, such as in menus and inventories. It isn't shown while the game hides it.", 1],
  ["sw", "Stretched resolutions", "Show a stretched game as wide as on your screen, without black bars. Only when Echo records the whole screen.", 1],
  ["seg", "Video format", "Plays in Discord, in browsers and on phones.", [["H.264", "HEVC", "AV1"], 0, [
    "Plays in Discord, in browsers and on phones.",
    "About 30-40% smaller at the same quality. May not play in Discord.",
    "The smallest files at the same quality. Needs a Radeon RX 7000 / GeForce RTX 40 or newer.",
  ]]],
  // 1.0 GB = the longest clip key (3 minutes) at 20 Mbps average with 7 sound tracks (diskcheck.rs buffer_size)
  ["seg", "Keep the replay buffer in", [["Echo writes to your drive while it records and deletes what's too old for a clip."], RAM], [["Drive", "Memory"], 0, [
    [["Echo writes to your drive while it records and deletes what's too old for a clip."], RAM],
    [["Writes to your drive only when you save a clip."], RAM],
  ]]],
  ["btn", "Drive for the replay buffer", "On your system drive. Choose a folder on another drive to spare it the writing.", "Choose…"],
  ["info", "Editor exports and Discord-size copies are always H.264."],
];
const TABS = ["For your clip hotkeys and the replay buffer.", "For the Record button. Longer recordings can use a higher frame rate and bitrate."];
// how long a clip key saves
const LEN = ["15s", "30s", "1m", "2m", "3m", "5m", "10m", "15m", "20m", "Custom…"];
const MIC = ["The microphone is off", "Volume:2"], TRACKS = ["Turn on One track per app to change this volume", "One track per app"], AUTO = ["Auto-clips are off", "Auto-clips"];
const CO = ["", "Show Community on Home", 1], WAV = [["Built-in", "Choose a .wav…"], 0, 1];
const PTT = ["hksw", "Push-to-talk", "Record your mic only while you hold this key. A single key or mouse button works best, like V or Mouse 4.", [[], 0]];
const ALWAYS = [["Always ready to clip. Your desktop is recorded too, and Echo writes to your drive the whole time."], ["Memory instead of the drive is under Settings › Quality. Echo then uses about {} more RAM.", "1.0 GB"]];
const MONITOR = "Everything on the monitor, also Discord and other windows on top. If you switch away from the game, your desktop is in the clip too.";
const EFFECTS = "On. Echo turns them off by itself on a PC without a graphics driver. Your system's own animation setting doesn't change this.";
const SIZE = ["Echo is a bit bigger on big screens. On this one ({}) its size is {} %.", "1920 x 1080", "100"], ROW4 = "The default. Fewer fit when the window is narrow.";
return {
  hotkeys: ["Hotkeys", "Click a key to change it.", [
    ["box", "Save a clip", "+ Add clip key"],
    ["hk", "Short clip", ["Save the last {}.", "30s"], [["Alt", "F10"], LEN, 1]],
    ["hk", "Long clip", ["Save the last {}. That's also how much Echo keeps ready.", "3m"], [["Alt", "F11"], LEN, 4]],
    ["hk", "Controller", "For Xbox-style (XInput) controllers. PlayStation ones work through Steam Input or DS4Windows.", [[], ["Same as the first key", "30s", "1m", "2m", "3m", "5m", "10m"], 1, "Set combo"]],
    ["swbtn", "Echo Clip It", "Say \"Echo clip it\" or \"Echo clip that\" to save a clip, also in VR. Works even if your voice isn't in your clips. The first time, Echo downloads a small speech model (~45 MB).", [0, ["Test"]]],
    ["While you play"],
    ["hk", "Record", "Press once to start recording, again to stop and save.", [[]]],
    ["hk", "Bookmark", "Mark this moment in the next clip or recording you save.", [["Shift", "F9"]]],
    ["hk", "Screenshot", "Save a full-size PNG in Screenshots, in your clips folder.", [["Shift", "F10"]]],
    ["hk", "Mute mic", "Only in clips. Your voice chat still hears you.", [[]]],
    PTT,
    ["More"],
    ["hk", "Show / hide Echo", "Open Echo over your game, or put it back in the tray.", [[]]],
    ["hk", "Privacy", "Pause recording and empty the replay buffer, for example before you type a password. Press it again to record again.", [[]]],
    ["selsw", "Show keys on clips", "Only W A S D, Space, Shift, Ctrl, Q, E, R, F, 1-5 and the mouse buttons, while a game is in front and its chat is closed. They stay on this PC, with the clip.", [["Keyboard and mouse", "Only what's pressed", "With a trail"], 0, 0]],
  ]],
  quality: ["Quality", "Set how sharp and smooth your clips are and how much space they take.", [
    // banner = the summary card: big line, GPU line, [number, what] x2 (Smart bitrate on: 33 Mbps top, 60 % average)
    ["banner", ["{}  ·  {} fps  ·  avg {} Mbps", ["Native"], "60", "20"], ["Recorded with your graphics card ({})", "H.264"], [[["up to ≈ {}", "150.5 MB"], "per minute"], [["up to ≈ {}", "75.2 MB"], ["per {} clip", "30s"]]]],
    ["Settings for"],
    ["seg", "Clipping", TABS[0], [["Clipping", "Recording"], 0, TABS, ["quality", "qualityrec"]]],
    ["Preset"],
    ["presets", [["Low", "720p · 30 FPS · 6 Mbps"], ["Standard", "1080p · 60 FPS · 12 Mbps"], ["High", "Native · 60 FPS · 20 Mbps"], ["Ultra", "Native · 60 FPS · 40 Mbps"]], 2],
    ["seg", "Resolution", "Echo never enlarges the picture", [["Native", "1440p", "1080p", "720p"], 0]],
    ["seg", "Frame rate", "", [["30", "60", "120", "144"], 1]],
    ["sl", "Bitrate", ["Average. Busy moments can use up to {} Mbps. {}", "33", ["About {} Mbps average is plenty for {} at {} fps.", "12", "1080p", "60"]], [36.4, "20 Mbps", 4, 48, "Mbps"]],
    ["sw", "Smart bitrate", "Uses more than the bitrate in busy moments and much less in calm ones. Action looks sharper and clips stay about the same size.", 1],
    ["seg", "Smart bitrate quality", "Busy moments get up to 1.7x the bitrate. The presets use this.", [["Balanced", "High", "Very high"], 0, [
      "Busy moments get up to 1.7x the bitrate. The presets use this.",
      "Same maximum as Balanced with a higher average. Clips are about 25% bigger and a little sharper.",
      "Same maximum with the highest average. Clips are the biggest because Echo stays close to the maximum.",
    ]]],
    ["Capture"],
    ...CAPTURE,
  ]],
  // the same page with "Recording" picked under "Settings for"
  qualityrec: ["Quality", "Set how sharp and smooth your clips are and how much space they take.", [
    ["banner", ["{}  ·  {} fps  ·  avg {} Mbps", ["Native"], "60", "20"], ["Recorded with your graphics card ({})", "H.264"], [[["up to ≈ {}", "150.5 MB"], "per minute"], [["up to ≈ {}", "9.03 GB"], "per hour"]]],
    ["Settings for"],
    ["seg", "Recording", TABS[1], [["Clipping", "Recording"], 1, TABS, ["quality", "qualityrec"]]],
    ["Recording"],
    ["info", "Used by the Record button. If these settings differ from the Clipping settings, the recorder restarts when you press Record or Stop. That takes about a second. Your clip keys keep working while it records, but the replay buffer is empty after Stop."],
    ["sw", "Record whole games", "Record starts by itself when a game opens and saves when the game closes.", 0],
    ["sel", "Wait before recording", "Games you close before then aren't recorded.", [["No wait", "30 seconds", "1 min", "2 min", "5 min"], 0], ["Needs Record whole games", "Record whole games"]],
    ["seg", "Resolution", "Echo never enlarges the picture", [["Native", "1440p", "1080p", "720p"], 0]],
    ["seg", "Frame rate", "", [["30", "60", "120", "144", "165", "240"], 1]],
    ["num", "Custom frame rate", "Any frame rate from 10 to 360. Your monitor and graphics card have to keep up.", ["60"]],
    ["seg", "Rate control", "Uses the same Smart bitrate or fixed bitrate as your clips.", [["Like Clipping", "CBR", "VBR", "CQP", "Quality"], 0, [
      "Uses the same Smart bitrate or fixed bitrate as your clips.",
      "Constant bitrate. Always uses the same amount of data, so file sizes are predictable. Best for streaming and uploads.",
      "Variable bitrate. Aims for an average and goes up to a maximum in busy moments.",
      "Constant quantizer. The quality stays the same and the file size changes with the picture. Lower = sharper and bigger.",
      "Constant quality from 1 to 100. The graphics card picks the bitrate. Higher = sharper and bigger.",
    ]]],
    ["sl", "Bitrate", ["The most Echo uses in busy moments, because Smart bitrate is on. About {} Mbps is plenty for {} at {} fps.", "20", ["native resolution"], "60"], [15.7, "33 Mbps", 2, 200, "Mbps"]],
    ["num", "Bitrate (kbps)", "Any bitrate from 1,000 to 500,000 kbps (1,000 kbps = 1 Mbps). Higher = sharper and bigger files.", ["33000"]],
    ["Capture"],
    ["info", "Monitor, mouse pointer and video format are the same for Clipping and Recording."],
    ...CAPTURE,
  ]],
  audio: ["Audio", "What you hear in your clips. Volume changes apply right away.", [
    ["Desktop sound"],
    ["vol", "Volume", "Everything playing on your default output device.", [100, 200, 1]],
    // the names of the devices are this PC's own
    ["sel", "Device", "With Wave Link, Sonar or VoiceMeeter, pick its game device.", [["Windows default (Speakers)", "Speakers", "Headset"], 0], ["Desktop sound is off", "Volume"]],
    ["Microphone"],
    ["vol", "Volume", "Only in clips. Others hear you as before.", [100, 200, 1]],
    ["sel", "Device", "Pick your headset if the default is something else, like a controller.", [["Windows default (Microphone)", "Microphone", "Headset"], 0], MIC],
    [...PTT, MIC],
    ["sw", "Remove background noise", "Filter out your keyboard, fans and hum. Uses a little of your processor.", 1, MIC],
    ["sw", "Mono", "For when your voice is only in one ear.", 0, MIC],
    ["box", "Separate tracks", "+ Add an app"],
    ["sw", "One track per app", "Record the game, voice chat, browser and music separately, to mute or lower them later in the editor.", 1],
    ["sel", "What others hear in a clip", "In Discord, in browsers and on phones. The volumes below only change each app's own track.", [["Everything on the PC + mic", "Only the apps below + mic"], 0], ["Turn on One track per app to choose this", "One track per app"]],
    // their switches are faint while the mix has everything on the PC
    ["vol", "Game", "", [100, 200, 1, 1], TRACKS],
    ["vol", "Voice chat", "Discord, TeamSpeak, Mumble, Teams…", [100, 200, 1, 1], TRACKS],
    ["vol", "Browsers", "Chrome, Brave, Edge, Firefox, Opera", [100, 200, 0, 1], TRACKS],
    ["vol", "Music", "Spotify, Apple Music, TIDAL, Deezer, VLC…", [100, 200, 0, 1], TRACKS],
    ["sel", "Voice chat from", "With Wave Link, Sonar or VoiceMeeter, pick its chat device. Everything on it counts as voice chat.", [["By app (Discord, TeamSpeak…)", "Speakers", "Headset"], 0], ["Needs One track per app", "One track per app"]],
  ]],
  games: ["Games", "When Echo records, and what it does with each game.", [
    ["When to record"],
    ["seg", "What Echo records", ALWAYS, [["Desktop + games", "Games + voice calls", "Games only"], 0, [
      ALWAYS,
      "Only while a game is open or you're in a voice call (Discord, TeamSpeak, Teams, WhatsApp…). The desktop alone isn't recorded, and less is written to your drive.",
      "Only while a game is open, so less is written to your drive. Starts a few seconds after the game appears.",
    ]]],
    ["seg", "While a game is open", MONITOR, [["Whole monitor", "Only the game window"], 0, [
      MONITOR,
      "Only the game window, without overlays on top. Each time a game opens or closes, Echo needs a few seconds to switch and the replay buffer is emptied.",
    ]]],
    ["sel", "Pause when idle", "Never during a game or a voice call. Recording goes on when you press a key or move the mouse.", [["Never", "After 5 min", "After 10 min", "After 20 min", "After 30 min"], 2]],
    ["sw", "Start fresh after each clip", "Empty the replay buffer when you save a clip. The next one never shows the same moment, but can be shorter.", 0],
    ["box", "Your games", "+ Add a game"],
    // the games of the clips in the preview's library
    ["game", "Counter-Strike 2", [1, 1]], ["game", "Genshin Impact", [1, 1]], ["game", "Minecraft", [1, 1]], ["game", "Overwatch 2", [1, 1]], ["game", "Star Wars Battlefront II", [1, 1]],
    ["sw", "Full-screen apps count as games", "When off, only games Echo knows and the ones you add.", 1],
  ], "Games show up here once you have played them. Turn one off and Echo pauses while you play it."],
  auto: ["Auto-clips", "Echo saves kills, goals and achievements by itself.", [
    [""],
    ["sw", "Auto-clips", "", 0],
    ["Games"],
    ["sw", "Counter-Strike 2", "Echo puts a small file into the game's cfg folder. Then restart the game once.", 0, AUTO],
    ["sw", "Dota 2", "Echo puts a small file into the game's cfg folder. Then add -gamestateintegration to its launch options in Steam.", 0, AUTO],
    ["sw", "Rocket League", "Echo turns on its Stats API in the game's settings file. Then restart the game once.", 0, AUTO],
    ["sw", "Minecraft", "Java Edition, with the game in English.", 0, AUTO],
    ["sw", "Steam achievements", "In any Steam game.", 0, AUTO],
    ["sw", "When you shout", "A sudden yell or a big laugh in your mic, in any game. A muted mic never counts.", 0, AUTO],
    ["sw", "Rob Run", "Moments are marked, not saved as clips.", 0, AUTO],
    ["sw", "Valorant", "Your kills, found in Echo's own recording. Nothing is read from the game.", 0, AUTO],
    // these two boxes come with the switch at the top
    ["The clip"],
    ["seg", "When something happens", "Each moment becomes a clip in your library.", [["Save a clip", "Only mark it"], 0, [
      "Each moment becomes a clip in your library.",
      "A small icon at that moment in the next clip or recording you save yourself.",
    ]], [...AUTO, 1]],
    ["sel2", "Length", "Before and after the moment. Never longer than your longest clip key.", [[["5 s before", "10 s before", "15 s before", "30 s before", "1 min before"], 2], [["2 s after", "5 s after", "10 s after", "20 s after"], 1]], [...AUTO, 1]],
    ["sw", "Tag with what happened", "Find them later by \"Ace\", \"Goal\" or \"Achievement\".", 1, [...AUTO, 1]],
    ["How many"],
    ["sel", "Moments close together", "Everything within this time ends up in one clip, and Echo waits that long before it saves. Kills in one round are always one clip.", [["Own clips", "Within 10 s", "Within 20 s", "Within 40 s"], 0], [...AUTO, 1]],
    ["sel", "Pause between clips", "", [["None", "30 seconds", "1 min", "3 min", "10 min"], 0], [...AUTO, 1]],
    ["sel", "Most clips per game", "The count starts over after half an hour with nothing to clip.", [["5", "10", "20", "50", "100", "No limit"], 2], [...AUTO, 1]],
    ["sw", "Skip moments you already clipped", "", 1, [...AUTO, 1]],
  ]],
  storage: ["Storage", "Where your clips are and how much room they may take.", [
    ["box", "What's using space", "922.5 MB", 1],
    // the clips in the preview's library, a folder per game, the biggest first
    ["usage", [["Overwatch 2", "216.4 MB", 0.2346], ["Star Wars Battlefront II", "202.3 MB", 0.2193], ["Minecraft", "182.4 MB", 0.1977], ["Genshin Impact", "161.0 MB", 0.1745], ["Counter-Strike 2", "160.4 MB", 0.1739]]],
    ["Clips folder"],
    ["path", "Folder", "New clips are saved here. After a change Echo asks to restart, and the clips you already have stay in the old folder.", ["D:\\Videos\\EchoClips", "Choose…", "Open"]],
    ["swbtn", "A folder for each game", "Clips made outside a game stay in the main folder. \"Sort older clips\" moves clips with a game in their name into that game's folder, also from folders like \"Exported Clips\".", [1, ["Sort older clips"]]],
    ["sw", "Name clips after the game", "\"Valorant 2026-10-31\" instead of \"Clip 2026-10-31\".", 1],
    ["btn", "Import old clips", "From Medal, SteelSeries Moments, Outplayed, the NVIDIA App or any folder, with dates and game folders. Medal's titles, favourites, tags and bookmarks come along too. The other app keeps its files. Importing again only adds new clips.", "Choose folder…"],
    ["Save space"],
    ["sel", "Storage limit", "When it's full, the oldest clips go to the Recycle Bin.", [["Unlimited", "25 GB", "50 GB", "100 GB", "250 GB", "500 GB", "1000 GB"], 0]],
    ["selbtn", "Delete old clips", "Clips older than this go to the Recycle Bin.", [["Never", "After 7 days", "After 14 days", "After 30 days", "After 60 days", "After 90 days", "After 6 months"], 0, "Clean up now"]],
    ["selsw", "Shrink old clips", "While the PC is idle and no game is running. The smaller file replaces the original and loses a little quality.", [["After 7 days", "After 14 days", "After 30 days", "After 60 days", "After 90 days"], 2, 0]],
  ], "Favourites are never deleted or shrunk."],
  sharing: ["Sharing", "What others get when you send them a clip.", [
    ["Copy"],
    ["sel", "Copy button", "A clip over this size is copied smaller, the original stays as it is. For another size once, use the arrow next to Copy or Ctrl+click.", [["Full size", "Discord Free", "Nitro Basic", "Nitro", "Custom"], 0]],
    ["num", "Discord limits (MB)", "In case Discord changes them.", [["20", "Free"], ["50", "Nitro Basic"], ["1000", "Nitro"], ["100", "Custom"]]],
    ["Share links"],
    ["sel", "Links expire", "Anyone with the link can open the clip. An old link gets this time too when you copy it again.", [["Never", "After 1 day", "After 7 days", "After 14 days", "After 30 days"], 0]],
    ["sw", "Copy the link after uploading", "", 0],
    ["Watermark"],
    ["sel", "Logo", "Bottom right on exports, Discord-size copies, montages and GIFs. Never on recorded clips and full-size copies.", [["Echo · echoclip.link", "Echo", "Off (Free!)"], 0]],
    ["sel", "Size", "On small copies it never gets too small to read.", [["50%", "75%", "100%", "125%", "150%"], 2], ["The watermark is off", "Logo", 1]],
    ["sw", "Also on share links", "Over the video on the share page and on its picture in Discord.", 1, ["The watermark is off", "Logo"]],
    ["Discord status"],
    ["sw", "Show in Discord", "\"Playing Echo\" with the game you're clipping and a Get Echo button.", 1],
    ["sw", "Only while playing", "", 0, ["Show in Discord is off", "Show in Discord", 1]],
    ["sw", "Show server and game mode", "Your FiveM server, and the mode in Counter-Strike 2 if its auto-clips are on.", 1, ["Show in Discord is off", "Show in Discord", 1]],
  ]],
  cloud: ["Cloud", "Keep clips online and watch them from anywhere.", [
    ["Echo Cloud"],
    ...SIGN,
    ["box", "Uploading", "Sync now"],
    ["sel", "Upload by itself", "Everything else: the cloud button on a clip or in the player.", [["Nothing", "Favourites", "Every new clip when the game closes", "Every new clip right away"], 1]],
    ["sw", "Free up space after uploading", "Delete clips from this PC once they uploaded by themselves. They stay in your library and play from the cloud. With Echo Cloud only a smaller copy is left.", 0, ["Nothing uploads by itself", "Upload by itself"]],
    ["sel", "Cloud limit", "Over this, the oldest clips from this PC are deleted from the cloud. Favourites, clips with a share link and clips from your other PCs stay.", [["Off", "5 GB", "10 GB", "25 GB", "50 GB", "100 GB", "250 GB", "500 GB", "1000 GB"], 0]],
    ["sel", "Upload speed", "The most uploads and share links may use. Lower it if games or calls lag while a clip uploads.", [["Unlimited", "100 Mbit/s", "50 Mbit/s", "25 Mbit/s", "10 Mbit/s", "5 Mbit/s"], 0]],
    ["Your other PCs"],
    ["sw", "Get clips from my other PCs", "Download what they uploaded, every 5 minutes. When off, those clips stay in the cloud and play from there.", 0],
    ["Your own storage"],
    ["btns", "Add a cloud", "MEGA gives you 20 GB for free, Google Drive 15 GB (or your Google One space) and Filen 10 GB. Your own server or NAS works too. You can add several accounts.", ["Google Drive", "MEGA", "Filen", "pCloud", "Own server…"]],
  ], "\"Free up space on this PC\" in a clip's cloud menu keeps that clip only in the cloud. Echo downloads it again when you edit it."],
  profile: ["Echo Profile", "Your free Echo account. It's the same one as in Settings > Cloud.", [
    ["Sign in"],
    ...SIGN,
    [""],
    ["para", "Your own page at echoclip.link/u/yourname with your name, a picture, a short bio and up to 6 clips."],
    ["info", "Sign in to set up your page"],
  ]],
  community: ["Community", "", [
    [""],
    ["sw", "Show Community on Home", "Show clips from other players in the sidebar while Home is open. If you turn it off, your profile, posted clips, likes and follows stay.", 0],
    ["What you see"],
    ["sw", "Post to Community in the Library", "When off, the share menu in the Library only makes links. The Post button on Home stays.", 1, CO],
    ["sw", "Return to the page you left", "Home opens the Community page you were on before you went to the Library or Settings.", 1, CO],
    ["sw", "Play the next clip by itself", "Starts 5 seconds after a clip ends.", 1, CO],
    ["sw", "Games in the sidebar", "When off, you still find them on the Games page.", 1, CO],
    ["sw", "Show what's new", "The dot on your picture and the numbers next to New and Following.", 1, CO],
    ["sw", "Moving profiles", "When off, backgrounds and effects on profiles stand still.", 1, CO],
    ["Privacy"],
    ["btn", "Sign in to change these", "", "Sign in", CO],
  ]],
  appearance: ["Appearance", "", [
    [""],
    ["val", "Language", "", ["English", "Change"]],
    // the sizes on a 1920 x 1080 screen
    ["seg", "Size of Echo", SIZE, [["Auto", "90 %", "100 %", "115 %", "125 %", "150 %"], 0, [
      SIZE, ...["90", "100", "115", "125", "150"].map((n) => ["{} % on every screen. Auto would pick {} % here ({}).", n, "100", "1920 x 1080"]),
    ]]],
    ["selchk", "Background effect", "Pauses while another window is in front. Not in the player and the editor.", [["Off", "Snow", "Stars", "Fireflies", "Embers", "Leaves", "Rain", "Confetti"], 0, "Still", 0]],
    ["seg", "Animations", EFFECTS, [["Auto", "On", "Off"], 0, [
      EFFECTS,
      "Shows fades, slides and buttons that grow under the mouse, even on a PC without a graphics driver.",
      "Pages, menus and messages appear at once. Progress bars still move.",
    ]]],
    ["Theme"],
    // the app's theme cards in its order (settings.rs THEMES: name, accent, background): clicking one only marks it here
    ["themes", [["Violet", "#7c5cff", "#0d0d10"], ["Ocean", "#2fa8e0", "#0b0e12"], ["Ember", "#f07a1a", "#100d0b"], ["Emerald", "#2fbf86", "#0b100e"], ["Crimson", "#e03232", "#0d0d10"], ["Rosé", "#e0609e", "#100c0f"], ["Slate", "#8a96a8", "#0c0d0f"], ["Frost", "#4fb8f0", "#0a0e12"], ["Lime", "#8fcf3c", "#0c0f0a"], ["Gold", "#e0a93a", "#100e0a"], ["Midnight", "#6a6ff0", "#08080f"], ["Coral", "#ef6a4c", "#0d0d10"], ["Plum", "#c13fd6", "#140d16"], ["Mono", "#e4e4e7", "#0b0b0c"], ["Sand", "#d2b48c", "#14120e"], ["Christmas", "#e0484a", "#0a100c"], ["New Year", "#f0c75e", "#090b16"], ["Autumn", "#e07a2a", "#110d09"], ["Winter", "#7cc4ec", "#0a0d12"], ["Rain", "#6f9bd1", "#0d1015"], ["Light", "#6a4cf5", "#f4f4f7"], ["Paper", "#c0602a", "#f6f2ea"], ["Match system", "#7c5cff", "#0d0d10"], ["Custom", "#7c5cff", "#0d0d10"]], 0],
    ["Library"],
    ["seg", "Clips per row", ROW4, [["2", "3", "4", "5", "6"], 2, [2, 3, 4, 5, 6].map((n) => n === 4 ? ROW4 : ["Up to {} clips across. Fewer fit when the window is narrow.", String(n)])]],
    ["sw", "Play clips under the mouse", "Without sound.", 1],
    ["sw", "\"On this day\"", "A clip from the same date in an earlier year, above your library.", 1],
  ]],
  // the rows for auto-clips are only there with auto-clips on
  notify: ["Notifications", "What you see and hear when Echo saves something.", [
    ["Popup"],
    ["sw", "In-game popup", "Show a small \"Clip saved\" over borderless and windowed games. In full screen you only hear the sound.", 1],
    ["Sounds"],
    ["sl", "Volume", "Doesn't change your own .wav files.", 60],
    ["snd", "Clip saved", "", WAV], ["snd", "Screenshot", "", WAV], ["snd", "Bookmark", "Also when a recording starts or stops.", WAV],
    ["snd", "Saving failed", "", WAV], ["snd", "Recorder stopped", "Only when it stops by itself. Echo then tries to start it again.", WAV],
  ]],
  app: ["App Settings", "", [
    ["Starting and closing"],
    ["sw", "Start with Windows", "Start Echo when you sign in, ready to clip.", 1],
    ["sw", "Start minimized", "Stay in the tray when Echo starts with your PC. Opening it yourself always shows the window.", 1, ["Start with Windows is off", "Start with Windows"]],
    ["sw", "Close to tray", "X hides Echo and recording goes on. To quit, use the tray icon.", 1],
    ["sw", "Open maximized", "", 1],
    ["sw", "Run as administrator", "Your Echo keys only work in a game that runs as administrator if Echo does too. Windows asks when Echo restarts for it, but not when it starts with Windows.", 0],
    ["sw", "Restart as administrator when needed", "Echo can't hear your keys in a game that runs as administrator. When you play one, Echo restarts with admin rights and stays in the tray. Windows asks first. The minutes before the restart can't be saved.", 0, ["Run as administrator is on", "!Run as administrator"]],
    ["Updates"],
    ["btn", "Echo 2.0.69", "Echo checks for updates by itself every few hours.", "Check for updates"],
    ["sw", "Update by itself", "Install a new version a few hours after it's out, while Echo is in the tray and no game, call or recording is running. Echo restarts for it.", 1],
    ["btn", "Update channel", "Stable is the normal Echo everyone gets.", "Stable"],
    ["Captions in the editor"],
    ["sel", "Speech model", "Runs on your PC. Echo downloads it the first time you use Captions.", [["Fast (~150 MB)", "Accurate (~470 MB)"], 0]],
    // languages in their own names
    ["sel", "Caption language", "Auto can hear the wrong language when a clip is short or loud.", [["Auto", "English", "Português (Brasil)", "Deutsch", "Español", "Français", "Türkçe", "日本語", "Dansk", "Føroyskt", "Polski", "Italiano", "Nederlands", "Svenska", "Norsk", "Русский", "Українська", "Lietuvių", "Latviešu", "Tiếng Việt", "Magyar", "Română", "Čeština", "العربية"], 0]],
    ["Privacy"],
    ["swbtn", "Send anonymous performance numbers", "CPU and memory use, PC model names, recording settings, how many clips were saved, whether Community and Start with your PC are on, and a random install number. If something serious fails, a short error without file names.", [1, ["Privacy page"]]],
  ]],
  help: ["Help", "", [
    ["Something wrong?"],
    ["btn", "Self-test", "Echo records 6 seconds and checks the picture and every sound track. Play some sound and say something meanwhile.", "Run self-test"],
    ["btn", "Echo's log", "Get a private link for the person helping you, gone after 14 days. It has Echo's log, its settings, your PC's parts and the names of clips and folders, but no passwords, keys or email addresses.", "Send log"],
    ["btn", "Recorder", "", "Restart"],
    ["btn", "FPS test", "What recording costs in your game. Open the game, click Start and allow the Windows prompt. Then switch to the game within 15 s and play normally for about a minute.", "Start"],
    ["sw", "Play clips without the graphics card", "For coloured noise or stripes in the player. Uses more of your processor.", 0],
    ["Getting started"],
    ["btn", "Tour", "The most useful buttons, one by one.", "Show me around"],
    ["btn", "Setup", "The questions from the first start.", "Show again"],
    ["Contact and rules"],
    ["btn", "Problem or idea?", "Your message goes straight to the person who makes Echo.", "Send feedback"],
    ["btn", "Discord", "Help, clips and news about Echo.", "Join the Discord"],
    ["btn", "Changelog", "Every change since the first version.", "Open"],
    ["btns", "Rules for shared clips", "Every shared clip, profile and comment has a Report link on its page.", ["Guidelines", "Terms"]],
  ], ["Settings file: {}", "%APPDATA%\\EchoClip\\settings.json"]],
};
})();
