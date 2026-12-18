<p align="center">
  <img src="docs/screenshot.png" alt="ThermAPPtic Suit window" width="520">
</p>

# ThermAPPtic Suit

A small, portable launcher for all the Windows programs on **[thermoptic.github.io](https://thermoptic.github.io)**.

Tick the programs you want and ThermAPPtic Suit downloads the latest release of each one, unpacks it, and lets you start it, or have it start with Windows, from one place. Every time it opens it checks GitHub for newer versions and lets you decide if you want them.

One exe of about 5 MB. No installer, no runtime, no telemetry. It only talks to github.com. Windows 10 and 11.

## The programs

| Program | What it does |
| --- | --- |
| [TheLastFolder](https://github.com/Thermoptic/TheLastFolder) | Open and Save As dialogs jump to the folder you just left in Explorer, Total Commander or Double Commander. No hotkey, no overlay, no network. |
| [HotlineDirectory](https://github.com/Thermoptic/HotlineDirectory) | Total Commander's Ctrl+D directory hotlist, available everywhere. Ctrl+middle-click in Explorer or an Open/Save dialog, pick a folder, and that window jumps there. |
| [Hide-Icons-Plus](https://github.com/Thermoptic/Hide-Icons-Plus) | Tray app that shows or hides your desktop icons with one click or a global hotkey. Hide on Exec, countdown timer and Hide Windows. |
| [tr3wave](https://github.com/Thermoptic/tr3wave) | A simple, folder-first music player written in Rust. No library database, no import wizard: add a folder and it is there at once. |
| [TidyTiles](https://github.com/Thermoptic/TidyTiles) | Portable window-zone manager. Design a layout, hold Shift while dragging a window and it snaps into the zone you drop it on. |

All repositories: [github.com/Thermoptic](https://github.com/Thermoptic) · Homepage: [thermoptic.github.io](https://thermoptic.github.io)

## How it works

It is portable. Put `ThermappticSuit.exe` in any folder, even on a USB stick, and run it. Everything it downloads goes into a folder called `ThermappticSuit` next to the exe, one subfolder per program. It never writes anywhere else:

```
ThermappticSuit.exe
ThermappticSuit/
  suit.json            which versions are installed
  TheLastFolder/
  HotlineDirectory/
  Hide-Icons-Plus/
  tr3wave/
  TidyTiles/
```

- **select all / download selected**: tick the programs you want (or use select all) and download them in one go.
- **get / update**: downloads the newest release (prereleases included) from GitHub, unpacks it into the program's folder and finds the right exe. Updates overwrite the program files but never delete the settings that sit next to each exe. If a program is running, its old exe is renamed to `.old` and removed on the next install.
- **start**: runs the program from its own folder.
- **autostart**: a per-user entry under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, so no admin rights are needed. Switch it on per program or for all of them, and untick to remove it.
- **folder**: opens the program's folder in Explorer.
- **check for updates**: happens automatically at every start. Newer versions are marked "update available" and nothing is downloaded until you ask. If GitHub is unreachable or rate-limited, the last known versions are used.

To remove everything: turn off autostart, then delete the folder.

## Build

Rust, no other tools.

```
cargo build --release
```

The exe ends up in `target/release/thermapptic-suit.exe`. Built with [egui](https://github.com/emilk/egui); the typeface is [JetBrains Mono](https://www.jetbrains.com/lp/mono/).
