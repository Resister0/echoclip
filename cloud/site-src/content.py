"""Texts of the Help, Guides and Features pages (shell.py turns them into pages). 2 Dec 2026.
Only what was checked in the app goes in here: setting names as Echo writes them, numbers from shared/facts.
"""
import html as H
import re

DISCORD = "https://discord.gg/JPVewEfUQs"

def kb(t):
    """[[Alt]] -> a key, **x** -> bold"""
    t = re.sub(r"\[\[(.+?)\]\]", r"<kbd>\1</kbd>", t)
    return re.sub(r"\*\*(.+?)\*\*", r"<b>\1</b>", t)

# ---------- help ----------
# slug, icon, title on the hub, line on the hub, page h1, page title, description, lead, sections, questions
HELP = [
 ("no-sound", "mute", "My clip has no sound", "Which track is missing, and how to check it.",
  "My clip has no sound", "Clip has no sound? How to fix it in Echo",
  "A clip without sound in Echo: run the self-test, check what goes into the mix, pick the right output and microphone, and look at the tracks.",
  "Run the self-test first. It records about 6 seconds and tells you which track is silent.",
  [("Run the self-test", ["Open **Settings → App Settings** and press **Run self-test**.", "Play some sound and say something while it runs.", "It lists the picture and every audio track, and says which one is almost silent."]),
   ("The whole clip is silent", ["Look at **Settings → Audio → Mix (what players hear)**. A source that is switched off there isn't in the clip.", "Is your headset another device than the system default? Pick it under **Desktop audio**.", "The clip you share was cut in the editor: a lane that is muted there stays silent in the export."]),
   ("Only my voice is missing", ["Pick your headset under **Settings → Audio → Microphone device**. The default can be a controller with a microphone in it.", "Push-to-talk only records while its key is held.", "The mute key may still be on. Echo shows it while your voice isn't recorded.", "On Windows: Settings → Privacy & security → Microphone must allow desktop apps."]),
   ("Only the voice chat is missing", ["Discord and other voice apps have a track of their own. Open the clip, press [[U]] and look at the **Voice chat** track.", "An app that wasn't open has a silent track. That is normal."]),
   ("On Linux", ['Echo records through PipeWire (or PulseAudio). The self-test works the same.', 'Pick the devices under **Settings → Audio**: the same ones Volume Control (pavucontrol) lists. Its **Recording** tab shows whether Echo gets sound.', "No sound at all: type <code>pactl info</code> in a terminal. If it doesn't answer, the sound server isn't running.", 'The Flatpak has sound and the microphone built in; nothing to allow.'])],
  [("Why does another player play only part of the sound?", "A clip has several audio tracks. The first one is the mix of everything, and most players use that one. If yours lets you choose, pick the first track."),
   ("Can I bring a sound back that was muted in the mix?", "Often yes. With Per-app tracks on, each app is also saved on its own track. Open the clip in Echo and press U.")]),
 ("key-does-nothing", "set-hotkeys", "The save key does nothing", "Another program has it, or the game runs as administrator.",
  "The save key does nothing", "Echo's save key does nothing? How to fix it",
  "Pressing the clip key does nothing: check that Echo is recording, change a key another program uses, games run as administrator, and keys on Linux.",
  "Look at the top of Echo's window. It says whether it is recording, and if not, why.",
  [("Is Echo recording?", ["**Waiting for a game**: Settings → Games is set to Games only and Echo doesn't see one.", "**Paused**: privacy mode is on, you were away from the PC, the game is minimised, or this game is switched off.", "**Recording**: go on with the next point."]),
   ("Another program uses the same key", ["Echo starts with [[Alt]] [[F10]] (30 seconds) and [[Alt]] [[F11]] (3 minutes).", "NVIDIA's overlay uses [[Alt]] [[F10]] too, to save its own replay. AMD, Steam and other recorders have keys of their own.", "Change one of the two: in Echo under **Settings → Capture Hotkeys**, click the key and press another."]),
   ("The game runs as administrator (Windows)", ["Windows keeps normal programs from seeing keys pressed in such a game. Echo says so when it notices.", "Start the game normally, or start Echo as administrator too."]),
   ("On Linux", ["The AppImage reads the keyboard when your user is in the **input** group. Then you set the key in Echo.", "Otherwise, and always in the Flatpak, the keys are in your desktop's shortcut settings under Echo."]),
   ("With a controller", ["Set a button combo under **Settings → Capture Hotkeys → Controller**. It works with Xbox-style pads; PlayStation pads need Steam Input or DS4Windows."])],
  [("Can I use more than one key?", "Yes. Every key saves its own length, for example 30 seconds on one and 3 minutes on the other. Add hotkey is under the list."),
   ("The key works in one game but not in another", "That game most likely runs as administrator. Start Echo as administrator too, or the game normally.")]),
 ("black-or-frozen", "frame", "The clip is black or frozen", "Screen, window mode and graphics card.",
  "The clip is black or frozen", "Black or frozen clips in Echo: how to fix it",
  "A black or frozen clip: try the whole monitor instead of the game window, borderless mode, the right monitor, a driver update, and send the log.",
  "Try a clip of the whole monitor first. It shows whether the game or the recording is the problem.",
  [("Record the whole monitor", ["On Windows: **Settings → Games → While a game is open → Whole monitor**.", "With Only the game window, Echo pauses while the game is minimised.", "Two screens? Check **Monitor** in **Settings → Quality**: the game may be on the other one."]),
   ("Change the window mode", ["Set the game to **borderless** (also called windowed fullscreen) and save a new clip.", "Exclusive fullscreen games stop drawing while you are in another window. The clip shows the last picture until you go back."]),
   ("Graphics card", ["Update the graphics driver.", "On a laptop with two graphics chips, let the game and Echo use the same one (Windows: Settings → System → Display → Graphics).", "Try **Video format: H.264** in **Settings → Quality**."]),
   ("On Linux", ["The Flatpak records the screen you picked when your desktop asked. Picked the wrong one? Restart the recorder in **Settings → App Settings**.", "The AppImage needs **gpu-screen-recorder** from your distribution."])],
  [("The clip is fine in Echo but black somewhere else", "It is probably an AV1 or HEVC clip and the other program can't play it. Use Copy, which makes a version that plays everywhere, or set Video format to H.264."),
   ("Does HDR make clips grey?", "Echo turns HDR monitors into normal colours by itself. If a clip still looks washed out, send us the log.")]),
 ("clip-stutters", "clock", "The clip stutters", "Frame rate, quality and a slow drive.",
  "The clip stutters", "Clips stutter or drop frames in Echo: how to fix it",
  "Choppy clips: use the Standard or Low preset, 60 FPS or less, H.264, an SSD for the buffer, and watch the lost-frames count while recording.",
  "Start with the Standard preset. If that is smooth, turn things up one at a time.",
  [("Lower one thing at a time", ["**Settings → Quality → Standard**: 1080p, 60 FPS, 12 Mbps. **Low** is 720p, 30 FPS, 6 Mbps.", "Don't record faster than the game runs: at 80 frames a second, 60 looks smoother than 120.", "Set **Video format** to H.264. HEVC and AV1 are more work for an older card.", "**Built-in graphics?** Use the button for 30 FPS and H.264 that the Quality page shows there."]),
   ("Give the game room", ["A game that uses the whole graphics card leaves nothing for recording. Cap its frame rate a little below what it reaches.", "Put the clips folder on an SSD. A slow hard drive can stutter when a long clip is saved.", "Only one recorder at a time: turn off the one in the graphics driver."]),
   ("See whether frames are lost", ["While you use **Record**, the count of lost frames stands next to the time.", "Save a clip, open it in Echo and go through it with the arrow keys. If it is smooth there, the player you used before was too slow."]),
   ("On Linux", ["Echo records with the graphics card's encoder: VAAPI on AMD and Intel, NVENC on NVIDIA.", 'Fedora leaves H.264 and HEVC out of its graphics drivers: install **mesa-va-drivers-freeworld** from RPM Fusion. Nobara and most other systems have it already.', "NVIDIA needs its own driver; the open nouveau driver can't encode."])],
  [("The game runs fine, only the clip stutters", "Then the recording is too much for the card at these settings. Go to 60 FPS and H.264 first."),
   ("The game itself got slower", "Pick Low in Settings → Quality, and cap the game's frame rate.")]),
 ("game-name", "ai-game", "My game isn't recognised", "How Echo names games, and what to do about a wrong name.",
  "My game isn't recognised", "Echo doesn't recognise a game? What to do",
  "How Echo finds out which game is open, why a game is missed, how to switch a wrong one off and how to record anyway.",
  "Echo can record without knowing the game. The name is only for the file and the folder.",
  [("Record anyway", ["**Settings → Games → Desktop + games** records all the time, whatever is open.", "**Games only** waits for a game. Use the other choice if a game is missed."]),
   ("How Echo finds a game", ["It knows many games by their program, for example Counter-Strike 2, Fortnite, Roblox, FiveM, Valorant and League of Legends.", "Minecraft is found by its window, so modded launchers work too.", "Any other program that fills the screen counts as a game and gets the name of its window."]),
   ("A wrong name", ["Everything Echo has seen is listed under **Settings → Games**, once you have played it.", "Not a game? **Remove it** there, and Echo leaves it alone.", "Switch **Record** off for a game you don't want in clips, or turn **Own folder** off to keep its clips in the main folder."]),
   ("On Linux", ['The AppImage finds Steam games by their folder, Proton, Lutris and Heroic games by their .exe, and Minecraft. With several open, it takes the one using the most memory.', "The Flatpak can't see other programs. It notices a game once it plays sound, so a quiet menu screen isn't found yet."])],
  [("My game plays in a small window", "Then Echo may not count it as a game. Make it borderless fullscreen, or use Desktop + games."),
   ("Can a game be added for everyone?", "Yes, tell us its name in the Discord or with Send feedback.")]),
 ("where-are-my-clips", "folder", "Where are my clips?", "The folder, moved clips and the Trash.",
  "Where are my clips?", "Where does Echo save clips?",
  "Where Echo keeps clips, how to open and change the folder, why old clips don't show after a change, and what happens to deleted clips.",
  "In one normal folder on your PC, as MP4 files. Echo's library shows what is in it.",
  [("Open the folder", ["**Settings → Clips & Storage → Clips folder** shows it and opens it.", "On a clip card, the **Folder** button shows that clip.", "With a folder per game on, clips lie in a folder named after the game."]),
   ("You changed the folder", ["Clips you already have stay where they were. Move them into the new folder, or bring them in with **Bring in clips from other apps**.", "A clips folder on an unplugged drive looks empty until the drive is back."]),
   ("A clip is gone", ["Deleted clips are in the Recycle Bin or Trash of your system.", "**Auto-delete old clips** and **Shrink old clips** are off until you turn them on in **Settings → Clips & Storage**. Favourites are always kept.", "**Cloud only** means the file was moved to your cloud to free up space. Download it on its card."]),
   ("On Linux", ['The folder is <b>~/Videos/EchoClips</b> unless you picked another.', 'The Flatpak can use folders under Videos by itself. For a folder somewhere else, allow it with Flatseal or <code>flatpak override</code>.'])],
  [("Can I play the files without Echo?", "Yes, they are normal MP4 files. Copy them wherever you want."),
   ("Are my clips deleted when I uninstall Echo?", "No. Your clips folder isn't touched.")]),
 ("voice-twice", "mic", "My voice is there twice", "Sidetone, Listen to this device, virtual cables.",
  "My voice is there twice", "Your voice twice in a clip: why, and how to stop it",
  "An echo of your own voice in clips comes from something that plays your microphone back: sidetone, Listen to this device, virtual cables or monitoring.",
  "Something on your PC plays your microphone back to you, and that sound is recorded too.",
  [("Turn off what plays it back", ["**Windows**: Sound settings → your microphone → Properties → Listen → **Listen to this device** off.", "**Headset software** (SteelSeries Sonar, Elgato Wave Link, Logitech G HUB): sidetone or microphone monitoring off.", "**Voicemeeter or a virtual cable**: don't send your microphone to an output that you listen to.", "**OBS**: Audio monitoring of the microphone off."]),
   ("Friends hear themselves", ["Then their voices come out of your speakers and into your microphone. Use a headset, or turn on **Remove mic background noise** in **Settings → Audio**."]),
   ("Save a clip you already have", ["Open it, press [[U]] and turn down the track where the second voice is. Each source has its own."]),
   ("On Linux", ['A loopback plays the microphone back: <code>pactl list modules short | grep loopback</code> shows it, <code>pactl unload-module module-loopback</code> stops it.', '**EasyEffects** or a headset tool: monitoring of the microphone off.'])],
  [("Can Echo take it out by itself?", "No. Once the voice plays through an output it is the same sound as everything else there. It has to be turned off where it starts.")]),
 ("windows-protected-your-pc", "so-shield", "Windows protected your PC", "Why the blue box can show, and what to press.",
  "Windows protected your PC", "\"Windows protected your PC\" when installing Echo",
  "Echo's installer is signed. If SmartScreen still shows its blue box, it is because the certificate is new: More info, then Run anyway.",
  "Echo is signed, so most PCs don't show this box any more. If yours does:",
  [("Get past the box", ["Press **More info**, the small link under the text.", "Press **Run anyway** at the bottom.", "Only run an installer from <a href=\"/download\">echoclip.link/download</a> or from GitHub."]),
   ("Why it shows", ["SmartScreen trusts a file or a certificate after many people have run it. Echo's certificate is still new.", "It isn't a virus scan. Echo is open source, so anyone can read what it does: <a href=\"/code-signing\">Code signing policy</a>."]),
   ("No installer wanted?", ["The <a href=\"/download\">portable zip</a> needs no installation: unpack it and run EchoClip.exe."])],
  [("My antivirus flags Echo", "That is a false alarm. Tell us in the Discord which antivirus it is, then we can report it to them.")]),
 ("upload-or-link", "cloud", "An upload or link doesn't work", "Space, sign-in and links that ran out.",
  "An upload or a link doesn't work", "Upload or share link doesn't work in Echo: how to fix it",
  "Uploads and share links: sign in, space in Echo Cloud, links that expired, clips that don't play in Discord, and your own cloud.",
  "Look at the cloud button of the clip first. It says what the last try ran into.",
  [("An upload stops", ["You need to be signed in: **Settings → Cloud**. It is free and needs only your email.", "Is the space full? The bar is on the same page. Expired links still take space until you free it.", "Bad connection? Try again when it is back; the clip on your PC is safe.", "Look at <a href=\"/status\">the status page</a>."]),
   ("A link doesn't open", ["Links can end after a set time. Make a new one on the clip.", "A link with a password or a view limit asks for it or stops after that number.", "Was the clip deleted in the cloud, or the link switched off? Then the page says so."]),
   ("It doesn't play in Discord", ["A fresh link can need a moment until the video is ready.", "Delete the message and paste the link again: Discord keeps its first try."]),
   ("Your own cloud", ["Backups go to your own cloud in their original size. Share links always go through Echo Cloud, since those are the ones that play in Discord.", "Changed the password there? Remove it in **Settings → Cloud** and add it again."])],
  [("How long does a link last?", "As long as you choose on the clip, or until you stop sharing."),
   ("Do friends need an account?", "No, and no app either.")]),
]

RARE = '<p class="gd-rare">Installing on Windows and a blue box says Windows protected your PC? <a href="/help/windows-protected-your-pc">What to press</a></p>'

# ---------- games ----------
# slug, name, picture, lead, what Echo does with it, settings, moments, questions
GAMES = [
 ("counter-strike-2", "Counter-Strike 2", "clip-cs3", "Echo keeps the last minutes of your match ready. Press a key after the round and the clip is on your PC, named Counter-Strike 2.",
  [("Two keys", "30 seconds for one shot, 3 minutes for a whole round with the bomb ticking."), ("60 FPS at 1080p", "Smooth enough for flicks and still small enough for Discord. A higher rate only helps when you slow the clip down."), ("Voice chat on its own track", "Keep the callouts, and turn the rest of the call down afterwards.")],
  ["An ace, or the last two in a 1v2", "A defuse with a second left", "An AWP flick through a closing door", "A smoke that wins the round on its own", "A pistol round won against rifles", "The grenade that came straight back"],
  [("Does a clip show what the other team said?", "Echo records what you hear. Team voice is part of the game's sound.")]),
 ("overwatch-2", "Overwatch 2", "clip-ow1", "Play of the game only shows one moment. Echo keeps the last minutes, so every other one can be a clip too.",
  [("30 seconds is enough", "A team fight is short. Keep a second key with 3 minutes for the overtime push."), ("Bookmark the fight", "Tap the bookmark key when it happens and save later; the marker is on the clip."), ("60 FPS", "Fast heroes look choppy at 30.")],
  ["A five-hero ultimate", "A boop off the map", "The sleep dart that stopped the push", "Overtime held by one player", "A support outduelling a flanker"],
  [("Can I clip a replay?", "Yes. Echo records the screen, so a replay you watch in the game is a clip like any other.")]),
 ("minecraft", "Minecraft", "clip-mc1", "Java or Bedrock, vanilla or a modpack: if it is on your screen, a key saves it. Java versions are found by their window, so modded launchers work too.",
  [("A long key", "Building and raids take their time. Add a key for 5 or 10 minutes; a longer buffer costs disk space, not frames."), ("Games only", "Servers are long evenings. With Games only, Echo rests while Minecraft is closed."), ("Keep the voices", "Proximity chat mods play through the game, so they are on the game's track. Discord has its own.")],
  ["The creeper you didn't hear", "A clutch with a bucket of water", "The first dragon", "A build from empty to finished", "A PvP combo on a server", "The friend who pressed the wrong button"],
  [("Does it work with shaders and big modpacks?", "Yes. Echo records with your graphics card's encoder. If the pack already uses the whole card, take 60 FPS at 1080p or the Low preset."), ("Is Bedrock recorded too?", "Yes. If it gets another name than you want, look at Settings → Games.")]),
 ("star-wars-battlefront-2", "Star Wars Battlefront II", "clip-sw3", "Big battles, short moments. Echo holds the last minutes of the fight until you press the key.",
  [("3 minutes", "A vehicle or hero run is longer than you think when you look back."), ("High quality", "Snow, sparks and smoke need a higher bitrate than most games. Try High."), ("Only the game window", "Keeps chat popups out of the picture on Windows.")],
  ["A hero streak that clears a command post", "A starfighter duel", "A last-second capture", "A trooper beating a hero", "A view that looks like the film"],
  [("It runs through the EA app. Does that matter?", "No. Echo looks at the game's window, not at the launcher.")]),
 ("genshin-impact", "Genshin Impact", "clip-gi1", "Pulls, bosses and views. Echo keeps the last minutes ready, so you don't have to guess when it gets good.",
  [("A short key for pulls", "15 or 30 seconds catch the wish and your reaction."), ("60 FPS", "The game runs at up to 60, so recording faster only repeats frames."), ("Screenshot key", "A picture of the view in full resolution, without opening the photo mode.")],
  ["The gold star on the tenth wish", "A boss in one rotation", "The Abyss floor with seconds left", "A view after a long climb", "A co-op that went wrong"],
  [("Does it start the game's protection?", "Echo puts nothing into the game and reads nothing from it. It records the screen from outside, like any screen recorder.")]),
 ("fortnite", "Fortnite", "", "Echo keeps the last minutes of the match ready. One key after the fight and the clip is yours, with the build-up.",
  [("1 minute and 5 minutes", "One for the fight, one for the endgame."), ("60 FPS, or 120", "Builds and edits are fast. Record 120 only if your game stays above it."), ("Vertical", "The editor cuts a 9:16 version for TikTok and Shorts. Move the frame to what matters.")],
  ["The last elimination of the match", "A box fight won with one health", "A long sniper shot", "A squad wipe after a third party", "A glitch nobody believes"],
  [("Echo shows the launcher's name", "Start the match and look again. The game's own program is found as Fortnite.")]),
 ("roblox", "Roblox", "", "The best Roblox moments aren't planned. Echo keeps the last minutes ready in every experience.",
  [("1 minute", "Enough for a round or a jump scare. Add a longer key for obbies."), ("Standard preset", "1080p at 60 FPS is plenty, and clips stay small enough to send."), ("Microphone", "Roblox voice is in the game's sound, your own voice on the microphone track.")],
  ["The jump you finally made", "A jump scare with everyone screaming", "A round won on the last second", "A trade you can't believe", "Something completely broken"],
  [("Roblox has a record button. Why use Echo?", "Its button records from the moment you press it. Echo already has what happened before.")]),
 ("valorant", "Valorant", "", "A round is decided in seconds. Echo keeps them ready; press a key when it's over.",
  [("1 minute", "First contact to the defuse fits."), ("60 FPS at 1080p", "Enough for clips. Record 120 or more if you want slow motion."), ("Voice chat apart", "Keep your reaction, turn the party down.")],
  ["A 1v3 with the spike ticking", "An ace", "A ninja defuse", "An ability lineup that works", "An eco round won against a full buy"],
  [("Does Vanguard allow it?", "Echo records the screen through Windows, puts nothing into the game and reads nothing from it. We don't know of any problem, but we haven't tested it ourselves. Your game's rules come first.")]),
 ("league-of-legends", "League of Legends", "", "Forty quiet minutes and one fight. Echo keeps the last minutes, so you only save the fight.",
  [("2 or 3 minutes", "The setup before the fight is half of the clip."), ("60 FPS is plenty", "The camera moves slowly, so a longer clip is worth more than a higher rate."), ("Bookmark", "Mark the steal when it happens and cut it later.")],
  ["A pentakill", "A Baron steal", "A one against two under tower", "A fight turned around with one flash", "The base race"],
  [("Echo recorded the client", "The client and the game are two programs. Only the game's window counts as League of Legends.")]),
 ("dota-2", "Dota 2", "", "Forty minutes of farming and one teamfight. Echo keeps the last minutes ready, and auto-clips can save the triple kill for you.",
  [("2 minutes", "A teamfight with the smoke and the setup before it fits."), ("Bookmark", "Mark the Roshan steal when it happens and cut it later."), ("Voice chat apart", "Keep the shouting, turn the rest of the party down afterwards.")],
  ["A Rampage", "A Black Hole that wins the fight", "A Roshan steal", "A buyback that saves the throne", "The comeback from a 20k gold deficit"],
  [("Echo recorded the launcher", "Echo names a clip after the game's own window. Start a match and look again: it's found as Dota 2.")]),
 ("rocket-league", "Rocket League", "", "Goals, saves and own goals. Echo keeps them ready, and a button combo on the controller saves them.",
  [("30 seconds", "A goal with its build-up fits."), ("Use the controller", "Settings → Capture Hotkeys → Controller: a combo saves a clip without touching the keyboard."), ("60 FPS", "Fast ball, fast camera.")],
  ["A ceiling shot", "An epic save on the line", "A flip reset that went in", "The zero-second goal", "The perfect pass to nobody"],
  [("Which controllers work?", "Xbox-style ones. A PlayStation controller needs Steam Input or DS4Windows.")]),
 ("gta-5-fivem", "GTA V and FiveM", "", "Chases, heists and roleplay. Echo keeps up to the last 20 minutes ready, enough for a whole scene.",
  [("A long key", "Roleplay scenes need 5 to 20 minutes. The buffer needs disk space: about 1.5 GB for 10 minutes at Standard."), ("Sound apart", "Keep the voices in the game, turn your Discord down in the editor."), ("Light", "Modded servers are heavy. Echo records on the card's encoder and uses ~81 MB of memory in the background.")],
  ["A chase that goes sideways", "A heist that almost worked", "The bike landing", "A roleplay scene worth a story", "Physics doing what it wants"],
  [("Are FiveM clips kept apart from GTA V?", "Yes, FiveM has its own name and folder. Older clips that went into the GTA V folder can be moved in Settings → Games.")]),
 ("apex-legends", "Apex Legends", "", "Fights roll into the next one. Echo keeps the last minutes, so the third party is in the clip too.",
  [("2 minutes", "Long enough for the fight and the one right after."), ("60 FPS, or 120", "Slides and wall jumps look better above 60, if the game stays there."), ("Vertical", "Cut a 9:16 version for TikTok in the editor.")],
  ["A squad wipe alone", "A third party that worked", "A zipline escape", "A respawn and the comeback", "The last shot of the final ring"],
  [("Can I clip with a controller?", "Yes, with a button combo. Set it in Settings → Capture Hotkeys → Controller.")]),
]

# ---------- auto-clips ----------
# slug: (what Echo saves by itself, what to do once, the same in a few words for the question). Same words as Settings > Auto-clips in the app (autoclip/*.rs).
AUTO = {
 "counter-strike-2": (["An ace, 4 or 3 kills in one round", "Knife and Zeus kills", "Every kill or 2 in a round, if you switch them on"],
   "Echo puts a small file into the game's cfg folder (Valve's Game State Integration). Restart the game once.", "an ace, 3 or 4 kills in a round, and knife and Zeus kills"),
 "dota-2": (["Rampage, Ultra kill and Triple kill", "Victory", "Double kills or every kill, if you switch them on"],
   "Echo puts a small file into the game's cfg folder. Add -gamestateintegration to Dota 2's launch options in Steam once.", "a Rampage, Ultra kill or Triple kill, and a victory"),
 "rocket-league": (["Goals, epic saves and hat tricks", "Every save, assists and demolitions, if you switch them on"],
   "Echo switches on the game's own Stats API in its settings file. Restart the game once. Steam or Epic on Windows, Steam (Proton) on Linux.", "goals, epic saves and hat tricks"),
 "minecraft": (["Challenges and goals reached", "Killing another player", "Every advancement, or when you die, if you switch them on"],
   "Read from the Java Edition log, with the game in English. Bedrock isn't covered.", "challenges, goals reached and killing another player (Java Edition)"),
}

# ---------- other guides ----------
GUIDE = [
 ("clip-on-pc", "save-clip", "How to clip on PC", "Install, play, press one key. Windows and Linux.",
  "How to clip on PC", "How to clip on PC: save what just happened with one key",
  "How to clip games on a PC: a recorder that keeps the last minutes ready, one key to save them, then trim and share. Step by step with Echo, and what else there is.",
  "Clipping means saving something that already happened. Echo keeps the last minutes ready while you play, so one key can save them.",
  [("Set it up once", 1, ["<a href=\"/download\">Download Echo</a> for Windows or Linux and start it. It needs no account.", "The short setup asks for your save key, microphone and quality. Standard is right for most PCs.", "Leave **Start with your PC** on, so it's there when something happens."]),
   ("Clip", 1, ["Play. Echo records in the background with your graphics card.", "Something happened? Press [[Alt]] [[F10]] for the last 30 seconds or [[Alt]] [[F11]] for the last 3 minutes.", "A popup says Clip saved. The clip is in Echo's library, sorted by game."]),
   ("Cut and send", 1, ["Open the clip and cut it to the moment. Add captions or make it vertical if you like.", "**Copy** puts it on the clipboard in a size that fits Discord. Paste it into a chat.", "Or make a **share link**. It plays right in the chat, and friends need no app."]),
   ("How long should a clip be?", 0, ["30 seconds for a kill or a goal, 1 to 3 minutes for a round, 5 to 20 for a whole scene.", "Each key has its own length, so you don't have to choose one.", "The buffer is as long as your longest key. On Windows it is on your drive, so a long one costs no memory."]),
   ("Other ways", 0, ["**NVIDIA app and AMD Software** have an instant replay for their own cards. Light, with few extras.", "**Xbox Game Bar** is already in Windows, with fewer settings.", "**OBS** has a replay buffer and can do nearly everything. You set up scenes and encoders yourself.", "More: <a href=\"/medal-alternative\">clip apps compared</a>."])],
  [("Can I clip something that happened before I pressed the key?", "Yes, as long as Echo was running and it isn't longer ago than your longest clip length."),
   ("Does clipping cost frames?", "Very few. Echo records with the video encoder of your graphics card: about 1 % CPU on gaming PCs, about 3-4 % on built-in graphics."),
   ("Is there a watermark?", "Clips and full-size copies are clean. A small Echo logo is on editor exports, Discord-size copies and share links, and you can turn it off.")]),
 ("discord-without-nitro", "discord-chat", "Clips on Discord without Nitro", "What fits in 20 MB, and what a link does instead.",
  "Clips on Discord without Nitro", "How to send clips on Discord without Nitro",
  "Clip too big for Discord? Without Nitro it takes files up to 20 MB. How long a clip can be, how to shrink one to fit, and when a link that plays in the chat is better.",
  "Without Nitro, Discord takes files up to 20 MB. A 1080p clip of 30 seconds has about 45 MB. Two ways around it:",
  [("Copy a version that fits", 1, ["In Echo's library, press the arrow next to **Copy**.", "Pick **Discord Free** (20 MB). Nitro Basic is 50 MB, Nitro 1 GB, and you can type any other size.", "Paste it into the chat. Your original clip stays as it is."]),
   ("Or send a link", 1, ["Press the cloud button on the clip and **Create share link**.", "Paste the link. The clip plays in the chat, with no upload limit.", "The clip is uploaded to Echo Cloud: 5 GB are free."]),
   ("Which one?", 0, ["**Under half a minute**: a copy looks good and stays in Discord.", "**Longer**: a link. Squeezed into 20 MB, a 2-minute clip gets about 1 Mbps and looks soft.", "**Cut first.** Every second less makes the rest sharper."]),
   ("How big is a clip?", 0, ["Standard, 1080p and 60 FPS at 12 Mbps: about 90 MB a minute.", "Low, 720p and 30 FPS at 6 Mbps: about 45 MB a minute."])],
  [("Why does my clip not play in Discord?", "AV1 and HEVC files don't play for everyone. Echo's copy for Discord does."),
   ("Do friends need Echo for the link?", "No. It opens in the chat or in any browser.")]),
 ("clips-for-tiktok", "ed-vertical", "Clips for TikTok and Shorts", "Cut to 9:16 and choose what stays in view.",
  "Clips for TikTok and Shorts", "How to make gaming clips for TikTok, Shorts and Reels",
  "Turn a game clip into a vertical 9:16 video for TikTok, YouTube Shorts and Instagram Reels: cut, choose the frame, add captions, export.",
  "TikTok, Shorts and Reels are vertical. Echo's editor cuts your clip to 9:16 without another program.",
  [("Make it vertical", 1, ["Open the clip in the editor and cut it so that it starts right before the action.", "Turn on **Vertical** and drag the yellow frame to what should stay in view.", "Export. The file is in your clips folder, ready to upload."]),
   ("Make it work without sound", 0, ["**Captions** listens to your microphone and voice chat and writes the words, on your PC. Read them once and fix names.", "One short line of text at the top tells people what to look for."]),
   ("Keep it short", 0, ["Start with the moment, not with the walk there.", "15 to 30 seconds is enough for most clips.", "Slow down the one second that matters instead of the whole clip."])],
  [("Does the original change?", "No. An export is a new file next to the clip."),
   ("Can Echo upload it for me?", "No. Upload the file in the app or on the site of TikTok, YouTube or Instagram.")]),
 ("game-and-voice-apart", "headset", "Game and voice chat apart", "Keep your friends in the clip, or leave them out.",
  "Game and voice chat apart", "Record game sound and Discord on separate tracks",
  "Echo saves game, voice chat, browser, music and microphone on tracks of their own. How to turn one down after the clip is saved.",
  "Echo saves the game, voice chat, browser, music and your microphone apart. So you can decide afterwards.",
  [("Turn one down", 1, ["Open a clip and press [[U]]. Every source has its own row.", "Mute a row, or change its volume up to 500 %.", "Save, or export a copy."]),
   ("What lands where", 0, ["**Game**: everything the game plays, its own voice chat too.", "**Voice chat**: Discord, TeamSpeak, Mumble and more. Teams, WhatsApp or Steam only during a call, so their pings stay out.", "**Browser** and **Music**: YouTube, Twitch, Spotify and the like.", "**Microphone**: you. With push-to-talk, a mute key and noise removal.", "The first track is the mix of all of them. That is the one other players use."]),
   ("Choose before", 0, ["**Settings → Audio → Mix** sets how loud each one is in new clips.", "**Per-app tracks** must be on for the separate rows. It is by default."])],
  [("Does it work on Windows 10 and Linux?", "Yes, both."),
   ("A row is missing", "The editor hides rows without sound. The app probably wasn't open when you saved the clip.")]),
]

# ---------- features: every group, every line ----------
FEATURES = [
 ("recording", "Recording", [
  ("One key", "Saves what just happened. Each key has its own length, from 10 seconds up."), ("Up to 20 minutes back", "Or any length you type, up to 30 minutes."), ("Record", "Films from the moment you press it, with its own quality."), ("Bookmark key", "Marks a moment while you play. The marker is on the next clip or recording."), ("Screenshot key", "A picture in full resolution, next to your clips."), ("Controller", "A button combo on an Xbox-style pad saves a clip."), ("Auto-clips", "Off until you switch them on. CS2, Dota 2, Rocket League, Minecraft and Steam achievements save a clip by themselves on kills, goals and other big moments. They use what the game reports itself and never read its memory."), ("On the graphics card", "NVIDIA, AMD and Intel encoders; H.264, HEVC or AV1."), ("30 to 165 FPS", "720p, 1080p, 1440p or your screen's own resolution."), ("HDR", "Echo turns it into normal colours by itself."), ("Whole monitor or game window", "On Windows, only the game's own window if you like."), ("Desktop + games, or games only", "Record all the time, or only while a game or a voice call is on."), ("Privacy key", "Pauses and empties the buffer."), ("Quiet when you're away", "Pauses while you're idle, and goes on when you're back."), ("Self-test", "Checks the picture and every audio track in 6 seconds.")]),
 ("sound", "Sound", [
  ("Seven tracks", "The mix, desktop, microphone, game, voice chat, browser and music."), ("Any voice chat", "Discord, TeamSpeak, Mumble, Steam and more."), ("Microphone", "Push-to-talk, a mute key and noise removal."), ("The mix", "How loud each source is in a clip, before you save."), ("Afterwards", "Every track from silent to 500 % in the editor.")]),
 ("editor", "Editor", [
  ("Trim and cut out", "Keep the moment, or take pieces out of the middle."), ("Auto captions", "Written on your PC from your voice and the voice chat."), ("Text, boxes, blur, images", "On the picture, as long as you want."), ("Vertical 9:16", "For TikTok, Shorts and Reels. Drag the frame to what matters."), ("Montages", "Several clips, music and text in one video."), ("GIF", "Turns a moment into a moving picture."), ("Speed, freeze and zoom", "Slow down or hold the second that counts."), ("Undo", "Undo any step. The original clip is never changed.")]),
 ("library", "Library", [
  ("Sorted by game", "Clips get the game's name, and a folder of their own if you like."), ("Favourites, tags and notes", "Filter by any of them, or search."), ("Clips saved twice", "Echo finds them, plus very short clips and the biggest ones."), ("Shrink old clips", "To about half the size while your PC is idle."), ("Auto-delete", "Off until you turn it on. Favourites always stay."), ("Bring in old clips", "From Medal, SteelSeries Moments, Outplayed or any folder, with their dates.")]),
 ("sharing", "Sharing", [
  ("Copy for Discord", "20 MB, 50 MB, 1 GB or your own size."), ("Share links", "Play right in Discord. Friends need no app and no account."), ("Public clips", "Off until you choose it for a clip. With likes and comments."), ("Profile", "Your own page with the clips you pin, your own colours, frames and boxes, a song visitors can play, and a comment wall if you want one."), ("Community", "Browse public clips by game, follow people and comment. Only what you make public shows up."), ("Link extras", "Own name, password, view limit and numbers with Echo Premium.")]),
 ("cloud", "Cloud", [
  ("Echo Cloud", "5 GB free. Clips from one PC show up on your others."), ("Your own cloud", "Google Drive, MEGA, pCloud, Filen, WebDAV, SFTP, S3 or a NAS, for free."), ("Several at once", "New clips go where there's room."), ("Free up space", "Keeps the clip in the cloud and the card in your library.")]),
 ("app", "The app", [
  ("Light", "~81 MB of memory while it records in the background."), ("No account, no ads", "Only links and cloud backups need an account."), ("20 languages", "The app and this website."), ("Themes", "Colours, accent and Echo's own sounds."), ("Updates itself", "While nothing is running, and it comes back in the tray."), ("Open source", "GPL-3.0. The Windows files are signed.")]),
 ("inside", "What Echo is built with", [
  ("App", "A native Rust app; on Windows its interface is built with Slint. No web view, no bundled browser."), ("Playback", "Clips play hardware-decoded with mpv; FFmpeg comes alongside for video."), ("Recording", "Your graphics card's encoder; on Linux through gpu-screen-recorder."), ("Linux", "Wayland (KDE), PipeWire or PulseAudio; as a Flatpak or an AppImage.")]),
]

def build(make, icon, CHECK):
    made = []
    def done(p, prio): made.append((p, prio))
    def rows(L, icons=True):
        return '<div class="gd-list">' + "".join(f'<a href="{u}">{icon(i)}<span><b>{H.escape(t)}</b><span>{H.escape(d)}</span></span></a>' for i, t, d, u in L) + "</div>"
    def faq(Q, h="Questions"):
        if not Q: return ""
        half = (len(Q) + 1) // 2
        col = lambda q: '<div class="faq span-6">' + "".join(f"<details open><summary>{H.escape(a)}</summary><p>{b}</p></details>" for a, b in q) + "</div>"
        return f'\n<section id="questions"><div class="wrap"><h2>{h}</h2><div class="grid grid--2 ec-faq">{col(Q[:half])}{col(Q[half:]) if Q[half:] else ""}</div></div></section>'
    def hero(h1, lead, crumb="", pic="", btn=True):
        c = f'<p class="gd-crumb">{crumb}</p>' if crumb else ""
        b = '<div class="dl"><a class="btn btn--primary primary" href="/download">Download Echo</a></div>' if btn else ""
        p = f'<div class="gd-pic"><img src="/img/{pic}.webp" srcset="/img/{pic}-300.webp 300w, /img/{pic}.webp 405w, /img/{pic}-810.webp 810w, /img/{pic}-1216.webp 1216w" sizes="(max-width: 1023px) 92vw, 46vw" alt="" width="405" height="228" fetchpriority="high"></div>' if pic else ""
        return f'\n<section class="sub-hero gd-hero{" gd-hero--pic" if pic else ""}"><div class="wrap"><div>{c}<h1>{H.escape(h1)}</h1><p class="lead">{kb(lead)}</p>{b}</div>{p}</div></section>'
    def steps(L, numbered):
        tag = "ol" if numbered else "ul"
        return f'<{tag} class="gd-steps{" gd-steps--n" if numbered else ""}">' + "".join(f"<li>{kb(x)}</li>" for x in L) + f"</{tag}>"
    strip = lambda Q: [(a, kb(b)) for a, b in Q]

    # help
    # "Windows protected your PC" hardly shows since Echo is signed: a line under the list, not a card in it
    hub = rows([(h[1], h[2], h[3], f"/help/{h[0]}") for h in HELP if h[0] != "windows-protected-your-pc"]) + RARE
    common = [("Is Echo free?", "Yes. The app is free, and so is an Echo Cloud account with 5 GB. You only pay if you want more cloud space."),
              ("What do I need to run Echo?", "Windows 10 (version 1903 or newer) or Windows 11, 64-bit, or a current 64-bit Linux. And a graphics card with a video encoder: practically every NVIDIA, AMD or Intel card from the last eight years. More on <a href=\"/download\">the download page</a> and on <a href=\"/linux\">Echo for Linux</a>."),
              ("Are my clips uploaded?", "No. They stay on your PC until you make a link, or turn on a cloud."),
              ("How do I uninstall Echo?", "Like any other program. Your clips folder isn't touched."),
              ("How do I delete my account?", "In Echo: Settings → Cloud → Delete account. Your links and cloud copies go with it. The clips on your PC stay."),
              ("How does Echo update?", "The Windows installer and the AppImage update themselves. The Flatpak updates through your software store.")]
    ways = ('\n<section id="ask"><div class="wrap"><h2>Still stuck?</h2><div class="grid">'
            '<div class="card"><h3>Send it from Echo</h3><p>Settings → App Settings → Send feedback. You can attach Echo\'s log to it. Passwords, keys and email addresses are taken out first.</p></div>'
            f'<div class="card"><h3>Ask in the Discord</h3><p>The help forum there is a good place to ask, and someone may have had the same problem. <a href="{DISCORD}">Join the Echo Discord</a></p></div>'
            '<div class="card"><h3>Write an email</h3><p><a href="mailto:support@echoclip.link">support@echoclip.link</a>. We usually answer within a day or two.</p></div></div></div></section>')
    make("help.html", "Help and fixes - Echo", "Help for Echo: no sound, a key that does nothing, black or stuttering clips, games that aren't recognised, where clips are, and how to reach us.",
         hero("Help", "Something isn't working? Pick what you see. Each page starts with the most likely cause.", btn=False)
         + f'\n<section id="fix"><div class="wrap"><h2>Fix a problem</h2>{hub}</div></section>' + faq(common, "Common questions") + ways,
         faq=common, crumbs=[("Help", "/help")], updated="")
    done("help.html", "0.7")
    for slug, ic, ht, hl, h1, title, desc, lead, secs, Q in HELP:
        body = hero(h1, lead, '<a href="/help">Help</a>', btn=False)
        body += '\n<section id="steps"><div class="wrap"><div class="gd-secs">' + "".join(f"<div><h2>{H.escape(t)}</h2>{steps(L, False)}</div>" for t, L in secs) + "</div></div></section>"
        others = [(h[1], h[2], h[3], f"/help/{h[0]}") for h in HELP if h[0] != slug][:6]
        body += faq(strip(Q)) + ways + f'\n<section id="other"><div class="wrap"><h2>Something else?</h2>{rows(others)}</div></section>'
        make(f"help/{slug}.html", title + (" - Echo" if "Echo" not in title else ""), desc, body, faq=strip(Q), crumbs=[("Help", "/help"), (h1, f"/help/{slug}")])
        done(f"help/{slug}.html", "0.5")

    # guides
    pics = [g for g in GAMES if g[2]]
    rest = [g for g in GAMES if not g[2]]
    grid = '<div class="gd-games">' + "".join(
        f'<a class="gd-game" href="/guides/{g[0]}"><img src="/img/{g[2]}.webp" srcset="/img/{g[2]}-300.webp 300w, /img/{g[2]}.webp 405w, /img/{g[2]}-810.webp 810w" sizes="(max-width: 639px) 92vw, 30vw" alt="" loading="lazy" width="405" height="228"><b>{H.escape(g[1])}</b></a>' for g in pics)
    grid += '<div class="gd-more"><b>More games</b><p>' + " ".join(f'<a href="/guides/{g[0]}">{H.escape(g[1])}</a>' for g in rest) + "</p></div></div>"
    general = rows([(g[1], g[2], g[3], f"/guides/{g[0]}") for g in GUIDE] + [("ed-export", "Clipping on a low-end PC", "The lightest settings, and what each one costs.", "/low-end-pc"), ("globe", "Clipping on Linux", "Four tools, and which one to pick.", "/clip-games-on-linux")])
    other = rows([("ai-import", "Echo vs Medal", "Measured on the same PC.", "/vs-medal"), ("ai-import", "Medal alternatives", "What each one is good at.", "/medal-alternative"), ("ai-import", "Steam recording", "What it does, and what it keeps inside Steam.", "/steam-recording"),
                  ("ai-import", "Medal on Linux", "What works there instead.", "/medal-on-linux"), ("ai-import", "ShadowPlay on Linux", "Instant replay on any card.", "/shadowplay-on-linux"), ("ai-import", "MedalEncoder.exe", "What it is and why it uses the CPU.", "/medalencoder-exe")])
    make("guides.html", "Guides: clip, edit and share your games - Echo", f"How to clip on PC and Linux, guides for {len(GAMES)} games, clips for Discord and TikTok, separate sound tracks, and other recorders compared.",
         hero("Guides", "How to record, cut and share clips. One page per question.", btn=False)
         + f'\n<section id="start"><div class="wrap"><h2>Start here</h2>{general}</div></section>\n<section id="games"><div class="wrap"><h2>How to clip your game</h2>{grid}</div></section>\n<section id="compare"><div class="wrap"><h2>Other recorders</h2>{other}</div></section>',
         crumbs=[("Guides", "/guides")], updated="")
    done("guides.html", "0.7")
    for slug, ic, ht, hl, h1, title, desc, lead, secs, Q in GUIDE:
        body = hero(h1, lead, '<a href="/guides">Guides</a>')
        body += '\n<section id="steps"><div class="wrap"><div class="gd-secs">' + "".join(f"<div><h2>{H.escape(t)}</h2>{steps(L, n)}</div>" for t, n, L in secs) + "</div></div></section>" + faq(strip(Q))
        body += f'\n<section id="other"><div class="wrap"><h2>More guides</h2>{rows([(g[1], g[2], g[3], f"/guides/{g[0]}") for g in GUIDE if g[0] != slug] + [("ai-game", "How to clip your game", f"{len(GAMES)} games, with settings that suit them.", "/guides#games")])}</div></section>'
        make(f"guides/{slug}.html", title + " - Echo", desc, body, faq=strip(Q), crumbs=[("Guides", "/guides"), (h1, f"/guides/{slug}")])
        done(f"guides/{slug}.html", "0.6")
    for slug, name, pic, lead, sets, moments, Q in GAMES:
        Q = strip(Q) + [("Does Echo change anything in the game?", "No. It records the screen and the sound from outside and puts nothing into the game."),
                        ("The clip is too big for Discord", 'Press the arrow next to Copy and pick your limit, 20 MB without Nitro. More: <a href="/guides/discord-without-nitro">Clips on Discord without Nitro</a>.')]
        auto = AUTO.get(slug)
        if auto:
            Q.insert(0, (f"Can Echo clip {name} by itself?", f"Yes. Switch on Settings → Auto-clips → {name}, and Echo saves a clip when the game reports it: {auto[2]}. Echo only reads what the game reports and never touches its memory or screen."))
        if not any("frames" in q[0] for q in Q):
            Q.append(("Does it cost frames?", "Very few. Echo records with your graphics card's encoder: about 1 % CPU on gaming PCs, about 3-4 % on built-in graphics."))
        body = hero(f"How to clip {name}", lead, '<a href="/guides">Guides</a> / <a href="/guides#games">Games</a>', pic)
        body += ('\n<section id="steps"><div class="wrap"><h2>In four steps</h2><div class="gd-four">'
                 f'<div><i>1</i><h3>Install Echo</h3><p>Free on Windows and Linux, without an account. It sits in the tray.</p></div><div><i>2</i><h3>Play</h3><p>Echo records in the background. Clips get the name {H.escape(name.split(" and ")[-1])}.</p></div>'
                 '<div><i>3</i><h3>Press your key</h3><p>Press it after the moment. It saves what just happened.</p><p class="gd-key"><kbd>Alt</kbd><kbd>F10</kbd> 30 seconds</p></div><div><i>4</i><h3>Cut and send</h3><p>Copy a size that fits Discord, or make a link that plays in the chat.</p></div></div></div></section>')
        if auto:
            body += ('\n<section id="auto"><div class="wrap"><h2>Or let Echo clip it</h2><p class="lead">Auto-clips save a clip by themselves when the game reports a big moment. '
                     'They are off until you switch them on in <b>Settings → Auto-clips</b>.</p><ul class="gd-mom">' + "".join(f"<li>{CHECK}{H.escape(m)}</li>" for m in auto[0])
                     + f'</ul><p class="fine">{H.escape(auto[1])}</p></div></section>')
        body += '\n<section id="settings"><div class="wrap"><h2>Settings that suit it</h2><div class="grid">' + "".join(f'<div class="card"><h3>{H.escape(a)}</h3><p>{H.escape(b)}</p></div>' for a, b in sets) + "</div></div></section>"
        body += '\n<section id="moments"><div class="wrap"><h2>Worth a clip</h2><ul class="gd-mom">' + "".join(f"<li>{CHECK}{H.escape(m)}</li>" for m in moments) + "</ul></div></section>" + faq(Q)
        body += '\n<section id="other"><div class="wrap"><h2>Other games</h2><p class="gd-chips">' + " ".join(f'<a href="/guides/{g[0]}">{H.escape(g[1])}</a>' for g in GAMES if g[0] != slug) + "</p></div></section>"
        make(f"guides/{slug}.html", f"How to clip {name} on PC - Echo", f"How to clip {name} on PC with Echo, free on Windows and Linux: the save key{', auto-clips that save the big moments by themselves' if auto else ''}, settings that suit the game, sound tracks, and sending clips on Discord.",
             body, faq=Q, crumbs=[("Guides", "/guides"), (f"How to clip {name}", f"/guides/{slug}")], **({"updated": "3 December 2026"} if auto else {}))
        done(f"guides/{slug}.html", "0.5")

    # features
    body = hero("Everything Echo does", "A free clip recorder for Windows and Linux. Press one key and the last minutes become a clip to cut and share.")
    body += '\n<section><div class="wrap"><nav class="gd-jump" aria-label="Sections">' + " ".join(f'<a class="m-link m-link--bare" href="#{i}">{H.escape(t)}</a>' for i, t, _ in FEATURES) + "</nav></div></section>"
    for i, t, L in FEATURES:
        body += f'\n<section id="{i}"><div class="wrap"><h2>{H.escape(t)}</h2><div class="gd-feat">' + "".join(f"<div><h3>{H.escape(a)}</h3><p>{H.escape(b)}</p></div>" for a, b in L) + "</div></div></section>"
    body += '\n<section><div class="wrap"><div class="dl"><a class="btn btn--primary primary" href="/download">Download Echo</a><a class="btn btn--secondary" href="/changelog">What\'s new</a></div></div></section>'
    make("features.html", "Features: everything Echo does", "Every feature of Echo, the free clip recorder for Windows and Linux: recording, sound tracks, editor, library, Discord copies, share links and cloud backup.", body, crumbs=[("Features", "/features")])
    done("features.html", "0.7")
    return made
