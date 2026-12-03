# Rusty Popper

A fast, sleek alternate front end for [PinUP Popper](https://www.nailbuster.com/wikipinup/) on virtual pinball cabinets, written in Rust.

Rusty Popper replaces **PinUpMenu.exe** only. Everything else stays as Popper set it up: your tables, media, playlists, button setup, emulator launch scripts, PinUP Player, B2S and DOF. You can switch back to Popper at any time.

https://github.com/user-attachments/assets/4efe295f-fe16-4aba-af7f-79a80fd171b3

## Features

- **Adjustable wheel layout:** pick a style (Wheel, flat logos on a curved row, or Cover Flow, turned covers with sliding videos), then change the wheel size, its position (bottom, left or right), how many wheels show each side, the spacing and whether the row curves, to build whatever look you like. All in Options → Layout.
- **Every cabinet screen:** playfield, backglass, DMD, FullDMD and topper all follow the selected game, using Popper's own screen layout and playfield rotation.
- **Launches through Popper's scripts:** each emulator's launch and close scripts from Popper's setup run as they are, with Popper's tokens filled in (`[STARTDIR]`, `[DIREMU]`, `[DIRGAME]`, `[DIRROM]`, `[GAMEFULLNAME]`, `[GAMENAME]`, `[GAMEEXT]`, `[GAMEPATH]`, `[GAMEFILE]`, `[ROM]`, `[ALTEXE]`, `[ALTMODE]`, `[CUSTOM1]` to `[CUSTOM3]`, `[RECMODE]`; any other token is left as it is and noted in the log). Popper's Global Config startup and close scripts run when Rusty Popper starts and quits. "Launching" and "Exiting" screens mean the desktop never shows.
- **Popper's playlists, exactly as Popper shows them:** it starts in your Home list, and playlists, Go Back and nesting work the same way.
- **Jump by letter** on the magna-saves, **Game Info / Help cards**, **attract mode**, **menu sounds** from Popper's own sound set, and each game's **Audio media** once the wheel rests on it.
- **DOF (optional):** cabinet lights, flashers and shakers react to the menu, using your existing DOF config for Popper's menu.
- **Works alongside VPin Studio:** hides and pauses while a table started elsewhere is on screen, so media recordings stay clean.
- **Phone remote (optional):** scan the QR code in the corner of the wheel to see what's playing, change settings, install updates, watch CPU, GPU and disk load, kill a hung table, and exit Rusty Popper, restart or shut down the cabinet from your phone.
- **Play statistics** written back to Popper, so "Most Played" keeps working.
- **Updates itself:** it tells you when a new release is out and installs it from the Options menu, and goes back to the previous version if the new one won't start.

## Requirements

- Windows 10 or 11, 64-bit
- PinUP Popper installed and working (Rusty Popper reads its database and media)
- A graphics card with OpenGL 3.3 or newer

## First run

- **Close PinUP Popper's menu first.** Rusty Popper won't start while `PinUpMenu.exe` is running (it says so on screen), because two menus would fight over the screens and buttons. Setup doesn't offer to start it while Popper's menu is open either.
- **To leave**, press Esc (or your Exit button) and choose *Exit Rusty Popper*, or press Q to quit at once.
- **On a desktop PC** rather than a cabinet, the menu takes the keyboard focus back whenever another window gets it, by design, so a cabinet never ends up stuck behind a window. Quit it to use the desktop.
- **Windows may warn about it.** Rusty Popper isn't code-signed, and it updates itself, ends hung table processes and (if you turn the phone remote on) opens a network port, so SmartScreen or an antivirus may question the installer or the exe. The release files are built by GitHub Actions straight from this repository.

### Tested with

PinUP Popper on a three-screen cabinet (a rotated 4K playfield, plus a 1080p backglass and FullDMD) with Visual Pinball X and Future Pinball. Other screen layouts and emulators should work the same way, since Rusty Popper uses Popper's own setup for them; if something doesn't, please [report it](https://github.com/bca3244/rusty-popper/issues/new?template=bug_report.yml).

### Known limitations

- **Emulators set to run as administrator:** Rusty Popper runs as a normal user, so Windows won't let it end such a program or take the focus back from it. Set the emulator not to run as administrator if you need *Exit* to close a stuck table. The log says so when this happens.
- **Fonts:** game titles in scripts other than Latin (Japanese, Chinese, Korean...) use the fonts Windows has installed for them.

## Installation

### With the installer (easiest)

1. **Download** [`RustyPopper-Setup.exe`](https://github.com/bca3244/rusty-popper/releases/latest/download/RustyPopper-Setup.exe) from the latest release and run it. It isn't code-signed, so Windows SmartScreen may say it "protected your PC": choose **More info → Run anyway**.
2. **Check the PinUP Popper folder.** Setup finds Popper the same way Rusty Popper does (the default `C:\vPinball\PinUPSystem`, then where Windows has PinUpPlayer registered, then the usual folders on every drive) and shows what it found. Change it if it's wrong.
3. **Check the install folder.** It defaults to a `RustyPopper` folder beside `PinUPSystem`, for example `C:\vPinball\RustyPopper`.
4. **Pick the extras:** a desktop shortcut (on by default) and *Start Rusty Popper at boot instead of PinUP Popper* (off by default; it runs `Enable-RustyPopperStartup.ps1` for you, which asks for administrator rights).

Setup also adds a Start menu entry and an uninstaller under *Settings → Apps*. It installs for your Windows account only and doesn't need administrator rights itself.

**Upgrading:** run a newer `RustyPopper-Setup.exe` over the old install. It closes Rusty Popper if it's running, replaces the program files and keeps your `rusty-popper.toml`. It also works over a copy you unzipped by hand, as long as you point it at the same folder. The in-app updater ([Updating](#updating)) keeps working as well, whichever way you installed.

**Uninstalling** removes the program files, shortcuts, logo cache and logs, but leaves `rusty-popper.toml` in the folder. If Rusty Popper was set to start at boot, the uninstaller first hands boot back to Popper (with `Disable-RustyPopperStartup.ps1`).

### From the zip

1. **Download** the latest `rusty-popper-vX-windows-x64.zip` from the [Releases page](https://github.com/bca3244/rusty-popper/releases/latest).
2. **Unzip** the `rusty-popper` folder somewhere permanent, for example `C:\vPinball\RustyPopper`. It contains:
   - `rusty-popper.exe`, the front end
   - `libmpv-2.dll`, the video player library it needs (keep it next to the exe), with its licence (`COPYING-GPL-2.0.txt`, `LIBMPV-SOURCE.txt`) and `THIRD-PARTY-NOTICES.html`
   - `rusty-popper.toml`, your settings, and `rusty-popper.example.toml`, which lists every option
   - `Enable-RustyPopperStartup.ps1` and `Disable-RustyPopperStartup.ps1`, for starting at boot
   - `Allow-RustyPopperRemote.ps1`, to let the phone remote through the Windows firewall
3. **Close PinUp Popper** if it's running, then **run `rusty-popper.exe`** to try it.
   - It finds Popper by itself: the default `C:\vPinball\PinUPSystem` first, then where Windows has PinUpPlayer registered, then the usual install folders on every drive. If it had to search, the folder it found is saved to `rusty-popper.toml` so the next start goes straight there.
   - If it can't start (Popper not found, `libmpv-2.dll` missing), it shows an error screen on the playfield saying why (any button closes it). More detail is in `rusty-popper.log` next to the exe.
4. **Start it at boot (optional).** Right-click `Enable-RustyPopperStartup.ps1` and choose *Run with PowerShell*. It asks for administrator rights. It creates a "Run Rusty Popper" logon task and disables Popper's own "Run Pinup Popper" task, so only one front end starts. If Popper is started from a shortcut in a Startup folder instead (yours, `%AppData%\Microsoft\Windows\Start Menu\Programs\Startup`, or the all-users one), that shortcut is moved into a `disabled-startup` folder next to the script.

### Going back to Popper

Run `Disable-RustyPopperStartup.ps1` the same way. It turns Rusty Popper's logon task off and Popper's back on, and puts back any Popper shortcuts it moved out of the Startup folders. Nothing is deleted, so you can switch again whenever you like. Add `-WhatIf` to either script to see what it would do without changing anything.

## Using it

Rusty Popper uses the buttons you set up in **Popper's controller setup**, so your cabinet works straight away. Keyboard keys work too.

| Popper function | Usually | Keyboard | What it does |
|---|---|---|---|
| Game Prior / Game Next | Flippers | ← / → or Left / Right Shift | Previous / next game |
| Page Prior / Page Next | Magna-saves | ↑ / ↓ or Left / Right Ctrl | Jump to the previous / next letter |
| Game Start | Start | Enter | Launch the game, or open a playlist wheel |
| Game Info/Flyer | Info | I | Show the game's info card (any button closes it) |
| Game Help | | H | Show the game's help card |
| System Menu / Exit Emulators | Exit | Esc | Open the exit menu |
| List Next / List Prior | | P | Jump to the playlist wheels |
| Menu Return | | Backspace | Go back up one playlist level (or close a menu) |
| Home Menu | | | Go back to the Home list |
| | | W | Switch wheel style (Wheel, Cover Flow) |
| | | Q | Quit at once (can be turned off) |

**While a game runs**, Popper's *Exit Emulators* button closes it with the emulator's own close script, just like Popper. If the table is stuck and doesn't close, press Exit again to end it at once instead of waiting 20 seconds. If a game doesn't start at all, the wheel says so for a few seconds.

**Tables started elsewhere** (VPin Studio's launcher or its media recorder, for example): while the table is on screen, Rusty Popper hides its windows and pauses its videos, as if the menu had been closed, so recordings show the table rather than the menu. It comes back when the table closes. In VPin Studio's recorder, use the *Emulator* launch mode; the *Frontend* mode starts Popper's own menu.

**Playlists** work exactly as in Popper's menu. Rusty Popper always starts in Popper's **Home** list, on its first game, and never remembers where you were last time. Home shows its own games (its query or list in Popper's setup), and the playlists inside it sit where the wheel wraps round from the last game to the first, in Popper's order. Press Start on a playlist to open it: you get Popper's **Go Back** wheel, then the playlists inside it, then its games, and the wheel starts on the first game. Go Back, or the **Menu Return** key (Backspace unless Popper's setup binds another), goes up one level and lands on the playlist you came from. Popper's **Home Menu** key, if you bound one, goes straight back to Home. As in Popper, only visible playlists show, and a playlist inside a hidden one stays hidden too. If Home has no games or playlists at all, the wheel shows every game instead of an empty menu.

**Rating stars**: a game's **My Rating** from Popper (1 to 5 stars) shows as copper stars in the top-left corner, across from the playlist name and game counter. Unrated games show no stars. Ratings are set in Popper or VPin Studio; Rusty Popper only shows them.

**The exit menu** has *Back to Games*, *Options*, *Exit Rusty Popper*, *Restart Cabinet* and *Shut Down Cabinet*. It always opens on *Back to Games*, so a stray press can't power anything off.

**Options** (Exit → Options) change things on the spot and save them. A fresh install starts with the arc wheel, attract mode after 3 minutes idle (12 seconds per game), video volume 50, sound effects 30 and game audio 50.

- **Layout ›**, a submenu for how the wheel looks. *Style* picks Wheel (flat logos, arc on) or Cover Flow (turned covers, arc off) and sets the rest to that style's defaults (the row says *(Changed)* once you've changed any of them). *Wheel Size* (60% to 150%), *Position* (Bottom, Left or Right), *Wheels Each Side* (0 to 5), *Wheel Spacing* (50% to 200%) and *Arc* (curve the row round a big wheel off the screen edge) can then be changed one by one. *Reset to Defaults* puts them back to the style's defaults. You always get exactly the number of wheels you set; more than fit will overlap or run off the screen edge. W on a keyboard switches the style, which resets the layout too.
- **Attract Mode ›**, a submenu with attract mode on or off, how long until it starts, how long it stays on each game, and which playlist it shows (Current, or any playlist)
- **Sound ›**, a submenu with video sound, sound effects and game audio, each on or off with its own volume (a volume only shows while its sound is on). Game audio is the game's Popper Audio media (`POPMedia\<emulator>\Audio`), looped once the wheel rests on it for about a second. *Back* in either submenu returns to Options.
- **DOF ›**, a submenu with DOF on or off (off by default; see below) and, while it's on, its **Rate Cap**: the fewest ms between wheel/page pulses, Off or 50 to 500 ms (default 100)
- **Phone Remote** on or off (off by default; see below)
- Install Update / Check for Updates

**DOF (cabinet lights, flashers, shakers and other toys)** is optional and off until you turn it on in Options. Rusty Popper drives DOF the way Popper's menu does, using the **PinUP Menu** table (ROM `pinupmenu`) from the DOF Config Tool, so your existing config works as it is: flashes for wheel and page moves (`E800`, `E801`, `E804`, `E805`), a random effect (`E901` to `E990`) for each game the wheel stops on, DOF handed to the table while a game runs, and everything off when the menu exits. It uses Popper's DOF bridge (`PinUPDOF.DOFLink`) if it's there, otherwise DOF's own COM object (`DirectOutput.ComObject`, registered for 64-bit). If neither is installed, nothing happens. There's no lighting setup in Rusty Popper itself; change effects in the DOF Config Tool.

**Phone remote** is optional and off until you turn it on in Options. **Once it's on, anyone on your network can use it unless you set a PIN**: they can exit games, restart or shut down the cabinet, end pinball processes, change settings and install updates. Set a PIN if your network is shared or has guests on it. It's a small web page on your home network that shows the game being played (or the one on the wheel) with its rating stars, details and play time, has a **Settings** card with everything in Options (except the phone remote's own switch) plus checking for and installing updates, and has *Exit Rusty Popper*, *Restart Cabinet* and *Shut Down Cabinet* buttons. Each button needs a second tap to confirm. A *Pinball Processes* page lists running VPinball, Future Pinball, PinMAME, PinUP Popper/PuP, dmdext, FlexDMD and B2S backglass processes, with a *Kill* button for each (and *Kill All*) for a table that hangs; Rusty Popper then goes back to the wheel. *Real-time Performance*, below the Settings button, shows how busy each CPU core, the GPU (with its 3D and video-decode engines) and each disk are, and how much memory (RAM) is in use, in all and by Rusty Popper, with the CPU and RAM used by each running program from the Pinball Processes list, refreshed every second, the same numbers as Task Manager. The cabinet only reads these while that page is open on a phone. *Exit* is greyed out while a game is running; *Restart* and *Shut down* close the game properly first (its close script and play statistics), then power off. A small QR code in the top-right corner of the wheel, beside the game counter, opens the page. The address is also shown in Options, on the *Phone Remote* row.

- The address is `http://<cabinet's IP>:8642/`. The port stays the same (change it with `port` under `[remote]`). To keep the IP the same too, give the cabinet a fixed address (a DHCP reservation) in your router. Rusty Popper finds its own address, and you can set the one the QR code shows with `address`.
- Run `Allow-RustyPopperRemote.ps1` once (right-click, *Run with PowerShell*) so Windows Firewall lets phones in. Otherwise Windows may ask the first time, and the question can be hidden behind the cabinet's screens.
- Only devices on your local network get an answer, including Tailscale and other VPN addresses in `100.64.0.0/10`. Open it by the IP, by the cabinet's computer name (`http://<computer-name>:8642/`), or by that name with your router's domain (`<computer-name>.fritz.box`, `.lan`, `.home` and so on). Other web sites can't read its answers or send it commands.
- For a PIN, set `pin` (letters and digits) under `[remote]`; the QR code includes it. The PIN keeps housemates and guests out. It isn't encryption: the page is plain HTTP on your home network and the PIN is in its address. **Never forward port 8642 from your router** to reach the remote from the internet.
- If Options shows `localhost` as the address, Rusty Popper couldn't work out its address (a network with no internet route, say): set `address` under `[remote]`.

## Updating

When Rusty Popper starts, it checks GitHub for a newer release. If there is one, a small **UPDATE vX AVAILABLE** note appears in the corner of the wheel.

To install it, go to **Exit → Options → Install Update vX**. Rusty Popper then:

1. downloads the release
2. checks it against the SHA-256 checksum GitHub publishes for it, and refuses it if they don't match
3. replaces the files that changed, all at once, keeping the old ones in `rollback\` (your `rusty-popper.toml` is never touched). Files that are the same as before, like the big `libmpv-2.dll` most of the time, are left alone. If any file can't be replaced, nothing changes.
4. restarts into the new version

If the new version stops with an error during startup, or crashes three starts in a row, the old files are put back and the old version starts again (a start you end yourself, with Exit or a shutdown, doesn't count). Once the new version has run for a minute it counts as good, and the download is cleaned up. `rollback\` keeps the previous version until the next update, so you can also go back by hand by copying its files over. Updates never install during a game.

To turn the startup check off, set `check = false` under `[update]` in `rusty-popper.toml`. To update by hand instead, run the newer `RustyPopper-Setup.exe`, or download the new zip and copy `rusty-popper.exe` (and `libmpv-2.dll`, if it changed) over the old ones, keeping your own `rusty-popper.toml`.

## Settings

`rusty-popper.toml` next to the exe holds your settings. Every setting is optional, and most can be changed in Options instead. A value that can't be read (a typo, a wrong type) is left at its default, and a line that isn't valid TOML costs only its own section; the wheel says what was ignored for a few seconds. If `[remote]` can't be read, the phone remote stays off. `rusty-popper.example.toml` documents them all:

| Section | What's in it |
|---|---|
| `[wheel]` | `style`: `"wheel"` (the default) or `"flow"`; `size` (60 to 150), `position` (`"bottom"`, `"left"`, `"right"`), `side_wheels` (0 to 5), `spacing` (50 to 200), `arc` (true/false), each defaulting to the style's value |
| `[playfield]` | `ui_rotation`: turn the menu to face the player (default: Popper's own setting) |
| `[input]` | Extra joystick buttons, whether buttons need focus, the Q quit key |
| `[launch]` | Extra helper programs to ignore when deciding whether a game is still running |
| `[paths]` | `popper_dir` (found automatically) and `mpv_dll` |
| `[attract]` | `enabled`, `idle_secs`, `interval_secs`, `playlist` |
| `[audio]` | `enabled` and `volume` for the playfield video's sound |
| `[sound]` | Menu sound effects: `enabled`, `volume`, `dir`; game audio: `game_audio`, `game_audio_volume` |
| `[dof]` | `enabled`: DOF for the menu, driving lights, flashers, shakers and other toys (default off); `rate_cap_ms`: Rate Cap, the fewest ms between wheel/page pulses (0 = off, up to 500; default 100) |
| `[remote]` | The phone remote: `enabled` (default off), `port` (8642), and optional `pin` and `address` |
| `[update]` | `check` for updates at startup, and the `repo` they come from |

## What it changes

- **Popper's database:** only play statistics (last played, play count, time played), after plays of 20 seconds or more. The database is backed up to `backups\` next to the exe before the first write of each session, and the newest 10 backups are kept. If that folder can't be written, the backup goes to `RustyPopper-backups` in the Windows temp folder instead.
- **Next to the exe:**
  - `rusty-popper.log`, for troubleshooting
  - `rusty-popper.toml`, when you change Options
  - `last-screen.txt` (where to show an error screen)
  - `update\` while an update downloads (removed once the new version is confirmed), and `rollback\`, which holds the previous version
  - `cache\logos`, wheel logos ready to draw (up to 512 MB; safe to delete)
  - `disabled-startup\`, made by `Enable-RustyPopperStartup.ps1` for the Popper Startup shortcuts it moved aside
- **Windows temp folder:** the filled-in launch scripts (`.bat`) and a copy of the database while it's read. Leftovers from a run that didn't end cleanly are removed at the next start.

Nothing else of Popper's is changed. Rusty Popper notices when the database changes (tables added in Popper's setup or VPin Studio, playlists edited) and picks the changes up without a restart.

## Troubleshooting

- **Nothing happens, or an error screen says it couldn't start:** read `rusty-popper.log` next to the exe. The usual causes are:
  - Popper isn't installed where it looked: set `popper_dir` under `[paths]`.
  - `libmpv-2.dll` isn't next to the exe.
- **A game launches but Rusty Popper doesn't come back:** a helper program from the emulator's folder may still be running. Add it to `ignore_processes` under `[launch]`.
- **Buttons do the wrong thing:** they come from Popper's controller setup, so fix them there (PinUP Popper Setup → Controller Setup). Keyboard keys follow your keyboard layout (AZERTY, QWERTZ...); a key Rusty Popper doesn't know is named in the log.
- **Exit doesn't close a stuck table:** if the emulator runs as administrator, Rusty Popper (a normal program) isn't allowed to end it. See [Known limitations](#known-limitations).
- **The phone remote page doesn't open:** check that `Allow-RustyPopperRemote.ps1` was run, that the phone is on the same network (not a guest network), and, with a VPN on the cabinet, set `address` under `[remote]` to the cabinet's home-network IP.

Still stuck? [Report a bug](https://github.com/bca3244/rusty-popper/issues/new?template=bug_report.yml) with your `rusty-popper.log`. What changed in each version is in the [changelog](CHANGELOG.md).

## Building from source

```
cargo build --release -p rusty-popper
cargo test --workspace
```

Releases are built by the [Release workflow](.github/workflows/release.yml) when a version tag is pushed.

The app is Windows-only and needs Rust stable with the MSVC toolchain. At run time it needs `libmpv-2.dll` from the `mpv-dev-x86_64` build of zhongfly/mpv-winbuild. The DLL is loaded at run time, so building needs no import library. You can point to it with `[paths] mpv_dll`, the `RUSTY_POPPER_MPV` environment variable, or `--mpv PATH`.

Useful command-line options:

```
rusty-popper --list                                  # list the games it found
rusty-popper --dry-run --game "addams family"        # check setup without opening windows
rusty-popper --print-launch --game "addams family"   # show the filled-in launch scripts
rusty-popper --game "addams family" --seconds 60     # start on a game, quit after a minute
rusty-popper --popper D:\PinUPSystem                 # use a specific Popper folder
```

The exe is a windowed program, so a terminal doesn't wait for it. Use `start /wait rusty-popper --list` (cmd) or `rusty-popper --list | Out-Host` (PowerShell), or read `rusty-popper.log`.

### How it's built

- **Windowing / GL:** `winit` and `glutin`, with one borderless window per cabinet screen sharing one GL context
- **Video:** the `libmpv` render API (hardware decode, seamless looping), drawn into textures so videos can slide
- **2D and text:** `femtovg`
- **Database:** `rusqlite`, reading a consistent snapshot of `PUPDatabase.db`
- **Input:** Popper's own key and joystick setup (`PinUPFunctions`), read through winit and winmm
- **Sound:** menu effects mixed on their own thread into a `waveOut` stream; game audio through libmpv
- **DOF:** COM late binding (`IDispatch`) via the `windows` crate
- **Updates:** `ureq` (rustls) against the GitHub releases API, `sha2` to verify, `zip` to unpack
- **Phone remote:** a small built-in HTTP server on its own thread, one embedded page, `qrcodegen` for the QR code, Windows PDH counters for Real-time Performance

## VPX 10.9 Table Migrator (`vpx-migrate.exe`)

A separate desktop tool in the same workspace (`crates/rp-migrate`). It lists Popper's VPX 10.8 tables (the "Visual Pinball X" emulator) and copies or moves the chosen ones into VPX 10.9's folder-per-table layout (`docs\FileLayout.md` in the 10.9 install), each in `<10.9 tables>\<table name>\`. The 10.9 tables folder starts as the one Popper's 10.9 emulator uses and can be changed (the Popper update is only offered for that folder):

| From (10.8 / Popper) | To (10.9 table folder) |
|---|---|
| `Tables\<name>.vpx` and same-name `.vbs`, `.ini`, `.directb2s`, `.pov`... | same names, folder root |
| `VPinMAME
oms\<rom>.zip`, `nvram\<rom>.nv`, `cfg\<rom>.cfg`, `hi\<rom>.hi` | `pinmame
oms\`, `nvram\`, `cfg\`, `hi\` (optional: with no `pinmame\` folder 10.9 uses Visual PinMAME's own folders) |
| `VPinMAMEltsound\<rom>\` | `altsound\<rom>\` |
| `VPinMAMEltcolor\<rom>\` | `serum\<rom>\` (.cRZ/.cROMc) or `vni\<rom>\` (.vni/.pal/.pac) |
| `PinUPSystem\PUPVideos\<pack>\` | `pupvideos\<pack>\` |
| `VisualPinball\Music\<folder>\` | `music\<folder>\` |
| `Tables\<Name>.UltraDMD` / `.FlexDMD` folders | folder root |
| `POPMedia\Visual Pinball X\<screen>\<game>.*` | `medias\(<type>) <name>.*` with type Playfield, Backglass, DMD, FullDMD, Topper, Wheel, GameInfo, GameHelp, Loading, Audio or AudioLaunch (Popper's Menu screen is the FullDMD) |
| Popper metadata and play stats | `<name>.info` (Info + User; VPX keeps its own VPX block) |

The ROM, PUP pack, music and DMD folders are found from Popper's ROM field and the string literals in the table script (the `.vbs` override if there is one, else the script inside the `.vpx`).

- **Copy** leaves the 10.8 install alone. It can also add the game to Popper's 10.9 emulator ("Visual Pinball X2").
- **Move** copies, checks every file byte for byte, repoints the Popper game to 10.9 (so it keeps its stats and playlists, with its Popper media moved to the X2 folder), and only then sends the table's own 10.8 files (`.vpx` and its same-name companions) to the Recycle Bin. ROMs, NVRAM, PUP packs, music and DMD folders may be shared, so they are copied and never removed.
- If a table's 10.9 folder exists it is skipped, unless you pick "add missing files" or "overwrite" (replaced files go to the Recycle Bin).
- The live Popper DB is backed up with `VACUUM INTO` to `C:Pinball\RustyPopperackups` before any change, and each run (dry runs too) writes a log there.
- **B2S FullDMD fix** (on by default): for a backglass with FullDMD art, the 10.9 copies get `[ScoreView] Priority.B2S = 1` in the table `.ini` (B2S over Nixie) and `<Displays><DMD Target="ScoreView" X Y W H/>` in the `.directb2s`. The position is DmdDevice.ini's virtual DMD for the ROM (else `[virtualdmd]`, else Popper's DMD screen), relative to the FullDMD screen in PinUpPlayer.ini and scaled to the art, since 10.9 ignores DmdDevice.ini.
- **Convert .pac colorization** (on by default): 10.9's VNI plugin (libvni) loads `.pal`/`.vni` only. A PIN2DMD `.pac` is a container of those two files (gzip, AES-128-CBC with the published `vni.key`, bit-reversed words in v2), so the 10.9 copy's `vni\<rom>\` gets `pin2dmd.pal` and `pin2dmd.vni` decoded from it, using the `vni.key` in your own DmdDevice.ini (read at run time, never stored). The `.pac` is kept. `vpx-migrate.exe --convert-pac <folder>` does the same for one folder.
- `vpx-migrate.exe --report <file> [<db>]` writes every table's plan to a text file without changing anything.

```
crates/
  rp-migrate/ binary: vpx-migrate (VPX 10.9 Table Migrator)
  rp-app/     binary: rusty-popper
    main.rs       startup, arguments, the event loop
    render.rs     windows, GL, players, drawing a frame of the menu
    menu.rs       what the buttons do: browsing, playlists, cards, exit/options, attract mode
    input.rs      keyboard and joystick, mapped from Popper's controller setup
    session.rs    a game session: launch, the Launching/Exiting screens, the exit button
    reload.rs     following database changes, keeping the keyboard focus
    library.rs    games and playlists as read from Popper
    wheel.rs      the wheel layout (row of wheels, both styles' looks), info text and menus
    video.rs      offscreen video targets and the cover-flow slide
    mpv.rs        minimal libmpv binding, loaded at run time
    assets.rs     background loading of wheel logos
    discover.rs   finding Popper
    settings.rs   rusty-popper.toml
    overlay.rs    Game Info / Help cards
    sfx.rs        menu sounds
    gameaudio.rs  game audio on the wheel
    dof.rs        optional DOF output
    errscreen.rs  the full-screen "couldn't start" notice
    updater.rs    update check, install and rollback
    remote.rs     the optional phone remote (web page, QR code)
    sysload.rs    CPU, GPU and disk load for the phone remote (Windows counters)
    win.rs, logging.rs  Win32 helpers, rusty-popper.log
  rp-db/      PUPDatabase.db access
  rp-config/  PinUpPlayer.ini and POPMedia path resolution
  rp-launch/  emulator launch/post scripts, process tracking
```

Rusty Popper is not affiliated with or endorsed by nailbuster / PinUP Popper. It was written with a lot of help from an AI assistant (Claude).

Contributions are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem privately, see [SECURITY.md](SECURITY.md).

## License

Rusty Popper's own code is dual-licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

### Bundled software

The releases also include:

- **`libmpv-2.dll`**, the [mpv](https://mpv.io/) video player library (mpv v0.42.0-200-g7f505de18, the `mpv-dev-x86_64` build from [zhongfly/mpv-winbuild](https://github.com/zhongfly/mpv-winbuild), made with [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake)). It is a GPL build (it includes FFmpeg, x264, x265, rubberband and more), licensed under the [GNU GPL, version 2 or later](licenses/COPYING-GPL-2.0.txt). Where libmpv is concerned, the download as a whole is distributed under those GPL terms. Where to get its source, and a written offer for it, are in [`LIBMPV-SOURCE.txt`](licenses/LIBMPV-SOURCE.txt), which ships next to the DLL.
- **The Rust crates** built into `rusty-popper.exe` (MIT, Apache-2.0, BSD, ISC, Zlib and similar licences) and SQLite (public domain). Their licence texts are in `THIRD-PARTY-NOTICES.html`, generated with [cargo-about](https://github.com/EmbarkStudios/cargo-about) for each release.
