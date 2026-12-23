<a id="top"></a>

<div align="center">
  <img src="crates/app/assets/ronin.png" width="110" alt="Ronin Bar logo: an open ensō circle cut by a katana">

  <h1>Ronin Bar</h1>

  <p><b>Swap the Windows taskbar for a slim, Linux-style top bar.</b><br>
  Your apps, quick settings, media, notifications and wallpapers in one small <code>.exe</code>. No admin rights, nothing else to install.</p>

  <p>
    <a href="https://github.com/AEX0TIC/Ronin-bar/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/AEX0TIC/Ronin-bar?style=flat-square&color=d1263b"></a>
    <a href="https://github.com/AEX0TIC/Ronin-bar/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/AEX0TIC/Ronin-bar/total?style=flat-square&color=0a0a0c"></a>
    <a href="https://github.com/AEX0TIC/Ronin-bar/actions/workflows/ci.yml?query=branch%3Amain"><img alt="CI on main" src="https://img.shields.io/github/actions/workflow/status/AEX0TIC/Ronin-bar/ci.yml?branch=main&event=push&style=flat-square&label=ci"></a>
    <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-0a0a0c?style=flat-square">
    <img alt="Written in Rust" src="https://img.shields.io/badge/Rust-1.87%2B-0a0a0c?style=flat-square&logo=rust">
    <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/badge/licence-MIT-0a0a0c?style=flat-square"></a>
  </p>

  <p>
    <a href="https://github.com/AEX0TIC/Ronin-bar/releases/latest"><b>Download</b></a> &middot;
    <a href="#quick-start">Quick start</a> &middot;
    <a href="#features">Features</a> &middot;
    <a href="#troubleshooting">Troubleshooting</a> &middot;
    <a href="#build-from-source">Build from source</a> &middot;
    <a href="https://github.com/AEX0TIC/Ronin-bar/issues">Report a bug</a>
  </p>
</div>

<p align="center"><img src="docs/images/preview-synthwave.jpg" alt="Ronin Bar across the top of a Windows desktop, over a neon synthwave sunset wallpaper"></p>

## Why Ronin Bar

The Windows taskbar sits at the bottom, opens Windows' own flyouts, and can't be moved or restyled much. If you like the clean top bar of a Linux desktop or macOS, getting it on Windows usually means stacking tools (GlazeWM, Zebar, Windhawk) and scripts. Ronin Bar does it in one program: it hides the taskbar, draws its own bar and popups, and gives the taskbar back the moment you quit or uninstall.

## Features

- **One bar for everything.** Launcher, dock, clock and calendar, CPU and RAM, Wi-Fi, Bluetooth, battery, sound, notifications and power, each a click away in a popup that matches your theme.
- **Media notch.** When anything plays (Spotify, YouTube, Netflix, VLC), the clock grows into a notch with album art and a bus-sign title, and opens a full player with seek, play/pause and skip.
- **Real Wi-Fi and Bluetooth popups.** Connect, disconnect, enter passwords, search, pair and forget devices without opening Windows Settings.
- **Quick settings.** Airplane mode, night light, hotspot, accessibility, projection, Live captions and screen snip, plus brightness and volume sliders.
- **Notification centre.** Notifications from every app, grouped and in sync with Windows, behind a bell that counts new ones.
- **Focus timer.** Pomodoro 25 + 5 or 50 + 10, or a timer of any length, with your task shown on the bar.
- **100 hand-picked wallpapers.** Anime, F1 and other sports, and more, all downloaded for you, with instant changes and an auto-rotate timer.
- **9 themes.** Each colours the bar and every popup, and sets Windows' dark or light mode and accent colour to match.
- **Stays out of the way.** Hides when a window needs the space or something goes fullscreen, and can sit on the top, bottom, left or right.
- **Light and safe.** A single 8 MB `.exe`, drawn with DirectX 12 (OpenGL fallback), self-updating with SHA-256 checks, no tracking, no admin rights.

## Looks good on any wallpaper

<p align="center"><img src="docs/images/preview-gallery.jpg" alt="Four previews of Ronin Bar: over an aurora above a mountain lake, a neon city skyline at night, a ringed planet in a nebula, and misty mountains at dawn"></p>
<p align="center"><sub>The bar is a real screenshot. The wallpapers in these previews were drawn for this README and are free to reuse with it.</sub></p>

## Quick start

1. Download **`Ronin-Bar-<version>.exe`** from [the latest release](https://github.com/AEX0TIC/Ronin-bar/releases/latest).
2. Run it and confirm. It installs for your account only, hides the taskbar and puts the bar at the top.
3. Click the Ronin mark (top left) for your apps, or the picture icon (top right) to pick a wallpaper.

To undo everything, use **Settings → Apps → Ronin Bar → Uninstall**. See [Install](#install) and [Uninstall](#uninstall) for the details.

**The name.** A rōnin (浪人) is a samurai with no master. The logo is an ensō, a Zen brush circle, left open (free, bound to no lord) and cut by a katana through the gap.

---

## Contents

- [The bar](#the-bar) · [Media notch](#media-notch) · [Focus timer](#focus-timer) · [Notification centre](#notification-centre)
- [Wi-Fi and Bluetooth](#wi-fi-and-bluetooth) · [Quick settings](#quick-settings) · [Always in sync with Windows](#always-in-sync-with-windows)
- [Launcher, calendar and the other popups](#launcher-calendar-and-the-other-popups) · [Wallpapers](#wallpapers) · [Themes](#themes) · [Updates](#updates)
- [Requirements](#requirements) · [Install](#install) · [Uninstall](#uninstall) · [Troubleshooting](#troubleshooting)
- [Privacy and safety](#privacy-and-safety) · [Build from source](#build-from-source) · [Version history](#version-history)

## The bar

<p align="center"><img src="docs/images/bar-map.png" alt="The Ronin bar with numbered parts"></p>
<p align="center"><sub>Picture from an earlier version: since 0.5.1, part 5 is three icons (Wi-Fi, Bluetooth and quick settings) and part 8 has no Apps button.</sub></p>

| # | Part | Click | Also |
|---|---|---|---|
| 1 | **Ronin mark** | **Launcher**: every installed app with icons, search, and a **Pin** / **Unpin** button on each app | Right-click opens the Ronin panel |
| 2 | **Dock** | Pinned apps open; open windows come to the front, or minimise if already in front | Right-click a pinned app to unpin it, or an open window to pin its app. Middle-click closes a window. A line marks the window in front; dimmed means minimised |
| 3 | **Clock** | **Calendar**: today, a month view, and previous/next month | |
| 4 | **CPU · RAM** | Task Manager | Live usage |
| 5 | **Wi-Fi · Bluetooth · quick settings** | Three icons, each with its own popup: **Wi-Fi**, **Bluetooth** (see [Wi-Fi and Bluetooth](#wi-fi-and-bluetooth)) and **quick settings** | Hover Wi-Fi for the network and its signal. Wi-Fi dims when you're offline; Bluetooth dims when it's off |
| 6 | **Battery** | **Battery**: charge, time left, battery saver, brightness | A bolt while charging |
| 7 | **Sound** | **Sound**: volume slider and mute | Scroll to change the volume, right-click to mute |
| + | **Bell** | **Notification centre** (see [Notification centre](#notification-centre)) | Shows how many notifications are new; lit in your theme's colour while any are |
| 8 | **Wallpapers · themes · settings** | Opens that page of the Ronin panel | Right-click wallpapers for the next one |
| 9 | **Power** | **Power menu**: lock, sleep, sign out, restart, shut down | Asks before anything except lock |

Each open window shows its own app's icon and name (hover to see it), even when the app runs inside another program:
- Store apps such as Settings, Calculator and Photos;
- web apps installed from Edge or Chrome, such as Netflix or YouTube Music, instead of the browser's icon.

The bar matches each window to the app Windows has it registered as. When a new version is released, an **update** arrow also appears on the bar (see [Updates](#updates)).

**Put it where you like:** Settings → **Bar position**: **Top**, **Bottom**, **Left** or **Right**. On the left or right it stands upright: the Ronin mark and the clock at the top, then your apps, and the controls from the bottom up (percentages show when you hover them). Popups and the panel open next to the bar, on whichever side it is.

**It stays out of your way:**
- **Hide the bar when a window needs the space** (on by default): while nothing is under the bar (the desktop, or windows away from its edge) it stays, covering nothing. When the window in front reaches under it (maximised, or moved against that edge), it hides completely, so it never sits on that window's title bar or close, minimise and maximise buttons. It comes back as soon as that window is no longer in front. (To bring it back over a maximised window by resting the mouse at the edge for half a second, tick that option in Settings.) Windows can use the whole screen. Untick it to keep the bar always in place, with windows next to it.
- **Fullscreen**: the bar disappears completely while a fullscreen video, game or presentation is in front, and comes back after.

## Media notch

When anything plays (Spotify, YouTube in Brave or Chrome, Netflix, VLC, Media Player, any app that shows in Windows' own media box), the clock's pill in the middle of the bar **grows into a notch**: the album art or video picture, the title and artist on a little LED board that runs along like the sign on a bus when the title is long, and small bars that move while it plays. When playback stops, it shrinks back to the clock.

- **Click the notch** for the player: a large picture, title, artist and app, a progress bar that moves smoothly with the music (click or drag it to jump), and **previous · play / pause · next**.
- **Middle-click the notch** to play or pause without opening it.
- **In sync with Windows:** Ronin follows Windows' media sessions, so a new song, play / pause or a jump shows the moment it happens. Between the player's reports, the position is worked out from the exact moment it was last given, so the bar glides and stays in step with the player.
- On a left or right bar, what is playing is a small picture among the controls; hover it for the title, click it for the player.

## Focus timer

Click the stopwatch on the bar. Choose how you want to work:

| | |
|---|---|
| **Pomodoro 25 + 5** | 25 minutes of focus, then a 5-minute break starts by itself, then focus again |
| **Pomodoro 50 + 10** | 50 minutes of focus, then a 10-minute break starts by itself, then focus again |
| **Timer** | Any length: set the hours (no practical limit) and minutes; it stops when the time is up and the bar shows **Done** |
| **Timer at 0 h 0 min** | Counts up, as a stopwatch, for as long as you like |

- Type **what you're working on** first ("Write the report"), then press **Start** or **Enter**.
- While it runs, the bar shows the task and the time: `Write the report · 24:59`, with hours once there are any (`1:30:00`). During a break, or when a timer is done, the stopwatch turns your theme's colour.
- **Pause** keeps the time you've done; **Start** carries on from there. **Reset** starts again and keeps your task.
- Your choice (Pomodoro round or timer length) is remembered for next time.

## Notification centre

Click the **bell** for the notifications Windows keeps for you: Discord, Mail, Teams, WhatsApp, your browser and any other app. The bell shows how many arrived since you last looked.

| | |
|---|---|
| **The list** | Grouped by app (with its icon), the app with the newest notification first; each one shows its title, message and how long ago it came |
| **Click a notification** | Opens its app and removes the notification |
| **×** | On a notification: dismisses it. Next to an app's name: clears that app's notifications. **Clear all** clears everything |
| **In step with Windows** | Dismissing or clearing here removes them from Windows' own notification centre too; new ones show up within a few seconds |

The first time you open it, Windows asks whether Ronin Bar may read your notifications (it never sends them anywhere). If you said no, turn on **Notification access** in Settings → Privacy & security → Notifications; the centre has a button that opens that page.

## Wi-Fi and Bluetooth

Both popups work the same way: an on/off switch at the top, your list below, and a button on each row.

| | **Wi-Fi** | **Bluetooth** |
|---|---|---|
| **Your list** | Nearby networks with signal bars, the connected one first | Your paired devices, connected ones first |
| **Buttons** | **connect** / **disconnect**; a password box for a new secured network | **connect** / **disconnect** for headphones, speakers and headsets; **forget** removes a device |
| **Adding** | Type the password once; Windows remembers the network | **search** looks for devices in pairing mode for about 25 seconds (it stops by itself, or when the popup closes), **pair** adds one (Windows asks for a PIN only if the device needs one) |
| **More** | Network settings | Bluetooth settings |

Mice, keyboards and phones connect by themselves when they're switched on, so they show their state without a connect button.

## Quick settings

Click the quick-settings icon (two switches), next to Wi-Fi and Bluetooth: 3 tiles a row, lit in your theme's colour when on. Wi-Fi and Bluetooth have their own icons and popups.

| Tile | What it does |
|---|---|
| **Airplane mode** | Every radio off; turning it off brings back the ones that were on |
| **Night light** | Warmer colours for the evening, drawn by Ronin itself, with a strength slider |
| **Mobile hotspot** | Share this PC's internet connection |
| **Accessibility** | Magnifier, on-screen keyboard, sticky keys, Narrator, Live captions |
| **Project** | PC screen only · duplicate · extend · second screen only |
| **Cast** · **Nearby sharing** | Open Windows' own screens for these (Windows has no public switch for them) |
| **Live captions** | Starts Windows Live captions (Windows 11) |
| **Power & battery** | The battery page |
| **Screen snip** | Take a screenshot of part of the screen |

Below the tiles are **brightness** and **volume** sliders, your battery, Ronin settings and the power menu.

## Always in sync with Windows

Ronin Bar doesn't keep its own copy of your settings that could drift. It follows what Windows reports, as it happens:

| What | How quickly it updates |
|---|---|
| **Wi-Fi** | The moment Windows reports a change: a scan finishing, connecting, disconnecting, signal changing, Wi-Fi switched on or off. The connected network is read directly from Windows |
| **Wi-Fi and Bluetooth switches** | Instantly. Ronin finds the radios once and keeps them, so switching never waits; switches made in Windows Settings or with the airplane key show up as soon as they happen |
| **Bluetooth devices** | The moment Windows reports a change: a device paired, connected, disconnected or removed, the same way Windows Settings is kept up to date |
| **Volume** | Five times a second, so volume keys and other apps' changes show up straight away |
| **Battery, CPU, memory** | Every second |
| **Brightness** | Every few seconds, and straight away when you move the slider |
| **Airplane mode, hotspot** | Each time quick settings opens |

When you click a switch, the popup shows the new state at once, then confirms it with Windows. If Windows is slow or doesn't answer, Ronin gives up after a few seconds and tells you, instead of freezing.

## Launcher, calendar and the other popups

Each popup opens under the item you clicked, in your theme. It closes with **Esc**, with a click anywhere else, or with another click on the same item.

- **Launcher** (Ronin mark): every app you can open, with real icons.
  - **What's listed:** software only. That means Store apps, Start-menu apps, programs and game launchers on your desktop (Steam, Epic, EA, Riot and the like), and programs that never added a Start-menu entry (found in Windows' list of installed software or their install folder).
  - **What's left out:** shortcuts to files, videos, documents and folders; uninstallers, manuals, web links, setup tools and driver helpers; Command Prompt, PowerShell and Windows' admin and developer tools.
  - **At the top:** **Pinned** (the small **×** unpins) and **Most used**, the apps you open most often.
  - **Search** matches the start of a name, any word in it, or its initials (`vsc` finds Visual Studio Code). The arrow keys choose and **Enter** opens.
  - **Each app** has a **Pin** / **Unpin** button. Right-click it to **pin**, **hide it from the launcher**, or **show it in its folder**. **show hidden** brings hidden apps back.
- **Calendar** (clock): a large clock, today's date, and a month view with today marked.
- **Sound**, **Battery** and **Power**: see [the bar](#the-bar).
- **Wi-Fi** and **Bluetooth**: see [Wi-Fi and Bluetooth](#wi-fi-and-bluetooth).
- **Wallpapers**, **Themes** and **Settings** (the picture, half-circle and gear buttons on the bar): each opens its own page. Right-clicking the Ronin mark reopens the last one.

The popups are kept ready in the background, so they open instantly and update live as Wi-Fi, volume or battery change.

## Wallpapers

- **9 Ronin originals**, drawn by Ronin Bar itself at your screen's resolution: a lone ronin, a torii gate and a setting sun, one in each theme's colours. They work offline and change along with the theme.
- **100 wallpapers**, hand-picked from the most-favourited on [Wallhaven](https://wallhaven.cc), safe-for-work only, and each one a different picture: 26 anime, 40 sports (F1, football, basketball, rally and motocross, surfing and snowboarding), and a few each of samurai, cyberpunk, aesthetic, lo-fi, neon, space, cars, mountains, Japan, dark, minimal and soldiers.
- **Nothing to download by hand.** On the first start the bar downloads all 100 (about 370 MB) in the background, 4 at a time. Each one shows in the grid as soon as its preview is in.

Everything sits in one grid, every theme mixed together, with no categories to open. Once they're downloaded, a click or **Next** changes the wallpaper straight away. A picture clicked before its download finishes is fetched at once. Pick previous, next or shuffle, or let the wallpaper change every 15 minutes to 3 hours. The pictures belong to their artists: they're downloaded to your PC for personal use and are not stored in this repository.

## Themes

There are 9 themes: **Ronin** (ink and crimson), **Sakura Night**, **Neon Tokyo**, **Midnight Gold**, **Ember**, **Oni Violet** and **Jade Temple**, plus two light ones, **Matcha Paper** and **Washi**. A theme colours the bar and every popup, sets Windows' dark or light mode and accent colour, and switches to its matching Ronin wallpaper.

## Updates

Ronin Bar updates itself, so you never need to download it from GitHub again.

- It checks for a new release shortly after it starts, then every 6 hours.
- When one is out, a **"New version available"** popup shows what's new, with **Install now** and **Later**. An update arrow also stays on the bar until you install.
- **Install now** downloads the new version, checks it against the release's SHA-256, puts it in place of the old one and restarts the bar. The old version is deleted. Your settings, pins and wallpapers stay.
- You can turn the popup off (**Tell me when a new version is out**), or let updates install by themselves (**Install new versions by themselves**). Both switches are in the popup and in ⚙ **Settings → Updates**, which also has **Check for updates**.

Only this repository's own release files are accepted, and only if their checksum matches.

## Requirements

| | |
|---|---|
| **Windows** | Windows 10 (version 1903 or newer) or Windows 11, 64-bit |
| **Rights** | Your normal Windows account; no administrator needed |
| **Internet** | Only for downloading wallpapers and updates. The bar, popups and Ronin wallpapers work offline |
| **Disk** | About 8 MB for the program, plus about 370 MB for the 100 wallpapers |
| **Optional hardware** | Wi-Fi adapter for the Wi-Fi popup, Bluetooth adapter for the Bluetooth popup, a laptop screen for the brightness slider (desktop monitors set their brightness on the monitor itself), a second screen for Project |
| **Windows 11 extras** | Live captions needs Windows 11 22H2 or newer; on older Windows its tile is hidden |

Nothing else needs to be installed: no runtime, no other app.

## Install

1. Download **`Ronin-Bar-<version>.exe`** from [Releases](https://github.com/AEX0TIC/Ronin-bar/releases/latest).
2. Run it. It asks once, then installs for your Windows account only, without admin rights:

```text
%LOCALAPPDATA%\Programs\Ronin Bar\
├─ ronin-bar.exe
└─ data\   settings, the wallpaper list, wallpapers\ and thumbs\
```

It also adds a Start-menu shortcut and an entry in **Settings → Apps**, and starts with Windows (you can turn that off). After this, it [updates itself](#updates).

## Uninstall

Use **Settings → Apps → Ronin Bar → Uninstall**, or ⚙ **→ Uninstall** on the bar. Uninstalling:
- brings the Windows taskbar back;
- restores the wallpaper, dark/light mode and accent colour you had before;
- turns night light off;
- removes the shortcut, the Settings → Apps entry and the startup entry;
- deletes the folder.

## Troubleshooting

| Problem | Fix |
|---|---|
| The bar disappeared after sleep | It comes back by itself within a few seconds (a watchdog restarts it). If it does not, start Ronin Bar from the Start menu |
| The Windows taskbar is gone after Ronin Bar was ended from Task Manager | Start Ronin Bar again and quit it from ⚙ → *Quit the bar*, or sign out and back in |
| A window's buttons are under the bar | Maximise the window again; Ronin keeps the top strip free, but a few apps place themselves |
| Bluetooth headphones won't connect | Make sure they're on and not connected to another device (a phone), then press **connect** again. Still nothing: **forget** them and **pair** them again |
| A new device isn't found | Put it in pairing mode (usually by holding its power or Bluetooth button) and press **search again** |
| "Windows did not answer in time" | Windows was busy (often just after waking from sleep). Press **refresh**, or open the popup again a few seconds later |
| The Wi-Fi icon looks offline but the internet works | Hover it: Ronin shows what Windows reports. If it says *Not connected*, open the Wi-Fi popup to have it read again |
| An app shows the wrong icon | Hover it to see its name, and [open an issue](https://github.com/AEX0TIC/Ronin-bar/issues) with that name |
| No update popup | ⚙ → Settings → Updates → **Check for updates**; check that *Tell me when a new version is out* is ticked |
| No wallpapers download | They need internet access to wallhaven.cc |

## Privacy and safety

- **No accounts or tracking.** Ronin Bar only connects to download wallpapers and to check GitHub for updates.
- **Windows' own functions only:** no scripts, no helper programs, nothing runs as administrator, and nothing outside your account is changed. The core logic has no `unsafe` code.
- **Downloads** use HTTPS only, with every address checked. Wallpapers must really be JPEG or PNG files under 25 MB. Updates must come from this repository's releases and match their published SHA-256.
- **Wi-Fi passwords** go only into Windows' own saved profile for that network.
- **The Windows taskbar is only hidden, never changed.** It comes back when you quit, uninstall, untick ⚙ → *Replace the Windows taskbar*, or if Ronin Bar ever crashes.

## Build from source

You need Rust 1.87 or newer, on Windows:

```powershell
cargo test --workspace
cargo build --release -p ronin-bar   # target\release\ronin-bar.exe
```

| Folder | What's inside |
|---|---|
| `crates/core` | Themes, settings, the drawn wallpapers, night light, the calendar, Wi-Fi and Bluetooth rules, pins, the wallpaper catalogue and update checks. Tested on any OS, with no `unsafe` code |
| `crates/app` | The Windows program: the bar, popups, dock, Wi-Fi (`net.rs`), Bluetooth (`bt.rs`), quick settings, downloads, the updater and the installer |

**Publishing a release:** run **Actions → release → Run workflow** and pick **patch**, **minor** or **major**. It raises the version, writes the release notes and this README's history row from the pull requests merged since the last release, builds the `.exe` and publishes it. Merging a pull request that raises `version` in `Cargo.toml` publishes it by itself too. Installed copies pick it up through the [updater](#updates).

## Version history

| Version | What changed |
|---|---|
| **1.1.6** | The bar stays hidden over a maximised window while you type or close tabs; bringing it back at the edge needs a deliberate one-second pause |
| **1.1.5** | Song and video titles in Hindi, Japanese, Arabic and every other script show properly, not as boxes; the bar shows whichever app is actually playing |
| **1.1.4** | 100 hand-picked wallpapers, each a different picture, all downloaded for you; F1 and other sports in, UFC and boxing out |
| **1.1.3** | No more glimpses of the bar while switching between fullscreen apps or maximised windows |
| **1.1.2** | Uninstall from the bar works again and leaves nothing behind; the bar hides the instant a window goes fullscreen or is maximised under it |
| **1.1.1** | The media notch shows again on laptop screens: it moves left when the middle is tight, and the clock drops the date while something plays |
| **1.1.0** | Drawn with DirectX 12 (OpenGL as a fallback); bus-sign song title in the notch that never overlaps the controls; instant wallpaper changes; one mixed wallpaper grid with 204 wallpapers in 17 themes; safer update check and overflow fixes (thanks @cryogenicdeadfrost) |
| **1.0.0** | Notification centre with a bell on the bar; a calmer look with rounded, fading popups, sliding switches and steady readings; optional frosted glass on Windows 11; a sharper icon at small sizes |
| **0.12.4** | Wi-Fi switching fixed after Wi-Fi was turned off; the switch always shows the adapter's real state |
| **0.12.5** | Updates download right away with real progress, retry on a weak connection, and offer Try again or Download from GitHub |
| **0.12.3** | The bar never comes down over a maximised window; resting at the edge to bring it back is now an option in Settings |
| **0.12.2** | A compact player card: small picture with title, artist and app, a thin progress bar between the times, and buttons that all fit |
| **0.12.1** | Survives sleep and wake: a watchdog restarts the bar if it ever ends unexpectedly; safe screen size and timing while the PC wakes |
| **0.12.0** | Media notch: the clock's pill grows into what is playing, with a smooth, in-sync player to play, pause, skip and seek |
| **0.11.0** | Focus timer: Pomodoro 25 + 5 or 50 + 10 (the break starts by itself), or a timer of any length, which can also count up with no limit |
| **0.10.0** | Bar on the top, bottom, left or right of the screen; auto-hide gives way only when a window needs the space, so the bar never covers a window unless you call it |
| **0.9.0** | The bar hides itself when not in use and comes back at the top edge of the screen; it disappears completely for fullscreen videos, games and presentations |
| **0.8.1** | Wallpapers download and change at once: no waiting before a clicked picture, 4 at a time for categories, and the bar never pauses while the wallpaper is applied |
| **0.8.0** | Focus timer: a Pomodoro on the bar (25 min focus, 5 min break) with Start, Pause and Reset, and the task you're working on shown next to the time |
| **0.7.3** | Wallpapers, Themes and Settings each open as their own page from their bar button; Settings shows only settings |
| **0.7.2** | The bar follows the screen's real scale: proper height and width after a scale or monitor change, and the panel and popups open in the right place |
| **0.7.1** | The launcher lists only software: programs and game launchers from your desktop are added (not files, videos or documents), apps like DaVinci Resolve are found through their install folder, Command Prompt, PowerShell and Windows' admin tools are gone, and so is the power button |
| **0.7.0** | A cleaner, easier launcher: only real apps (helpers, links and manuals left out), programs without a Start-menu entry added, Most used, smarter search with initials, arrow keys, and a right-click menu to pin, hide or show in folder |
| **0.6.2** | Bluetooth without lag: Windows reports each device change instead of Ronin asking again and again; search stops by itself and never shows while Bluetooth is off; Wi-Fi and Bluetooth switches react instantly; the launcher is just apps and power |
| **0.6.1** | Wi-Fi, Bluetooth and quick settings never freeze (slow Windows calls get a time limit); everything follows Windows live: change reports, radio switches, volume keys |
| **0.6.0** | Bluetooth popup works like Wi-Fi: connect / disconnect, search, pair, forget |
| **0.5.1** | Separate Wi-Fi, Bluetooth and quick-settings icons; **Pin** / **Unpin** in the launcher; a simpler Ronin panel; web apps like Netflix show their own icon |
| **0.5.0** | In-app updates with a "New version available" popup; a new README |
| **0.4.0** | Ronin's own popups instead of Windows' flyouts: launcher, calendar, sound, battery with brightness, Wi-Fi, power, quick settings; real icons for Store apps; faster popups |
| **0.3.0** | Wallpaper previews fixed; 1,363 more wallpapers in 15 categories; 4 new themes (9 in all) |
| **0.2.0** | The bar moves to the top and replaces the taskbar, with windows below it like a Linux desktop; the Ronin logo; every setting on the bar; Quit and Uninstall fixed |
| **0.1.0** | First release: the dock, wallpapers and themes |

Every release, with its download and SHA-256, is on the [Releases](https://github.com/AEX0TIC/Ronin-bar/releases) page.

<p align="right"><a href="#top">Back to top ↑</a></p>

## Licence

[MIT](LICENSE) © AEX0TIC. Wallpapers you download in the app belong to their artists. The preview wallpapers in `docs/images` were made for this project and fall under the same MIT licence.
