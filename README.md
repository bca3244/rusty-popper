# Rusty Popper

A fast, sleek alternate front end for [PinUP Popper](https://www.nailbuster.com/wikipinup/) on virtual pinball cabinets, written in Rust.

Rusty Popper replaces **PinUpMenu.exe** only. Everything else stays as Popper set it up: your tables, media, playlists, button setup, emulator launch scripts, PinUP Player, B2S and DOF. You can switch back to Popper at any time.

It also runs without Popper, as a front end for **Visual Pinball X 10.9** on its own, or shows VPX 10.9's tables beside Popper's (see [Visual Pinball X 10.9](#visual-pinball-x-109)).

https://github.com/user-attachments/assets/4efe295f-fe16-4aba-af7f-79a80fd171b3

## Features

- **Adjustable wheel layout:** pick a style (Wheel, flat logos on a curved row, or Cover Flow, turned covers with sliding videos), then change the wheel size, its position (bottom, left or right), how many wheels show each side, the spacing and whether the row curves, to build whatever look you like. All in Options → Layout.
- **Every cabinet screen:** playfield, backglass, DMD, FullDMD and topper all follow the selected game, using Popper's own screen layout and playfield rotation.
- **Launches through Popper's scripts:** each emulator's launch and close scripts from Popper's setup run as they are, with Popper's tokens filled in (`[STARTDIR]`, `[DIREMU]`, `[DIRGAME]`, `[DIRROM]`, `[GAMEFULLNAME]`, `[GAMENAME]`, `[GAMEEXT]`, `[GAMEPATH]`, `[GAMEFILE]`, `[ROM]`, `[ALTEXE]`, `[ALTMODE]`, `[CUSTOM1]` to `[CUSTOM3]`, `[RECMODE]`; any other token is left as it is and noted in the log). Popper's Global Config startup and close scripts run when Rusty Popper starts and quits. "Launching" and "Exiting" screens mean the desktop never shows.
- **Popper's playlists, exactly as Popper shows them:** it starts in your Home list, and playlists, Go Back and nesting work the same way.
- **Jump by letter** on the magna-saves, **Game Info / Help cards**, **attract mode**, **menu sounds** from Popper's own sound set, and each game's **Audio media** once the wheel rests on it.
- **DOF (optional):** cabinet lights, flashers and shakers react to the menu, using your existing DOF config for Popper's menu.
- **Works alongside VPin Studio:** hides and pauses while a table started elsewhere is on screen, so media recordings stay clean.
- **Phone remote (optional):** scan the QR code in the corner of the wheel and your phone becomes a remote for the cabinet (see [Phone remote](#phone-remote)):
  - **Play from your phone:** flipper, magna-save and Start buttons to browse the wheel and start tables, and flippers, Start, Launch Ball, Coin, Pause and Exit Table in a game.
  - **Live Screens:** live pictures of every cabinet screen.
  - **Table Options (F12):** change a VPX table's F12 options without opening F12.
  - **Table Sound & Volume:** set each VPX table's own volumes, with a decibel meter to get your tables equally loud.
  - **ROM Service Menu:** work the game's own coin-door menu (free play, difficulty and so on) from your phone, with a live picture of it.
  - **Playfield Size & Position:** drag two lines on a picture of a VPX table to fit it to your playfield screen.
  - **Performance & Processes:** watch CPU, GPU, memory and disk load, and kill a hung table.
  - **The cabinet itself:** change settings, install updates, exit Rusty Popper, restart or shut down.
- **Visual Pinball X 10.9 on its own (optional):** without Popper, its tables A-Z with the media in each table's `medias` folder and the buttons from VPX's own setup; with Popper, as a "VPX 10.9" playlist on Home.
- **Play statistics** written back to Popper, so "Most Played" keeps working.
- **Updates itself:** it tells you when a new release is out and installs it from the Options menu, and goes back to the previous version if the new one won't start.

## Requirements

- Windows 10 or 11, 64-bit
- PinUP Popper installed and working (Rusty Popper reads its database and media), or Visual Pinball X 10.9
- A graphics card with OpenGL 3.3 or newer

## First run

- **Close PinUP Popper's menu first.** Rusty Popper won't start while `PinUpMenu.exe` is running (it says so on screen), because two menus would fight over the screens and buttons. Setup doesn't offer to start it while Popper's menu is open either.
- **To leave**, press Exit (or Esc), Start, Start, or press Q to quit at once.
- **On a desktop PC** rather than a cabinet, the menu takes the keyboard focus back whenever another window gets it, by design, so a cabinet never ends up stuck behind a window. Quit it to use the desktop.
- **Windows may warn about it.** Rusty Popper isn't code-signed, and it updates itself, ends hung table processes and (if you turn the phone remote on) opens a network port, so SmartScreen or an antivirus may question the installer or the exe. The release files are built by GitHub Actions straight from this repository. You can check that a download came from there: see [Checking a download](#checking-a-download-optional).

### Tested with

PinUP Popper on a three-screen cabinet (a rotated 4K playfield, plus a 1080p backglass and FullDMD) with Visual Pinball X and Future Pinball. Other screen layouts and emulators should work the same way, since Rusty Popper uses Popper's own setup for them; if something doesn't, please [report it](https://github.com/bca3244/rusty-popper/issues/new?template=bug_report.yml).

### Known limitations

- **Emulators set to run as administrator:** Rusty Popper runs as a normal user, so Windows won't let it end such a program or take the focus back from it. Set the emulator not to run as administrator if you need *Exit* to close a stuck table. The log says so when this happens.
- **Fonts:** game titles in scripts other than Latin (Japanese, Chinese, Korean...) use the fonts Windows has installed for them.

## Installation

### With the installer (easiest)

1. **Download** [`RustyPopper-Setup.exe`](https://github.com/bca3244/rusty-popper/releases/latest/download/RustyPopper-Setup.exe) from the latest release and run it. It isn't code-signed, so Windows SmartScreen may say it "protected your PC": choose **More info → Run anyway**.
2. **Pick which tables to show:** PinUP Popper's and Visual Pinball X 10.9's (10.9's as a "VPX 10.9" playlist on Popper's Home), Popper's only, or VPX 10.9's only. Setup picks the choice that fits what it found.
3. **Check the folders.** Setup finds Popper the same way Rusty Popper does (the default `C:\vPinball\PinUPSystem`, then where Windows has PinUpPlayer registered, then the usual folders on every drive), and VPX 10.9 and its tables folder from VPX's own settings or a search of the drives, and shows what it found. Change them if they're wrong. They're saved under `[paths]` in `rusty-popper.toml`.
4. **Check the install folder.** It defaults to a `RustyPopper` folder beside `PinUPSystem`, for example `C:\vPinball\RustyPopper` (beside VPX 10.9's folder when there's no Popper).
5. **Pick the extras:** a desktop shortcut (on by default) and *Start Rusty Popper at boot instead of PinUP Popper* (off by default; it runs `Enable-RustyPopperStartup.ps1` for you, which asks for administrator rights).

Setup also adds a Start menu entry and an uninstaller under *Settings → Apps*. It installs for your Windows account only and doesn't need administrator rights itself.

**Upgrading:** run a newer `RustyPopper-Setup.exe` over the old install. It closes Rusty Popper if it's running, replaces the program files and keeps your `rusty-popper.toml`. If Setup finds VPX 10.9 and your settings don't say yet whether to use it, it asks about it (once). It also works over a copy you unzipped by hand, as long as you point it at the same folder. The in-app updater ([Updating](#updating)) keeps working as well, whichever way you installed.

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

### Checking a download (optional)

Every release file since v0.4.16 (the zip, `RustyPopper-Setup.exe`, and the `rusty-popper.exe` inside the zip) has a signed [build provenance attestation](https://github.com/bca3244/rusty-popper/attestations) showing it was built by this repository's Release workflow from the tagged commit. With the [GitHub CLI](https://cli.github.com/) installed:

```
gh attestation verify RustyPopper-Setup.exe --repo bca3244/rusty-popper
```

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

**The exit menu** works like PinUP Popper's. It has *Exit Rusty Popper*, *Shut Down Cabinet*, *Restart Cabinet*, *Options* and *Back to Games*, and always opens on *Exit Rusty Popper*. Exit, Shut Down and Restart each ask again: Start a second time to go ahead, or pick *Back* to return to the games. So **Exit, Start, Start** leaves Rusty Popper, from the wheel or from attract mode. Pressing Exit again while the menu is open never closes it; it puts the highlight back on *Exit Rusty Popper*.

**Options** (Exit → Options) change things on the spot and save them. A fresh install starts with the Wheel style, attract mode after 3 minutes idle (12 seconds per game), video volume 50, sound effects 30 and game audio 50.

- **Layout ›**, a submenu for how the wheel looks. *Style* picks Wheel (flat logos, arc on) or Cover Flow (turned covers, arc off) and sets the rest to that style's defaults (the row says *(Changed)* once you've changed any of them). *Wheel Size* (60% to 150%), *Position* (Bottom, Left or Right), *Wheels Each Side* (0 to 5), *Wheel Spacing* (50% to 200%) and *Arc* (curve the row round a big wheel off the screen edge) can then be changed one by one. *Reset to Defaults* puts them back to the style's defaults. You always get exactly the number of wheels you set; more than fit will overlap or run off the screen edge. W on a keyboard switches the style, which resets the layout too.
- **Attract Mode ›**, a submenu with attract mode on or off, how long until it starts, how long it stays on each game, and which playlist it shows (Current, or any playlist)
- **Sound ›**, a submenu with video sound, sound effects and game audio, each on or off with its own volume (a volume only shows while its sound is on). Game audio is the game's Popper Audio media (`POPMedia\<emulator>\Audio`), looped once the wheel rests on it for about a second. *Back* in either submenu returns to Options.
- **DOF ›**, a submenu with DOF on or off (off by default; see below) and, while it's on, its **Rate Cap**: the fewest ms between wheel/page pulses, Off or 50 to 500 ms (default 100)
- **Phone Remote ›**, a submenu with the phone remote on or off (off by default; see below) and, while it's on, its address and **Show Web QR Code** (on by default), which hides the QR code on the wheel while the remote keeps running
- **Update Icon** on or off (on by default): the copper update icon at the top of the wheel when a new release is out (see Updating)
- Install Update / Check for Updates

**DOF (cabinet lights, flashers, shakers and other toys)** is optional and off until you turn it on in Options. Rusty Popper drives DOF the way Popper's menu does, using the **PinUP Menu** table (ROM `pinupmenu`) from the DOF Config Tool, so your existing config works as it is: flashes for wheel and page moves (`E800`, `E801`, `E804`, `E805`), a random effect (`E901` to `E990`) for each game the wheel stops on, DOF handed to the table while a game runs, and everything off when the menu exits. It uses Popper's DOF bridge (`PinUPDOF.DOFLink`) if it's there, otherwise DOF's own COM object (`DirectOutput.ComObject`, registered for 64-bit). If neither is installed, nothing happens. There's no lighting setup in Rusty Popper itself; change effects in the DOF Config Tool.

### Phone remote

The phone remote is a small web page for your phone, served by the cabinet on your home network. It's optional and off until you turn it on in **Options → Phone Remote**.

**Once it's on, anyone on your network can use it unless you set a PIN** (see [Address, PIN and firewall](#address-pin-and-firewall)): they can start and exit games, browse the wheel, restart or shut down the cabinet, end pinball processes, change settings and install updates. Set a PIN if your network is shared or has guests on it.

To open it, scan the small QR code in the top-right corner of the wheel, beside the game counter, or type the address shown in Options → Phone Remote. *Show Web QR Code* there (or the same switch in the phone's Rusty Popper Settings) hides the code if you'd rather not see it; bookmark the page first.

#### Main page

- **The game** being played, or the one on the wheel, with its rating stars, details and play time.
- **Buttons to press:** [Cabinet Buttons](#cabinet-buttons-on-the-wheel) on the wheel, or [Table Buttons](#table-buttons-in-a-game) in a game.
- **The other pages**, each described below. The three table pages show only for the tables they work with.
- ***Exit Rusty Popper*, *Restart Cabinet* and *Shut Down Cabinet*.** Exit is greyed out while a game is running. Restart and Shut Down close the game properly first (its close script and play statistics).

Those last three need a second tap to confirm, as does anything else that ends a game. A button that works on the first tap flashes to show it was pressed, and gets a check mark once the cabinet has done it (or a red mark if it couldn't).

#### Cabinet Buttons (on the wheel)

Pictures of the flippers, the magna-saves (magnets) and Start act exactly like the cabinet's own: browse the wheel, jump a letter at a time, launch the highlighted table, wake attract mode, and move through and pick from menus such as the exit menu and Options. They can start a game from anywhere on your Wi-Fi, which is one more reason to consider a PIN.

#### Table Buttons (in a game)

For when you're standing away from the cabinet. They press that button in the table:

- ***Start*, *Launch Ball*, *Coin* and *Pause*** work on the first tap.
- ***Left Flipper* and *Right Flipper*** hold the table's flippers up for as long as your finger is on them. Wi-Fi adds a little lag, so they're fine for trapping and passing the ball but not for precise shots. If the phone drops off the network mid-press, the flipper lets go by itself within a second.
- ***Exit Table*** (tap twice) presses the cabinet's Exit button: the table closes normally and saves its scores, as with the real button. Pressing it again a few seconds later ends a table that won't close. For a table that's hung, there's *Kill* on [Performance & Processes](#performance--processes).

They press keys in the table's window. VPX 10.9's own tables get the keys from VPX's input setup; other tables get Visual Pinball's standard keys (1, Enter, 5 and P, and left and right Shift for the flippers). A table set up with other keys won't see them, and when VPX 10.9 maps a button to a joystick button only, the phone says so instead of pressing it.

#### Live Screens

A picture of each cabinet screen (Playfield first, then Topper, Backglass, DMD, Full DMD) about once a second, on the wheel and in a game, each turned to face someone standing at the cabinet. *Download* on each saves that screen at full resolution.

The flippers, magna-saves and Start sit see-through over the edges of the Playfield picture, about where the cabinet has them, so you can watch what they do. In a game it's the flippers and Start, with the other Table Buttons below the picture. If the picture isn't upright, all the buttons sit below it.

The cabinet captures the screens only while this page is open and the phone is awake. That may slow a game down a little, so close the page when you're done.

Windows turns the cabinet's own screens off during a Remote Desktop session, so there are no pictures then and the page says so. Close Remote Desktop and sign in at the cabinet to get them back.

#### Performance & Processes

- **How busy the cabinet is:** each CPU core, the GPU (with its temperature and its 3D and video-decode engines), each disk, and the memory (RAM) in use, in all and by Rusty Popper. They're the same numbers as Task Manager, refreshed every second, and the cabinet reads them only while this page is open on a phone.
- **Kill a hung table:** the CPU card lists each running VPinball, Future Pinball, PinMAME, PinUP Popper/PuP, dmdext, FlexDMD and B2S backglass process with its CPU, RAM and a *Kill* button (and *Kill All*). Kill first asks the program to close normally, so tables can save their scores, and forces it only if it's still running 10 seconds later. Rusty Popper then goes back to the wheel.

#### Rusty Popper Settings

Everything in Options (except the phone remote's own switch), plus checking for and installing updates and a *What's New* page with each version's notes. After an update, the page reloads itself so new settings show up.

#### Table Options (F12)

*For VPX 10.9's `.vpx` tables, and the VPX 10.8.0 and 10.9 ones Popper runs, on the wheel or running.*

Change the options a table's script puts in VPX's F12 menu, such as its color grade, toys or difficulty, from your phone. Those about sound are on [Table Sound & Volume](#table-sound--volume).

- ***Save*** puts them in that table's own `.ini`, and the table uses them from its next start. If it's running, *Restart Table* is there, and the phone shows *Restart the table to see your changes* until you do.
- ***Undo Last Save*** puts the options it changed back. Every Save first copies the `.ini` to `backups\table-options`.
- **Moving between tables:** with no table running, *‹* and *›* beside the table's name go to the nearest table on the wheel that has options, and tapping the name lists them all. The cabinet's wheel follows along, and unsaved changes need a second tap to leave behind.

The list is read from the script without running it, so options made up while the table runs, such as DIP switches, stay in F12, and so do VR-only ones.

#### Table Sound & Volume

*For the same tables as Table Options (F12).*

- **Decibel meter**, using the phone's microphone: how loud it is now, and the minimum, average and peak since you started it, which stay on screen after you stop it. It's approximate, since phones differ, but good for getting tables equally loud, and you can adjust it to match a real meter. It needs the page's [secure address](#address-pin-and-firewall).
- **ROM Volume**, while a table runs whose ROM has a volume of its own: the buttons from inside a real machine's coin door, which open and work the game's menu, with a live picture of the screen it's on (*Screen Shown* picks another, and is remembered for the table). How it's done differs by maker, so the page says how. Most games only let you change it between games (Bally / Williams manuals don't have that limit). It's heard at once, and kept by the game itself: *Save* and *Undo Last Save* have nothing to do with it, and on 10.8 tables with the same ROM share it. Bally / Williams from 1990 on, Sega, Stern from 1999 on, Capcom and VPMU's games have one; older ones have a knob, which isn't emulated. For the rest of the game's settings there's [ROM Service Menu](#rom-service-menu).
- **Table Volumes**, the ones VPX has for that table: *Backglass* (music, callouts and the game itself), *Playfield* (mechanical sounds) and, in 10.9 with a haptic sound device set up in VPX, *Shaker / Exciters*. In 10.8, *Music Files* takes the place of *Backglass*, on tables whose script plays some.
- **Game**, on 10.8 tables that run a ROM: its music, speech and effects, which come from Visual PinMAME there. This is Visual PinMAME's own volume for the ROM, in decibels, so tables with the same ROM share it. It shows once the ROM has run on the cabinet.
- **Backglass Sources**, on 10.9 tables: how loud each thing that plays on the backglass is within the *Backglass* volume, from 0 to 200% (100% leaves it as it is). That's the game itself (PinMAME or VPMU), a sound pack (AltSound), a PuP pack beside the table, the backglass file's own sounds and music a table plays through Windows Media Player, and only the ones the table has are shown. They're the *Audio Source Levels* of VPX's F12 menu.
- **Sound Pack Follows ROM Volume**, only on tables whose sound pack (AltSound) is set to ignore *ROM Volume*, as many are: turn it on and *ROM Volume* works for the pack too. It's for Bally / Williams from 1990 on and Sega / Stern Whitestar games, as AltSound can't do it for others. Some packs can go quiet at the wrong times with it on; then turn it off again. In 10.8 it needs the pack to be switched on in Visual PinMAME.
- **Table's Own Sounds:** the options about sound from the table's F12 menu (its own volumes, music, callouts and the like, picked by the words in their names).

With no table running, the table's name lists the VPX tables on the wheel, and picking one turns the wheel to it. Unsaved changes need a second pick to leave behind.

Under each volume it says what it's from, such as VPX, Visual PinMAME or VPMU.

*Save* puts them in the table's own `.ini` (*Game* goes in Visual PinMAME's settings, and *Sound Pack Follows ROM Volume* in the pack's `altsound.ini`, for every table that uses the pack), so other tables and VPX's own settings stay as they are. As on Table Options (F12), the table uses them from its next start or *Restart Table*. *Undo Last Save* steps back; every Save first copies the `.ini` to `backups\sound`.

#### ROM Service Menu

*For the tables that have ROM Volume: Bally / Williams from 1990 on, Sega, Stern from 1999 on, Capcom and VPMU's games. Other tables don't show the button.*

The whole menu inside a real machine's coin door, with the settings the game keeps itself: free play, balls per game, difficulty and so on. Tap *Start Table*, and the page shows a live picture of the screen the menu is on (*Screen Shown* picks another), with the maker's buttons below it and how to use them. Most games only open their menu between games.

- **Switching tables:** with none running, the table's name lists the tables on the wheel that have such a menu, and picking one turns the wheel to it. During a game, *Restart Table* and *Exit Table* (tap twice) are there.
- **There's no undo.** The game saves each change itself, and its menu can also reset everything to factory settings and clear the high scores.
- **In VPX 10.8, tables with the same ROM share these settings.** Some changes only count after a restart of the table.
- **Close the coin door when you're done,** on games that have the *Coin Door* button: while it's open the flippers may not work.

#### Playfield Size & Position

*For the same tables as Table Options (F12). It needs VPX's Cabinet view, with Cabinet Autofit off (in 10.9).*

Sets how much of the table your playfield screen shows, to cut off an ugly edge or to see every inch:

1. **Start the table.** With none running, the page offers *Start Table* and *Start 10% Smaller* for the one on the wheel. Its picture then refreshes every 5 seconds, and holds still while you drag a line.
2. **Move the two lines**, one at the top and one at the bottom, to where the screen should end. Drag them on the picture, or use the sliders under it. You can stretch the table sideways too, and the picture shows how that looks.
3. **Tap *Apply*, then *Restart Table*.** Rusty Popper works out VPX's scale and vertical offset and saves them in that table's own `.ini`. The very top can land a little off, since a picture doesn't show how high the parts there are; a second round after the restart fixes that.

- ***Undo Last Apply*** steps back. Every Apply first copies the `.ini` to `backups\table-views`.
- **If the table already runs past the screen's edges,** *Shrink 10% & Restart* starts it smaller for one run so you can see what's beyond them. Without an Apply, your own view comes back when the table closes.
- **Tables with VPX's older kind of view** (made before 10.8, and never saved in F12) can't be adjusted as they are. *Start with a Standard View* starts one with an ordinary cabinet view for one run, and Apply keeps that. Without an Apply, the table's own view comes back.
- **Switching tables:** the table's name lists the VPX tables on the wheel. With none running, picking one turns the wheel to it. During a game, *Exit & Start* (tap twice) closes that table and starts the one you picked, and *Exit Table* (tap twice) just closes it, and the page goes back to the list and *Start Table*.

The cabinet takes these pictures only while the page is open and the phone is awake.

#### Address, PIN and firewall

- The address is `http://<cabinet's IP>:8642/`. The port stays the same (change it with `port` under `[remote]`). To keep the IP the same too, give the cabinet a fixed address (a DHCP reservation) in your router. Rusty Popper finds its own address, and you can set the one the QR code shows with `address`.
- Run `Allow-RustyPopperRemote.ps1` once (right-click, *Run with PowerShell*) so Windows Firewall lets phones in on Private and Domain networks (not Public ones). If you ran it before v0.4.14, run it again to update its rule. Otherwise Windows may ask the first time, and the question can be hidden behind the cabinet's screens.
- Only devices on your local network get an answer, including Tailscale and other VPN addresses in `100.64.0.0/10` when they reach the cabinet on its own VPN address in that range (not when your internet provider's carrier-grade NAT uses the same range). Open it by the IP, by the cabinet's computer name (`http://<computer-name>:8642/`), or by that name with your router's domain (`<computer-name>.fritz.box`, `.lan`, `.home` and so on). Other web sites can't read its answers or send it commands.
- For a PIN, set `pin` (letters and digits) under `[remote]`; the QR code includes it. The PIN keeps housemates and guests out. It isn't encryption: the page is plain HTTP on your home network (unless you use its secure address, below) and the PIN is in its address. **Never forward port 8642 from your router** to reach the remote from the internet.
- The decibel meter needs the page's secure address, `https://<cabinet's IP>:8642/` (same port), because phones only let secure pages use the microphone; the meter has a button that goes there. The cabinet makes its own certificate (kept in `remote-certificate\` next to the exe), so the phone warns once that it doesn't know it: on iPhone tap *Show Details*, then *visit this website*; on Android *Advanced*, then *Proceed*. The sound is measured on the phone and never sent anywhere.
- If Options shows `localhost` as the address, Rusty Popper couldn't work out its address (a network with no internet route, say): set `address` under `[remote]`.

## Visual Pinball X 10.9

Rusty Popper can show the tables of Visual Pinball X 10.9 (Beta 2 or later, `VPinballX_BGFX64.exe`), with or without Popper. `source` under `[paths]` picks where the tables come from: `"auto"` (the default) shows whatever it finds, `"popper"`, `"vpx"` or `"both"`.

- **Finding it:** VPX 10.9's folder is found by itself (a folder with a `VPinballX*.exe` and VPX's `assets\frontend` folder, or "10.9" in its name, at the top two folder levels of any drive). The tables are in the folders VPX's own front end scans (`TableFolders` in `%APPDATA%\VPinballX\10.9\VPinballX.ini`), else in a `Tables` folder inside VPX's. If either can't be found and VPX 10.9 is what you use, Rusty Popper asks with a folder picker and remembers the answer as `vpx_dir` / `vpx_tables` under `[paths]`.
- **The tables:** every `.vpx` in those folders, and every VPZ table pack (a `.vpz` file, or a folder holding a pack's `manifest.json` and `table.json`), A-Z, with a leading "The", "A" or "An" set aside as VPX's own front end does ("The Addams Family" sits under A, and the magna-saves jump that way too). Title, manufacturer, year, rating and tags come from the table's `.info` file, else from its name ("Fish Tales (Williams 1992)"). Media come from the table's `medias` folder as VPX names them: `(Wheel) <name>.png`, `(Playfield)`, `(Backglass)`, `(ScoreView)` (or Popper's `(FullDMD)`), `(DMD)`, `(Topper)`, `(GameInfo)`, `(GameHelp)`, `(Loading)` and `(Audio)`, where `<name>` is the table file's or its folder's name. Tables added or removed show up on the wheel after the next game, or within about half a minute while it's idle (for a table up to two folders inside a table folder; deeper ones after the next game).
- **Without Popper:** the screens are the ones VPX uses (playfield, backglass, score view for the `(ScoreView)` or `(FullDMD)` media, topper), and the buttons come from VPX's input setup: flippers move the wheel, magna-saves jump by letter, Start (or Launch Ball) plays, and Exit opens the menu. While a table runs, VPX's own Exit button closes it.
- **With Popper:** Popper's Home stays exactly as Popper shows it, with one more playlist, "VPX 10.9", holding the 10.9 tables A-Z. Popper's button setup and screens are used, and its Exit button closes a 10.9 table too.
- **Launching:** `<VPinballX exe> -Play "<table>"`. VPX keeps its own play statistics (in the table's `.info`), so 10.9 plays aren't written to Popper's database.
- **VPin Studio:** if its server is running on the cabinet (on its usual port, 8089), Rusty Popper tells it when a 10.9 table starts and ends, as Popper's own launch scripts do, so its pause menu, highscore cards and score sync work for these tables too.
- **When a table won't start:** if a 10.9 table closes within half a minute of launching (or never comes up) and VPX's log (`vpinball.log`, beside its settings) recorded an error, such as a script error, the wheel says which for a few seconds ("Couldn't start AC/DC" and, below it, "Runtime error on line 1019 …"), and the phone remote shows it under the game for two minutes. Errors VPX logs at every start (a missing `ledcontrol.vbs`, say) are left out.

## Updating

When Rusty Popper starts, it checks GitHub for a newer release. If there is one, a small copper **update icon** (a ring with a down arrow, like the RP monogram) appears at the top centre of the wheel, level with the rating stars, glowing up and down slowly. It never flashes, and it's hidden in attract mode and while a game runs. Turn it off with **Options → Update Icon** (or on the phone remote's Settings) if you'd rather not see it; the Options update row still says when there's one. While an update downloads, the corner shows its progress.

To install it, go to **Exit → Options → Install Update vX**. A **What's New** card first lists what the new version (and any you skipped) brings; pick *Install Update vX* there, or *Back*. Rusty Popper then:

1. downloads the release
2. checks it against the SHA-256 checksum GitHub publishes for it, and refuses it if they don't match
3. replaces the files that changed, all at once, keeping the old ones in `rollback\` (your `rusty-popper.toml` is never touched). Files that are the same as before, like the big `libmpv-2.dll` most of the time, are left alone. If any file can't be replaced, nothing changes.
4. restarts into the new version

To see what changed in each version, open the phone remote's **Rusty Popper Settings → What's New**: it shows the update on offer (if there is one), then the installed version and the ones before it. Every version's notes are also on the [releases page](https://github.com/bca3244/rusty-popper/releases) and in [CHANGELOG.md](CHANGELOG.md).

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
| `[paths]` | `source` (`"auto"`, `"popper"`, `"vpx"` or `"both"`), `popper_dir`, `vpx_dir` and `vpx_tables` (found automatically), and `mpv_dll` |
| `[attract]` | `enabled`, `idle_secs`, `interval_secs`, `playlist` |
| `[audio]` | `enabled` and `volume` for the playfield video's sound |
| `[sound]` | Menu sound effects: `enabled`, `volume`, `dir`; game audio: `game_audio`, `game_audio_volume` |
| `[dof]` | `enabled`: DOF for the menu, driving lights, flashers, shakers and other toys (default off); `rate_cap_ms`: Rate Cap, the fewest ms between wheel/page pulses (0 = off, up to 500; default 100) |
| `[remote]` | The phone remote: `enabled` (default off), `port` (8642), `show_qr` (default on), and optional `pin` and `address` |
| `[update]` | `check` for updates at startup, and the `repo` they come from |

## What it changes

- **Popper's database:** only play statistics (last played, play count, time played), after plays of 20 seconds or more. The database is backed up to `backups\` next to the exe before the first write of each session, and the newest 10 backups are kept. If that folder can't be written, the backup goes to `RustyPopper-backups` in the Windows temp folder instead.
- **Next to the exe:**
  - `rusty-popper.log`, for troubleshooting
  - `rusty-popper.toml`, when you change Options
  - `last-screen.txt` (where to show an error screen)
  - `update\` while an update downloads (removed once the new version is confirmed), and `rollback\`, which holds the previous version
  - `remote-certificate\`, the phone remote's own certificate for its secure address, made when a phone first uses that (safe to delete; phones then ask again)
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
- **The phone remote page doesn't open:** check that `Allow-RustyPopperRemote.ps1` was run, that Windows treats the cabinet's network as *Private* (the firewall rule doesn't open the remote on *Public* networks), that the phone is on the same network (not a guest network), and, with a VPN on the cabinet, set `address` under `[remote]` to the cabinet's home-network IP.

Still stuck? [Report a bug](https://github.com/bca3244/rusty-popper/issues/new?template=bug_report.yml) with your `rusty-popper.log`. What changed in each version is in the [changelog](CHANGELOG.md).

## Building from source

```
cargo build --release -p rusty-popper
cargo test --workspace
```

Releases are built by the [Release workflow](.github/workflows/release.yml) for a version tag, pushed or given when it is run by hand, and publish the zip, the installer and the release notes from CHANGELOG.md.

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
- **Phone remote:** a small built-in HTTP server on its own thread, one embedded page, `qrcodegen` for the QR code, Windows PDH counters for Performance & Processes, DXGI Desktop Duplication for Live Screens

```
crates/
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
    studio.rs     tells VPin Studio when a VPX 10.9 table starts and ends
    errscreen.rs  the full-screen "couldn't start" notice
    updater.rs    update check, install and rollback
    news.rs       release notes for the What's New card and page
    remote.rs     the optional phone remote (web page, QR code)
    sysload.rs    CPU, GPU and disk load for the phone remote (Windows counters)
    fit.rs        Playfield Size & Position: pictures, Apply, Undo and trial runs
    tableopts.rs  Table Options: a VPX 10.8 or 10.9 table's F12 options, Save and Undo
    screencap.rs  Live Screens pictures for the phone remote (Desktop Duplication)
    textcache.rs  text drawn once and reused (the menu is drawn rotated)
    perf.rs       timing notes in the log when something is slow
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
