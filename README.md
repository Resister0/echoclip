# Echo

Echo is a free game clipping app for Windows and Linux. It keeps the last few minutes of your game ready, and when something good happens you press a key and get a clip. You can trim it, put a caption on it and send your friends a link that plays in Discord.

I made it because the clip app I used took a lot of memory and showed ads, and there was nothing like it on Linux.

**Download: https://echoclip.link**

![Echo's library with clips sorted by game](cloud/site/screenshots/library.png)

## What it's like to use

Press a key and the last 30 seconds are saved, or up to 30 minutes if you want that. You can have several keys with different lengths. There's also a normal Record button, and Echo can record whole games by itself.

Game, voice chat, browser, music and your mic each get their own sound track. If a friend was too loud in a clip, you turn them down afterwards instead of losing the clip.

If you'd rather not press anything, auto-clips can save kills in Counter-Strike 2, Dota 2 and Valorant (Valorant on Windows only), goals in Rocket League, and Steam achievements in other games. They're off until you turn them on. Echo doesn't read game memory. It uses what the game reports itself, and in Valorant it looks at the picture it's recording anyway.

Clips stay on your PC unless you share them. You can back them up to Echo Cloud (5 GB free, more costs money, and that's what pays for the servers) or to your own Google Drive, MEGA, pCloud, Filen, NAS or S3 server for free.

It's written in Rust with [Slint](https://slint.dev), so there's no browser running inside it. In the background it uses ~64 MB of memory while it records. Most gaming PCs spend about 1% CPU on it, and PCs with built-in graphics about 3-4%.

Moving from another app? Echo can import your old clips from Medal, Outplayed, SteelSeries Moments, the NVIDIA App, AMD, Xbox Game Bar and OBS replays.

## What it can't do

- There's no phone app and no Mac version.
- Linux is mostly tested on Fedora and Nobara with KDE. Other desktops should work, but you may be the first to find a problem.
- The Community page is optional and small. If you want a big audience for your clips, Medal has far more people.
- Copies and share links have a small Echo logo in the corner at first. Turning it off is free, in Settings > Sharing.
- Windows may warn you when you install it, because the signing certificate is still new. Click *More info*, then *Run anyway*.

## Installing

Get it from [echoclip.link](https://echoclip.link). It updates itself.

- **Windows 10 and 11:** `Echo-Setup.exe`, or the portable zip.
- **Linux:** the AppImage, a Flatpak or a tar.gz. The AppImage and the tar.gz need `gpu-screen-recorder` and `ffmpeg` from your distribution.

## What it sends

You don't need an account. Echo checks for updates, and with that it sends its version, your system type, a random install number and a few performance numbers about itself. When something serious fails, like a clip that can't be saved, it sends a short error message. None of it says who you are, and you can turn off the numbers and the error messages in Settings > App Settings. The [privacy page](https://echoclip.link/privacy) has the details.

## Building it

On Windows, run `setup.cmd` once. It installs Rust, the MSVC build tools, ffmpeg and libmpv. Then run `build.cmd`.

On Fedora or Nobara:

```
bash build.sh && ./Echo
```

For Ubuntu, the `linux` job in `ci/public-build.yml` has the list of packages. `build.sh` closes a running Echo before it puts the new one in place. A build you make yourself is version `0.1.0` and never updates itself.

The app is in `prototype-native/` and the recorder in `src-tauri/src/`. Both names are left over from earlier versions. `cloud/` is the server and the website. There's more in [prototype-native/README.md](prototype-native/README.md).

The files on the website are built from this repository by GitHub Actions. If you want to package Echo for your distro, go ahead. [packaging/README.md](packaging/README.md) has what you need, and you can open an issue if something should change on our side.

## Bugs and ideas

[Open an issue](https://github.com/Resister0/echoclip/issues), ask in the [Discord](https://discord.gg/JPVewEfUQs) or write to support@echoclip.link. For a bug, a log helps a lot: Settings > Help > Send log.

## Credits

People who wrote a part of Echo:

- [pepitopro123123](https://github.com/pepitopro123123): auto-clips for Rob Run, clips at an exact frame rate, the icons on the seek bar, the restart as administrator, "Echo clip it", and recording that starts again when the picture stops.
- [AMDphreak](https://github.com/AMDphreak): desktop apps that no longer count as games.
- [dhawal-ss](https://github.com/dhawal-ss): clips of stretched games that fill the picture on Windows.
- [FunkyFriz](https://github.com/FunkyFriz): the Game sound track for VR games.

## Licence

Echo is free software under the [GNU General Public License](LICENSE), version 3 or any later version. Copyright (C) 2026 Resister0.

It uses or downloads [FFmpeg](https://ffmpeg.org) (GPL), [rclone](https://rclone.org) (MIT), [gpu-screen-recorder](https://git.dec05eba.com/gpu-screen-recorder/about/) (GPL-3.0, Linux), [whisper.cpp](https://github.com/ggerganov/whisper.cpp) (MIT, captions and voice clips), [RNNoise](https://github.com/xiph/rnnoise) (BSD, noise removal), [Slint](https://slint.dev) (GPL-3.0), [mpv](https://mpv.io) (GPL) and [Skia](https://skia.org) (BSD, not in every version).
