# Changelog

All notable changes to Rusty Popper. Versions follow the GitHub [releases](https://github.com/bca3244/rusty-popper/releases), and each one can be installed from **Exit → Options → Install update** (from v0.2.14 on).

## [0.4.64] - 2026-12-30

### Changed
- **Phone remote → Live Screens:** while the cabinet is in a Remote Desktop session, the page says so in place of broken pictures, as Windows turns the cabinet's own screens off for that. After Remote Desktop is closed it asks you to sign in at the cabinet. The pictures come back by themselves, also with the page left open.

### Fixed
- **Phone remote → Live Screens:** a screen that's turned on while the page is open now gets its picture, and one without a picture says so.

## [0.4.63] - 2026-12-30

### Added
- **Phone remote:** *Sound Pack Follows ROM Volume* on *Table Sound & Volume*. Many sound packs (AltSound) come set to ignore the volume in the game's own menu, so *ROM Volume* did nothing on those tables. This switch changes that in the pack's own settings, with *Undo Last Save*. It only shows on tables whose pack ignores it, in VPX 10.8 and 10.9, and only for Bally / Williams games from 1990 on and Sega / Stern Whitestar ones, as AltSound can't do it for others. If a pack goes quiet at the wrong times with it on, turn it off again.

## [0.4.62] - 2026-12-29

### Changed
- Updated the libraries Rusty Popper is built with: drawing (femtovg 0.29), reading Popper's database (rusqlite 0.44 with SQLite 3.55), unpacking updates (zip 9.10) and saving settings (toml_edit 0.25.22). Nothing looks or works differently.

## [0.4.61] - 2026-12-29

### Changed
- **Phone remote:** *Table Options* is now called *Table Options (F12)*, on its button and at the top of its page, after the key that opens the same options in VPX.

## [0.4.60] - 2026-12-29

### Added
- **Phone remote → ROM Service Menu:** *Start Table* when none is running, and *Restart Table* and *Exit Table* (tap twice) while one is, so you can change a setting and restart the table without leaving the page.
- **Phone remote → ROM Service Menu:** with no table running, the table's name is a list of the tables on the wheel that have a service menu. Picking one turns the cabinet's wheel to it.
- **Phone remote → Table Sound & Volume:** the same list, with every VPX table on the wheel, so you can set one table's volumes after another. Unsaved changes need a second pick to leave behind.

## [0.4.59] - 2026-12-28

### Added
- **Phone remote → ROM Service Menu:** a new page, right under *Table Sound & Volume*, for all the settings a game keeps itself, such as free play, balls per game and difficulty. While the table runs it has a big live picture of the game's menu and the buttons from inside a real machine's coin door, named as the game's maker has them, with how to use them. It's there for the tables *ROM Volume* supports: Bally / Williams from 1990 on, Sega, Stern from 1999 on, Capcom, and the VPMU tables. The game saves changes itself and there's no undo, so go slowly: its menu can also reset everything and clear the high scores. *ROM Volume* stays where it is, and has a button that goes to the new page.

## [0.4.58] - 2026-12-25

### Changed
- **Phone remote → Table Sound & Volume:** the table's name is now above *ROM Volume*, and the volumes below that have a header, *Table Volumes*. The line under the name says which changes are heard at once and which after a restart.

### Fixed
- **Phone remote → Table Sound & Volume:** *ROM Volume*'s − and + were the wrong way round on Spooky's *Evil Dead*, and so were *Back* and *Select* (now *Menu*). That table has the game's buttons on the keys in another order.

## [0.4.57] - 2026-12-24

### Added
- **Phone remote → Table Sound & Volume:** *ROM Volume*, at the top below the decibel meter, changes the volume the game keeps itself while the table runs. It has the buttons from inside a real machine's coin door, laid out for the game's maker with how to use them, and a live picture of the screen the game's menu is on, so you can do it all from the phone. You hear it at once, without a restart. It's there for tables whose ROM has a volume of its own: Bally / Williams from 1990 on, Sega, Stern from 1999 on, Capcom, and the VPMU tables. Older games have a knob instead, which isn't emulated.

## [0.4.56] - 2026-12-24

### Added
- **Phone remote → Table Sound & Volume:** on VPX 10.9 tables, *Backglass Sources* sets how loud each thing that plays on the backglass is, from 0 to 200%, so you can balance them: the game itself (PinMAME or VPMU), a sound pack (AltSound), a PuP pack, the backglass file's own sounds and a table's Windows Media Player music. Only the ones the table has are shown. They're the *Audio Source Levels* of VPX's F12 menu, saved for this table only.
- **Phone remote → Table Sound & Volume:** each volume now says what it's from, such as VPX, Visual PinMAME or VPMU.

## [0.4.55] - 2026-12-24

### Added
- **Phone remote → Table Sound & Volume:** VPX 10.8 tables that run a ROM have a *Game* volume, for the ROM's music, speech and effects. In 10.8 those come from Visual PinMAME, and none of the page's volumes changed them. It's Visual PinMAME's own setting for that ROM, in decibels, so two tables with the same ROM share it. It shows once the ROM has run on the cabinet.

### Changed
- **Phone remote → Table Sound & Volume:** on VPX 10.8 tables, *Music* is now *Music Files* and only shows when the table's script plays music files, the only thing it changes there.

## [0.4.54] - 2026-12-24

### Changed
- **Phone remote → Table Sound & Volume:** the options about sound in a table's F12 menu, such as *Ball Roll Volume*, music choices, callouts and shaker sound, are now here, under *Table's Own Sounds*, instead of on *Table Options*. They're saved and undone together with the table's volumes. *Table Options* has a button that goes to them. They're picked by the words in their names.

## [0.4.53] - 2026-12-23

### Changed
- **Phone remote:** the table buttons on the main page are now in the order *Table Options*, *Table Sound & Volume*, *Playfield Size & Position*, so the first two stay put when a table's playfield can't be adjusted.
- **Phone remote:** *Restart Cabinet* and *Shut Down Cabinet* now sit side by side, which makes the page shorter. Both still need a second tap.

## [0.4.52] - 2026-12-23

### Changed
- **Phone remote:** the first three buttons on the main page are now in the order you're likely to want them: *Live Screens*, *Performance & Processes*, then *Rusty Popper Settings*.

## [0.4.51] - 2026-12-23

### Added
- **Phone remote → Table Sound & Volume:** the table's *Backglass*, *Playfield* and *Shaker* volumes. They're saved for that table only, stay saved even if VPX rewrites the table's settings file as it closes, and are heard after *Restart Table*. *Undo Last Save* steps back. *Shaker* shows only for VPX 10.9 tables with a haptic sound device set up.

## [0.4.50] - 2026-12-23

### Changed
- **Phone remote → Table Sound & Volume:** the decibel meter now shows the minimum, average and peak since you tapped *Start Meter*, and they stay on screen after *Stop*. The average is over the whole run instead of the last 10 seconds, measured the way sound level meters do it (LAeq). A stopped result can be adjusted too, so you can match it to another meter, such as the NIOSH app.

### Fixed
- **Phone remote → Table Sound & Volume:** the decibel meter read about 14 dB too low on iPhones, compared with the NIOSH app. If you had already adjusted it on an iPhone, set it again.

## [0.4.49] - 2026-12-23

### Added
- **Phone remote → Table Sound & Volume:** a **decibel meter** that uses the phone's microphone. It shows how loud it is now, the average of the last 10 seconds and the loudest, and can be adjusted to match a real meter. The sound stays on the phone.
- **Phone remote:** a secure address, `https://` on the same port, because phones only let secure pages use the microphone. The meter has a button that goes there, and the phone warns once that it doesn't know the cabinet.

## [0.4.48] - 2026-12-23

### Added
- **Phone remote → Table Sound & Volume:** a new page, below *Playfield Size & Position*, for the sound of the table on the wheel or running. It only names the table for now; a decibel meter and the table's volumes come in the next versions.

## [0.4.47] - 2026-12-23

### Fixed
- **Phone remote → Playfield Size & Position:** *Apply* and *Undo Last Apply* now stay saved on every table. VPX sometimes writes a table's settings file as the table closes (Rush and Teenage Mutant Ninja Turtles did each time), with the view it started with, which wiped out what was just applied. Rusty Popper now notices that and saves your view again before the table restarts. A view you change in VPX's own F12 menu still stays as you set it there.

## [0.4.46] - 2026-12-23

### Fixed
- **Phone remote:** playlists, *VPX 10.9* and *Go Back* now show their own wheel image, instead of the last game's. An entry without a wheel image shows only its name.

## [0.4.45] - 2026-12-23

### Changed
- **Phone remote → Cabinet Buttons** are now pictures of what they are: flippers, magnets for the magna-saves, and a round *Start* button, with arrows and a short caption for what each does on the wheel. In a game, the *Table Buttons*' flippers and *Start* are pictures too, and a flipper swings up while you hold it.
- **Phone remote → Live Screens:** those buttons now sit see-through over the edges of the Playfield picture, about where the cabinet has them, instead of in a section below it, so the page is shorter. In a game, *Launch Ball*, *Coin*, *Pause* and *Exit Table* stay below the picture. If the picture isn't upright, all the buttons sit below it.

## [0.4.44] - 2026-12-23

### Changed
- **Phone remote:** every page now shows its name at the top, beside *Back*. The name takes the place of the app's name and version (still on the main page), so each page also starts a little higher up.
- **Phone remote → Table Options:** *Previous* and *Next* are now *‹* and *›* on either side of the table's name.

## [0.4.43] - 2026-12-23

### Fixed
- **Phone remote → Live Screens and Playfield Size & Position:** pictures of a screen that runs in Windows HDR are no longer too bright and washed out. They now have the same colors and brightness as your recorded media. Screens that aren't in HDR look as before.

## [0.4.42] - 2026-12-23

### Added
- **Phone remote → Playfield Size & Position:** **Exit Table** (tap twice) closes the running table right from this page, which then shows the table list and *Start Table* again.

### Fixed
- **Phone remote:** *Exit Table* stays on the page while a table is closing, so pressing it again a few seconds later can end one that hangs. It also calls off a *Restart Table* that was still waiting for the table to close.

## [0.4.41] - 2026-12-23

### Added
- **Phone remote → Playfield Size & Position:** tapping the table's name lists the VPX tables on the wheel. With no table running, picking one turns the cabinet's wheel to it, ready for *Start Table*. During a game, *Exit & Start* (tap twice) closes the running table and starts the one you picked.
- **Phone remote → Playfield Size & Position** now works for tables that have no saved cabinet view, without going through F12 first. A table that still has VPX's older kind of view gets *Start with a Standard View* (or *Restart with a Standard View*): for one run it starts with an ordinary cabinet view, and *Apply* keeps that for good. Without an Apply, the table's own view comes back when it closes. *Undo Last Apply* brings it back later too.

## [0.4.40] - 2026-12-23

### Added
- **Phone remote → Playfield Size & Position:** the top and bottom lines can be dragged up and down right on the picture, by the grip or anywhere along the line. The sliders and the − and + buttons are still there and move with them.

## [0.4.39] - 2026-12-23

### Added
- **Phone remote → Playfield Size & Position** now works for the **VPX 10.8.0** tables Popper runs too (and for 10.9 tables run through Popper), with everything it does for the VPX 10.9 playlist: the live picture, *Apply*, *Undo*, *Start 10% Smaller* and *Restart Table*.

## [0.4.38] - 2026-12-23

### Added
- **Phone remote → Table Options** now works for the **VPX 10.8.0** tables Popper runs (and for 10.9 tables run through Popper): the same page, with *Previous*, *Next*, *Save*, *Undo* and *Restart Table*. Each version saves its options in its own way, so Rusty Popper looks at which VPX program Popper starts for the table. A table for an older VPX or a 10.8.1 test build, or one it can't tell, doesn't get the button.

## [0.4.37] - 2026-12-22

### Added
- **Phone remote → Table Options:** with no table running, **Previous** and **Next** go through the tables on the wheel that have options, and tapping the table's name lists them all, so you can jump straight to one. The cabinet's wheel follows along. Changes you haven't saved need a second tap to leave behind.
- **Phone remote → Playfield Size & Position:** with no table running, the page offers **Start Table** and **Start 10% Smaller** for the table on the wheel, and the sliders appear once it's up.
- **Phone remote:** after a change to the table being played, *Restart the table to see your changes* stays on the page until the table is restarted.
- **Phone remote:** buttons that work on the first tap now show it: they dip and flash copper, then get a check mark once the cabinet has done it, or a red mark if it couldn't.

### Changed
- **Phone remote:** *Settings* is now called **Rusty Popper Settings**, since tables have settings here too, and the main page's buttons are evenly spaced in three groups.

### Fixed
- VPin Studio is told that a table ended even when Rusty Popper closes right after it.
- **Phone remote:** *Fit Table Edges* is now called **Playfield Size & Position**, which says what it changes: how much of the table shows, and how wide it is.

## [0.4.36] - 2026-12-22

### Fixed
- **VPin Studio's pause menu** now works for tables started from the "VPX 10.9" playlist. Rusty Popper launches those itself, without Popper's scripts, so VPin Studio was never told that a table was running. It now hears when one starts and ends, so the other things it does around a game (highscore card, play tracking, score sync) work for these tables too.

## [0.4.35] - 2026-12-22

### Fixed
- **Phone remote → Fit Table Edges → Horizontal Stretch** looked as if it did nothing: the picture now widens or narrows as you move the slider, and *Apply* reports the width it saved as well as the length. (The width was saved before too, and shows once the table is restarted.)

## [0.4.34] - 2026-12-22

### Added
- **Phone remote → Table Options** (VPX 10.9's own tables): lists the options the table's script puts in VPX's F12 menu, each with its saved value, and lets you change them from the phone with the table on the wheel or running. *Save* writes them to that table's own settings file, and the table uses them from its next start; *Restart Table* is there if it's running.
- *Undo Last Save* puts back the options the last Save changed (each Save first keeps a copy of the file in `backups\table-options`), and *Set All to Defaults* fills in the table's own defaults for you to save.
- Options that VPX adds while a table runs (DIP switches, the ROM's volume) aren't in the script, so those stay in F12; the page says so when a table has some.

## [0.4.33] - 2026-12-22

### Changed
- **Phone remote → Fit Table Edges** shows the running table by itself, with a new picture every 5 seconds, so the *Take Picture* button is gone. The picture holds still while you drag a line, and lines you've placed stay put when it refreshes. The cabinet takes these pictures only while the page is open and the phone is awake.
- *Apply* can be used again in the same run of the table: lines moved after an Apply are still worked out from the view the table was started with. If the view was changed in VPX meanwhile, the page asks for a restart instead.

## [0.4.32] - 2026-12-22

### Added
- **Phone remote → Fit Table Edges** (VPX 10.9's own tables): take a picture of the running table, move one line to where the top of the screen should be and one to the bottom, and *Apply*. Rusty Popper works out the scale and vertical offset, saves them in that table's own settings file and shows them after *Restart Table*. An optional *Horizontal Stretch* widens or narrows the table.
- *Shrink 10% & Restart* is for a table that already runs past the screen's edges: it starts 10% smaller for one run, so you can see what's beyond them. Your own view comes back when the table closes, unless you apply a new one.
- Every *Apply* first keeps a copy of the table's settings file in `backups\table-views`, and *Undo Last Apply* steps back through them.

## [0.4.31] - 2026-12-21

### Added
- **Phone remote → Performance & Processes:** the GPU card shows the graphics card's temperature at the right of its header, refreshed every second. It comes from Windows and the GPU's driver, so it needs no admin rights or extra software; the header stays as it was if the driver reports none.

## [0.4.30] - 2026-12-19

### Fixed
- **Phone remote → Settings → Attract Mode → Playlist:** picking *VPX 10.9* now sticks. The cabinet turned the choice down (its made-up playlist number is negative), so the drop-down jumped back to the playlist picked before.

## [0.4.29] - 2026-12-16

### Fixed
- **Phone remote → Cabinet Buttons:** *Start* no longer launches a table while one started by another program (VPin Studio, say) is running.
- **Phone remote security:** Live Screens and Performance & Processes now answer only the remote page itself, so another website open on a phone or PC on your network can't start the screen capture or the performance counters in the background while someone plays.
- **Live Screens → Download:** a full-size picture tapped again within two seconds is sent from memory instead of being taken afresh, and its read-back texture is kept between downloads, so repeated taps cost the running game far less.
- Live Screens and Performance & Processes start afresh if a reading ever crashes, instead of staying stuck (and keeping the screen capture open).

## [0.4.28] - 2026-12-16

### Changed
- **Phone remote → Flipper buttons:** flips now reach the table as soon as the cabinet gets them, instead of waiting up to 50 ms for its next check.
- A "still held" from the phone that arrives after the cabinet already let a flipper go (a Wi-Fi hiccup, a second phone) no longer flips it again: the phone's button lets go too and says so.
- The log records only when a phone flipper goes down and up, not every "still held", so a long game from the phone no longer pushes useful lines out of the log.

### Fixed
- If Windows refuses to let a flipper key up (a UAC prompt in front, say), Rusty Popper keeps trying for half a minute instead of leaving the key down.
- A flipper held from the phone is let go if Rusty Popper crashes or closes, and as soon as the game ends.
- A short pause of the menu mid-game no longer lets go of a flipper that the phone was still holding.

## [0.4.27] - 2026-12-16

### Changed
- **Phone remote → Live Screens:** the Cabinet Buttons (on the wheel) or Table Buttons (in a game) now also sit under the Playfield picture, so you can watch what they do.
- The Cabinet Buttons' magna-saves are now above the flippers, as on the cabinet, and labelled *Left Magna* / *Right Magna*.

## [0.4.26] - 2026-12-16

### Added
- **Phone remote → Magna-Save buttons:** on the wheel, *Left Magna-Save* and *Right Magna-Save* under the Cabinet Buttons jump a letter at a time, like the cabinet's own.
- **Phone remote → Flipper buttons in a game:** *Left Flipper* and *Right Flipper* under the Table Buttons hold the table's flippers up while your finger is on them, using VPX 10.9's own flipper keys for its tables and left / right Shift for others. A bit of a party trick: Wi-Fi adds some lag. If the phone stops saying the button is held (it dropped off Wi-Fi, say), the flipper lets go by itself within a second, and always when the game closes.

## [0.4.25] - 2026-12-16

### Added
- **Phone remote → Exit Table:** while a game is up, *Exit Table* (tap twice) under the Table Buttons presses the cabinet's Exit button, so the table closes normally and saves its scores, as with the real button. Pressed again a few seconds later it ends a table that won't close, like a second press of the real Exit. *Kill* stays for hung tables.
- **Phone remote → Cabinet Buttons:** on the wheel, *Left Flipper*, *Start* and *Right Flipper* buttons act like the cabinet's own: browse the wheel, launch the highlighted table, and drive the exit menu and Options from the couch. Anyone on your network can use them unless you set the optional PIN (`pin` under `[remote]`).

## [0.4.24] - 2026-12-15

### Added
- **VPX 10.9 Beta 2 table packs:** `.vpz` tables, and VPZ folder packs (a folder with a pack's `manifest.json` and `table.json`), now show on the wheel beside `.vpx` tables and launch with `-Play`, using the `.info` and `medias` beside them.
- **VPX 10.9 `(ScoreView)` media:** the score view screen plays a table's `(ScoreView)` media, VPX 10.9's own name for it, or its `(FullDMD)` media when it has none. Wheel images may also be `.jpg`, and screen media `.webp`, `.wmv`, `.flv` or `.mpg`, as 10.9's own front end allows. A folder pack keeps its whole folder name ("Dr. Dude (Bally 1990)").
- New VPX 10.9 tables are now noticed while the wheel is idle when they're added up to two folders inside a table folder (a maker's folder, say), not only one.
- **Phone remote → Table Buttons:** while a game is up, *Start*, *Launch Ball*, *Coin* and *Pause* buttons under it press that button in the table, using VPX 10.9's own key setup for its tables (the phone says so when VPX maps a button to a joystick button only) and Visual Pinball's standard keys (1, Enter, 5, P) for others. They only press into the game's own window.
- **Why a VPX 10.9 table didn't start:** when a 10.9 table closes within half a minute (or never comes up), Rusty Popper reads VPX's `vpinball.log` and, if it logged an error since the launch (a script error, say), shows it under "Couldn't start …" on the wheel for a few seconds and on the phone remote for two minutes. Errors VPX logs at every start are left out.

### Changed
- **VPX 10.9's tables sort with a leading "The", "A" or "An" set aside**, as 10.9's own front end can ("The Addams Family" under A), and the magna-saves jump by letter the same way. Popper's tables and playlists stay exactly as Popper orders them.
- VPX 10.9 is looked for as Beta 2 ships it (`VPinballX_BGFX64.exe`), and its version is written to the log at start.

## [0.4.23] - 2026-12-14

### Changed
- **Live Screens → Download** now saves the screen at its full native resolution (taken when you tap it), instead of the smaller picture the page shows. The live pictures stay small so games aren't slowed down.

## [0.4.22] - 2026-12-14

### Added
- **Live Screens → Download:** each screen's card has a *Download* link in its header that saves the picture shown, named after the screen and the time (for example `rusty-popper-playfield-20261213-212200.jpg`).

## [0.4.21] - 2026-12-14

### Added
- **Phone remote → Live Screens:** a new button under *Performance & Processes* shows a live picture of every cabinet screen (Playfield first, then Topper, Backglass, DMD and Full DMD), refreshed about once a second, on the wheel and during a game. Each picture is turned to face someone standing at the cabinet. The cabinet captures the screens only while that page is open on a phone (it stops a few seconds after you leave it or lock the phone), using Windows' own Desktop Duplication and shrinking each picture on the graphics card. The page warns that it may slow a game down a little while it's open.

## [0.4.20] - 2026-12-14

### Changed
- **Show QR Code** is now called **Show Web QR Code**, on the cabinet and the phone, so it's clear which QR code it means.
- **Phone remote:** after Rusty Popper is updated, the phone page reloads itself (it notices the new version), so new settings and buttons show up without a manual refresh.

## [0.4.19] - 2026-12-13

### Added
- **Show QR Code:** the phone remote's QR code on the wheel can be turned off while the remote keeps running, from **Options → Phone Remote → Show QR Code** or the same switch on the phone remote's Settings. Saved as `show_qr` under `[remote]` in `rusty-popper.toml` (on by default).

### Changed
- **Options → Phone Remote** is now a submenu (like DOF) holding the on/off switch with the remote's address, and Show QR Code while the remote is on.

## [0.4.18] - 2026-12-12

### Added
- **Update icon:** when a new release is out, a small copper icon (a ring with a down arrow, like the RP monogram) sits at the top centre of the wheel, level with the rating stars, with a slow copper glow. It never flashes, hides in attract mode and while a game runs, and goes away once the update is installed. It replaces the *UPDATE vX AVAILABLE* text in the corner.
- **Options → Update Icon** (and the same switch on the phone remote's Settings) turns the icon off. Saved as `icon` under `[update]` in `rusty-popper.toml`.

## [0.4.17] - 2026-12-09

### Changed
- **Timestamps now use `jiff` instead of `chrono`**, which is no longer maintained (RUSTSEC-2026-0543). This covers the log file, database backup names and Popper's *Last Played* time, which all keep exactly the same format. The dependency audit no longer needs an exception.

## [0.4.16] - 2026-12-09

### Security
- **Signed build provenance:** each release's zip, installer and `rusty-popper.exe` now come with a GitHub attestation proving they were built by this repository's Release workflow from the tagged commit. To check a download: `gh attestation verify RustyPopper-Setup.exe --repo bca3244/rusty-popper`.
- **Dependency audit:** a new Audit workflow checks `Cargo.lock` against the RustSec advisory database (cargo-deny) whenever dependencies change and once a week.
- Dependabot now waits 7 days before proposing a new crate or Action version, and CI jobs have time limits and cancel superseded pull request runs. Nothing in the app itself changed.

## [0.4.15] - 2026-12-09

### Fixed
- **Database backups:** Rusty Popper now prunes only its own backups (`PUPDatabase-YYYYMMDD-HHMMSS.db`) in its `backups` folder. Other tools' backups there, such as vpx-migrate's `PUPDatabase-before-….db`, are left alone; before, ten or more of them made Rusty Popper delete each new backup of its own as soon as it was made.
- **Power cuts:** `rusty-popper.toml` and the update marker are flushed to disk before they replace the old file, so switching the cabinet off at the wall right after a change can't leave an empty settings file.

### Security
- `serde_json` updated to 1.0.157 (RUSTSEC-2026-0649, -0650, -0659); yanked `serde` 1.0.229 and `pin-project-lite` 0.2.18 updated.

## [0.4.14] - 2026-12-09

### Changed
- **Phone remote, Tailscale and VPN addresses:** addresses in `100.64.0.0/10` now get an answer only when they reach the cabinet on its own Tailscale or VPN address. Internet providers use the same range for carrier-grade NAT, shared with their other customers.
- **`Allow-RustyPopperRemote.ps1`** now opens the remote on Private and Domain networks only, not Public ones, and warns if the cabinet's network is set to Public. If you ran it before, run it again (right-click, *Run with PowerShell*) to update the rule it made, which also applied on Public networks.

### Fixed
- Game names and folders containing `%` (say `100% Pinball.vpx`) now reach the emulator's launch and close scripts unchanged, instead of being read by Windows as variables.

## [0.4.13] - 2026-12-09

### Added
- **What's New before an update.** Exit → Options → Install Update now opens a card listing what the new version brings (and every version since yours, if you skipped some), with *Install Update* and *Back*. It shows as much as fits on the screen.
- **What's New on the phone remote:** Settings → Updates → *What's New* shows the update on offer (if there is one), then the installed version and the nine before it, with a link to every version on GitHub.

## [0.4.12] - 2026-12-08

### Changed
- **The exit menu now works like PinUP Popper's: Exit, Start, Start leaves Rusty Popper.** It always opens on *Exit Rusty Popper*, and the rows are now *Exit Rusty Popper*, *Shut Down Cabinet*, *Restart Cabinet*, *Options*, *Back to Games*. Exit, Shut Down and Restart each open a confirm screen with the action highlighted and *Back*: Start again to go ahead, or Start on *Back* to return to the games. Pressing Exit while the menu (or its confirm screen) is open no longer closes it; the highlight goes back to *Exit Rusty Popper*, so extra presses can't do anything unexpected.
- The Exit button now opens the exit menu straight from attract mode, instead of only waking the wheel.

## [0.4.11] - 2026-12-06

### Changed
- **Phone remote, Performance & Processes:** the "busiest thread" note under All Cores now stays up for at least 5 seconds after its last reading at half a core or more, with its number kept current, instead of flicking away after a second.

## [0.4.10] - 2026-12-06

### Changed
- **Phone remote, Kill and Kill All now close programs properly first.** A program is asked to close, as clicking its X does, so Visual Pinball, Future Pinball and PinMAME can save NVRAM and high scores. It's only forced if it's still running 10 seconds later (or at once if it has no window to ask). Kill All asks the game engines first and the helpers (PuP, DMD, backglass) once the engines have gone, so a table's exit script still finds them. The row says *Closing…* while it waits, and the message says which ones had to be forced.

### Fixed
- **Phone remote:** a program that couldn't be ended at all (one running as administrator) is no longer reported as ended.
- **Phone remote:** an ended program no longer reappears for a second with a live Kill button.
- **Phone remote:** a Kill armed again soon after another no longer disarms early.
- **Phone remote:** PuP's *PinUpDisplay* is now listed and can be ended (only *PinUpDisplayer* matched before).

## [0.4.9] - 2026-12-06

### Changed
- **Phone remote, Performance & Processes:** the separate Pinball Processes card is gone. Each running pinball program now has its **Kill** button right on its row in the CPU card (with its cores' worth, RAM and running time underneath), and **Kill All** sits under those rows when two or more are running. Each program's RAM is back on the Memory card too. Kills still need a second tap, and rows keep their order while the numbers refresh.

## [0.4.8] - 2026-12-06

### Changed
- **Phone remote:** *Real-time Performance* and *Pinball Processes* are now one page, **Performance & Processes**. The CPU, GPU, Memory and Disks cards are as before; below them each running pinball program has its own row with its CPU (and how many cores' worth), its RAM and a **Kill** button, plus **Kill All** at the bottom. Rows stay in a fixed order (oldest first) while the numbers refresh, and each kill still needs a second tap. The main page has one button for it instead of two; an old `#/procs` link opens the new page.

## [0.4.7] - 2026-12-04

### Fixed
- Launching a VPX 10.9 table no longer shows a console window over the menu while the table loads (VPX 10.9 is a console program; it now starts on the launch script's hidden console).

## [0.4.6] - 2026-12-04

### Changed
- **Phone remote, Real-time Performance:** the CPU card now names the busiest single thread on the cabinet when it uses half a core or more, for example "busiest thread: VPinballX_BGFX64 at 98% of a core". A table often pegs one core with its main thread while its share of all cores looks small (about 8% per core on a 12-thread CPU), so this shows who is pegging a core.

## [0.4.5] - 2026-12-04

### Changed
- **Phone remote, Real-time Performance:** each program on the CPU card now also says how many cores' worth it is using (for example "1.0 of 12 cores"). The bar is still its share of the whole machine, like Task Manager, so a table that pegs one core shows only about 8% on a 12-thread CPU; the new line makes that visible.

## [0.4.4] - 2026-12-04

### Changed
- Options → Attract Mode (and the phone page) only show the **Playlist** row when there's more than one playlist to pick from, so it's gone with VPX 10.9 on its own, which has just its A-Z list.

## [0.4.3] - 2026-12-04

### Added
- **The installer asks which tables to show:** PinUP Popper's and Visual Pinball X 10.9's (10.9's as a playlist on Popper's Home), Popper's only, or VPX 10.9's only, picking the choice that fits what it found. It shows the VPX 10.9 folder and tables folder it found, with Browse buttons, and saves the choices under `[paths]` in `rusty-popper.toml`. Upgrading asks about VPX 10.9 once, when it's found and the settings don't say yet. For silent installs: `/SOURCE=both|popper|vpx`, `/VPX=<folder>`, `/VPXTABLES=<folder>`.

## [0.4.2] - 2026-12-04

### Fixed
- VPX 10.9 tables no longer log "post script exited with exit code: 128" after a normal exit (the close command found nothing left to close).
- With VPX 10.9 on its own (no Popper), the log says once that there are no menu sounds, instead of a warning for each sound file.

## [0.4.1] - 2026-12-04

### Added
- **A wheel image for the "VPX 10.9" playlist**, in the copper style of the Rusty Popper icon. Like Popper's own playlists, it uses `POPMedia\Default\Wheel\pl_VPX 10.9.png` (and playlist videos named `pl_VPX 10.9`) when you have them, and the built-in image otherwise.

## [0.4.0] - 2026-12-04

### Added
- **Visual Pinball X 10.9 on its own.** Rusty Popper now also runs without PinUP Popper, as a front end for VPX 10.9 (the BGFX builds), or shows VPX 10.9's tables beside Popper's. `source` under `[paths]` picks: `"auto"` (the default: whatever is found), `"popper"`, `"vpx"` or `"both"`.
  - VPX 10.9's folder is found by itself, and its tables are the ones in the folders its own front end scans (`TableFolders` in VPinballX.ini), else its `Tables` folder. When VPX 10.9 is what's used and either can't be found, a folder picker asks, and the answer is saved as `vpx_dir` / `vpx_tables`.
  - Tables show A-Z, with title, manufacturer, year, rating and tags from each table's `.info` file, and media from its `medias` folder as VPX names them (`(Wheel)`, `(Playfield)`, `(Backglass)`, `(DMD)`, `(FullDMD)`, `(Topper)`, `(GameInfo)`, `(GameHelp)`, `(Loading)`, `(Audio)`).
  - Without Popper, the screens and buttons are VPX's own: flippers move the wheel, magna-saves jump by letter, Start or Launch Ball plays, Exit opens the menu (and VPX's own Exit closes a running table).
  - With Popper, Home stays exactly as Popper shows it, plus a **VPX 10.9** playlist holding the 10.9 tables; Popper's buttons and screens are used.
  - Tables launch with `-Play`. VPX keeps its own play statistics, so 10.9 plays aren't written to Popper's database.

## [0.3.3] - 2026-12-03

### Fixed
- **Games run smoother when the emulator keeps a screen with video** (KeepDisplays, e.g. the FullDMD). Behind a running table Rusty Popper used to redraw every screen about 30 times a second, including the hidden 4K playfield and the screens it had already cleared to black. Now, once the table is up, those are drawn once, and only the kept screens that play video keep being drawn, and only when their video has a new frame. A kept screen that the game's own window covers (VPX 10.9's score view, say) isn't drawn either. Everything is drawn again the moment the table closes, so the "Exiting" screen still shows.

## [0.3.2] - 2026-12-01

### Changed
- Updated Rust dependencies: `zip` 9.9.0 (stricter checks when reading a zip, used by the updater), `toml` 1.2.3 and `toml_edit` 0.25.21 (parser recursion limit now covers keys), and `anyhow` 1.0.105.
- The build and release workflows use the current GitHub Actions (`actions/checkout` v7, `upload-artifact` v7, `download-artifact` v8).

## [0.3.1] - 2026-12-01

### Changed
- **Options → Layout is simpler.** *Template* is now **Style**, with just two: **Wheel** (flat logos, arc on) and **Cover Flow** (turned covers, arc off). Wheel Size, Position, Wheels Each Side, Wheel Spacing and Arc build any other look, and **Reset to Defaults** puts them back to the style's defaults. New installs start on Wheel. Same on the phone's Settings page; W on a keyboard switches between the two.
- `rusty-popper.toml` saves `style = "wheel"` or `"flow"`. Older files keep working and look the same: `"arc"` is Wheel, and the old Minimal and Vertical templates become Wheel layouts with their sizes, position and side wheels (written out as such the next time a setting is saved). The one difference for a Minimal layout: it now has the Wheel's selection glow and side-wheel brightness.

## [0.3.0] - 2026-11-30

The first public release. Everything below comes from a last full review before it.

### Highlights
- Releases are now built by GitHub Actions straight from the source, with no build-machine paths in the exe, and ship with the licences of everything bundled: `COPYING-GPL-2.0.txt` and `LIBMPV-SOURCE.txt` for the bundled libmpv (a GPL build) and `THIRD-PARTY-NOTICES.html` for the Rust crates.
- Updates replace only the files that changed, so the big `libmpv-2.dll` isn't copied again (and into `rollback\`) when it hasn't changed.

### Added
- Popper's **Global Config** startup and close scripts now run when Rusty Popper starts and quits (the close script before a Restart or Shut Down Cabinet too), as they do with Popper's own menu.
- The `[GAMEPATH]` launch-script token (the game file's folder).
- Rusty Popper won't start while PinUP Popper's own menu (`PinUpMenu.exe`) is running, and says so on screen, so the two menus can't fight over the screens and buttons. Setup doesn't offer "Start Rusty Popper now" while it runs either.
- Setup says so when setting up start at boot didn't work (the administrator prompt was declined, say), instead of finishing as if all were well.
- Game titles in Chinese, Japanese or Korean use the Windows fonts for them instead of empty boxes, and a title starting with an accented letter (É, Ü, Ø...) shows its plain letter in the letter jump instead of `#` (the order stays Popper's).

### Fixed
- `[GAMEEXT]` now includes its dot (`.vpx`), as in Popper, so `"[GAMENAME][GAMEEXT]"` gives the table's file name.
- Screens switched off in Popper's screen setup no longer get a window (a two-screen cabinet's leftover Topper or DMD rectangle could cover another screen).
- Keyboard keys follow the keyboard layout: on AZERTY, QWERTZ and other layouts, Popper's key bindings (and Q, W, P, I, H) are the keys with those labels. Numpad, Page Up/Down, Home/End, Insert/Delete, Alt and F13–F24 bindings now work too, and a key Rusty Popper doesn't know is named in the log.
- A Popper folder with an accented letter no longer makes `rusty-popper.toml` unreadable: Setup writes the file as UTF-8, and a file saved in the Windows ANSI code page is read anyway (and saved back as UTF-8).
- One odd row in Popper's playlists no longer hides every playlist.
- Launch scripts work when the Windows user name (so the temp folder) contains `&`, `^` or `(`.
- System programs (cmd, taskkill, shutdown) are always run from Windows' own folder.
- When an emulator runs as administrator and can't be ended, the log says why.
- Clearer message when Popper has no games yet.

### Phone remote
- Other web sites open on a phone or PC on your network can't use the page's answers (not even the wheel image) or send it commands.
- Wrong PINs lock out only the device that typed them, so a guest can't lock your phone out (a shared limit still stops many devices guessing).
- Works with `<computer-name>.fritz.box`, other `.internal` / Tailscale (`.ts.net`) names, and Tailscale addresses (`100.64.0.0/10`).
- The README says plainly what the remote can do when it's on without a PIN.

### Other
- The updater only downloads from this repository's own releases and caps how much an update may unpack.
- README: first-run notes, what it was tested with, known limitations, bundled software and licences. New SECURITY.md and CONTRIBUTING.md; the bug report form has Phone remote, DOF and Installer areas.
- The phone remote's Pinball Processes list and the check for tables other programs start do less work.

## [0.2.71] - 2026-11-30

### Fixed
- Phone remote, **Back** (on the page and in the browser) now works reliably in Safari on macOS and iOS. Settings, Real-time Performance and Pinball Processes each get a proper history entry, so the browser's Back always returns to the main page, and the page's own Back button can no longer leave the remote page (for example when a sub-page was opened directly, after a reload, or with a quick double tap). The page also catches up straight away when Safari brings it back from its back/forward cache, and older Safari versions (before 16) no longer show "Cabinet not reachable" all the time.

## [0.2.70] - 2026-11-30

### Added
- Phone remote, **Real-time Performance**: the CPU card now has a **Rusty Popper** row with the launcher's own share of all cores (as Task Manager shows it), right under All Cores, so you can see at a glance whether the menu is taking CPU from a table. The Memory card already showed Rusty Popper's RAM.

## [0.2.69] - 2026-11-30

### Added
- **Attract mode playlist**: Exit → Options → Attract Mode has a new **Playlist** row that picks which Popper playlist attract mode shows: **Current** (the playlist the wheel is in, as before, and the default) or Home or any playlist on the wheels with at least two games. Hidden playlists, and playlists inside hidden ones, aren't offered. While attract mode shows another playlist, any button brings the wheel back to the playlist and game it was on. The phone remote's Settings has the same choice. Saved as `playlist` under `[attract]` in rusty-popper.toml.

## [0.2.68] - 2026-11-29

### Added
- **Game rating stars**: the game's **My Rating** from PinUP Popper (1 to 5 stars) shows as five copper stars in the top-left corner of the menu, level with the playlist name, and changes as the wheel moves. Games with no rating show no stars. The phone remote shows the same stars above the current game. Ratings are read only; set them in Popper (or VPin Studio) as before.

## [0.2.67] - 2026-11-29

### Added
- Phone remote, **Real-time Performance**: the Memory card now lists the RAM used by each running pinball program from the Pinball Processes list (VPinball, PinUP/PuP, PinMAME, dmdext, FlexDMD, B2S...), and the CPU card lists each one's share of all cores, as Task Manager does. Only programs that are running show (several copies of one program are added up), biggest first. No admin rights needed.

## [0.2.66] - 2026-11-29

### Changed
- Playlists now work exactly like PinUP Popper's menu:
  - The wheel starts in Popper's **Home** list, on its first game, every time. Home shows its own games (its query or list in Popper's setup) and the playlists in it.
  - Inside a playlist you get Popper's **Go Back** wheel, then the playlists in it, then its games, and the wheel starts on the first game. Go Back (or the **Menu Return** key, Backspace by default) goes up one level and lands on the playlist you came from. Popper's **Home Menu** key, if you bound one, goes straight to Home.
  - Playlists show their display name and sort as Popper sorts them (DisplayOrder, then display name). Hand-made playlists list their games A to Z, as in Popper. Only playlists Popper can reach show: visible ones whose parents, all the way up to Home, are visible too.
- If Home has no games or playlists at all, the wheel shows every game, A to Z, rather than an empty menu.

### Removed
- The built-in All Games wheel and the All Tables merge (v0.2.62–v0.2.63): All Tables is an ordinary playlist again, as in Popper.
- **Options → Default Playlist** (cabinet and phone). The old setting is taken out of rusty-popper.toml the next time settings are saved.

## [0.2.65] - 2026-11-29

### Changed
- Phone remote: the line under the game's title no longer repeats the maker and year when the title already shows them (e.g. "White Water (Williams 1993)"). Titles without them still get the line.

## [0.2.64] - 2026-11-29

### Changed
- Playlists that hold only other playlists (no games of their own) work as folders: open one, or pick it as the Default Playlist, and you see the playlists inside it and the way back.
- Inside a playlist that sits in another, there's now one way back: Popper's *Go Back* wheel, up one level to the playlist it sits in (top-level playlists still go back to All games / All Tables). Before, both the parent playlist and All games were shown.

## [0.2.63] - 2026-11-29

### Changed
- The All Tables wheel (Popper's All Tables folded into All games, v0.2.62) now shows what All Tables holds in Popper, in its order: change its query or list in Popper's setup and the wheel follows. If it can't be read or comes out empty, the wheel shows every game, A to Z, as before.

## [0.2.62] - 2026-11-29

### Changed
- Popper's stock **All Tables** playlist (every game, the one Popper's menu opens in) no longer shows as well as All games. When there's a top-level playlist by that name, the all-games wheel takes its name and logo, and it's left out of the playlist wheels and the Default Playlist choices. A default saved as All Tables keeps working.

## [0.2.61] - 2026-11-29

### Added
- **Options → Default Playlist** on the cabinet too (it was only on the phone): Start cycles All Games and each playlist with games. A saved playlist that's gone or has no games shows *(Not Found)* or *(Empty)*, on the cabinet and the phone.

### Fixed
- Startup folder shortcuts moved aside by `Enable-RustyPopperStartup.ps1` are now kept in a `disabled-startup` folder beside the script, not in a folder inside the Startup folder (which Windows can open at logon). Ones v0.2.60 moved are picked up and put in the new place; `Disable-RustyPopperStartup.ps1` puts either back, and the uninstaller does too.
- `Disable-RustyPopperStartup.ps1` always turns Popper's own task back on, even if a shortcut can't be put back.
- Running `Enable-RustyPopperStartup.ps1` without `-ExePath` failed in Windows PowerShell 5.1.
- After Popper's database changes, the wheel stays in the playlist you're in (by its ID), including a playlist that holds only other playlists, or one sharing its name with another.

## [0.2.60] - 2026-11-28

### Added
- **Default Playlist** on the phone remote's Settings page: All games or any of Popper's playlists. The menu opens in it from the next start. Saved by name as `default` under `[playlists]`.
- **Memory** on the *Real-time Performance* page: how much RAM is in use (of how much), and how much of it Rusty Popper uses.

### Changed
- Playlists follow Popper's visibility: a playlist shows only if it's marked visible in Popper and so is every playlist above it. A Visible flag stored as text ("True") or as -1 now counts too.
- Inside a playlist, the other top-level playlists no longer show. You see its games, the playlists inside it, then the way back: the playlist it sits in (if any) and All games. All games shows the top-level playlists only.
- `Enable-RustyPopperStartup.ps1` (also run by the installer's start-at-boot option) now also checks your Startup folder and the All Users one: a Pinup Popper shortcut there is moved into a *Disabled by Rusty Popper* folder inside it, so Popper doesn't start as well. `Disable-RustyPopperStartup.ps1` puts it back.

## [0.2.59] - 2026-11-28

### Added
- A Windows installer, `RustyPopper-Setup.exe`, on each release beside the zip. It finds PinUP Popper the same way the app does (you can change the folder), installs into a `RustyPopper` folder beside `PinUPSystem`, and adds a desktop shortcut, a Start menu entry and an uninstaller. An optional checkbox makes Rusty Popper start at boot instead of Popper.
- Running a newer setup over an existing install (including one unzipped by hand) upgrades it: Rusty Popper is closed if it's running, the program files are replaced, and `rusty-popper.toml` is kept. The in-app updater works as before.

## [0.2.58] - 2026-11-26

### Changed
- On a turned playfield the menu's text (game title, tags, counter, menus, the launch screen and the stand-in names for games without a wheel image) is drawn once into a picture whenever it changes, instead of letter by letter every frame. The idle wheel uses much less GPU and CPU; fades and slides look as before.
- Only the wheel logos within 60 games of the selection are loaded, and those more than 120 away are freed again, so a big library no longer fills video memory with logos.
- Wheel logos are kept, ready-made, in a `cache\logos` folder next to the exe, so the menu shows them much sooner at startup and after a game. The folder is trimmed to 512 MB, and logos no longer in the library are removed from it.

## [0.2.57] - 2026-11-26

### Changed
- The menu uses much less CPU while it sits still: instead of checking for a new video frame 500 times a second, it now sleeps until a video has one (and still looks at the joysticks every 7 ms).
- Scrolling stays smoother while wheel logos are still loading: at most one logo is added per frame while the wheel moves. A logo that finishes loading on a resting wheel now shows straight away.
- Finding each game's videos and images no longer checks the disk for every file type on every move: each media folder is read once when the database is read.
- Back from a game, the menu notices the table has closed sooner, and the backglass, DMD and topper carry on with the video they had instead of starting it again.
- While a table runs, the screens behind it are no longer redrawn every second, the joysticks are no longer rescanned, and the list of running programs is read less often after the first two minutes.
- Videos are scaled with mpv's plain (bilinear) filters, which cost far less at 4K.
- mpv no longer loads its built-in scripts (stats, console, YouTube support) in every player.
- Faster start: the video players start side by side, the first joystick scan no longer holds up the menu, the database snapshot is a quick page copy instead of a rebuild, and the game audio player is only started once Game Audio is on.
- Cover flow draws the far covers with fewer slices, and only sets aside video memory for its slide once it first slides.
- The backglass, DMD and topper videos are copied straight to their screens when there's nothing to draw over them.

## [0.2.56] - 2026-11-26

### Fixed
- A typo in `rusty-popper.toml` no longer throws the whole file away. A value that can't be read (say `volume = 30.5`) falls back to its default on its own, and a line that isn't valid TOML (say `pin = 0420`) costs only its own section. The wheel says what was ignored for a few seconds, and also says so when Options can't save the file. If `[remote]` couldn't be read (its PIN may be in it), the phone remote stays off instead of starting without a PIN.
- Restart and Shut Down now work even when a program holds Windows up, and if Windows refuses, the wheel says so instead of Rusty Popper exiting to the desktop. From the phone during a game that won't close, the game is now ended before the cabinet powers off.
- The playfield could stay busy redrawing after a lot of scrolling one way (attract mode, a held flipper): the wheel now always comes to rest.
- A phone remote button that timed out ("Rusty Popper didn't answer") no longer carries out its command later, and Restart and Shut Down from the phone no longer report a failure while the cabinet powers off (if Windows refuses, the wheel says so).
- A slow or stalled phone connection can no longer hold up the phone remote for everyone.
- A freshly installed update is only rolled back for starts that fail. Exiting or shutting down within the first minute, an error after the menu came up, or switching the cabinet off during a game started in that first minute, no longer counts against it.
- A power cut in the middle of installing an update is now undone on the next start.
- DOF now tries again (on a new selection) if it wasn't available at startup or the connection dropped, instead of staying dark until the next game: after 30 seconds, then less and less often (2 minutes, then every 10 minutes) while it keeps failing, so the tries don't hold up the effects.
- The menu's DOF session now ends before a table starts its own, and also when Rusty Popper crashes or restarts into an update, so lights don't stay on.
- The startup update check tries again a few times if the network isn't up yet, and a slow download no longer fails after ten minutes.
- Starting Rusty Popper a second time while it runs no longer starts a second copy (which also deleted the first one's temp files); the running menu comes to the front instead (unless a game is being played). A restart or update whose old copy won't close within a minute now says so on screen.
- Closing the menu's window during a game (Alt+F4) now closes the game properly first.
- Play statistics are now recorded even when the database backup can't be made (the backup goes to the temp folder instead, or the wheel says it couldn't be made).
- After too many crashes in a row the menu now shows what went wrong (or goes back to the previous version during an update's probation) instead of leaving the desktop. Its videos and the game's audio stop under that message.
- Menu sounds come back if the audio device wasn't ready at startup or went away.
- Update downloads are only unpacked into folders named after a plain version number.

## [0.2.55] - 2026-11-26

### Changed
- DOF's **Rate Cap** now defaults to 100 ms (was 200 ms). A settings file that already has `rate_cap_ms` keeps its value; change it in Options → DOF.

## [0.2.54] - 2026-11-26

### Added
- **Options → DOF** is now a submenu: *DOF* (on or off) and, while it's on, **Rate Cap**: the fewest milliseconds between two wheel or page pulses, from Off (every step pulses) to 500 ms in 50 ms steps. Default 200 ms, as in v0.2.53. Also on the phone's Settings page. Saved as `rate_cap_ms` under `[dof]`.

## [0.2.53] - 2026-11-26

### Changed
- DOF: the wheel and page pulses can now come about five times a second (at least 200 ms apart) instead of three.

## [0.2.52] - 2026-11-26

### Changed
- DOF: the wheel and page pulses can now come about three times a second (at least 350 ms apart) instead of twice. With DOF effects that stay on for a while, two a second only showed about one flash a second on the cabinet.

## [0.2.51] - 2026-11-26

### Changed
- DOF: the wheel and page pulses (`E800`/`E801`/`E804`/`E805`) now fire at most twice a second in all. Holding a flipper used to send one on every step (up to ~28 a second); the extra pulses are now dropped instead of queued, so the toys don't keep flashing after you let go. The per-game random effect was already only sent once the wheel settles.

## [0.2.50] - 2026-11-26

### Added
- **Wheel Spacing** in Options → Layout (and on the phone's Settings page): how far apart the wheels are, from 50% (tight, overlapping) to 200%, in steps. Templates and *Reset to Template* set it back to 100%. Saved as `spacing` under `[wheel]`.

## [0.2.49] - 2026-11-26

### Changed
- Phone remote: each section of the Settings page (Layout, Attract Mode, Sound, Cabinet, Updates) is now its own card with a copper header strip, and the rows inside are separated by thin lines, so the sections are easier to tell apart. The Real-time Performance page (CPU, GPU, Disks) gets the same look.

## [0.2.48] - 2026-11-26

### Fixed
- Layout: *Wheels Each Side* now always shows exactly that many wheels. Before, it quietly showed fewer when it judged they wouldn't fit (Arc at 100% showed only one each side). More wheels than fit now overlap or run off the screen edge, your choice.
- A row along the bottom spaces its wheels for typical round or slightly wide wheel images instead of the widest possible logo, so the gaps are smaller and Arc fits two each side at 100%.

## [0.2.47] - 2026-11-26

### Added
- **Options → Layout**, replacing the Wheel Style row. *Template* (Arc, Cover Flow, Minimal or Vertical) sets everything below it; then *Wheel Size* (60% to 150%), *Position* (Bottom, Left or Right), *Wheels Each Side* (0 to 5) and *Arc* (on or off) can each be changed, and *Reset to Template* puts them back. Same settings on the phone's Settings page. W on a keyboard still cycles the templates.
- Saved under `[wheel]` as `size`, `position`, `side_wheels` and `arc`. An older settings file with only `style` gets that template's layout, so nothing changes until you change it.

### Changed
- The four wheel styles are now drawn by one layout engine, so they can be mixed (a cover flow down the left side, a curved vertical list). They look close to before; differences: the Arc template's main wheel is a bit smaller for wide logos and larger for round ones, and on a landscape screen Arc and Cover Flow show 2 wheels each side and Minimal's neighbours sit beside the main logo rather than at the screen edges.
- W on a keyboard cycles the templates, which now also resets the layout.

## [0.2.46] - 2026-11-26

### Changed
- Menu labels are in title case on the cabinet (exit menu, Options and its submenus) and on the phone remote, e.g. *Back to Games*, *Restart Cabinet*, *Wheel Style*, *Pinball Processes*. Short words like "to", "for" and "per" stay lowercase.

## [0.2.45] - 2026-11-26

### Changed
- The phone remote's **Real-time Performance** button is now on the main page, right below Settings, instead of at the bottom of the Settings page.

## [0.2.44] - 2026-11-26

### Added
- **Real-time Performance** on the phone remote (Settings → Real-time Performance): how busy each CPU core, the GPU (overall plus 3D, Video Decode and other engines) and each disk are, with disk read/write speed, refreshed every second. The numbers come from Windows' performance counters, the same ones Task Manager uses, and are only read while the page is open on a phone.

## [0.2.43] - 2026-11-26

### Changed
- The phone remote no longer shows a game's ROM or file name.

## [0.2.42] - 2026-11-26

### Added
- **Press Exit again to force-close a stuck table.** The first press closes the game with its close script as before; a second press (3 seconds or more later) ends the game's processes straight away instead of waiting out the 20-second grace period.
- **"Couldn't start <game>"** shows over the wheel for a few seconds when a game doesn't start, instead of a silent return to the wheel.

### Changed
- Rusty Popper always starts in **All games on the first game alphabetically**. It no longer remembers the last playlist (`last-playlist.txt` is deleted on start).

## [0.2.41] - 2026-11-26

### Added
- **Video sound on/off** in Options → Sound (and on the phone's Settings page), like sound effects and game audio. Off keeps the video volume for when it's turned back on (`[audio] enabled`).

### Changed
- A setting's sub-settings only show while it's on: attract mode's timings, and each sound's volume. Same on the cabinet and on the phone.
- The phone remote no longer shows a game's number of players.

## [0.2.40] - 2026-11-26

Fixes from the v0.2.38 code review.

### Fixed
- **Game audio** no longer stops working, or keeps one track looping over a running game, after a long attract-mode session. Its player's events were never read, and mpv refuses commands once 1000 are waiting.
- **Phone remote**: one request with a huge `Content-Length` from any device on the network could crash or hang Rusty Popper. The remote now runs on a small built-in server that refuses request bodies unread, gives every connection 5-second read and write timeouts, and answers each request on its own thread, so a phone that drops off Wi-Fi mid-download no longer blocks the page for everyone or holds up Exit.
- **Phone remote PIN**: after 5 wrong PINs the remote refuses all requests for 30 seconds, doubling with each further lockout up to 30 minutes (logged). A page with a wrong PIN now says so and asks only every 30 seconds, so an old tab can't keep the cabinet locked.
- **Phone remote**: an invalid PIN in `[remote] pin` now says so in Options instead of "port 8642 busy" (the port was left held).
- **Phone remote**: the page can no longer be shown inside another site's frame, and never passes its address (with the PIN) on as a referrer.
- **JPG info and help cards** now show (only PNG was decoded before).
- **Saving Options** no longer wipes settings written as inline tables (`remote = { pin = "1234", port = 9000 }`).
- If a game's worker thread can't start, DOF and wheel-logo loading are turned back on instead of staying off.
- The log now also rotates to `rusty-popper.old.log` while running, not only at startup.

## [0.2.39] - 2026-11-26

### Changed
- The exit menu now says *Restart cabinet* and *Shut down cabinet* (was *Restart computer* and *Shut down computer*), matching the phone remote.

## [0.2.38] - 2026-11-25

### Added
- The phone remote's process page (now called *Pinball processes*) also lists Future Pinball, PinUP Popper and PuP (PinUpMenu and its setup app, PinUpPlayer, PinUpDisplayer, PinUpPackEditor, PUPServer), dmdext and FlexDMD, so any of them can be killed if they hang. PinUpDOF (the DOF bridge Rusty Popper uses) and Rusty Popper itself are never listed.

## [0.2.37] - 2026-11-25

### Added
- **Kill a hung table from the phone remote**: a *VPinball processes* button opens a page listing every running process whose name starts with VPinball (any VPX build), plus B2SBackglassServerEXE and PinMAME, with how long each has been running. *Kill* ends one (and anything it started), *Kill all* ends them all; each needs a second tap. When the table was started from Rusty Popper, it goes back to the wheel as if the game had exited, running the emulator's close script as usual.

### Changed
- *Install* on the phone remote's Settings page installs straight away, without a second tap.

## [0.2.36] - 2026-11-25

### Fixed
- Game audio no longer goes quiet in attract mode: each game attract mode lands on plays its Audio media, just like when you stop on it yourself.
- Leaving attract mode with a flipper or magna-save now moves the wheel straight away, instead of the first press only waking the menu. Start, Exit and the other buttons still only wake it, so a stray press can't launch whatever game attract mode happened to be showing.

## [0.2.35] - 2026-11-25

### Added
- **Settings on the phone remote**: the page has a Settings card with everything in Options (wheel style, attract mode and its timings, video volume, sound effects, game audio, DOF) as phone controls, saved to `rusty-popper.toml` just like Options. It can also check for and install updates (a second tap confirms; the install waits until no game is running). The phone remote's own on/off switch stays on the cabinet, so the page can't lock itself out. The page has the Rusty Popper icon (browser tab and "Add to Home Screen"). Settings open from a **Settings** button (the phone's Back button returns), and *Check* says "No new updates" when there's nothing newer.

### Fixed
- Options now says "No new updates" instead of "Up to date" after a check that finds nothing newer.
- The W key's wheel style is now saved straight away, like the Options row. Before, it was only saved by accident the next time any other setting changed.

## [0.2.34] - 2026-11-25

### Added
- **Phone remote** (optional, off by default; Exit → Options → Phone remote). A small web page on your home network shows the game being played, or the one on the wheel, with its details and play time, and has *Exit Rusty Popper*, *Restart cabinet* and *Shut down cabinet* buttons (each needs a second tap; during a game, restart and shut down close the game properly first). A small QR code in the top-right corner of the wheel, beside the game counter, opens it; the address is also shown in Options. The address is fixed (port 8642 by default); a PIN is optional. Only devices on the local network are answered. `Allow-RustyPopperRemote.ps1` lets it through Windows Firewall.

## [0.2.33] - 2026-11-25

### Fixed
- The check for a driver that ignores vsync now runs within a quarter second of start (and the compositor check also ignores still frames), so the first scroll after starting no longer runs unpaced for up to a second.

## [0.2.32] - 2026-11-25

### Changed
- **Less CPU while the menu sits still**: once the wheel and any menu have stopped moving (about a second after the last press), the playfield is redrawn only when its video has a new frame, instead of every refresh of the display. On the 144 Hz test cabinet with 60 fps videos that's 60 frames a second instead of 144, and the menu's CPU use dropped from about 72% to about 45-50% of one core (GPU 3D from about 35% to 25-30%). Scrolling and menus still draw every refresh.
- The check for a driver that ignores vsync now only counts frames drawn every refresh, so it no longer misses that on a still menu and lets the first scroll after start run unpaced for a second.

## [0.2.31] - 2026-11-25

### Changed
- The log line written when Popper's database changes now says what changed, for example "playlist contents changed (Most Played)", "2 games added" or "button setup changed", instead of only repeating the game and playlist counts. Usually it's just a playlist's order (Rusty Popper's own play statistics reorder "Most Played").

## [0.2.30] - 2026-11-24

Speed and responsiveness, from a performance review of v0.2.29.

### Changed
- **Faster exits**: the menu comes back about a second sooner after a game closes. The long wait for a launcher hand-off now only applies in a game's first 20 seconds or so.
- **Faster media on a single step**: in every wheel style, one press now starts loading the new game's videos at once. Before, Arc, Minimal and Vertical always waited 160 ms first. Fast scrolling still waits for the wheel to rest.
- **Smoother holding of a flipper**: the repeat keeps an even beat and speeds up the longer the button is held (about 11 games a second, then 18 after 1.5 s, then 28 after 3 s), and the wheel keeps up more closely with the selection, stiffening when it falls behind. Keyboard browsing keys now repeat on the same beat as joystick buttons, whatever the Windows key-repeat setting.
- **Vsync on the playfield actually works now**: the swap interval belongs to the one shared OpenGL context, so turning it off for the other screens also turned it off for the playfield, and the menu drew about 230 frames a second. It is now switched on just for the playfield's swap. If the driver still doesn't wait for vsync (as on the test cabinet), the menu notices within a second and paces its frames itself, waiting for the desktop compositor's next frame (or sleeping to the refresh rate if that doesn't hold them back). On the 144 Hz test cabinet the menu now draws 144 frames a second instead of about 230. This frees a lot of GPU time.
- Switching videos no longer waits on mpv, and mpv no longer looks through each media folder for subtitle, audio or cover-art files.
- mpv no longer pauses the menu while waiting for a video frame's display time.
- Backglass, DMD, FullDMD and topper screens are only redrawn when their video has a new frame or something on them changed, with a redraw every second anyway. This cuts GPU work, mostly for still images and 30 fps videos. The playfield video, too, is only drawn into its texture when it has a new frame, instead of on every menu frame.
- Fewer OpenGL context switches per frame.
- Wheel logos load on up to two low-priority threads, always nearest the current selection first (also after a letter jump), and are turned into textures within a small time budget per frame.
- Media file lookups are remembered per game instead of checking the disk on every step. They are refreshed after each game and after another program's table closes.
- The playfield video stops decoding while the Launching screen covers it, so the table loads with less competition. Its audio keeps playing.
- The joystick rescan runs on a helper thread, so a slow winmm query can't hold up a frame.
- libmpv loads while Popper's database is read, and the window icon is decoded once instead of once per screen.
- Cover flow draws fewer strips for the outer covers and skips reflections too faint to see.
- Release builds use thin LTO and a single codegen unit.

### Added
- Timing notes in `rusty-popper.log`, written only when something is slow: frames over 25 ms (a summary once a minute, naming the slowest part), media switches over 300 ms, a slow database read, libmpv or window setup, and the time to the first frame. Each screen's video decoder (`hwdec=...`) is logged once, which shows whether hardware decoding is in use.

## [0.2.29] - 2026-11-24

### Added
- Two new wheel styles, picked in **Options → Wheel style** (or with W), which now cycles Arc, Cover flow, Minimal, Vertical:
  - **Minimal**: one big logo near the bottom with its neighbours peeking in, half cut off, at the screen edges, and a lighter shade so more of the playfield video shows.
  - **Vertical**: a list of large logos down the right edge, with the selected game biggest and marked by a glow and an accent bar. On a portrait playfield the list starts below the title so long names keep the full width.
  - Both swap the screens' videos the same way as the arc wheel. In `rusty-popper.toml` they are `style = "minimal"` and `style = "vertical"`.

### Changed
- The arc wheel no longer fades the playfield video in from black after a game change: all screens cut to the new game together.
- The game title, tags and maker line slide in from the side the wheel is moving from (from the right on Next, from the left on Prior). They always came from the right before.
- Cover flow: on a single step the screens now slide together with the wheel, instead of waiting for the wheel to settle and the new video's first frame. The incoming screen stays dark until its video is ready. Fast scrolling still waits for the wheel to rest, so it stays smooth.
## [0.2.28] - 2026-11-24

### Changed
- The Options row is now just **DOF** (it was *DOF lights*), since DOF drives flashers, shakers and other toys too.

## [0.2.27] - 2026-11-24

### Added
- Optional **DOF** support, off by default: turn it on in **Options → DOF lights**. It uses the DOF Config Tool's **PinUP Menu** table (ROM `pinupmenu`) exactly as Popper's menu does, so an existing config lights up the same way: `E800`/`E801` on wheel prior/next, `E804`/`E805` on page next/prior, and a random `E901`-`E990` held for each game the wheel stops on. DOF is handed over to the table while a game runs (ours or one started by another program) and turned off when the menu exits. Uses Popper's `PinUPDOF.DOFLink` bridge, else DOF's own `DirectOutput.ComObject`; if neither is installed it does nothing. Options is now six rows.

## [0.2.26] - 2026-11-24

### Changed
- New defaults for a fresh install: video volume at 50 (was 100, set in the starter `rusty-popper.toml` in the download), menu sound effects at 30 (was 70) and game audio at 50 (was 80). A `rusty-popper.toml` that already sets these volumes keeps its own values.

## [0.2.25] - 2026-11-23

### Fixed
- No more white screens at startup. The windows used to appear before anything was drawn in them, so the backglass and FullDMD flashed white and a white box showed on the playfield while the players loaded. Now every window stays hidden until its first frame is drawn.

## [0.2.24] - 2026-11-23

### Fixed
- The playfield's **Launching** screen no longer switches to **Exiting** while a table is still loading. It used to count the table as up as soon as any of the table's windows (a B2S backglass or a DMD window, say) filled one of the screens; now only a window covering the playfield does. If none is seen, it waits up to two minutes instead of one. The log names the window it took for the table.

## [0.2.23] - 2026-11-23

### Changed
- The attract mode settings (on/off, starts after, time per game) moved into an **Options → Attract mode** submenu, like Sound. Options is now five rows: Wheel style, Attract mode, Sound, Update, Back.

## [0.2.22] - 2026-11-23

### Changed
- All volume and sound settings (video volume, sound effects, effects volume, game audio, game audio volume) moved into an **Options → Sound** submenu, so Options is shorter. *Back* in Sound returns to Options.

## [0.2.21] - 2026-11-23

### Fixed
- The Options menu shrinks its rows to fit on a short (landscape, unrotated) playfield instead of running off the screen. On a portrait playfield it's unchanged.

## [0.2.20] - 2026-11-23

### Added
- **Game audio:** when the wheel rests on a game for about a second, its Popper Audio media (`POPMedia\<emulator>\Audio\<game>.mp3`, or .ogg, .wav, .m4a and the like) plays on a loop. It stops on the next move, when a game launches and during attract mode, so fast scrolling stays quiet. It can be turned off, and its volume set, in Options (`game_audio` and `game_audio_volume` under `[sound]`).

## [0.2.19] - 2026-11-23

### Changed
- When a table started by another program (VPin Studio's launcher or its media recorder) is on screen, Rusty Popper hides its windows and pauses its videos, so recordings of the backglass, FullDMD and playfield show the table and not the menu. It comes back when the table closes.

## [0.2.18] - 2026-11-23

### Changed
- If Rusty Popper can't start (or stops with an error), it now shows a full-screen error screen on the playfield, turned to face the player like the menu, instead of a sideways Windows message box. Any button, key or click closes it. Where to draw it is remembered in `last-screen.txt` after each good start.

### Added
- This changelog, and a bug report form on GitHub's Issues page.

## [0.2.17] - 2026-11-23

### Changed
- Inside a playlist, the **All games** (go back) wheel now sits after the other playlists, right before the first game, so one step back from the games reaches it.

## [0.2.16] - 2026-11-23

### Fixed
- Menu sounds no longer drop out or make the menu stutter when scrolling fast. Sounds are mixed on their own thread and can overlap (up to 4 at once), so the menu never waits on the audio device.

## [0.2.15] - 2026-11-22

### Fixed
- Updates install all at once or not at all: if any file can't be replaced, everything is put back as it was.
- A second update is refused until the previous one is confirmed, so the backup of the old version is never lost.
- A failed rollback no longer stops every later start; the current version keeps running.
- Only real menu starts count as tries of a new version (not `--list`, `--dry-run` or `--print-launch`).
- After the menu restarts itself, the old copy no longer rolls back or shows an error over the new one.
- A stalled update download now times out instead of hanging.
- Game Info / Help card images load in the background, so videos keep playing smoothly.
- Attract mode waits while a card is open.
- Saving the Popper folder copes with an inline `[paths]` table and never overwrites a settings file it couldn't read.
- Corrected README wording about discovery, rollback and the update folders.

## [0.2.14] - 2026-11-22

### Added
- Self-update: a startup check against GitHub releases shows **UPDATE vX AVAILABLE** on the wheel, and **Options → Install update** downloads it, verifies its SHA-256 checksum, installs it and restarts. A new version that fails to start is rolled back automatically.

## [0.2.13] - 2026-11-22

### Changed
- Cover flow: side covers are spaced more evenly and tilted further, so they look wider.

## [0.2.12] - 2026-11-22

### Added
- **Game Info / Help cards** from Popper's GameInfo and GameHelp images, on Popper's own buttons (or I / H), shown on the screen Popper assigns them.
- **Menu sounds** from Popper's own sound set, with on/off and volume in Options and a `[sound]` section in the settings.

### Fixed
- Clippy warnings that failed the CI build.

## [0.2.11] - 2026-11-22

### Added
- Popper is found automatically: the default folder, then where Windows has PinUpPlayer registered, then the usual install folders on every drive. The folder found is saved to `rusty-popper.toml`.
- Startup errors are shown on screen instead of leaving a bare desktop.

## [0.2.10] - 2026-11-22

### Added
- App icon: a copper-ring RP wheel.

## [0.2.9] - 2026-11-22

### Fixed
- Code review fixes for input handling, game launch tracking, keeping the keyboard focus, and database handling.

## [0.2.8] - 2026-11-22

### Added
- Cover flow: videos slide in and out when the game changes.

## [0.2.7] - 2026-11-22

### Changed
- Cover flow shows one fewer cover per side.

## [0.2.6] - 2026-11-22

### Fixed
- Popper's root "Home" playlist no longer shows as a playlist wheel.
- When a table closes, the "Exiting" screen shows instead of a stale "Launching".

## [0.2.5] - 2026-11-22

### Fixed
- One Start press could both switch playlist and launch a game.

## [0.2.4] - 2026-11-22

### Changed
- Playlists are wheels where the game wheel wraps from the last game back to the first.

## [0.2.3] - 2026-11-22

### Added
- Coloured backgrounds behind the tag chips.

## [0.2.2] - 2026-11-22

### Added
- The game title on two lines (name, then maker and year), with tags as chips.
- `Enable-RustyPopperStartup.ps1` and `Disable-RustyPopperStartup.ps1` to switch the logon task between Rusty Popper and Popper.

## [0.2.1] - 2026-11-22

### Fixed
- Joystick buttons follow Popper's controller setup exactly (Popper's codes are 0-based).

## [0.2.0] - 2026-11-22

### Added
- Playlists, jump by letter on the magna-saves, and attract mode.
- An Options screen in the exit menu.

## [0.1.0] - 2026-11-22

First release.

### Added
- Game media looping on every cabinet screen, using Popper's screen layout.
- Arc wheel and cover flow over the playfield video.
- Launching games through Popper's emulator scripts.
- Play statistics written back to Popper's database.

[0.2.36]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.36
[0.2.35]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.35
[0.2.34]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.34
[0.2.33]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.33
[0.2.32]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.32
[0.2.31]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.31
[0.2.30]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.30
[0.2.29]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.29
[0.2.28]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.28
[0.2.27]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.27
[0.2.26]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.26
[0.2.25]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.25
[0.2.24]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.24
[0.2.23]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.23
[0.2.22]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.22
[0.2.21]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.21
[0.2.20]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.20
[0.2.19]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.19
[0.2.18]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.18
[0.2.17]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.17
[0.2.16]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.16
[0.2.15]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.15
[0.2.14]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.14
[0.2.13]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.13
[0.2.12]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.12
[0.2.11]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.11
[0.2.10]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.10
[0.2.9]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.9
[0.2.8]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.8
[0.2.7]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.7
[0.2.6]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.6
[0.2.5]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.5
[0.2.4]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.4
[0.2.3]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.3
[0.2.2]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.2
[0.2.1]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.1
[0.2.0]: https://github.com/bca3244/rusty-popper/releases/tag/v0.2.0
[0.1.0]: https://github.com/bca3244/rusty-popper/releases/tag/v0.1.0
