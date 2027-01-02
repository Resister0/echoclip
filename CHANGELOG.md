# Changelog

Everything that changed in Echo, newest first. Each section is one published version (or a group of small
internal builds). Release builds since the open-source switch come from this repository's GitHub Actions.

## 2.0.75 - 2 Jan 2027
### Fixed
- Windows: a portrait monitor is upright in clips, recordings and screenshots, as the main or the second monitor. It came out sideways and squeezed
- A clip is saved when HEVC is picked but the recording was still H.264, for example right after changing the setting
- Linux: when the graphics card's encoder can't be opened, Echo tries H.264 and then the processor instead of not recording

## 2.0.73 - 2 Jan 2027
### New
- Windows: games at a stretched resolution (1280×1024, 1440×1080) come out stretched in your clips, like on your screen, without black bars. Settings > Quality > Stretched resolutions turns it off (thanks to dhawal-ss)
### Fixed
- Windows: thin coloured lines, like red on blue, are smoother on graphics cards that made them jagged
- An update never ends a recording that started in the seconds before Echo restarts, or one that is still being saved
- Recording you paused yourself stays paused after an update
- Linux (X11, for example Linux Mint): a PC whose graphics chip refuses to record uses the processor now, before it recorded nothing. Small Intel chips with only a low-power encoder record with that one
- A recorder that runs but never writes anything is restarted, every clip was empty until you did it yourself
- Windows: desktop apps that fill the whole screen, like Cursor, Arke or Remote Desktop, no longer count as games, and the wrong entries leave your games list (thanks to AMDphreak)
- Windows: the Game sound track works for VR games in a small window, and for a game in the background when the recorder starts again (thanks to FunkyFriz)

## 2.0.72 - 1 Jan 2027
### New
- Editor: crop a video to any shape. The 9:16 button is called Crop now and has 9:16, 4:5, 1:1, 4:3, 16:9, 21:9 and your own, then you drag the frame to where you want it
- Editor: "Pitch follows the speed" on a piece or layer that plays faster or slower, so the sound goes higher or deeper with it (off by default)
- Profile pages: boxes can stand above your featured clip
### Changed
- Custom theme: your own highlight colour is used for everything you pick, like ticks, selected clips, filters and the open page in the sidebar
### Fixed
- Echo Profile > On your page: Remove works again
- A pinned clip that only has a link plays from your profile, it said it wasn't on the Community page
- Blurry text in the quality presets, in the Copy and Share menus and in the message with the loading bar at a screen scale of 115 or 125 %
- Linux AppImage on Ubuntu 26.04 and others with ffmpeg 8.0: a clip's sound could be missing because it began hours after the picture

## 2.0.71 - 31 Dec 2026
### New
- Clips by voice (Settings > Hotkeys > Voice, off by default): your own phrases, each with its own clip length and switch, for example "Echo clip it" for 30 seconds and "Echo save the round" for 5 minutes. The test shows how loud your mic is and which phrase Echo heard
- Choose which drive the replay buffer is on (Settings > Quality). Echo makes a folder of its own there, and goes back to the usual one when the drive isn't there
- Echo Premium: give a share link its own name right in the share menu, like echoclip.link/s/my-clip
- Editor: what you've picked on the timeline has white lines and ends in every theme (dark ones in light themes), like the trim ends in the player
- Setup: nothing is picked for you on the Community step, Next waits for your choice
- New Year theme (in place of Halloween; whoever uses Halloween keeps it) and a Confetti background effect (Settings > Appearance)
### Fixed
- Trimmed AV1 clips were blurry for about a second at their start on NVIDIA and AMD cards (Windows). Trim the original again to get a sharp one
- Windows: a crash when a monitor was turned off or unplugged at the wrong moment
- Linux: the player works next to NVIDIA's driver after one restart where it said "static TLS block", and Echo says so when the graphics driver isn't running
- Linux: when Echo's Flatpak can't record because it lacks the part for a new NVIDIA driver, the message says so and how to fix it
- Copying a share link takes its current name along, also one you gave it on the website or another PC
- Copying a share link again no longer changes when it expires
- Trimming an AV1 clip could hang forever, about once in 80 times on a fast processor
- The save key works in games while Shift, Ctrl or Alt is held too, for example while sprinting
- Windows: the save key keeps working when Windows drops Echo's keyboard access under heavy load
- Editor: export a project again and the new file is named after the export you opened, not after the original clip
- Editor: the Snap button is as high as the buttons next to it, and all of it lights up
- Editor in light themes: no white strip next to the video, and the picked button in the side panel can be read

## 2.0.70 - 30 Dec 2026
### New
- Second monitor (Settings > Quality, off by default): each clip and recording gets a second file with your other monitor, at the same moments and with the same sound. It's never uploaded by itself
### Changed
- The main buttons, like "Copy for Discord", are bluer in the themes Violet, Midnight and Light, the same as on the website
- Long recordings are ready right after you stop them. Echo writes the finished file while it records now, where it used to copy the whole recording once more afterwards, which could take hours on a hard drive
- NVIDIA cards on Windows, H.264: recording takes less of the graphics card (59 % before and about 40 % now on an RTX 3070 at 1440p, 60 FPS)
- The soft colours of a profile's banner and glow are drawn another way, against dark dots that Radeon RX 9000 cards showed in them
- Community: a clip you open from somebody's profile no longer starts the next one by itself
- Recordings: apps that play on another device than your main one are mixed in only for the time they did
### Fixed
- Clips edited in Echo no longer show the Echo logo twice on their share page, in Discord copies and in GIFs
- Recordings no longer have Echo's own clip sound in them
- Linux: Echo could crash when you closed it to the tray while a Community clip was on screen
- Choosing a clips folder Echo can't write to says so right away. Before, you found out when a clip couldn't be saved
- When Windows' ransomware protection keeps Echo out of your clips folder, the clip is kept in another folder and moves over later. It was lost before, and Echo asked whether your drive was connected. The status card says it too
- A finished clip that couldn't get its name is no longer deleted after an hour, Echo tries again later

## 2.0.69 - 29 Dec 2026
### New
- Your own icon for a folder: right-click it in the Library and choose Change icon
- Select several clips by dragging a box over them in the Library: start on an empty spot beside the clips
### Changed
- Community: "Best this week" is called "Best of the last 7 days" now, because that is what it counts
- Folders you made or brought in from another app find their game's icon more often: when Steam has the game installed, or Echo saw it under a slightly different name
- Windows: Echo's log says how busy Echo keeps your graphics card, and with what. It is only in the log, and we see it when you press "Send log"
### Fixed
- Community: a playing clip used the graphics card more than it had to on screens over 60 Hz
- Windows: the next clip in Community no longer starts by itself while a game or another window covers Echo
- Windows: a game whose icon couldn't be read the first time never got one
- Windows: the graphics driver can't change the contrast or colours of a recording by itself any more
- Linux: clips could be choppy when recording started while a Windows game was already running through Wine or Proton
- Linux: the clip keys did nothing on some PCs while a YubiKey or another security key was plugged in
- Windows: Echo could still crash and start again on NVIDIA cards, mostly when recording stopped or a setting changed
- Windows: the player didn't start with some very old graphics drivers
- With the replay buffer in memory, two pieces of a clip could change places after the PC stood still for a few seconds
- Windows: a PC whose graphics card is too old to record says so, instead of asking for a driver update that can't help

## 2.0.68 - 28 Dec 2026
### New
- Echo in Arabic (العربية): Settings > Appearance > Language
- Upload several clips at once: select them in the Library (Ctrl + A takes all of them) and click Upload. They go to Echo Cloud or your own cloud or server one after another, also when "Upload automatically" is off
- Clips with music in Echo Cloud: after a copyright claim only the music can be turned off on your link. The game and the voices stay (for clips uploaded from this version on)
### Changed
- Updates: the download shows how far it is and how fast, and goes on where it stopped when the connection breaks off
- Updates after this one download from Echo's own storage first, and from GitHub when that doesn't work: much faster right after a release for many people
- Discord says "lightweight game clipper with instant replays" when the mouse is on Echo's logo in your status
- Turning Echo's logo on clips off says that it's free
- Linux: sharper text (in betas for now, not in the Flatpak)
- The logo on clips and share links waits a moment before it comes in, then the fox rolls into its place and its ears spring up. On a share link it does so each time the clip starts again
- Trim: the box "Exact" is gone. Every trim starts exactly where you set it, MKV and WebM clips now too
- Settings > App Settings: the language for captions is called "Caption language" now. Echo's own language is under Appearance
### Fixed
- Other languages: the box in the sidebar that offers an update was in English
- An update that can't be downloaded says so in plain words, and an internet break of up to a minute and a half in the middle of it is waited out
- Other languages: the line under the clip on Home mixed up the game and the time ("vor FiveM · 3 Std."), and the time under screenshots was in English
- Windows, NVIDIA: Echo could crash when recording stopped or started again
- FiveM's logo was missing its top on Community pages, a few other games' logos had parts missing too
- A copy of a clip under a second got a bit longer when it has Echo's logo on it
- Linux: Echo could lose its icon in the taskbar and Alt+Tab after it was closed to the tray and opened again
- Linux, KDE: the old logo stayed in the taskbar and Alt+Tab until you logged in again
- Linux Flatpak: Counter-Strike 2 and Dota 2 from Steam are found the first time, and games you added by hand are found by their sound too

## 2.0.67 - 27 Dec 2026
### New
- Echo has a new logo: a sleeping fox. Top left in the window it takes your theme's colours
- Editor page next to Home and Library: go on with an edit you made, or click clips in the order you want them and edit them as one video. Each clip shows its resolution, fps and Mbps, and an edit shows where it's cut. Rest the mouse on a clip and it plays in a small window, with a bar to jump through it
- The clip keys still work for two minutes after a game has closed or crashed, so you can keep its last moments
- Import: Echo also finds the clips of the NVIDIA App, AMD Adrenalin, Xbox Game Bar, Segra and OBS replays
- Import from Medal: your clips keep their titles, favourites, tags and bookmarks, and the separate sounds become Echo's Game, Voice chat and Mic tracks
- Import: clips on the same drive show up at once and take no extra space
- Games you imported get their icon in the Library too, when Echo knows the game
- The recording display at the top and the "Clip saved" popup show more games' icons, for example Minecraft's on Windows
### Changed
- Settings opens with the gear at the bottom left now. Your profile picture moved there too, from the top right
- The replay buffer stays when the recorder has to start again, for example after you pick another microphone: your next clip still goes back all the way. The few seconds in between are missing
- Settings are in a new order: Sharing, Notifications and Help are pages of their own, what belongs together shares a row, and settings that do nothing right now are hidden. Search still finds everything, also by the old names
- Settings: shorter, clearer texts. Each game has one switch, and a button for the folder its clips go to
- Settings > Quality says about how much memory the replay buffer takes at your quality and for your longest clip key
- "Edit the project?" has a Cancel button
### Fixed
- Windows: the taskbar shows the new logo after an update, not the old one
- Linux AppImage: clips play on Ubuntu 26.04 too, where a small video library was missing
- Windows: Echo says so when its ffmpeg file is damaged, instead of asking whether it's installed
- Trim > Replace works right after you typed a new name for the clip. It said "No such file or directory"
- Renaming, moving or deleting a clip waits while Echo is still copying, trimming or making a GIF of it
- Trim > Audio mixer: what you changed stays when you rename the clip before saving
- Windows: when Controlled folder access lets Echo into your clips folder but not its video tool, clips are saved anyway
- Drawing, video and 3D programs like Paint.NET, Photoshop and Blender no longer count as a game when they fill the screen
- Sound tracks keep their names (Game, Voice chat, Mic and so on) in VLC, DaVinci Resolve and other editors after a trim or an export, and when one track had no sound
- Windows, voice chat on its own sound device (Elgato Wave Link, SteelSeries Sonar): a game's own voice chat no longer comes back twice in a clip after a quiet moment, and isn't on the Game track as well while only the game plays on its device
- Discord status: the game's icon stays after you log out of Discord or restart it. It was gone until Echo's next start
- Messages like "Echo size: 110 %" no longer sit behind the key hints that show while you hold Ctrl
- Editor: exporting an edit with pieces moved around, or with a second video on top, needs far less memory. A long clip could fill it before

## 2.0.66 - 26 Dec 2026
### New
- When Echo crashes, it starts again by itself, stays in the tray and records again. A small message says so. It does that at most three times a day, and never when you close Echo yourself
- Windows: when you remove Echo, it asks once why. You don't have to answer, and nothing is sent then
- Trim has an audio mixer: make the game, voice chat, browser, music or your microphone quieter, louder or silent in a clip without opening the editor
- Editor: Export > Replace the original puts the edited video in the clip's place. The old one goes to the Recycle Bin (Linux: Trash)
- Cloud limit (Settings > Cloud): over the size you pick, the oldest clips this PC uploaded are deleted from the cloud. Favourites, clips with a share link and clips from your other PCs stay. It's off until you turn it on
- Discord status: it shows the game's icon with Echo's logo in the corner, for about 50 games so far. The line reads "Clipping Minecraft with Echo"
- Clips per row (Settings) says when fewer clips fit in your window
### Fixed
- In a small window with a long language like Russian, the player's Close button is no longer cut off
- Windows, with "Games only" and "Only the game window" on: trimming and exporting a clip works before you start the first game too
- A longer warning in the bottom left corner no longer pushes the storage bar out of the window
- Linux: clips are smooth again. In 2.0.65 the recorder lost pictures, most at 120 fps, and fast movement looked choppy
- With 6 clips per row the star is no longer cut off when you point at a clip
- When you replace a clip while it's still uploading, the cloud gets the new version too
- The icon next to your invite link and the buttons above the Library line up again

## 2.0.65 - 25 Dec 2026
### Fixed
- Linux: the sound in clips and Records starts with the picture. It came late by the time the recording needed to start: about 0.1 to 0.5 seconds, more on some PCs
- Linux: a clip no longer has a picture that stops while the sound goes on when the PC sets its clock forward during recording
- Linux: when a picture is lost, the sound after it stays in step
### Changed
- Linux: when the video player can't start, Echo shows the one command that fixes it on your system
- Windows: when the graphics driver has no OpenGL, Echo says so and what to install. Before, it closed without a word

## 2.0.64 - 25 Dec 2026
### Fixed
- Clips no longer have Echo's own "Clip saved" sound at the end. A sound you picked yourself as a file still gets in
- Windows 10: Echo's popup no longer leaves a black box in your clips
- Discord shows "Playing Echo" also when Discord starts after Echo or loads anew
- Windows: a headset that runs empty or is switched on, or a microphone you unplug, no longer empties the replay buffer. Only that sound pauses for a moment
- Windows: a monitor you switched off, or a KVM switch, no longer leaves a still picture in every clip after it
- Windows, "Only the game window" with "Games only": the desktop no longer gets into a clip while a game starts or switches to full screen. When Windows doesn't allow recording only that window, Echo records the whole screen and tells you
- Windows: a Record goes on when the game switches to full screen in a new window
- Trimming a clip is quick again on every PC, and it still starts exactly where you set it
- Community: the games in the sidebar no longer change right after Echo opens
- Windows: Echo no longer writes its "Start with your PC" entry again each time a setting changes
- Windows, processors without AVX2 (Intel before 2013, many Pentium and Celeron, AMD FX): a Community clip takes far less of the processor, so it lags less
- Community: on a slow PC, Echo no longer prepares pictures of a clip that are never shown
- Echo no longer stands still for a moment while a clip opens on a slow PC
- Less work next to your game: nothing extra is made after a clip is saved, the pictures on the seek bar take less of the processor, and Home lets its clip go while you play
- Watching a clip and scrolling a Community page ask less of the processor and the graphics card
- Copies, trims and exports leave the processor to your game while you play. They can take a little longer then
- The clips folder is only read again when something in it changed
- Your microphone's noise filter takes about half as much of the processor with most headsets
- The editor shows a long video layer right away instead of after it was read whole
- The last pictures on the seek bar of some long imported videos are no longer black
- The editor opens a clip you edited before without listening through it again
- Community, Games: a game whose name has a colon stands under "Games you clip" too, and the search finds it without the colon
- Windows: no yellow border around the screen after Echo started behind the lock screen
- "Games + voice calls": a call no longer counts as over a minute after you mute yourself, as long as your friends are heard
- Echo tells you when your Bluetooth headset sounds worse because its microphone is being recorded
- Community: a playing clip asks less of the graphics card, for PCs with an older card where clips stuttered
- Windows: a drive that stands still for up to 40 seconds no longer empties the replay buffer. Echo keeps picture and sound in memory and goes on when the drive is back
- With the replay buffer in memory: when memory runs low and the drive is full, clips no longer miss the seconds since then, and Echo says that the drive is full
- Windows, with "Run as administrator" and "Start with Windows": Echo starts on battery too, and pulling the charger no longer ends it
- Linux: with a newer AppImage next to an old one, "Start with your PC" is about the one you use. Before, the old one went on starting, also with the switch off
- Shutting the PC down right after signing in no longer makes Echo think it crashes and install an update by itself
- Linux: a microphone, speakers or a voice chat device you picked that connects after Echo started is recorded as soon as it's there. Before, the default one, or nothing, was in every clip until Echo restarted
- Linux: on a PC without a microphone the microphone's track is silent. With PulseAudio it had the sound of the speakers, and clips had every sound twice
- Recording starts at once on networks that block the download of the microphone's noise filter. Before, it could take a minute
- Windows: a virus scanner that holds a fresh piece of the recording for a moment no longer costs 2 seconds of the clip
- Windows: when a policy or a clean-up tool switched the Recycle Bin off, Echo keeps the clip and says so. Before, deleting was for good and Undo failed
- Linux: the microphone no longer stays open when the desktop's shortcuts restart while you hold push-to-talk
- With two clouds connected and one that doesn't answer, its clips stay in your library and aren't uploaded a second time
- "See the log" after a copy or share link that failed: the log has the reason now
- Clips you took off this PC, or deleted from the cloud, no longer come back when a sync program held Echo's list at that moment
- After a graphics driver update while Echo runs, Echo goes back to recording with the graphics card by itself. Before, it could stay on your processor, 720p at 30 FPS, until you restarted it
- The monitor you picked is recorded as soon as it's on. When it was still off as Echo started, the main one was recorded until you restarted Echo
- AV1 or HEVC picked on a graphics card that can't record it: Echo records H.264 with the graphics card, at full size and frame rate, and says so. Before, it used the processor, 720p at 30 FPS
- Windows, "Only the game window" with one HDR monitor and one normal: clips have the right brightness on either one
- Windows: after a start on a full drive, clips play as evenly as before once there is room again, without restarting Echo
- Windows: a screen capture that breaks in the recorder's first seconds is started again. Before, only the sound went on until the next save failed
- Linux, AMD: dark scenes keep their detail when the recorder had to start twice after you signed in
- "Start minimized" in Settings > App Settings decides by itself whether Echo's window opens when it starts with your PC. Before, "Close to tray" kept the window away too, so the switch did nothing. Echo starts for you the way it did, and the switch now shows it

## 2.0.63 - 24 Dec 2026
### New
- Windows: an update looks like a restart. Echo stays open while the new version is made ready, then it restarts by itself within a few seconds, on the same page and in the same place. No setup window. The first update that works this way is the one after this version
- The setup has a step for auto-clips: pick your games there, and Echo saves kills, goals and achievements by itself
- The setup is shorter: the controller's keys are with the save key, the test of your sound is with the microphone, and a page with more below shows a scrollbar
- New installs start with your PC, so your save key works after a restart too. The setup shows the switch, and Settings > App Settings has it as well. If you already have Echo, nothing changes
- The setup lets you try your save key: press it, and the line turns green when the clip is saved
- New to Echo: when one of your first games starts, Echo says that it records and which key saves a clip. It stops after your first clip
- The tray icon says what Echo is doing: recording and for how long back, the game, or why it isn't recording
- The first time the X button hides Echo, it says that recording goes on
- Windows: the "Clip saved" popup comes with the key, with the game's picture on it, also for a long clip that is still being saved. It counts: clips that come close together are one card ("3 clips saved") that glides to its new size. What went wrong is readable to the end and stays a little longer
- Linux: on Mint, Xfce, MATE and other X11 desktops Echo now records without gpu-screen-recorder, with ffmpeg
- Linux: `echo-clips --save` saves a clip, for desktops without shortcuts for apps: put it on a key in the desktop's own settings
- Captions: pick the language you speak in Settings, under the speech model
- Clips you delete from Echo Cloud can be restored for 14 days, on your account page at echoclip.link. They take no space from your plan: a new upload always goes first. "Delete now" removes them at once
- The plans on echoclip.link show which one you have and how often you pay it, and no longer recommend another one to you
- "See plans" in Settings > Cloud opens the plans on echoclip.link, signed in already. The prices are no longer in Echo itself
- When your drive stops for seconds at a time, Echo tells you once that the replay buffer can be kept in memory instead, if your PC has room for it
- The anonymous performance numbers also say whether Community is on, whether Echo starts with your PC, how many clips were saved, and once that you saved a clip on a later day than the setup. The switch in Settings that turns them off is the same
- Your invite link is in Settings > Cloud with a Copy button, and the card on Home copies it too, without going to the website first
- Settings > Cloud says how many invited friends are on the way and what they still have to do before they count
- The sounds for a saved clip, a screenshot and a bookmark are a little lower
- Ctrl and + or - make Echo bigger or smaller, Ctrl and 0 goes back to Auto
- Community: the three best clips carry a medal in gold, silver and bronze instead of a flat coloured corner, in Echo and on the website
- Echo Premium: plans can also be paid every 3 months, and there is a smaller one with 50 GB, on echoclip.link/pricing
- The Storage window has a new look: your PC and your clouds with what they hold on the left, the games that take the space under them, and a search. A clip plays in a small player with everything you need to decide
- Share links: with Echo Premium one of the links on your profile can be a button on the card in Discord, such as "Watch on Twitch". Pick it under Settings on echoclip.link
### Fixed
- A profile with its newest clip featured no longer calls an older clip "Newest clip". It says Most watched clip or Another clip
- Windows: an update that can't be installed leaves your Echo open and running as it was
- Windows: when the new way doesn't work on a PC, the same click goes on the way updates always went, without loading anything twice
- Windows: a version that doesn't start on your PC is never installed over the one that does
- Windows: with too little space no update starts. It could leave an Echo that didn't open any more
- An update waits for a running recording, and asks about unsaved edits only once
- Windows: the setup looks at every file before it changes the first one. When a program holds one of them, it stops, your Echo stays whole and opens again. Before, it could stop halfway with a mix of two versions
- Windows: when a game kept the whole processor busy, clips could have many tiny gaps in their sound. That sound is kept now
- "Show me around" knows the buttons there are now: the microphone and Record, and with Community on its pages and your picture. In a narrow window it no longer frames the wrong buttons
- Uploading a clip: the bar on the clip, the player and the notification say the same percent, and the label no longer lies under the game's icon
- A long clip that wouldn't get smaller goes up much sooner. Echo spent minutes on finding that out
- Stopping a recording and starting the next one at once no longer says "Saving the recording…" while the new one runs
- Community: a game with a dark icon can be seen on its card, and "SCP: Secret Laboratory" and "SCP Secret Laboratory" are one game
- The share menu is shorter: "Share link settings" is only in Settings > Cloud
- Games played through GeForce NOW have their own name ("Resident Evil 4", not "Resident Evil 4 on GeForce NOW") and no longer NVIDIA's icon
- Trimming a clip in a smaller window: the bar under the video left the player's box, and in the smallest one Replace and Save copy couldn't be clicked
- Storage, Echo Cloud: a clip you had just removed from your PC could still say it's on both, and deleting it there took the only copy. Echo looks again now before it deletes
- The Storage window opens at once with thousands of clips, and takes far less memory
- Community: clips play smoother on PCs with slow graphics. Echo had to draw far too much around the video for every picture
- Community: the arrow in front of "Clips" stands level with the word
- A new Echo names your save key on the empty Home from the first start, instead of "your clip hotkey"
- Settings > Cloud says that the watermark's size can be picked too
- "Copy for Discord" on Home makes a copy that fits Discord Free, also when the Copy button is set to Full size, which it is at first. Pick Full size or another size yourself and Home uses that
- Signing in to share a clip opens that clip's link menu again afterwards
- When the recorder can't start (right after signing in, for example), Echo tries again by itself instead of recording nothing all session
- "Shrink old clips" only takes a clip's place when the smaller one is just as long, and keeps the exact time of each picture
- A list of favourites that can't be read for a moment is never saved as empty any more
- A long recording on a full drive waits for room and goes on, instead of losing pieces without a word
- Copies for Echo Cloud that are made by themselves no longer take speed from a game
- Windows: with Run as administrator, Echo still starts with Windows when its scheduled task can't be made
- Home says when nothing is being recorded, and why, instead of that the last minutes are already kept
- Windows: Start with Windows says when Windows has Echo turned off in its own list of startup apps
- One clip that can't be uploaded (too big for the space left, or broken) no longer keeps all the older ones out of the cloud. While Echo records, the sidebar says when clips wait, and when your cloud hasn't answered for a day
- A long recording on a nearly full drive: Echo says at once how much room it needs, keeps the recording and saves it the next time it starts
- When Record whole games starts a recording, the popup says so and names the game
- No more "Recorder stopped" warning when you stop a long recording yourself
- In another language, the text under Settings > Appearance > How big Echo looks no longer turns English in a small window
- Dates, theme names and a few buttons were still English in every other language
- Settings > App Settings: "Home tips" is called "Echo Profile box" now and says what it does, bringing that box in the sidebar back. The "Get started" line it also promised is no longer part of Home
- Linux: the recorder takes about 5 MB less memory, and gives more of it back after the PC was busy
- No more hard grey bar under the player on Home in the light theme
- Windows: clips stay right when HDR is switched on or off while Echo records
- Auto-clips: Valorant kills right after an older line left the kill list are counted; a CS2 round is one clip more often; with a short buffer the first kill stays in
- Quitting, updating or closing the window asks first when the editor has unsaved changes
- Editor: a faster or slower piece takes its separated sound along
- Windows: push-to-talk no longer stays open when Windows swallows the key's release, and a microphone or sound device that was busy at the start is tried again
- Linux: Echo says what is wrong (a missing program, a folder it can't write, a missing permission) and which command helps, instead of blaming the graphics driver
- Echo Cloud: a finished upload whose last answer got lost no longer counts as failed
- "Free up space after uploading" also gets the clips that were open in the editor
- A clip dragged onto a folder is always the one you picked, also when the list changes meanwhile
- Captions no longer turn short or loud clips into Norwegian or another language you don't speak: when the guess isn't sure, Echo writes them in yours or in English
- Linux: captions listen to your mic first, not to the game's sound with it
- Settings: the memory the replay buffer needs is the real number now. It was about twice as much as it takes with a long clip key and AV1, and too little with a short one
- The "drive is almost full" warning no longer counts the replay buffer twice, or a buffer that's kept in memory
- Profiles: Hat-trick takes the place of Clipper of the week, like the other badges that are steps
- Linux: the size of a clip says "up to", because a calm screen takes far less
- The "Clip saved" popup no longer jumps when its text changes, and a long message fits into it
- Windows: when Windows or a security program doesn't let Echo start ffmpeg.exe, Echo says that instead of asking whether ffmpeg is installed
- Windows: Echo always records with its own ffmpeg, also when another one lies in a Windows folder
- Windows: a recorder started behind the lock screen says so instead of blaming the graphics driver, and one start where nothing worked no longer slows down the recording after it
- Windows: laptops whose graphics chip can't process video record with the other chip
- A clip that couldn't be saved says why: the clips folder is gone, Windows' ransomware protection may be in the way (only when writing was what failed), or the finished clip is still there under another name and how to keep it
- The save key says why nothing was recorded when the recorder couldn't start, when your desktop still asks for permission, or when the recorder runs but writes nothing
- A clip is saved with silence on a sound track that got no sound, instead of not at all
- Windows: a PC that runs out of resources for a moment no longer ends the recording until Echo is restarted
- Linux: when a drive or the temporary memory is full, Echo names it instead of "gpu-screen-recorder stopped"
- Windows: Echo no longer closes when the PC is out of resources for a moment
- Windows: Echo no longer crashes while it closes right after a "Clip saved" popup
- Windows: a recorder that couldn't start behind the lock screen starts by itself as soon as you unlock the PC
- Linux: when your monitor was asleep for a while, recording starts again within seconds of it coming back on
- A long recording that was cut off (Echo or the PC went down) is saved the next time Echo starts. On most Windows PCs that never worked, so older ones can show up in your library now
- Such a recording is also saved when a power cut damaged part of it, without its sound if that is broken
- A long recording never loses a part that another program only holds open for a moment. It stays complete and is saved the next time Echo starts
- Windows: saving a clip no longer takes much longer until Echo is restarted when Echo started with such a recording waiting
- Windows: when a drive stops for a few seconds, the picture and sound of that moment are in the clip. There was a hole of 5 to 15 seconds
- Windows: one slow start on a busy PC no longer makes Echo record with the processor until you restart it
- Windows: Echo only tries the encoders of graphics cards that are in your PC. The others could stop recording for up to two minutes
- Windows: when the screen capture fails, Echo tries the next way at once instead of 10 seconds later
- Linux: recording no longer hangs on "Starting…" when gpu-screen-recorder doesn't answer. On X11 desktops Echo then records with ffmpeg
- Linux: stopping or restarting the recorder no longer hangs when gpu-screen-recorder gives no picture
- The save key and Record say when the recorder is still starting, instead of waiting without a word
- Linux: in the Flatpak, a log you send also has the run before it
- Clips of The Binding of Isaac get the game's name instead of "isaac-ng"
- Opening a clip on a busy PC no longer freezes Echo's window for seconds, and one slow clip no longer changes how videos are drawn until Echo restarts
- Record and the save key say why nothing is recorded (Echo waits for a game, a program is missing, the recorder is still starting) instead of only that the recorder isn't running
- The status card shows an error it can't get past while it waits for a game
- Linux: Echo's window no longer waits for the list of monitors when it opens
- Windows: a PC whose graphics chip can't record video gets that as the reason, not the advice to update its drivers. The self-test says why the recorder isn't running
- The FPS test says so when Echo wasn't recording during it, instead of showing a difference that means nothing
- Copies made to fit a size (Copy for Discord) keep the exact time of each picture
- Windows: exports and imports start a little sooner on PCs without an NVIDIA card
- Linux: Echo's Flatpak uses an NVIDIA card's encoder for exports, copies and imports too. They ran on the processor
- A log you send no longer has your Discord name or your Echo Cloud account's id in it

## Echo Cloud - Next
### New
- A clip too big to play in Discord says so on its card, with its size and a button to watch it, instead of only showing a picture
- Albums: one link for the clips of a whole evening. Make one on My links, send it to your friends, and everybody with an Echo account adds their own clips. With Echo Premium an album can have its own name, a password and a picture on top
- Deleted clips: what you delete from Echo Cloud can be restored for 14 days under Settings, or deleted for good right away
- A new frame for your picture with Echo Premium: Frost, small ice crystals around it. It stays after the winter
- The Echo Premium page says how many hours of clips each plan holds, and that most people don't need it
- When a plan you cancelled is about to end, you get one mail that says what happens to your clips
- Help: "New PC or reinstalled Windows". The GTA V and FiveM guide has a part about clips for reports, with a text for server owners
- Community: a game's card shows the game's own icon printed in small dots, and its page has a faint light in the icon's colours, instead of a picture from somebody's clip
- The Community page opens on Clips: the three best with their places, from this week, or in a quiet week from this month or of all time, so there is always something to watch
- Community: "Clipping this week" shows once at least three people posted a clip, and the page of a game with few people shows the other games below its clips
- Comments and walls say why you can't write there (signed out, no profile yet, only people they follow, closed) with the button that helps, and a comment that couldn't be sent stays in the box with the reason
- Invite a friend: send your link, and once your friend really uses Echo you both get 1 GB more in Echo Cloud, up to 10 GB each. There are badges for 3, 10 and 25 friends, and your profile shows the highest one. It's in your menu on the website
- Settings: pick how your links look in Discord. My banner, My colours or Basic (only the title, your description and the clip), and switch off what you don't want on the card: your name and picture, the game, length and fps, the description, the two buttons
- Customise: without Echo Premium you can now try its frames, glow, effects and your own banner and background in the preview; only you see them
- The Echo Premium page says more of what you get: a banner in Discord, the badge next to your comments and the Early Premium badge
- Customise: "Ask an AI" has three strengths, Glowing, Colourful and Calm, asks for bright colours and light, and lets you change the look in the same chat
- Customise: "Ask an AI" gives you a prompt for ChatGPT, Claude, Gemini or another AI chat; paste its answer back and your page has the look it designed
- Share links in Discord say "120 fps" next to the length for clips recorded above 60
- Links to echoclip.link and the Sonela apps in Discord have a big card with new pictures and buttons
- Lasso links in Discord have a big card: a strip with the screenshot's size, the picture, and buttons to open it and to get Lasso
- Your own clip's page: "Stop sharing" in the three dots ends the link there, and Echo notices
- The website is in Romanian, its 20th translation
- Share links in Discord have a big card: your picture, the title, the clip and buttons to follow you and to get Echo, with the stripe in your profile's colour. On top is a banner with your picture, name and colours, or with Echo Premium your own
- Testers (the Tester badge) get Echo Premium's profile looks: themes, avatar frames, an uploaded song and the rest of the Customise page
- Songs on profiles play by themselves when the page opens, with a volume control like Echo's player (it starts at a comfortable level and is remembered). Turn it off in Settings > Songs on profiles. Spotify songs still wait for their play button
- The Community page has a new look: this week's best clips first, game pages with the game's own icon, and clips that play when you point at them
- "Post a clip" on the Community page: pick one of your share links, give it a title, a description and the right game, and everyone can find it. Your own clip's page has a small link for it too
- Clips can have a description. It shows under the title on the clip's page and in Discord's preview; change it, the title or the game later under Edit in the clip's menu
- Menus, dialogs, comments and page changes on the site move smoothly instead of jumping
- Like, Follow, Copy link and the other Community buttons move like they do in Echo: a small press that springs back, and the new word slides in
- You can sign up on the website, with Discord or a code by email. Picking a plan on the pricing page signs you in right there
- Echo Premium can be bought on echoclip.link/pricing: pick a plan, sign in and pay. The page marks the plan you have and leads you to changing or cancelling it
- The Community page and the clips' pages are in your language, like the rest of the site (19 languages). The language button in the header works there too
- Comments show who runs Echo: the Founder, Admin, Moderator or Echo team badge next to the name
### Changed
- Settings: the previews of your links in Discord show your own banner, colours and newest clip
- Links to profiles, invites, the Community and its game pages have the big card in Discord too
- The account menu, the language menu and the speed menu are see-through like the clip's menu
- "Post a clip": the Game box opens a list on a click, your own games first, with their icons
- Profiles: each link has the icon of its site in the site's own colours
- The wall on a profile looks and opens like the comments under a clip, in the page's colours
- The Terms and the Privacy policy are rewritten: shorter, clearer and for people everywhere
- A clip that ended plays again with a click anywhere on it, not only on the button
- Share links in Discord: the card's edge is a deeper violet
- Clip pages: the game (with its icon) sits above the title and the views come first; the person and the buttons share one row; the clips next to it show their game
- Clip pages: when a clip ends, the next one waits in the player's corner and plays after 5 seconds (× stops it), with Replay in the middle
- The Echo Premium page says what it adds besides storage: extras for your links and your profile page
- Clip pages: the clip's own picture glows behind the top of the page, as on the Community page; signed-in visitors no longer see the Get Echo card, and a "Popular on Echo" list fills the side when the game has few other clips
- Badges can come in more shapes: the six-sided medal, round, wide with its name in it, or a picture of its own
- Badges on profiles are in a new order: Echo's team first, then badges won with clips, then Premium and support, and Early (when the profile was made) last
- The tip box and the pricing page show the logos of what you can pay with, and say how to get the badge after paying with Apple Pay
- New profiles are named in the follower lists of the pages they follow. You can turn that off in Settings > Privacy
- Post a clip: the slider under the video has the player's colour and a round knob
### Fixed
- The site says 2 GB for a 10-minute replay buffer, it takes more than the 1.5 GB that stood there, and the Linux page says where the buffer really is
- Comments: changing the order keeps a picked clip and an answer you're writing; My links: searching keeps an open link's settings
- Profiles whose header has a colour of its own, without a background picture, have whole edges and corners again
- Share links in Discord: the card takes the colours of your page's look, not an older colour of your profile, with your picture's ring, your boxes' glowing border and your name in its own colours
- Customise: the page column's strength shows on a page without a background picture, the preview shows how wide "Wide" is, and options that need a background picture say so instead of doing nothing
- Customise: the dark backing behind your badges no longer pushes them to the right
- The card with the next clip glides aside when you press the x, it no longer jumps
- Menus on clips, profiles and links: the light no longer dips when the mouse goes from one row to the next, and their switch looks like the one in Echo
- Customise: taking a change back no longer leaves "Changes not saved yet" standing
- Your page shows what you just saved right away, also when you go back to it
- A clip that stops because the connection was gone for a moment goes on by itself, at the same second and speed
- Clips on share pages go fullscreen on a real double click only, not on two slow clicks
- A clip's title is no longer squeezed to one letter a line in a window between 1024 and 1240 pixels wide
- Profiles with a see-through column: the blur stays inside the window (some browsers drew their own tabs into it)
- A clip you stopped sharing stays off the Community page when you make a new link for it, and its old likes and comments are gone
- Buttons under comments and on "this clip is gone" pages have the same shape as the other Community buttons
- Clip and profile pages: the last English sentences are in your language too
- A page that could not load says so in plain words and tries again by itself, instead of showing the server's raw answer
- Customise your page: "Turns slowly" works for the double and dashed frames too, and your own song can be paused in the preview
- Customise your page: the sliders have the round knob of Echo's editor, volume keeps its own
- The page behind an open dialog stays where it is when you scroll
- Customise your page: the mouse wheel works over the Featured clip list too
- Customise your page and Echo Profile list your clips only, no longer Lasso screenshots without a picture
- Profiles: "here since" and its date are in your language
- Profiles on phones: a badge's box lies along the bottom of the screen again instead of squeezed next to the badge
- Customise your page: Favourite game says where its games come from while you have no shared clips
- The website keeps the language you picked when you move to another page, and the language menu stays on the page you're on where that page exists in your language
- Profiles are shown in your language (the words on the page; what people wrote stays as they wrote it), and picking a language there stays on the profile
- Your own profile: the follower count opens the list of who follows you, like on other people's pages
- Clip player: double-clicking no longer selects the speed or the time, and hovering the volume lights up the label and the slider together
- The site colour you pick now also colours clip pages (like, Following, Comment, the play bar), the Community feed and the post-a-clip box; profiles keep their own colours
- The followers list: a row's highlight is no longer cut off at the picture, and a page nobody follows says so clearly
- The wall on a profile takes the page's colour: the Post button matches Follow, the box a light tint
- Clicking a badge no longer leaves its card open, so two cards can't stand over each other
- My links: a name, password or number of views you can't set without Echo Premium shows as locked
- "Link name, password and numbers" on your clip's page goes straight to that clip in My links, with its settings open
- The update card in Echo on Beta and Dev lists only the updates you skipped, not every one since the first
- Pointing at a name or picture on a clip's page opens one profile preview instead of two
- The comment box keeps its buttons inside, with even spacing
- The settings page fits a phone's screen with a long email address too
- The bottom line on profile pages is in your language too

## 2.0.62 - 23 Dec
A morning of looking for bugs. Everything in 2.0.61, and these on top.
### Fixed
- Replace keeps the cuts of the clip you clicked it on, also when it waits for an upload and another clip is open by then
- "Make smaller" no longer puts the old clip back when you trimmed, renamed or deleted it meanwhile
- A full drive no longer empties your favourites, tags and links, and nothing is deleted by itself while the favourites can't be read
- Imported older clips are made smaller after the days you set, not the day they come in
- Undo after the storage limit removed a clip brings its tags, note, bookmarks and captions back too
- The new name goes to the clip you're renaming, also when a clip is saved while you type
- Editor: the text box shows the text you picked, what you type can be undone, and Back asks before typed text is lost
- Editor: a clip whose original was moved to another folder still opens its project, and "Free up space after uploading" leaves the clip you're editing alone
- Home: the buttons under the big clip belong to the clip that plays
- Echo's window settings survive a full drive
- Windows: captions and "Echo clip it" work when your user name has letters like ø or и
- Windows: sound and picture come back after a device or the graphics driver failed twice in a minute
- Windows: Delete works with a clips folder typed with "/"
- Linux (AMD): dark scenes stay sharp after Echo started while the monitor was asleep
- A clip saved right after the video format, the resolution or a crash changed the recording no longer has a part that can't be played
- Changing a recording setting while a Record runs waits until the Record is done, instead of ending it
- With the replay buffer in memory, a restart of the recorder gives the old memory back at once
- A Record's file that another program holds for a moment (a virus scanner, a backup) gets its name on a second try instead of staying behind
- Record whole games: a game that changes its window title in the middle stays one recording
- When recording couldn't start, the clip key says so with the reason, instead of "Saving clip…"
- A clip is uploaded once, also when its link, a post and the backup ask for it at the same moment. Cancel stops the right one
- Clips smaller for Discord work again with an older FFmpeg on Linux
- Windows: a clip in the library goes to fullscreen in one step, without a black strip where the taskbar was
- Windows: Echo's voice and push-to-talk mic moves along when you pick another microphone or plug one in
- Editor: very long edits with a hundred cuts or more export on Windows, and videos with an odd size export too
- Linux: when the sound server restarts or a device goes away for a moment, the desktop and mic sound of your clips comes back by itself
- Linux: without a screen at the start (the monitor asleep, Echo up before the desktop) Echo starts recording by itself once there is one, and when gpu-screen-recorder stops, Echo says its reason
- Linux: your desktop's question which screen to record stays open until you answer it. Echo restarted the recorder after 15 seconds, and the question went away and came back
- Linux: Home shows the key KDE really uses for clips, and the Flatpak's first setup leaves out the sound test, which can't work before Echo records
- Editor: making a piece slower moves the captions, texts, blurs and sounds after it along with the picture
- Editor: a pasted copy of a piece with separated sound has its sound, and a copy you drag stays selected, so Delete takes the copy
- Editor: a sound row at the very start can't be pulled out of time any more
- Editor: cutting a freeze frame no longer adds a second transition in the middle, and its keys work after closing it with one held down
- Keys on other keyboard layouts do the same inside Echo's window as everywhere else
- Auto-clips: Counter-Strike 2 counts a kill you get in the moment you die, Valorant waits long enough for the last kill in the list
- Community: after "13 or older?" your text field is emptied, your profile's changes stay together when you change several quickly, and nothing plays on while Echo is in the tray

## 2.0.61 - 23 Dec
### New
- Community: a game's card shows the game's own icon printed in small dots, and its page has a faint light in the icon's colours, instead of a picture from somebody's clip
- Invite a friend: once your friend really uses Echo, you both get 1 GB more in Echo Cloud, up to 10 GB each. It's in the menu behind your picture and in Settings > Cloud, with the badges you get for 3, 10 and 25 friends. Don't want it? The X behind its name in Settings hides it
- "Post a clip" suggests games: your own first, then the ones on the Community page. You can still type any name
- Editor: "Webcam on top" for 9:16 clips where your webcam is in the picture already, like a stream or an OBS recording. Put a box over it, and the export has it above the game. Echo remembers the place for each game
- Quick montage: select clips in the library, right-click, and the editor opens with the best 6 seconds of each
- Editor: each piece of a 9:16 clip can have its own place for the frame
- Settings > Quality > Keep the replay buffer in: Drive or Memory. With Memory, Echo writes to your drive only when you save a clip
- Auto-clips in Valorant (Windows): Echo finds your kills in the kill list of its own recording
- The first setup asks what Echo records: everything, games and voice calls, or only games
- Settings > Community > "What you see": six small switches, for example whether the Library's Share menu has Post to Community, whether the next clip plays by itself and whether profiles move
- Moderators have their actions in Echo too: "Moderation" in the menu of a clip, a comment and a profile
- Echo speaks Romanian: 22 languages now, and "Echo, salvează clipul" saves a clip by voice
- With Community on, the Share menu has Post, next to the link
- Songs on profiles have a volume slider in Echo
- Settings > Appearance > "Play clips without the graphics card": for PCs where Echo's player shows coloured noise
- Fullscreen: fling the mouse into the bottom-right corner and click to leave fullscreen, in Echo's player and on share links
- Editor: M mutes or unmutes the selected sound lane
- Copy ▾ menu: Resolution (Auto, 1080p, 720p, 480p) and Frame rate (Auto, 30 fps, 60 fps) for copies Echo shrinks for Discord, and for share links. Pick 60 fps to keep smooth motion, a resolution to keep a sharp picture. Auto is what Echo did before, and your pick is remembered
- Windows: Settings > App > "Restart as administrator when needed" (off until you turn it on). A game that runs as administrator hides your keys from Echo; Echo then restarts itself with admin rights and stays in the tray. It waits while a Record runs, and the minutes before the restart can't be saved (thanks to pepitopro123123)
- Auto-clips: the marks on the seek bar and in the editor are small icons that say what happened (a headshot, an ace, a goal, a death), with its name when you point at one. Headshots in a row count up: double head, triple head. Your own bookmarks stay yellow (thanks to pepitopro123123)
- Echo Clip It: say "Echo clip it" in your mic and Echo saves a clip, like pressing your clip key (Settings > Capture Hotkeys > Voice, off until you turn it on). It runs on your PC with a small speech model it downloads once, and there is a phrase in each of Echo's languages (thanks to pepitopro123123)
- Settings > Echo Profile > "Open my page" shows your whole page inside Echo, as on the website: background, banner, frame, badges, song, clips per game, boxes and wall. From there you can open the pages of people who follow you or wrote on your wall, follow them, and write on their wall
- Community inside Echo, if you want it (off until you turn it on in the setup or in Settings > Community; Echo asks you once): while Home is open the sidebar has This week, New, Most watched, Following and Games, with clips other players posted. A clip opens and plays in Echo, with its comments: like, answer and follow right there. Names and pictures have the colours and moving frames their owners picked, and a click on one opens that person's page. Your own picture sits in the top bar, with your page, Activity, your links and your account behind it. "Post a clip" (or "Post" next to a clip on Home) picks one from your PC, gives it a title, a description and a game, and uploads it if it has no link yet; "Edit" changes all of that later. Who finds your page, who may comment and who you blocked are in Settings > Community. Off, Echo looks as before
- Record whole games: "Wait before recording" (30 s to 5 min) in Settings > Quality > Recording. A game you close before that isn't recorded
- Settings > Cloud > Share links: "How your links look in Discord" - your banner above the clip, only your colours, or Basic with just the title and the clip. Six switches say what the card shows, and a small drawing follows them. "Share link settings" in a clip's share menu opens it
- Uploads: Echo notices early when a smaller copy wouldn't save anything and sends the clip right away
- Settings > Clips & Storage: "Watermark size", 50 to 150 %
- Keys on clips in the editor: a clip with keys shows them on the video, and the export has them too. Pick the side and the size, or switch them off for that edit
- Activity (behind your picture): what happened on your clips and page in the last 30 days, day by day. You see who commented and who follows you now, with Follow back, how many likes, and your most watched clips
- Screenshots: with one open, the arrow keys go to the next and the one before. There are arrows at the sides too, and a counter
- The player on a Community clip takes any speed you type, from 0.1 to 4
### Changed
- The clip page in Community shows more of the clip's colours behind it, and its buttons let them through
- The question whether you want Community has a new picture and clearer words, and comes only once after an update
- Community: "This week" is now "Clips". In a quiet week its three best clips come from this month, or from all time
- Record starts faster when recordings have their own quality settings: Echo no longer always waits 3 seconds
- Press Record again while it says "Starting…" and it stops right away, without saving anything
- Small menus (Copy, Share, the microphone, Record, Sort and the rest) fade in from their button
- The volume of a song on a profile glides while you drag, like on the website
- Home brings back the Community page you left for the Library or Settings, with the clip where it was
- Violet buttons light up softly under the mouse, like the others
- A double click for fullscreen has to be a quick one: two slow clicks play and pause
- A click on Echo's logo or name opens Home
- Settings > Games: "Whole monitor" says that your desktop is in the clip too when you switch away from the game
- Community and profiles in Echo look like the website in many small places: the person card when you point at a picture, Like and Following in violet, the link icons, the game buttons over a person's clips and their movement, the big play button in the middle, resolution and frame rate under each other, slightly bigger text
- Search in Community suggests people, games and clips while you type
- Press a person's @name to copy it
- Settings: many English texts are shorter and easier to understand the first time
- Community: the player's bar looks and works like the one on the website: the time under the mouse, a list of speeds, a play button in the middle. Dragging the line shows every frame and it stays under the mouse
- Profiles and clip pages in Echo: the Follow button has its icon, like on the website
- The question whether you want Community comes sooner after Echo starts
- The mouse's back and forward buttons work in the whole app: back closes what's open on top (a clip, the editor, a menu) and then goes through the pages you were on, forward goes the other way
- The clips list has the same slim scrollbar as the sidebar, and it's only there when there is more to see
- Home without Community has no "Community" word above your games any more
- The setup is a step shorter: "Record whole games" sits under Quality
- The sidebar: plain icons without boxes, a soft light in the game's own colours on the open row, and rows that move closer in a low window before the list scrolls
- Dates on profiles and badges are written the way your language writes them
- The Save clip button is a quiet violet instead of a full gradient, and Record's red dot answers a press: it squeezes, sends out a ring and becomes a small square while it records
- Choices like Resolution, Frame rate, Expires and the quality presets: the picked one fills its whole part of the box instead of a rounded patch inside it
- Every menu and drop-down has a soft light along its top edge
- The buttons on a clip card sit in the middle of the strip under the picture
- The Record button's menu and the right-click menus of clips and folders have an icon on each line, like the mic menu
- Settings > Echo Profile: your badges look like on the website (six-sided medals, a light passes over one when you point at it), and the ones won with clips say your best number
- The mic menu in the top bar has an icon on each row, the same volume slider as Settings > Audio, and Audio settings… shows it opens a page
- Editor: moving the play head while a clip plays no longer stops it - it plays on from where you let go. Pressing a piece still pauses
- Icons in the editor's right-click menu, the MP3 / WAV menu, On this day and the list you move clips to
- Settings > Quality: the bitrate slider has the editor's round knob
- The first setup, Echo's dialogs, Clean up and the last lists have the soft light at the top that the menus have
- Menus fade out when they close, like they fade in when they open
- Community's menus and the search list let the page behind them through a little
- Settings > Cloud shows the invite badges in colour, with a check on the ones you have
- Search boxes: the Ctrl F keys fade when you click in or out, and the page shows through the box a little
- The setup, Settings > Games and Settings > Quality say how much more RAM Echo uses when you keep the replay buffer in memory, for your clip length and bitrate
### Fixed
- Community: a game's page opened with a half-empty stand-in first; now the page before it stays until the clips are there
- Community: the games in the sidebar changed places while you clicked through them
- Home showed another moment of the newest clip for a blink before the video was ready
- Icons with a black box around them (Grand Theft Auto V) show without it
- The clock in the sidebar was larger in Community than in the Library
- Windows: when no monitor is on as Echo starts, it starts recording by itself once one is. Before, it stayed off until a restart
- Linux: Echo no longer closes when the program that started it goes away
- Menus close when the window changes size, instead of staying at their old place
- A recording longer than your clip length could lose everything after one bad piece: 33 minutes were saved as 10. One bad piece now costs only its own 2 seconds, and what can't be joined stays on the drive for the next start instead of being deleted
- Echo Cloud: a clip that hardly gets smaller is no longer uploaded only after its smaller copy was made and thrown away; the copy goes up while it's made
- A game that shows its short program name while it loads no longer gets a second folder
- A very narrow window no longer pushes the close, maximize and minimize buttons off its edge
- Community: a profile's pictures no longer wait long on a connection that went dead
- Community: the card with the next clip glides aside when you press the x, it no longer jumps
- Profiles: the dark backing behind the badges no longer pushes them to the right
- A Community clip that stops because the connection was gone for a moment goes on by itself, at the same second
- "Play clips without the graphics card" counts for Community clips too
- An error from Echo Cloud stays on screen until you click it
- Editor: the line with the seconds of a selected piece, sound or layer is in your language
- Windows: when the PC is busy for a moment, those seconds are no longer missing from your clip. Echo keeps up to 14 seconds of pictures waiting
- The microphone's noise filter uses far less CPU while you're quiet, most of all on newer Intel processors
- The warning about a full drive comes early enough for long clips
- A Community clip goes silent the moment you open the Library
- Zooming into a clip with the mouse wheel on Home is smooth
- Songs on profiles: the bar stays where you click it
- The clips list's scrollbar moves evenly while you scroll, also with hundreds of clips, and looks like the one in the sidebar
- Keys on clips, "With a trail": the bars rise from the keys instead of falling onto them
- A Discord copy no longer keeps the old watermark after you switch it off or change it
- Linux AppImage: clips play on PCs without mpv installed. The player said the video library "doesn't work with this graphics driver", on any graphics card
- Home: Length, Picture, Format and Folder next to a clip are in your language
- Pictures of people come back after Echo was in the background with Community off
- Downloading a clip with a very long name, or two with the same name at once, works
- A link that ended somewhere else (on the website, or because it ran out) is gone in Echo too: the Shared mark, the menu rows and the lists follow by themselves
- Library player: the Share menu opens at its button, not in the middle of the screen
- A clip that's only in the cloud no longer says "Downloading from the cloud…" while it already plays
- Community: windows like the followers list stand in the middle of the whole window and follow "How big Echo looks"
- Community: names without a colour of their own are white or grey, as on the website
- Linux: emoji show in colour again on new systems (Fedora 43 and later), in titles, comments and as stickers in the editor
- Your own profile in Echo keeps its Customise and Edit profile buttons after you changed something (it could say Follow), and going back to it right after Edit profile shows all of it, banner too
- Windows: if the graphics card's video encoder hangs while recording, Echo restarts the recorder after 30 seconds instead of recording only sound
- Windows: when recording started in the middle of a busy scene, Echo sometimes recorded only the sound, and every clip failed with "ffmpeg failed to join the clip" until the recorder was restarted
- A clip that's only in the cloud shows its star and Copy menu whole while you point at its card
- Settings > Capture Hotkeys > "Show keys on clips" can be switched on (it said "unknown setting")
- Clouds: when Echo can't make a link on your own cloud, it says so in plain words, and the copy it made for that link doesn't stay behind
- Editor: a new volume for a separated audio piece is heard right away, also while the clip is paused
- Editor: double-clicking the top bar maximizes the window again (Linux)
- A message at the bottom that runs over two or three lines keeps its button (like Show in folder) and the line before it in the middle, not at the top
- Windows: when ffmpeg stopped taking the picture while the sound went on, no clip could be saved until Echo restarted. Echo notices after 15 seconds and starts the recording again
- Windows: on a PC where Echo's own screen capture gives no picture, Echo now tries Windows' screen grab through ffmpeg before it gives up (before, it said no encoder worked)
- Library: in Russian and other long languages a small window cut the clips off at the right and hid the folder button
- A job that ends without doing anything (an import that finds no videos, a shrink where every clip failed) no longer shows a green tick, and its Cancel button goes once it's over
- Windows: importing from Medal when its folder is a whole drive (D:\Clips) shows and uses the right folder (it said "D:Clips")
- Saving a clip right after the recording restarted says to try again in a few seconds, instead of that recording isn't running
- Languages: the library's month headings, importing clips and the dates on profile badges are in your language ("Junio 2026")
- Folders and clip names keep a colon you type ("SCP: Secret Laboratory") - Windows can't have one, so it's a look-alike colon
- The right-click menus of clips and folders are wider, so long lines in other languages aren't cut off
- Player: the volume's number follows while you drag it (it showed the volume from before)
- Linux: when the screen was off or not there yet as Echo started (asleep, or right after logging in), recording stayed off until you clicked the status. Echo now starts recording by itself once the screen is back
- Linux: on Bazzite, Silverblue and SteamOS, a player that can't start now points to Echo's Flatpak instead of an mpv package those systems can't install
- The menu on a profile, the search list and the games list fade in and out like the other menus
- Windows: after you allow "Run as administrator", Echo waits longer for its old copy to close
- The player's Close button no longer runs off the window in languages with long words, such as Russian
- Clips you share play smoothly: the smaller copy for Echo Cloud put some pictures at the same moment, so a 60 fps clip could look choppy
- Windows: an old picture of the game, such as its pause menu from when you tabbed out, is left out when Windows hands it over again in the middle of a clip

## 2.0.60 - 21 Dec
Everything in 2.0.59, and one fix on top (the last line).
### New
- Auto-clips for Rob Run: Echo marks when you're knocked out, die or are arrested, from the game's own log file (marks only, no clip saved by itself) (thanks to pepitopro123123)
- Auto-clips mark where you died in Counter-Strike 2 and Dota 2: a red marker on the clip's seek bar and in the editor, next to the yellow bookmarks
- Keys on clips: turn it on under Settings > Capture Hotkeys and your clips show W A S D, Space, Shift, Ctrl and your mouse clicks as you played. Pick the look: a little keyboard and mouse, only what's pressed, or with a trail. Only those keys, only in a game, never while its chat is open, and it stays on your PC
- The cloud menu of a clip with a share link has "Post to the Community page". Echo asks first, and nothing is public by itself
- Windows: screenshots on an HDR monitor have the right colours instead of looking washed out (while Echo records, it uses the same HDR conversion as clips)
- A small arrow next to the mic button in the top bar opens a mic menu: record your mic or not, push-to-talk or open mic, and the mic volume
- Trim bar: press inside the part you keep and drag to move it, the length stays the same
- If recording, saving or the player fails, Echo sends one short error message without file names (off with "Send anonymous performance numbers")
- Settings > Cloud: the Echo Premium plans have a new layout. You see what each size holds, what it costs a month or a year, which one you have, and what you can pay with
- The Echo Premium plans can be looked at before signing in. Pick one, sign in with Discord or your email, and the payment opens
- MEGA accounts with two-factor codes can be added as a cloud
- A clip you give a new title on echoclip.link gets that name in Echo too
- Posting a clip to the Community page from Echo asks for a title and a description
- All 20 languages are complete again
- Home has a small Community button. The first time it asks before it opens the page in your browser
- Settings > Echo Profile: pointing at a badge shows its name, what it's for and since when, like on the website
### Changed
- The top bar says Echo next to the logo instead of repeating the page's name
- Settings > Quality says "up to" for the size per minute and per clip on Windows: with smart bitrate a calm screen takes much less than a busy game
- Saved clips play at an exact 60 (or 30, 120, 144) pictures a second when the recording only wobbled by a millisecond here and there, so video editors see an even frame rate (thanks to pepitopro123123)
- Home: a clip that is only in the cloud loads when you play it, not already when it's next. Clips on your PC start as fast as before
- Settings > Echo Profile: Delete account sits at the bottom of the page next to Delete profile, away from Upgrade and Sign out
### Fixed
- Importing clips from other apps is in your language all the way: the progress, the result and what went wrong, and the folder dialogs' titles
- Linux (KDE): links Echo opens, like Open after a share link, open the browser in front instead of behind Echo
- Linux (Flatpak on X11): small laptops whose Intel graphics only have the low-power encoder now record on it, not on the processor next to the game
- Player and editor: the play line starts with the clip when you press Space, instead of running ahead and stepping back, and after moving the trimmed part it is at the part's start right away
- Trim bar: moving the kept part shows its first frame steadily instead of jumping between its start and end, and the small preview over the bar hides while you drag the part or an end
- Editor: dragging the red play head is smooth again, and the video shows the exact frame under it instead of jumping in 2-second steps. With a fast mouse the window used to stop for a moment several times a second
- Your own storage: if a NAS folder or drive isn't connected, Echo says so and waits. Before, it saved clips to a new folder on your PC and the ones on the NAS disappeared from the Library
- Your own storage: SSH keys work for SFTP, Nextcloud and ownCloud keep a clip's date and take big clips, and addresses work without https://
- Your own storage: a wrong address, password or folder gets a clear message within a minute
- The update card: going from Stable to a beta also lists the betas in between, and the line under its link is as long as the text
- Windows: games in exclusive fullscreen with a stretched resolution (Valorant at 1440x1080) no longer record at 12 to 21 pictures a second
- Windows: Echo records on PCs where the graphics card's encoder can't open (some older AMD laptops). Before, it kept trying that one and saved nothing
- Clouds: your own S3 server on RustFS can be added, and a wrong address (the server's web page) is refused with the reason
- Clouds: your own S3 server works behind Cloudflare or another proxy, and with a key that isn't allowed to create buckets
- Clouds: signing in to Google Drive or pCloud again works when an earlier sign-in was left open
- Windows: files can be dragged into Echo while it runs as administrator
- The editor: a song you add ends with the video instead of making it longer
- Windows: clips play on PCs without a full graphics driver (Windows' basic display driver, a virtual machine, Windows Server). Before, the player said "libmpv not found" there
- Windows: Echo starts on PCs without the Visual C++ runtime, and on Windows N editions without the Media Feature Pack (it records with ffmpeg's encoders there)
- Echo Profile: the + Add to page and Copy link buttons sit in the middle of a share link's row again
- Trimming the start of a clip and pressing Replace or Save copy keeps the start you picked. Before, the clip could start up to 2 seconds early
- Linux: the Flatpak Echo records on X11 desktops (XFCE and others). 2.0.58 still stopped there: gpu-screen-recorder needs rights the Flatpak doesn't have to record a whole screen on Intel and AMD, so Echo now records the screen itself there, on the graphics chip
- Linux: hotkeys work on X11 desktops without a shortcut dialog (XFCE, Cinnamon, MATE), also in the Flatpak. Echo hears the keys without taking them from the game
- The update card: click its text to read all of what's new, click again to fold it
- Linux: the Flatpak's update card copies the update command (paste it in a terminal) instead of a Download button that only opened the website
- Linux: in the Flatpak, Copy for Discord, copied links and pasting files in the editor work without wl-clipboard or xclip
- Linux: the Flatpak finds games on X11 desktops from their windows (Steam games in a window too, Minecraft from any launcher), also while another window is in front, and Add a game lists the open games
- Linux: Delete in the Flatpak works on desktops without the portal (XFCE on Void and others): the clip goes to the Trash as it should
- Linux: a link Echo can't open in the browser is copied instead, and it says so; screenshots in the Flatpak on X11 are full size
- Linux: "Pause when away" works on X11 desktops without a screensaver service (Xfce, MATE, i3)
- Linux: Show in folder tries every way to open the folder and copies its path when none works; in the Flatpak, Start with your PC and the folder picker say what's missing instead of doing nothing
- Windows: Echo's "Saving clip" popup no longer shows up in clips (it turned into a black box there while it faded)
- Linux: saving a clip no longer slows the game down: the save runs behind the game, as on Windows (it took half the processor on slow laptops, more in the Flatpak)
- The editor: making a sticker bigger than the picture, or trimming a very short piece, sound or caption, could close Echo with your edits; trimming a video layer no longer slows the PC down; a trimmed song can be made longer again
- The editor: a piece that plays backwards stays on the main track (on a layer it played forwards); bookmarks sit at the right spot in reversed pieces; the player's zoom no longer carries into the editor
- Clouds: with two or more clouds, a folder with a space in its name (D:\Game Clips) no longer sends clips to the wrong folder
- Clouds: closing the Google Drive or pCloud sign-in page no longer blocks adding them until a restart; a password that starts with "-" or has spaces at either end now works
- Delete: a clip with only a share link (no backup) is no longer treated as backed up, so "Only from this PC" isn't offered for it; Delete everywhere stops its share link too, and keeps the cloud copy when the PC copy couldn't be deleted
- Deleting or trimming a clip while Echo uploads it now waits for the upload, so the old clip doesn't come back or stay in the cloud
- Settings: one wrong value in the settings file no longer resets every setting; a damaged settings file no longer blocks every change; the folder order can no longer wipe the settings
- Settings: setting a clip key that's shared with Screenshot now swaps it with the other clip key, as it should
- Storage: This PC's meters count only clips on this PC, follow a new storage limit at once, and update after Remove from this PC; Clean up now and Sort into game folders say what couldn't be moved
- Make smaller, Convert to AV1 and Shrink old clips can no longer run on the same clip at once (it could break the clip); captions of two clips can no longer mix
- Auto-clips: a source switched off by Echo stops at once; Counter-Strike 2 Arms Race no longer saves "Ace" clips; League double kills start at the right kill; Minecraft works with CurseForge, Prism, Modrinth, ATLauncher, GDLauncher, OneClient, Lunar and Badlion too; League kills count when the match still uses your old summoner name; moments while nothing is recorded no longer count toward the limit; Rocket League switches its stats on in the game's own settings file (goals weren't caught), knows which player you are on Steam, and uses the port set in the game
- Screenshots: two in the same second both stay; on Windows the screenshot is of the monitor picked in Settings
- Combine works with clips that have no sound; Echo Profile keeps what you typed when you pin a link or change your picture
- The tray menu and Linux notifications are in Echo's language
- Windows: the tray menu changes language right away, without restarting Echo
- Windows: a clicked update waits for a clip being saved; a second Echo no longer starts next to one running as administrator; updating works for accounts with an apostrophe in the name
- Linux: the default clips folder follows your Videos folder's own name (Vidéos, Vídeos...); clips folders on a second drive are allowed; in the Flatpak a game found by its window keeps its sound on the game track
- Linux: in the Flatpak, auto-clips say when they can't see a game's files (instead of "isn't installed"), every Open folder button works where Show in folder does, and "Pause when away" works on GNOME; hybrid laptops record on X11 in the Flatpak
- A clip no longer fails to save when one piece of the replay buffer is broken (seen on a Radeon RX 580): Echo leaves that piece out and the clip skips those 2 seconds

## 2.0.59 - 21 Dec
### New
- Auto-clips for Rob Run: Echo marks when you're knocked out, die or are arrested, from the game's own log file (marks only, no clip saved by itself) (thanks to pepitopro123123)
- Auto-clips mark where you died in Counter-Strike 2 and Dota 2: a red marker on the clip's seek bar and in the editor, next to the yellow bookmarks
- Keys on clips: turn it on under Settings > Capture Hotkeys and your clips show W A S D, Space, Shift, Ctrl and your mouse clicks as you played. Pick the look: a little keyboard and mouse, only what's pressed, or with a trail. Only those keys, only in a game, never while its chat is open, and it stays on your PC
- The cloud menu of a clip with a share link has "Post to the Community page". Echo asks first, and nothing is public by itself
- Windows: screenshots on an HDR monitor have the right colours instead of looking washed out (while Echo records, it uses the same HDR conversion as clips)
- A small arrow next to the mic button in the top bar opens a mic menu: record your mic or not, push-to-talk or open mic, and the mic volume
- Trim bar: press inside the part you keep and drag to move it, the length stays the same
- If recording, saving or the player fails, Echo sends one short error message without file names (off with "Send anonymous performance numbers")
- Settings > Cloud: the Echo Premium plans have a new layout. You see what each size holds, what it costs a month or a year, which one you have, and what you can pay with
- The Echo Premium plans can be looked at before signing in. Pick one, sign in with Discord or your email, and the payment opens
- MEGA accounts with two-factor codes can be added as a cloud
- A clip you give a new title on echoclip.link gets that name in Echo too
- Posting a clip to the Community page from Echo asks for a title and a description
- All 20 languages are complete again
- Home has a small Community button. The first time it asks before it opens the page in your browser
- Settings > Echo Profile: pointing at a badge shows its name, what it's for and since when, like on the website
### Changed
- The top bar says Echo next to the logo instead of repeating the page's name
- Settings > Quality says "up to" for the size per minute and per clip on Windows: with smart bitrate a calm screen takes much less than a busy game
- Saved clips play at an exact 60 (or 30, 120, 144) pictures a second when the recording only wobbled by a millisecond here and there, so video editors see an even frame rate (thanks to pepitopro123123)
- Home: a clip that is only in the cloud loads when you play it, not already when it's next. Clips on your PC start as fast as before
- Settings > Echo Profile: Delete account sits at the bottom of the page next to Delete profile, away from Upgrade and Sign out
### Fixed
- Importing clips from other apps is in your language all the way: the progress, the result and what went wrong, and the folder dialogs' titles
- Linux (KDE): links Echo opens, like Open after a share link, open the browser in front instead of behind Echo
- Linux (Flatpak on X11): small laptops whose Intel graphics only have the low-power encoder now record on it, not on the processor next to the game
- Player and editor: the play line starts with the clip when you press Space, instead of running ahead and stepping back, and after moving the trimmed part it is at the part's start right away
- Trim bar: moving the kept part shows its first frame steadily instead of jumping between its start and end, and the small preview over the bar hides while you drag the part or an end
- Editor: dragging the red play head is smooth again, and the video shows the exact frame under it instead of jumping in 2-second steps. With a fast mouse the window used to stop for a moment several times a second
- Your own storage: if a NAS folder or drive isn't connected, Echo says so and waits. Before, it saved clips to a new folder on your PC and the ones on the NAS disappeared from the Library
- Your own storage: SSH keys work for SFTP, Nextcloud and ownCloud keep a clip's date and take big clips, and addresses work without https://
- Your own storage: a wrong address, password or folder gets a clear message within a minute
- The update card: going from Stable to a beta also lists the betas in between, and the line under its link is as long as the text
- Windows: games in exclusive fullscreen with a stretched resolution (Valorant at 1440x1080) no longer record at 12 to 21 pictures a second
- Windows: Echo records on PCs where the graphics card's encoder can't open (some older AMD laptops). Before, it kept trying that one and saved nothing
- Clouds: your own S3 server on RustFS can be added, and a wrong address (the server's web page) is refused with the reason
- Clouds: your own S3 server works behind Cloudflare or another proxy, and with a key that isn't allowed to create buckets
- Clouds: signing in to Google Drive or pCloud again works when an earlier sign-in was left open
- Windows: files can be dragged into Echo while it runs as administrator
- The editor: a song you add ends with the video instead of making it longer
- Windows: clips play on PCs without a full graphics driver (Windows' basic display driver, a virtual machine, Windows Server). Before, the player said "libmpv not found" there
- Windows: Echo starts on PCs without the Visual C++ runtime, and on Windows N editions without the Media Feature Pack (it records with ffmpeg's encoders there)
- Echo Profile: the + Add to page and Copy link buttons sit in the middle of a share link's row again
- Trimming the start of a clip and pressing Replace or Save copy keeps the start you picked. Before, the clip could start up to 2 seconds early
- Linux: the Flatpak Echo records on X11 desktops (XFCE and others). 2.0.58 still stopped there: gpu-screen-recorder needs rights the Flatpak doesn't have to record a whole screen on Intel and AMD, so Echo now records the screen itself there, on the graphics chip
- Linux: hotkeys work on X11 desktops without a shortcut dialog (XFCE, Cinnamon, MATE), also in the Flatpak. Echo hears the keys without taking them from the game
- The update card: click its text to read all of what's new, click again to fold it
- Linux: the Flatpak's update card copies the update command (paste it in a terminal) instead of a Download button that only opened the website
- Linux: in the Flatpak, Copy for Discord, copied links and pasting files in the editor work without wl-clipboard or xclip
- Linux: the Flatpak finds games on X11 desktops from their windows (Steam games in a window too, Minecraft from any launcher), also while another window is in front, and Add a game lists the open games
- Linux: Delete in the Flatpak works on desktops without the portal (XFCE on Void and others): the clip goes to the Trash as it should
- Linux: a link Echo can't open in the browser is copied instead, and it says so; screenshots in the Flatpak on X11 are full size
- Linux: "Pause when away" works on X11 desktops without a screensaver service (Xfce, MATE, i3)
- Linux: Show in folder tries every way to open the folder and copies its path when none works; in the Flatpak, Start with your PC and the folder picker say what's missing instead of doing nothing
- Windows: Echo's "Saving clip" popup no longer shows up in clips (it turned into a black box there while it faded)
- Linux: saving a clip no longer slows the game down: the save runs behind the game, as on Windows (it took half the processor on slow laptops, more in the Flatpak)
- The editor: making a sticker bigger than the picture, or trimming a very short piece, sound or caption, could close Echo with your edits; trimming a video layer no longer slows the PC down; a trimmed song can be made longer again
- The editor: a piece that plays backwards stays on the main track (on a layer it played forwards); bookmarks sit at the right spot in reversed pieces; the player's zoom no longer carries into the editor
- Clouds: with two or more clouds, a folder with a space in its name (D:\Game Clips) no longer sends clips to the wrong folder
- Clouds: closing the Google Drive or pCloud sign-in page no longer blocks adding them until a restart; a password that starts with "-" or has spaces at either end now works
- Delete: a clip with only a share link (no backup) is no longer treated as backed up, so "Only from this PC" isn't offered for it; Delete everywhere stops its share link too, and keeps the cloud copy when the PC copy couldn't be deleted
- Deleting or trimming a clip while Echo uploads it now waits for the upload, so the old clip doesn't come back or stay in the cloud
- Settings: one wrong value in the settings file no longer resets every setting; a damaged settings file no longer blocks every change; the folder order can no longer wipe the settings
- Settings: setting a clip key that's shared with Screenshot now swaps it with the other clip key, as it should
- Storage: This PC's meters count only clips on this PC, follow a new storage limit at once, and update after Remove from this PC; Clean up now and Sort into game folders say what couldn't be moved
- Make smaller, Convert to AV1 and Shrink old clips can no longer run on the same clip at once (it could break the clip); captions of two clips can no longer mix
- Auto-clips: a source switched off by Echo stops at once; Counter-Strike 2 Arms Race no longer saves "Ace" clips; League double kills start at the right kill; Minecraft works with CurseForge, Prism, Modrinth, ATLauncher, GDLauncher, OneClient, Lunar and Badlion too; League kills count when the match still uses your old summoner name; moments while nothing is recorded no longer count toward the limit; Rocket League switches its stats on in the game's own settings file (goals weren't caught), knows which player you are on Steam, and uses the port set in the game
- Screenshots: two in the same second both stay; on Windows the screenshot is of the monitor picked in Settings
- Combine works with clips that have no sound; Echo Profile keeps what you typed when you pin a link or change your picture
- The tray menu and Linux notifications are in Echo's language
- Windows: the tray menu changes language right away, without restarting Echo
- Windows: a clicked update waits for a clip being saved; a second Echo no longer starts next to one running as administrator; updating works for accounts with an apostrophe in the name
- Linux: the default clips folder follows your Videos folder's own name (Vidéos, Vídeos...); clips folders on a second drive are allowed; in the Flatpak a game found by its window keeps its sound on the game track
- Linux: in the Flatpak, auto-clips say when they can't see a game's files (instead of "isn't installed"), every Open folder button works where Show in folder does, and "Pause when away" works on GNOME; hybrid laptops record on X11 in the Flatpak

## 2.0.58 - 16 Dec
### Fixed
- Windows: updating from inside Echo could stop with "Failed to kill Echo. Please close it first then try again"
- An update that stops part way now opens Echo again, instead of leaving it closed
- An update offered just before a new version came out could fail with "signature didn't match". Echo now asks again and downloads the right file
- A version that crashed in its first seconds could never update to the fix. Echo now looks for an update right away after such a start, and installs it by itself if it happens twice in a row
- An update taken back on the server is no longer offered on the update card or in the tray menu
- Echo installed where your account can't write (for example by another user) no longer tries the same update again and again; it offers the download instead
- Linux: after an update the new Echo sometimes found the old one still closing and quit too, leaving no Echo running
- Linux: Echo started at login on some desktops (Ubuntu 22.04) closed for good when it updated or restarted
- Linux: a new AppImage is tested before it replaces the working one, so an update that can't start on your PC leaves Echo as it was
- Linux: a tar.gz Echo started from another AppImage app no longer takes that app for itself (updates and the menu entry)
- Linux: the Flatpak Echo records on X11 desktops (XFCE and others). It stopped with "gpu-screen-recorder stopped (exit status: 1)"
- Linux: Send log copies the link in the Flatpak too, and shows the link if it can't be copied

## 2.0.57 - 16 Dec
### Added
- Edit together: select clips in the library and pick "Edit together" in the right-click menu. The editor opens with all of them on the timeline, oldest first
- The editor's Media button shows your clips in the side panel, with their pictures and a search. Click one to add it to the timeline; "From a file…" still opens any video or sound
### Changed
- Library: the bar for selected clips is calmer - flat buttons like the editor's tools, no coloured frame, × to clear the selection
- Share links say what the clip was recorded in: its resolution, frame rate and bitrate
- Clips name their sound tracks: Mix, Desktop, Mic, Game, Voice chat, Browser and Music. DaVinci Resolve, VLC and other editors show those names instead of Track 1 to 7
### Fixed
- The editor's Export menu (Same size as the clip, Sound only, ...) was in English in every language
- Settings: scrolling the list on the left up could pull it back down to the open page
- Pieces from another video on the editor's timeline showed no pictures, only the file name. They show that video's pictures now
- Several videos dropped on the editor at once could land on the timeline in a different order than dropped
- Linux AppImage on Fedora 43+, Nobara and Bazzite without the system's mpv: Echo closed at start whenever you had clips, and after every save. The video player library inside the AppImage is too old for these graphics drivers. Echo now checks it first and, if it would crash, asks you to install mpv (Fedora/Nobara: mpv-libs) instead
- Linux: the Storage limit and "Delete clips older than" could delete clips for good when they couldn't go to the Trash, while Echo said they went there. Now a clip that can't go to the Trash stays
- "Delete clips older than" removed imported clips within hours, because an import keeps the clip's old date. It now counts from the day the clip came into Echo
- With "Get clips from my other PCs" on, clips removed by the Storage limit were downloaded again and removed again, over and over. They now stay in the cloud only
- A clip saved at the moment the recorder restarted (headset unplugged, settings saved) could be lost or hold the wrong seconds. The restart now waits for the save
- Two clips saved in the same second (or at the autumn clock change) no longer overwrite each other
- Windows: a clip could fail to save when an antivirus held the new file for a moment, and was then removed an hour later. Echo now waits for it
- Linux AppImage: the check of the built-in video player now runs once per version, not at every start
- Linux: with only a game controller or a mouse readable (not in the input group), clip keys did nothing all session. Echo now uses your desktop's shortcuts then, and mouse-button keys still work
- When the Storage limit can't move a clip to the Trash (no Trash on that drive), Echo now says so instead of saying your favourites are over the limit
- Cloud: Cancel on one upload stopped other uploads too. It now stops only the one in its box
- Cloud: two cloud changes at the same moment could undo each other, and a list cut off by a crash could be emptied. They now save one after another, and always as a whole file
- Cloud: "Download" in Manage Echo Cloud space could write the cloud copy over a clip on this PC that had been made smaller. A clip on this PC is never written over now
- Cloud: trimming a shared clip with Replace right after sharing it could leave the link playing the untrimmed clip. The link's Discord preview and the share page's copy of the untrimmed clip now go too
- Cloud: Cancel no longer hangs on a stalled connection
- Captions: a download that broke off is no longer kept, so the next try downloads it again
- Hotkeys on Danish, German, French and other keyboards: Shift+8 was saved as Shift+9, AZERTY Alt+1 as Alt+7, and keys like Æ and Ø couldn't be picked. Echo now saves the key you pressed
- Settings: a crash or power cut while saving could reset every setting (clips folder, Echo Cloud sign-in, hotkeys). Echo now keeps the last good copy and reads it if needed
- Windows: a Numpad Enter hotkey also fired on Enter, so sending a chat message saved a clip
- Windows: the Win key or the Menu key as push-to-talk was never heard, so the mic stayed silent in clips
- Windows: links with an & in them (Dropbox links, the Discord sign-in) could open cut off. Echo now opens links the normal Windows way
- Windows: "Run as administrator" on a standard account started Echo as the administrator's account, with their settings and an empty library. It now says it needs an administrator account. When it does start, the new window shows
- Linux: a keyboard or mouse plugged in again on the same port stopped working as a hotkey device until Echo restarted
- Linux (KDE shortcuts): deleting a hotkey row could move the other keys to other jobs. Each key now keeps its own job
- Linux: when the desktop's shortcut service restarted, the keys stopped until Echo restarted. Echo now sets them again
- Linux: starting Echo again or Open in the tray now brings the window forward on Wayland, also when it was minimized
- Linux: two Echos starting at the same moment could both record
- Linux: when the tray wasn't ready yet at login, Echo had no tray icon all session and closing the window quit Echo. It now tries again for a minute
- Linux Flatpak: Echo thought the game closed every few seconds and checked the cloud every 10 seconds while you played
- Updates: Echo only installs a version newer than the one it has
- Linux AppImage: one crash of the video player check no longer turns the player off for the whole version; it is checked again first
- Voice chat back on "by app" after picking a voice device: the voice was mixed into the main track twice until Echo restarted
- "Only the apps below": the Game volume did nothing while the game played on the desktop device
- After ffmpeg stopped taking the sound for 8 to 15 seconds, the sound in every later clip came early. The recorder now restarts to put it back in step
- Windows: Echo no longer stops other programs' ffmpeg or rclone (an rclone mount, your own ffmpeg job) when recording starts, only its own
- Windows: with ransomware protection (Controlled folder access) on, a failed save now says that it may be the cause
- Windows VR: Echo no longer looks inside every open program every 20 seconds while SteamVR or Oculus runs
- Renaming or merging a folder while a clip was being saved into it could lose that clip. The folder change now waits for the save
- Windows: Copy (the file to the clipboard) did nothing for clips on a network drive
- Editor: a zoom could show a name you had blurred in the exported video. The blur now goes on first, as in the preview
- Editor: Separate audio on a piece from another video took sound from the main clip. It now uses that video's own sound
- Editor: pieces copied from one clip and pasted in another showed the wrong video. They keep their own clip now
- Editor: deleting several things at once could delete the wrong piece
- Editor: videos filmed upright on a phone came out with the wrong size
- Editor: an export stops when Echo closes, and its leftover files are cleaned up
- Editor: pressing Edit on a second clip while the first was opening showed the wrong video
- Merging two folders that both had a clip with the same name took the tags, star and bookmarks from the clip that stayed. Both keep them now, and renaming a clip to a name another folder already uses says so instead
- Dropping more videos while an import ran could save a half-copied video as a clip. The second import now waits for the first
- The Storage limit counted clips that are only in Echo Cloud, so it could move clips on this PC to the Recycle Bin too early
- Clean up now moved imported old videos to the Recycle Bin straight away (they keep their old dates)
- Renaming a clip to a name starting with a dot hid it, and on Linux a rename that only changed upper/lower case could overwrite another clip
- A clip saved with a silent stand-in sound track (a track with no sound at all) could lose its last seconds
- Echo didn't record at all when the clips folder was on a drive that wasn't connected yet at login. Now it records, and saving says when the folder isn't there
- When the recorder couldn't start again, Echo played the "Recorder stopped" sound every few seconds. Now it says so once and keeps trying quietly
- Windows: exports failed when your user folder had an apostrophe in its name (like O'Brien)
- Copy for Discord on two clips at once could give one clip the other's video
- Choosing a smaller Storage limit and changing your mind within 4 seconds still moved clips to the Recycle Bin
- Record: when the graphics driver reset (Windows) or the PC woke from sleep (Linux) during a Record, the rest of it had no picture or no sound. Echo now repairs the recorder during a Record too, losing about 2 seconds
- Windows: deleting a clip on a USB or network drive, or one too big for the Recycle Bin, deleted it for good while Echo offered Undo. Echo now leaves the clip and says why
- Windows: when an old clip couldn't be deleted because it was open, Echo stopped all its other work (a Record's sound, share links, imports). Now it tries again later
- A clip key could be the same as the Privacy or push-to-talk key, so one press saved a clip and wiped the buffer, or every talk saved a clip. They now swap like other keys
- Quitting or restarting Echo while a clip was being saved lost that clip. Echo now finishes the save first (30 seconds at most)
- A Record recorded in H.264 that was saved after switching to HEVC (for example after a crash) failed every time. It now saves
- Editor: when an export finished, it closed the editor even if you had opened another clip meanwhile, and its unsaved edits were lost. Now only the editor that started the export closes, and only when nothing changed after the export started
- A share link made while Echo Cloud's sync was converting the same clip could upload a broken copy. The second one now waits and uses the finished copy
- Continue with Discord: a sign-in page someone else sent you could sign their Echo into your Echo Cloud account. Now a sign-in only finishes in the browser tab that started it, and Echo shows a code that the page asks you to check
- Windows, with Wave Link, Sonar or VoiceMeeter: when a game sends its own voice chat to your Voice chat device and Mix contains "Only the apps below", the voice chat was in the clip twice. Now it's in there once

## 2.0.56 - 14 Dec
### New
- Windows: your Discord status names the FiveM server you're on, like "Clipping SADRP". Click it and it still says FiveM
- The status also shows the mode you play in Counter-Strike 2, like Competitive or Wingman (turn on its auto-clips for that). One switch turns both off: Settings > App > Show server and game mode
### Changed
- Editor: with nothing selected, the panel on the right lists what you can add (text, captions, zoom, blur, sticker, freeze frame, a picture). The shortcuts moved behind one line at the bottom
- Editor: new sliders, with the value on the right
### Fixed
- Linux, AMD graphics cards: in dark scenes, like an open menu, the middle of the picture turned to mush for a blink every 2 seconds. Dark pictures keep their detail now, and files stay about the same size

## 2.0.55 - 14 Dec
### New
- Put any app on the Music, Voice chat or Browsers track yourself: Settings > Audio > Add an app lists what's playing sound right now. For players and voice apps Echo doesn't know, or a browser you only use for music
- The music player Sonora is on the Music track by itself
### Fixed
- Windows, AV1: no clip and no recording could be saved in 2.0.53 and 2.0.54. They save again, and a long recording (Record) that failed this way is saved by itself the next time Echo starts
- Linux, NVIDIA: when the driver is older than the system's FFmpeg needs, Echo now says so and what helps, instead of telling you to install a VAAPI driver
- Clips could have an uneven step every 2 seconds, most at 30 or 60 FPS. Frames now come evenly from start to end
- The window no longer freezes for a moment when you click Continue with Discord
- Linux: more apps are found by the name of their sound (apps that play through ALSA), so they land on their own track
- Linux Mint and other Cinnamon, MATE or Xfce desktops: Echo's Flatpak no longer stays on "Starting…" for ever. These desktops don't let Flatpak apps record the screen, so Echo says that now and points to the AppImage
- Settings > Audio says so when an app turned down to 0 is still in your clips, and how to leave it out

## Echo Cloud - 14 Dec
### New
- Share pages say how the clip was recorded: resolution, FPS and bitrate. Links made with Echo 2.0.57 or newer have all three, older ones only the resolution
### Fixed
- Share pages: a title with [square brackets] in it no longer gets a red dashed line around it
- Profile pages: the follower count lines up with the views and clips beside it

## Echo Cloud - 13 Dec
### Fixed
- Signing in with Discord no longer says "This sign-in has run out" while your account is still being made. It works in every version, no update needed

## 2.0.54 - 13 Dec
### Fixed
- Linux: when the screen recorder stops by itself (a graphics driver crash, for example), Echo notices and starts it again. Before, it kept saying it was recording, with sound but no picture, and clips failed
- Linux: if your graphics driver can't record H.264 (Fedora leaves it out), Echo records with your processor instead (720p, 30 FPS) and says which driver to install for the full quality. Before, no clip could be saved
- Windows: after a game kept the graphics card very busy, Echo no longer records the same pictures hundreds of times a second to catch up. That made clips bigger, saves slow and the PC busier

## 2.0.53 - 13 Dec
### Fixed
- Windows: each frame in a clip now plays at the moment it was on screen, so clips should no longer slow down and speed up again when a game keeps the graphics card busy
- Windows: the clip sound stays in time with the picture when Echo gets fewer frames for a while (it could end up as much as 1 second late)
- Long clips (like 5 minutes) are as long as their key again on a busy graphics card - a 5-minute clip could come out over 6 minutes long, and the recording started over after it
- Linux: Echo records your main monitor (it could record another one on PCs with two or more), and Settings > Quality > Monitor lists your monitors so you can pick one
- Settings > Hotkeys takes numpad keys as themselves: Numpad * was saved as the 8 on the main keyboard. The numpad's keys show as "Num *", "Num 7" and so on
- Free up space on this PC: the clip stays where it is in the list and turns into its cloud card, instead of vanishing for a moment and coming back
- Home: the L key opens the share link box under the Share link button, like a click, instead of in the middle of the clip
### Changed
- Windows: when the mic test or the self-test gets no sound at all from the mic, it says to install the sound driver from your PC or motherboard maker (Windows' own driver can give Echo a silent mic while Discord hears it)

## 2.0.52 - 11 Dec
### New
- One key for two jobs: a clip key can also take a screenshot, add a bookmark or start / stop recording - set the same key (or mouse button) for both in Settings > Hotkeys and one press does both. Two clip keys still swap

## 2.0.51 - 11 Dec
### New
- Echo in Czech (čeština)
- Settings > App Settings > Open maximized: turn it off and Echo opens as a normal window you can size yourself instead of filling the screen
- Mouse buttons as hotkeys and push-to-talk: set the middle button or a side button (Mouse 4 / Mouse 5) as a clip key, Record key or push-to-talk key in Settings > Hotkeys, with or without Ctrl / Alt / Shift. Linux: needs access to input devices (the input group)
### Changed
- Shorter descriptions in Settings and messages: sentences that only explained why something is fast or plays everywhere are gone; the anonymous numbers text names the install number
- The update check sends a random install number while "Send anonymous performance numbers" is on, so a PC whose internet address changes isn't counted as a new one (it says nothing about you; privacy page updated)
- The first-start setup asks whether Echo should start with your PC - off unless you turn it on (Echo never adds itself to your startup apps) - and whether it then stays in the tray
- Windows 10: Settings > Games > "Only the game window" says that Windows 10 draws a yellow border around the game while it records that way (only Windows 11 lets Echo turn it off); "Whole monitor" has none

## 2.0.50 - 10 Dec
### New
- Settings > App Settings > About: "Rules for shared clips" opens the content guidelines and the terms
- The first-start setup offers "Record whole games" as an optional step
- Settings > Audio > Sound devices: record game and desktop sound from any output device, and voice chat from its own device instead of by app - for Elgato Wave Link, SteelSeries Sonar, VoiceMeeter and other mixers (GitHub #6)
### Fixed
- Windows: ffmpeg, ffprobe, rclone and the video player library in the installer are code-signed too, not only Echo itself

## 2.0.49 - 9 Dec
### New
- Caps Lock can be set as a hotkey or push-to-talk key (Echo didn't notice it being pressed)
- "+ Add clip key" (was "+ Add hotkey") adds a save key with a free key and length, and waits for you to press your own key
- When a share link is copied while Echo is in the background, a popup says so - no need to switch back to check

### Recording
- Linux: recording with AV1 works with gpu-screen-recorder (before, Echo said no video encoder worked)
- Windows: a microphone that gives Echo nothing but silence while other apps hear it (seen with Windows' own "High Definition Audio Device" driver) is recorded the way Discord opens it, as a voice-call stream. Echo only switches when that one really hears your voice and its own stream doesn't, so mics that work are never touched
- Linux on GNOME (Ubuntu, Fedora Workstation) without the input group: hotkeys work through GNOME's shortcut service - it refused Echo because Echo hadn't said which app it is
- Linux: when gpu-screen-recorder is missing, Echo points to its Flatpak, which has it built in (it said to install it from the software store, which Ubuntu and others don't offer)

### Home and the window
- Linux with an NVIDIA graphics card: clips no longer show stripes or broken blocks in Echo's player (they were fine in other players)
- Storage and the confirm dialogs leave the top bar lit: you can move, maximise and close Echo while they're open, like with a clip open
- Hovering a Library sidebar row or a button fades its icon and text in with the background, like the Settings sidebar
- The in-game "Clip saved" popup follows Settings > Appearance > Animations too
- The editor's colour picker says "Colour" like the rest of Echo
- Thin lines are exactly one screen pixel at every display scale (at 115 % some were two pixels and looked blurry), and checkboxes have the same rounded corners as the rest of Echo

### Behind the scenes
- Send log leaves your user name out of folder paths (it already left out email addresses, passwords and keys)
- Send log while signed in to Echo Cloud: the log starts with a short reference code, so support can tell it's yours when you post the link - your name and email stay out of it
- Linux: Send log works without wl-clipboard - the log was sent, but Echo said it failed and showed no link. Now the link opens in your browser to copy from there
- Linux: install hints show your system's own command (apt, dnf, pacman or zypper) instead of always Fedora's dnf

## 2.0.48 - 8 Dec

### New
- Settings > Games has "Add a game": pick a game Echo doesn't notice by itself (for example one you play in a window) from the programs that are open, or type its program name, and Echo records it as that game from then on
- Settings > Games: "Full-screen apps count as games" - turn it off and Echo records only the games it knows and the ones you add, not every full-screen app
- Pause recording: a Pause / Resume button in the Record button's menu and "Pause / resume recording" in the tray menu - nothing is recorded and the replay buffer is emptied until you resume (the same as the Privacy key, which now needs no key)
- The Record button has a small menu (the arrow, or right-click) with Pause recording, "Record whole games" and "Recording settings…" (opens on the Recording tab)
- Up to three push-to-talk keys (Settings > Hotkeys > Another push-to-talk key), e.g. a game's voice chat and its radio: your mic is recorded while any of them is held
- A Record-button recording cut off by a crash or a power cut is no longer lost: Echo saves it the next time it starts, with its bookmarks
- Settings > Appearance > Animations: Auto / On / Off for Echo's own fades and slides, separate from the system's animation setting. Auto turns them off on a PC that draws without a graphics driver; progress bars keep moving either way
- Settings > App > Sounds: each sound has its own Choose .wav button next to Preview, and Reset once you picked your own (it shows the file's name), instead of one big Your sounds button
- On echoclip.link/settings you can change your account's email: a code goes to the new address, and Discord sign-in and your plan stay as they are

### Recording
- Recordings you make with the Record button save much faster (clips from the replay buffer save as before): the sound is now made while you record instead of all at the end, so stopping an hour-long recording only joins the files, and the recording takes about 40 % less space on the disk while it runs
- Long recordings: while one is saved, the library shows a "Saving recording…" card with how far it is and about how long is left (an hour-long recording used to show nothing until it was done). Recordings over 10 minutes are written once instead of twice, so they save much faster on hard drives
- Windows: no yellow border around the recorded window or screen
- Windows: when the graphics card can't encode fast enough one frame at a time (4K at 60 fps on an RTX 5080 only managed about 40-49), Echo switches it to working on several frames at once while it records, keeping your frame rate and quality, and remembers that for next time
- Windows: sound is recorded at 48 kHz at most - a headset running at 96 kHz (like SteelSeries Sonar) made 4K 60 fps recording lose frames
- Windows: alt-tab out of a game in exclusive fullscreen no longer empties the replay buffer - Echo keeps recording the game's window while it's minimised (the picture holds, the sound goes on) instead of pausing or switching to the whole screen
- Linux: the replay buffer is kept on the disk (in Echo's cache folder) instead of /tmp, which is held in RAM on Fedora, Nobara, Arch and others - it took a few GB of memory away from your game there
- Record turns red with "Starting…" the moment you click it (with other Recording settings Echo restarts its recorder first, about a second) instead of greying out
- Saving with nothing recorded yet says the buffer is empty instead of "No such file or directory"
- Linux AppImage on Bazzite, Silverblue or SteamOS without gpu-screen-recorder: Echo now says to use its Flatpak (it has the recorder built in) instead of a dnf command those systems can't run
- Settings > Quality: the line under Bitrate knows your screen's real size ("Native" was "1440p or 4K") and warns when the bitrate is low for the size and frame rate - dark and busy scenes break into blocks first - with the number that looks clean
- The self-test flags a microphone that is barely audible (peak under -40 dB) instead of calling it fine, and says how to turn it up

### Clips, editor and player
- Fixed in the editor: an exported edit kept only the mixed sound, so the separate tracks (game, voice chat, browser, music, mic) were gone. They now stay in the export, cut the same way as the video, after the mix (players and Discord still play the mix). A track you muted in the editor stays silent in the export too. YouTube, TikTok and Discord exports stay one track
- Editor: a piece of a clip with separate sound tracks says how many it has and that Separate audio (U) puts each on its own row (they only showed after U, so they looked missing)
- Trim: Save and Replace show a progress bar while the clip is made, and a trim with a cut in it starts at the selection instead of first reading the clip from the start (much faster at the end of a long clip)
- Linux: on PCs with a smaller processor (8 threads or fewer), trims that are re-encoded use the graphics card (AMD / Intel) instead of the processor
- Linux: clips no longer play slightly washed out (dark parts looked grey) with the graphics card decoding them - they now look the same as on Windows, in Discord and in the browser
- Player: a click on the volume ticks now sets the volume where you click, like other players (it used to mute; the VOL label and M still mute)
- Linux Flatpak: Delete works on KDE desktops (Bazzite, Nobara, Fedora KDE) - the clip goes to the Trash instead of "the desktop's Trash said no"
- Storage limit (Settings > Storage): favourites are never sent to the Trash any more, Echo says when the oldest clips went (with Undo), and gives one heads-up when your clips reach 90 % of the limit
- Tidy up: deleted clips can be brought back with Undo, like everywhere else
- Tidy up marks edits that only have the mixed sound while their original still has the separate tracks, so you don't delete the only copy by accident
- Settings > Clips & Storage: "What's using space" shows the real numbers after clips were deleted, cleaned up or removed by the Storage limit (it kept the numbers from when Echo started)
- The clip menu no longer shows "Convert to AV1" for a moment on a clip that is already AV1
- The bar under a cloud-only clip that's starting to stream glides smoothly (it jumped along like a slideshow)

### Home and the window
- Home's short freeze when it opens is much smaller, also coming back from Settings or the Library: the video player is kept ready while you use Echo's window (it's let go a few minutes later, or a minute after Echo goes behind other windows), and its library stays loaded
- Home's "Up next": an older clip after the new ones now plays in Home's own player like the others (it opened the full player)
- Home's Share link opens the link menu under the button (copy, and how long the link lasts), like Share on a Library card - it made a link at once with no choice
- A clip you copy, share, upload or edit from the Library no longer shows as "New since you last looked" on Home
- Windows 11: Echo's window has the normal soft shadow, thin edge and round corners (it looked like it was floating on dark desktops); its own title bar stays
- Linux: a thin edge round Echo's window, so it no longer blends into a dark desktop (not when maximised)
- Menus: rows fade their hover in and out and keep an even gap to the menu's corners; the tips in the Copy menu and the speed menu show next to what you point at (they showed in the top-left corner, and the Copy menu's not at all)
- Settings rows fade their hover light out as the mouse moves on, like on the website
- The messages at the bottom of the window (Downloading…, Clip deleted · Undo, ...) all have one width, grow from the bottom, and fade in and out smoothly - they jumped between widths and sizes before
- Save clip is no longer glaringly bright under the mouse
- The picked choice in a row of choices (Quality presets, segmented options, editor tools) sits the same distance from every edge
- The Quality banner's colour fade no longer shows diagonal bands
- The player's filmstrip: smooth round ends, and the white trim handles follow its corners; the bar under it no longer pokes out at the bottom-right corner
- The × that hides the Echo Profile prompt at the bottom left shows when you point at the row, so the row stays quiet

### Behind the scenes
- After a crash, Echo says once in its next update check that it crashed (only with "Send anonymous performance numbers" on), so a version that crashes more than the one before is noticed and held back
- If a feature misbehaves in a release, it can be switched off from Echo's server until a fix is out, without a new version
- Windows: the minute that stuttered most while recording is sent with the anonymous performance numbers, with the step that held it up, so stutters can be fixed without a log. Echo's own log says which step held the encoder each minute
- Echo's log: rare recording problems (a stuck sound write, a server that can't be reached) are written once and then summed up every 10 minutes instead of on every try; moments where Echo's window was held up for a moment are noted, to find what causes them
- Dev channel: when the dev code changes, Echo moves itself back to Stable at its next update check and says so (it kept saying Dev while it already got Stable builds)
- All the new texts are in the 19 languages

## 2.0.47 - 6 Dec
- Fixed on Linux: with ffmpeg 7 or older (Ubuntu 24.04 and others) no sound reached the replay buffer and every clip failed to save. Clips save again there. If gpu-screen-recorder isn't installed, Echo now says so instead of a vague "Recorder failed to start"
- New in the editor: more than one layer lane. Right-click the timeline for a new lane, and drag a piece of the video up into any lane (the lane lights up while you drag). Blur, zoom and picture boxes share the lanes with texts and captions instead of a separate Effects row, and get a new lane when they overlap
- New in the editor: Ctrl+C / Ctrl+V copies pieces of the video. The copy goes right after the piece under the play head
- Editor: texts, boxes, layers and the 9:16 frame snap to the middle, the edges and each other with guide lines (hold Alt to place freely), and Centre buttons put them in the middle at once. Space no longer jumps to the end of the clip, and dragging the play head is smooth again
- The ring around your profile picture uses the same frame colours as the website
- Settings search finds the words in your own language, not only the English ones, and the editor's animation buttons no longer stick out of the panel in longer languages
- Every new text is translated in all 19 languages

## 2.0.46 - 6 Dec
- Fixed: clips recorded in AV1 (Settings > Quality > Video format) couldn't be saved on Windows - every save failed with "ffmpeg failed to join the clip". AV1 clips save again, just as smooth at 120 and 144 fps as H.264 and HEVC

## 2.0.44 - 6 Dec
- New on Windows with two graphics cards: Settings > Quality > Recording GPU. Auto records with the card the monitor is on, as before; pick the other card (for example an NVIDIA card next to the processor's Radeon graphics) and Echo records with that card's encoder. If it doesn't work there, Echo falls back to the usual way by itself
- New on Windows: Settings > App > "Run as administrator". Games that run as administrator never got Echo's key presses, so the save keys did nothing in them. Turned on, Echo starts again with administrator rights (Windows asks once), and Start with Windows then starts it that way without asking
- Fixed: the switches in Settings > Auto-clips (each game, "When you shout" and their events) didn't stay on and said "unknown setting"
- Windows: Echo asks for its graphics work to run ahead of the game's. With a game that keeps the graphics card full (seen at 4K on an RTX 5080), recording waited behind the game for seconds, and clips came out choppy with "GPU busy". Echo also no longer waits for the card in its dark-scene check, and the once-a-minute recording line in the log is right again after the recorder restarts

## 2.0.42 - 5 Dec
- Fixed: on some Windows PCs (seen on an AMD RX 9060 XT) Echo recorded nothing at all: the graphics card's encoder took the pictures and never gave any back, and Echo kept restarting the same way. Now a way of recording only counts as working once the first picture really arrives, and otherwise Echo moves on to the next one within about 13 seconds (the same graphics card's encoder, reached another way) and goes straight to that one for the rest of the session
- Fixed: on Windows, playing a clip in fullscreen could show only a black screen, flickering now and then, while the normal window worked (seen on an AMD RX 580). The graphics driver took over Echo's fullscreen window like a game's and stopped showing the video in it; the window now sits one pixel past the bottom of the screen, so it stays a normal window. This also stops the "GPU busy" warning and lost frames it caused in a recording running at the same time

## 2.0.40 - 5 Dec
- New: Settings > Quality > Recording > "Record whole games" (off until you turn it on). Record starts by itself when a game opens and saves when the game closes. A Record you start yourself is never stopped by it, and if you stop one it started, it waits until the game closes
- Your clip keys now work while Record runs, also when Record uses its own quality settings (before, clips were off then), so you get the whole game and the clips. Auto-clips save their clip during a Record too, and still drop a bookmark in the recording
- New auto-clip: "When you shout" (Settings > Auto-clips, off until you turn it on). A sudden yell or big laugh into your microphone while a game is open saves the moment, in any game. Echo learns how loud you usually talk, so normal talking, coughs and desk knocks don't count, and a muted mic never does
- Exporting a part from late in a long clip or Record no longer sits at 0% first: the editor jumps straight to your cut instead of reading the whole video up to it (a cut 7 minutes into a 10-minute 1440p 120 fps Record waited about 30 s)
- Fixed: on Windows, clips could play in jerks even though the game ran at 60 fps (seen on an RX 580 and an RTX 4060): the graphics card hands finished frames back in bunches and sometimes holds them for up to half a second, and Echo gave each frame the time it arrived. Frames now get even times that follow when they really came only slowly, so clips play smooth and the sound stays in sync
- Fixed: on Windows with a 60 Hz monitor, recordings of the whole screen missed a picture and showed the one before twice, many times a minute (a tester's clip had 17 % repeated frames, with the game well over 60 fps). Echo's capture now keeps its timing between the monitor's refreshes, so every refresh is caught once. 144 Hz monitors weren't affected
- "Send log" now says how evenly the frames of your newest clip come, and Echo's log notes it after every save and Discord-size copy, so a choppy clip can be looked into without sending the file
- On AMD cards Echo also tells the encoder never to drop frames in Discord-size copies, edits, share links and cloud copies, and Discord copies made before are made again once
- When a Discord-size copy has to come out at a lower resolution or frame rate to fit, the "Copied" message says so (for example "at 720p and 30 fps to fit 10 MB") and that trimming the clip or a bigger size keeps full quality
- Settings > Echo Profile: the banner and your name now show the colours you picked on the website's Customise page

## 2.0.39 - 4 Dec
- Fixed: Echo maximized, minimized and opened again could come back with Windows' own title bar above Echo's and take no clicks until it was un-maximized. Echo now has Windows work out the window's frame again when it comes back
- Coming back from the taskbar really no longer rebuilds Echo's whole window (2.0.38 still did it from a second event), and Echo notes in its log how the window came back
- The share menu's "Expires" choice shows the picked lifetime as a soft violet chip instead of a dark box, and menu rows no longer show a small line at their left edge on mouse-over
- Library: the thin lines between the buttons at the top sit in the middle again instead of near the top
- Fixed: on Windows, saving a clip in a game running in exclusive fullscreen threw you back to the desktop. Echo no longer shows its "Clip saved" popup over those games; the save sound tells you instead
- Echo now warns when the drive its replay buffer lives on runs out of space (on Windows always drive C:, wherever your clips go): the status card says "Drive almost full" and how much is free. Before, the recorder just stopped and clips quietly stopped saving
- Linux: ultrawide and other wider-than-16:9 screens now record at the height you picked (a 3440x1440 screen at 1080 came out 1920x804)
- A sent log now says the size Echo really records at and the newest clip's size and frame rate, not only the setting

## 2.0.38 - 4 Dec
- Settings > Pause when idle is now on (after 10 min) unless you changed it: a PC left on no longer records an empty desktop all day. It never pauses while a game is open or you're in a voice call, so playing with a controller keeps recording
- Fixed: on PCs where Echo can't record straight on the graphics card (the backup way, about 1 in 20 PCs), it used several times more processor than needed and clips came out with the brightness and colours slightly off
- Fixed: on Windows the sound in clips came after the picture, the whole clip through: by the time the graphics card's encoder took to start (about 0.3 s on most PCs, up to a second on some). The sound now starts with the first picture. Long sessions also no longer let the two slide apart
- Fixed: very wide monitors (5120x1440 and up) with H.264 fell back to the slower backup recording on NVIDIA cards. Echo now records them a little smaller (4096 wide), which the encoder can take
- Coming back from the taskbar no longer rebuilds Echo's whole window twice (it worked out a size for the tiny minimized window). A tester's window froze right there after minimizing it full screen
- When recording can't start on the graphics card, Echo now notes why in more detail, so those PCs can be fixed

## 2.0.37 - 4 Dec
- New: sign in to Echo Cloud with Discord in the app too (Settings > Cloud > Continue with Discord), like on the website
- Making a share link without Echo Cloud now says once that it will be a link from your own cloud (Google Drive, ...), and with no cloud at all a box says why there is no link
- After signing in again, your clips get their share links back (Stop sharing and Copy share link show again, with the same link)
- Library: an edited clip sits right next to its original (with Newest first just before it) instead of at the top
- Windows: in night scenes that are about half dark the picture no longer jumps between sharp and soft every second or two
- Linux: an Echo installed by a package manager (the AUR) says to update it there instead of showing a command that can't work

## 2.0.36 - 3 Dec
- Fixed: on laptops with two graphics chips Echo couldn't record when Windows ran it on the NVIDIA / AMD card (every mode failed); it now records the screen with Windows Graphics Capture there
- Fixed: on some Linux PCs with the system's ffmpeg every recording mode failed ("thread_queue_size cannot be applied to input"); Echo now leaves that option out where ffmpeg doesn't know it
- Fixed: short gaps in the sound on some PCs when ffmpeg read the sound slowly for a moment; Echo now keeps up to 8 seconds waiting instead of dropping it
- Share links of AV1 clips with Echo Cloud are much faster: the smaller H.264 copy is made and uploaded at the same time, like any other clip (it used to convert the whole clip first, then upload it, then make a third copy for Discord)
- Uploads to Echo Cloud are much faster and survive a dropped connection: big clips, share copies, long clips shared right away and the Discord-size copy now go up in parts, three at a time, and a part that fails is simply sent again (a 465 MB clip used to go up in one piece at a few Mbit/s and fail at 66 %)
- Share links of AV1 and 120 fps clips: the copy is made once and sent while it's made (Echo used to give up on it part way and make a second, bigger one), the Discord-size copy is made at the same time on the graphics card, and the progress bar moves smoothly instead of crawling and jumping
- Cancel works at every step of making a share link, also while the Discord-size copy is made (the link is taken back)
- New: Settings > Cloud > Upload speed - keep uploads and share links under 5 to 100 Mbit/s so games and calls stay smooth (Unlimited by default)
- Error messages no longer show the upload link
- A sent log now says more about the PC (every graphics chip and its monitors, refresh rate, battery or plugged in, which ffmpeg) and has a performance line every 10 minutes
- Editor: Ctrl+C / Ctrl+V copies texts, captions, boxes and pictures, at the playhead
- Editor: texts and captions stay on top of a pasted picture, in the same font as everywhere else
- Editor: drag on empty timeline space to select what the box touches (Ctrl adds); text pieces keep the row you put them in
- Editor: drag captions in the list to reorder them; clicking a caption on the timeline scrolls the list to it; changing the size of a selected caption changes only that one
- Editor: a "sticker" is now called an Image, and dragging an image or text on a paused video is smooth; blur boxes are drawn on the graphics card
- Editor: separated sound and picture are fully apart
- Player: a new speed menu - steps, a fine line from 0.1x to 4x and a box to type any speed (on share pages too)
- Echo Profile: name, @name, picture, bio and Setup from this PC in the app; Customise opens your page's settings on the website, already signed in
- Echo Cloud: a cancelled plan shows its end day, Echo reminds you a week before, and Settings > Cloud gets Download all for clips only in the cloud
- Share links: a smaller copy that isn't getting smaller is given up early, so the link is ready sooner
- Clip names can have quotes in them
- Fixed: logins for your own clouds are encrypted again (since 2.0 a second Echo window could open and the logins stayed unencrypted)
- Fixed: the self-test works in "Discord + games" mode without a game open
- Echo in Hungarian, and every language complete; Dutch reads less formal
- Hover previews start at normal speed

## 2.0.34 - 2 Dec
- Auto-clips (Settings > Auto-clips, off until you switch it on): Counter-Strike 2, Dota 2, Rocket League, Minecraft (Java) and Steam achievements save a clip by themselves on kills, goals and other big moments, or only mark them. Echo uses the games' own interfaces; it never reads a game's memory or screen
- Settings > Echo Profile: badges, a ring and a second colour, and your numbers
- Editor: Ctrl+V pastes a copied picture as a sticker, and copied files go onto the timeline like dropped ones
- Editor: stickers stay sharp at full size and move smoothly while you drag them
- Editor: a piece whose picture you removed shows as an empty frame, and the frames and handles on the video use your accent colour instead of yellow
- Share links and Echo Cloud uploads are faster: the copy already goes up while Echo is still making it (all but very short clips)
- Echo Premium: "1440p in Echo Cloud" in Settings > Cloud keeps 1440p in uploads and share links, instead of 1080p
- Clip cards: a long name runs up to the first button
- Fixed: Echo could fill the memory while its sound recording was stuck
- Library with 2 clips per row: a piece of a third card no longer sticks out at the edge
- Clip cards: the word Copy is as big as its icon
- The Copy button's hover fills its half cleanly, its tooltips are gone, and the size menu no longer shifts when you pick another default.

## 2.0.33 - 1 Dec
- The Bookmark key also works for Record: the moments you mark show as yellow markers on the recording

## 2.0.32 - 1 Dec
- Fixed: the list on the left in Home and Library couldn't be clicked in 2.0.31

## 2.0.31 - 1 Dec
- Echo can update itself: a few hours after a new version is out, while it sits in the tray and no game, voice call or recording is running. It comes back in the tray. Switch: Settings > App Settings > "Update by itself"
- Voice chat: the Discord track is now Voice chat - TeamSpeak, Mumble, Steam voice chat, Teams, WhatsApp and more land on it too, and the editor shows which app each track came from (clips saved from now on)
- Settings > Games: one choice for what Echo records - desktop + games, games + voice calls, or games only
- Windows: "Record" moved from Settings > Quality to Settings > Games and is now "While a game is open": the whole monitor, or only the game window. With Games only and Only the game window the desktop is no longer recorded: Echo pauses while the game is minimised
- A lost-frames count next to Record while recording
- PCs with built-in graphics: a lighter backup when the normal recording path fails, and a suggestion in Settings > Quality. PCs without a video encoder record at 720p / 30 FPS at most
- Own fonts and one set of text sizes and corners in the whole app, so Windows and Linux look the same; Settings is sorted into clearer groups
- Library: an edit stands next to its original
- Settings sliders follow the mouse; Home shows its player bar at once; the AV1 copy for Discord shows real progress
- Cloud menu: "Upload to the cloud" is now "Save in the cloud", and "Stop sharing" only shows when there is a link
- Pages open at once: the profile, its pictures and the cloud space are kept instead of loaded again each time. Less memory when Echo sits in the tray with the editor open
- Fixed: while Echo waited for a game or the privacy key was on, changing a setting could start recording anyway
- Fixed: on Linux (Wayland) Echo never noticed that the PC was unused, so "Shrink old clips" and "Pause when idle" did nothing there
- Fixed: the screen size was sometimes wrong at start on Linux, editor exports lost their length on the card, and missing dots in some icons
- Fixed: the language list came back after an update although a language was already chosen, and rainbow accent colours and hidden tips were forgotten
- Fixed: on Windows the Home video lay over the language list and other boxes
- Fixed: Echo's own sounds were cut off at the start or end, and saving a recording played no sound
- Fixed: the last two steps of the tour pointed at the wrong place
- Fixed: texts that stayed English or had the wrong word form, and small layout slips in German, Russian and other long languages

## 2.0.30 - 30 Nov
- The text in the upload and progress boxes no longer jumps up and down while the wheel turns

## 2.0.29 - 30 Nov
- Storage: "Saved twice" only picks real double saves now. Clips copied in together, and edits, were wrongly listed and ticked for deleting
- Settings > Appearance > Language: Change opens the same language list as the setup, with search
- Closing the player you opened from Storage brings you back to Storage
- Settings sidebar: the line on the row under the mouse matches the open one, and the line above "Join the Discord" goes edge to edge

## 2.0.28 - 30 Nov
- Echo now speaks 18 more languages: Portuguese (Brazil), German, Spanish, French, Turkish, Japanese, Danish, Faroese, Polish, Italian, Dutch, Swedish, Norwegian, Russian, Ukrainian, Lithuanian, Latvian and Vietnamese. It follows your PC's language; change it in Settings > Appearance. When you update, Echo asks once
- New first-start setup: one short step at a time - language, save key, microphone, quality, old clips, then the optional ones
- New look: clip cards with Delete, Folder and Cloud sliding out on hover, see-through New / Edited / Shared marks with how often a shared clip was watched; the Settings list sits in the sidebar; new switches and sliders
- The share link lives in the Cloud menu: "Create share link", then "Copy share link". Picking how long it lasts no longer uploads anything until you make the link
- Upload bars move smoothly instead of in jumps
- The Record button can have its own quality (Settings > Quality > Recording), with CBR / VBR / CQP
- Recordings no longer end with a broken bit of sound, and no longer lose all their sound when the first moment was silent
- Privacy key (pauses and empties the buffer), "Start fresh after each clip", and editor volume up to 500%
- "Also record during Discord calls" for when Echo only records while a game runs
- Share links of big clips play in Discord again
- Library: choose how many clips per row, and clips play when you rest the mouse on them
- Home is quicker: the player waits a moment before it starts
- The trim ends in the player are white, and the "By Kimbo" watermark is gone (it becomes echoclip.link)
- Settings > Games lists only real games, with their icons
- Fixed: the editor preview was black after closing Echo to the tray mid-edit, and a clip renamed right after sharing came back as a Cloud only copy

## 2.0.27 - 26 Nov
- Making a clip smaller now shows its new size on the card right away (also after Shrink old clips)
- Share links of big clips play in Discord: Echo makes the smaller copy first when the clip itself is too big for Discord's preview
- Echo Cloud: a clip that just reached the cloud plays straight away instead of downloading first

## 2.0.26 - 26 Nov
- Linux: Echo gives back the memory it isn't using while it sits in the tray, like on Windows (on a test PC about 40% less while it records in the background)

## 2.0.25 - 25 Nov
- Linux: Echo started with your PC stays in the tray - no more empty Echo button in the taskbar
- New version numbers: test builds (beta / dev) are named after the next normal release, like 2.0.26-dev.1

## 2.0.24 - 24 Nov
Everything from the test builds 2.0.15 - 2.0.23, plus:
- Clips recorded at more than 60 fps no longer freeze for about 2 seconds at some points
- Windows: recording no longer gets stuck on one picture after the lock screen
- Discord (or any app) playing on a headset or other output device is now in your clip's main sound
- Echo keeps recording when your graphics card's video encoder won't start: it falls back to the processor and asks you to update your graphics driver
- Saving two clips quickly shows a "Saving clip..." card for each one
- If a save ever fails, Echo tries again the simple way, so the clip still comes out
- Editor: choose the export frame rate, export only the sound (MP3 / WAV), delete a piece's picture but keep its sound, and a warning before exporting without sound
- Editor: the captions file has a Show in folder button
- Screenshots: zooming in is smooth, and hovering a picture no longer flickers
- Library: pictures load in the order you scroll, so a big library no longer freezes or goes black
- Lasso and Aimdot are no longer mistaken for games
- Quality settings: the suggested bitrate now follows your frame rate
- Echo's settings folder is now called EchoClip (it moves by itself once; the old name keeps working)
- Linux: scrolling works again after minimizing, Minecraft from a Flatpak launcher is on the Game track, the app menu entry has the right name
- Anonymous performance numbers now show where Echo's CPU goes (window, capture, sound, player), and minutes that wrongly showed 0 % are fixed

## 2.0.11 - 17 Nov
- New: Settings > App Settings > About > Update channel (Stable / Beta / Dev), for testers

## 2.0.10 - 13 Nov
- Echo gives graphics memory back while it sits in the tray: the video player now shuts down a minute after you close a clip, even when Echo is hidden (before, it stayed loaded the whole time you played)
- Echo hidden for 5 minutes with a clip still open closes the player, so that memory is freed too (not while you're editing a clip)
- Linux: Home's picture shows each clip sharp right away with its bar and filmstrip when you move between clips (it was a black box until you pressed play)
- Home: clips that are only in Echo Cloud get the same player in Home's picture and keep playing when you press play (they closed again at once)

## 2.0.9 - 13 Nov
- Settings > Appearance: theme cards fill whole rows at any window size, and four new themes: Coral, Plum, Mono (all greys) and Sand
- Night and dark scenes keep much more detail: while most of the picture is dark, Echo gives it more of the bitrate (AMD on Windows first). Copy for Discord and Echo Cloud copies of dark clips look better too
- Old error messages no longer pop up again next to a new job
- Renaming or moving a clip while its share link is being made now waits until the upload is done instead of failing
- Anonymous performance numbers are also sent after 10 minutes and when Echo quits, so short sessions count
- The Show / hide Echo key hides Echo again when it's on screen (since 2.0.7 it only showed it, e.g. over a game)
- All of Echo's keys (save clip, screenshot, bookmark, Show / hide, ...) work again while Echo's own window is in front

## 2.0.8 - 12 Nov
- Clips from your other PCs stream from Echo Cloud instead of downloading by themselves ("Get clips from my other PCs" is now off; turn it on in Settings if you want copies on every PC), and the cloud loading bar moves smoothly
- New Echo logo in the watermark, the installer and the Echo Cloud sign-in page. New installs use the "echoclip.link" watermark
- Linux: changing a clip length in the top bar no longer swaps or changes the other hotkey, and updates and restarts no longer leave old Echo copies running in the background
- Echo Cloud: renaming a clip right after sharing it no longer breaks the link's preview in Discord

## 2.0.7 - 12 Nov
- Echo opens maximized every time: first start, from Start or search, a second launch and the tray. Un-maximize it if you like; next time it opens maximized again
- Echo Cloud: a game you have cloud clips from shows in Folders with its icon on every PC you sign in on, even where the game isn't installed
- Clips that are only in Echo Cloud show their real picture instead of a black card, and Home shows it sharp
- Home: the player always stays below the top bar, and the side panel lines up with it at the top and bottom
- Anonymous performance reports now include Echo's graphics memory (Windows)

## 2.0.6 - 11 Nov
- New Echo logo
- Home has the player built in: the clip waits loaded and sharp in the page, ready the moment you open Home, with the player's keys (S cuts, then Save) and a smaller, calmer play button. In fullscreen on Home, ← / → at the very start or end of a clip go to the previous / next clip
- Menus over a playing video no longer make it blink or turn soft
- Much less graphics memory: the player used about 700 MB and kept about 365 MB after closing - now about 310 and 170. Echo also gives memory back when the player closes and while it sits behind a game
- Library: a sharp hover preview that only plays while Echo is in front, tags sit on the picture (cards keep their height), and clip names use the full width
- Home: Next and Prev no longer stop or skip at clips that share a file name, a trimmed clip doesn't come back as new, and new clips start at the newest
- Copy for Discord never pastes a different clip with the same name, and small AV1 clips now fit the size too
- Echo Cloud: a share link's smaller copy that finishes days later no longer removes the clip, and the daily clean-up no longer crashes on older uploads
- Editor: the toolbar fits smaller windows, and the play button shows in the Light theme
- Fullscreen: the bar's text has the right size on 1440p screens
- The recorder never takes another copy of Echo for a game
- Smaller fixes: one smooth background under the filmstrip and the play bar, scrolling does nothing while Echo is minimised or behind a game, a softer shadow under the player, the first-run tour points at the first clip, and the tick in notifications sits in the middle of its circle

## 2.0.5 - 11 Nov
- New Home: your clips one at a time, newest first, with a side panel for keys and clip details, and shelves per game. A clip you watched in the Library no longer shows as new
- New player: a cleaner control bar, a compact side panel with every action, a light look in the Light theme, and the same look in fullscreen (its empty filmstrip is fixed too)
- Edit goes straight to the editor, and scrolling the editor's timeline sideways is smooth now
- Echo looks the same size on 1080p and 1440p screens (Settings > Appearance > Size to change it), and Settings uses the width of the window
- Echo Cloud: sharing is much faster - long clips (2 min+) get their link first and shrink afterwards, copies are made on the GPU (AV1 too), and a shrink that was cut off by a restart carries on
- Copy for Discord lands close to its size limit (it was coming out at about a quarter of it)
- Less memory while Echo sits in the tray: it trims itself again whenever it grows
- The self-test and mic test no longer hang, and the FPS test shows its result at once
- Fixes: the in-game popup can't show a black box any more, text stays readable on light accent colours, the welcome dialog no longer covers the title bar, Record and Save clip are the same size, the Save clip glow stays in the top bar, settings files saved with a byte-order mark are read correctly, Combine adds no second watermark, and Tidy keeps the longest clip

## 2.0.4 - 11 Nov
- Echo uses much less CPU while its window is open: nothing redraws when nothing changes (the RGB theme was redrawing the whole window non-stop - it keeps its speed but now pauses when Echo isn't in front)
- Linux: the AppImage starts on even more systems (its keyboard libraries now find each other inside the AppImage)

## 2.0.3 - 10 Nov
- Trimming is smooth: dragging the trim ends or the play head no longer makes Echo (or the mouse) lag, and it lands on the exact frame when you let go
- Opening a clip again shows its preview strip at once (Linux kept making it again on every open)
- Linux: the AppImage starts on more systems (it brings its own keyboard library for X11 now)
- Linux: the anonymous performance numbers now count only Echo's own memory, the same way as on Windows

## 2.0.2 - 10 Nov
- New hotkey: Show / hide Echo - brings Echo up over your game, or back to the tray (Settings > Hotkeys, off by default)
- Clearer notifications: icons and colours, Undo after deleting or moving clips, speed and time left on downloads and uploads, and buttons like Show in folder, Open and Play
- AV1 clips: uploads say what's happening ("Converting AV1 to H.264… 42 %"), share links work for AV1 clips already in the cloud, and Free up space works when the cloud has an H.264 copy
- Your own clouds (Google Drive, NAS, …) always get the original file, AV1 too. Echo Cloud always keeps the smaller copy
- Stop sharing works for links in your own cloud too, Google Drive included. A link Echo can't stop tells you where to stop it
- Download bars move smoothly, and Echo's cloud streaming helper closes together with Echo
- Library: missing clip pictures are made again, the list no longer jumps or flickers when it refreshes, and another folder opens at the top. Renaming, moving or deleting a clip takes its pictures along
- Sidebar: a soft edge shows where the list scrolls under the top
- Player: Replace on a clip that's in the cloud updates the cloud copy too. Home's "Get started" edit step works on clips that are only in the cloud
- The anonymous performance numbers now tell apart time in the tray, idle and in use (switch: "Send anonymous performance numbers")
- Linux: Echo's icon really shows in Alt+Tab now (KDE)
- Linux: game folders show the game's real icon (Steam, Lutris, Heroic), "Match system" follows your dark / light mode (also in the Flatpak), and sharper Echo Cloud copies
- Linux: drag and drop videos from your file manager onto Echo

## 2.0.1 - 10 Nov
- Echo 2.0 comes to the Flatpak too
- Linux: Echo's icon shows in Alt+Tab (KDE)
- Echo counts how many times it's installed: a new install sends a one-time anonymous signal with its first update check - nothing that identifies you is kept

## 2.0.0 - 10 Nov - Echo 2.0: rebuilt as a native app
- Echo is now a native app on Windows and Linux, with a new, smoother video player (mpv, GPU playback)
- About 150 MB of memory in the background and half the CPU while recording (0.6 % of the PC instead of 1.2 %)
- The window stays responsive while deleting, moving, copying and uploading; the library uses less memory with lots of clips
- Clips play when you hover them (now on Linux too), with sharper clip pictures
- Cut parts out in the player (Shift+drag, X); Save copy and Edit keep the cuts. Mouse Back / Forward buttons work
- New Home with your week at a glance and a compact status card (hover it for your storage)
- Drag and drop videos onto the window to import them; faster imports
- Echo's own right-click menu on clips; Make smaller / Convert to AV1 run as a queue with Cancel
- Sub-folders by dragging folders onto each other; Screenshots page with Copy, select and search
- The header is the window's title bar; click a hotkey there to change it, pick the clip length from a dropdown
- Editor: captions list with editable times, transitions, play backwards, Discord export copied for pasting
- Echo Cloud: smaller uploads (60-80 % smaller, up to 1080p; "Original quality in Echo Cloud" to keep the original), no duplicate uploads, share-only uploads go away with their link, cloud-only clips download when needed
- Smarter Tidy up ("Saved twice" keeps the newest clip, new "Edit and original" / "In the cloud too") and "Free up space" chips in Manage space
- Crimson theme, RGB mode, mic test in the welcome setup, plans for paid Echo Cloud users
- Optional anonymous performance numbers (Settings > App Settings > About; no ID, kept 180 days)
- Signed installer; the portable download is a zip; updates retry every 15 min when offline and show in the tray
- Linux runs the same native app (AppImage, tar.gz, Flatpak); the tar.gz needs your distro's mpv library
- Known: on Linux Wayland dragging files onto the window doesn't import yet, and Linux game folders show a letter instead of the game's icon

## 1.0.70 - 7 Nov
- AV1 clips play in the Linux AppImage
- Windows: Echo no longer shows as the game ECHO in Discord (the program is now called EchoClip.exe)
- Uses less memory while Echo waits in the tray
- Security fixes

## 1.0.68 - 7 Nov - Light themes
- Light themes: Light, Paper and Match system (follows your desktop; the default for new Linux installs)
- AV1 clips play again in the Linux AppImage instead of going black
- (1.0.69 = internal build: AppImage update information)

## 1.0.67 - 7 Nov - New Home page
- New Home page with your latest clip
- Settings refresh with seasonal themes and background effects
- One Echo account for profile and cloud
- Drag videos straight into a folder; faster imports with progress and cancel
- AV1 conversion on Linux, progress for AV1 batches
- Linux app icon, fewer false games, replay from the end with one press

## 1.0.66 - 7 Nov
- Choose when Echo shows in your Discord status
- (1.0.63 - 1.0.65 = internal builds: README)

## 1.0.62 - 7 Nov - Discord status
- Discord status (Playing Echo / Clipping your game)
- Cleaner captions
- Linux: Space works in the editor
- Google Drive and pCloud sign-in fixes

## 1.0.61 - 6 Nov
- Nicer page after signing in to Google Drive or pCloud
- New clips go to your own cloud after reconnecting it
- Cloud usage in the sidebar updates right after freeing up Echo Cloud space

## 1.0.60 - 6 Nov - Manage your Echo Cloud space
- Security fixes
- Linux: captions work in the AppImage
- Google Drive now connects as Echo
- Cloud clips keep their date after Free up space and play right away
- Your chosen thumbnail now shows in share link and Discord previews
- Manage your Echo Cloud space (Settings > Cloud > Manage space)
- Popup when Echo Cloud is almost full
- Clips you delete from the cloud stay on this PC and aren't uploaded again; Tidy up's delete confirmation shows again

## 1.0.56 - 1.0.59 - 5-6 Nov
- Internal and Flatpak builds (Flatpak start fix and others)

## 1.0.54 - 5 Nov - Linux Flatpak, fullscreen and update fixes
- Linux Flatpak, fullscreen and update fixes, safer share links, less Echo Cloud space used
- (1.0.55 = internal build: Flatpak build fix)

## 1.0.51 - 1.0.53 - 5 Nov - Linux fixes, smoother clips
- Library and Settings are back at the top of the sidebar - clicking Library always takes you back to All clips
- Echo tidies the cloud by itself: empty folders in your own cloud go once a week, unused share copies in Echo Cloud are cleaned up daily
- "Copy the link after uploading" is now off by default (switch it on in Settings › Sharing) - uploads no longer make Echo Cloud share copies unless you ask
- "Upload to the cloud" puts the clip in the cloud you chose (e.g. Google Drive) even when it also copies a share link - it used to land in Echo Cloud instead
- Deleting, moving or renaming a shared clip keeps its share link - Echo still shows it as shared, and Stop sharing works
- Echo tells you when it can't unlock your cloud logins (Settings › Cloud) and lets you start over in one click
- Moving clips no longer leaves empty folders in Google Drive
- Linux: fullscreen in the player (F) no longer crashes Echo
- The "Saving clip…" card only shows in the folder the clip goes to
- Linux: the quality page shows the real bitrate (Linux records a constant bitrate, there's no "average")
- "Stop sharing" also for clips that are shared but not backed up in the cloud
- Linux: Settings › Hotkeys lost its yellow KDE note (the KDE row below says the same)
- Linux: the log no longer fills up with a line from the recorder every second
- Linux: recording works straight after an automatic update (before, Echo had to be closed and opened again)
- Linux: the Flatpak and the normal Echo no longer overwrite each other's cloud password
- Linux: sharper, smoother pictures while dragging the player's seek bar
- Linux and weaker PCs: hovering a clip shows a quick time-lapse of it (sharp pictures, no sound, lighter on the PC)
- Linux (KDE): Echo shows the keys KDE really uses and says where to change them
- Zoom into screenshots and videos with the mouse wheel (drag to look around)
- Holding Ctrl shows the extra clip buttons instantly
- The key hints under the player no longer flicker as the mouse comes near
- Linux: clips no longer flash a squashed picture when they start in the player
- Linux: dragging through the editor's timeline shows sharp pictures (every 0.1 s) instead of black flashes
- Player: the black box no longer jumps in size when a clip starts
- Linux: pages can no longer be dragged blue like selected text; text fields select in your theme colour
- Linux: the screenshot key is now Alt+F12 (Shift+F10 opens menus in Linux apps)
- Linux: recording, thumbnails and seek-bar previews work in the AppImage (it no longer breaks the system's ffmpeg / gpu-screen-recorder)
- Linux: clips no longer freeze in the player, and it recovers by itself if a clip gets stuck
- Smoother clips: no more tiny hitch every 2 seconds
- Linux: better picture quality (records at the full bitrate you picked)
- Linux: Echo no longer takes your headset mic away from Discord
- Linux: separate audio tracks for game, Discord, browser and music
- Linux: cloud clips stream and download much faster
- Linux: notifications no longer flicker; library cards no longer turn grey
- Player closes with Esc / a click beside it every time, Space no longer gets stuck
- Clips no longer start playing in the background after closing the player
- Ctrl+A selects only the clips you're looking at (was every clip in the library); deleting says if some selected clips are in other folders
- Clearer cloud badge
- Seek-bar previews line up with the video again for edited / imported clips (they could be seconds off)
- Linux: screenshots work (the screenshot key used to fail)
- Linux: dragging the seek bar no longer hides the player's buttons
- Lighter seek-bar dragging on slower PCs: Echo notices when jumping around a clip is slow and shows quick preview pictures while you drag instead
- Screenshots can be selected and deleted together (Ctrl+click, Ctrl+A)
- Clip cards no longer jump when you hover them
- Save keys: Echo renews its keyboard hook by itself if Windows ever drops it, and says so when a game runs as administrator (Windows hides those keys from normal programs)

## 1.0.50 - Ctrl+scroll, saving clip card, captions as .txt, clearer cloud folders
- Cloud date folders are easier to read: 2026 / 11 - November / 04 - Wednesday (older clips stay where they are)
- Scrolling works while holding Ctrl in the library
- A new clip shows as "Saving clip…" at the top right away and becomes clickable once it's ready
- Save keys also work while Echo's own window is in front
- Editor: save the captions as a .txt file
- Copy → Custom size: clicking it lets you type the size first (Enter copies); no more two shrinks fighting each other
- Uploads: the bar follows the file being sent (a retried Google Drive upload showed double the size and sat at 100%), says when it's waiting for the cloud to finish, and the log shows Google Drive's errors as they happen

## 1.0.49 - More reliable update checks
- Every new version now reaches everyone's update check right away (no change in the app itself)

## 1.0.48 - No restarts from game launchers, Linux update command
- "Game window only" recording no longer restarts (and loses the replay) for small launcher / loading windows while a game starts, e.g. FiveM
- Linux (plain tar.gz build): the update card copies a one-line terminal command that updates and restarts Echo

## 1.0.47 - Build fix
- The Linux build no longer hangs when an Ubuntu download mirror is slow (no change in the app itself)

## 1.0.46 - Simpler sidebar, echoclip.link watermark
- Simpler sidebar: no separate "Library" row - All clips, filters and folders open your clips; Settings sits at the bottom
- New watermark style "Echo · echoclip.link" (Settings → Clips & Storage → Watermark)
- Fewer "file is being used by another process" errors: Echo stops its hover preview before renaming, moving or deleting, and retries saving favourites / titles when another program briefly holds the file; errors are now written to Echo's log
- Fixed: Ctrl+C on the clip under the mouse sometimes did nothing; the Ctrl key hint no longer covers the selection bar
- The update card stays compact after skipping many versions ("Restart Echo" never goes off screen)
- The Windows installer shows a short privacy and licence note (with links to the privacy policy and the new code signing policy)

## 1.0.45 - Game icons, new themes, On this day
- The in-game "Clip saved" popup shows the game's icon and the clip's length
- 4 new colour themes: Frost, Lime, Gold and Midnight
- "On this day": a clip from the same date a year ago shows above your library (✕ hides it for today or for good; also a switch in Settings → App)
- A small note when your library reaches 10, 50, 100… clips

## 1.0.44 - View counts, one-step delete, faster Discord export
- Share links count views: the share page shows how often the clip was watched, and Echo shows it on the clip ("Shared · 12 views")
- Deleting a clip that's also in the cloud asks once: only from this PC, or everywhere (no second popup right after)
- The player's Share button lets you pick how long the link lasts before it's made
- Editor: "Discord" export renders once at a size that fits, instead of exporting and then shrinking it again
- Hold Ctrl in the library to see every clip's buttons, plus keys for the clip under the mouse (Enter, E, F, F2, Ctrl+C, L, O, Del)
- New users: the setup can bring in clips from Medal and other apps (or remind you later), and a short "Show me around" tour (Settings → App)
- Stretched resolutions (e.g. 1440x1080 in Fortnite / CS2) record properly, stretched like on your screen
- No mouse pointer in VR clips, or in games that keep a hidden pointer in the middle of the screen
- Settings that do nothing in your setup are greyed out (e.g. the mix switches while the mix has everything on the PC)
- Clips filed as GTA V can be moved to FiveM in one click (Settings → Games); imported "GTA V Legacy" clips go to FiveM if you play FiveM
- Fixed: Enter didn't save a new folder name; moving a clip into a folder could fail with "being used by another process"
- Fixed: Esc on "Edit the project?" opened the editor instead of cancelling
- Fixed: after Trim → Replace the player still showed the old video
- Fixed: sub-folders showed up as games in Settings → Games
- Faster seek-bar previews; the editor's shortcut list is up to date

## Server (no app update needed) - 4 Nov evening
- Fixed: Echo could keep offering an older version (1.0.37) when a newer one was out; the server now reads new versions straight from the download page when GitHub's API is busy, and the changelog shows the newest version too

## 1.0.43 - Clearer profile page
- Settings → Profile: clearer which clips are public - "On your page" (with Remove) and "Your share links" (only you see them, "+ Add to page")

## 1.0.42 - (Echo) in clip file names
- New clips are saved as e.g. "FiveM 2026-11-04 15-50-51 (Echo).mp4", so people see where a clip came from when it's pasted into Discord; the library and share pages show the name without it

## 1.0.41 - Faster seek bar previews
- The frame strip in the player's seek bar shows up much sooner: it's made in the background right after a clip is saved (and when you hover a clip), cloud clips reuse the strip from when they were on this PC, and otherwise start building after a few seconds instead of 20
- Clips that are already AV1 no longer offer "Convert to AV1" or "Make smaller" (it would only make them look worse)
- Fixed: on clips that were shared and in the cloud, the "Shared" and cloud badges sat on top of each other ("Sha☁"); they now sit side by side

## 1.0.40 - Mouse pointer in clips
- The mouse pointer shows in clips (menus, phones, inventories, the desktop); games that hide it while you play stay clean. Switch it off in Settings → Quality → Capture → Mouse pointer

## 1.0.39 - Faster share links, cancel uploads
- Faster share links when Echo Cloud and another cloud (e.g. Google Drive) are both connected: the link no longer waits for the whole clip to upload to the other cloud first (it sat at 0% for most of a minute); "Making link" shows real upload progress
- Uploads say where they're going ("Uploading X to Google Drive") and have a Cancel button; while the cloud is still getting ready (Google Drive can take a while to find the folder) the box says so instead of sitting at 0%. A cancelled clip isn't uploaded again by itself until Echo restarts

## 1.0.38 - Update button fix
- Fixed: clicking "Restart Echo" on the update card could say "Echo is already up to date" - Echo now installs the update it just found instead of asking the server again
- Copies of Echo made by hand (not installed from echoclip.link) now say they never update themselves, with a "Get Echo" button, instead of "You have the newest version"
- The log notes each Echo run's update check (version, installed or not) to help with update problems

## 1.0.37 - Highlight with a drag
- Editor: drag on empty timeline space to highlight a part in yellow (X cuts it); I, Esc, its ✕ button or a click outside it takes the highlight away. Box-select is now Ctrl+drag

## 1.0.34 - 1.0.36 - Profiles and a Music track
- Profiles (optional, Settings → Profile): your own page at echoclip.link/u/yourname with a name, picture, bio, colour and up to 6 pinned clips; your share links show who clipped them; follow friends to keep their pages one click away (no feeds)
- Music apps (Spotify, Apple Music, TIDAL, Deezer, VLC…) get their own audio track, like the game, Discord and browsers - cut the music out of a clip or keep only it (editor: U)
- Cleaner player toolbar: Copy, Share, Trim and Edit keep their names, the other buttons are grouped icons (hover for the name); keyboard hints show while the mouse is on the video
- Lighter in the tray: while Echo is hidden the window really sleeps, and the upload check slows down when nothing is uploading
- Quieter "Join the Discord" button in Settings
- Fixed: since 1.0.31 some small texts in Settings were invisible - the FPS test's progress and result, the buffer size note, a few hints and notes on clip cards

## 1.0.32 - 1.0.33 - Tray update checks
- Coming back from the tray now really checks for updates (at most every 5 minutes)
- Fixed: the frame strip in the player's seek bar went black near the end of some (mostly short) clips

## 1.0.31 - Stacking notifications and GIF stickers
- Custom theme: pick your own highlight colour (the yellow in progress bars, trim handles, favourites and the editor)
- Editor: GIF stickers move in exports too (they were stuck on one frame); drop pictures or GIFs onto the editor to add them as stickers
- A "Join the Discord" button at the bottom of the settings menu
- Messages and progress bars at the bottom (uploading, downloading, shrinking, exporting) now stack above each other instead of covering one another
- Fixed: the "Downloading from the cloud" progress jumped back and forth to 0%, and the same clip could download twice at once
- Cloud clips play smoother: the seek bar previews no longer load the whole clip in the background or compete with the player
- echoclip.link counts visits and downloads anonymously (no cookies, no IP addresses stored) - explained on the Privacy page

## 1.0.26 - 1.0.30 - Seek bar previews and log links
- The update card (bottom left) shows what's new - before you update ("+ 2 more updates included") and after ("View earlier updates you missed")
- Settings → App: Join the Echo Discord, Changelog
- Hover over (or drag) the player's seek bar to see a preview of that moment, like YouTube - for clips on this PC and in the cloud
- Cloud clips get frame previews in the seek bar too
- "Send log" uploads the log and copies a private link to paste into Discord (email addresses removed, deleted after 14 days); without internet the file is copied like before
- Echo looks for updates when you open or click its window (at most every 15 minutes) and every 2 hours, so you don't have to press "Check for updates"
- Echo Cloud over your plan (e.g. after a paid plan ends): a red note in Settings → Cloud and a daily reminder show the date the oldest clips above the plan will be removed
- Fixed: the recorder kept restarting (and losing the replay buffer) on busy PCs while a heavy game ran - short slowdowns are now caught up instead

## 1.0.25 - Surround headsets and VR games
- **Fixed: Echo couldn't record at all with surround / virtual 7.1 headsets** (e.g. Logitech G733); surround sound is now mixed down to stereo, voices from the centre speaker included
- VR games (Quest Link / Air Link, SteamVR, Virtual Desktop): Echo records the game's own window instead of the desktop, automatically (not tested on a headset yet)

## 1.0.24 - Sound in installed Echo
- **Fixed: installed Echo (Echo-Setup.exe) recorded clips without any sound** - the installer now includes ffmpeg 9.0.2 instead of 8.0
- More details in the log when the self-test finds silent tracks

## 1.0.23 - Recorder that repairs itself
- Fixed: with mic noise reduction on, the mix and mic tracks could stop recording (the noise filter put out invalid values); this also made clips and the self-test fail to save
- Clips (and the self-test) no longer fail to save when an audio track had no sound data - that track is saved as silence
- A broken sound source can no longer stop the whole recording (invalid audio values are muted)
- The recorder restarts itself when it breaks while still running: screen capture failed mid-game (clips would have no picture), a headset or mic disappeared (no sound), or ffmpeg got stuck / one of its encoders stopped
- Sound follows your devices: when a headset comes back (or you change the default speakers / mic in Windows), Echo switches to it within about 10 seconds
- "Save log" shows the real Echo version; the log keeps one file per Echo start

## 1.0.22 - Simpler sharing
- Removed the old "own Cloudflare R2 bucket" sharing (Settings → Sharing). Share links now always go through your cloud, with Echo Cloud first so they play in Discord (the free plan included). Links made with the old option keep working.
- The player's Share button makes the same kind of link as "Copy share link"

## Same share link every time, safer stored logins
- "Copy share link" hands out the same link again instead of making a new one (changing the lifetime keeps the link)
- Signing out of a cloud removes its clips from the library right away
- Sign-in tokens and storage keys are stored encrypted: Windows data protection (DPAPI) on Windows, the desktop keyring (KDE Wallet / GNOME Keyring) on Linux; the cloud login file (rclone config) is encrypted too
- The window never receives the Echo Cloud sign-in token
- Names from files and clouds can no longer inject HTML into the window
- "Send feedback" in Settings → About (optional log attached)
- "What's new" card after an automatic update
- The cloud streaming server stops after 10 minutes without use (less memory on small PCs)
- Game icons load as files instead of being embedded in every library refresh
- Lighter drawing on weak PCs (no blur effects, calmer hover previews)
- Clip names use the full card width until the hover buttons appear
- Tray icon brings the window back exactly as it was (no maximize flash); closing with X minimizes to the tray
- Installer shows the Echo icon and artwork
- Release builds move to the public repository (traceable builds)

## Safer Echo Cloud uploads
- Echo Cloud is read-only inside the combined cloud; uploads, deletes and moves go through the server (no writing past your plan)
- Faster cloud delete (other clouds are cleaned up in the background)
- No thumbnail flashing on rename or upload
- Share copies are deleted when you stop sharing or a link expires

## Smart bitrate, AV1 and the Quality page
- Smart bitrate: same average size, more bits for fast action (peak-limited VBR on the GPU encoder)
- Convert clips to AV1 (about half the size) on GPUs that encode and decode it; everything that leaves the PC stays H.264
- New Quality page with presets and size estimates
- Library filter (game, where, type, tags)
- "Tidy up": clips saved twice, very short clips, biggest clips
- Faster share links (no re-encoding; the share page shows the watermark)
- Simpler cloud menu
- No hidden `tar`: downloaded tools are unpacked inside Echo
- Echo Cloud account deletion and "Stop sharing"

## Version number and smoother updates
- Version shown in Settings → About, "Check for updates" button
- Snappier library: reloads only when files changed, long libraries build in steps
- Installer closes Echo's helper programs before updating
- Share page works on phones (tap controls, fullscreen on iPhone and Android)

## Share links without uploading first
- "Copy share link" works for clips that are only on this PC
- Link lifetime menu (never / 1 / 7 / 30 days)
- Choose which cloud new clips upload to
- Nicer share page with Echo's own video player
- Fewer antivirus false alarms: no `rundll32`, no hidden `curl` (Echo makes its own HTTPS requests)

## Discord embeds
- Share links show title, size and a preview image in Discord and other chat apps
- Installer fix for "Error opening file for writing"
- Editor fixes, uploads pause when Echo Cloud is full

## Open source
- Echo is now GPL-3.0-or-later; the code is public
- Themes (presets and your own colours)
- Website updates

## Automatic updates and the website
- Echo updates itself (signed updates, you choose when to restart)
- echoclip.link website with downloads, pricing, terms and privacy
- Security fixes

## Echo Cloud plans
- Paid Echo Cloud plans (250 GB, 500 GB, 1 TB)
- echoclip.link domain for share links and sign-in emails
- Faster cloud settings page, security fixes (random addresses for the local streaming servers)

## Echo Cloud share links
- Fast "Copy share link" through Echo Cloud
- Better streaming fallback (downloads the clip when streaming stalls)
- Clearer error messages

## Installer and clock-jump fix
- Windows installer (Echo-Setup.exe) with ffmpeg, ffprobe and rclone included
- Clips no longer come out hours long after the PC slept or the clock jumped
- Echo Cloud groundwork

## Editor and library upgrades
- AppImage build for Linux
- Timeline drag and drop, Media button, editable projects
- Export, upload and download progress
- Better captions with positions, moving several items at once
- Your own folders (nested)
- Fix for dark colours in Discord copies

## Linux version
- Echo runs on Linux (gpu-screen-recorder, PipeWire audio, KDE global shortcuts)
- Several clouds at once, clips sorted into date folders in the cloud
- GitHub builds the Linux version too

## Antivirus-friendly Windows build
- No PowerShell or `reg.exe`: clipboard, Recycle Bin, autostart, file pickers and game icons use Windows APIs directly
- Publisher info in the exe
- Sound files can be imported and saved as MP3 / WAV
- Animated watermark with a style setting
- Smarter game sorting, leftover temp file cleanup, player and editor fixes

## Imports and welcome setup
- Welcome setup on first start
- "Send log" button
- Shrink old clips automatically (optional)
- Save clips with a controller button combo
- FPS test (how much Echo costs in your game)
- Import clips from Medal, SteelSeries Moments and other apps, sorted by game
- New app icon

## Cloud library
- Your own cloud for your clips (Filen, MEGA, pCloud, Google Drive, WebDAV, SFTP, S3 or a folder) through rclone
- Upload favourites or every clip, get clips from your other PCs, stream cloud-only clips
- Share links through Cloudflare R2

## Capture and audio upgrades
- Record a game window only, choose the monitor, HDR to SDR
- HEVC and AV1 recording, NVIDIA and Intel encoders
- Per-app audio tracks (game, Discord, browser) with their own volumes, mic noise filter, push-to-talk, mic mute hotkey
- Health check and self-test
- "Record" button for long recordings

## Editor
- Timeline editor: pieces, speed, gaps, texts, several video layers, separated audio
- Auto captions (whisper.cpp) with styles, animations and karaoke highlight
- Transitions, colour looks, freeze frames, reverse, stickers, fades
- Export presets (YouTube, TikTok / Shorts 9:16, Discord), even-out loudness
- GIF export, montages, frame grabs, MP3

## Library
- Clip library with thumbnails, hover previews, search (including spoken words), tags and notes
- Game folders with icons, favourites, screenshots, bookmarks
- Copy a clip into Discord, also shrunk to Discord's size limits
- Drag and drop import

## First version
- Replay buffer with near-zero cost: own zero-copy GPU pipeline (Desktop Duplication → hardware H.264 encoder)
- Hotkeys save the last N seconds, desktop audio and microphone on separate tracks
- Quick trim, tray icon, start with Windows