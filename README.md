<div align="center">

# Chuckhole Grab

**A little monster that saves the video you're watching.**<br>
One click saves a video from your browser as an MP4, or only the sound as an MP3. A free Windows app, no extension needed.

<img src="media/hero.gif" width="880" alt="A video plays in a browser. A small monster asks if you want it, eats the MP3 button, chews while it loads, and gets the finished file by parachute">

[**Download for Windows**](https://github.com/shitiz4553/chuckhole-grab/releases/latest/download/Chuckhole-Grab-Setup.exe) · Windows 10 and 11 · under 1 MB · free and open source · [Website](https://chuckhole.appweblabs.com/chuckhole-grab)

</div>

## How it works

1. Watch a video for a few seconds. YouTube, Pinterest, Instagram, Facebook, or almost any other page with a video on it.
2. A small message in the corner asks if you want it. Click **MP4** or **MP3**.
3. The monster eats it, and drops it in your folder.

If you close the message, or don't answer for four seconds, it folds into a tiny monster. Click the monster, and it asks again. Its very small cross closes it for good, for that video. You can drag both wherever you like, and the next video asks in the corner nearest to there.

It asks once about each video, stays away from films that fill the screen, and doesn't bother you when you only pass over a preview.

There's nothing to add to your browser, no address to copy, and no website full of ads.

## Make it yours

Click the wheel on the message, or the monster beside the clock.

<img src="media/looks.gif" width="880" alt="The settings, with light and dark looks, seven colours and seven outfits">

- **Save to** any folder you like
- **Light, dark**, or like Windows
- Seven **colours** and seven **outfits**
- Where it asks: in the **corner**, in the **middle**, or **only the monster**, and how long it waits
- **Eats the video** while it loads, or just shows a bar
- An **airdrop**, **confetti** or nothing when it's done
- Right-click the message for **Never on this site**

If Windows is set to show no animations, it doesn't either.

## You won't notice it's running

| What it's doing | Processor |
|---|---|
| Nothing, on a page with a video | 0.02 % |
| Looking for videos on a page with 300 of them | 0.2 % |
| Chewing while a video loads | 0.1 % |

<sub>Share of the whole processor on a PC with 16 threads. Loading the video itself isn't in there. A slower PC will show more.</sub>

## Install

1. [Download the installer](https://github.com/shitiz4553/chuckhole-grab/releases/latest/download/Chuckhole-Grab-Setup.exe) and open it. It doesn't need an administrator.
2. Windows may say it doesn't know the publisher, because the app isn't signed. Choose **More info**, then **Run anyway**. If you'd rather not, [build it yourself](#build-it).
3. The first video takes a little longer: it gets [yt-dlp](https://github.com/yt-dlp/yt-dlp) then, about 24 MB.

It keeps itself new: once a day it looks for a new version here, and installs it when you're not using it. You can switch that off in its settings. Versions before 0.6.0 can't do that yet, so get this one by hand.

To remove it, uninstall **Chuckhole Grab** in Windows' settings. Your videos stay.

**You have [Chuckhole](https://chuckhole.appweblabs.com)?** Then a **Send** button gives the video straight to a friend.

## What it can't do

- Videos you can only see when you're signed in. It never reads your cookies or passwords.
- Locked films, like those on Netflix, Prime Video or Disney+. It stays away from those sites.
- Live streams, for as long as they're live.

## Please be fair

Save what you made yourself, what's free to share, or what you have permission for. Many sites, YouTube among them, don't allow downloading in their terms, and most videos belong to somebody. What you save and what you do with it is up to you.

## What it knows about you

To notice a video it has to look at your browser. This is all of it, and where in the code:

- **The page in front** ([`eyes.rs`](src/nab/eyes.rs)): its address, and what's under your mouse, asked from Windows the way a screen reader does. Only while a browser is in front. On some pages it also compares tiny pictures of the place under your mouse, 28 by 28 dots, to see if it moves. None of that is sent anywhere, and only one thing is kept: when you close a video for good, a fingerprint (part of a SHA-256) of its address goes into `closed.txt`, so that it isn't offered again. Delete that file, and start the app again, to be asked about those videos again.
- **The internet** ([`fetch.rs`](src/nab/fetch.rs)): when you save a video, your PC gets it straight from that site. When you go to the message with your mouse, it already asks the site what there is. yt-dlp comes from GitHub, is checked against its published SHA-256, and is renewed every few days, because sites change. YouTube sometimes needs [quickjs-ng](https://github.com/quickjs-ng/quickjs) too, always one fixed version.

- **New versions** ([`update.rs`](src/update.rs)): once a day it asks this page on GitHub which version is the newest. A new one is checked against its published SHA-256 before it's installed. Nothing about you is sent, but like any site GitHub sees your internet address.

There's no account, no tracking and no ads. Its settings are a text file in `%LOCALAPPDATA%\ChuckholeGrab`. If something goes wrong with a video, its address and the error go into `log.txt` beside it, and stay there.

## Build it

You need [Rust](https://rustup.rs) on Windows.

```
cargo run --release
cargo test
```

`./build.sh` in Git Bash makes the installer, with Python and [NSIS](https://nsis.sourceforge.io) (set `MAKENSIS` to where `makensis.exe` is). `./clips.sh` makes the moving pictures on this page out of the app's own drawings, with ffmpeg.

<details>
<summary>Where things are</summary>

| File | What's in it |
|---|---|
| `nab/eyes.rs`, `nab/links.rs` | How it notices a video, and which addresses are one |
| `nab/fetch.rs` | Getting it, with yt-dlp |
| `nab/join.rs`, `nab/song.rs` | Putting picture and sound into one MP4 without ffmpeg, and making the MP3 with Windows' own encoder |
| `nab/ui.rs`, `nab/panel.rs`, `nab/play.rs` | The message and the card, the settings, the airdrop and the confetti |
| `nab/draw.rs` | The monster and its outfits |
| `nab/keep.rs` | What it remembers |
| `nab/host.rs` | What's different when it's part of another program |
| `update.rs`, `update-try.sh` | Getting new versions of itself, and trying that for real on GitHub's machines |

`src/nab` is made so it can also be part of [Chuckhole](https://chuckhole.appweblabs.com). `./into-chuckhole.sh` copies it there.

**Trying it without touching your screen** works in debug builds. `GRAB_DRIVE=<file>` with `x y n` in it is a pretend mouse, and everything is drawn 9000 dots to the left. `GRAB_TO` is where files go, and `LOCALAPPDATA` can be an empty folder. `--get mp4|mp3 <address> <log>` gets one without any window, and `--sheet <png>` draws everything on one picture.

</details>

Ideas, bugs and pull requests are welcome. A new outfit or a site it doesn't know yet is a good place to start.

## Licence

[GPL-3.0](LICENSE). Use it, change it and share it. If you share a changed version, share its code too. [THIRD-PARTY.txt](THIRD-PARTY.txt) lists what others made. Not made or approved by any of the sites named here.

Made by [AppWeb Labs](https://www.appweblabs.com), who also make [Chuckhole](https://chuckhole.appweblabs.com), a hole in your screen that drops files onto your friends' desktops, and [Chuck & Holly](https://github.com/shitiz4553/chuck-and-holly), two little monsters who live on your taskbar.
