<p align="center">
  <img src="packaging/filepad.svg" width="112" alt="Filepad icon">
</p>

<h1 align="center">Filepad</h1>

<p align="center">
  <a href="https://github.com/ryanhossain9797/filepad/releases/latest"><img src="https://img.shields.io/github/v/release/ryanhossain9797/filepad?label=release&color=e8b34b" alt="Latest release"></a>
  <a href="https://github.com/ryanhossain9797/filepad/releases"><img src="https://img.shields.io/github/downloads/ryanhossain9797/filepad/total?color=e8b34b" alt="Downloads"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/ryanhossain9797/filepad" alt="Licence: GPL-3.0-or-later"></a>
  <a href="https://github.com/ryanhossain9797/filepad/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/ryanhossain9797/filepad/ci.yml?branch=main&label=CI&logo=github" alt="CI"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Steam%20Deck-1a9fff?logo=steamdeck&logoColor=white" alt="Platform: Linux and Steam Deck">
</p>

<p align="center"><b>A file browser <i>and</i> a media player for the Steam Deck,<br>driven entirely by a game controller.</b></p>

<p align="center">Find your files and play your videos and music in the same app, right from Gaming Mode.<br>No Desktop Mode, no second app. It works with a mouse on any Linux desktop too.</p>

| 📁 File browser | 🎬 Media player |
|---|---|
| ![The file browser](docs/screenshots/browser.png) | ![The media player](docs/screenshots/player.png) |

## 📁 A file browser

- **Browse with the D-pad.** A opens folders and shows the menu for files. B goes back, and Start opens the menu for the highlighted item.
- **File actions:** cut, copy and paste (overwrite, stop or rename when a name is taken), rename, trash, delete, and select mode for groups. Trash in the sidebar lists what you trashed, to restore or delete forever, and empties it.
- **Archives:** extract zip, 7z, RAR (multi-part sets included) and tar (`.tar`, `.gz`, `.xz`, `.bz2`, `.zst`, `.lz`, `.lzma`), comic archives (`.cbz`, `.cb7`, `.cbr`, `.cbt`) and single compressed files such as `log.txt.gz`, asking for the password of an encrypted zip, 7z or RAR, and compress to zip.
- **One operation at a time:** copying, moving, extracting and deleting run in front of everything, with progress, speed, time left and what happened to each item, and the system is asked not to sleep until they finish.
- **USB drives and SD cards** in the sidebar, updated when connected or removed. Select a drive to mount it if needed and browse its files, and press Start on it (or use the tile inside it) to remove it safely.

## 🎬 A media player

Highlight a video or a song, press A, and choose **Play**. The player takes the whole screen and is built for the controller as much as the browser is.

- **Plays the files you actually have:** H.264, HEVC, VP9 and AV1 video; AAC, AC-3, E-AC-3, Opus, FLAC and MP3 audio; styled ASS subtitles, in MKV, MP4, WebM and the rest. It uses libmpv and FFmpeg, bundled, with hardware decoding when the system offers it and the CPU otherwise.
- **Seeking made for a D-pad:** on the seekbar, Left/Right jumps 10 seconds, and holding it speeds up to 30 seconds, a minute and then 2 minutes per step.
- **Audio and subtitle tracks** in one picker, with the file's languages and titles, subtitles off, and **subtitle sync** to shift subtitles that are early or late, a tenth of a second at a time.
- **Volume** that's remembered for the next file and the next launch, with mute, separate from the system volume.
- **Music too:** audio files play with their cover art, or a headphones icon with the title and clock when there's none.
- **Controls that get out of the way:** they hide after three seconds; Start brings them back, and A pauses or resumes without them.
- **Fullscreen** on a desktop, and the system is asked to keep the screen on while something plays.
- **Never goes online:** playlists and links inside a file are ignored, and the bundled FFmpeg has no network support at all.

See [player controls](docs/player.md) for every button.

<p align="center"><img src="docs/screenshots/player-tracks.png" width="640" alt="Choosing audio and subtitle tracks"></p>

## And more built in

- **Image viewer** for PNG, JPEG, GIF, WebP, BMP, TIFF, ICO, JPEG XL and SVG, stepping through the folder's images with zoom, pan and rotation, and phone photos the right way up.
- **Text editor** for config files and notes, with safe saves that never leave a file half-written.
- **Terminal** that follows the folder you're browsing.
- **On-screen keyboard** of its own for typing with the controller, alongside a physical keyboard or Steam's.
- **Thumbnails** for images and videos in the grid, shared with other Linux apps through the standard thumbnail cache, and **icons by file type** for everything else. Hidden files on or off, and the setting remembered.
- **Your folders in the sidebar:** Home and Downloads to start with. Add any folder from its menu, then press Start on a sidebar folder to move it, give it a name of your own or remove it. Folders that don't fit gather under More.
- **Folder actions in their own grid rows:** Back, New file, New folder, Terminal and Paste stay above the files and folders.
- **Zoom from 50% to 200%**, remembered for each display, with native-resolution rendering in Gaming Mode.
- **Steam Input aware:** it follows Steam's controller ignore lists, so presses don't double up.
- **One self-contained AppImage** per architecture (x86_64 and aarch64), with nothing else to install.

| Item menu | Image viewer |
|---|---|
| ![Item menu](docs/screenshots/menu.png) | ![Image viewer](docs/screenshots/viewer.png) |
| **Text editor** | **Terminal** |
| ![Text editor](docs/screenshots/editor.png) | ![Terminal](docs/screenshots/terminal.png) |

## Controls

| Button | Browsing files | Playing a video or song |
|---|---|---|
| D-pad / left stick | Move | Move between the controls; Left/Right seek on the seekbar (Up reaches it) |
| A | Open a folder, or the menu for a file | Press the control; with the controls hidden, pause or resume |
| B | Back (up a folder, close a popup) | Hide the controls, then back to the files |
| Start | Item menu | Show or hide the controls |

In the image viewer, editor and terminal, the right stick zooms the image, moves the editor's cursor or scrolls the terminal.

Typing uses Filepad's on-screen keyboard (Start in any typing app), a physical keyboard or Steam's (Steam + X). With a mouse, a click opens a folder and a right-click opens the item menu.

## Install

1. Download `Filepad-x86_64.AppImage` from [Releases](../../releases).
2. Make it executable: `chmod +x Filepad-x86_64.AppImage`.
3. On a Steam Deck, add it to Steam with **Add a Non-Steam Game** and launch it from Gaming Mode. On a desktop, just run it.

**When docked to a TV,** set the shortcut's **Properties → Game Resolution** to **Native** for a sharp picture.

Requires Linux with glibc 2.35 or newer: SteamOS, Bazzite, ChimeraOS, Fedora, Arch, Ubuntu 22.04+ (and Linux Mint 21+), Debian 12+. Settings live in `~/.config/filepad/settings.toml`. Use **Zoom** above Exit to adjust the UI for each display; see [display scaling](docs/scaling.md).

Removable-drive discovery and mounting talk to the system's UDisks2 service over D-Bus directly. Mounting follows your desktop's authorization policy; encrypted drives must be unlocked using the desktop first. See [storage](docs/storage.md) for runtime details.

## Building

```sh
scripts/build-mpv.sh x86_64            # build the LGPL media libraries (needs Docker)
cargo run                              # run it
cargo test --all-features              # unit, integration and whole-app tests
scripts/e2e.sh                         # end-to-end scenarios in headless Weston
scripts/build-appimage.sh x86_64       # AppImage, built in a Debian 12 container (needs Docker)
scripts/build-appimage.sh aarch64
```

The Rust toolchain is pinned in `rust-toolchain.toml`. The UI and file operations are Rust; video uses the `rsmpv` wrapper and bundled LGPL media libraries. Build those first with `scripts/build-mpv.sh` on a matching x86_64 or aarch64 machine, or install your distribution’s `libmpv-dev` for development. GL, Wayland, X11 and fontconfig are loaded at runtime; the X11 keyboard library (`libxkbcommon-x11`) is bundled, since minimal systems lack it. See [the media runtime](docs/media-runtime.md) for source versions, packaging and validation.

CI runs `scripts/check-linux.sh` on x86_64 and aarch64 for every pull request, and the same script runs locally.
See [checks and releases](docs/ci.md)
for prerequisites and publishing instructions.

## License

Copyright (C) 2026 The Filepad contributors.

Filepad is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. See [LICENSE](LICENSE).

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in Filepad is licensed under the same terms, without any additional terms or conditions.

### Bundled libraries

The AppImage bundles LGPL-2.1-or-later builds of mpv, FFmpeg and libplacebo, plus their Debian 12 dependencies, as separate shared libraries in `usr/lib/filepad`. Their licences and notices, and those of every Rust crate built into Filepad, are inside the AppImage in `usr/share/doc/filepad-media/`. Each release attaches `Filepad-media-sources-<arch>.tar.xz` with their exact sources and build instructions.

To check whether Filepad contains a given package and version, each release also attaches `Filepad-sbom-<arch>.cdx.json`, a CycloneDX SBOM (software bill of materials) listing every Rust crate, the Rust standard library, mpv, FFmpeg, libplacebo, libdisplay-info and each bundled Debian 12 package, with exact versions; the same file is inside the AppImage as `usr/share/doc/filepad/sbom.cdx.json`. Grype, Trivy and osv-scanner can scan it directly (`grype sbom:Filepad-sbom-x86_64.cdx.json`). The executable also carries its own Rust dependency list ([`cargo auditable`](https://github.com/rust-secure-code/cargo-auditable)), so Syft, Trivy and Grype find the crates in an extracted AppImage (`--appimage-extract`) without the SBOM.

To use your own build of one of them, run the AppImage with `--appimage-extract`, replace the library in `squashfs-root/usr/lib/filepad/`, and start `squashfs-root/AppRun`.
