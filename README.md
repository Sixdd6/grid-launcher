# GRID Launcher

One library for all your games: the ones on your own [RomM](https://github.com/rommapp/romm) server, and the ones you bought on GOG, Epic Games, Amazon Games and Steam.

![GitHub Downloads (all assets, all releases)](https://img.shields.io/github/downloads/sixdd6/grid-launcher/total)
![GitHub Release](https://img.shields.io/github/v/release/sixdd6/grid-launcher)
[![Build](https://github.com/Sixdd6/grid-launcher/actions/workflows/build.yml/badge.svg?event=release)](https://github.com/Sixdd6/grid-launcher/actions/workflows/build.yml) [![Static Badge](https://img.shields.io/badge/wiki-documentation)](https://github.com/Sixdd6/grid-launcher/wiki)

> GRID is built with the help of AI coding tools. I test every part of it myself, but I'm one person, so I may have missed something. If you find a bug, please [post it in the issues](https://github.com/Sixdd6/grid-launcher/issues).

## What it does

GRID puts your games in one place and gets them running with as little fuss as possible.

- **Your RomM server.** Browse your collection, install a game with a click, and play it. GRID sets up the right emulator for you, and keeps your saves backed up on your server.
- **Your game stores.** Connect GOG, Epic Games, Amazon Games or Steam, and your games show up beside everything else. Install and play them from GRID.
- **Emulators, handled.** GRID can download and configure popular emulators, along with the BIOS and firmware files from your server.
- **Couch friendly.** TV mode is a full-screen view you can drive with a game controller.
- **Take your games with you.** Back up games to a USB drive and install them on another computer, even without internet.

Every store is optional. Use just RomM, just your stores, or all of them.

## Getting started

### 1. Install GRID

Grab the latest version from the [Releases page](https://github.com/Sixdd6/grid-launcher/releases).

**Windows:** download the `setup.exe` and run it.

**Linux:** pick the file that matches your system.

| Your system | File | How to install |
|---|---|---|
| Ubuntu, Debian, Mint, Pop!_OS | `.deb` | `sudo apt install ./grid-launcher_*.deb` |
| Fedora, openSUSE | `.rpm` | `sudo dnf install ./grid-launcher-*.rpm` |
| Anything else | `.AppImage` | Make it executable, then run it |

### 2. Open GRID and follow the welcome screen

The first time you open GRID, it asks two things:

1. **Where to keep your games.** The suggested folder is fine for most people, and you can change it later.
2. **Which games to connect.** Connect the stores you use and your RomM server, or skip this and do it later in **Settings › Game stores**.

If you connected RomM, GRID then asks which systems you play and offers to set up an emulator for each one.

That's it. Your games are in the Library, ready to install and play.

## Need more help?

The [wiki](https://github.com/Sixdd6/grid-launcher/wiki) has the details: supported emulators, PC games on Linux, TV mode, troubleshooting, and more. If something isn't covered, [open an issue](https://github.com/Sixdd6/grid-launcher/issues) and I'll take a look.

Want to build GRID yourself? See [BUILD.md](BUILD.md).

## Credits

GRID includes these third-party works:

- **7-Zip 26.00** (`assets/tools/7z/7z.exe` and `7z.dll`), the Windows extraction fallback. Copyright © 1999-2026 Igor Pavlov, GNU LGPL; the unRAR code has a mixed license (GNU LGPL + unRAR restriction). See [assets/tools/7z/License.txt](assets/tools/7z/License.txt). Source for this version: [7z2600-src.tar.xz](https://github.com/ip7z/7zip/releases/download/26.00/7z2600-src.tar.xz) from the [26.00 release](https://github.com/ip7z/7zip/releases/tag/26.00).
- **RetroArch assets**, the PNG images in [assets/retroarch-assets](assets/retroarch-assets), from libretro/retroarch-assets, licensed CC BY 4.0. Source: https://github.com/libretro/retroarch-assets
- **SVG Repo**, icons by [SVG Repo](https://www.svgrepo.com/).
- **Input Prompts**, the controller button images in [app/src/lib/tv/glyphs](app/src/lib/tv/glyphs), from Input Prompts 1.5A by [Kenney](https://kenney.nl/assets/input-prompts), licensed CC0 1.0. See [app/src/lib/tv/glyphs/License.txt](app/src/lib/tv/glyphs/License.txt).
