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

<p align="center"><b>A file browser <i>and</i> a media player for the Steam Deck,<br>made for a game controller.</b></p>

<p align="center">Find your files and watch your videos in one app, right from Gaming Mode.<br>Works with a mouse on any Linux desktop too.</p>

| 📁 File browser | 🎬 Media player |
|---|---|
| ![The file browser](docs/screenshots/browser.png) | ![The media player](docs/screenshots/player.png) |

## 📁 File browser

- Copy, move, rename, delete and Trash, one file or many
- Extract zip, 7z, RAR and tar archives, including password-protected ones, and make zips
- Progress, speed and time left for big copies
- USB drives and SD cards in the sidebar, with safe removal

## 🎬 Media player

- Plays almost any video or music file, with hardware decoding
- Audio and subtitle track picker, with subtitle sync
- Fast seeking with the D-pad
- Volume remembered between files
- Controls hide while you watch
- The screen doesn't sleep while something plays

<p align="center"><img src="docs/screenshots/player-tracks.png" width="640" alt="Choosing audio and subtitle tracks"></p>

## Also built in

- Image viewer with zoom and rotation
- Text editor
- Terminal
- On-screen keyboard
- Thumbnails for photos and videos
- Your own folders in the sidebar
- Zoom from 50% to 200%, remembered per display
- Works with Steam Input
- One AppImage, nothing else to install

| Item menu | Image viewer |
|---|---|
| ![Item menu](docs/screenshots/menu.png) | ![Image viewer](docs/screenshots/viewer.png) |
| **Text editor** | **Terminal** |
| ![Text editor](docs/screenshots/editor.png) | ![Terminal](docs/screenshots/terminal.png) |

## Controls

| Button | Files | Player |
|---|---|---|
| D-pad | Move | Move, or seek on the seekbar |
| A | Open | Choose, or pause |
| B | Back | Hide controls, then back |
| Start | Menu | Show or hide controls |

A mouse and keyboard work too. See the [player guide](docs/player.md) for all its buttons.

## Install

1. Download the AppImage from [Releases](../../releases/latest): `Filepad-x86_64.AppImage` for a Steam Deck or most PCs, `Filepad-aarch64.AppImage` for ARM ones.
2. Make it executable. In Dolphin, right-click it, open **Properties → Permissions** and tick **Is executable**. Or run `chmod +x Filepad-x86_64.AppImage`.
3. On a Steam Deck, add it to Steam from Desktop Mode with **Add a Non-Steam Game**, then start it from Gaming Mode. On a desktop, just run it.

**Library artwork:** `Filepad-steam-artwork.zip` on the release page has a cover, banner, logo and icon for the Steam shortcut.

**Docked to a TV?** Set the shortcut's **Properties → Game Resolution** to **Native** for a sharp picture.

Runs on SteamOS, Bazzite, ChimeraOS, Fedora, Arch, Ubuntu 22.04+, Linux Mint 21+ and Debian 12+.

## Updating

When a new version is out, **Settings** in the sidebar gets a dot. Open **Updates** inside it and choose **Update**: Filepad downloads the new version, checks that it's a genuine release that starts, and replaces itself. Then choose **Restart** to use it. **Skip this version** hides the dot until the next one comes out.

To update by hand instead:

1. Download the new AppImage from [Releases](../../releases/latest). You can do this in the Steam Deck's Gaming Mode too, by adding Firefox as a Non-Steam Game.
2. Overwrite the old version with it. You can do this in Filepad, and it can replace itself.
3. Make it executable again, as when you installed it. You can do this in Filepad too.
4. If you used Filepad to update itself, quit and restart it to use the new version.

Gear Lever, AppImageUpdate and AppImageLauncher can also update it for you.

## Building

```sh
scripts/build-mpv.sh x86_64            # build the LGPL media libraries (needs Docker)
cargo run                              # run it
cargo test --all-features              # unit, integration and whole-app tests
scripts/e2e.sh                         # end-to-end scenarios in headless Weston
scripts/build-appimage.sh x86_64       # AppImage, built in a Debian 12 container (needs Docker)
scripts/build-appimage.sh aarch64
```

Build with the Rust toolchain pinned in `rust-toolchain.toml` (rustup picks it up by itself); older compilers aren't supported, and `rust-version` in `Cargo.toml` names the same release. The UI and file operations are Rust; video uses the `rsmpv` wrapper and bundled LGPL media libraries. Build those first with `scripts/build-mpv.sh` on a matching x86_64 or aarch64 machine, or install your distribution’s `libmpv-dev` for development. GL, Wayland, X11 and fontconfig are loaded at runtime; the X11 keyboard library (`libxkbcommon-x11`) is bundled, since minimal systems lack it. See [the media runtime](docs/media-runtime.md) for source versions, packaging and validation.

CI runs `scripts/check-linux.sh` on x86_64 and aarch64 for every pull request, and the same script runs locally.
See [checks and releases](docs/ci.md)
for prerequisites and publishing instructions.

New to the code? [How Filepad works](docs/architecture.md) follows a button press to a file change and points to the tests that protect it.

## Security

See [SECURITY.md](SECURITY.md) for everything Filepad touches and how to report a problem privately.

## License

Copyright (C) 2026 The Filepad contributors.

Filepad is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any later version. See [LICENSE](LICENSE).

Unless you explicitly state otherwise, any contribution you intentionally submit for inclusion in Filepad is licensed under the same terms, without any additional terms or conditions.

### Bundled libraries

The AppImage bundles LGPL-2.1-or-later builds of mpv, FFmpeg and libplacebo, plus their Debian 12 dependencies, as separate shared libraries in `usr/lib/filepad`. Their licences and notices, and those of every Rust crate built into Filepad, are inside the AppImage in `usr/share/doc/filepad-media/`. Each release attaches `Filepad-media-sources-<arch>.tar.xz` with their exact sources and build instructions.

To check whether Filepad contains a given package and version, each release also attaches `Filepad-sbom-<arch>.cdx.json`, a CycloneDX SBOM (software bill of materials) listing every Rust crate, the Rust standard library, mpv, FFmpeg, libplacebo, libdisplay-info and each bundled Debian 12 package, with exact versions; the same file is inside the AppImage as `usr/share/doc/filepad/sbom.cdx.json`. Grype, Trivy and osv-scanner can scan it directly (`grype sbom:Filepad-sbom-x86_64.cdx.json`). The executable also carries its own Rust dependency list ([`cargo auditable`](https://github.com/rust-secure-code/cargo-auditable)), so Syft, Trivy and Grype find the crates in an extracted AppImage (`--appimage-extract`) without the SBOM.

To use your own build of one of them, run the AppImage with `--appimage-extract`, replace the library in `squashfs-root/usr/lib/filepad/`, and start `squashfs-root/AppRun`.
